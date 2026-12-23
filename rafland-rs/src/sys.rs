//! Native Windows services: media session (SMTC), master volume, battery, idle time,
//! camera/mic in use, wallpaper, dark mode, autostart, clipboard, screenshots, shell, drag-out.

use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use winreg::enums::*;
use winreg::RegKey;

use crate::platform::wide;

// ---------------------------------------------------------------- media
#[derive(Clone, Default, PartialEq)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub app: String,
    pub playing: bool,
    pub pos: f64,
    pub dur: f64,
    pub key: String,
}

pub struct MediaClient {
    mgr: Option<windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager>,
}

fn now_filetime() -> i64 {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    (d.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

impl MediaClient {
    pub fn new() -> Self {
        unsafe { let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED); }
        let mgr = windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|op| op.get()).ok();
        MediaClient { mgr }
    }
    fn session(&self) -> Option<windows::Media::Control::GlobalSystemMediaTransportControlsSession> {
        self.mgr.as_ref()?.GetCurrentSession().ok()
    }
    pub fn read(&self) -> Option<Media> {
        use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as PS;
        let s = self.session()?;
        let props = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
        let title = props.Title().ok()?.to_string();
        if title.is_empty() { return None; }
        let artist = props.Artist().map(|h| h.to_string()).unwrap_or_default();
        let album = props.AlbumTitle().map(|h| h.to_string()).unwrap_or_default();
        let playing = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(|p| p == PS::Playing).unwrap_or(false);
        let (mut pos, mut dur) = (0.0, 0.0);
        if let Ok(tl) = s.GetTimelineProperties() {
            pos = tl.Position().map(|t| t.Duration as f64 / 1e7).unwrap_or(0.0);
            let end = tl.EndTime().map(|t| t.Duration as f64 / 1e7).unwrap_or(0.0);
            let start = tl.StartTime().map(|t| t.Duration as f64 / 1e7).unwrap_or(0.0);
            dur = end - start;
            if playing {
                if let Ok(lu) = tl.LastUpdatedTime() {
                    if lu.UniversalTime > 0 { pos += ((now_filetime() - lu.UniversalTime) as f64 / 1e7).max(0.0); }
                }
            }
            if dur > 0.0 { pos = pos.min(dur); }
        }
        let app = s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
        Some(Media { key: format!("{title}|{artist}"), title, artist, album, app, playing, pos, dur })
    }
    /// Album art as encoded bytes (jpeg/png).
    pub fn thumbnail(&self) -> Option<Vec<u8>> {
        use windows::Storage::Streams::DataReader;
        let s = self.session()?;
        let props = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
        let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.get().ok()?;
        let size = stream.Size().ok()? as u32;
        if size == 0 || size > 4_000_000 { return None; }
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
        reader.LoadAsync(size).ok()?.get().ok()?;
        let mut buf = vec![0u8; size as usize];
        reader.ReadBytes(&mut buf).ok()?;
        Some(buf)
    }
    pub fn command(&self, cmd: &str) {
        let Some(s) = self.session() else { return };
        let _ = match cmd {
            "play" => s.TryTogglePlayPauseAsync().and_then(|o| o.get()),
            "next" => s.TrySkipNextAsync().and_then(|o| o.get()),
            "prev" => s.TrySkipPreviousAsync().and_then(|o| o.get()),
            "pause" => s.TryPauseAsync().and_then(|o| o.get()),
            c if c.starts_with("seek ") => {
                let sec: f64 = c[5..].parse().unwrap_or(0.0);
                s.TryChangePlaybackPositionAsync((sec * 1e7) as i64).and_then(|o| o.get())
            }
            _ => Ok(false),
        };
    }
}

pub fn app_name(aumid: &str) -> String {
    let id = aumid.to_lowercase();
    for (k, v) in [("spotify", "Spotify"), ("chrome", "Chrome"), ("msedge", "Edge"), ("firefox", "Firefox"), ("zune", "Media Player"),
                   ("microsoft.media", "Media Player"), ("youtube", "YouTube"), ("vlc", "VLC"), ("brave", "Brave"), ("opera", "Opera")] {
        if id.contains(k) { return v.into(); }
    }
    let s = aumid.split('!').next().unwrap_or("").rsplit('\\').next().unwrap_or("").trim_end_matches(".exe");
    let s = s.split('_').next().unwrap_or("").rsplit('.').next().unwrap_or("");
    if s.is_empty() { "Pemutar".into() } else { let mut c = s.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }
}

