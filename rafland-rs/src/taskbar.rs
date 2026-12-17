//! Hides the Windows taskbar while the dock replaces it, and always gives it back.
//! The previous state is kept in a marker file. A tiny guard process watches rafLand and restores
//! the taskbar if rafLand dies without cleaning up.
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::*;

fn marker() -> std::path::PathBuf { crate::settings::dir().join("taskbar-hidden") }
pub fn is_tray(class: &str) -> bool { class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd" }

fn trays() -> Vec<HWND> {
    let mut v = vec![];
    unsafe {
        if let Ok(h) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) { v.push(h); }
        let mut prev = HWND::default();
        while let Ok(h) = FindWindowExW(None, prev, w!("Shell_SecondaryTrayWnd"), PCWSTR::null()) {
            if h.is_invalid() { break; }
            v.push(h); prev = h;
        }
    }
    v
}
fn state() -> u32 {
    let mut d = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut d) as u32 }
}
fn set_state(s: u32) {
    let Some(&tray) = trays().first() else { return };
    let mut d = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: tray, lParam: LPARAM(s as isize), ..Default::default() };
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d); }
}

pub fn hide() {
    if !marker().exists() {
        // without the marker we could not restore, so no marker means no hiding
        if std::fs::write(marker(), state().to_string()).is_err() { return; }
        guard();
    }
    if state() & ABS_AUTOHIDE == 0 { set_state(ABS_AUTOHIDE); }   // frees the space it reserved
    cover();
}
/// Explorer brings the taskbar back on its own now and then; cheap enough to call often.
pub fn cover() {
    for h in trays() { unsafe { if IsWindowVisible(h).as_bool() { let _ = ShowWindow(h, SW_HIDE); } } }
}
/// Shows it for a moment without changing the saved state (system tray icons live there).
pub fn peek() { for h in trays() { unsafe { let _ = ShowWindow(h, SW_SHOWNA); } } }

pub fn restore() {
    let Ok(prev) = std::fs::read_to_string(marker()) else { return };
    peek();
    set_state(prev.trim().parse().unwrap_or(0));
    let _ = std::fs::remove_file(marker());
}

/// For other processes (guard, installer): does nothing while a running dock owns the taskbar,
/// otherwise the two would undo each other and the wrong state could be remembered.
pub fn restore_orphaned() {
    for _ in 0..20 {
        if unsafe { FindWindowW(w!("rafLandDock"), PCWSTR::null()) }.map_or(true, |h| h.is_invalid()) { restore(); return; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

fn guard() {
    use std::os::windows::process::CommandExt;
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if let Ok(exe) = std::env::current_exe() {
            // runs under its own name, so killing every "rafland.exe" at once still leaves it to clean up;
            // a hard link costs no disk space
            let link = crate::settings::dir().join("rafland-guard.exe");
            let _ = std::fs::remove_file(&link);
            let run = if std::fs::hard_link(&exe, &link).is_ok() || std::fs::copy(&exe, &link).is_ok() { link } else { exe };
            let _ = std::process::Command::new(run).args(["--taskbar-guard", &std::process::id().to_string()]).creation_flags(0x0000_0008).spawn();
        }
    });
}
/// Body of the guard process.
pub fn guard_main(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) { WaitForSingleObject(h, INFINITE); let _ = CloseHandle(h); }
    }
    restore_orphaned();   // no marker = clean exit = nothing to do
}
/// Top of the visible taskbar on the main screen, so the dock can sit above it. None when it hides itself.
pub fn top() -> Option<i32> {
    if state() & ABS_AUTOHIDE != 0 { return None; }
    let mut r = windows::Win32::Foundation::RECT::default();
    unsafe { GetWindowRect(*trays().first()?, &mut r).ok()?; }
    Some(r.top)
}
pub fn explorer_pid() -> u32 {
    let mut pid = 0;
    if let Some(&h) = trays().first() { unsafe { GetWindowThreadProcessId(h, Some(&mut pid)); } }
    pid
}
/// Opens Windows' own flyout with the tray icons of other apps. It belongs to the taskbar, so the taskbar
/// has to exist for a moment; it takes the same keys a user would press: Win+B, Enter.
pub fn open_tray_icons() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_B, VK_LWIN, VK_RETURN};
    std::thread::spawn(|| {
        let wait = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
        peek();
        wait(80);
        crate::sys::press(&[VK_LWIN, VK_B]);
        for _ in 0..20 { // only press Enter once the taskbar really has the keyboard
            wait(40);
            if is_tray(&crate::dock_apps::class_of(unsafe { GetForegroundWindow() })) { wait(120); crate::sys::press(&[VK_RETURN]); return; }
        }
    });
}
