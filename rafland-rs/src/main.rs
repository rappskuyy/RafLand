#![windows_subsystem = "windows"]
//! rafLand 2.1 — native Windows Dynamic Island.
//!   rafland.exe                 island (tray, timers, AI bridge)
//!   rafland.exe --settings [p]  settings window (own process, only while open)
//!   rafland.exe --setup | --uninstall   installer and uninstaller window
//!   rafland.exe --hook <Event>  Claude Code / Codex hook client (prints the decision)

mod ai;
mod battery;
mod control;
mod dock;
mod dock_apps;
mod dock_layout;
mod dock_pins;
mod dodge;
mod island_app;
mod lyric;
mod net;
mod platform;
mod prayer;
mod settings;
mod settings_app;
mod setup;
mod sys;
mod taskbar;
mod tray;
mod wall;

slint::include_modules!();

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--hook") => { ai::hook_client(args.get(2).map(String::as_str).unwrap_or("PermissionRequest"), args.get(3).map(String::as_str).unwrap_or("claude")); }
        Some("--check-update") => {
            // diagnostic: same check as Pengaturan > Tentang, result on stdout
            let repo = settings::load_settings().update_repo;
            match net::latest_release(&repo) {
                Ok(r) if args.get(2).is_some_and(|a| a == "--download") => {
                    let t = std::time::Instant::now();
                    let f = net::download_installer(&r.installer.unwrap_or_default(), &format!("{}-test", r.version), &|n, all| if n * 100 / all.max(1) % 25 == 0 { println!("{n}/{all}") });
                    println!("{f:?} after {:.0} s", t.elapsed().as_secs_f32());
                }
                Ok(r) => println!("repo={repo} current={} latest={} newer={} installer={}", env!("CARGO_PKG_VERSION"), r.version, net::newer(&r.version, env!("CARGO_PKG_VERSION")), r.installer.unwrap_or_default()),
                Err(e) => println!("repo={repo} error={e}"),
            }
        }
        Some("--dock-apps") => {
            // diagnostic: what the dock reads from Windows
            unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
            let (pins, n) = dock_apps::taskbar_pins(&dock_apps::taskbar_blob());
            println!("taskbar: {} of {n} readable", pins.len());
            for p in pins { println!("  {} | {} | {} | {}", p.name, p.key, p.args, p.id); }
            let all = dock_apps::installed();
            println!("installed: {}", all.len());
            for p in all { println!("  {} | {} | {} | {}", p.name, p.key, p.args, p.id); }
        }
        #[cfg(any(debug_assertions, feature = "selftest"))]
        Some("--lyric-test") => island_app::lyric_test(&args[2], args.get(3).and_then(|n| n.parse().ok()).unwrap_or(1)),
        #[cfg(debug_assertions)]
        Some("--dock-test") => {
            let mut s = settings::load_settings();
            (s.dock_on, s.dock_hide_taskbar, s.dock_hide) = (true, false, "smart".into());
            dock::apply(&std::sync::Arc::new(std::sync::Mutex::new(s)));
            std::thread::sleep(std::time::Duration::from_secs(args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30)));
            dock::stop();
        }
        Some("--taskbar-guard") => taskbar::guard_main(args.get(2).and_then(|p| p.parse().ok()).unwrap_or(0)),
        Some("--restore-taskbar") => taskbar::restore_orphaned(),
        Some("--uninstall-hooks") => { taskbar::restore(); let _ = ai::uninstall(ai::Agent::Claude); let _ = ai::uninstall(ai::Agent::Codex); sys::set_autostart(false); }
        #[cfg(debug_assertions)]
        Some("--settings-shots") => settings_app::shots(&args[2], args.get(3).map(String::as_str).unwrap_or("")),
        Some("--setup" | "--uninstall") => std::process::exit(setup::main(&args)),
        #[cfg(debug_assertions)]
        Some("--setup-shots") => setup::shots(&args[2]),
        #[cfg(debug_assertions)]
        Some("--mascot-sheet") => island_app::mascot_sheet(),
        Some("--settings") => settings_app::run(args.get(2).map(String::as_str).unwrap_or("")),
        _ => {
            // single island instance
            unsafe {
                use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
                use windows::Win32::System::Threading::CreateMutexW;
                let _m = CreateMutexW(None, true, windows::core::w!("Local\\rafLand-island"));
                if GetLastError() == ERROR_ALREADY_EXISTS && !(cfg!(debug_assertions) && std::env::var_os("RAF_PORT").is_some()) { ai::send_command("open"); return; }
                std::mem::forget(_m);
            }
            island_app::run();
        }
    }
}