// ---------------------------------------------------------------- volume
pub struct Volume { ep: Option<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume> }
impl Volume {
    pub fn new() -> Self {
        use windows::Win32::Media::Audio::*;
        use windows::Win32::System::Com::*;
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let ep = (|| -> windows::core::Result<_> {
                let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let dev = en.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
                dev.Activate::<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume>(CLSCTX_ALL, None)
            })().ok();
            Volume { ep }
        }
    }
    pub fn get(&self) -> Option<(f32, bool)> {
        let ep = self.ep.as_ref()?;
        unsafe { Some((ep.GetMasterVolumeLevelScalar().ok()?, ep.GetMute().ok()?.as_bool())) }
    }
    pub fn set(&self, v: f32) { if let Some(ep) = &self.ep { unsafe { let _ = ep.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null()); } } }
    pub fn toggle_mute(&self) {
        if let Some(ep) = &self.ep { unsafe { let m = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false); let _ = ep.SetMute(!m, std::ptr::null()); } }
    }
}

// ---------------------------------------------------------------- battery / idle
pub fn battery() -> Option<(i32, bool)> {
    use windows::Win32::System::Power::*;
    let mut st = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut st).ok()?; }
    if st.BatteryFlag == 128 || st.BatteryLifePercent == 255 { return None; } // no battery
    Some((st.BatteryLifePercent as i32, st.ACLineStatus == 1))
}
/// Presses a key combination, e.g. Win+N.
pub fn press(keys: &[windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY]) {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let key = |k: &VIRTUAL_KEY, f| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *k, dwFlags: f, ..Default::default() } } };
    let mut v: Vec<INPUT> = keys.iter().map(|k| key(k, KEYBD_EVENT_FLAGS(0))).collect();
    v.extend(keys.iter().rev().map(|k| key(k, KEYEVENTF_KEYUP)));
    unsafe { SendInput(&v, std::mem::size_of::<INPUT>() as i32); }
}
/// Estimated minutes left on battery, if Windows knows.
pub fn battery_minutes() -> Option<u32> {
    use windows::Win32::System::Power::*;
    let mut st = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut st).ok()?; }
    (st.BatteryLifeTime != u32::MAX).then_some(st.BatteryLifeTime / 60)
}
pub fn idle_seconds() -> u32 {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if GetLastInputInfo(&mut li).as_bool() { (windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(li.dwTime)) / 1000 } else { 0 }
    }
}

// ---------------------------------------------------------------- camera / mic in use
fn cap_in_use(cap: &str) -> bool {
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    let base = format!(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{cap}");
    for root in [base.clone(), format!(r"{base}\NonPackaged")] {
        let Ok(k) = hk.open_subkey(&root) else { continue };
        for name in k.enum_keys().flatten() {
            if let Ok(sub) = k.open_subkey(&name) {
                let start: u64 = sub.get_value("LastUsedTimeStart").unwrap_or(0);
                let stop: u64 = sub.get_value("LastUsedTimeStop").unwrap_or(1);
                if start > 0 && stop == 0 { return true; }
            }
        }
    }
    false
}
pub fn cam_mic() -> (bool, bool) { (cap_in_use("webcam"), cap_in_use("microphone")) }

// ---------------------------------------------------------------- wallpaper / theme / autostart
pub fn wallpaper_path() -> String {
    let mut buf = [0u16; 520];
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr() as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    let p = String::from_utf16_lossy(&buf[..n]);
    if !p.is_empty() && std::path::Path::new(&p).exists() { return p; }
    let t = std::path::PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
    if t.exists() { t.to_string_lossy().into_owned() } else { String::new() }
}
pub fn set_wallpaper(path: &str) {
    let w = wide(path);
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(w.as_ptr() as _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE);
    }
}
pub fn is_dark_mode() -> bool {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme")).is_ok_and(|v| v == 0)
}
pub fn set_dark_mode(dark: bool) {
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((k, _)) = hk.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") {
        let v: u32 = if dark { 0 } else { 1 };
        let _ = k.set_value("AppsUseLightTheme", &v);
        let _ = k.set_value("SystemUsesLightTheme", &v);
    }
    let s = wide("ImmersiveColorSet");
    unsafe {
        let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(s.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
    }
}
pub fn set_autostart(on: bool) { set_autostart_of(&std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), on); }
pub fn set_autostart_of(exe: &str, on: bool) {
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((k, _)) = hk.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run") {
        if on {
            let _ = k.set_value("rafLand", &format!("\"{exe}\""));
        } else { let _ = k.delete_value("rafLand"); }
    }
}

