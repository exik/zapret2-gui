use std::time::Duration;

use dioxus::prelude::*;

use crate::core::{
    assets,
    diagnostics::{self, CheckStatus, DiagItem},
    dpi,
    service,
    settings::{self, GameFilterMode, IpsetMode, YoutubeWsMode},
    targets,
    tester::{self, StrategyReport},
};

use super::app::Tab;
use super::app::{
    add_log, install_service, mark_settings_changed, persist_settings, selected_strategy,
    show_toast, TestKind, TestRequest, Toast, ToastKind, Ui,
};

fn set_game_filter_mode(ui: Ui, mode: GameFilterMode) {
    let mut settings_signal = ui.settings;
    let mut changed = false;
    settings_signal.with_mut(|settings| {
        if settings.game_filter != mode {
            settings.game_filter = mode;
            changed = true;
        }
    });
    if changed {
        persist_settings(ui);
        mark_settings_changed(ui);
    }
}

fn apply_ipset_mode(ui: Ui, mode: IpsetMode) {
    let paths = ui.paths.read().clone();
    let mut settings_signal = ui.settings;
    let mut ipset_signal = ui.ipset;
    let changed = settings_signal.read().ipset_mode != mode;
    match assets::apply_ipset(&paths, mode) {
        Ok(()) => {
            settings_signal.with_mut(|settings| settings.ipset_mode = mode);
            ipset_signal.set(mode);
            persist_settings(ui);
            add_log(ui.logs, format!("Режим IPSet переключён: {}", mode.label()));
            show_toast(ui.toast, ToastKind::Ok, format!("IPSet: {}", mode.label()));
            if changed {
                mark_settings_changed(ui);
            }
        }
        Err(err) => show_toast(ui.toast, ToastKind::Error, format!("IPSet: {err}")),
    }
}

/// Saves the YouTube WS mode. The service is left untouched: changing a mode
/// that participates in the service command line only marks the settings as
/// requiring a reinstall, which the banner on the Settings tab offers to do.
fn apply_youtube_ws_mode(ui: Ui, mode: YoutubeWsMode) {
    let mut settings_signal = ui.settings;
    let mut changed = false;
    settings_signal.with_mut(|settings| {
        if settings.youtube_ws != mode {
            settings.youtube_ws = mode;
            changed = true;
        }
    });
    if !changed {
        return;
    }
    persist_settings(ui);
    add_log(ui.logs, format!("YouTube WS: {}", mode.label()));
    mark_settings_changed(ui);
}

#[component]
pub fn Sidebar(ui: Ui, active: Tab) -> Element {
    let status = ui.status.read().clone();
    let mut tab = ui.tab;

    let dashboard_cls = if active == Tab::Dashboard {
        "nav-item active"
    } else {
        "nav-item"
    };
    let settings_cls = if active == Tab::Settings {
        "nav-item active"
    } else {
        "nav-item"
    };
    let tests_cls = if active == Tab::Tests {
        "nav-item active"
    } else {
        "nav-item"
    };
    let admin_cls = if status.elevated {
        "admin-pill ok"
    } else {
        "admin-pill warn"
    };
    let admin_text = if status.elevated {
        "Администратор"
    } else {
        "Ограниченный режим"
    };
    let on_open_flowseal = move |evt: MouseEvent| {
        evt.prevent_default();
        if let Err(err) = service::open_url("https://github.com/Flowseal/zapret-discord-youtube") {
            show_toast(ui.toast, ToastKind::Error, err.to_string());
        }
    };

    rsx! {
        aside { class: "sidebar",
            nav { class: "nav",
                button {
                    class: "{dashboard_cls}",
                    onclick: move |_| tab.set(Tab::Dashboard),
                    span { class: "nav-icon", "◈" }
                    span { "Главная" }
                }
                button {
                    class: "{settings_cls}",
                    onclick: move |_| tab.set(Tab::Settings),
                    span { class: "nav-icon", "⚙" }
                    span { "Настройки" }
                }
                button {
                    class: "{tests_cls}",
                    onclick: move |_| tab.set(Tab::Tests),
                    span { class: "nav-icon", "◎" }
                    span { "Тесты и диагностика" }
                }
            }
            div { class: "sidebar-spacer" }
            div { class: "sidebar-foot",
                div { class: "{admin_cls}",
                    span { class: "dot" }
                    span { "{admin_text}" }
                }
                div { class: "side-note",
                    "Ресурсы "
                    a {
                        class: "side-link",
                        href: "https://github.com/Flowseal/zapret-discord-youtube",
                        onclick: on_open_flowseal,
                        "Flowseal"
                    }
                    " · 2.0.0"
                }
            }
        }
    }
}

