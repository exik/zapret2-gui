//! Single-instance protection.
//!
//! The application lives in the system tray, so a second copy is easy to start
//! by accident. A named mutex guards the process: the first copy owns it, every
//! later copy restores the existing window and exits.
//!
//! The mutex uses the `Local\` namespace on purpose. `Global\` objects require
//! `SeCreateGlobalPrivilege`, which an ordinary (not yet elevated) launch does
//! not have. `Local\` is per logon session, which is exactly the scope the GUI
//! needs.

use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, FindWindowW, MessageBoxW, PostMessageW, SetForegroundWindow, ShowWindow,
    MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, SW_RESTORE, WM_NULL,
};

/// Title used for the main window; shared with the window builder so that
/// `FindWindowW` always looks for the exact same string.
pub const WINDOW_TITLE: &str = "Zapret 2 GUI";

const MUTEX_NAME: &str = "Local\\Zapret2GuiSingleInstanceMutex";
const MESSAGE_TITLE: &str = "Zapret 2 GUI";
const MESSAGE_TEXT: &str = "Программа уже запущена и работает в фоновом режиме (системный трей).";

/// How long to wait for the first instance to create its window when both
/// copies are started almost simultaneously.
const WINDOW_WAIT_ATTEMPTS: usize = 20;
const WINDOW_WAIT_STEP: Duration = Duration::from_millis(100);

/// Owns the single-instance mutex for the lifetime of the process.
#[derive(Debug)]
pub struct SingleInstance {
    handle: HANDLE,
}

impl SingleInstance {
    /// Creates the mutex or brings the already running copy to the foreground
    /// and exits the current process.
    ///
    /// Must be called at the very start of `main`, before the window and tray
    /// are created.
    pub fn acquire() -> Self {
        let (handle, already_running) = create_mutex();
        if handle.is_null() {
            // The mutex could not be created (extremely rare). Fail open: the
            // GUI is more useful without protection than not starting at all.
            return Self { handle };
        }

        if already_running {
            unsafe { CloseHandle(handle) };
            // Restore the running copy (including one hidden in the tray) and
            // tell the user why this second process is about to exit.
            activate_existing_window();
            show_already_running_message();
            std::process::exit(0);
        }

        Self { handle }
    }

    /// Creates the mutex without any user-visible side effects.
    ///
    /// Returns `None` when another instance owns the mutex. Used after a UAC
    /// relaunch attempt was cancelled, to take the guard back.
    pub fn try_acquire() -> Option<Self> {
        let (handle, already_running) = create_mutex();
        if handle.is_null() {
            return Some(Self { handle });
        }
        if already_running {
            unsafe { CloseHandle(handle) };
            return None;
        }
        Some(Self { handle })
    }

    /// Releases the mutex early, before spawning the elevated copy of the app.
    ///
    /// The elevated process is a separate instance and must be able to acquire
    /// the same mutex while this one is still finishing its exit path.
    pub fn release(self) {
        drop(self);
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { CloseHandle(self.handle) };
        }
    }
}

/// Creates the named mutex and reports whether the name already existed.
fn create_mutex() -> (HANDLE, bool) {
    let name = wide(MUTEX_NAME);
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    let already_running = !handle.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    (handle, already_running)
}

/// Finds the main window (including one hidden in the tray), restores it and
/// brings it to the foreground.
fn activate_existing_window() -> bool {
    let title = wide(WINDOW_TITLE);

    for attempt in 0..WINDOW_WAIT_ATTEMPTS {
        let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
        if !hwnd.is_null() {
            unsafe {
                ShowWindow(hwnd, SW_RESTORE);
                BringWindowToTop(hwnd);
                SetForegroundWindow(hwnd);
                // Nudges the tao message loop so it starts dispatching again.
                PostMessageW(hwnd, WM_NULL, 0, 0);
            }
            return true;
        }

        if attempt + 1 < WINDOW_WAIT_ATTEMPTS {
            std::thread::sleep(WINDOW_WAIT_STEP);
        }
    }

    false
}

fn show_already_running_message() {
    let text = wide(MESSAGE_TEXT);
    let caption = wide(MESSAGE_TITLE);
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}
