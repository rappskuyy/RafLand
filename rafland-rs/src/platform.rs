//! Minimal Slint platform for the island: one per-pixel-alpha layered Win32 window,
//! rendered with Slint's software renderer straight into a DIB section.
//! No GPU context, no WebView: this is what keeps the island in the tens of MB.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType, TargetPixel};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, PhysicalSize, PlatformError};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_APP_WAKE: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_APP_TRAY: u32 = WM_APP + 2;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Bgra { b: u8, g: u8, r: u8, a: u8 }

impl TargetPixel for Bgra {
    fn blend(&mut self, c: PremultipliedRgbaColor) {
        let inv = 255 - c.alpha as u32;
        self.r = (self.r as u32 * inv / 255) as u8 + c.red;
        self.g = (self.g as u32 * inv / 255) as u8 + c.green;
        self.b = (self.b as u32 * inv / 255) as u8 + c.blue;
        self.a = (self.a as u32 * inv / 255) as u8 + c.alpha;
    }
    fn from_rgb(r: u8, g: u8, b: u8) -> Self { Bgra { b, g, r, a: 255 } }
    fn background() -> Self { Bgra::default() }
}

/// Hooks the app installs so the platform can talk back without knowing the UI.
#[derive(Default)]
pub struct Hooks {
    /// Called ~30x/s with the global cursor position (physical px, relative to the window).
    pub on_cursor: Option<Box<dyn Fn(i32, i32)>>,
    pub on_deactivate: Option<Box<dyn Fn()>>,
    pub on_files: Option<Box<dyn Fn(Vec<String>)>>,
    pub on_drag_over: Option<Box<dyn Fn()>>,
    pub on_middle: Option<Box<dyn Fn()>>,
    pub on_tray: Option<Box<dyn Fn(u32)>>,
    pub on_command: Option<Box<dyn Fn(u32)>>,
    pub on_hotkey: Option<Box<dyn Fn(i32)>>,
    pub on_display_change: Option<Box<dyn Fn()>>,
}

pub struct IslandWindow {
    pub hwnd: HWND,
    pub window: Rc<MinimalSoftwareWindow>,
    pub scale: Cell<f32>,
    pub size: Cell<(i32, i32)>,
    pub pos: Cell<(i32, i32)>,
    /// Interactive rect in logical px; outside it the window is click-through.
    pub hit: Cell<(f32, f32, f32, f32)>,
    pub click_through: Cell<bool>,
    pub hidden: Cell<bool>,
    pub hooks: RefCell<Hooks>,
    dib: RefCell<Option<(HBITMAP, *mut Bgra, HDC)>>,
}

thread_local! {
    pub static ISLAND: RefCell<Option<Rc<IslandWindow>>> = const { RefCell::new(None) };
}
pub fn island() -> Rc<IslandWindow> { ISLAND.with(|i| i.borrow().clone().expect("island window")) }

type Job = Box<dyn FnOnce() + Send>;
#[derive(Clone)]
struct Proxy { queue: Arc<Mutex<VecDeque<Job>>>, hwnd: Arc<Mutex<isize>> }
impl slint::platform::EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
        unsafe { PostQuitMessage(0) };
        let h = *self.hwnd.lock().unwrap();
        unsafe { let _ = PostMessageW(HWND(h as _), WM_CLOSE, WPARAM(0), LPARAM(0)); }
        Ok(())
    }
    fn invoke_from_event_loop(&self, event: Job) -> Result<(), slint::EventLoopError> {
        self.queue.lock().unwrap().push_back(event);
        let h = *self.hwnd.lock().unwrap();
        unsafe { let _ = PostMessageW(HWND(h as _), WM_APP_WAKE, WPARAM(0), LPARAM(0)); }
        Ok(())
    }
}

pub struct WinPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
    proxy: Proxy,
}