#[component]
pub fn DashboardView(ui: Ui) -> Element {
    let settings = ui.settings.read().clone();
    let strategies_list = ui.strategies.read().clone();
    let status = ui.status.read().clone();
    let ipset = *ui.ipset.read();
    let busy = *ui.service_busy.read();
    let logs = ui.logs.read().clone();
    let selected = selected_strategy(&settings, &strategies_list);
    let selected_id = selected
        .as_ref()
        .map(|strategy| strategy.id.clone())
        .unwrap_or_default();
    let service_installed = status.service_installed;
    let service_running = status.service_running;
    let elevated = status.elevated;
    let has_strategy = selected.is_some();
    let selected_name = selected
        .as_ref()
        .map(|strategy| strategy.name.clone())
        .unwrap_or_else(|| "Стратегии не найдены".to_string());
    let selected_file = selected
        .as_ref()
        .map(|strategy| strategy.path.display().to_string())
        .unwrap_or_default();
    let state_chip = if service_running {
        "chip ok"
    } else if service_installed {
        "chip warn"
    } else {
        "chip"
    };
    let state_text = if service_running {
        "Служба запущена"
    } else if service_installed {
        "Служба остановлена"
    } else {
        "Служба не установлена"
    };
    let service_state_text = if service_running {
        if status.service_name.is_empty() {
            "работает".to_string()
        } else {
            format!("работает · {}", status.service_name)
        }
    } else if service_installed {
        if status.service_name.is_empty() {
            "остановлена".to_string()
        } else {
            format!("остановлена · {}", status.service_name)
        }
    } else {
        "не установлена".to_string()
    };
    let game_filter_chip = if settings.game_filter == GameFilterMode::Disabled {
        "chip"
    } else {
        "chip info"
    };
    let game_filter_text = if settings.game_filter == GameFilterMode::Disabled {
        "Фильтр игр: выключен".to_string()
    } else {
        format!("Фильтр игр: {}", settings.game_filter.label())
    };
    let last_logs: Vec<String> = logs.iter().rev().take(7).cloned().collect();

    // Strategy picker
    let mut settings_signal = ui.settings;
    let ui_for_strategy = ui;
    let on_strategy = move |evt: FormEvent| {
        let value = evt.value();
        settings_signal.with_mut(|settings| settings.strategy = Some(value));
        persist_settings(ui_for_strategy);
    };

    // Install / reinstall service
    let ui_for_install = ui;
    let on_install = move |_| install_service(ui_for_install);

    // Delete service
    let ui_for_delete = ui;
    let on_delete = move |_| {
        if *ui_for_delete.service_busy.read() {
            return;
        }
        let mut busy_signal = ui_for_delete.service_busy;
        busy_signal.set(true);
        let mut ui_task = ui_for_delete;
        spawn(async move {
            let result = tokio::task::spawn_blocking(service::delete_service).await;
            match result {
                Ok(Ok(())) => {
                    let message = "Служба остановлена и удалена".to_string();
                    add_log(ui_task.logs, message.clone());
                    show_toast(ui_task.toast, ToastKind::Ok, message);
                }
                Ok(Err(err)) => {
                    let message = format!("Не удалось удалить службу: {err}");
                    add_log(ui_task.logs, message.clone());
                    show_toast(ui_task.toast, ToastKind::Error, message);
                }
                Err(err) => {
                    let message = format!("Задача удаления службы завершилась с ошибкой: {err}");
                    add_log(ui_task.logs, message.clone());
                    show_toast(ui_task.toast, ToastKind::Error, message);
                }
            }
            ui_task.status.set(service::snapshot());
            busy_signal.set(false);
        });
    };

    let ui_for_folder = ui;
    let root_for_folder = ui.paths.read().root.clone();
    let on_open_folder = move |_| {
        if let Err(err) = service::open_path(&root_for_folder) {
            show_toast(ui_for_folder.toast, ToastKind::Error, err.to_string());
        }
    };

    rsx! {
        header { class: "page-head",
            div {
                h1 { "Главная" }
                p { "Управляйте обходом через службу Windows: установка, обновление и запуск для выбранной стратегии." }
            }
            div { class: "head-state",
                div { class: "{state_chip}",
                    span { class: "dot" }
                    span { "{state_text}" }
                }
                div { class: "{game_filter_chip}",
                    span { "{game_filter_text}" }
                }
                div { class: "chip",
                    span { "{ipset.label()}" }
                    span { class: "chip-sep", "·" }
                    span { "IPSet" }
                }
            }
        }

        if !elevated {
            div { class: "banner warn",
                span { class: "banner-icon", "!" }
                div {
                    strong { "Приложение запущено без прав администратора." }
                    span { " Установка, переустановка и запуск службы Windows не будут работать. Перезапустите приложение с повышением прав (UAC)." }
                }
            }
        }

        div { class: "grid-2",
            section { class: "card hero",
                div { class: "hero-glow" }
                div { class: "hero-top",
                    div {
                        h2 { "{selected_name}" }
                        p { class: "muted small", "{selected_file}" }
                    }
                }
                div { class: "hero-state",
                    div { class: "mini-row",
                        span { class: "mini-label", "Движок winws2" }
                        span { class: if status.process_running { "mini-value ok" } else { "mini-value" },
                            if status.process_running { "работает" } else { "не работает" }
                        }
                    }
                    div { class: "mini-row",
                        span { class: "mini-label", "Служба Windows" }
                        span { class: if service_running { "mini-value ok" } else if service_installed { "mini-value warn" } else { "mini-value" },
                            "{service_state_text}"
                        }
                    }
                }

                if !service_installed {
                    div { class: "btn-row service-actions",
                        button {
                            class: "btn primary",
                            disabled: busy || !has_strategy,
                            onclick: on_install,
                            if busy { "Установка…" } else { "Установить службу" }
                        }
                    }
                    p { class: "hint",
                        "Служба Windows будет создана и запущена с выбранной стратегией и текущими настройками фильтра игр, портов и YouTube WS."
                    }
                } else {
                    div { class: "btn-row service-actions",
                        button {
                            class: "btn primary",
                            disabled: busy || !has_strategy,
                            onclick: on_install,
                            "Переустановить службу"
                        }
                        button {
                            class: "btn danger",
                            disabled: busy,
                            onclick: on_delete,
                            "Удалить службу"
                        }
                        button {
                            class: "btn ghost",
                            disabled: busy,
                            onclick: on_open_folder,
                            "Открыть папку"
                        }
                    }
                    p { class: "hint",
                        "Переустановка применяет выбранную стратегию и настройки фильтра игр, портов и YouTube WS."
                    }
                }
            }

            div { class: "stack",
                section { class: "card",
                    div { class: "card-head",
                        div {
                            h3 { "Стратегия" }
                        }
                        span { class: "count", "{strategies_list.len()}" }
                    }
                    select {
                        class: "select",
                        value: "{selected_id}",
                        disabled: busy || strategies_list.is_empty(),
                        onchange: on_strategy,
                        for strategy in strategies_list.iter() {
                            option { value: "{strategy.id}", "{strategy.name}" }
                        }
                    }
                    p { class: "hint",
                        "Чтобы применить другую стратегию к установленной службе, выберите её и нажмите «Переустановить (обновить) службу»."
                    }
                }
            }
        }

        section { class: "card logs-card",
            div { class: "card-head",
                div {
                    h3 { "Журнал событий" }
                    p { class: "muted small", "Последние действия приложения" }
                }
                span { class: "live-dot" }
            }
            div { class: "log-list",
                for entry in last_logs.iter() {
                    div { class: "log-line", "{entry}" }
                }
            }
        }
    }
}

