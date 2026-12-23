//! What the dock shows: open windows grouped per app, pinned apps, and icons.
use std::collections::HashMap;

use windows::core::{w, Interface, HSTRING, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_FileDescription, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow, PROPERTYKEY};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub use crate::dock_pins::{Pin, Seen};

pub const EXPLORER: &str = r"c:\windows\explorer.exe";
fn aumid(key: &str) -> Option<&str> { key.strip_prefix("aumid:") }
/// What the shell calls this app: a file, or an entry of the Start menu's app list.
fn shell_name(key: &str, path: &str) -> String {
    match aumid(key) { Some(id) => format!("shell:AppsFolder\\{id}"), None if !path.is_empty() => path.into(), None => key.into() }
}

// ------------------------------------------------------------------ pins
fn pins_path() -> std::path::PathBuf { crate::settings::dir().join("dock.json") }
fn seen_path() -> std::path::PathBuf { crate::settings::dir().join("dock-taskbar.json") }
/// File Explorer first, like Finder. Everything pinned to the Windows taskbar follows by itself.
fn default_pins() -> Vec<Pin> { vec![Pin { key: EXPLORER.into(), name: "File Explorer".into(), path: EXPLORER.into(), ..Default::default() }] }
pub fn load_pins() -> Vec<Pin> { std::fs::read(pins_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(default_pins) }
pub fn save_pins(p: &[Pin]) { let _ = crate::settings::write_atomic(&pins_path(), &serde_json::to_vec_pretty(p).unwrap_or_default()); }
/// Changes when the settings window edits the list.
pub fn pins_stamp() -> Option<std::time::SystemTime> { std::fs::metadata(pins_path()).and_then(|m| m.modified()).ok() }
pub fn load_seen() -> Seen { std::fs::read(seen_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
pub fn save_seen(s: &Seen) { let _ = crate::settings::write_atomic(&seen_path(), &serde_json::to_vec(s).unwrap_or_default()); }

/// The taskbar's own list of pinned apps, as Explorer stores it.
pub fn taskbar_blob() -> Vec<u8> {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband")
        .and_then(|k| k.get_raw_value("Favorites")).map(|v| v.bytes).unwrap_or_default()
}
/// Reads that list: per app a zero byte, the size and a shell item id; store apps only exist here, not as shortcuts.
/// Also returns how many entries there are, including ones that no longer work.
pub fn taskbar_pins(b: &[u8]) -> (Vec<Pin>, usize) {
    let (mut v, mut n, mut i): (Vec<Pin>, _, _) = (vec![], 0, 0);
    while i + 5 <= b.len() && b[i] == 0 {
        let len = u32::from_le_bytes([b[i + 1], b[i + 2], b[i + 3], b[i + 4]]) as usize;
        i += 5;
        if len < 2 || i + len > b.len() { break; }
        let mut id = b[i..i + len].to_vec();
        id.extend([0; 4]);
        i += len;
        n += 1;
        let item = unsafe { SHCreateItemFromIDList::<IShellItem2>(id.as_ptr() as _) };
        if let Some(p) = item.ok().and_then(|i| pin_of(&i)) { if !v.iter().any(|x| x.key == p.key) { v.push(p); } }
    }
    (v, n)
}

/// Shell programs that many different shortcuts share; these are told apart by app id instead of by exe.
const SHARED: [&str; 9] = ["cmd.exe", "powershell.exe", "pwsh.exe", "mmc.exe", "rundll32.exe", "control.exe", "explorer.exe", "javaw.exe", "wscript.exe"];
/// Turns anything the shell knows (app, shortcut, file, folder) into something the dock can keep.
pub fn pin_of(item: &IShellItem2) -> Option<Pin> {
    unsafe {
        let take = |p: PWSTR| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s };
        let get = |k: &PROPERTYKEY| item.GetString(k).map(take).unwrap_or_default();
        let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).map(take).unwrap_or_default();
        let name = ["lnk", "exe", "url"].iter().fold(name, |n, e| n.strip_suffix(&format!(".{e}")).map(str::to_string).unwrap_or(n));
        let id = get(&PKEY_AppUserModel_ID);
        let file = item.GetDisplayName(SIGDN_FILESYSPATH).map(take).unwrap_or_default();
        let app = |id: &str| Pin { key: format!("aumid:{id}"), name: name.clone(), id: id.into(), ..Default::default() };
        if id == "Microsoft.Windows.Explorer" { return default_pins().pop(); }
        if id.contains('!') { return Some(app(&id)); } // packaged
        let link = file.to_lowercase().ends_with(".lnk");
        let (path, args) = if !file.is_empty() && !link { (file.clone(), String::new()) }
            else if let Some(r) = link.then(|| resolve(&file)).flatten() { r }
            else { (get(&PKEY_Link_TargetParsingPath), get(&PKEY_Link_Arguments)) };
        let exists = std::path::Path::new(&path).is_absolute() && std::path::Path::new(&path).exists();
        let exe = path.rsplit('\\').next().unwrap_or("").to_lowercase();
        if !exists {
            if link || file.is_empty() && id.is_empty() { return None; } // shortcut to something that was removed
            return Some(app(&id));
        }
        if args.is_empty() && exe == "explorer.exe" { return default_pins().pop(); }
        if !args.is_empty() && (SHARED.contains(&exe.as_str()) || id.contains("_crx_")) {
            return Some(if id.is_empty() { Pin { key: format!("{path} {args}").to_lowercase(), name, path, args, ..Default::default() } } else { app(&id) });
        }
        Some(Pin { key: path.to_lowercase(), name, path, args, id, items: vec![] })
    }
}
/// Everything in the Start menu's app list, by name.
pub fn installed() -> Vec<Pin> {
    let mut v: Vec<Pin> = vec![];
    unsafe {
        let Ok(e) = SHGetKnownFolderItem::<_, IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None).and_then(|f| f.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems)) else { return v };
        loop {
            let mut one = [None];
            let mut n = 0;
            if e.Next(&mut one, Some(&mut n)).is_err() || n == 0 { break; }
            let Some(p) = one[0].take().and_then(|i| i.cast::<IShellItem2>().ok()).and_then(|i| pin_of(&i)) else { continue };
            let l = p.name.to_lowercase();
            // manuals and web links are not apps
            if [".txt", ".rtf", ".htm", ".html", ".pdf", ".chm", ".url"].iter().any(|e| p.key.ends_with(e)) || p.key.starts_with("aumid:http") { continue; }
            if p.name.is_empty() || l.contains("uninstall") || l.starts_with("hapus instalan") || v.iter().any(|x| x.key == p.key) { continue; }
            v.push(p);
        }
    }
    v.sort_by_key(|p| p.name.to_lowercase());
    v
}
fn resolve(lnk: &str) -> Option<(String, String)> {
    unsafe {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        sl.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(lnk), STGM_READ).ok()?;
        let (mut p, mut a) = ([0u16; 1024], [0u16; 2048]);
        sl.GetPath(&mut p, std::ptr::null_mut(), 0).ok()?;
        let _ = sl.GetArguments(&mut a);
        let s = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(0)]);
        let path = s(&p);
        (!path.is_empty()).then(|| (path, s(&a)))
    }
}

