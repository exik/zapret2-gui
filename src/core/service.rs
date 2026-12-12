use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_SERVICE_DOES_NOT_EXIST, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_MANAGER_CONNECT,
    SERVICE_CONTINUE_PENDING, SERVICE_PAUSED, SERVICE_PAUSE_PENDING, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STATUS, SERVICE_STOPPED, SERVICE_STOP_PENDING,
};
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

use super::assets;
use super::settings::{self, GameFilterMode, IpsetMode, Settings, YoutubeWsMode};
use super::strategies::{self, Strategy};
use super::AppPaths;

/// Service name used by the original Flowseal `service.bat` (2.0.0). The GUI
/// registers its own service under this name, so `service.bat` and its
/// "3. Check Status" item see the running service as theirs.
pub const SERVICE_NAME: &str = "zapret";
/// Service name used by older GUI builds. Only kept for detection and cleanup:
/// reinstalling migrates a leftover `zapret2` service to the standard name.
pub const LEGACY_SERVICE_NAME: &str = "zapret2";
/// Registry values that remember which strategy a service was installed with.
/// `zapret-discord-youtube` is written by Flowseal `service.bat` and is the one
/// its status screen reads; the GUI value is kept as a fallback/extension.
const FLOWSEAL_STRATEGY_VALUE: &str = "zapret-discord-youtube";
const GUI_STRATEGY_VALUE: &str = "zapret2_gui_strategy";
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// How long a freshly started `winws2.exe` must survive before it is treated as
/// healthy. Configuration errors (missing lists, bad arguments, WinDivert
/// failures) make it exit within a few hundred milliseconds.
const STARTUP_GRACE: Duration = Duration::from_millis(1200);

/// `STATUS_DLL_INIT_FAILED` (`0xC0000142`) as a signed Windows exit code.
/// A fresh `winws2.exe` reports it when `cygwin1.dll` or `WinDivert64.sys` is
/// still being released by the previous strategy.
const STATUS_DLL_INIT_FAILED: i32 = -1_073_741_502;

fn is_dll_init_failed(status: &ExitStatus) -> bool {
    status.code() == Some(STATUS_DLL_INIT_FAILED)
        || format!("{status:?}").to_ascii_lowercase().contains("c0000142")
        || format!("{status}").to_ascii_lowercase().contains("c0000142")
}

/// State of the Windows service and the winws2 process.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusSnapshot {
    pub elevated: bool,
    pub service_installed: bool,
    pub service_running: bool,
    pub process_running: bool,
    pub service_detail: String,
    /// Name of the service the snapshot refers to (`zapret2`, `zapret` or empty).
    pub service_name: String,
}

impl StatusSnapshot {
    pub fn any_running(&self) -> bool {
        self.service_running || self.process_running
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceState {
    pub installed: bool,
    pub running: bool,
    pub detail: String,
}

pub fn is_elevated() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

/// Relaunches the current executable through the UAC `runas` verb.
///
/// Returns `true` when a new process was started (the caller should exit), and
/// `false` when the user cancelled the prompt or the API failed.
pub fn relaunch_as_admin(paths: &AppPaths) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    std::env::set_var("ZAPRET2_ROOT", &paths.root);

    let verb = wide("runas");
    let file = wide(&exe.display().to_string());
    let directory = wide(&paths.root.display().to_string());
    let parameters = wide("");

    let result = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            parameters.as_ptr(),
            directory.as_ptr(),
            windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        )
    };

    result as isize > 32
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn run_hidden(program: &str, args: &[&str]) -> Result<Output> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);

    command
        .output()
        .with_context(|| format!("не удалось запустить {program}"))
}

/// Decodes console output using the active OEM code page (CP866 on Russian
/// Windows). Console tools such as `sc.exe` write OEM text, so treating their
/// output as UTF-8 produced mojibake in the event log.
fn decode_console(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    unsafe {
        let length = MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            std::ptr::null_mut(),
            0,
        );
        if length <= 0 {
            return String::from_utf8_lossy(bytes).to_string();
        }
        let mut buffer = vec![0u16; length as usize];
        let written = MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        );
        if written <= 0 {
            return String::from_utf8_lossy(bytes).to_string();
        }
        String::from_utf16_lossy(&buffer[..written as usize])
    }
}

fn output_text(output: &Output) -> String {
    let mut text = decode_console(&output.stdout);
    let err = decode_console(&output.stderr);
    if !err.trim().is_empty() {
        text.push('\n');
        text.push_str(&err);
    }
    text
}

/// Finds an ASCII token in raw console bytes. Unlike a decoded string search,
/// this works regardless of the console code page because state tokens printed
/// by `sc.exe` (`RUNNING`, `STOPPED`, `START_PENDING`, ...) are pure ASCII.
fn contains_ascii_token(haystack: &[u8], needle: &str) -> bool {
    let needle = needle.as_bytes();
    if needle.is_empty() {
        return true;
    }
    haystack
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

/// Queries the Service Control Manager directly, avoiding localized `sc.exe`
/// output entirely. Returns `Ok(None)` when the service is not installed.
fn query_service_status(name: &str) -> std::result::Result<Option<u32>, u32> {
    unsafe {
        let manager = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return Err(GetLastError());
        }

        let name = wide(name);
        let service = OpenServiceW(manager, name.as_ptr(), SERVICE_QUERY_STATUS);
        if service.is_null() {
            let code = GetLastError();
            CloseServiceHandle(manager);
            return if code == ERROR_SERVICE_DOES_NOT_EXIST {
                Ok(None)
            } else {
                Err(code)
            };
        }

        let mut status: SERVICE_STATUS = std::mem::zeroed();
        let ok = QueryServiceStatus(service, &mut status);
        let error = if ok == 0 { Some(GetLastError()) } else { None };
        CloseServiceHandle(service);
        CloseServiceHandle(manager);

        match error {
            Some(code) => Err(code),
            None => Ok(Some(status.dwCurrentState)),
        }
    }
}