#[component]
pub fn SettingsView(ui: Ui) -> Element {
    let settings = ui.settings.read().clone();
    let ipset = *ui.ipset.read();
    let fakes = ui.fakes.read().clone();
    let discord_fake = ui.discord_fake.read().clone().unwrap_or_default();
    let game_fake = ui.game_fake.read().clone().unwrap_or_default();
    let paths = ui.paths.read().clone();
    let settings_dirty = *ui.settings_dirty.read();
    let service_installed = ui.status.read().service_installed;
    let service_busy = *ui.service_busy.read();
    let mut tcp_draft = use_signal(|| settings.game_filter_tcp.clone());
    let mut udp_draft = use_signal(|| settings.game_filter_udp.clone());

    let mut settings_signal = ui.settings;
    let mut fakes_signal = ui.fakes;
    let mut discord_signal = ui.discord_fake;
    let mut game_signal = ui.game_fake;
    let ui_copy = ui;

    let ui_for_reinstall = ui;
    let on_reinstall = move |_| install_service(ui_for_reinstall);

    let apply_ports = move |_| {
        let tcp = tcp_draft.read().clone();
        let udp = udp_draft.read().clone();
        if !settings::is_valid_ports(&tcp) {
            show_toast(
                ui_copy.toast,
                ToastKind::Error,
                "Порты TCP: используйте формат 443, 1024-65535 и т. п.",
            );
            return;
        }
        if !settings::is_valid_ports(&udp) {
            show_toast(
                ui_copy.toast,
                ToastKind::Error,
                "Порты UDP: используйте формат 443, 1024-65535 и т. п.",
            );
            return;
        }
        let changed = {
            let current = settings_signal.read();
            current.game_filter_tcp != tcp || current.game_filter_udp != udp
        };
        settings_signal.with_mut(|settings| {
            settings.game_filter_tcp = tcp;
            settings.game_filter_udp = udp;
        });
        persist_settings(ui_copy);
        show_toast(ui_copy.toast, ToastKind::Ok, "Диапазоны портов сохранены");
        if changed {
            mark_settings_changed(ui_copy);
        }
    };

    let paths_for_fake = paths.clone();
    let ui_for_fake = ui;
    let set_discord = move |evt: FormEvent| {
        let name = evt.value();
        if name.is_empty() {
            return;
        }
        let changed = settings_signal.read().discord_fake.as_deref() != Some(name.as_str());
        match assets::set_fake(&paths_for_fake, assets::FakeKind::Discord, &name) {
            Ok(()) => {
                discord_signal.set(Some(name.clone()));
                settings_signal.with_mut(|settings| settings.discord_fake = Some(name.clone()));
                persist_settings(ui_for_fake);
                add_log(
                    ui_for_fake.logs,
                    format!(
                        "Фейк {} заменён на {name}",
                        assets::FakeKind::Discord.label()
                    ),
                );
                show_toast(ui_for_fake.toast, ToastKind::Ok, "Фейк Discord обновлён");
                if changed {
                    mark_settings_changed(ui_for_fake);
                }
            }
            Err(err) => show_toast(
                ui_for_fake.toast,
                ToastKind::Error,
                format!("Фейк Discord: {err}"),
            ),
        }
    };

    let paths_for_game = paths.clone();
    let ui_for_game = ui;
    let set_game = move |evt: FormEvent| {
        let name = evt.value();
        if name.is_empty() {
            return;
        }
        let changed = settings_signal.read().game_fake.as_deref() != Some(name.as_str());
        match assets::set_fake(&paths_for_game, assets::FakeKind::Game, &name) {
            Ok(()) => {
                game_signal.set(Some(name.clone()));
                settings_signal.with_mut(|settings| settings.game_fake = Some(name.clone()));
                persist_settings(ui_for_game);
                add_log(
                    ui_for_game.logs,
                    format!("Фейк {} заменён на {name}", assets::FakeKind::Game.label()),
                );
                show_toast(ui_for_game.toast, ToastKind::Ok, "Игровой фейк обновлён");
                if changed {
                    mark_settings_changed(ui_for_game);
                }
            }
            Err(err) => show_toast(
                ui_for_game.toast,
                ToastKind::Error,
                format!("Игровой фейк: {err}"),
            ),
        }
    };

    let paths_for_refresh = paths.clone();
    let ui_for_refresh = ui;
    let refresh_fakes = move |_| {
        fakes_signal.set(assets::list_fakes(&paths_for_refresh));
        discord_signal.set(assets::current_fake(
            &paths_for_refresh,
            assets::FakeKind::Discord,
        ));
        game_signal.set(assets::current_fake(
            &paths_for_refresh,
            assets::FakeKind::Game,
        ));
        show_toast(
            ui_for_refresh.toast,
            ToastKind::Ok,
            "Список фейков обновлён",
        );
    };

    let disabled_cls = if settings.game_filter == GameFilterMode::Disabled {
        "seg active"
    } else {
        "seg"
    };
    let all_cls = if settings.game_filter == GameFilterMode::TcpUdp {
        "seg active"
    } else {
        "seg"
    };
    let tcp_cls = if settings.game_filter == GameFilterMode::Tcp {
        "seg active"
    } else {
        "seg"
    };
    let udp_cls = if settings.game_filter == GameFilterMode::Udp {
        "seg active"
    } else {
        "seg"
    };

    rsx! {
        header { class: "page-head",
            div {
                h1 { "Настройки" }
                p { "Настройте фильтры, замените активные фейки и синхронизируйте флаги официальных .bat-файлов." }
            }
        }

        if settings_dirty {
            div { class: "banner settings-banner",
                span { class: "banner-icon", "!" }
                div { class: "banner-copy",
                    if service_installed {
                        strong { "Настройки изменены." }
                        span { " Нажмите «Переустановить службу», чтобы применить изменения." }
                    } else {
                        strong { "Настройки сохранены." }
                        span { " Установите службу на главной вкладке для запуска." }
                    }
                }
                if service_installed {
                    button {
                        class: "btn primary small",
                        disabled: service_busy,
                        onclick: on_reinstall,
                        if service_busy { "Переустановка…" } else { "Переустановить службу" }
                    }
                }
            }
        }

        div { class: "grid-2",
            section { class: "card",
                div { class: "card-head",
                    div {
                        h3 { "Game Filter" }
                        p { class: "muted small", "Дополнительные диапазоны TCP/UDP для фильтров winws2" }
                    }
                    span { class: "count", "{settings.game_filter.label()}" }
                }
                div { class: "segmented",
                    button { class: "{disabled_cls}", onclick: move |_| set_game_filter_mode(ui, GameFilterMode::Disabled), "Выключен" }
                    button { class: "{all_cls}", onclick: move |_| set_game_filter_mode(ui, GameFilterMode::TcpUdp), "TCP + UDP" }
                    button { class: "{tcp_cls}", onclick: move |_| set_game_filter_mode(ui, GameFilterMode::Tcp), "TCP" }
                    button { class: "{udp_cls}", onclick: move |_| set_game_filter_mode(ui, GameFilterMode::Udp), "UDP" }
                }
                div { class: "field-grid",
                    label { class: "field",
                        span { "Диапазон портов TCP" }
                        input {
                            class: "input",
                            value: "{tcp_draft}",
                            placeholder: "1024-65535",
                            oninput: move |evt| tcp_draft.set(evt.value()),
                        }
                    }
                    label { class: "field",
                        span { "Диапазон портов UDP" }
                        input {
                            class: "input",
                            value: "{udp_draft}",
                            placeholder: "1024-65535",
                            oninput: move |evt| udp_draft.set(evt.value()),
                        }
                    }
                }
                div { class: "btn-row",
                    button { class: "btn primary", onclick: apply_ports, "Применить порты" }
                }
            }

            section { class: "card",
                div { class: "card-head",
                    div {
                        h3 { "Фильтр IPSet" }
                        p { class: "muted small", "Управляет использованием lists/ipset-all.txt" }
                    }
                }
                div { class: "choice-list compact",
                    for mode in IpsetMode::ALL {
                        button {
                            class: if ipset == mode { "choice active" } else { "choice" },
                            onclick: move |_| apply_ipset_mode(ui, mode),
                            span { class: "choice-radio" }
                            span { class: "choice-copy",
                                strong { "{mode.label()}" }
                                small { "{mode.description()}" }
                            }
                        }
                    }
                }
            }
        }

        section { class: "card youtube-ws-card",
            div { class: "card-head",
                div {
                    h3 { "YouTube WS" }
                }
            }
            div { class: "segmented",
                for mode in YoutubeWsMode::ALL {
                    button {
                        class: if settings.youtube_ws == mode { "seg active" } else { "seg" },
                        onclick: move |_| apply_youtube_ws_mode(ui, mode),
                        "{mode.label()}"
                    }
                }
            }
            p { class: "hint",
                "Изменение режима сохраняется в settings.json и utils/youtube_ws.enabled. Для применения переустановите службу"
            }
        }

        section { class: "card",
            div { class: "card-head",
                div {
                    h3 { "Активные фейки" }
                }
                button { class: "btn ghost small", onclick: refresh_fakes, "Обновить" }
            }
            div { class: "field-grid",
                label { class: "field",
                    span { "Фейк Discord UDP" }
                    select {
                        class: "select",
                        value: "{discord_fake}",
                        onchange: set_discord,
                        option { value: "", "Свой / неизвестный" }
                        for name in fakes.iter() {
                            option { value: "{name}", "{name}" }
                        }
                    }
                    small { class: "hint", "Цель: bin/ACTIVE_DISCORD_UDP.bin" }
                }
                label { class: "field",
                    span { "Фейк игрового UDP" }
                    select {
                        class: "select",
                        value: "{game_fake}",
                        onchange: set_game,
                        option { value: "", "Свой / неизвестный" }
                        for name in fakes.iter() {
                            option { value: "{name}", "{name}" }
                        }
                    }
                    small { class: "hint", "Цель: bin/ACTIVE_GAME_UDP.bin" }
                }
            }
        }

        section { class: "card subtle",
            div { class: "kv",
                span { "Каталог установки" }
                code { "{paths.root.display()}" }
            }
            div { class: "kv",
                span { "winws2.exe" }
                code { "{paths.winws().display()}" }
            }
            div { class: "kv",
                span { "settings.json" }
                code { "{paths.settings_file.display()}" }
            }
        }
    }
}