// ---------------------------------------------------------------- clipboard
pub fn clipboard_seq() -> u32 { unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() } }
pub fn clipboard_text() -> Option<String> {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    unsafe {
        OpenClipboard(None).ok()?;
        let r = (|| {
            let h = GetClipboardData(13).ok()?; // CF_UNICODETEXT
            let p = GlobalLock(HGLOBAL(h.0)) as *const u16;
            if p.is_null() { return None; }
            let mut n = 0; while *p.add(n) != 0 && n < 200_000 { n += 1; }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(HGLOBAL(h.0));
            Some(s)
        })();
        let _ = CloseClipboard();
        r
    }
}
pub fn set_clipboard_text(text: &str) {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    let w = wide(text);
    unsafe {
        if OpenClipboard(None).is_err() { return; }
        let _ = EmptyClipboard();
        if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2) {
            let p = GlobalLock(h) as *mut u16;
            if !p.is_null() { std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len()); let _ = GlobalUnlock(h); let _ = SetClipboardData(13, HANDLE(h.0)); }
        }
        let _ = CloseClipboard();
    }
}
fn set_clipboard_dib(w: i32, h: i32, bgra: &[u8]) {
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    let hdr = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() };
    unsafe {
        if OpenClipboard(None).is_err() { return; }
        let _ = EmptyClipboard();
        let total = 40 + bgra.len();
        if let Ok(hg) = GlobalAlloc(GMEM_MOVEABLE, total) {
            let p = GlobalLock(hg) as *mut u8;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(&hdr as *const _ as *const u8, p, 40);
                // DIB rows are bottom-up
                let stride = (w * 4) as usize;
                for row in 0..h as usize { std::ptr::copy_nonoverlapping(bgra[row * stride..].as_ptr(), p.add(40 + (h as usize - 1 - row) * stride), stride); }
                let _ = GlobalUnlock(hg);
                let _ = SetClipboardData(8, HANDLE(hg.0)); // CF_DIB
            }
        }
        let _ = CloseClipboard();
    }
}