fn service_state_label(state: u32) -> &'static str {
    match state {
        SERVICE_RUNNING => "RUNNING",
        SERVICE_STOPPED => "STOPPED",
        SERVICE_START_PENDING => "START_PENDING",
        SERVICE_STOP_PENDING => "STOP_PENDING",
        SERVICE_CONTINUE_PENDING => "CONTINUE_PENDING",
        SERVICE_PAUSE_PENDING => "PAUSE_PENDING",
        SERVICE_PAUSED => "PAUSED",
        _ => "UNKNOWN",
    }
}

pub fn service_state() -> ServiceState {
    service_state_named(SERVICE_NAME)
}

fn service_state_named(name: &str) -> ServiceState {
    match query_service_status(name) {
        Ok(Some(state)) => ServiceState {
            installed: true,
            running: state == SERVICE_RUNNING,
            detail: format!("Служба {name}: {}", service_state_label(state)),
        },
        Ok(None) => ServiceState {
            installed: false,
            running: false,
            detail: format!("Служба {name} не установлена"),
        },
        // Fall back to `sc.exe` only when the SCM cannot be queried (for
        // example access denied). The ASCII state token is parsed from the raw
        // bytes so a Russian locale cannot break detection.
        Err(code) => service_state_from_sc(name, code),
    }
}

fn service_state_from_sc(name: &str, win32_error: u32) -> ServiceState {
    let output = match run_hidden("sc.exe", &["query", name]) {
        Ok(output) => output,
        Err(err) => {
            return ServiceState {
                installed: false,
                running: false,
                detail: format!("WinAPI error {win32_error}; {err}"),
            };
        }
    };

    let installed = output.status.success()
        && (contains_ascii_token(&output.stdout, name)
            || contains_ascii_token(&output.stdout, "SERVICE_NAME"));
    let running = installed && contains_ascii_token(&output.stdout, "RUNNING");

    ServiceState {
        installed,
        running,
        detail: if installed {
            output_text(&output).trim().to_string()
        } else {
            format!("Служба {name} не установлена")
        },
    }
}

/// Returns true when either the GUI service or the original Flowseal service is
/// running. Used before quick-launch/stop so the GUI never kills a process that
/// is owned by the Service Control Manager.
pub fn any_service_running() -> bool {
    service_state_named(SERVICE_NAME).running || service_state_named(LEGACY_SERVICE_NAME).running
}

/// Name of the service the GUI should start/stop, preferring the GUI service.
pub fn active_service_name() -> Option<&'static str> {
    let own = service_state_named(SERVICE_NAME);
    let legacy = service_state_named(LEGACY_SERVICE_NAME);
    if own.running {
        Some(SERVICE_NAME)
    } else if legacy.running {
        Some(LEGACY_SERVICE_NAME)
    } else if own.installed {
        Some(SERVICE_NAME)
    } else if legacy.installed {
        Some(LEGACY_SERVICE_NAME)
    } else {
        None
    }
}

pub fn stop_active_service() -> Result<()> {
    match active_service_name() {
        Some(LEGACY_SERVICE_NAME) => stop_service_named(LEGACY_SERVICE_NAME),
        _ => stop_service(),
    }
}

pub fn start_active_service() -> Result<()> {
    match active_service_name() {
        Some(LEGACY_SERVICE_NAME) => start_service_named(LEGACY_SERVICE_NAME),
        _ => start_service(),
    }
}

/// Finds the first process with one of the given executable names using a
/// Toolhelp snapshot. This replaces per-second `tasklist.exe` process spawns,
/// which were the main source of UI stalls while the window was being dragged.
fn find_process_pid(names: &[&str]) -> Option<u32> {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }

        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snapshot, &mut entry);
        let mut pid = None;
        while ok != 0 {
            let end = entry
                .szExeFile
                .iter()
                .position(|ch| *ch == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
            if names
                .iter()
                .any(|candidate| name.eq_ignore_ascii_case(candidate))
            {
                pid = Some(entry.th32ProcessID);
                break;
            }
            ok = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        pid
    }
}

pub fn winws_pid() -> Option<u32> {
    find_process_pid(&["winws2.exe"])
}

/// True when either the zapret 2 engine (`winws2.exe`) or the original zapret
/// engine (`winws.exe`) still holds the WinDivert driver open.
fn any_winws_process_running() -> bool {
    find_process_pid(&["winws.exe", "winws2.exe"]).is_some()
}

pub fn winws_running() -> bool {
    winws_pid().is_some()
}

/// Configuration discovered in an already installed service or a running
/// `winws2.exe`. Every field is optional so a failed probe never overwrites a
/// value the user set manually in the GUI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedService {
    pub service_name: String,
    pub service_installed: bool,
    pub service_running: bool,
    pub strategy_id: Option<String>,
    pub youtube_ws: Option<YoutubeWsMode>,
    pub game_filter: Option<GameFilterMode>,
    pub game_filter_tcp: Option<String>,
    pub game_filter_udp: Option<String>,
    pub ipset_mode: Option<IpsetMode>,
}

impl DetectedService {
    /// Stable key used to apply the synchronization only when the service
    /// configuration actually changed (instead of on every status poll).
    pub fn signature(&self) -> String {
        format!(
            "{}|{}|{:?}|{:?}|{}|{}|{:?}",
            self.service_name,
            self.strategy_id.as_deref().unwrap_or(""),
            self.youtube_ws,
            self.game_filter,
            self.game_filter_tcp.as_deref().unwrap_or(""),
            self.game_filter_udp.as_deref().unwrap_or(""),
            self.ipset_mode,
        )
    }

    pub fn apply_to(&self, settings: &mut Settings) {
        if let Some(id) = &self.strategy_id {
            settings.strategy = Some(id.clone());
        }
        if let Some(mode) = self.youtube_ws {
            settings.youtube_ws = mode;
        }
        if let Some(mode) = self.game_filter {
            settings.game_filter = mode;
        }
        if let Some(ports) = &self.game_filter_tcp {
            if settings::is_valid_ports(ports) {
                settings.game_filter_tcp = ports.clone();
            }
        }
        if let Some(ports) = &self.game_filter_udp {
            if settings::is_valid_ports(ports) {
                settings.game_filter_udp = ports.clone();
            }
        }
        if let Some(mode) = self.ipset_mode {
            settings.ipset_mode = mode;
        }
    }