#[component]
pub fn TestsView(ui: Ui) -> Element {
    let strategies_list = ui.strategies.read().clone();
    let status = ui.status.read().clone();
    let test_state = ui.tester.read().clone();
    let diag = ui.diag.read().clone();
    let update_busy = *ui.update_busy.read();
    let hosts_busy = *ui.hosts_busy.read();
    let diag_busy = *ui.diag_busy.read();
    let mut only_selected = use_signal(|| false);
    let mut test_kind = use_signal(|| TestKind::Standard);
    let selected_kind = *test_kind.read();
    let ui_copy = ui;
    let paths = ui.paths.read().clone();

    let total = test_state.total.max(1);
    let progress = (test_state.current as f64 / total as f64 * 100.0).clamp(0.0, 100.0);
    let bar_style = format!("width: {progress:.1}%");
    let progress_text = format!("{}/{} стратегий", test_state.current, test_state.total);
    let running = test_state.running;
    let progress_label = if running {
        test_state.current_name.clone()
    } else if test_state.reports.is_empty() && test_state.dpi_reports.is_empty() {
        "Готово".to_string()
    } else if test_state.started_at.is_empty() {
        "Последний запуск".to_string()
    } else {
        format!("Последний запуск · {}", test_state.started_at)
    };
    let sorted_reports = tester::sorted_reports(&test_state.reports);
    let best_report = tester::best_report(&test_state.reports);
    let best_id = best_report.map(|report| report.strategy_id.clone());
    let best_name = best_report.map(|report| report.strategy_name.clone());
    let best_summary = best_name
        .as_ref()
        .map(|name| format!("Лучшая стратегия: {name}"));
    let dpi_best_summary = if test_state.kind == TestKind::Dpi {
        dpi::best_report(&test_state.dpi_reports).map(|report| {
            format!(
                "Лучшая по DPI: {} · {} целей с зависанием из {}",
                report.strategy_name,
                report.blocked_targets(),
                report.targets.len()
            )
        })
    } else {
        None
    };
    let targets_count = targets::load(&paths.utils.join("targets.txt")).len();
    let tester_subtitle = if selected_kind == TestKind::Dpi {
        "DPI-checkers (TCP 16–20) · POST 64 КБ, детект зависания после 16–20 КБ".to_string()
    } else {
        format!("{targets_count} целей из utils/targets.txt · HTTP + ping")
    };
    let test_logs: Vec<String> = test_state.log.iter().rev().take(6).cloned().collect();

    let update_lists = {
        let mut ui_task = ui_copy;
        let paths = paths.clone();
        move |_| {
            if *ui_task.update_busy.read() {
                return;
            }
            let mut busy = ui_task.update_busy;
            busy.set(true);
            let paths = paths.clone();
            spawn(async move {
                let client = reqwest::Client::builder()
                    .timeout(Duration::from_secs(60))
                    .user_agent("zapret2-gui/0.1")
                    .build();
                let result = match client {
                    Ok(client) => assets::update_all(&client, &paths).await,
                    Err(err) => Err(anyhow::anyhow!("HTTP-клиент: {err}")),
                };
                match result {
                    Ok(lines) => {
                        ui_task.ipset.set(assets::ipset_mode(&paths));
                        let message = lines.join(" · ");
                        add_log(ui_task.logs, message.clone());
                        show_toast(ui_task.toast, ToastKind::Ok, message);
                    }
                    Err(err) => {
                        let message = format!("Не удалось обновить списки: {err}");
                        add_log(ui_task.logs, message.clone());
                        show_toast(ui_task.toast, ToastKind::Error, message);
                    }
                }
                busy.set(false);
            });
        }
    };

    let update_hosts = {
        let ui_task = ui_copy;
        let paths = paths.clone();
        move |_| {
            if *ui_task.hosts_busy.read() {
                return;
            }
            if !service::is_elevated() {
                show_toast(
                    ui_task.toast,
                    ToastKind::Error,
                    "Для обновления файла hosts запустите приложение от имени администратора.",
                );
                return;
            }
            let mut busy = ui_task.hosts_busy;
            busy.set(true);
            let paths = paths.clone();
            spawn(async move {
                let client = reqwest::Client::builder()
                    .timeout(Duration::from_secs(60))
                    .user_agent("zapret2-gui/0.1")
                    .build();
                let result = match client {
                    Ok(client) => assets::update_hosts(&client, &paths).await,
                    Err(err) => Err(anyhow::anyhow!("HTTP-клиент: {err}")),
                };
                match result {
                    Ok(message) => {
                        add_log(ui_task.logs, message.clone());
                        show_toast(ui_task.toast, ToastKind::Ok, message);
                    }
                    Err(err) => {
                        let message = format!("Не удалось обновить файл hosts: {err}");
                        add_log(ui_task.logs, message.clone());
                        show_toast(ui_task.toast, ToastKind::Error, message);
                    }
                }
                busy.set(false);
            });
        }
    };

    let run_diag = {
        let mut ui_task = ui_copy;
        let paths = paths.clone();
        move |_| {
            if *ui_task.diag_busy.read() {
                return;
            }
            let mut busy = ui_task.diag_busy;
            busy.set(true);
            let paths = paths.clone();
            spawn(async move {
                let result = tokio::task::spawn_blocking(move || diagnostics::run(&paths)).await;
                if let Ok(items) = result {
                    let errors = items
                        .iter()
                        .filter(|item| item.status == CheckStatus::Error)
                        .count();
                    ui_task.diag.set(items);
                    let message = if errors == 0 {
                        "Диагностика завершена: критических проблем не найдено".to_string()
                    } else {
                        format!("Диагностика завершена: критических проблем — {errors}")
                    };
                    add_log(ui_task.logs, message.clone());
                    show_toast(ui_task.toast, ToastKind::Info, message);
                } else {
                    show_toast(
                        ui_task.toast,
                        ToastKind::Error,
                        "Задача диагностики завершилась с ошибкой",
                    );
                }
                busy.set(false);
            });
        }
    };

    let fix_timestamps = {
        let mut ui_task = ui_copy;
        let paths = paths.clone();
        move |_| {
            if *ui_task.diag_busy.read() {
                return;
            }
            let mut busy = ui_task.diag_busy;
            busy.set(true);
            let paths = paths.clone();
            spawn(async move {
                let result = tokio::task::spawn_blocking(diagnostics::enable_tcp_timestamps).await;
                match result {
                    Ok(Ok(message)) => {
                        show_toast(ui_task.toast, ToastKind::Ok, message.clone());
                        add_log(ui_task.logs, message);
                    }
                    Ok(Err(err)) => show_toast(
                        ui_task.toast,
                        ToastKind::Error,
                        format!("Метки времени TCP: {err}"),
                    ),
                    Err(err) => show_toast(
                        ui_task.toast,
                        ToastKind::Error,
                        format!("Задача установки меток времени TCP: {err}"),
                    ),
                }
                let items = tokio::task::spawn_blocking(move || diagnostics::run(&paths)).await;
                if let Ok(items) = items {
                    ui_task.diag.set(items);
                }
                busy.set(false);
            });
        }
    };

    let clear_cache = {
        let ui_task = ui_copy;
        move |_| {
            if *ui_task.diag_busy.read() {
                return;
            }
            let mut busy = ui_task.diag_busy;
            busy.set(true);
            spawn(async move {
                let result = tokio::task::spawn_blocking(diagnostics::clear_discord_cache).await;
                match result {
                    Ok(lines) => {
                        for line in lines.iter() {
                            add_log(ui_task.logs, line.clone());
                        }
                        show_toast(
                            ui_task.toast,
                            ToastKind::Info,
                            format!("Кэш Discord: {}", lines.join(" · ")),
                        );
                    }
                    Err(err) => show_toast(
                        ui_task.toast,
                        ToastKind::Error,
                        format!("Задача очистки кэша Discord: {err}"),
                    ),
                }
                busy.set(false);
            });
        }
    };

    let stop_conflicts = {
        let mut ui_task = ui_copy;
        let paths = paths.clone();
        move |_| {
            if *ui_task.diag_busy.read() {
                return;
            }
            let mut busy = ui_task.diag_busy;
            busy.set(true);
            let paths = paths.clone();
            spawn(async move {
                let result =
                    tokio::task::spawn_blocking(diagnostics::stop_conflicting_services).await;
                match result {
                    Ok(lines) => {
                        for line in lines.iter() {
                            add_log(ui_task.logs, line.clone());
                        }
                        show_toast(ui_task.toast, ToastKind::Info, lines.join(" · "));
                    }
                    Err(err) => show_toast(
                        ui_task.toast,
                        ToastKind::Error,
                        format!("Задача остановки конфликтов: {err}"),
                    ),
                }
                let items = tokio::task::spawn_blocking(move || diagnostics::run(&paths)).await;
                if let Ok(items) = items {
                    ui_task.diag.set(items);
                }
                busy.set(false);
            });
        }
    };

    let start_tests = {
        let mut ui_task = ui_copy;
        move |_| {
            if ui_task.tester.read().running {
                return;
            }
            ui_task.tester_start_trigger.set(Some(TestRequest {
                only_selected: *only_selected.read(),
                kind: selected_kind,
            }));
        }
    };

    let cancel_tests = {
        let mut tester_signal = ui.tester;
        move |_| {
            tester_signal.with_mut(|state| {
                if state.running {
                    state.cancel_requested = true;
                }
            });
        }
    };

    rsx! {
        header { class: "page-head",
            div {
                h1 { "Тесты и диагностика" }
                p { "Обновляйте списки Flowseal, проверяйте сеть Windows и сравнивайте стратегии автоматически." }
            }
            div { class: "head-state",
                div { class: if status.any_running() { "chip ok" } else { "chip" },
                    span { class: "dot" }
                    span { if status.any_running() { "Движок активен" } else { "Движок остановлен" } }
                }
            }
        }

        div { class: "grid-2",
            section { class: "card",
                div { class: "card-head",
                    div {
                        h3 { "Списки и обслуживание" }
                        p { class: "muted small", "Загрузка из репозитория Flowseal" }
                    }
                }
                div { class: "btn-row maintenance-row",
                    button {
                        class: "btn primary tip",
                        disabled: update_busy || hosts_busy || diag_busy,
                        onclick: update_lists,
                        "data-tip": "Скачивает официальные ipset-all.txt и list-general.txt Flowseal, сохраняя резервную копию IPSet.",
                        if update_busy { "Обновление…" } else { "Обновить списки" }
                    }
                    button {
                        class: "btn tip",
                        disabled: update_busy || hosts_busy || diag_busy,
                        onclick: update_hosts,
                        "data-tip": "Обновляет только управляемый блок Flowseal в системном файле hosts; ваши строки сохраняются, копия пишется в hosts.bak. Нужны права администратора.",
                        if hosts_busy { "Обновление hosts…" } else { "Обновить файл Hosts" }
                    }
                    button {
                        class: "btn tip",
                        disabled: diag_busy,
                        onclick: run_diag,
                        "data-tip": "Проверяет BFE, метки времени TCP, системный прокси, конфликтующие службы и состояние IPSet.",
                        if diag_busy { "Проверка…" } else { "Диагностика" }
                    }
                    button {
                        class: "btn tip",
                        disabled: diag_busy,
                        onclick: fix_timestamps,
                        "data-tip": "Включает TCP timestamps командой netsh — часто требуется winws2 для корректного обхода DPI.",
                        "Метки времени TCP"
                    }
                    button {
                        class: "btn tip",
                        disabled: diag_busy,
                        onclick: clear_cache,
                        "data-tip": "Закрывает Discord и удаляет папки Cache, Code Cache и GPUCache, чтобы сбросить зависшие загрузки.",
                        "Кэш Discord"
                    }
                    button {
                        class: "btn ghost tip",
                        disabled: diag_busy,
                        onclick: stop_conflicts,
                        "data-tip": "Останавливает запущенные службы GoodbyeDPI, discordfix_zapret, winws1 и winws2, мешающие zapret.",
                        "Остановить конфликты"
                    }
                }
            }

            section { class: "card",
                div { class: "card-head",
                    div {
                        h3 { "Диагностика" }
                        p { class: "muted small", "BFE, метки времени TCP, прокси и известные конфликты" }
                    }
                    span { class: "count", "{diag.len()}" }
                }
                if diag.is_empty() {
                    div { class: "empty",
                        div { class: "empty-icon", "◎" }
                        div { "Запустите диагностику для проверки системы" }
                        small { "Проверки только читают данные, пока вы не нажмёте кнопку исправления" }
                    }
                } else {
                    div { class: "diag-list",
                        for item in diag.iter() {
                            DiagRow { item: item.clone() }
                        }
                    }
                }
            }
        }

        section { class: "card tester-card",
            div { class: "card-head",
                div {
                    h3 { "Автотест стратегий" }
                    p { class: "muted small", "{tester_subtitle}" }
                }
                div { class: "tester-controls",
                    div { class: "segmented test-kind",
                        button {
                            class: if selected_kind == TestKind::Standard { "seg active" } else { "seg" },
                            disabled: running,
                            onclick: move |_| test_kind.set(TestKind::Standard),
                            "HTTP + ping"
                        }
                        button {
                            class: if selected_kind == TestKind::Dpi { "seg active" } else { "seg" },
                            disabled: running,
                            onclick: move |_| test_kind.set(TestKind::Dpi),
                            "DPI Checker"
                        }
                    }
                    label { class: "check",
                        input {
                            r#type: "checkbox",
                            checked: *only_selected.read(),
                            disabled: running,
                            onchange: move |evt| only_selected.set(evt.checked()),
                        }
                        span { "Только выбранная" }
                    }
                    if running {
                        button { class: "btn danger small", onclick: cancel_tests, "Отмена" }
                    } else {
                        button {
                            class: "btn primary small",
                            disabled: strategies_list.is_empty(),
                            onclick: start_tests,
                            if selected_kind == TestKind::Dpi {
                                "Запустить DPI-тест"
                            } else {
                                "Запустить тест стратегий"
                            }
                        }
                    }
                }
            }
            div { class: "progress-wrap",
                div { class: "progress-meta",
                    span { "{progress_label}" }
                    span { "{progress_text}" }
                }
                div { class: "progress",
                    div { class: "progress-bar", style: "{bar_style}" }
                }
            }
            if test_state.kind == TestKind::Dpi {
                if let Some(summary) = dpi_best_summary.as_ref() {
                    div { class: "best-summary",
                        span { class: "best-summary-dot" }
                        span { "{summary}" }
                    }
                }
            } else if let Some(summary) = best_summary.as_ref() {
                div { class: "best-summary",
                    span { class: "best-summary-dot" }
                    span { "{summary}" }
                }
            }
            if test_state.kind == TestKind::Dpi {
                if test_state.dpi_reports.is_empty() && !running {
                    div { class: "empty compact",
                        div { class: "empty-icon", "⇄" }
                        div { "Результатов DPI-теста пока нет" }
                        small { "Тестер запускает каждую стратегию, проверяет зависание после 16–20 КБ и останавливает winws2" }
                    }
                } else if test_state.dpi_reports.is_empty() {
                    div { class: "empty compact",
                        div { class: "spinner" }
                        div { "Загрузка suite и запуск первой стратегии…" }
                    }
                } else {
                    div { class: "report-list",
                        for report in test_state.dpi_reports.iter() {
                            DpiReportCard { report: report.clone(), compact: true }
                        }
                    }
                }
            } else if test_state.reports.is_empty() && !running {
                div { class: "empty compact",
                    div { class: "empty-icon", "▶" }
                    div { "Результатов теста пока нет" }
                    small { "Тестер запускает каждую стратегию, проверяет все цели и автоматически останавливает winws2" }
                }
            } else if sorted_reports.is_empty() {
                div { class: "empty compact",
                    div { class: "spinner" }
                    div { "Запуск первой стратегии…" }
                }
            } else {
                div { class: "report-list",
                    for report in sorted_reports.iter() {
                        ReportCard {
                            report: report.clone(),
                            best: best_id.as_deref() == Some(report.strategy_id.as_str()),
                        }
                    }
                }
            }
            if !test_logs.is_empty() {
                div { class: "test-console",
                    for line in test_logs.iter() {
                        div { class: "log-line", "{line}" }
                    }
                }
            }
        }
    }
}

