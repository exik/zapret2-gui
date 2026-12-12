use std::cmp::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;

use super::dpi;
use super::service::{self, CREATE_NO_WINDOW};
use super::settings::Settings;
use super::strategies::Strategy;
use super::targets::{Target, TargetKind};
use super::AppPaths;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetResult {
    pub key: String,
    pub ok: bool,
    /// Pure ICMP round-trip time in milliseconds (`0` when the host did not reply).
    pub latency_ms: u128,
    /// Whether the ICMP ping itself got a reply. Older persisted results lack
    /// this field, so it defaults to `false`.
    #[serde(default)]
    pub ping_ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StrategyReport {
    pub strategy_id: String,
    pub strategy_name: String,
    pub launched: bool,
    pub error: Option<String>,
    pub passed: usize,
    pub total: usize,
    pub avg_ping_ms: u128,
    pub targets: Vec<TargetResult>,
}

impl StrategyReport {
    pub fn score(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.passed as f64 / self.total as f64
        }
    }

    /// One-line summary shared by the live test log and restored results.
    pub fn summary(&self) -> String {
        if let Some(error) = &self.error {
            format!("{}: {error}", self.strategy_name)
        } else {
            format!(
                "{}: {}/{} целей, среднее {} мс",
                self.strategy_name, self.passed, self.total, self.avg_ping_ms
            )
        }
    }
}

/// Persisted results of the last strategy test run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestRun {
    /// Local wall-clock time when the run started (`YYYY-MM-DD HH:MM:SS`).
    pub started_at: String,
    /// Unix timestamp (seconds) of the same moment, handy for sorting.
    pub started_at_unix: u64,
    pub results: Vec<StrategyReport>,
}

impl TestRun {
    pub fn new(started_at_unix: u64, started_at: String, results: Vec<StrategyReport>) -> Self {
        Self {
            started_at,
            started_at_unix,
            results,
        }
    }

    /// Reads `gui_data/last_test_results.json` next to the executable. Missing or
    /// malformed files are treated as "no previous run" instead of an error.
    pub fn load(paths: &AppPaths) -> Option<Self> {
        let text = std::fs::read_to_string(&paths.test_results_file).ok()?;
        let run = serde_json::from_str::<Self>(&text).ok()?;
        if run.results.is_empty() {
            None
        } else {
            Some(run)
        }
    }

    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        if let Some(parent) = paths.test_results_file.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("не удалось создать {}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(self)?;
        std::fs::write(&paths.test_results_file, text).with_context(|| {
            format!(
                "не удалось записать результаты теста в {}",
                paths.test_results_file.display()
            )
        })
    }
}

/// Single ranking rule for both the "ЛУЧШАЯ" badge and the completion toast:
/// more passed targets first, then lower average ping.
pub fn compare_reports(a: &StrategyReport, b: &StrategyReport) -> Ordering {
    b.passed
        .cmp(&a.passed)
        .then_with(|| a.avg_ping_ms.cmp(&b.avg_ping_ms))
        .then_with(|| a.strategy_name.cmp(&b.strategy_name))
}

pub fn sorted_reports(reports: &[StrategyReport]) -> Vec<StrategyReport> {
    let mut sorted = reports.to_vec();
    sorted.sort_by(compare_reports);
    sorted
}

/// Best strategy of a run, if at least one target passed.
pub fn best_report(reports: &[StrategyReport]) -> Option<&StrategyReport> {
    reports
        .iter()
        .filter(|report| report.passed > 0)
        .min_by(|a, b| compare_reports(a, b))
}

/// Current local time as `(unix_seconds, "YYYY-MM-DD HH:MM:SS")`.
pub fn now_local() -> (u64, String) {
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    (unix, local_stamp().unwrap_or_else(|| format_utc(unix)))
}

#[cfg(windows)]
fn local_stamp() -> Option<String> {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    // SAFETY: GetLocalTime only writes the provided SYSTEMTIME value.
    let mut time = unsafe { std::mem::zeroed::<SYSTEMTIME>() };
    unsafe { GetLocalTime(&mut time) };
    Some(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond
    ))
}

#[cfg(not(windows))]
fn local_stamp() -> Option<String> {
    None
}

