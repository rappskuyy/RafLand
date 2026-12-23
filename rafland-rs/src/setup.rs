//! Installs, updates and removes rafLand, with its own window instead of the classic Windows wizard.
//!   --setup [/UPDATE] [/S] [/D=dir]   started by the downloaded installer; copies this very exe
//!   --uninstall [/S]                  started by Windows' list of installed apps
//! /UPDATE starts by itself and opens rafLand again afterwards, /S shows no window.
use crate::{settings, sys, SetupWindow};
use slint::ComponentHandle;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::core::{Interface, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const TITLE: &str = "Pemasang rafLand";

/// Debug builds can install into a throw-away place.
fn sandbox() -> Option<PathBuf> { if cfg!(debug_assertions) { std::env::var_os("RAF_SETUP_ROOT").map(PathBuf::from) } else { None } }
fn key(real: &str) -> String { if sandbox().is_some() { format!(r"Software\rafLand-test\{real}") } else { real.into() } }
fn app_key() -> String { key(r"Software\rafLand") }
fn uninstall_key() -> String { key(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\rafLand") }
fn env_dir(name: &str) -> PathBuf { PathBuf::from(std::env::var_os(name).unwrap_or_default()) }
fn menu() -> PathBuf { sandbox().map(|s| s.join("menu")).unwrap_or_else(|| env_dir("APPDATA").join(r"Microsoft\Windows\Start Menu\Programs")) }
fn default_dir() -> PathBuf { sandbox().map(|s| s.join("rafLand")).unwrap_or_else(|| env_dir("LOCALAPPDATA").join(r"Programs\rafLand")) }
fn reg(k: &str, name: &str) -> Option<String> { RegKey::predef(HKEY_CURRENT_USER).open_subkey(k).ok()?.get_value::<String, _>(name).ok().filter(|v| !v.is_empty()) }
/// Where rafLand is now, if it is installed.
fn installed() -> Option<PathBuf> { reg(&app_key(), "InstallDir").map(PathBuf::from).filter(|d| d.join("rafland.exe").exists()) }

type Step<'a> = &'a dyn Fn(&str, f32);

/// Ends every rafland.exe that runs from `exe`, except this process. Other copies are not touched.
fn stop(exe: &Path) {
    use windows::Win32::System::ProcessStatus::EnumProcesses;
    use windows::Win32::System::Threading::*;
    let want = exe.to_string_lossy().to_lowercase();
    let (mut ids, mut n) = (vec![0u32; 4096], 0u32);
    unsafe {
        if EnumProcesses(ids.as_mut_ptr(), (ids.len() * 4) as u32, &mut n).is_err() { return; }
        for &id in &ids[..n as usize / 4] {
            if id == 0 || id == std::process::id() { continue; }
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, id) else { continue };
            let (mut b, mut len) = ([0u16; 1024], 1024u32);
            if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut len).is_ok()
                && String::from_utf16_lossy(&b[..len as usize]).to_lowercase() == want {
                let _ = TerminateProcess(h, 0);
                WaitForSingleObject(h, 4000);
            }
            let _ = CloseHandle(h);
        }
    }
}
fn shortcut(lnk: &Path, exe: &Path, args: &str, about: &str) -> windows::core::Result<()> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        sl.SetPath(&HSTRING::from(exe.as_os_str()))?;
        sl.SetArguments(&HSTRING::from(args))?;
        sl.SetDescription(&HSTRING::from(about))?;
        if let Some(d) = exe.parent() { sl.SetWorkingDirectory(&HSTRING::from(d.as_os_str()))?; }
        sl.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk.as_os_str()), true)
    }
}
/// `r` with a sentence a person can act on.
fn or<T, E: std::fmt::Display>(r: Result<T, E>, what: &str) -> Result<T, String> { r.map_err(|e| format!("{what} ({e})")) }

/// A running exe can be renamed but not overwritten, so the old one steps aside first.
fn put(from: &Path, to: &Path) -> std::io::Result<()> {
    let (new, old) = (to.with_extension("new"), to.with_extension("old"));
    std::fs::copy(from, &new)?;
    let _ = std::fs::remove_file(&old);
    let had = to.exists();
    if had { std::fs::rename(to, &old).inspect_err(|_| { let _ = std::fs::remove_file(&new); })?; }
    if let Err(e) = std::fs::rename(&new, to) {
        if had { let _ = std::fs::rename(&old, to); }
        return Err(e);
    }
    let _ = std::fs::remove_file(&old);
    Ok(())
}