    pub fn label(&self) -> String {
        let strategy = self
            .strategy_id
            .as_deref()
            .unwrap_or("стратегия не определена");
        if self.service_installed {
            format!("{} · {strategy}", self.service_name)
        } else if self.service_running {
            format!("процесс winws2 · {strategy}")
        } else {
            format!("winws2 · {strategy}")
        }
    }
}

#[derive(Clone)]
struct RegistryService {
    name: &'static str,
    image_path: Option<String>,
    strategy_value: Option<String>,
    installed: bool,
    running: bool,
}

fn registry_service(name: &'static str) -> Option<RegistryService> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm
        .open_subkey_with_flags(
            format!(r"System\CurrentControlSet\Services\{name}"),
            KEY_READ,
        )
        .ok()?;

    let image_path = key.get_value::<String, _>("ImagePath").ok();
    // The official value wins because `service.bat` writes the `.bat` stem
    // there. The GUI value covers services installed by older GUI builds.
    let strategy_value = key
        .get_value::<String, _>(FLOWSEAL_STRATEGY_VALUE)
        .ok()
        .or_else(|| key.get_value::<String, _>(GUI_STRATEGY_VALUE).ok())
        .filter(|value| !value.trim().is_empty());

    let running = query_service_status(name).ok().flatten() == Some(SERVICE_RUNNING);

    Some(RegistryService {
        name,
        image_path,
        strategy_value,
        installed: true,
        running,
    })
}

/// Reads the installed/running service (preferring a running one) or, when no
/// service exists, a directly started `winws2.exe`.
pub fn detect_active(
    paths: &AppPaths,
    strategies_list: &[Strategy],
    process_running: bool,
) -> Option<DetectedService> {
    // Only a service or process that belongs to this installation root may
    // drive the GUI settings. A `zapret`/`zapret2` service installed by another
    // copy (for example the official distribution in a different folder)
    // describes that copy's command line and must not overwrite the local
    // defaults.
    let own = registry_service(SERVICE_NAME).filter(|service| {
        service_root(service)
            .is_some_and(|root| same_installation_root(&root, &paths.root))
    });
    let legacy = registry_service(LEGACY_SERVICE_NAME).filter(|service| {
        service_root(service)
            .is_some_and(|root| same_installation_root(&root, &paths.root))
    });

    // A running service is the source of truth. When none is running but a
    // winws2.exe process exists, its command line beats an installed-but-
    // stopped service because it describes what is actually active right now.
    let running = if own.as_ref().is_some_and(|service| service.running) {
        own.clone()
    } else if legacy.as_ref().is_some_and(|service| service.running) {
        legacy.clone()
    } else {
        None
    };

    if let Some(service) = running {
        return Some(detect_from_image_path(
            service.name,
            service.installed,
            service.running,
            service.strategy_value,
            service.image_path.as_deref(),
            strategies_list,
            paths,
        ));
    }

    if process_running {
        if let Some(pid) = winws_pid() {
            if let Some(command_line) = winws_process_command_line(pid) {
                let (exe, args) = split_image_path(&command_line);
                let root = root_from_exe(exe.as_deref()).unwrap_or_else(|| paths.root.clone());
                if same_installation_root(&root, &paths.root) {
                    return Some(detect_from_args(
                        "winws2.exe",
                        false,
                        true,
                        None,
                        &args,
                        Some(&root),
                        strategies_list,
                        paths,
                    ));
                }
            }
        }
    }

    let installed = own.or(legacy);
    installed.map(|service| {
        detect_from_image_path(
            service.name,
            service.installed,
            service.running,
            service.strategy_value,
            service.image_path.as_deref(),
            strategies_list,
            paths,
        )
    })
}

fn detect_from_image_path(
    service_name: &str,
    installed: bool,
    running: bool,
    strategy_value: Option<String>,
    image_path: Option<&str>,
    strategies_list: &[Strategy],
    paths: &AppPaths,
) -> DetectedService {
    let (exe, args) = image_path
        .map(split_image_path)
        .unwrap_or((None, Vec::new()));
    let root = root_from_exe(exe.as_deref()).unwrap_or_else(|| paths.root.clone());

    detect_from_args(
        service_name,
        installed,
        running,
        strategy_value,
        &args,
        Some(&root),
        strategies_list,
        paths,
    )
}

#[allow(clippy::too_many_arguments)]
fn detect_from_args(
    service_name: &str,
    installed: bool,
    running: bool,
    strategy_value: Option<String>,
    args: &[String],
    root: Option<&Path>,
    strategies_list: &[Strategy],
    paths: &AppPaths,
) -> DetectedService {
    let (youtube_ws, game_filter, game_filter_tcp, game_filter_udp) = parse_runtime_args(args);
    let ipset_mode = root.and_then(ipset_mode_for_root);

    let strategy_id = strategy_value
        .as_deref()
        .and_then(|value| resolve_strategy_id(value, strategies_list))
        .or_else(|| {
            match_strategy(
                args,
                root.unwrap_or(&paths.root),
                strategies_list,
                youtube_ws,
                game_filter,
                game_filter_tcp.as_deref(),
                game_filter_udp.as_deref(),
            )
        });

    DetectedService {
        service_name: service_name.to_string(),
        service_installed: installed,
        service_running: running,
        strategy_id,
        youtube_ws,
        game_filter,
        game_filter_tcp,
        game_filter_udp,
        ipset_mode,
    }
}

fn resolve_strategy_id(value: &str, strategies_list: &[Strategy]) -> Option<String> {
    let value = value.trim();
    let value = value
        .strip_suffix(".bat")
        .or_else(|| value.strip_suffix(".BAT"))
        .unwrap_or(value);
    strategies_list
        .iter()
        .find(|strategy| {
            strategy.id.eq_ignore_ascii_case(value) || strategy.name.eq_ignore_ascii_case(value)
        })
        .map(|strategy| strategy.id.clone())
}

fn split_image_path(command_line: &str) -> (Option<PathBuf>, Vec<String>) {
    let lower = command_line.to_ascii_lowercase();
    if let Some(index) = lower.find("winws2.exe") {
        let end = index + "winws2.exe".len();
        let exe = command_line[..end].trim().trim_matches('"').to_string();
        let rest = command_line[end..].trim_start_matches(['"', ' ', '\t']);
        (
            Some(PathBuf::from(exe)),
            strategies::split_windows_args(rest),
        )
    } else {
        let args = strategies::split_windows_args(command_line);
        let exe = args.first().map(PathBuf::from);
        (exe, args.into_iter().skip(1).collect())
    }
}

