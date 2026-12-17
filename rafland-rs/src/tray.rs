//! System tray icon and its menu.
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CMD_TOGGLE: u32 = 1001;
pub const CMD_SETTINGS: u32 = 1002;
pub const CMD_HISTORY: u32 = 1003;
pub const CMD_QUIT: u32 = 1004;
pub const CMD_OPEN: u32 = 1005;
pub const CMD_CONTROL: u32 = 1006;
pub const CMD_DOCK: u32 = 1007;
pub const CMD_TASKBAR: u32 = 1008;

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() };
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = crate::platform::WM_APP_TRAY;
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        nid.hIcon = LoadImageW(hinst, PCWSTR(1 as _), IMAGE_ICON, 16, 16, LR_DEFAULTCOLOR).map(|h| HICON(h.0)).unwrap_or_default();
    }
    let tip: Vec<u16> = "rafLand".encode_utf16().collect();
    nid.szTip[..tip.len()].copy_from_slice(&tip);
    nid
}

pub fn add(hwnd: HWND) { unsafe { let _ = Shell_NotifyIconW(NIM_ADD, &data(hwnd)); } }
pub fn remove(hwnd: HWND) { unsafe { let _ = Shell_NotifyIconW(NIM_DELETE, &data(hwnd)); } }

/// Shows the context menu; returns the chosen command id (0 = none).
pub fn menu(hwnd: HWND, island_visible: bool, dock: bool, taskbar_hidden: bool) -> u32 {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        let item = |id: u32, text: &str| { let w = crate::platform::wide(text); let _ = AppendMenuW(m, MF_STRING, id as usize, PCWSTR(w.as_ptr())); };
        let _ = AppendMenuW(m, MF_STRING | MF_GRAYED, 0, windows::core::w!("rafLand 2.3"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        item(CMD_OPEN, "Buka panel");
        item(CMD_CONTROL, "Panel kontrol");
        item(CMD_TOGGLE, if island_visible { "Sembunyikan island" } else { "Tampilkan island" });
        item(CMD_DOCK, if dock { "Matikan dock" } else { "Aktifkan dock" });
        if taskbar_hidden { item(CMD_TASKBAR, "Tampilkan taskbar 15 detik"); }
        item(CMD_HISTORY, "Riwayat AI coding");
        item(CMD_SETTINGS, "Pengaturan");
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        item(CMD_QUIT, "Keluar");
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, p.x, p.y, 0, hwnd, None);
        let _ = DestroyMenu(m);
        cmd.0 as u32
    }
}
