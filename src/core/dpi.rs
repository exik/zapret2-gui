//! "DPI checkers (TCP 16-20 freeze)" test, ported from
//! `utils/test zapret.ps1` (itself based on https://github.com/hyperion-cs/dpi-checkers,
//! Apache-2.0).
//!
//! The check POSTs a 64 KiB random payload to every host of the public
//! DPI-checkers suite over HTTP/1.1, TLS 1.2 and TLS 1.3. The response body is
//! requested with `Range: bytes=0-65535`. When the upload is counted but the
//! response never arrives before the timeout, the connection froze after the
//! 16-20 KiB mark and is reported as `LIKELY_BLOCKED` — the censor is cutting
//! the strategy.
//!
//! The original script uses `curl.exe` for every check because it can pin the
//! TLS version per request; we do exactly the same instead of reimplementing
//! TLS policy handling. Curl ships with Windows 10/11.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use tokio::task::JoinSet;

use super::assets;
use super::service::CREATE_NO_WINDOW;
use super::settings::IpsetMode;
use super::AppPaths;

/// Public suite with the 16-20 KiB freeze test targets.
pub const SUITE_URL: &str = "https://hyperion-cs.github.io/dpi-checkers/ru/tcp-16-20/suite.v2.json";
/// Payload/range size used by the script (`MONITOR_RANGE`, default 65536).
pub const DEFAULT_RANGE_BYTES: usize = 65_536;
/// Per-request timeout (`MONITOR_TIMEOUT`, default 5 seconds).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);
/// Connect timeout used by the script: `min(3, timeout)`.
const CONNECT_TIMEOUT_SECS: u64 = 3;