// ------------------------------------------------------------------ open windows
#[derive(Clone)]
pub struct Open { pub key: String, pub path: String, pub id: String, pub windows: Vec<isize> }

/// Remembers which app a window belongs to, so refreshing is cheap.
#[derive(Default)]
pub struct Windows { known: HashMap<isize, (String, String, String)> }
impl Windows {
    /// Apps with at least one window, front to back.
    pub fn scan(&mut self) -> Vec<Open> {
        let mut all: Vec<isize> = vec![];
        unsafe { let _ = EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize)); }
        self.known.retain(|h, _| all.contains(h));
        let mut v: Vec<Open> = vec![];
        for h in all {
            let (key, path, id) = self.known.entry(h).or_insert_with(|| { let (k, p) = identify(HWND(h as _)); (k, p, window_aumid(HWND(h as _))) }).clone();
            if key.is_empty() { continue; }
            match v.iter_mut().find(|o| o.key == key) { Some(o) => o.windows.push(h), None => v.push(Open { key, path, id, windows: vec![h] }) }
        }
        v
    }
}
unsafe extern "system" fn collect(h: HWND, lp: LPARAM) -> BOOL {
    if is_app_window(h) { (*(lp.0 as *mut Vec<isize>)).push(h.0 as isize); }
    TRUE
}
/// Same rule as Alt+Tab.
fn is_app_window(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() { return false; }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_APPWINDOW.0 == 0 {
            if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 { return false; }
            if GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) { return false; }
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        cloaked == 0 && GetWindowTextLengthW(h) > 0 && !matches!(class_of(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow")
    }
}
pub fn class_of(h: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n])
}
pub fn title_of(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(h, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n])
}
fn identify(h: HWND) -> (String, String) {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let (mut path, mut pkg) = (String::new(), String::new());
        if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let (mut b, mut n) = ([0u16; 1024], 1024u32);
            if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok() { path = String::from_utf16_lossy(&b[..n as usize]); }
            let mut n = 1024u32;
            if GetApplicationUserModelId(p, &mut n, PWSTR(b.as_mut_ptr())).is_ok() && n > 1 { pkg = String::from_utf16_lossy(&b[..n as usize - 1]); }
            let _ = CloseHandle(p);
        }
        // store apps live inside ApplicationFrameHost, browser-installed web apps inside the browser
        let own = window_aumid(h);
        if class_of(h) == "ApplicationFrameWindow" { return if own.is_empty() { Default::default() } else { (format!("aumid:{own}"), String::new()) }; }
        if own.contains("_crx_") { return (format!("aumid:{own}"), path); }
        if !pkg.is_empty() { return (format!("aumid:{pkg}"), path); }
        (path.to_lowercase(), path)
    }
}
fn window_aumid(h: HWND) -> String {
    unsafe {
        SHGetPropertyStoreForWindow::<_, IPropertyStore>(h).and_then(|s| s.GetValue(&PKEY_AppUserModel_ID)).map(|v| v.to_string()).unwrap_or_default()
    }
}
/// "(3) WhatsApp" -> 3. The only unread count Windows lets other apps see.
pub fn badge(title: &str) -> u32 {
    title.trim_start().strip_prefix('(').and_then(|t| t.split_once(')')).map(|(n, _)| n.trim_end_matches('+')).and_then(|n| n.parse().ok()).unwrap_or(0)
}

