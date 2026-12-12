use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::AppPaths;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GameFilterMode {
    #[default]
    Disabled,
    TcpUdp,
    Tcp,
    Udp,
}

impl GameFilterMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Выключен",
            Self::TcpUdp => "TCP + UDP",
            Self::Tcp => "TCP",
            Self::Udp => "UDP",
        }
    }
}

/// Flowseal 2.0.0 `YouTube WS` modes. The serialized names match
/// `utils/youtube_ws.enabled` (`mode=...`) and `service.bat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum YoutubeWsMode {
    #[serde(rename = "disabled")]
    Disabled,
    #[serde(rename = "ws-fake")]
    WsFake,
    #[default]
    #[serde(rename = "ws-disorder")]
    WsDisorder,
    #[serde(rename = "ws-disorder2")]
    WsDisorder2,
}

impl YoutubeWsMode {
    pub const ALL: [Self; 4] = [
        Self::Disabled,
        Self::WsFake,
        Self::WsDisorder,
        Self::WsDisorder2,
    ];

    pub fn label(self) -> &'static str {
        self.as_str()
    }

    /// Value written to `utils/youtube_ws.enabled` and `settings.json`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::WsFake => "ws-fake",
            Self::WsDisorder => "ws-disorder",
            Self::WsDisorder2 => "ws-disorder2",
        }
    }
}

pub fn parse_youtube_ws_mode(text: &str) -> YoutubeWsMode {
    match text.trim().to_ascii_lowercase().as_str() {
        "ws-fake" | "ws_fake" => YoutubeWsMode::WsFake,
        "ws-disorder" | "ws_disorder" => YoutubeWsMode::WsDisorder,
        "ws-disorder2" | "ws_disorder2" => YoutubeWsMode::WsDisorder2,
        _ => YoutubeWsMode::Disabled,
    }
}

/// Reads the `mode=` line of `utils/youtube_ws.enabled` exactly like
/// `service.bat` `:youtube_ws_status`. A missing file is handled by the caller:
/// the official script then falls back to `ws-disorder`.
pub fn parse_youtube_ws_flag(text: &str) -> YoutubeWsMode {
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("mode") {
            return parse_youtube_ws_mode(value);
        }
    }
    YoutubeWsMode::Disabled
}

/// Missing or unknown values fall back to `disabled` instead of discarding the
/// whole settings file.
fn deserialize_youtube_ws<'de, D>(deserializer: D) -> std::result::Result<YoutubeWsMode, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<String>::deserialize(deserializer)?;
    Ok(value
        .as_deref()
        .map(parse_youtube_ws_mode)
        .unwrap_or_default())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IpsetMode {
    #[default]
    Loaded,
    None,
    Any,
}

impl IpsetMode {
    pub const ALL: [Self; 3] = [Self::Loaded, Self::None, Self::Any];

    pub fn label(self) -> &'static str {
        match self {
            Self::Loaded => "Загруженный список",
            Self::None => "Выключен",
            Self::Any => "Все адреса",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Loaded => "Использовать lists/ipset-all.txt",
            Self::None => "Исключить весь IPv4-диапазон из фильтра",
            Self::Any => "Фильтровать все IP-адреса",
        }
    }
}

/// Effective port switches passed to winws2 through `%GameFilterTCP%` etc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameFilterPorts {
    pub tcp: String,
    pub udp: String,
    pub combined: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub strategy: Option<String>,
    pub game_filter: GameFilterMode,
    pub game_filter_tcp: String,
    pub game_filter_udp: String,
    pub ipset_mode: IpsetMode,
    /// Flowseal `YouTube WS` additional profile (`disabled`, `ws-fake`, ...).
    #[serde(deserialize_with = "deserialize_youtube_ws")]
    pub youtube_ws: YoutubeWsMode,
    /// Last applied Discord fake (file name inside `bin/`).
    pub discord_fake: Option<String>,
    /// Last applied game fake (file name inside `bin/`).
    pub game_fake: Option<String>,
    /// What the window close button does. `Some(true)` hides to the tray,
    /// `Some(false)` quits immediately, `None` asks every time.
    pub close_to_tray: Option<bool>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            strategy: None,
            game_filter: GameFilterMode::Disabled,
            game_filter_tcp: "1024-65535".to_string(),
            game_filter_udp: "1024-65535".to_string(),
            ipset_mode: IpsetMode::Loaded,
            youtube_ws: YoutubeWsMode::WsDisorder,
            discord_fake: None,
            game_fake: None,
            close_to_tray: None,
        }
    }
}

impl Settings {
    pub fn load(paths: &AppPaths) -> Self {
        let mut settings = std::fs::read_to_string(&paths.settings_file)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .unwrap_or_else(|| Self::detect_legacy(paths));

        settings.sanitize();
        settings
    }

    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        if let Some(parent) = paths.settings_file.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("не удалось создать {}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(self)?;
        std::fs::write(&paths.settings_file, text).with_context(|| {
            format!(
                "не удалось записать настройки в {}",
                paths.settings_file.display()
            )
        })
    }

