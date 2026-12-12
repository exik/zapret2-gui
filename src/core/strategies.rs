use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::settings::{Settings, YoutubeWsMode};
use super::AppPaths;

/// A strategy is a parsed Flowseal `.bat` launcher.
#[derive(Debug, Clone, PartialEq)]
pub struct Strategy {
    /// File stem, for example `general (ALT)`.
    pub id: String,
    /// Human friendly name shown in the UI.
    pub name: String,
    pub path: PathBuf,
    /// The winws2 command with placeholders still intact.
    raw_command: String,
}

impl Strategy {
    /// Builds the real winws2 argument list for the current settings.
    pub fn args(&self, paths: &AppPaths, settings: &Settings) -> Vec<String> {
        let ports = settings.game_filter_ports();
        let root = with_trailing_sep(&paths.root);
        let bin = with_trailing_sep(&paths.bin);
        let lists = with_trailing_sep(&paths.lists);
        let lua = with_trailing_sep(&paths.lua);

        let mut expanded = self.raw_command.clone();
        let (youtube_options, youtube_profile) = youtube_ws_fragments(settings, &lua);
        let replacements = [
            ("%~dp0", root.as_str()),
            ("%BIN%", bin.as_str()),
            ("%LISTS%", lists.as_str()),
            ("%LUA%", lua.as_str()),
            ("%GameFilterTCP%", ports.tcp.as_str()),
            ("%GameFilterUDP%", ports.udp.as_str()),
            ("%GameFilter%", ports.combined.as_str()),
            // Flowseal 2.0.0 YouTube WS: a global option list and an extra
            // `GooglevideoWS` profile, both empty when the mode is disabled.
            ("%YoutubeWSOptions%", youtube_options.as_str()),
            ("%YoutubeWSProfile%", youtube_profile.as_str()),
        ];
        for (needle, value) in replacements {
            expanded = expanded.replace(needle, value);
        }
        expanded = remove_unknown_placeholders(&expanded);
        split_windows_args(&expanded)
    }
}

/// Builds the `%YoutubeWSOptions%` and `%YoutubeWSProfile%` values exactly like
/// `service.bat` `:youtube_ws_status`. `lua_dir` must end with a separator.
fn youtube_ws_fragments(settings: &Settings, lua_dir: &str) -> (String, String) {
    let mode = settings.youtube_ws;
    if mode == YoutubeWsMode::Disabled {
        return (String::new(), String::new());
    }

    // Mode name, ClientHello actions, optional global argument.
    let (actions, extra) = match mode {
        YoutubeWsMode::Disabled => ("", ""),
        YoutubeWsMode::WsFake => (
            "--lua-desync=fake:blob=gz:tcp_seq=-10000:tcp_ack=-66000:ip_id=zero:repeats=5 \
             --lua-desync=multidisorder:pos=1,midsld:ip_id=zero",
            "--blob=gz:0x00000000",
        ),
        YoutubeWsMode::WsDisorder => ("--lua-desync=multidisorder:pos=1,midsld-1:ip_id=zero", ""),
        YoutubeWsMode::WsDisorder2 => (
            "--lua-desync=multidisorder:pos=1,sld+2,midsld+2,endhost-3:ip_id=zero",
            "",
        ),
    };

    let mut options = format!(
        "--wf-tcp-empty=1 --ipcache-hostname=1 \
         --lua-init=@\"{lua_dir}wssize-compensate.lua\" \
         --lua-init=@\"{lua_dir}wssize-retry.lua\""
    );
    if !extra.is_empty() {
        options.push(' ');
        options.push_str(extra);
    }

    let profile = format!(
        "--name=GooglevideoWS --filter-tcp=443 --hostlist-domains=googlevideo.com \
         --payload=all --in-range=-s1 --lua-desync=wssize_first_retry \
         --lua-desync=wssize_compensate --in-range=x \
         --lua-desync=wssize:wsize=1:scale=1 --payload=tls_client_hello \
         {actions} --new"
    );

    (options, profile)
}

