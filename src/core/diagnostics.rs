use std::path::PathBuf;
use std::time::Duration;

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
use winreg::RegKey;

use super::service::{self, run_hidden};
use super::settings;
use super::AppPaths;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Warn,
    Error,
    Info,
}

impl CheckStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "ОК",
            Self::Warn => "ВНИМАНИЕ",
            Self::Error => "ОШИБКА",
            Self::Info => "ИНФО",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagItem {
    pub name: String,
    pub status: CheckStatus,
    pub detail: String,
}

impl DiagItem {
    fn new(name: impl Into<String>, status: CheckStatus, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status,
            detail: detail.into(),
        }
    }
}

fn output_text(output: &std::process::Output) -> String {
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    text
}

pub fn run(paths: &AppPaths) -> Vec<DiagItem> {
    let mut items = Vec::new();

    // Base Filtering Engine
    match run_hidden("sc.exe", &["query", "BFE"]) {
        Ok(output) => {
            let text = output_text(&output);
            if output.status.success() && text.to_ascii_uppercase().contains("RUNNING") {
                items.push(DiagItem::new(
                    "Базовая фильтрация (BFE)",
                    CheckStatus::Ok,
                    "Служба BFE работает",
                ));
            } else {
                items.push(DiagItem::new(
                    "Базовая фильтрация (BFE)",
                    CheckStatus::Error,
                    "Служба BFE не запущена. Для работы zapret она необходима.",
                ));
            }
        }
        Err(err) => items.push(DiagItem::new(
            "Базовая фильтрация (BFE)",
            CheckStatus::Error,
            err.to_string(),
        )),
    }

    // TCP timestamps
    let timestamps = tcp_timestamps();
    items.push(DiagItem::new(
        "Метки времени TCP",
        if timestamps {
            CheckStatus::Ok
        } else {
            CheckStatus::Warn
        },
        if timestamps {
            "Метки времени TCP включены"
        } else {
            "Метки времени TCP отключены. Нажмите «Исправить», чтобы включить их."
        },
    ));

    // System proxy
    match system_proxy() {
        Some(server) => items.push(DiagItem::new(
            "Системный прокси",
            CheckStatus::Warn,
            format!(
                "Системный прокси включён: {server}. Отключите его, если не используете прокси."
            ),
        )),
        None => items.push(DiagItem::new(
            "Системный прокси",
            CheckStatus::Ok,
            "Системный прокси не включён",
        )),
    }

    // Conflicting bypass services
    let conflicts = installed_conflicts();
    if conflicts.is_empty() {
        items.push(DiagItem::new(
            "Конфликтующие службы",
            CheckStatus::Ok,
            "Службы GoodbyeDPI / zapret1 / discordfix не найдены",
        ));
    } else {
        items.push(DiagItem::new(
            "Конфликтующие службы",
            CheckStatus::Error,
            format!("Найдены: {}", conflicts.join(", ")),
        ));
    }

    // Adguard
    match task_running("AdguardSvc.exe") {
        true => items.push(DiagItem::new(
            "Adguard",
            CheckStatus::Error,
            "AdguardSvc.exe запущен и может нарушать работу голосового чата Discord.",
        )),
        false => items.push(DiagItem::new(
            "Adguard",
            CheckStatus::Ok,
            "Процесс службы Adguard не найден",
        )),
    }

    // Killer / Intel connectivity (known WinDivert conflicts)
    let services = all_services();
    let killer: Vec<&str> = services
        .lines()
        .filter(|line| line.to_ascii_uppercase().contains("KILLER"))
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(3)
        .collect();
    if killer.is_empty() {
        items.push(DiagItem::new(
            "Службы Killer",
            CheckStatus::Ok,
            "Службы Killer не найдены",
        ));
    } else {
        items.push(DiagItem::new(
            "Службы Killer",
            CheckStatus::Error,
            format!("Найдены службы Killer: {}", killer.join(" | ")),
        ));
    }

    let intel_conflict = services.lines().any(|line| {
        let upper = line.to_ascii_uppercase();
        upper.contains("INTEL") && upper.contains("CONNECTIVITY") && upper.contains("NETWORK")
    });
    items.push(DiagItem::new(
        "Intel Connectivity",
        if intel_conflict {
            CheckStatus::Error
        } else {
            CheckStatus::Ok
        },
        if intel_conflict {
            "Служба Intel Connectivity Network Service запущена и конфликтует с zapret."
        } else {
            "Конфликтов со службой Intel Connectivity Network Service не найдено"
        },
    ));

    // IPSet state
    let mode = settings::read_ipset_mode(paths);
    items.push(DiagItem::new(
        "Фильтр IPSet",
        CheckStatus::Info,
        format!("Текущий режим: {}", mode.label()),
    ));

    // Service / process. A machine may only have the original Flowseal
    // `zapret` service, so report whichever one the GUI detected.
    let status = service::snapshot();
    let service_label = if status.service_name.is_empty() {
        "Служба zapret/zapret2".to_string()
    } else {
        format!("Служба {}", status.service_name)
    };
    items.push(DiagItem::new(
        service_label,
        if status.service_running {
            CheckStatus::Ok
        } else if status.service_installed {
            CheckStatus::Warn
        } else {
            CheckStatus::Info
        },
        if status.service_running {
            "Установлена и работает"
        } else if status.service_installed {
            "Установлена, но остановлена"
        } else {
            "Не установлена"
        },
    ));

    items
}