#[derive(Debug, Clone, Deserialize)]
pub struct SuiteEntry {
    pub id: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub country: String,
    pub host: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DpiStatus {
    Ok,
    Unsupported,
    Fail,
    /// Upload counted, no response before the timeout: the connection froze in
    /// the 16-20 KiB window.
    LikelyBlocked,
}

impl DpiStatus {
    /// CSS modifier used by the DPI result cards.
    pub fn css_class(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Unsupported => "unsup",
            Self::Fail => "bad",
            Self::LikelyBlocked => "blocked",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DpiCheck {
    /// `HTTP`, `TLS1.2` or `TLS1.3`.
    pub label: String,
    /// HTTP status code, `NA`, `ERR` or `UNSUP`.
    pub code: String,
    pub up_bytes: u64,
    pub down_bytes: u64,
    pub time_secs: f64,
    pub status: DpiStatus,
}

impl DpiCheck {
    pub fn up_kb(&self) -> f64 {
        self.up_bytes as f64 / 1024.0
    }

    pub fn down_kb(&self) -> f64 {
        self.down_bytes as f64 / 1024.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DpiTarget {
    pub id: String,
    pub provider: String,
    pub country: String,
    pub host: String,
    pub checks: Vec<DpiCheck>,
}

impl DpiTarget {
    pub fn warned(&self) -> bool {
        self.checks
            .iter()
            .any(|check| check.status == DpiStatus::LikelyBlocked)
    }

    pub fn has_failure(&self) -> bool {
        self.checks
            .iter()
            .any(|check| check.status == DpiStatus::Fail)
    }

    pub fn headline(&self) -> String {
        if self.warned() {
            "LIKELY_BLOCKED".to_string()
        } else if self.has_failure() {
            "FAIL".to_string()
        } else if self
            .checks
            .iter()
            .all(|check| check.status == DpiStatus::Unsupported)
        {
            "UNSUPPORTED".to_string()
        } else {
            "OK".to_string()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DpiReport {
    pub strategy_id: String,
    pub strategy_name: String,
    pub launched: bool,
    pub error: Option<String>,
    pub targets: Vec<DpiTarget>,
}

impl DpiReport {
    pub fn new(strategy_id: impl Into<String>, strategy_name: impl Into<String>) -> Self {
        Self {
            strategy_id: strategy_id.into(),
            strategy_name: strategy_name.into(),
            launched: false,
            error: None,
            targets: Vec::new(),
        }
    }

    pub fn blocked_targets(&self) -> usize {
        self.targets.iter().filter(|target| target.warned()).count()
    }

    pub fn failed_targets(&self) -> usize {
        self.targets
            .iter()
            .filter(|target| !target.warned() && target.has_failure())
            .count()
    }

    pub fn ok_targets(&self) -> usize {
        self.targets
            .iter()
            .filter(|target| !target.warned() && !target.has_failure())
            .count()
    }

    pub fn is_clean(&self) -> bool {
        self.error.is_none() && self.blocked_targets() == 0 && self.failed_targets() == 0
    }

    pub fn summary(&self) -> String {
        if let Some(error) = &self.error {
            return format!("{}: {error}", self.strategy_name);
        }
        format!(
            "{}: {} целей, {} OK, {} с зависанием, {} с ошибкой",
            self.strategy_name,
            self.targets.len(),
            self.ok_targets(),
            self.blocked_targets(),
            self.failed_targets()
        )
    }
}

/// Best strategy of a DPI run: fewest frozen targets, then fewest hard
/// failures, then the most successful targets.
pub fn best_report(reports: &[DpiReport]) -> Option<&DpiReport> {
    reports
        .iter()
        .filter(|report| report.error.is_none() && !report.targets.is_empty())
        .min_by_key(|report| {
            (
                report.blocked_targets(),
                report.failed_targets(),
                std::cmp::Reverse(report.ok_targets()),
            )
        })
}

/// Downloads the current DPI-checkers suite.
pub async fn fetch_suite(client: &reqwest::Client) -> Result<Vec<SuiteEntry>> {
    let response = client
        .get(SUITE_URL)
        .send()
        .await
        .context("не удалось запросить suite DPI-checkers")?
        .error_for_status()
        .context("suite DPI-checkers вернул ошибку HTTP")?;
    let entries: Vec<SuiteEntry> = response
        .json()
        .await
        .context("не удалось разобрать suite DPI-checkers")?;
    Ok(entries
        .into_iter()
        .filter(|entry| !entry.host.trim().is_empty())
        .collect())
}

/// Keeps `lists/ipset-all.txt` switched to "any" for the duration of a DPI run
/// and restores the user's mode on drop (including cancellation and errors),
/// mirroring `Set-IpsetMode` in `test zapret.ps1`.
pub struct IpsetTestGuard {
    paths: AppPaths,
    original: IpsetMode,
    active: bool,
}

impl IpsetTestGuard {
    pub fn begin(paths: &AppPaths) -> Result<Self> {
        let original = assets::ipset_mode(paths);
        if original == IpsetMode::Any {
            return Ok(Self {
                paths: paths.clone(),
                original,
                active: false,
            });
        }
        assets::apply_ipset(paths, IpsetMode::Any)
            .context("не удалось временно переключить IPSet в режим «Все адреса»")?;
        Ok(Self {
            paths: paths.clone(),
            original,
            active: true,
        })
    }

    pub fn original(&self) -> IpsetMode {
        self.original
    }

    /// Restores the previous mode immediately and reports a failure instead of
    /// swallowing it (used by the caller to log a warning).
    pub fn restore_now(&mut self) -> Result<()> {
        if !self.active {
            return Ok(());
        }
        self.active = false;
        assets::apply_ipset(&self.paths, self.original)
            .context("не удалось восстановить режим IPSet после DPI-проверки")
    }
}

impl Drop for IpsetTestGuard {
    fn drop(&mut self) {
        let _ = self.restore_now();
    }
}

/// Removes the randomly generated upload payload when the run ends.
struct TempPayload(PathBuf);

impl Drop for TempPayload {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The DPI checker needs `curl.exe` (shipped with Windows 10/11).
async fn ensure_curl() -> Result<()> {
    let output = tokio::process::Command::new("curl.exe")
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .kill_on_drop(true)
        .output()
        .await;
    match output {
        Ok(output) if output.status.success() => Ok(()),
        Ok(_) => bail!("curl.exe найден, но завершился с ошибкой"),
        Err(_) => bail!(
            "curl.exe не найден. Windows 10/11 поставляется с curl — проверьте переменную PATH."
        ),
    }
}

/// Maximum number of targets checked at once. Mirrors the script's default
/// `min(16, max(8, cores * 2))` runspace pool (one target = up to 3 curls).
const MAX_PARALLEL_TARGETS: usize = 16;

/// Runs the three protocol checks (`HTTP`, `TLS1.2`, `TLS1.3`) against every
/// suite host, one target per task. Targets themselves are checked sequentially
/// to reproduce the script's runspace behaviour.
pub async fn run_suite(
    suite: &[SuiteEntry],
    timeout: Duration,
    range_bytes: usize,
) -> Result<Vec<DpiTarget>> {
    if suite.is_empty() {
        bail!("suite DPI-checkers пуст");
    }
    ensure_curl().await?;

    let timeout_secs = timeout.as_secs().max(1);
    let range_bytes = range_bytes.max(1);

    let payload = TempPayload(create_payload(range_bytes)?);
    let payload_path = payload.0.clone();
    let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(MAX_PARALLEL_TARGETS));

    let mut set = JoinSet::new();
    for entry in suite.iter().cloned() {
        let Ok(permit) = semaphore.clone().acquire_owned().await else {
            break;
        };
        let payload_path = payload_path.clone();
        set.spawn(async move {
            let _permit = permit;
            run_target(entry, payload_path, timeout_secs, range_bytes).await
        });
    }

    let mut targets = Vec::with_capacity(suite.len());
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(target) => targets.push(target),
            Err(err) => targets.push(DpiTarget {
                id: "ERROR".to_string(),
                provider: format!("runtime: {err}"),
                country: String::new(),
                host: String::new(),
                checks: vec![DpiCheck {
                    label: "RUNSPACE".to_string(),
                    code: "ERR".to_string(),
                    up_bytes: 0,
                    down_bytes: 0,
                    time_secs: 0.0,
                    status: DpiStatus::Fail,
                }],
            }),
        }
    }

    // Restore the suite order: JoinSet completes in arbitrary order.
    let order: std::collections::HashMap<&str, usize> = suite
        .iter()
        .enumerate()
        .map(|(index, entry)| (entry.id.as_str(), index))
        .collect();
    targets.sort_by_key(|target| {
        order
            .get(target.id.as_str())
            .copied()
            .unwrap_or(usize::MAX)
    });
    Ok(targets)
}

async fn run_target(
    entry: SuiteEntry,
    payload_path: PathBuf,
    timeout_secs: u64,
    range_bytes: usize,
) -> DpiTarget {
    const PROTOCOLS: [(&str, &[&str]); 3] = [
        ("HTTP", &["--http1.1"]),
        ("TLS1.2", &["--tlsv1.2", "--tls-max", "1.2"]),
        ("TLS1.3", &["--tlsv1.3", "--tls-max", "1.3"]),
    ];

    let mut checks = Vec::with_capacity(PROTOCOLS.len());
    for (label, protocol_args) in PROTOCOLS {
        checks.push(
            run_check(
                label,
                &entry.host,
                &payload_path,
                timeout_secs,
                range_bytes,
                protocol_args,
            )
            .await,
        );
    }

    DpiTarget {
        id: entry.id,
        provider: entry.provider,
        country: entry.country,
        host: entry.host,
        checks,
    }
}

async fn run_check(
    label: &str,
    host: &str,
    payload_path: &std::path::Path,
    timeout_secs: u64,
    range_bytes: usize,
    protocol_args: &[&str],
) -> DpiCheck {
    let range = format!("0-{}", range_bytes.saturating_sub(1));
    let data = format!("@{}", payload_path.display());
    let timeout = timeout_secs.to_string();
    let connect_timeout = timeout_secs.min(CONNECT_TIMEOUT_SECS).to_string();
    let url = format!("https://{}", host.trim());

    let mut args: Vec<String> = vec![
        "-q".into(),
        "--noproxy".into(),
        "*".into(),
        "--range".into(),
        range,
        "-m".into(),
        timeout,
        "--connect-timeout".into(),
        connect_timeout,
        "-w".into(),
        "%{http_code} %{size_upload} %{size_download} %{time_total}".into(),
        "-o".into(),
        "NUL".into(),
        "-X".into(),
        "POST".into(),
        "--data-binary".into(),
        data,
        "-s".into(),
    ];
    args.extend(protocol_args.iter().map(|arg| (*arg).to_string()));
    args.push(url);

    let output = tokio::time::timeout(
        Duration::from_secs(timeout_secs.saturating_mul(3) + 5),
        tokio::process::Command::new("curl.exe")
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .kill_on_drop(true)
            .output(),
    )
    .await;

    let output = match output {
        Ok(Ok(output)) => output,
        Ok(Err(_err)) => {
            return DpiCheck {
                label: label.to_string(),
                code: "ERR".to_string(),
                up_bytes: 0,
                down_bytes: 0,
                time_secs: 0.0,
                status: DpiStatus::Fail,
            };
        }
        Err(_) => {
            return DpiCheck {
                label: label.to_string(),
                code: "NA".to_string(),
                up_bytes: 0,
                down_bytes: 0,
                time_secs: timeout_secs as f64,
                status: DpiStatus::Fail,
            };
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr);
    let exit_code = output.status.code();
    let combined = format!("{stdout} {stderr}").to_ascii_lowercase();

    let (code, up_bytes, down_bytes, time_secs, status) =
        classify(exit_code, &stdout, &combined, timeout_secs);

    DpiCheck {
        label: label.to_string(),
        code,
        up_bytes,
        down_bytes,
        time_secs,
        status,
    }
}

/// Turns one `curl` result into the status shown by the UI. Extracted so the
/// freeze criterion can be tested without network access.
fn classify(
    exit_code: Option<i32>,
    stdout: &str,
    combined_lowercase: &str,
    timeout_secs: u64,
) -> (String, u64, u64, f64, DpiStatus) {
    let (mut code, up_bytes, down_bytes, time_secs) = match parse_metrics(stdout) {
        Some(metrics) => (
            metrics.code,
            metrics.up_bytes,
            metrics.down_bytes,
            metrics.time_secs,
        ),
        None if stdout.is_empty() => ("NA".to_string(), 0, 0, -1.0),
        None => ("ERR".to_string(), 0, 0, -1.0),
    };

    let mut status = if is_unsupported(exit_code, combined_lowercase) {
        code = "UNSUP".to_string();
        DpiStatus::Unsupported
    } else if exit_code != Some(0) || code == "ERR" || code == "NA" {
        DpiStatus::Fail
    } else {
        DpiStatus::Ok
    };

    // The core 16-20 KiB freeze signal: upload counted, response body empty,
    // total time at or above the timeout and curl aborted.
    if up_bytes > 0
        && down_bytes == 0
        && time_secs >= timeout_secs as f64
        && exit_code != Some(0)
    {
        status = DpiStatus::LikelyBlocked;
    }

    (code, up_bytes, down_bytes, time_secs, status)
}

#[derive(Debug, PartialEq)]
struct CurlMetrics {
    code: String,
    up_bytes: u64,
    down_bytes: u64,
    time_secs: f64,
}

/// Parses `curl -w "%{http_code} %{size_upload} %{size_download} %{time_total}"`.
fn parse_metrics(text: &str) -> Option<CurlMetrics> {
    let mut parts = text.split_whitespace();
    let code = parts.next()?;
    if code.len() != 3 || !code.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let up_bytes = parts.next()?.parse().ok()?;
    let down_bytes = parts.next()?.parse().ok()?;
    let time_secs = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(CurlMetrics {
        code: code.to_string(),
        up_bytes,
        down_bytes,
        time_secs,
    })
}

/// Mirrors the script's "unsupported protocol/option" detection.
fn is_unsupported(exit_code: Option<i32>, combined_lowercase: &str) -> bool {
    if exit_code == Some(35) {
        return true;
    }
    const NEEDLES: [&str; 11] = [
        "not supported",
        "does not support",
        "unsupported protocol",
        "tls not supported",
        "unrecognized option",
        "unknown option",
        "unsupported option",
        "unsupported feature",
        "schannel",
        "ssl",
        "protocol",
    ];
    NEEDLES
        .iter()
        .any(|needle| combined_lowercase.contains(needle))
}

fn create_payload(size: usize) -> Result<PathBuf> {
    let mut bytes = vec![0u8; size];
    let mut state = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
        | 1;
    for byte in bytes.iter_mut() {
        // xorshift64: good enough to avoid a trivial all-zero upload signature.
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *byte = state as u8;
    }

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "zapret2-gui-dpi-{}-{nanos}.bin",
        std::process::id()
    ));
    std::fs::write(&path, bytes)
        .with_context(|| format!("не удалось создать временный файл {}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_curl_metrics() {
        assert_eq!(
            parse_metrics("200 65536 0 5.001"),
            Some(CurlMetrics {
                code: "200".to_string(),
                up_bytes: 65_536,
                down_bytes: 0,
                time_secs: 5.001,
            })
        );
        assert_eq!(parse_metrics(""), None);
        assert_eq!(parse_metrics("000 0 0 0.000\n"), Some(CurlMetrics {
            code: "000".to_string(),
            up_bytes: 0,
            down_bytes: 0,
            time_secs: 0.0,
        }));
        assert_eq!(parse_metrics("abc 1 2 3"), None);
    }

    #[test]
    fn detects_freeze_only_with_upload_and_timeout() {
        // Upload counted, no response, exactly at the timeout, curl aborted.
        let (_, _, _, _, status) = classify(Some(28), "000 65536 0 5.000", "", 5);
        assert_eq!(status, DpiStatus::LikelyBlocked);

        // A response arrived: not a freeze even at the timeout.
        let (_, _, _, _, status) = classify(Some(28), "200 65536 2048 5.000", "", 5);
        assert_eq!(status, DpiStatus::Fail);

        // Successful response: OK.
        let (_, _, _, _, status) = classify(Some(0), "200 65536 2048 0.480", "", 5);
        assert_eq!(status, DpiStatus::Ok);

        // No upload counted: a plain timeout is not a 16-20 KiB freeze.
        let (_, _, _, _, status) = classify(Some(28), "000 0 0 5.000", "", 5);
        assert_eq!(status, DpiStatus::Fail);
    }

    #[test]
    fn detects_unsupported_protocols() {
        assert!(is_unsupported(Some(35), ""));
        assert!(is_unsupported(
            Some(2),
            "curl: option --tlsv1.3: is unknown option"
        ));
        assert!(!is_unsupported(Some(0), "200 65536 1024 0.52"));
        assert!(!is_unsupported(Some(28), "operation timed out"));
    }

    #[test]
    fn report_counts_targets() {
        let mut report = DpiReport::new("general", "general");
        report.targets = vec![
            DpiTarget {
                id: "A".into(),
                provider: "p".into(),
                country: "🇩🇪".into(),
                host: "a.test".into(),
                checks: vec![DpiCheck {
                    label: "HTTP".into(),
                    code: "200".into(),
                    up_bytes: 65_536,
                    down_bytes: 1024,
                    time_secs: 0.4,
                    status: DpiStatus::Ok,
                }],
            },
            DpiTarget {
                id: "B".into(),
                provider: "p".into(),
                country: "🇺🇸".into(),
                host: "b.test".into(),
                checks: vec![DpiCheck {
                    label: "TLS1.2".into(),
                    code: "000".into(),
                    up_bytes: 65_536,
                    down_bytes: 0,
                    time_secs: 5.0,
                    status: DpiStatus::LikelyBlocked,
                }],
            },
            DpiTarget {
                id: "C".into(),
                provider: "p".into(),
                country: "🇫🇷".into(),
                host: "c.test".into(),
                checks: vec![DpiCheck {
                    label: "HTTP".into(),
                    code: "ERR".into(),
                    up_bytes: 0,
                    down_bytes: 0,
                    time_secs: -1.0,
                    status: DpiStatus::Fail,
                }],
            },
        ];

        assert_eq!(report.ok_targets(), 1);
        assert_eq!(report.blocked_targets(), 1);
        assert_eq!(report.failed_targets(), 1);
        assert!(!report.is_clean());
    }
}