impl WinPlatform {
    pub fn new() -> Self {
        unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
        WinPlatform {
            window: MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer),
            start: Instant::now(),
            proxy: Proxy { queue: Arc::new(Mutex::new(VecDeque::new())), hwnd: Arc::new(Mutex::new(0)) },
        }
    }
    pub fn install() -> Rc<MinimalSoftwareWindow> {
        let p = WinPlatform::new();
        let w = p.window.clone();
        slint::platform::set_platform(Box::new(p)).expect("platform");
        w
    }
}

impl Platform for WinPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> { Ok(self.window.clone()) }
    fn duration_since_start(&self) -> Duration { self.start.elapsed() }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn slint::platform::EventLoopProxy>> { Some(Box::new(self.proxy.clone())) }
    fn run_event_loop(&self) -> Result<(), PlatformError> {
        let iw = island();
        *self.proxy.hwnd.lock().unwrap() = iw.hwnd.0 as isize;
        let mut last_cursor = Instant::now() - Duration::from_secs(1);
        unsafe {
            loop {
                slint::platform::update_timers_and_animations();
                iw.render();

                let animating = self.window.has_active_animations();
                if animating {
                    // sync to the compositor's vblank for smooth 60/120 Hz motion
                    let _ = DwmFlush();
                } else {
                    let next = slint::platform::duration_until_next_timer_update();
                    let cursor_wait = Duration::from_millis(33).saturating_sub(last_cursor.elapsed());
                    let wait = next.map(|d| d.min(cursor_wait)).unwrap_or(cursor_wait);
                    MsgWaitForMultipleObjects(None, false, wait.as_millis().min(1000) as u32, QS_ALLINPUT);
                }
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT { return Ok(()); }
                    if msg.message == WM_HOTKEY {
                        if let Some(f) = iw.hooks.borrow().on_hotkey.as_ref() { f(msg.wParam.0 as i32); }
                        continue;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                // jobs from other threads
                loop {
                    let job = self.proxy.queue.lock().unwrap().pop_front();
                    match job { Some(j) => j(), None => break }
                }
                if last_cursor.elapsed() >= Duration::from_millis(30) {
                    last_cursor = Instant::now();
                    iw.poll_cursor();
                }
            }
        }
    }
}