fn format_utc(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    let seconds = unix % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

/// Converts days since the Unix epoch into a Gregorian date.
/// Based on Howard Hinnant's `civil_from_days` algorithm.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

struct ProcessGuard {
    process: service::DirectProcess,
}

impl ProcessGuard {
    fn new(process: service::DirectProcess) -> Self {
        Self { process }
    }
}

impl Drop for ProcessGuard {
    fn drop(&mut self) {
        // taskkill returns before the process is fully gone; wait on the child
        // handle so the next strategy cannot hit "winws2.exe is already
        // running".
        let _ = self.process.stop_and_wait();
        // WinDivert64.sys and cygwin1.dll release their handles asynchronously
        // after the process exits. The short pause gives them time to finish,
        // otherwise the next strategy can die with STATUS_DLL_INIT_FAILED
        // (0xC0000142).
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Starts a strategy, checks every target and always stops winws2 afterwards.
pub async fn test_strategy(
    paths: &AppPaths,
    strategy: &Strategy,
    settings: &Settings,
    targets: &[Target],
    timeout: Duration,
) -> StrategyReport {
    let mut report = StrategyReport {
        strategy_id: strategy.id.clone(),
        strategy_name: strategy.name.clone(),
        launched: false,
        error: None,
        passed: 0,
        total: targets.len(),
        avg_ping_ms: 0,
        targets: Vec::new(),
    };

    if service::any_service_running() {
        report.error = Some(
            "Служба zapret/zapret2 запущена. Остановите её перед запуском автотеста.".to_string(),
        );
        return report;
    }

    let process = match service::start_direct(paths, strategy, settings) {
        Ok(process) => process,
        Err(err) => {
            report.error = Some(err.to_string());
            return report;
        }
    };

    // RAII guard: stops winws2 and waits for its full exit even if the test
    // future is cancelled.
    let _guard = ProcessGuard::new(process);
    report.launched = true;
    tokio::time::sleep(Duration::from_millis(1300)).await;

    if !service::winws_running() {
        report.error = Some(
            "winws2.exe сразу завершился. Проверьте аргументы стратегии и файлы WinDivert."
                .to_string(),
        );
        return report;
    }

    let client = match reqwest::Client::builder()
        .timeout(timeout)
        .user_agent("zapret2-gui/0.1")
        .build()
    {
        Ok(client) => client,
        Err(err) => {
            report.error = Some(format!("не удалось создать HTTP-клиент: {err}"));
            return report;
        }
    };

    let mut set = JoinSet::new();
    for target in targets {
        let client = client.clone();
        let target = target.clone();
        let ping_timeout = timeout.as_millis().min(5000) as u32;
        set.spawn(async move { run_target(client, target, ping_timeout).await });
    }

    while let Some(joined) = set.join_next().await {
        if let Ok(result) = joined {
            report.targets.push(result);
        }
    }
    report.targets.sort_by_key(|result| {
        targets
            .iter()
            .position(|target| target.key == result.key)
            .unwrap_or(usize::MAX)
    });

    report.passed = report.targets.iter().filter(|result| result.ok).count();
    let ping_latencies: Vec<u128> = report
        .targets
        .iter()
        .filter(|result| result.ping_ok)
        .map(|result| result.latency_ms)
        .collect();
    if !ping_latencies.is_empty() {
        report.avg_ping_ms = ping_latencies.iter().sum::<u128>() / ping_latencies.len() as u128;
    }

    report
}

/// Runs the DPI-checkers 16-20 KiB freeze suite against one strategy: starts
/// winws2, executes the protocol checks, then always stops the engine again.
pub async fn test_dpi_strategy(
    paths: &AppPaths,
    strategy: &Strategy,
    settings: &Settings,
    suite: &[dpi::SuiteEntry],
    timeout: Duration,
) -> dpi::DpiReport {
    let mut report = dpi::DpiReport::new(strategy.id.clone(), strategy.name.clone());

    if service::any_service_running() {
        report.error = Some(
            "Служба zapret/zapret2 запущена. Остановите её перед запуском DPI-проверки."
                .to_string(),
        );
        return report;
    }

    let process = match service::start_direct(paths, strategy, settings) {
        Ok(process) => process,
        Err(err) => {
            report.error = Some(err.to_string());
            return report;
        }
    };

    let _guard = ProcessGuard::new(process);
    report.launched = true;
    tokio::time::sleep(Duration::from_millis(1300)).await;

    if !service::winws_running() {
        report.error = Some(
            "winws2.exe сразу завершился. Проверьте аргументы стратегии и файлы WinDivert."
                .to_string(),
        );
        return report;
    }

    match dpi::run_suite(suite, timeout, dpi::DEFAULT_RANGE_BYTES).await {
        Ok(targets) => report.targets = targets,
        Err(err) => report.error = Some(err.to_string()),
    }

    report
}

struct PingOutcome {
    ok: bool,
    latency_ms: Option<u128>,
    detail: String,
}

/// Measures the pure ICMP round-trip time with the system `ping.exe`
/// (same approach as zapret.ps1), hiding the console window.
async fn icmp_ping(host: &str, ping_timeout_ms: u32) -> PingOutcome {
    let output = tokio::process::Command::new("ping.exe")
        .args(["-n", "1", "-w", &ping_timeout_ms.to_string(), host])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .output()
        .await;

    match output {
        Ok(output) if output.status.success() => match parse_icmp_time(&output.stdout) {
            Some(latency_ms) => PingOutcome {
                ok: true,
                latency_ms: Some(latency_ms),
                detail: format!("ping {latency_ms} мс"),
            },
            None => PingOutcome {
                ok: true,
                latency_ms: None,
                detail: "ping ответ".to_string(),
            },
        },
        Ok(_) => PingOutcome {
            ok: false,
            latency_ms: None,
            detail: "ping таймаут".to_string(),
        },
        Err(err) => PingOutcome {
            ok: false,
            latency_ms: None,
            detail: shorten(&err.to_string()),
        },
    }
}

/// Extracts the reply time from `ping.exe` output without depending on the
/// Windows display language. Both `time=12ms`/`time<1ms` and localized forms
/// such as `время=12мс` (OEM-encoded) share the ASCII `=`/`<`, digits and an
/// `m` or a non-ASCII lead byte for the localized "ms" suffix.
fn parse_icmp_time(raw: &[u8]) -> Option<u128> {
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'=' || raw[i] == b'<' {
            let start = i + 1;
            let mut end = start;
            while end < raw.len() && raw[end].is_ascii_digit() {
                end += 1;
            }
            if end > start {
                let suffix = raw.get(end).copied().unwrap_or_default();
                if suffix == b'm' || suffix == b'M' || suffix >= 0x80 {
                    let mut value: u128 = 0;
                    for &digit in &raw[start..end] {
                        value = value * 10 + u128::from(digit - b'0');
                    }
                    return Some(value);
                }
            }
        }
        i += 1;
    }
    None
}

async fn run_target(client: reqwest::Client, target: Target, ping_timeout_ms: u32) -> TargetResult {
    let ping_host = target.ping_host().to_string();
    let (ping, http) = tokio::join!(icmp_ping(&ping_host, ping_timeout_ms), async {
        match &target.kind {
            TargetKind::Http(url) => Some(check_http(&client, url).await),
            TargetKind::Ping(_) => None,
        }
    });

    match http {
        Some((http_ok, http_detail)) => TargetResult {
            key: target.key,
            ok: http_ok,
            latency_ms: ping.latency_ms.unwrap_or(0),
            ping_ok: ping.ok,
            detail: format!("{http_detail} · {}", ping.detail),
        },
        None => TargetResult {
            key: target.key,
            ok: ping.ok,
            latency_ms: ping.latency_ms.unwrap_or(0),
            ping_ok: ping.ok,
            detail: ping.detail,
        },
    }
}

/// Availability check (the DPI-bypass signal) still uses `reqwest`.
async fn check_http(client: &reqwest::Client, url: &str) -> (bool, String) {
    match client.get(url).send().await {
        Ok(response) => {
            let status = response.status();
            (status.as_u16() < 500, format!("HTTP {}", status.as_u16()))
        }
        Err(err) => (false, shorten(&err.to_string())),
    }
}

fn shorten(text: &str) -> String {
    const MAX: usize = 90;
    if text.chars().count() <= MAX {
        text.to_string()
    } else {
        let mut shortened: String = text.chars().take(MAX).collect();
        shortened.push('…');
        shortened
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(name: &str, passed: usize, total: usize, avg_ping_ms: u128) -> StrategyReport {
        StrategyReport {
            strategy_id: name.to_string(),
            strategy_name: name.to_string(),
            launched: true,
            error: None,
            passed,
            total,
            avg_ping_ms,
            targets: Vec::new(),
        }
    }

    #[test]
    fn ranks_by_passed_then_ping() {
        let reports = vec![
            report("slow", 2, 3, 120),
            report("fast", 2, 3, 40),
            report("passed", 3, 3, 900),
            report("failed", 0, 3, 1),
        ];

        let sorted = sorted_reports(&reports);
        let names: Vec<&str> = sorted
            .iter()
            .map(|report| report.strategy_name.as_str())
            .collect();
        assert_eq!(names, ["passed", "fast", "slow", "failed"]);
        assert_eq!(best_report(&reports).unwrap().strategy_name, "passed");
    }

    #[test]
    fn parses_icmp_reply_time_in_any_language() {
        assert_eq!(parse_icmp_time(b"Reply from 1.1.1.1: bytes=32 time=12ms TTL=57"), Some(12));
        assert_eq!(parse_icmp_time(b"Reply from 1.1.1.1: bytes=32 time<1ms TTL=57"), Some(1));
        // Russian Windows: OEM-encoded "время=7мс" (digits and '=' stay ASCII).
        assert_eq!(
            parse_icmp_time(b"\x8e\xe2\xe2\xe5\xe2: \xe7\xe8\xf1\xeb\xee \xe1\xe0\xe9\xf2=32 \xe2\xf0\xe5\xec\xff=7\xac\xe1 TTL=57"),
            Some(7)
        );
        assert_eq!(parse_icmp_time(b"Request timed out."), None);
    }

    #[test]
    fn persists_and_loads_last_run() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_root(dir.path());
        let run = TestRun::new(
            1_700_000_000,
            "2023-11-14 22:13:20".to_string(),
            vec![report("alpha", 3, 3, 25)],
        );

        run.save(&paths).unwrap();
        let restored = TestRun::load(&paths).unwrap();
        assert_eq!(restored, run);
        assert_eq!(restored.results[0].avg_ping_ms, 25);

        std::fs::write(&paths.test_results_file, "{ not json").unwrap();
        assert!(TestRun::load(&paths).is_none());
    }
}
