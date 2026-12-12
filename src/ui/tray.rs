//! Windows system-tray integration.
//!
//! The tray icon is created on demand (only while the main window is hidden to
//! the tray) on the UI thread that runs the tao message loop. Menu/click events
//! are consumed by dedicated background threads. Those threads never touch
//! Dioxus signals; they forward harmless actions to the UI through a channel
//! and handle the two critical actions ("open" and "quit") themselves. This
//! keeps the tray usable even while the tao message loop is asleep because the
//! main window is hidden.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, PostMessageW, SetForegroundWindow, ShowWindow, SW_RESTORE, WM_NULL,
};

use crate::core::service;
use crate::icon_art;

pub const ID_OPEN: &str = "zapret2.open";
pub const ID_TOGGLE: &str = "zapret2.toggle";
pub const ID_QUIT: &str = "zapret2.quit";

const OPEN_TEXT: &str = "Открыть окно";
const START_TEXT: &str = "Запустить службу";
const STOP_TEXT: &str = "Остановить службу";
const QUIT_TEXT: &str = "Выход";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    Toggle,
    Quit,
}

/// Owns the optional tray icon and the menu item that needs to change at
/// runtime. The icon is `None` while the main window is visible.
pub struct TrayController {
    tray: RefCell<Option<TrayIcon>>,
    toggle_item: RefCell<Option<MenuItem>>,
    running: Cell<bool>,
}

impl TrayController {
    /// Pins `tray-icon`/`muda` to their plain channel mode.
    ///
    /// Dioxus desktop installs its own global tray and menu handlers in
    /// `App::new`. Those handlers swallow every event, so `MenuEvent::receiver`
    /// and `TrayIconEvent::receiver` never yield anything. The handler cell is
    /// a `OnceCell`: registering an empty handler first makes the later Dioxus
    /// registration fail silently, leaving events on the channels we read.
    ///
    /// Must be called before the Dioxus application is launched.
    pub fn force_channel_mode() {
        MenuEvent::set_event_handler::<fn(MenuEvent)>(None);
        TrayIconEvent::set_event_handler::<fn(TrayIconEvent)>(None);
    }

    /// Creates the controller without adding anything to the notification area.
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            tray: RefCell::new(None),
            toggle_item: RefCell::new(None),
            running: Cell::new(false),
        })
    }

    pub fn is_visible(&self) -> bool {
        self.tray.borrow().is_some()
    }

    /// Creates the tray icon. Returns `true` when it is present, and `false`
    /// when the shell refuses to create it (for example in a session without a
    /// taskbar); the caller then keeps the window visible.
    pub fn show(&self) -> bool {
        if self.is_visible() {
            return true;
        }

        let running = self.running.get();
        let menu = Menu::new();
        let open_item = MenuItem::with_id(ID_OPEN, OPEN_TEXT, true, None);
        let toggle_item = MenuItem::with_id(
            ID_TOGGLE,
            if running { STOP_TEXT } else { START_TEXT },
            true,
            None,
        );
        let quit_item = MenuItem::with_id(ID_QUIT, QUIT_TEXT, true, None);
        let separator = PredefinedMenuItem::separator();

        if menu
            .append_items(&[&open_item, &toggle_item, &separator, &quit_item])
            .is_err()
        {
            return false;
        }

        let Ok(icon) = tray_icon::Icon::from_rgba(icon_art::render_rgba(32), 32, 32) else {
            return false;
        };
        let tooltip = if running {
            "Zapret 2 GUI — обход включён"
        } else {
            "Zapret 2 GUI — обход выключен"
        };
        let Ok(tray) = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(icon)
            .with_tooltip(tooltip)
            .with_menu_on_left_click(false)
            .build()
        else {
            return false;
        };

        *self.tray.borrow_mut() = Some(tray);
        *self.toggle_item.borrow_mut() = Some(toggle_item);
        true
    }

    /// Updates the start/stop entry and tooltip to match the engine state.
    pub fn set_running(&self, running: bool) {
        let changed = self.running.get() != running;
        self.running.set(running);
        if !changed {
            return;
        }

        if let Some(item) = self.toggle_item.borrow().as_ref() {
            item.set_text(if running { STOP_TEXT } else { START_TEXT });
        }
        if let Some(tray) = self.tray.borrow().as_ref() {
            let tooltip = if running {
                "Zapret 2 GUI — обход включён"
            } else {
                "Zapret 2 GUI — обход выключен"
            };
            let _ = tray.set_tooltip(Some(tooltip));
        }
    }

    /// Removes the icon from the notification area by dropping it.
    pub fn remove(&self) {
        let tray = self.tray.borrow_mut().take();
        drop(tray);
        let item = self.toggle_item.borrow_mut().take();
        drop(item);
    }

    /// Starts the background listeners that forward tray events to `sender`.
    ///
    /// `hwnd` is the main window handle, captured on the UI thread. The
    /// listeners use raw Win32 calls for "open" and "quit" so those actions do
    /// not depend on the Dioxus render loop being awake.
    pub fn spawn_listeners(sender: Sender<TrayAction>, hwnd: isize) {
        let menu_sender = sender.clone();
        std::thread::spawn(move || loop {
            let Ok(event) = MenuEvent::receiver().recv() else {
                break;
            };

            match event.id.0.as_str() {
                ID_OPEN => {
                    restore_window(hwnd);
                    if menu_sender.send(TrayAction::Open).is_err() {
                        break;
                    }
                }
                ID_TOGGLE => {
                    if menu_sender.send(TrayAction::Toggle).is_err() {
                        break;
                    }
                }
                ID_QUIT => {
                    // Let the UI thread run the graceful quit path (drop the
                    // icon and stop the engine) and only fall back to a forced
                    // exit when that path cannot run.
                    let _ = menu_sender.send(TrayAction::Quit);
                    std::thread::sleep(Duration::from_millis(400));
                    forced_quit();
                }
                _ => {}
            }
        });

        std::thread::spawn(move || loop {
            let Ok(event) = TrayIconEvent::receiver().recv() else {
                break;
            };

            let open = matches!(
                event,
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } | TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            );

            if open {
                restore_window(hwnd);
                if sender.send(TrayAction::Open).is_err() {
                    break;
                }
            }
        });
    }
}

/// Restores and focuses the main window using Win32 directly.
///
/// This mirrors `set_minimized(false)`, `set_visible(true)` and `set_focus()`
/// but works from a non-UI thread. `PostMessageW(WM_NULL)` nudges the tao
/// message loop so it starts dispatching events again.
fn restore_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let hwnd = hwnd as HWND;
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        PostMessageW(hwnd, WM_NULL, 0, 0);
    }
}

/// Guaranteed exit path used when the UI thread cannot process the quit
/// request. It only stops a quick-launched `winws2.exe`; `stop_direct` refuses
/// to touch a service-owned process.
fn forced_quit() -> ! {
    if let Ok(true) = service::stop_direct() {
        let _ = service::wait_for_process_exit(Duration::from_secs(2));
    }
    std::process::exit(0);
}