    /// Best-effort import of the official `utils/*.enabled` flags. Both files
    /// are optional: when neither exists the defaults apply, and the YouTube WS
    /// default is `ws-disorder` (the same fallback `service.bat` uses).
    fn detect_legacy(paths: &AppPaths) -> Self {
        let mut settings = Self::default();

        let youtube_flag = paths.utils.join("youtube_ws.enabled");
        if let Ok(text) = std::fs::read_to_string(&youtube_flag) {
            settings.youtube_ws = parse_youtube_ws_flag(&text);
        }

        let flag = paths.utils.join("game_filter.enabled");
        let Ok(text) = std::fs::read_to_string(&flag) else {
            return settings;
        };

        // The official script always writes `mode=`, `tcp=` and `udp=` lines,
        // so ranges must never imply a mode on their own.
        let mut mode = GameFilterMode::Disabled;
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            match key.as_str() {
                "mode" => {
                    mode = match value.to_ascii_lowercase().as_str() {
                        "all" | "tcp_udp" | "tcp+udp" => GameFilterMode::TcpUdp,
                        "tcp" => GameFilterMode::Tcp,
                        "udp" => GameFilterMode::Udp,
                        _ => GameFilterMode::Disabled,
                    };
                }
                "all" => mode = GameFilterMode::TcpUdp,
                "tcp" => {
                    if is_valid_ports(value) {
                        settings.game_filter_tcp = value.to_string();
                    }
                }
                "udp" => {
                    if is_valid_ports(value) {
                        settings.game_filter_udp = value.to_string();
                    }
                }
                _ => {}
            }
        }
        settings.game_filter = mode;
        settings
    }

    pub fn sanitize(&mut self) {
        if !is_valid_ports(&self.game_filter_tcp) {
            self.game_filter_tcp = "1024-65535".to_string();
        }
        if !is_valid_ports(&self.game_filter_udp) {
            self.game_filter_udp = "1024-65535".to_string();
        }
        if self.strategy.as_deref() == Some("") {
            self.strategy = None;
        }
    }

    pub fn game_filter_ports(&self) -> GameFilterPorts {
        // "12" is what service.bat uses for a disabled direction; port 12 is
        // never used by real traffic and keeps the winws2 command line valid.
        let tcp = match self.game_filter {
            GameFilterMode::Disabled | GameFilterMode::Udp => "12".to_string(),
            GameFilterMode::Tcp | GameFilterMode::TcpUdp => self.game_filter_tcp.clone(),
        };
        let udp = match self.game_filter {
            GameFilterMode::Disabled | GameFilterMode::Tcp => "12".to_string(),
            GameFilterMode::Udp | GameFilterMode::TcpUdp => self.game_filter_udp.clone(),
        };
        let combined = match self.game_filter {
            GameFilterMode::Disabled => "12".to_string(),
            GameFilterMode::Tcp => self.game_filter_tcp.clone(),
            GameFilterMode::Udp => self.game_filter_udp.clone(),
            GameFilterMode::TcpUdp => self.game_filter_tcp.clone(),
        };
        GameFilterPorts { tcp, udp, combined }
    }
}

pub fn is_valid_ports(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() {
        return false;
    }
    value.split(',').all(|part| {
        let part = part.trim();
        if part.is_empty() {
            return false;
        }
        if let Some((start, end)) = part.split_once('-') {
            let (Ok(start), Ok(end)) = (start.trim().parse::<u16>(), end.trim().parse::<u16>())
            else {
                return false;
            };
            start >= 1 && end >= start
        } else {
            matches!(part.parse::<u16>(), Ok(port) if port >= 1)
        }
    })
}

pub fn parse_ipset_mode(text: &str) -> IpsetMode {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        IpsetMode::Any
    } else if trimmed
        .lines()
        .any(|line| line.trim().starts_with("203.0.113.113/32"))
    {
        IpsetMode::None
    } else {
        IpsetMode::Loaded
    }
}

pub fn read_ipset_mode(paths: &AppPaths) -> IpsetMode {
    match std::fs::read_to_string(paths.lists.join("ipset-all.txt")) {
        Ok(text) => parse_ipset_mode(&text),
        Err(_) => IpsetMode::Loaded,
    }
}