impl IslandWindow {
    pub fn create(window: Rc<MinimalSoftwareWindow>, lw: f32, lh: f32) -> Rc<IslandWindow> {
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap();
            let class = w!("rafLandIsland");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc), hInstance: hinst.into(), lpszClassName: class,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
                class, w!("rafLand"), WS_POPUP, 0, 0, 10, 10, None, None, hinst, None,
            ).unwrap();
            DragAcceptFiles(hwnd, true);
            let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
            let iw = Rc::new(IslandWindow {
                hwnd, window, scale: Cell::new(scale), size: Cell::new((0, 0)), pos: Cell::new((0, 0)),
                hit: Cell::new((0.0, 0.0, 0.0, 0.0)), click_through: Cell::new(true), hidden: Cell::new(false),
                hooks: RefCell::new(Hooks::default()), dib: RefCell::new(None),
            });
            ISLAND.with(|i| *i.borrow_mut() = Some(iw.clone()));
            iw.window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
            iw.resize(lw, lh);
            iw
        }
    }

    /// Logical size of the transparent canvas the island animates inside.
    pub fn resize(&self, lw: f32, lh: f32) {
        let s = self.scale.get();
        let (w, h) = ((lw * s).round() as i32, (lh * s).round() as i32);
        if (w, h) == self.size.get() { return; }
        self.size.set((w, h));
        self.window.set_size(PhysicalSize::new(w as u32, h as u32));
        unsafe {
            if let Some((bmp, _, dc)) = self.dib.borrow_mut().take() { let _ = DeleteObject(bmp); let _ = DeleteDC(dc); }
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(screen);
            ReleaseDC(None, screen);
            let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1,
                biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            SelectObject(dc, bmp);
            *self.dib.borrow_mut() = Some((bmp, bits as *mut Bgra, dc));
        }
        self.window.request_redraw();
    }

    pub fn move_to(&self, x: i32, y: i32) {
        self.pos.set((x, y));
        self.window.request_redraw();
    }

    fn render(&self) {
        let (w, h) = self.size.get();
        let dib = self.dib.borrow();
        let Some((_, bits, dc)) = *dib else { return };
        let drawn = self.window.draw_if_needed(|r| {
            let buf = unsafe { std::slice::from_raw_parts_mut(bits, (w * h) as usize) };
            r.render(buf, w as usize);
        });
        if drawn && !self.hidden.get() {
            unsafe {
                let (x, y) = self.pos.get();
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
                let r = UpdateLayeredWindow(self.hwnd, None, Some(&POINT { x, y }), Some(&SIZE { cx: w, cy: h }),
                    dc, Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                let _ = r;
                // debug: dump the current frame to %TEMP%\rafland-frame.png when requested
                let req = std::env::temp_dir().join("rafland-dump.req");
                if req.exists() {
                    let _ = std::fs::remove_file(&req);
                    let buf = std::slice::from_raw_parts(bits, (w * h) as usize);
                    let mut rgba = Vec::with_capacity(buf.len() * 4);
                    // composite over a mid-grey so translucent pixels are visible
                    for p in buf { let inv = 255 - p.a as u32; for c in [p.r, p.g, p.b] { rgba.push((c as u32 + 90 * inv / 255) as u8); } rgba.push(255); }
                    let _ = image::save_buffer(std::env::temp_dir().join("rafland-frame.png"), &rgba, w as u32, h as u32, image::ExtendedColorType::Rgba8);
                }
            }
        }
    }

    pub fn show(&self, on: bool) {
        self.hidden.set(!on);
        unsafe { let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }); }
        if on { self.window.request_redraw(); }
    }

    pub fn set_click_through(&self, on: bool) {
        if on == self.click_through.get() { return; }
        self.click_through.set(on);
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let flag = WS_EX_TRANSPARENT.0 as isize;
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, if on { ex | flag } else { ex & !flag });
        }
    }

    pub fn focus(&self) { unsafe { let _ = SetForegroundWindow(self.hwnd); let _ = SetFocus(self.hwnd); } }

    fn poll_cursor(&self) {
        if self.hidden.get() { return; }
        let mut p = POINT::default();
        unsafe { let _ = GetCursorPos(&mut p); }
        let (x, y) = self.pos.get();
        let (cx, cy) = (p.x - x, p.y - y);
        let s = self.scale.get();
        let (hx, hy, hw, hh) = self.hit.get();
        let (lx, ly) = (cx as f32 / s, cy as f32 / s);
        let inside = lx >= hx - 2.0 && lx <= hx + hw + 2.0 && ly >= hy - 2.0 && ly <= hy + hh + 2.0;
        self.set_click_through(!inside);
        if let Some(f) = self.hooks.borrow().on_cursor.as_ref() { f(cx, cy); }
    }

    fn logical(&self, lp: LPARAM) -> LogicalPosition {
        let x = (lp.0 & 0xffff) as i16 as f32; let y = ((lp.0 >> 16) & 0xffff) as i16 as f32;
        let s = self.scale.get();
        LogicalPosition::new(x / s, y / s)
    }
}