#[component]
fn DiagRow(item: DiagItem) -> Element {
    let (cls, mark) = match item.status {
        CheckStatus::Ok => ("diag-row ok", "✓"),
        CheckStatus::Warn => ("diag-row warn", "!"),
        CheckStatus::Error => ("diag-row bad", "×"),
        CheckStatus::Info => ("diag-row info", "i"),
    };
    rsx! {
        div { class: "{cls}",
            span { class: "diag-mark", "{mark}" }
            div { class: "diag-copy",
                strong { "{item.name}" }
                small { "{item.detail}" }
            }
            span { class: "diag-status", "{item.status.label()}" }
        }
    }
}

#[component]
fn ReportCard(report: StrategyReport, best: bool) -> Element {
    let score = (report.score() * 100.0).round() as u32;
    let cls = if report.error.is_some() {
        "report bad"
    } else if report.passed == report.total && report.total > 0 {
        "report ok"
    } else if report.passed > 0 {
        "report warn"
    } else {
        "report bad"
    };
    let score_style = format!("width: {score}%");
    let failing: Vec<String> = report
        .targets
        .iter()
        .filter(|target| !target.ok)
        .take(4)
        .map(|target| format!("{} · {}", target.key, target.detail))
        .collect();
    let more_failures = report
        .targets
        .iter()
        .filter(|target| !target.ok)
        .count()
        .saturating_sub(failing.len());
    let error_text = report.error.clone().unwrap_or_default();
    let has_error = report.error.is_some();
    let best_badge = best;

    rsx! {
        div { class: "{cls}",
            div { class: "report-main",
                div { class: "report-title",
                    strong { "{report.strategy_name}" }
                    if best_badge {
                        span { class: "best", "ЛУЧШАЯ" }
                    }
                    if has_error {
                        span { class: "tag bad", "ошибка запуска" }
                    }
                }
                div { class: "report-meta",
                    span { "{report.passed}/{report.total} успешно" }
                    span { class: "chip-sep", "·" }
                    span { "среднее {report.avg_ping_ms} мс" }
                    if !report.launched {
                        span { class: "chip-sep", "·" }
                        span { "не запущена" }
                    }
                }
            }
            div { class: "score",
                span { "{score}%" }
                div { class: "score-track",
                    div { class: "score-fill", style: "{score_style}" }
                }
            }
            if has_error {
                div { class: "report-error", "{error_text}" }
            } else if !failing.is_empty() {
                div { class: "fail-list",
                    for failure in failing.iter() {
                        span { class: "fail-chip", "{failure}" }
                    }
                    if more_failures > 0 {
                        span { class: "fail-chip", "ещё +{more_failures}" }
                    }
                }
            }
        }
    }
}