/// Scans `strategies/` when it contains strategies, otherwise the program root.
///
/// The original Flowseal 2.0.0 archive keeps `general*.bat` next to the
/// executable (together with the `service.bat` helper), while this project's
/// preferred layout puts them into `strategies/`. Exactly one of the two is
/// used: a non-empty `strategies/` folder wins, otherwise every `general*.bat`
/// from the program root is read.
pub fn discover(paths: &AppPaths) -> Vec<Strategy> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();

    for path in strategy_files(paths) {
        let id = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_string();
        if id.eq_ignore_ascii_case("service") || id.is_empty() || !seen.insert(id.clone()) {
            continue;
        }

        if let Some(strategy) = parse_file(&path) {
            result.push(strategy);
        }
    }

    result.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    result
}

/// Collects the `.bat` files to parse, following the Flowseal layout rules.
fn strategy_files(paths: &AppPaths) -> Vec<PathBuf> {
    if let Ok(entries) = std::fs::read_dir(&paths.strategies) {
        let mut files = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if is_bat_file(&path) && !is_service_bat(&path) {
                files.push(path);
            }
        }
        if !files.is_empty() {
            return files;
        }
    }

    // Flowseal 2.0.0 archive: only `general*.bat` files in the program root,
    // never `service.bat` or other helper scripts.
    let mut files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&paths.root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if is_bat_file(&path) && is_general_bat(&path) && !is_service_bat(&path) {
                files.push(path);
            }
        }
    }
    files
}

fn is_bat_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("bat"))
}

fn file_stem_is(path: &Path, expected: &str) -> bool {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.eq_ignore_ascii_case(expected))
}

fn is_service_bat(path: &Path) -> bool {
    file_stem_is(path, "service")
}

fn is_general_bat(path: &Path) -> bool {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.to_ascii_lowercase().starts_with("general"))
}

/// Natural (human) comparison of strategy names.
///
/// Names are split into words (and words into text/digit runs), so numeric
/// blocks are compared by value: `General (ALT2)` sorts before
/// `General (ALT10)`, and a base profile sorts before its `ALT` variants.
/// Plain `General` stays first because it is the default strategy.
fn natural_cmp(left: &str, right: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    match (
        left.eq_ignore_ascii_case("general"),
        right.eq_ignore_ascii_case("general"),
    ) {
        (true, false) => return Ordering::Less,
        (false, true) => return Ordering::Greater,
        _ => {}
    }

    let left = left.to_lowercase();
    let right = right.to_lowercase();
    let left_tokens: Vec<&str> = left
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    let right_tokens: Vec<&str> = right
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();

    for (left_token, right_token) in left_tokens.iter().zip(right_tokens.iter()) {
        match token_cmp(left_token, right_token) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    left_tokens.len().cmp(&right_tokens.len())
}

/// Compares one alphanumeric word, treating runs of digits as numbers.
fn token_cmp(left: &str, right: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    let mut left_chars = left.chars().peekable();
    let mut right_chars = right.chars().peekable();

    loop {
        match (left_chars.peek().copied(), right_chars.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit() => {
                let left_number = take_number(&mut left_chars);
                let right_number = take_number(&mut right_chars);
                match compare_number(&left_number, &right_number) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
            (Some(_), Some(_)) => {
                let a = left_chars.next().unwrap();
                let b = right_chars.next().unwrap();
                match a.cmp(&b) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
        }
    }
}

fn take_number(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut number = String::new();
    while chars.peek().is_some_and(|ch| ch.is_ascii_digit()) {
        number.push(chars.next().unwrap());
    }
    number
}

/// Compares two positive decimal blocks without converting them to an integer,
/// so arbitrarily long numbers cannot overflow.
fn compare_number(left: &str, right: &str) -> std::cmp::Ordering {
    let left = left.trim_start_matches('0');
    let right = right.trim_start_matches('0');
    let left = if left.is_empty() { "0" } else { left };
    let right = if right.is_empty() { "0" } else { right };
    left.len().cmp(&right.len()).then_with(|| left.cmp(right))
}

pub fn parse_file(path: &Path) -> Option<Strategy> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let raw_command = extract_command(&text)?;
    if raw_command.trim().is_empty() {
        return None;
    }

    let id = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("strategy")
        .to_string();

    Some(Strategy {
        name: pretty_name(&id),
        id,
        path: path.to_path_buf(),
        raw_command,
    })
}

fn pretty_name(id: &str) -> String {
    if let Some(rest) = id.strip_prefix("general") {
        let rest = rest.trim();
        if rest.is_empty() {
            "General".to_string()
        } else {
            format!("General {rest}")
        }
    } else {
        id.replace('_', " ")
    }
}

/// Extracts everything after `winws2.exe`, including caret-continued lines.
fn extract_command(text: &str) -> Option<String> {
    let text = text.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = text.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.to_ascii_lowercase().contains("winws2.exe"))?;

    let mut command = String::new();
    let mut index = start;

    loop {
        let raw = lines.get(index)?.trim();
        let (body, continued) = match raw.strip_suffix('^') {
            Some(body) => (body.trim_end(), true),
            None => (raw, false),
        };

        let part = if index == start {
            let lower = body.to_ascii_lowercase();
            let at = lower.find("winws2.exe")? + "winws2.exe".len();
            body[at..].trim_start_matches(['"', ' ', '\t']).to_string()
        } else {
            body.trim().to_string()
        };

        if !part.is_empty() {
            command.push_str(&part);
            command.push(' ');
        }

        if continued {
            // Empty lines are common in the Flowseal scripts between caret
            // continuations; they are skipped without ending the command.
            index += 1;
            while lines.get(index).is_some_and(|line| line.trim().is_empty()) {
                index += 1;
            }
            if index >= lines.len() {
                break;
            }
            continue;
        }

        break;
    }

    Some(command.trim().to_string())
}

/// Minimal CommandLineToArgvW-style splitter. It removes quotes and keeps
/// `--option="value with spaces"` as a single argument.
pub fn split_windows_args(command: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_content = false;

    for ch in command.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                has_content = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_content {
                    args.push(std::mem::take(&mut current));
                    has_content = false;
                }
            }
            c => {
                current.push(c);
                has_content = true;
            }
        }
    }

    if has_content {
        args.push(current);
    }
    args
}