fn root_from_exe(exe: Option<&Path>) -> Option<PathBuf> {
    let bin = exe?.parent()?;
    bin.parent().map(Path::to_path_buf)
}

/// Root directory of the installation a service was registered from, derived
/// from its `ImagePath` (`<root>\bin\winws2.exe`).
fn service_root(service: &RegistryService) -> Option<PathBuf> {
    let (exe, _) = split_image_path(service.image_path.as_deref()?);
    root_from_exe(exe.as_deref())
}

/// Case-insensitive, separator-agnostic comparison of two installation roots.
fn same_installation_root(left: &Path, right: &Path) -> bool {
    fn normalize(path: &Path) -> String {
        let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let mut text = resolved.display().to_string().replace('/', "\\");
        if let Some(stripped) = text.strip_prefix(r"\\?\") {
            text = stripped.to_string();
        }
        text.trim_end_matches('\\').to_ascii_lowercase()
    }

    normalize(left) == normalize(right)
}

fn ipset_mode_for_root(root: &Path) -> Option<IpsetMode> {
    let text = std::fs::read_to_string(root.join("lists").join("ipset-all.txt")).ok()?;
    Some(settings::parse_ipset_mode(&text))
}

fn parse_runtime_args(
    args: &[String],
) -> (
    Option<YoutubeWsMode>,
    Option<GameFilterMode>,
    Option<String>,
    Option<String>,
) {
    // Without a command line the service configuration is unknown; returning
    // `None` keeps the GUI from resetting the user's modes to defaults.
    if args.is_empty() {
        return (None, None, None, None);
    }

    let youtube_ws = parse_youtube_ws_mode(args);

    let (tcp_filter, udp_filter) = game_filter_filters(args);

    let tcp_enabled = tcp_filter
        .as_deref()
        .is_some_and(|value| value.trim() != "12");
    let udp_enabled = udp_filter
        .as_deref()
        .is_some_and(|value| value.trim() != "12");
    let game_filter = match (tcp_enabled, udp_enabled) {
        (false, false) => Some(GameFilterMode::Disabled),
        (true, true) => Some(GameFilterMode::TcpUdp),
        (true, false) => Some(GameFilterMode::Tcp),
        (false, true) => Some(GameFilterMode::Udp),
    };

    let tcp_range = tcp_filter.filter(|value| value.trim() != "12");
    let udp_range = udp_filter.filter(|value| value.trim() != "12");

    (youtube_ws, game_filter, tcp_range, udp_range)
}

/// Detects the YouTube WS mode from the dedicated `GooglevideoWS` profile.
///
/// The mode-specific action must only be searched inside that profile. A global
/// substring search over the whole command line is wrong because several
/// strategies (for example `general (ALT9)` and `general (ALT14)`) contain the
/// exact `multidisorder:pos=1,sld+2,midsld+2,endhost-3` string in their own
/// profiles. That made an installed `ws-disorder` service look like
/// `ws-disorder2` on every status poll.
fn parse_youtube_ws_mode(args: &[String]) -> Option<YoutubeWsMode> {
    // No `GooglevideoWS` profile means the feature is off in this command line.
    let Some(profile) = youtube_ws_profile(args) else {
        return Some(YoutubeWsMode::Disabled);
    };

    let joined = profile.join(" ").to_ascii_lowercase();
    if joined.contains("fake:blob=gz") {
        Some(YoutubeWsMode::WsFake)
    } else if joined.contains("multidisorder:pos=1,sld+2,midsld+2,endhost-3") {
        Some(YoutubeWsMode::WsDisorder2)
    } else if joined.contains("multidisorder:pos=1,midsld-1") {
        Some(YoutubeWsMode::WsDisorder)
    } else {
        // A `GooglevideoWS` profile without a recognized action: leave the UI
        // value untouched instead of guessing a mode.
        None
    }
}

/// Returns the arguments of the `--name=GooglevideoWS` profile, up to the next
/// `--new`. Profiles are emitted by `youtube_ws_fragments` only.
fn youtube_ws_profile(args: &[String]) -> Option<&[String]> {
    let start = args
        .iter()
        .position(|arg| arg.eq_ignore_ascii_case("--name=GooglevideoWS"))?;
    let profile = &args[start..];
    let end = profile
        .iter()
        .position(|arg| arg.eq_ignore_ascii_case("--new"))
        .unwrap_or(profile.len());
    Some(&profile[..end])
}

fn game_filter_filters(args: &[String]) -> (Option<String>, Option<String>) {
    let mut tcp = None;
    let mut udp = None;
    let mut segment = Vec::new();

    for arg in args {
        if arg == "--new" {
            inspect_game_filter_segment(&segment, &mut tcp, &mut udp);
            segment.clear();
        } else {
            segment.push(arg.clone());
        }
    }
    inspect_game_filter_segment(&segment, &mut tcp, &mut udp);

    (tcp, udp)
}

fn inspect_game_filter_segment(
    segment: &[String],
    tcp: &mut Option<String>,
    udp: &mut Option<String>,
) {
    let name = segment
        .iter()
        .find_map(|arg| arg.strip_prefix("--name="))
        .map(str::trim);
    match name {
        Some(name) if name.eq_ignore_ascii_case("GameFilter TCP") => {
            if let Some(value) = segment
                .iter()
                .find_map(|arg| arg.strip_prefix("--filter-tcp="))
            {
                *tcp = Some(value.to_string());
            }
        }
        Some(name) if name.eq_ignore_ascii_case("GameFilter UDP") => {
            if let Some(value) = segment
                .iter()
                .find_map(|arg| arg.strip_prefix("--filter-udp="))
            {
                *udp = Some(value.to_string());
            }
        }
        _ => {}
    }
}