#[component]
fn DpiReportCard(report: dpi::DpiReport, compact: bool) -> Element {
    let blocked = report.blocked_targets();
    let failed = report.failed_targets();
    let ok = report.ok_targets();
    let cls = if report.error.is_some() || blocked > 0 {
        "dpi-report bad"
    } else if failed > 0 {
        "dpi-report warn"
    } else {
        "dpi-report ok"
    };
    let meta = format!(
        "{} целей · {} OK · {} с зависанием · {} с ошибкой",
        report.targets.len(),
        ok,
        blocked,
        failed
    );
    let has_error = report.error.is_some();
    let error_text = report.error.clone().unwrap_or_default();
    let (tag, tag_cls) = if has_error {
        ("ошибка".to_string(), "tag bad")
    } else if blocked > 0 {
        ("LIKELY_BLOCKED".to_string(), "tag bad")
    } else if failed > 0 {
        ("ошибки".to_string(), "tag")
    } else {
        ("чисто".to_string(), "tag ok")
    };
    let problematic: Vec<String> = report
        .targets
        .iter()
        .filter(|target| target.warned() || target.has_failure())
        .map(|target| format!("{} · {}", target.id, target.headline()))
        .collect();
    let shown: Vec<String> = problematic.iter().take(6).cloned().collect();
    let more = problematic.len().saturating_sub(shown.len());
    let show_compact = compact;

    rsx! {
        div { class: "{cls}",
            div { class: "dpi-report-head",
                div { class: "dpi-report-title",
                    strong { "{report.strategy_name}" }
                    span { class: "{tag_cls}", "{tag}" }
                }
                small { class: "dpi-report-meta", "{meta}" }
            }
            if has_error {
                div { class: "report-error", "{error_text}" }
            }
            if show_compact {
                if !shown.is_empty() {
                    div { class: "fail-list",
                        for failure in shown.iter() {
                            span { class: "fail-chip", "{failure}" }
                        }
                        if more > 0 {
                            span { class: "fail-chip", "ещё +{more}" }
                        }
                    }
                }
            } else {
                div { class: "dpi-targets",
                    for target in report.targets.iter() {
                        DpiTargetRow { target: target.clone() }
                    }
                }
            }
        }
    }
}