pub fn tcp_timestamps() -> bool {
    let Ok(output) = run_hidden("netsh.exe", &["interface", "tcp", "show", "global"]) else {
        return false;
    };
    let text = output_text(&output);
    let mut found_line = None;
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("timestamps") || lower.contains("времени") || lower.contains("отметк")
        {
            found_line = Some(lower);
            break;
        }
    }
    found_line.is_some_and(|line| {
        line.contains("enabled") || line.contains("включ") || line.contains("enable")
    })
}

pub fn enable_tcp_timestamps() -> Result<String, String> {
    let output = run_hidden(
        "netsh.exe",
        &["interface", "tcp", "set", "global", "timestamps=enabled"],
    )
    .map_err(|err| err.to_string())?;
    if output.status.success() {
        Ok("Метки времени TCP включены".to_string())
    } else {
        Err(output_text(&output).trim().to_string())
    }
}

fn system_proxy() -> Option<String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Internet Settings",
            KEY_READ,
        )
        .ok()?;
    let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
    if enabled == 0 {
        return None;
    }
    let server: String = key.get_value("ProxyServer").unwrap_or_default();
    Some(if server.is_empty() {
        "включён (сервер не указан)".to_string()
    } else {
        server
    })
}

pub const KNOWN_CONFLICTS: [&str; 4] = ["GoodbyeDPI", "discordfix_zapret", "winws1", "winws2"];

pub fn installed_conflicts() -> Vec<String> {
    let mut found = Vec::new();
    for name in KNOWN_CONFLICTS {
        let Ok(output) = run_hidden("sc.exe", &["query", name]) else {
            continue;
        };
        if output.status.success()
            && output_text(&output)
                .to_ascii_lowercase()
                .contains(&name.to_ascii_lowercase())
        {
            found.push(name.to_string());
        }
    }
    found
}

pub fn running_conflicts() -> Vec<String> {
    let mut found = Vec::new();
    for name in KNOWN_CONFLICTS {
        let Ok(output) = run_hidden("sc.exe", &["query", name]) else {
            continue;
        };
        if output.status.success()
            && output_text(&output)
                .to_ascii_uppercase()
                .contains("RUNNING")
        {
            found.push(name.to_string());
        }
    }
    found
}

pub fn stop_conflicting_services() -> Vec<String> {
    let mut log = Vec::new();
    for name in running_conflicts() {
        match run_hidden("sc.exe", &["stop", &name]) {
            Ok(output) if output.status.success() => log.push(format!("служба {name} остановлена")),
            Ok(output) => log.push(format!(
                "не удалось остановить службу {name}: {}",
                output_text(&output).trim()
            )),
            Err(err) => log.push(format!("не удалось остановить службу {name}: {err}")),
        }
    }
    if log.is_empty() {
        log.push("запущенных конфликтующих служб не найдено".to_string());
    }
    log
}

pub fn all_services() -> String {
    run_hidden("sc.exe", &["query"])
        .map(|output| output_text(&output))
        .unwrap_or_default()
}

fn task_running(image: &str) -> bool {
    let filter = format!("IMAGENAME eq {image}");
    run_hidden("tasklist.exe", &["/FI", &filter, "/NH"])
        .map(|output| {
            output_text(&output)
                .to_ascii_lowercase()
                .contains(&image.to_ascii_lowercase())
        })
        .unwrap_or(false)
}

fn appdata_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

/// Clears the Chromium caches used by all Discord branches, closing Discord
/// first (mirrors the official service.bat diagnostics).
pub fn clear_discord_cache() -> Vec<String> {
    let mut log = Vec::new();
    let Some(appdata) = appdata_dir() else {
        return vec!["Переменная %APPDATA% не определена".to_string()];
    };

    let branches = [
        ("discord", "Discord.exe", "Discord"),
        ("discordptb", "DiscordPTB.exe", "Discord PTB"),
        ("discordcanary", "DiscordCanary.exe", "Discord Canary"),
        (
            "discorddevelopment",
            "DiscordDevelopment.exe",
            "Discord Development",
        ),
    ];

    let mut found = false;
    for (folder, process, label) in branches {
        let dir = appdata.join(folder);
        if !dir.is_dir() {
            continue;
        }
        found = true;
        let image_filter = format!("IMAGENAME eq {process}");
        if run_hidden("tasklist.exe", &["/FI", &image_filter, "/NH"])
            .map(|out| {
                output_text(&out)
                    .to_ascii_lowercase()
                    .contains(&process.to_ascii_lowercase())
            })
            .unwrap_or(false)
        {
            let _ = run_hidden("taskkill.exe", &["/IM", process, "/F"]);
            std::thread::sleep(Duration::from_millis(300));
            log.push(format!("{label}: процесс закрыт"));
        }

        for cache in ["Cache", "Code Cache", "GPUCache"] {
            let cache_dir = dir.join(cache);
            if cache_dir.is_dir() {
                match std::fs::remove_dir_all(&cache_dir) {
                    Ok(()) => log.push(format!("{label}: удалена папка {}", cache_dir.display())),
                    Err(err) => log.push(format!(
                        "{label}: не удалось удалить {} ({err})",
                        cache_dir.display()
                    )),
                }
            }
        }
    }

    if !found {
        log.push("Установки Discord не найдены".to_string());
    }
    log
}