// ---------------------------------------------------------------- screenshot
/// Captures a screen rectangle (physical px) and saves a PNG; returns the file path.
pub fn screenshot(x: i32, y: i32, w: i32, h: i32, folder: &str, copy: bool) -> Result<String, String> {
    use windows::Win32::Graphics::Gdi::*;
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let src = GetDC(None);
        let dc = CreateCompatibleDC(src);
        let bmp = CreateCompatibleBitmap(src, w, h);
        let old = SelectObject(dc, bmp);
        let _ = BitBlt(dc, 0, 0, w, h, src, x, y, SRCCOPY | CAPTUREBLT);
        let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        GetDIBits(dc, bmp, 0, h as u32, Some(bgra.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        SelectObject(dc, old);
        let _ = DeleteObject(bmp); let _ = DeleteDC(dc); ReleaseDC(None, src);
    }
    if copy { set_clipboard_dib(w, h, &bgra); }
    let mut rgba = bgra;
    for px in rgba.chunks_exact_mut(4) { px.swap(0, 2); px[3] = 255; }
    let dir = if folder.is_empty() { pictures_dir().join("rafLand") } else { std::path::PathBuf::from(folder) };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let t = chrono_like_now();
    let file = dir.join(format!("Tangkapan {t}.png"));
    image::save_buffer(&file, &rgba, w as u32, h as u32, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
    Ok(file.to_string_lossy().into_owned())
}
pub fn pictures_dir() -> std::path::PathBuf {
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(k) = hk.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders") {
        if let Ok(p) = k.get_value::<String, _>("My Pictures") { return p.into(); }
    }
    std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Pictures")
}
/// Local time pieces without pulling in chrono.
pub fn local_now() -> (i32, i32, i32, i32, i32, i32, i32) {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe { GetLocalTime() };
    (t.wYear as i32, t.wMonth as i32, t.wDay as i32, t.wHour as i32, t.wMinute as i32, t.wSecond as i32, t.wDayOfWeek as i32)
}
pub fn tz_hours() -> f64 {
    use windows::Win32::System::Time::*;
    let mut tzi = TIME_ZONE_INFORMATION::default();
    let r = unsafe { GetTimeZoneInformation(&mut tzi) };
    let bias = tzi.Bias + if r == 2 { tzi.DaylightBias } else { 0 };
    -(bias as f64) / 60.0
}
fn chrono_like_now() -> String {
    let (y, mo, d, h, mi, s, _) = local_now();
    format!("{y}-{mo:02}-{d:02} {h:02}.{mi:02}.{s:02}")
}

// ---------------------------------------------------------------- shell
pub fn shell_open(target: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    let t = HSTRING::from(target);
    unsafe { ShellExecuteW(None, &HSTRING::from("open"), &t, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL); }
}

/// Starts an OLE drag of a file from the island (Shelf → other apps). Blocks until dropped.
pub fn drag_file_out(hwnd: HWND, path: &str) {
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::*;
    use windows::Win32::UI::Shell::*;
    unsafe {
        let w = wide(path);
        let pidl = ILCreateFromPathW(PCWSTR(w.as_ptr()));
        if pidl.is_null() { return; }
        let arr: windows::core::Result<IShellItemArray> = SHCreateShellItemArrayFromIDLists(&[pidl as *const _]);
        if let Ok(arr) = arr {
            if let Ok(data) = arr.BindToHandler::<_, IDataObject>(None::<&windows::Win32::System::Com::IBindCtx>, &BHID_DataObject) {
                let _ = SHDoDragDrop(hwnd, &data, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK);
            }
        }
        ILFree(Some(pidl));
    }
}

// ---------------------------------------------------------------- images
pub fn to_slint(img: &image::RgbaImage) -> slint::Image {
    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
    slint::Image::from_rgba8(buf)
}
/// Decode, centre-crop to a square and shrink (album art / thumbs).
pub fn decode_square(bytes: &[u8], size: u32) -> Option<image::RgbaImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    let s = w.min(h);
    Some(img.crop_imm((w - s) / 2, (h - s) / 2, s, s).thumbnail(size, size).to_rgba8())
}
/// Average colours of the top-left and bottom-right quarters, saturated a little.
pub fn ambient(img: &image::RgbaImage) -> ([u8; 3], [u8; 3]) {
    let (w, h) = (img.width(), img.height());
    let avg = |x0: u32, y0: u32| {
        let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
        for y in y0..(y0 + h / 2).min(h) { for x in x0..(x0 + w / 2).min(w) { let p = img.get_pixel(x, y); r += p[0] as u32; g += p[1] as u32; b += p[2] as u32; n += 1; } }
        let n = n.max(1);
        let c = [(r / n) as f32, (g / n) as f32, (b / n) as f32];
        let m = (c[0] + c[1] + c[2]) / 3.0;
        [0, 1, 2].map(|i| (m + (c[i] - m) * 1.5).clamp(0.0, 255.0) as u8)
    };
    (avg(0, 0), avg(w / 2, h / 2))
}

// ---------------------------------------------------------------- window under the cursor
/// File name of the program whose window is topmost at a screen point, ignoring `own` and see-through overlays.
pub fn exe_at(x: i32, y: i32, own: HWND) -> Option<String> {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::System::Threading::*;
    unsafe {
        let mut next = GetTopWindow(None).ok();
        while let Some(h) = next {
            next = GetWindow(h, GW_HWNDNEXT).ok();
            if h == own || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() { continue; }
            if GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TRANSPARENT.0 as isize != 0 { continue; }
            let mut r = RECT::default();
            if GetWindowRect(h, &mut r).is_err() || x < r.left || x >= r.right || y < r.top || y >= r.bottom { continue; }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            if cloaked != 0 { continue; }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 520]; let mut n = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(proc, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
            let _ = CloseHandle(proc);
            if !ok { return None; }
            return String::from_utf16_lossy(&buf[..n as usize]).rsplit('\\').next().map(str::to_string);
        }
        None
    }
}
