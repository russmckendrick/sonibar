// Release builds on Windows must not open a console window alongside the tray icon.
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

fn main() {
    sonibar::run();
}