fn install(dir: &Path, autostart: Option<bool>, step: Step) -> Result<(), String> {
    let exe = dir.join("rafland.exe");
    step("Menutup rafLand yang lama", 0.08);
    let before = installed();
    if let Some(d) = &before { stop(&d.join("rafland.exe")); }
    stop(&exe);
    step("Menyalin aplikasi", 0.3);
    or(std::fs::create_dir_all(dir), "Folder tujuan tidak bisa dibuat. Pilih lokasi lain.")?;
    let me = or(std::env::current_exe(), "Pemasang tidak menemukan filenya sendiri.")?;
    or(put(&me, &exe), "File tidak bisa disalin ke folder tujuan. Pilih lokasi lain, atau coba lagi.")?;
    // the classic uninstaller of 2.6 and older is replaced by --uninstall
    let _ = std::fs::remove_file(dir.join("Uninstall.exe"));
    if let Some(d) = before.filter(|d| d != dir) { clear(&d); }
    step("Merapikan taskbar", 0.55);
    if sandbox().is_none() { crate::taskbar::restore_orphaned(); }
    step("Membuat pintasan", 0.72);
    let _ = std::fs::create_dir_all(menu());
    or(shortcut(&menu().join("rafLand.lnk"), &exe, "", "Dynamic Island untuk Windows"), "Pintasan di menu Start tidak bisa dibuat.")?;
    let _ = shortcut(&menu().join("Pengaturan rafLand.lnk"), &exe, "--settings", "Pengaturan rafLand");
    step("Mendaftarkan ke Windows", 0.88);
    let register = || -> std::io::Result<()> {
        let hk = RegKey::predef(HKEY_CURRENT_USER);
        hk.create_subkey(app_key())?.0.set_value("InstallDir", &dir.to_string_lossy().as_ref())?;
        let k = hk.create_subkey(uninstall_key())?.0;
        let e = exe.to_string_lossy();
        for (n, v) in [("DisplayName", "rafLand".to_string()), ("DisplayVersion", VERSION.into()), ("Publisher", "rafLand".into()), ("DisplayIcon", e.to_string()), ("InstallLocation", dir.to_string_lossy().into()),
            ("UninstallString", format!("\"{e}\" --uninstall")), ("QuietUninstallString", format!("\"{e}\" --uninstall /S"))] { k.set_value(n, &v)?; }
        for (n, v) in [("NoModify", 1u32), ("NoRepair", 1), ("EstimatedSize", (std::fs::metadata(&exe)?.len() / 1024) as u32)] { k.set_value(n, &v)?; }
        Ok(())
    };
    or(register(), "rafLand tidak bisa didaftarkan ke Windows.")?;
    if sandbox().is_none() {
        let mut s = settings::load_settings();
        if let Some(on) = autostart { if on != s.autostart { s.autostart = on; settings::save_settings(&s); } }
        if autostart.is_some() || s.autostart { sys::set_autostart_of(&exe.to_string_lossy(), s.autostart); }
    }
    step("Selesai", 1.0);
    Ok(())
}

/// Removes only rafLand's own files; the folder goes when nothing else is in it.
fn clear(dir: &Path) {
    for f in ["rafland.exe", "rafland.old", "rafland.new", "Uninstall.exe"] { let _ = std::fs::remove_file(dir.join(f)); }
    let _ = std::fs::remove_dir(dir);
}

fn uninstall(dir: &Path, data: bool, step: Step) -> Result<(), String> {
    let exe = dir.join("rafland.exe");
    step("Menutup rafLand", 0.12);
    stop(&exe);
    step("Mengembalikan taskbar dan hook AI", 0.35);
    if sandbox().is_none() {
        crate::taskbar::restore_orphaned();
        let _ = crate::ai::uninstall(crate::ai::Agent::Claude);
        let _ = crate::ai::uninstall(crate::ai::Agent::Codex);
        sys::set_autostart(false);
    }
    step("Menghapus file", 0.65);
    // this exe is running from there: move it out of the way, Windows lets go of it when the window closes
    let bin = std::env::temp_dir().join(format!("rafland-removed-{}.exe", std::process::id()));
    if exe.exists() && std::fs::remove_file(&exe).is_err() && std::fs::rename(&exe, &bin).is_err() { return Err("rafland.exe masih dipakai program lain. Tutup dulu, lalu coba lagi.".into()); }
    let _ = std::env::set_current_dir(std::env::temp_dir());
    clear(dir);
    for l in ["rafLand.lnk", "Pengaturan rafLand.lnk"] { let _ = std::fs::remove_file(menu().join(l)); }
    if data && sandbox().is_none() { let _ = std::fs::remove_dir_all(settings::dir()); let _ = std::fs::remove_dir_all(env_dir("USERPROFILE").join(".rafland")); }
    step("Membersihkan daftar aplikasi", 0.9);
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hk.delete_subkey_all(uninstall_key());
    let _ = hk.delete_subkey_all(app_key());
    step("Selesai", 1.0);
    Ok(())
}
/// Deletes the exe that was moved to %TEMP%, once this process is gone.
fn sweep() {
    use std::os::windows::process::CommandExt;
    let bin = std::env::temp_dir().join(format!("rafland-removed-{}.exe", std::process::id()));
    if bin.exists() { let _ = std::process::Command::new("cmd").raw_arg(format!("/c ping -n 3 127.0.0.1 >nul & del /q \"{}\"", bin.display())).creation_flags(0x0800_0000).spawn(); }
}