#[component]
fn DpiTargetRow(target: dpi::DpiTarget) -> Element {
    let cls = if target.warned() {
        "dpi-target bad"
    } else if target.has_failure() {
        "dpi-target warn"
    } else {
        "dpi-target ok"
    };
    let headline = target.headline();

    rsx! {
        div { class: "{cls}",
            div { class: "dpi-target-head",
                span { class: "dpi-country", "{target.country}" }
                div { class: "dpi-target-copy",
                    strong { "{target.id}" }
                    small { "{target.provider} · {target.host}" }
                }
                span { class: "dpi-target-status", "{headline}" }
            }
            div { class: "dpi-checks",
                for check in target.checks.iter() {
                    DpiCheckChip { check: check.clone() }
                }
            }
        }
    }
}

#[component]
fn DpiCheckChip(check: dpi::DpiCheck) -> Element {
    let cls = format!("dpi-check {}", check.status.css_class());
    let bytes = format!("↑{:.1} КБ ↓{:.1} КБ", check.up_kb(), check.down_kb());
    let time = if check.time_secs >= 0.0 {
        format!("{:.2} с", check.time_secs)
    } else {
        "—".to_string()
    };

    rsx! {
        div { class: "{cls}",
            span { class: "dpi-check-label", "{check.label}" }
            span { class: "dpi-check-code", "{check.code}" }
            small { "{bytes} · {time}" }
        }
    }
}

#[component]
pub fn ToastView(toast: Toast, on_dismiss: EventHandler<()>) -> Element {
    let cls = match toast.kind {
        ToastKind::Ok => "toast ok",
        ToastKind::Error => "toast bad",
        ToastKind::Info => "toast info",
    };
    let mark = match toast.kind {
        ToastKind::Ok => "✓",
        ToastKind::Error => "×",
        ToastKind::Info => "i",
    };
    rsx! {
        div {
            class: "{cls}",
            title: "Нажмите, чтобы закрыть",
            onclick: move |_| on_dismiss.call(()),
            span { class: "toast-mark", "{mark}" }
            span { "{toast.text}" }
        }
    }
}