fn key_for(vk: u16) -> Option<slint::SharedString> {
    use slint::platform::Key;
    let k = match VIRTUAL_KEY(vk) {
        VK_BACK => Key::Backspace, VK_RETURN => Key::Return, VK_ESCAPE => Key::Escape, VK_TAB => Key::Tab,
        VK_DELETE => Key::Delete, VK_LEFT => Key::LeftArrow, VK_RIGHT => Key::RightArrow, VK_UP => Key::UpArrow,
        VK_DOWN => Key::DownArrow, VK_HOME => Key::Home, VK_END => Key::End, VK_SHIFT => Key::Shift, VK_CONTROL => Key::Control,
        _ => return None,
    };
    Some(k.into())
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(iw) = ISLAND.with(|i| i.borrow().clone()) else { return DefWindowProcW(hwnd, msg, wp, lp) };
    let win = &iw.window;
    match msg {
        WM_MOUSEMOVE => {
            let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut tme);
            win.dispatch_event(WindowEvent::PointerMoved { position: iw.logical(lp) });
            LRESULT(0)
        }
        WM_MOUSELEAVE => { win.dispatch_event(WindowEvent::PointerExited); LRESULT(0) }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_LBUTTONDBLCLK => {
            let button = if msg == WM_RBUTTONDOWN || msg == WM_RBUTTONUP { PointerEventButton::Right } else { PointerEventButton::Left };
            let position = iw.logical(lp);
            dlog(&format!("button msg {msg:#x} at {:?}", (position.x, position.y)));
            if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_LBUTTONDBLCLK {
                SetCapture(hwnd);
                win.dispatch_event(WindowEvent::PointerPressed { position, button });
            } else {
                let _ = ReleaseCapture();
                win.dispatch_event(WindowEvent::PointerReleased { position, button });
            }
            LRESULT(0)
        }
        WM_MBUTTONUP => { if let Some(f) = iw.hooks.borrow().on_middle.as_ref() { f(); } LRESULT(0) }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xffff) as i16 as f32;
            let mut p = POINT { x: (lp.0 & 0xffff) as i16 as i32, y: ((lp.0 >> 16) & 0xffff) as i16 as i32 };
            let _ = ScreenToClient(hwnd, &mut p);
            let s = iw.scale.get();
            win.dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(p.x as f32 / s, p.y as f32 / s), delta_x: 0.0, delta_y: delta / 120.0 * 40.0 });
            LRESULT(0)
        }
        WM_CHAR => {
            let c = wp.0 as u32;
            if c >= 32 && c != 127 {
                if let Some(ch) = char::from_u32(c) {
                    let t: slint::SharedString = ch.to_string().into();
                    win.dispatch_event(WindowEvent::KeyPressed { text: t.clone() });
                    win.dispatch_event(WindowEvent::KeyReleased { text: t });
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_KEYUP => {
            if let Some(t) = key_for(wp.0 as u16) {
                if msg == WM_KEYDOWN { win.dispatch_event(WindowEvent::KeyPressed { text: t }); } else { win.dispatch_event(WindowEvent::KeyReleased { text: t }); }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wp.0 & 0xffff) as u32 == WA_INACTIVE {
                win.dispatch_event(WindowEvent::WindowActiveChanged(false));
                if let Some(f) = iw.hooks.borrow().on_deactivate.as_ref() { f(); }
            } else { win.dispatch_event(WindowEvent::WindowActiveChanged(true)); }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_ACTIVATE as isize),
        WM_DROPFILES => {
            let hdrop = HDROP(wp.0 as _);
            let n = DragQueryFileW(hdrop, 0xFFFFFFFF, None);
            let mut files = vec![];
            for i in 0..n {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                files.push(String::from_utf16_lossy(&buf[..len]));
            }
            DragFinish(hdrop);
            if let Some(f) = iw.hooks.borrow().on_files.as_ref() { f(files); }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let s = ((wp.0 & 0xffff) as f32) / 96.0;
            iw.scale.set(s);
            win.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: s });
            if let Some(f) = iw.hooks.borrow().on_display_change.as_ref() { f(); }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => { if let Some(f) = iw.hooks.borrow().on_display_change.as_ref() { f(); } LRESULT(0) }
        WM_APP_TRAY => { if let Some(f) = iw.hooks.borrow().on_tray.as_ref() { f((lp.0 & 0xffff) as u32); } LRESULT(0) }
        WM_COMMAND => { if let Some(f) = iw.hooks.borrow().on_command.as_ref() { f((wp.0 & 0xffff) as u32); } LRESULT(0) }
        WM_APP_WAKE => LRESULT(0),
        WM_CLOSE => { PostQuitMessage(0); LRESULT(0) }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Debug log to %TEMP%\rafland-debug.log when RAF_DEBUG is set.
pub fn dlog(s: &str) {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("RAF_DEBUG").is_some()) { return; }
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("rafland-debug.log")) {
        let _ = writeln!(f, "{s}");
    }
}

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }
pub fn pcwstr(v: &[u16]) -> PCWSTR { PCWSTR(v.as_ptr()) }