fn match_strategy(
    args: &[String],
    root: &Path,
    strategies_list: &[Strategy],
    youtube_ws: Option<YoutubeWsMode>,
    game_filter: Option<GameFilterMode>,
    game_filter_tcp: Option<&str>,
    game_filter_udp: Option<&str>,
) -> Option<String> {
    if args.is_empty() {
        return None;
    }

    let runtime_settings = Settings {
        game_filter: game_filter.unwrap_or_default(),
        game_filter_tcp: game_filter_tcp.unwrap_or("1024-65535").to_string(),
        game_filter_udp: game_filter_udp.unwrap_or("1024-65535").to_string(),
        youtube_ws: youtube_ws.unwrap_or_default(),
        ..Settings::default()
    };
    let expected_paths = AppPaths::from_root(root.to_path_buf());
    let target = normalized_args(args);

    for strategy in strategies_list {
        let expected = normalized_args(&strategy.args(&expected_paths, &runtime_settings));
        if expected == target {
            return Some(strategy.id.clone());
        }
    }
    None
}

fn normalized_args(args: &[String]) -> Vec<String> {
    args.iter()
        .filter(|arg| arg.as_str() != "--chdir" && !arg.starts_with("--chdir="))
        .map(|arg| normalize_arg(arg))
        .collect()
}

fn normalize_arg(arg: &str) -> String {
    const PATH_OPTIONS: [&str; 5] = [
        "--lua-init=@",
        "--hostlist=",
        "--hostlist-exclude=",
        "--ipset=",
        "--ipset-exclude=",
    ];
    for prefix in PATH_OPTIONS {
        if let Some(path) = arg.strip_prefix(prefix) {
            let name = path
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or(path)
                .to_ascii_lowercase();
            return format!("{prefix}{name}");
        }
    }
    arg.to_ascii_lowercase()
}

fn winws_process_command_line(pid: u32) -> Option<String> {
    use std::sync::{Mutex, OnceLock};

    static CACHE: OnceLock<Mutex<Option<(u32, String)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((cached_pid, line)) = guard.as_ref() {
            if *cached_pid == pid {
                return Some(line.clone());
            }
        }
    }

    let script = "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; \
                  Get-CimInstance Win32_Process -Filter \"name='winws2.exe'\" | \
                  Select-Object -First 1 -ExpandProperty CommandLine";
    let output = run_hidden(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script,
        ],
    )
    .ok()?;

    let text = String::from_utf8_lossy(&output.stdout)
        .trim_matches(|ch| ch == '\r' || ch == '\n' || ch == '\0' || ch == ' ')
        .to_string();
    if text.is_empty() {
        return None;
    }

    if let Ok(mut guard) = cache.lock() {
        *guard = Some((pid, text.clone()));
    }
    Some(text)
}

pub fn snapshot() -> StatusSnapshot {
    let own = service_state_named(SERVICE_NAME);
    let legacy = service_state_named(LEGACY_SERVICE_NAME);
    let (service, service_name) = if own.running {
        (own, SERVICE_NAME)
    } else if legacy.running {
        (legacy, LEGACY_SERVICE_NAME)
    } else if own.installed {
        (own, SERVICE_NAME)
    } else if legacy.installed {
        (legacy, LEGACY_SERVICE_NAME)
    } else {
        (own, "")
    };
    let process_running = winws_running();
    StatusSnapshot {
        elevated: is_elevated(),
        service_installed: service.installed,
        service_running: service.running,
        process_running,
        service_detail: service.detail,
        service_name: service_name.to_string(),
    }
}

/// Handle to a directly started `winws2.exe`.
///
/// The OS process handle is kept alive (instead of dropping the `Child`) so the
/// auto-tester can wait until Windows has fully torn the process down before it
/// starts the next strategy. `cygwin1.dll` and `WinDivert64.sys` release their
/// resources asynchronously; starting too early makes the new process exit with
/// `STATUS_DLL_INIT_FAILED` (`0xC0000142`).
pub struct DirectProcess {
    child: Child,
}

impl DirectProcess {
    /// Kills the process and blocks until Windows reports that it has exited.
    pub fn stop_and_wait(&mut self) -> Result<bool> {
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.wait();
            return Ok(false);
        }

        let result = stop_direct();
        // `stop_direct` refuses to touch a service-owned engine. In that case
        // (or when `taskkill` failed) terminate the child we own ourselves so
        // `wait` can never block forever on a still-running process.
        if result.is_err() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        result
    }
}

/// Starts winws2 directly in a hidden window. Used for quick launch and by the
/// strategy auto-tester.
pub fn start_direct(
    paths: &AppPaths,
    strategy: &Strategy,
    settings: &Settings,
) -> Result<DirectProcess> {
    if !is_elevated() {
        bail!("требуются права администратора");
    }
    if !paths.is_installed() {
        bail!("{} не найден", paths.winws().display());
    }
    if any_service_running() {
        bail!("служба zapret/zapret2 запущена; остановите её перед быстрым запуском");
    }
    if winws_running() {
        bail!("winws2.exe уже запущен");
    }

    // Every Flowseal launcher calls `service.bat load_user_lists` before it
    // starts winws2. Without those files winws2 aborts while registering the
    // `-user` hostlists/ipsets referenced by the strategy.
    assets::ensure_user_lists(paths)?;

    let args = strategy.args(paths, settings);
    if args.is_empty() {
        bail!("в стратегии нет аргументов winws2");
    }

    start_direct_attempt(paths, &args, true)
}

fn start_direct_attempt(
    paths: &AppPaths,
    args: &[String],
    allow_retry: bool,
) -> Result<DirectProcess> {
    let mut child = Command::new(paths.winws())
        .args(args)
        .current_dir(&paths.bin)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .with_context(|| format!("не удалось запустить {}", paths.winws().display()))?;

    // Keep winws2 output in memory instead of a `winws2.log` file in the
    // program root. The readers keep draining both pipes so the child can
    // never block on a full buffer; only the tail is retained.
    let stdout_reader = child.stdout.take().map(spawn_output_reader);
    let stderr_reader = child.stderr.take().map(spawn_output_reader);

    // Give the engine a moment to initialize. If it dies immediately, surface
    // the real stderr/stdout instead of returning a PID that vanishes.
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                // A transient DLL init failure means the previous strategy is
                // still releasing cygwin/WinDivert. Reap the dead process,
                // pause briefly and retry the strategy exactly once.
                if allow_retry && is_dll_init_failed(&status) {
                    let _ = child.wait();
                    let _ = join_output(stdout_reader);
                    let _ = join_output(stderr_reader);
                    std::thread::sleep(Duration::from_millis(500));
                    return start_direct_attempt(paths, args, false);
                }
                let output =
                    format_process_output(&join_output(stdout_reader), &join_output(stderr_reader));
                let details = if output.is_empty() {
                    "Вывод пуст — проверьте bin/WinDivert64.sys, антивирус и права администратора."
                        .to_string()
                } else {
                    format!("\nВывод winws2:\n{output}")
                };
                let _ = child.wait();
                bail!(
                    "winws2.exe сразу завершился ({status}).{details}\nАргументы: {}",
                    summarize_args(args)
                );
            }
            Ok(None) if started.elapsed() >= STARTUP_GRACE => break,
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                bail!("не удалось дождаться запуска winws2.exe: {err}");
            }
        }
    }

    Ok(DirectProcess { child })
}

