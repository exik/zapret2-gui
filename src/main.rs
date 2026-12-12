#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod icon_art;
mod single_instance;
mod ui;

fn main() {
    // Must be the first thing the process does: a second copy restores the
    // window of the running instance and exits before touching the tray,
    // settings or WinDivert.
    let single_instance = single_instance::SingleInstance::acquire();
    ui::launch(single_instance);
}