/// Removes leftover `%Something%` placeholders (for example optional YouTube
/// WS switches which are empty when the feature is disabled).
fn remove_unknown_placeholders(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            output.push(ch);
            continue;
        }
        let mut buffer = String::new();
        let mut closed = false;
        while let Some(next) = chars.next() {
            if next == '%' {
                closed = true;
                break;
            }
            buffer.push(next);
        }
        if !closed {
            output.push('%');
            output.push_str(&buffer);
        }
    }
    output
}

fn with_trailing_sep(path: &Path) -> String {
    let mut text = path.display().to_string();
    if !text.ends_with(['\\', '/']) {
        text.push('\\');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_multiline_command() {
        let text = r#"
@echo off
start "zapret: test" /min "C:\zapret\bin\winws2.exe" --wf-tcp-out=80,443,%GameFilterTCP% ^

--lua-init=@"%LUA%blobs.lua" ^
--new ^
--lua-desync=fake:blob=ACTIVE_GAME:repeats=12
"#;
        let command = extract_command(text).unwrap();
        assert!(command.starts_with("--wf-tcp-out="));
        assert!(command.contains("--lua-init=@\"%LUA%blobs.lua\""));
        assert!(command.ends_with("--lua-desync=fake:blob=ACTIVE_GAME:repeats=12"));
    }

    #[test]
    fn splits_quoted_values() {
        let args =
            split_windows_args(r#"--name="Domain Quic" --lua-init=@"C:\Some Folder\x.lua" --new"#);
        assert_eq!(
            args,
            vec![
                "--name=Domain Quic",
                "--lua-init=@C:\\Some Folder\\x.lua",
                "--new"
            ]
        );
    }

    #[test]
    fn parses_bundled_strategies() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let paths = AppPaths::from_root(root);
        if !paths.is_installed() {
            return;
        }

        let found = discover(&paths);
        assert!(found.len() >= 20, "only parsed {} strategies", found.len());
        let general = found
            .iter()
            .find(|strategy| strategy.id == "general")
            .expect("general.bat was not parsed");

        let args = general.args(&paths, &Settings::default());
        assert!(args.iter().any(|arg| arg.starts_with("--wf-tcp-out=")));
        assert!(args.iter().any(|arg| arg.starts_with("--wf-udp-out=")));
        assert!(
            args.iter().all(|arg| !arg.contains('%')),
            "unresolved placeholders: {args:?}"
        );
        assert!(args.iter().all(|arg| !arg.contains("winws2.exe")));
    }

    fn write_bat(path: &Path) {
        let contents = r#"@echo off
start "zapret: test" /min "C:\zapret\bin\winws2.exe" --wf-tcp-out=80,443 ^
 --new ^
 --lua-desync=fake:blob=ACTIVE_GAME:repeats=12
"#;
        std::fs::write(path, contents).unwrap();
    }

    #[test]
    fn sorts_strategy_names_naturally() {
        let mut names = vec![
            "General (FAKE TLS AUTO ALT4)",
            "General (ALT14)",
            "General (EXP)",
            "General (ALT2)",
            "General (FAKE TLS AUTO)",
            "General",
            "General (ALT)",
            "General (ALT10)",
            "General (SIMPLE FAKE ALT)",
            "General (ALT3)",
            "General (FAKE TLS AUTO ALT)",
            "General (SIMPLE FAKE)",
        ];
        names.sort_by(|left, right| natural_cmp(left, right));
        assert_eq!(
            names,
            vec![
                "General",
                "General (ALT)",
                "General (ALT2)",
                "General (ALT3)",
                "General (ALT10)",
                "General (ALT14)",
                "General (EXP)",
                "General (FAKE TLS AUTO)",
                "General (FAKE TLS AUTO ALT)",
                "General (FAKE TLS AUTO ALT4)",
                "General (SIMPLE FAKE)",
                "General (SIMPLE FAKE ALT)",
            ]
        );
    }

    #[test]
    fn discover_sorts_naturally() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_root(dir.path());

        for name in [
            "general (ALT10).bat",
            "general.bat",
            "general (ALT2).bat",
            "general (ALT).bat",
            "general (EXP).bat",
        ] {
            write_bat(&dir.path().join(name));
        }

        let ids: Vec<String> = discover(&paths)
            .into_iter()
            .map(|strategy| strategy.id)
            .collect();
        assert_eq!(
            ids,
            vec![
                "general",
                "general (ALT)",
                "general (ALT2)",
                "general (ALT10)",
                "general (EXP)"
            ]
        );
    }

    #[test]
    fn prefers_non_empty_strategies_folder() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_root(dir.path());

        std::fs::create_dir_all(&paths.strategies).unwrap();
        write_bat(&paths.strategies.join("general.bat"));
        write_bat(&paths.strategies.join("custom.bat"));
        write_bat(&paths.strategies.join("service.bat"));
        // Root files must be ignored while `strategies/` has strategies.
        write_bat(&dir.path().join("general (ROOT).bat"));

        let found = discover(&paths);
        let ids: Vec<&str> = found.iter().map(|strategy| strategy.id.as_str()).collect();
        assert_eq!(ids, vec!["general", "custom"]);
    }

    #[test]
    fn falls_back_to_general_bats_in_program_root() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_root(dir.path());

        write_bat(&dir.path().join("general.bat"));
        write_bat(&dir.path().join("general (ALT).bat"));
        write_bat(&dir.path().join("service.bat"));
        write_bat(&dir.path().join("other.bat"));

        let found = discover(&paths);
        let ids: Vec<&str> = found.iter().map(|strategy| strategy.id.as_str()).collect();
        assert_eq!(ids, vec!["general", "general (ALT)"]);
        assert!(found
            .iter()
            .all(|strategy| strategy.path.parent() == Some(dir.path())));
    }

    #[test]
    fn empty_strategies_folder_falls_back_to_root() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_root(dir.path());

        std::fs::create_dir_all(&paths.strategies).unwrap();
        write_bat(&dir.path().join("general.bat"));

        let found = discover(&paths);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "general");
    }

    #[test]
    fn removes_unknown_placeholders() {
        assert_eq!(
            remove_unknown_placeholders("a %Nothing% b %Also% c"),
            "a  b  c"
        );
        assert_eq!(remove_unknown_placeholders("100% done"), "100% done");
    }

    #[test]
    fn builds_youtube_ws_fragments_like_service_bat() {
        let mut settings = Settings::default();
        settings.youtube_ws = YoutubeWsMode::Disabled;
        assert_eq!(
            youtube_ws_fragments(&settings, "C:\\zapret\\lua\\"),
            (String::new(), String::new())
        );

        settings.youtube_ws = YoutubeWsMode::WsFake;
        let (options, profile) = youtube_ws_fragments(&settings, "C:\\zapret\\lua\\");
        assert!(options.starts_with("--wf-tcp-empty=1 --ipcache-hostname=1"));
        assert!(options.contains("--lua-init=@\"C:\\zapret\\lua\\wssize-compensate.lua\""));
        assert!(options.contains("--blob=gz:0x00000000"));
        assert!(profile.contains("--name=GooglevideoWS"));
        assert!(profile.contains("--hostlist-domains=googlevideo.com"));
        assert!(profile.contains("--lua-desync=fake:blob=gz"));
        assert!(profile.ends_with("--new"));

        settings.youtube_ws = YoutubeWsMode::WsDisorder;
        let (_, profile) = youtube_ws_fragments(&settings, "C:\\zapret\\lua\\");
        assert!(profile.contains("--lua-desync=multidisorder:pos=1,midsld-1:ip_id=zero"));
        assert!(!profile.contains("fake:blob=gz"));

        settings.youtube_ws = YoutubeWsMode::WsDisorder2;
        let (_, profile) = youtube_ws_fragments(&settings, "C:\\zapret\\lua\\");
        assert!(profile.contains("pos=1,sld+2,midsld+2,endhost-3"));
    }

    #[test]
    fn youtube_ws_profile_is_expanded_in_strategy() {
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let paths = AppPaths::from_root(repo);
        let bat = repo.join("general.bat");
        if !bat.is_file() || !paths.is_installed() {
            return;
        }

        let mut settings = Settings::default();
        settings.youtube_ws = YoutubeWsMode::WsDisorder2;
        let strategy = parse_file(&bat).expect("general.bat was not parsed");
        let args = strategy.args(&paths, &settings);

        assert!(args.iter().any(|arg| arg == "--wf-tcp-empty=1"));
        assert!(args.iter().any(|arg| arg == "--name=GooglevideoWS"));
        assert!(args
            .iter()
            .any(|arg| arg.contains("--hostlist-domains=googlevideo.com")));
        assert!(args.iter().all(|arg| !arg.contains('%')));
    }

    /// The Flowseal launcher calls `service.bat load_user_lists` before every
    /// start. Verify that the GUI builds the same file references and that all
    /// of them exist, because winws2 aborts when a hostlist/ipset is missing.
    #[test]
    fn alt11_arguments_reference_existing_assets() {
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let bat = repo.join("general (ALT11).bat");
        if !bat.is_file() {
            return;
        }

        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_root(dir.path());
        std::fs::create_dir_all(&paths.bin).unwrap();
        std::fs::write(paths.winws(), b"").unwrap();
        std::fs::create_dir_all(&paths.lua).unwrap();
        for name in [
            "blobs.lua",
            "zapret-lib.lua",
            "zapret-antidpi.lua",
            "wssize-compensate.lua",
            "wssize-retry.lua",
        ] {
            std::fs::write(paths.lua.join(name), b"").unwrap();
        }
        // The Flowseal archive ships these base lists; only the `-user` ones are
        // generated on first launch.
        std::fs::create_dir_all(&paths.lists).unwrap();
        for name in [
            "ipset-all.txt",
            "ipset-exclude.txt",
            "list-exclude.txt",
            "list-general.txt",
            "list-google.txt",
        ] {
            std::fs::write(paths.lists.join(name), b"").unwrap();
        }
        crate::core::assets::ensure_user_lists(&paths).unwrap();

        let strategy = parse_file(&bat).expect("ALT11 was not parsed");
        let args = strategy.args(&paths, &Settings::default());

        // Same shape as the `.bat`: global filters, ordered templates and the
        // profiles imported from them.
        assert!(args
            .iter()
            .any(|arg| arg == "--wf-tcp-out=80,443,2053,2083,2087,2096,8443,12"));
        assert!(args.iter().any(|arg| arg == "--blob=zero4:0x00000000"));
        assert!(args.iter().any(|arg| arg == "--template=i"));
        assert!(args.iter().any(|arg| arg == "--template=h"));
        assert!(args.iter().any(|arg| arg == "--import=i"));
        assert!(args.iter().any(|arg| arg == "--name=Domain Quic"));
        assert!(
            args.iter()
                .any(|arg| arg
                    == "--lua-desync=multisplit:pos=1:seqovl=661:seqovl_pattern=tls_sferum")
        );

        let prefixes = [
            "--lua-init=@",
            "--hostlist=",
            "--hostlist-exclude=",
            "--ipset=",
            "--ipset-exclude=",
        ];
        for arg in &args {
            for prefix in prefixes {
                if let Some(path) = arg.strip_prefix(prefix) {
                    assert!(
                        std::path::Path::new(path).is_file(),
                        "{arg} points to a file that does not exist"
                    );
                }
            }
        }
    }
}