fn window() -> Option<HWND> { unsafe { windows::Win32::UI::WindowsAndMessaging::FindWindowW(None, &HSTRING::from(TITLE)).ok().filter(|h| !h.is_invalid()) } }

fn open(mode: &'static str, dir: PathBuf, bg: slint::Image) -> SetupWindow {
    std::env::set_var("SLINT_BACKEND", "winit-software");
    let ui = SetupWindow::new().unwrap();
    let s = settings::load_settings();
    ui.set_bg(bg);
    ui.set_mascot(s.mascot.clone().into()); ui.set_accessory(s.accessory.clone().into());
    ui.set_mode(mode.into());
    ui.set_folder(dir.to_string_lossy().as_ref().into());
    ui.set_option(mode == "install" && s.autostart);
    let old = reg(&uninstall_key(), "DisplayVersion").unwrap_or_default();
    let (h, l, a) = match mode {
        "uninstall" => ("Hapus rafLand?".to_string(), "Hook AI dilepas dan taskbar Windows dikembalikan.".to_string(), "Hapus"),
        "update" if crate::net::newer(VERSION, &old) => (format!("Perbarui ke {VERSION}"), format!("Kamu memakai versi {old}. Pengaturan dan datamu tetap ada."), "Perbarui"),
        "update" => ("Pasang ulang rafLand".into(), format!("Versi {old} sudah terpasang. Pengaturan dan datamu tetap ada."), "Pasang ulang"),
        _ => ("Pasang rafLand".into(), format!("Versi {VERSION}, tanpa izin admin."), "Pasang"),
    };
    ui.set_heading(h.into()); ui.set_lead(l.into()); ui.set_action(a.into());
    ui.on_leave(|| { let _ = slint::quit_event_loop(); });
    ui.on_drag(|| unsafe {
        use windows::Win32::UI::{Input::KeyboardAndMouse::ReleaseCapture, WindowsAndMessaging::{PostMessageW, HTCAPTION, WM_NCLBUTTONDOWN}};
        if let Some(h) = window() { let _ = ReleaseCapture(); let _ = PostMessageW(h, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0)); }
    });
    let w = ui.as_weak();
    ui.on_pick(move || {
        let Some(p) = crate::island_app::pick_folder(window().unwrap_or_default(), "Pilih lokasi pemasangan") else { return };
        let p = PathBuf::from(p);
        // always a folder of its own, never loose files in Documents
        let p = if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("rafLand")) { p } else { p.join("rafLand") };
        if let Some(u) = w.upgrade() { u.set_folder(p.to_string_lossy().as_ref().into()); }
    });
    let w = ui.as_weak();
    ui.on_go(move || {
        let Some(u) = w.upgrade() else { return };
        if u.get_phase() == "done" {
            if mode != "uninstall" { let _ = std::process::Command::new(PathBuf::from(u.get_folder().as_str()).join("rafland.exe")).spawn(); }
            let _ = slint::quit_event_loop();
            return;
        }
        u.set_phase("work".into()); u.set_progress(0.0);
        u.set_heading(match mode { "uninstall" => "Menghapus rafLand", "update" => "Memperbarui rafLand", _ => "Memasang rafLand" }.into());
        u.set_lead("Hanya beberapa detik.".into());
        let (dir, opt, w) = (PathBuf::from(u.get_folder().as_str()), u.get_option(), w.clone());
        std::thread::spawn(move || {
            let step = |t: &str, p: f32| {
                let t = slint::SharedString::from(t);
                let _ = w.upgrade_in_event_loop(move |u| { u.set_step_text(t); u.set_progress(p); });
                std::thread::sleep(Duration::from_millis(330)); // long enough to read
            };
            let r = match mode { "uninstall" => uninstall(&dir, opt, &step), m => install(&dir, (m == "install").then_some(opt), &step) };
            let _ = w.upgrade_in_event_loop(move |u| finish(&u, mode, r));
        });
    });
    ui
}
fn finish(u: &SetupWindow, mode: &str, r: Result<(), String>) {
    let (p, h, l, a) = match r {
        Ok(()) if mode == "uninstall" => ("done", "rafLand sudah dihapus", "Terima kasih sudah mencoba.".to_string(), "Tutup"),
        Ok(()) => ("done", if mode == "update" { "Sudah versi terbaru" } else { "rafLand siap dipakai" }, format!("Versi {VERSION} terpasang. Buka Pengaturan dari ikon di dekat jam."), "Buka rafLand"),
        Err(e) => ("fail", "Belum bisa diselesaikan", e, "Coba lagi"),
    };
    u.set_phase(p.into()); u.set_heading(h.into()); u.set_lead(l.into()); u.set_action(a.into());
}

