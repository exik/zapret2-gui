mod app;
mod style;
mod tray;
mod views;

use dioxus::desktop::tao::event::{Event, WindowEvent};
use dioxus::desktop::tao::window::{Icon, Theme};
use dioxus::desktop::{Config, LogicalSize, WindowBuilder, WindowCloseBehaviour};
use dioxus::LaunchBuilder;

use crate::core::{service, settings::Settings, AppPaths};
use crate::icon_art;
use crate::single_instance::{self, SingleInstance};

pub use app::App;

pub fn launch(single_instance: SingleInstance) {
    // Must run before Dioxus starts: `App::new` installs global tray and menu
    // handlers that would otherwise consume every event before our receivers
    // see it. An empty handler registered first keeps the libraries in their
    // plain channel mode.
    tray::TrayController::force_channel_mode();

    let paths = AppPaths::resolve();

    // The engine needs administrator rights for WinDivert and sc.exe. If the
    // process is not elevated, ask Windows for a UAC restart and exit this copy.
    // ZAPRET2_NO_ELEVATE is a development escape hatch for UI smoke tests.
    let skip_elevation = std::env::var_os("ZAPRET2_NO_ELEVATE").is_some();
    let _single_instance = if !skip_elevation && !service::is_elevated() {
        // The elevated process is a separate instance, so release the mutex
        // before it starts; otherwise it would see this copy as "already
        // running" and exit immediately. Keep the guard in a local binding so
        // the mutex lives for the whole application lifetime when UAC is
        // cancelled (and this copy continues running).
        single_instance.release();
        if service::relaunch_as_admin(&paths) {
            std::process::exit(0);
        }
        match SingleInstance::try_acquire() {
            Some(guard) => guard,
            None => std::process::exit(0),
        }
    } else {
        single_instance
    };

    let settings = Settings::load(&paths);
    app::set_close_preference(settings.close_to_tray);
    let window_icon = Icon::from_rgba(icon_art::render_rgba(64), 64, 64).ok();

    let window = WindowBuilder::new()
        .with_title(single_instance::WINDOW_TITLE)
        .with_inner_size(LogicalSize::new(860.0, 600.0))
        .with_min_inner_size(LogicalSize::new(780.0, 540.0))
        .with_theme(Some(Theme::Dark))
        .with_visible(true)
        .with_focused(true)
        .with_window_icon(window_icon);

    let cfg = Config::new()
        .with_window(window)
        .with_background_color((10, 11, 16, 255))
        .with_disable_context_menu(true)
        // Closing the window keeps the app alive in the system tray.
        .with_close_behaviour(WindowCloseBehaviour::WindowHides)
        // Runs before Dioxus hides the window, so the UI can decide between the
        // tray prompt, a silent hide and an immediate quit.
        .with_custom_event_handler(|event, _| {
            if let Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } = event
            {
                match app::close_preference() {
                    Some(true) => app::request_close_tray(),
                    Some(false) => app::request_close_quit(),
                    None => app::request_close_prompt(),
                }
            }
        })
        // The default Dioxus menu bar (Window/Edit) has no use in this app.
        .with_menu(None);

    LaunchBuilder::desktop().with_cfg(cfg).launch(App);
}