// ------------------------------------------------------------------ names and launching
pub fn name_of(key: &str, path: &str) -> String {
    unsafe {
        if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(shell_name(key, path)), None) {
            let take = |p: PWSTR| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s };
            if aumid(key).is_none() { if let Ok(p) = item.GetString(&PKEY_FileDescription) { let s = take(p); if !s.trim().is_empty() { return s; } } }
            if let Ok(p) = item.GetDisplayName(SIGDN_NORMALDISPLAY) { return take(p).trim_end_matches(".exe").to_string(); }
        }
    }
    key.rsplit('\\').next().unwrap_or(key).trim_end_matches(".exe").to_string()
}
pub fn launch(key: &str, path: &str, args: &str) {
    let dir = std::path::Path::new(path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(shell_name(key, path)), &HSTRING::from(args), &HSTRING::from(dir), SW_SHOWNORMAL); }
}
/// Items in the Recycle Bin.
pub fn trash_count() -> i64 {
    let mut i = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { let _ = SHQueryRecycleBinW(None, &mut i); }
    i.i64NumItems
}
pub const TRASH: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";

// ------------------------------------------------------------------ icons
pub const ICON: usize = 128;
/// Premultiplied BGRA at 128 and 64 px; the smaller one keeps resting icons crisp.
pub struct Icon { pub big: Vec<u32>, pub small: Vec<u32> }
impl Icon { fn new(big: Vec<u32>) -> Icon { let small = halve(&big, ICON); Icon { big, small } } }