/// Rounded corners and shadow, and to the front once.
fn frame() {
    slint::Timer::single_shot(Duration::from_millis(30), || unsafe {
        use windows::Win32::Graphics::Dwm::*;
        let Some(h) = window() else { return };
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
        let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(h);
    });
}
fn centre(ui: &SetupWindow) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let k = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() } as f32 / 96.0;
    ui.window().set_position(slint::PhysicalPosition::new((w - (620.0 * k) as i32) / 2, (h - (440.0 * k) as i32) / 2));
}

pub fn main(args: &[String]) -> i32 {
    let has = |f: &str| args.iter().any(|a| a.eq_ignore_ascii_case(f));
    let gone = args[1] == "--uninstall";
    let current = installed();
    let dir = if gone { std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_else(default_dir) }
        else { args.iter().find_map(|a| a.strip_prefix("/D=")).map(PathBuf::from).or_else(|| current.clone()).unwrap_or_else(default_dir) };
    if has("/S") {
        let quiet = |_: &str, _: f32| {};
        let r = if gone { uninstall(&dir, false, &quiet) } else { install(&dir, None, &quiet) };
        if gone { sweep(); }
        if r.is_ok() && has("/UPDATE") { let _ = std::process::Command::new(dir.join("rafland.exe")).spawn(); }
        return if let Err(e) = r { eprintln!("{e}"); 1 } else { 0 };
    }
    if let Some(h) = window() { unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(h); } return 0; }
    let ui = open(if gone { "uninstall" } else if current.is_some() { "update" } else { "install" }, dir, sys::to_slint(&crate::settings_app::backdrop().0));
    centre(&ui);
    frame();
    let auto = slint::Timer::default();
    if has("/UPDATE") && !gone {
        let w = ui.as_weak();
        ui.invoke_go();
        auto.start(slint::TimerMode::Repeated, Duration::from_millis(1300), move || if let Some(u) = w.upgrade() { if u.get_phase() == "done" { u.invoke_go(); } });
    }
    let _ = ui.run();
    if gone { sweep(); }
    0
}

/// Draws every state into a PNG without showing a window on screen.
#[cfg(debug_assertions)]
pub fn shots(dir: &str) {
    let states: [(&'static str, &str); 7] = [("install", "ask"), ("install", "work"), ("install", "done"), ("update", "ask"), ("install", "fail"), ("uninstall", "ask"), ("uninstall", "done")];
    let bg = sys::to_slint(&crate::settings_app::backdrop().0);
    let ui: Vec<_> = states.iter().map(|(m, p)| {
        let u = open(m, default_dir(), bg.clone());
        match *p {
            "work" => { u.set_phase("work".into()); u.set_heading("Memasang rafLand".into()); u.set_lead("Hanya beberapa detik.".into()); u.set_step_text("Menyalin aplikasi".into()); u.set_progress(0.62); }
            "done" => finish(&u, m, Ok(())),
            "fail" => finish(&u, m, Err("File tidak bisa disalin ke folder tujuan. Pilih lokasi lain, atau coba lagi. (Akses ditolak)".into())),
            _ => {}
        }
        u.window().set_position(slint::PhysicalPosition::new(-6000, -6000));
        u.show().unwrap(); u
    }).collect();
    let dir = dir.to_string();
    let t = slint::Timer::default();
    t.start(slint::TimerMode::SingleShot, Duration::from_millis(1500), move || {
        for (i, u) in ui.iter().enumerate() { if let Ok(b) = u.window().take_snapshot() { let _ = image::save_buffer(format!("{dir}/setup{i}.png"), b.as_bytes(), b.width(), b.height(), image::ExtendedColorType::Rgba8); } }
        std::process::exit(0);
    });
    let _ = slint::run_event_loop();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn put_replaces_a_file_and_leaves_nothing_behind() {
        let d = std::env::temp_dir().join(format!("raf-put-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (src, exe) = (d.join("setup.bin"), d.join("rafland.exe"));
        std::fs::write(&src, "new").unwrap(); std::fs::write(&exe, "old").unwrap();
        put(&src, &exe).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        assert!(!d.join("rafland.old").exists() && !d.join("rafland.new").exists());
        std::fs::write(d.join("milik-user.txt"), "x").unwrap();
        clear(&d);
        assert!(!exe.exists() && d.join("milik-user.txt").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
