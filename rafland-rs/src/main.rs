#![windows_subsystem = "windows"]
//! rafLand 2.1 — native Windows Dynamic Island.
//!   rafland.exe                 island (tray, timers, AI bridge)
//!   rafland.exe --settings [p]  settings window (own process, only while open)
//!   rafland.exe --hook <Event>  Claude Code hook client (prints the decision)

mod ai;
mod island_app;
mod net;
mod platform;
mod prayer;
mod settings;
mod settings_app;
mod sys;
mod tray;
mod wall;

slint::include_modules!();

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--hook") => { ai::hook_client(args.get(2).map(String::as_str).unwrap_or("PermissionRequest")); }
        Some("--uninstall-hooks") => { let _ = ai::uninstall_claude(); sys::set_autostart(false); }
        Some("--settings") => settings_app::run(args.get(2).map(String::as_str).unwrap_or("")),
        _ => {
            // single island instance
            unsafe {
                use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
                use windows::Win32::System::Threading::CreateMutexW;
                let _m = CreateMutexW(None, true, windows::core::w!("Local\\rafLand-island"));
                if GetLastError() == ERROR_ALREADY_EXISTS { ai::send_command("open"); return; }
                std::mem::forget(_m);
            }
            island_app::run();
        }
    }
}