/// Largest tail of a child's combined output kept in memory for error reports.
const MAX_OUTPUT_BYTES: usize = 16 * 1024;

/// Drains a child stdout/stderr pipe on a background thread and returns the
/// last [`MAX_OUTPUT_BYTES`] bytes. Draining prevents the child from blocking
/// on a full pipe while it runs normally.
fn spawn_output_reader<R>(mut reader: R) -> std::thread::JoinHandle<Vec<u8>>
where
    R: std::io::Read + Send + 'static,
{
    std::thread::spawn(move || {
        let mut tail = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => {
                    tail.extend_from_slice(&chunk[..read]);
                    if tail.len() > MAX_OUTPUT_BYTES {
                        let excess = tail.len() - MAX_OUTPUT_BYTES;
                        tail.drain(..excess);
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        tail
    })
}

fn join_output(handle: Option<std::thread::JoinHandle<Vec<u8>>>) -> Vec<u8> {
    handle
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default()
}

fn format_process_output(stdout: &[u8], stderr: &[u8]) -> String {
    let mut text = decode_console(stdout);
    let errors = decode_console(stderr);
    if !errors.trim().is_empty() {
        if !text.trim().is_empty() {
            text.push('\n');
        }
        text.push_str(&errors);
    }

    let text = text.trim();
    const MAX_CHARS: usize = 1600;
    let count = text.chars().count();
    if count <= MAX_CHARS {
        text.to_string()
    } else {
        let tail: String = text.chars().skip(count - MAX_CHARS).collect();
        format!("…{tail}")
    }
}

fn summarize_args(args: &[String]) -> String {
    let text = args.join(" ");
    const MAX_CHARS: usize = 700;
    if text.chars().count() <= MAX_CHARS {
        text
    } else {
        let head: String = text.chars().take(MAX_CHARS).collect();
        format!("{head}…")
    }
}

/// Stops a directly launched winws2 process. Refuses to touch a service-owned
/// process so the service manager remains in control.
pub fn stop_direct() -> Result<bool> {
    if any_service_running() {
        bail!("служба zapret/zapret2 запущена; используйте остановку службы");
    }
    if !winws_running() {
        return Ok(false);
    }
    let output = run_hidden("taskkill.exe", &["/IM", "winws2.exe", "/F"])?;
    if !output.status.success() {
        bail!(
            "taskkill завершился с ошибкой: {}",
            output_text(&output).trim()
        );
    }
    Ok(true)
}

pub fn wait_for_process_exit(timeout: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < timeout {
        if !winws_running() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    !winws_running()
}

pub fn install(paths: &AppPaths, strategy: &Strategy, settings: &Settings) -> Result<String> {
    if !is_elevated() {
        bail!("для установки службы требуются права администратора");
    }
    if !paths.is_installed() {
        bail!("{} не найден", paths.winws().display());
    }

    let args = strategy.args(paths, settings);
    if args.is_empty() {
        bail!("у выбранной стратегии нет аргументов winws2");
    }

    assets::ensure_user_lists(paths)?;

    // Remove old copies first. A service registered by an older GUI build
    // (`zapret2`) and a service installed by the original Flowseal
    // `service.bat` (`zapret`) must both be gone before the new service is
    // created; the official one keeps WinDivert busy otherwise.
    remove_service_named(SERVICE_NAME);
    remove_service_named(LEGACY_SERVICE_NAME);
    let _ = wait_for_process_exit(Duration::from_secs(3));

    // `--chdir` without a value makes winws2 switch to its own directory, which
    // matches the working directory used by a quick launch.
    let mut bin_path = format!("\"{}\" --chdir", paths.winws().display());
    for arg in &args {
        bin_path.push(' ');
        bin_path.push_str(&quote_windows_arg(arg));
    }

    // Register under the same name, display name, start type and description
    // as Flowseal `service.bat` (`:service_install`).
    let create = run_hidden(
        "sc.exe",
        &[
            "create",
            SERVICE_NAME,
            "binPath=",
            &bin_path,
            "DisplayName=",
            "zapret",
            "start=",
            "auto",
        ],
    )?;
    if !create.status.success() {
        bail!(
            "sc create завершился с ошибкой: {}",
            output_text(&create).trim()
        );
    }

    let _ = run_hidden(
        "sc.exe",
        &[
            "description",
            SERVICE_NAME,
            "Zapret DPI bypass software",
        ],
    );

    // Remember which strategy was installed, mirroring the official scripts.
    let _ = save_installed_strategy(&strategy.id);

    let start = run_hidden("sc.exe", &["start", SERVICE_NAME])?;
    // sc start often returns 1056 (already running) or a delayed state; poll
    // the real state instead of trusting the exit code alone.
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(8) {
        let state = service_state();
        if state.running {
            return Ok(format!(
                "служба {SERVICE_NAME} установлена и запущена: {}",
                strategy.name
            ));
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    let detail = output_text(&start);
    bail!(
        "служба создана, но не перешла в состояние RUNNING. {}",
        detail.trim()
    )
}

pub fn start_service() -> Result<()> {
    start_service_named(SERVICE_NAME)
}

fn start_service_named(name: &str) -> Result<()> {
    if !is_elevated() {
        bail!("требуются права администратора");
    }
    let output = run_hidden("sc.exe", &["start", name])?;
    if !output.status.success() && !service_state_named(name).running {
        bail!(
            "sc start завершился с ошибкой: {}",
            output_text(&output).trim()
        );
    }
    Ok(())
}

pub fn stop_service() -> Result<()> {
    stop_service_named(SERVICE_NAME)
}

fn stop_service_named(name: &str) -> Result<()> {
    if !is_elevated() {
        bail!("требуются права администратора");
    }
    if !service_state_named(name).installed {
        return Ok(());
    }
    let output = run_hidden("sc.exe", &["stop", name])?;
    if !output.status.success() && service_state_named(name).running {
        bail!(
            "sc stop завершился с ошибкой: {}",
            output_text(&output).trim()
        );
    }

    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(8) {
        if !service_state_named(name).running {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    bail!("служба не остановилась за отведённое время")
}

/// Stops and removes both the standard service (`zapret`, shared with the
/// original Flowseal `service.bat`) and the service used by older GUI builds
/// (`zapret2`). Registry leftovers and the WinDivert driver are cleaned up the
/// same way as Flowseal's "2. Remove Services" menu item.
pub fn delete_service() -> Result<()> {
    if !is_elevated() {
        bail!("требуются права администратора");
    }

    let own = service_state_named(SERVICE_NAME);
    let legacy = service_state_named(LEGACY_SERVICE_NAME);
    let had_service = own.installed || legacy.installed;

    if own.installed {
        let _ = stop_service_named(SERVICE_NAME);
    }
    if legacy.installed {
        let _ = stop_service_named(LEGACY_SERVICE_NAME);
    }
    if had_service {
        let _ = wait_for_process_exit(Duration::from_secs(5));
    }

    let mut errors = Vec::new();
    for name in [SERVICE_NAME, LEGACY_SERVICE_NAME] {
        if !service_state_named(name).installed {
            continue;
        }
        match run_hidden("sc.exe", &["delete", name]) {
            Ok(output) => {
                if !output.status.success() && service_state_named(name).installed {
                    errors.push(format!("{name}: {}", output_text(&output).trim()));
                }
            }
            Err(err) => errors.push(format!("{name}: {err}")),
        }
    }

    // The service key keeps the selected strategy in both value names. Remove
    // them explicitly because a partially deleted service key can survive
    // `sc delete`.
    for name in [SERVICE_NAME, LEGACY_SERVICE_NAME] {
        if let Err(err) = delete_registry_value(name, FLOWSEAL_STRATEGY_VALUE) {
            errors.push(format!("реестр {name}: {err}"));
        }
        if let Err(err) = delete_registry_value(name, GUI_STRATEGY_VALUE) {
            errors.push(format!("реестр {name}: {err}"));
        }
    }

    // WinDivert is a kernel driver service created on demand by winws. Only
    // unload it when no engine process keeps it open, so a standalone launch is
    // never broken by deleting the service from under it.
    if !any_winws_process_running() {
        for driver in ["WinDivert", "WinDivert14"] {
            let _ = unload_driver(driver);
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        bail!("{}", errors.join("; "))
    }
}

fn delete_registry_value(service: &str, value_name: &str) -> Result<()> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let path = format!(r"System\CurrentControlSet\Services\{service}");
    let key = match hklm.open_subkey_with_flags(&path, winreg::enums::KEY_SET_VALUE) {
        Ok(key) => key,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err).with_context(|| format!("не удалось открыть HKLM\\{path}")),
    };
    match key.delete_value(value_name) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err).with_context(|| format!("не удалось удалить {value_name}")),
    }
}

/// Stops and deletes a WinDivert kernel driver service. Failures are ignored by
/// the caller: the driver may legitimately be in use by another bypass tool.
fn unload_driver(name: &str) -> Result<()> {
    if !service_state_named(name).installed {
        return Ok(());
    }

    let _ = run_hidden("sc.exe", &["stop", name]);
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(3) {
        match query_service_status(name) {
            Ok(None) | Ok(Some(SERVICE_STOPPED)) => break,
            _ => std::thread::sleep(Duration::from_millis(150)),
        }
    }

    let output = run_hidden("sc.exe", &["delete", name])?;
    if !output.status.success() && service_state_named(name).installed {
        bail!("{name}: {}", output_text(&output).trim());
    }
    Ok(())
}

/// Writes the installed strategy into the standard service key. The Flowseal
/// value must contain the `.bat` file stem (that is what `service.bat`'s status
/// screen displays); the GUI value stores the same id as a fallback. The service
/// id is the `.bat` stem, so both values match.
fn save_installed_strategy(strategy: &str) -> Result<()> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm.open_subkey_with_flags(
        format!(r"System\CurrentControlSet\Services\{SERVICE_NAME}"),
        winreg::enums::KEY_SET_VALUE,
    )?;
    key.set_value(FLOWSEAL_STRATEGY_VALUE, &strategy)?;
    key.set_value(GUI_STRATEGY_VALUE, &strategy)?;
    Ok(())
}

/// Stops and removes a service if it exists, waiting until the Service Control
/// Manager has fully forgotten it. Recreating a service whose key is still
/// marked for deletion fails with error 1072/1073, which would break an
/// in-place migration from the official `zapret` service.
fn remove_service_named(name: &str) {
    if !service_state_named(name).installed {
        return;
    }
    let _ = stop_service_named(name);
    let _ = run_hidden("sc.exe", &["delete", name]);

    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(6) {
        if !service_state_named(name).installed {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Applies the standard Windows command-line quoting rules to a single arg.
pub fn quote_windows_arg(arg: &str) -> String {
    if arg.is_empty() {
        return "\"\"".to_string();
    }
    if !arg.chars().any(|ch| ch.is_whitespace() || ch == '"') {
        return arg.to_string();
    }

    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => {
                backslashes += 1;
                out.push('\\');
            }
            '"' => {
                out.push_str(&"\\".repeat(backslashes + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                backslashes = 0;
                out.push(ch);
            }
        }
    }
    // Backslashes that precede the closing quote must be doubled as well.
    out.push_str(&"\\".repeat(backslashes));
    out.push('"');
    out
}

pub fn open_path(path: &Path) -> Result<()> {
    let mut command = Command::new("explorer.exe");
    command
        .arg(path)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .with_context(|| format!("не удалось открыть {}", path.display()))?;
    Ok(())
}

/// Opens an external URL in the default browser. `rundll32` uses the shell
/// association without spawning a visible console window.
pub fn open_url(url: &str) -> Result<()> {
    let mut command = Command::new("rundll32.exe");
    command
        .arg("url.dll,FileProtocolHandler")
        .arg(url)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .with_context(|| format!("не удалось открыть {url}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_flowseal_service_names_and_registry_values() {
        assert_eq!(SERVICE_NAME, "zapret");
        assert_eq!(LEGACY_SERVICE_NAME, "zapret2");
        assert_eq!(FLOWSEAL_STRATEGY_VALUE, "zapret-discord-youtube");
    }

    #[test]
    fn quotes_arguments() {
        assert_eq!(quote_windows_arg("--new"), "--new");
        assert_eq!(
            quote_windows_arg("--name=Domain Quic"),
            "\"--name=Domain Quic\""
        );
        assert_eq!(
            quote_windows_arg(r#"--lua-init=@C:\Some Folder\x.lua"#),
            r#""--lua-init=@C:\Some Folder\x.lua""#
        );
        assert_eq!(
            quote_windows_arg(r"C:\Some Folder\"),
            r#""C:\Some Folder\\""#
        );
    }

    #[test]
    fn splits_service_image_path() {
        let (exe, args) = split_image_path(
            r#""C:\Apps\zapret\bin\winws2.exe" --chdir --name="GameFilter TCP" --filter-tcp=12"#,
        );
        assert_eq!(exe, Some(PathBuf::from(r"C:\Apps\zapret\bin\winws2.exe")));
        assert_eq!(args[0], "--chdir");
        assert_eq!(args[1], "--name=GameFilter TCP");
        assert_eq!(args[2], "--filter-tcp=12");
    }

    #[test]
    fn unknown_command_line_does_not_override_modes() {
        let (youtube, game, tcp, udp) = parse_runtime_args(&[]);
        assert_eq!(youtube, None);
        assert_eq!(game, None);
        assert_eq!(tcp, None);
        assert_eq!(udp, None);
    }

    #[test]
    fn detects_youtube_ws_and_game_filter_modes() {
        let args = strategies::split_windows_args(
            r#"--chdir --wf-tcp-out=80,443,12 --wf-udp-out=443,12
               --name=GooglevideoWS --lua-desync=multidisorder:pos=1,sld+2,midsld+2,endhost-3:ip_id=zero
               --new --name="GameFilter TCP" --filter-tcp=2000-3000
               --new --name="GameFilter UDP" --filter-udp=12"#,
        );
        let (youtube, game, tcp, udp) = parse_runtime_args(&args);
        assert_eq!(youtube, Some(YoutubeWsMode::WsDisorder2));
        assert_eq!(game, Some(GameFilterMode::Tcp));
        assert_eq!(tcp.as_deref(), Some("2000-3000"));
        assert_eq!(udp, None);
    }

    #[test]
    fn ws_disorder_is_not_confused_with_strategy_body() {
        // Mirrors `general (ALT9)`/`general (ALT14)`: the strategy body uses the
        // same `multidisorder:pos=1,sld+2,...` action, but the active YouTube WS
        // profile is plain `ws-disorder`.
        let args = strategies::split_windows_args(
            r#"--chdir --wf-tcp-out=80,443,12
               --name="Googlevideo" --lua-desync=multidisorder:pos=1,sld+2,midsld+2,endhost-3:ip_id=zero
               --new
               --name=GooglevideoWS --lua-desync=multidisorder:pos=1,midsld-1:ip_id=zero
               --new
               --name="Domain Quic" --filter-udp=443"#,
        );
        let (youtube, _, _, _) = parse_runtime_args(&args);
        assert_eq!(youtube, Some(YoutubeWsMode::WsDisorder));
    }

    #[test]
    fn detects_disabled_youtube_ws_without_profile() {
        let args = strategies::split_windows_args(
            r#"--chdir --wf-tcp-out=80,443,12
               --name="Googlevideo" --hostlist-domains=googlevideo.com --new"#,
        );
        let (youtube, _, _, _) = parse_runtime_args(&args);
        assert_eq!(youtube, Some(YoutubeWsMode::Disabled));
    }

    #[test]
    fn generated_ws_disorder_args_are_detected_as_ws_disorder() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let paths = AppPaths::from_root(root);
        if !paths.is_installed() {
            return;
        }

        let mut settings = Settings::default();
        settings.youtube_ws = YoutubeWsMode::WsDisorder;

        for id in ["general (ALT9)", "general (ALT14)"] {
            let bat = root.join(format!("{id}.bat"));
            if !bat.is_file() {
                continue;
            }
            let strategy = strategies::parse_file(&bat).expect("strategy was not parsed");
            let args = strategy.args(&paths, &settings);
            let (youtube, _, _, _) = parse_runtime_args(&args);
            assert_eq!(youtube, Some(YoutubeWsMode::WsDisorder), "{id}");
        }
    }

    #[test]
    fn compares_installation_roots_case_insensitively() {
        assert!(same_installation_root(
            Path::new(r"C:\Apps\Zapret"),
            Path::new(r"c:\apps\zapret\")
        ));
        assert!(!same_installation_root(
            Path::new(r"C:\Apps\Zapret"),
            Path::new(r"C:\Other\Zapret")
        ));
    }

    #[test]
    fn matches_strategy_from_expanded_arguments() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let paths = AppPaths::from_root(root);
        if !paths.is_installed() {
            return;
        }
        let strategies_list = strategies::discover(&paths);
        let strategy = strategies_list
            .iter()
            .find(|strategy| strategy.id == "general (ALT11)")
            .expect("general (ALT11) was not parsed");

        let runtime = Settings::default();
        let mut args = strategy.args(&paths, &runtime);
        args.insert(0, "--chdir".to_string());

        let matched = match_strategy(
            &args,
            root,
            &strategies_list,
            Some(runtime.youtube_ws),
            Some(runtime.game_filter),
            None,
            None,
        );
        assert_eq!(matched.as_deref(), Some("general (ALT11)"));
    }
}
