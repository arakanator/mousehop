//! MouseHop: per-app profiles for Logitech G mice, without G HUB.
//!
//!   mousehop.exe                 start in the background (or open settings if already running)
//!   mousehop.exe --background    start in the background without opening settings
//!   mousehop.exe --settings      open the settings window

#![windows_subsystem = "windows"]

mod agent;
mod config;
mod devices;
mod drawing;
mod hidpp;
mod input;
mod platform;
mod settings;
mod tray;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x.eq_ignore_ascii_case(a));
    if has("--settings") {
        settings::run();
    } else {
        tray::run(false);
    }
}