fn px(a: f32, r: f32, g: f32, b: f32) -> u32 { (a * 255.0 + 0.5) as u32 * 0x0100_0000 | ((r * 255.0 + 0.5) as u32) << 16 | ((g * 255.0 + 0.5) as u32) << 8 | (b * 255.0 + 0.5) as u32 }
pub fn un(p: u32) -> [f32; 4] { [(p >> 24) as f32 / 255.0, (p >> 16 & 255) as f32 / 255.0, (p >> 8 & 255) as f32 / 255.0, (p & 255) as f32 / 255.0] }
fn halve(s: &[u32], n: usize) -> Vec<u32> {
    let m = n / 2;
    (0..m * m).map(|i| {
        let (x, y) = (i % m * 2, i / m * 2);
        let q = [s[y * n + x], s[y * n + x + 1], s[(y + 1) * n + x], s[(y + 1) * n + x + 1]];
        (0..4).fold(0, |o, c| o | (q.iter().map(|p| p >> (c * 8) & 255).sum::<u32>() + 2) / 4 << (c * 8))
    }).collect()
}
/// Distance to a rounded square centred in the icon; negative inside.
fn squircle(x: f32, y: f32, half: f32, r: f32) -> f32 {
    let c = ICON as f32 / 2.0;
    let (qx, qy) = ((x - c).abs() - half + r, (y - c).abs() - half + r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}
const HALF: f32 = 58.0;
const RADIUS: f32 = 27.0;

fn raw(shell: &str) -> Option<Vec<u32>> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(shell), None).ok()?;
        let bmp = f.GetImage(SIZE { cx: ICON as i32, cy: ICON as i32 }, SIIGBF_ICONONLY).ok()?;
        let mut out = vec![0u32; ICON * ICON];
        let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: ICON as i32, biHeight: -(ICON as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        let dc = GetDC(None);
        let ok = GetDIBits(dc, bmp, 0, ICON as u32, Some(out.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc); let _ = DeleteObject(bmp);
        if ok == 0 { return None; }
        // some handlers return straight alpha, the compositor needs premultiplied
        if out.iter().any(|p| { let a = p >> 24; (p >> 16 & 255) > a || (p >> 8 & 255) > a || (p & 255) > a }) {
            if out.iter().all(|p| p >> 24 == 0) { out.iter_mut().for_each(|p| *p |= 0xFF00_0000); }
            for p in &mut out { let [a, r, g, b] = un(*p); *p = px(a, r * a, g * a, b * a); }
        }
        Some(out)
    }
}
pub fn sample(src: &[u32], n: usize, x: f32, y: f32) -> [f32; 4] {
    let (x, y) = (x - 0.5, y - 0.5);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |x: f32, y: f32| if x < 0.0 || y < 0.0 || x >= n as f32 || y >= n as f32 { [0.0; 4] } else { un(src[y as usize * n + x as usize]) };
    let (a, b, c, d) = (at(x0, y0), at(x0 + 1.0, y0), at(x0, y0 + 1.0), at(x0 + 1.0, y0 + 1.0));
    std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
}
/// Every icon gets the same rounded square: full-bleed square icons are cut to it, the rest sit on a light tile.
fn mac_tile(src: &[u32]) -> Vec<u32> {
    let n = ICON;
    let solid = |i: usize| src[i] >> 24 > 200;
    let (mut x0, mut y0, mut x1, mut y1, mut count, mut light) = (n, n, 0, 0, 0usize, 0.0);
    for y in 0..n { for x in 0..n { if src[y * n + x] >> 24 > 24 {
        x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x + 1); y1 = y1.max(y + 1);
        if solid(y * n + x) { count += 1; let [_, r, g, b] = un(src[y * n + x]); light += (r + g + b) / 3.0; }
    } } }
    if x1 <= x0 { return src.to_vec(); }
    let (bw, bh) = ((x1 - x0) as f32, (y1 - y0) as f32);
    let full = count as f32 / (bw * bh) > 0.93 && (bw / bh - 1.0).abs() < 0.06;
    let dark_tile = light / count.max(1) as f32 > 0.86;
    let side = if full { HALF * 2.0 } else { HALF * 1.46 };
    let k = bw.max(bh) / side;
    let (cx, cy, c) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0, n as f32 / 2.0);
    (0..n * n).map(|i| {
        let (x, y) = ((i % n) as f32 + 0.5, (i / n) as f32 + 0.5);
        let cov = (0.5 - squircle(x, y, HALF, RADIUS)).clamp(0.0, 1.0);
        if cov == 0.0 { return 0; }
        let p = sample(src, n, cx + (x - c) * k, cy + (y - c) * k);
        let t = y / n as f32;
        let bg = if dark_tile { 0.24 - 0.10 * t } else { 1.0 - 0.09 * t };
        let o: [f32; 4] = std::array::from_fn(|j| (p[j] + if j == 0 { 1.0 - p[0] } else { bg * (1.0 - p[0]) }) * cov);
        px(o[0].min(1.0), o[1].min(1.0), o[2].min(1.0), o[3].min(1.0))
    }).collect()
}
pub fn icon(key: &str, path: &str, mac: bool) -> Option<Icon> {
    let r = raw(&if key == TRASH { key.into() } else { shell_name(key, path) }).or_else(|| raw(path))?;
    Some(Icon::new(if mac && key != TRASH { mac_tile(&r) } else { r }))
}
/// Start button: a small grid of coloured squares on the same tile.
pub fn start_icon() -> Icon {
    const C: [u32; 9] = [0xFF6B6B, 0xFFA94D, 0xFFD43B, 0x69DB7C, 0x38D9A9, 0x4DABF7, 0x748FFC, 0xB197FC, 0xF783AC];
    let n = ICON;
    Icon::new((0..n * n).map(|i| {
        let (x, y) = ((i % n) as f32 + 0.5, (i / n) as f32 + 0.5);
        let cov = (0.5 - squircle(x, y, HALF, RADIUS)).clamp(0.0, 1.0);
        let g = 0.95 - 0.10 * y / n as f32;
        let mut c = [g, g, g + 0.02];
        let (gx, gy) = ((x - 24.0) / 28.0, (y - 24.0) / 28.0);
        if (0.0..3.0).contains(&gx) && (0.0..3.0).contains(&gy) {
            let (lx, ly) = (gx.fract() * 28.0 - 12.0, gy.fract() * 28.0 - 12.0);
            let d = { let (qx, qy) = (lx.abs() - 5.0, ly.abs() - 5.0); qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - 5.0 };
            let a = (0.5 - d).clamp(0.0, 1.0);
            let k = C[gy as usize * 3 + gx as usize];
            for j in 0..3 { let v = (k >> (16 - 8 * j) & 255) as f32 / 255.0; c[j] = c[j] * (1.0 - a) + v * a; }
        }
        px(cov, (c[0] * cov).min(1.0), (c[1] * cov).min(1.0), (c[2] * cov).min(1.0))
    }).collect())
}
/// Folder: the first four apps on a frosted tile.
pub fn folder_icon(apps: &[Option<&Icon>]) -> Icon {
    let n = ICON;
    let mut out: Vec<u32> = (0..n * n).map(|i| {
        let (x, y) = ((i % n) as f32 + 0.5, (i / n) as f32 + 0.5);
        let d = squircle(x, y, HALF, RADIUS);
        let cov = (0.5 - d).clamp(0.0, 1.0) * if d > -2.5 { 0.80 } else { 0.58 };
        let g = (0.80 - 0.12 * y / n as f32) * cov;
        px(cov, g, g, (g * 1.05).min(cov))
    }).collect();
    let (cell, gap) = (45.0f32, 7.0f32);
    let start = (n as f32 - 2.0 * cell - gap) / 2.0;
    for (i, a) in apps.iter().take(4).enumerate() {
        let Some(a) = a else { continue };
        let (x0, y0) = (start + (i % 2) as f32 * (cell + gap), start + (i / 2) as f32 * (cell + gap));
        let k = (ICON / 2) as f32 / cell;
        for y in y0 as usize..(y0 + cell) as usize + 1 { for x in x0 as usize..(x0 + cell) as usize + 1 {
            let s = sample(&a.small, ICON / 2, (x as f32 + 0.5 - x0) * k, (y as f32 + 0.5 - y0) * k);
            let d = un(out[y * n + x]);
            let o: [f32; 4] = std::array::from_fn(|j| (s[j] + d[j] * (1.0 - s[0])).min(1.0));
            out[y * n + x] = px(o[0], o[1], o[2], o[3]);
        } }
    }
    Icon::new(out)
}