pub fn write_ipset_file(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("не удалось создать {}", parent.display()))?;
    }
    std::fs::write(path, text).with_context(|| format!("не удалось записать {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_stored_in_lazy_gui_data_subdir() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_root(dir.path());
        assert_eq!(
            paths.settings_file,
            dir.path().join("gui_data").join("settings.json")
        );
        assert_eq!(
            paths.test_results_file,
            dir.path().join("gui_data").join("last_test_results.json")
        );

        // Reading a missing file must not create the writable folder.
        let _ = Settings::load(&paths);
        assert!(!paths.settings_file.parent().unwrap().exists());

        // The folder appears only when settings are actually saved.
        Settings::default().save(&paths).unwrap();
        assert!(paths.settings_file.is_file());
        assert!(Settings::load(&paths).strategy.is_none());
    }

    #[test]
    fn validates_port_ranges() {
        assert!(is_valid_ports("1024-65535"));
        assert!(is_valid_ports("443"));
        assert!(is_valid_ports("80,443,8000-8100"));
        assert!(!is_valid_ports(""));
        assert!(!is_valid_ports("0-10"));
        assert!(!is_valid_ports("9000-8000"));
        assert!(!is_valid_ports("abc"));
    }

    #[test]
    fn game_filter_switches() {
        let mut settings = Settings::default();
        settings.game_filter = GameFilterMode::TcpUdp;
        let ports = settings.game_filter_ports();
        assert_eq!(ports.tcp, "1024-65535");
        assert_eq!(ports.udp, "1024-65535");

        settings.game_filter = GameFilterMode::Tcp;
        let ports = settings.game_filter_ports();
        assert_eq!(ports.udp, "12");
    }

    #[test]
    fn imports_official_game_filter_flags() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_root(dir.path());
        std::fs::create_dir_all(&paths.utils).unwrap();
        let flag = paths.utils.join("game_filter.enabled");

        std::fs::write(&flag, "mode=disabled\ntcp=2000-3000\nudp=4000-5000\n").unwrap();
        let settings = Settings::load(&paths);
        assert_eq!(settings.game_filter, GameFilterMode::Disabled);

        std::fs::write(&flag, "mode=all\ntcp=2000-3000\nudp=4000-5000\n").unwrap();
        let settings = Settings::load(&paths);
        assert_eq!(settings.game_filter, GameFilterMode::TcpUdp);
        assert_eq!(settings.game_filter_tcp, "2000-3000");
        assert_eq!(settings.game_filter_udp, "4000-5000");
    }

    #[test]
    fn youtube_ws_clean_start_defaults_to_ws_disorder() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_root(dir.path());

        // No settings.json and no utils/youtube_ws.enabled yet: the official
        // service.bat fallback is ws-disorder and the GUI must match it.
        let settings = Settings::load(&paths);
        assert_eq!(settings.youtube_ws, YoutubeWsMode::WsDisorder);

        // With only the official flag present, its mode is imported.
        std::fs::create_dir_all(&paths.utils).unwrap();
        std::fs::write(
            paths.utils.join("youtube_ws.enabled"),
            "mode=ws-disorder2\n",
        )
        .unwrap();
        assert_eq!(Settings::load(&paths).youtube_ws, YoutubeWsMode::WsDisorder2);

        std::fs::write(paths.utils.join("youtube_ws.enabled"), "mode=ws-fake\n").unwrap();
        assert_eq!(Settings::load(&paths).youtube_ws, YoutubeWsMode::WsFake);

        // service.bat writes CRLF; both endings stay readable.
        std::fs::write(
            paths.utils.join("youtube_ws.enabled"),
            "mode=ws-disorder\r\n",
        )
        .unwrap();
        assert_eq!(Settings::load(&paths).youtube_ws, YoutubeWsMode::WsDisorder);
    }

    #[test]
    fn youtube_ws_defaults_to_ws_disorder_and_parses_known_modes() {
        assert_eq!(Settings::default().youtube_ws, YoutubeWsMode::WsDisorder);
        assert_eq!(parse_youtube_ws_mode("ws-fake"), YoutubeWsMode::WsFake);
        assert_eq!(
            parse_youtube_ws_mode("WS-DISORDER"),
            YoutubeWsMode::WsDisorder
        );
        assert_eq!(
            parse_youtube_ws_mode("ws-disorder2"),
            YoutubeWsMode::WsDisorder2
        );
        assert_eq!(parse_youtube_ws_mode("nonsense"), YoutubeWsMode::Disabled);

        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_root(dir.path());
        std::fs::create_dir_all(paths.settings_file.parent().unwrap()).unwrap();
        std::fs::write(
            &paths.settings_file,
            r#"{"youtube_ws": "ws-fake", "strategy": "general"}"#,
        )
        .unwrap();
        let settings = Settings::load(&paths);
        assert_eq!(settings.youtube_ws, YoutubeWsMode::WsFake);

        std::fs::write(&paths.settings_file, r#"{"youtube_ws": "broken"}"#).unwrap();
        let settings = Settings::load(&paths);
        assert_eq!(settings.youtube_ws, YoutubeWsMode::Disabled);

        let mut settings = Settings::default();
        settings.youtube_ws = YoutubeWsMode::WsDisorder2;
        settings.save(&paths).unwrap();
        let saved = std::fs::read_to_string(&paths.settings_file).unwrap();
        assert!(saved.contains("\"youtube_ws\": \"ws-disorder2\""));
        assert_eq!(
            Settings::load(&paths).youtube_ws,
            YoutubeWsMode::WsDisorder2
        );
    }
}
