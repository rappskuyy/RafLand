//! Folder panel of the dock (a small glass window above its icon) and drops from other programs.
use super::*;
use windows::core::Interface;
use windows::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;

/// Off-screen bitmap for a per-pixel-alpha window.
pub(super) struct Surface { bmp: HBITMAP, bits: *mut u32, dc: HDC, w: i32, h: i32 }
impl Surface {
    fn new(w: i32, h: i32) -> Option<Surface> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let Ok(bmp) = CreateDIBSection(dc, &bitmap_info(w, h), DIB_RGB_COLORS, &mut bits, None, 0) else { let _ = DeleteDC(dc); return None };
            SelectObject(dc, bmp);
            Some(Surface { bmp, bits: bits as *mut u32, dc, w, h })
        }
    }
}
impl Drop for Surface { fn drop(&mut self) { unsafe { let _ = DeleteDC(self.dc); let _ = DeleteObject(self.bmp); } } }

pub(super) struct Panel {
    hwnd: HWND, pub key: String, surf: Surface, at: POINT,
    /// Shadow margin, title height, cell size.
    m: f32, title: f32, cw: f32, ch: f32, cols: usize,
    name: String, labels: Vec<String>, apps: Vec<Pin>,
    hover: Option<usize>, press: Option<(i32, i32, Option<usize>)>, cur: (i32, i32), dragging: bool,
    alpha: f32, dirty: bool,
}
impl Panel {
    pub fn rect(&self) -> RECT { let m = self.m as i32; RECT { left: self.at.x + m, top: self.at.y + m, right: self.at.x + self.surf.w - m, bottom: self.at.y + self.surf.h - m } }
    fn cell(&self, i: usize) -> (f32, f32) { (self.m + self.cw * 0.12 + (i % self.cols) as f32 * self.cw, self.m + self.title + (i / self.cols) as f32 * self.ch) }
    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        (0..self.apps.len()).find(|&i| { let (l, t) = self.cell(i); (l..l + self.cw).contains(&(x as f32)) && (t..t + self.ch).contains(&(y as f32)) })
    }
    pub fn redraw(&mut self) { self.dirty = true; }
    fn inside(&self, x: i32, y: i32) -> bool { let m = self.m as i32; x >= m && y >= m && x < self.surf.w - m && y < self.surf.h - m }
}
pub(super) enum PanelEv { Move(i32, i32), Leave, Down(i32, i32), Up(i32, i32), Right(i32, i32) }

unsafe extern "system" fn panel_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    match m {
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            push(Ev::Panel(PanelEv::Move(x, y)));
        }
        0x02A3 => push(Ev::Panel(PanelEv::Leave)),
        WM_LBUTTONDOWN => { SetCapture(h); push(Ev::Panel(PanelEv::Down(x, y))); }
        WM_LBUTTONUP => { let _ = ReleaseCapture(); push(Ev::Panel(PanelEv::Up(x, y))); }
        WM_RBUTTONUP => push(Ev::Panel(PanelEv::Right(x, y))),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

impl Dock {
    pub(super) fn toggle_folder(&mut self, key: &str) {
        let open = self.panel.as_ref().is_some_and(|p| p.key == key);
        self.close_folder();
        if !open { self.open_folder(key); }
    }
    pub(super) fn close_folder(&mut self) {
        self.end_rename(true);
        if let Some(p) = self.panel.take() { unsafe { let _ = DestroyWindow(p.hwnd); } }
        self.dirty = true;
    }
    fn open_folder(&mut self, key: &str) {
        unsafe {
            let inst = GetModuleHandleW(None).unwrap_or_default();
            let class = w!("rafLandFolder");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(panel_proc), hInstance: inst.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
            let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let Ok(hwnd) = CreateWindowExW(style, class, w!("rafLand Folder"), WS_POPUP, 0, 0, 10, 10, None, None, inst, None) else { return };
            // forget clicks from before, see folder_outside
            GetAsyncKeyState(VK_LBUTTON.0 as i32); GetAsyncKeyState(VK_ESCAPE.0 as i32);
            match self.layout_folder(hwnd, key) {
                Some(p) => { self.panel = Some(p); self.paint_folder(); }
                None => { let _ = DestroyWindow(hwnd); }
            }
        }
    }
    /// Keeps an open panel in line with the pins.
    pub(super) fn sync_folder(&mut self) {
        let Some(p) = &self.panel else { return };
        let now = self.pins.iter().find(|f| f.key == p.key);
        let Some(f) = now else { return self.close_folder() };
        if f.items == p.apps && f.name == p.name { return; }
        let (hwnd, key, alpha) = (p.hwnd, p.key.clone(), p.alpha);
        if let Some(mut n) = self.layout_folder(hwnd, &key) { n.alpha = alpha; self.panel = Some(n); }
    }
    fn layout_folder(&mut self, hwnd: HWND, key: &str) -> Option<Panel> {
        let f = self.pins.iter().find(|f| f.key == key)?.clone();
        let i = self.items.iter().position(|i| i.key == key)?;
        let (k, s) = (self.geo.k, self.geo.s);
        let n = f.items.len();
        let cols = ((n as f32).sqrt().ceil() as usize).clamp(3, 7);
        let rows = n.div_ceil(cols).max(1);
        let (m, title, cw, ch) = (14.0 * k, 40.0 * k, s * 1.55, s + 34.0 * k);
        let (w, h) = ((2.0 * m + cols as f32 * cw + cw * 0.24) as i32, (2.0 * m + title + rows as f32 * ch + 8.0 * k) as i32);
        let sl = slots(&self.items, s, false);
        let cx = sl[..i].iter().map(|x| x.w).sum::<f32>() + sl[i].w / 2.0 + self.base_left();
        let g = &self.geo;
        let x = g.mon.left + (g.mon.right - g.mon.left - g.w) / 2 + cx as i32 - w / 2;
        let at = POINT { x: x.clamp(g.mon.left, (g.mon.right - w).max(g.mon.left)), y: (self.rect().top - h + m as i32 - (10.0 * k) as i32).max(g.mon.top) };
        let px = (12.0 * k) as u32;
        let labels = f.items.iter().map(|a| self.fit(&a.name, px, cw * 0.96)).collect();
        Some(Panel { hwnd, key: key.into(), surf: Surface::new(w, h)?, at, m, title, cw, ch, cols, name: f.name, labels, apps: f.items, hover: None, press: None, cur: (0, 0), dragging: false, alpha: 0.0, dirty: true })
    }
    /// Shortens text to `width` pixels.
    fn fit(&mut self, t: &str, px: u32, width: f32) -> String {
        let mut c: Vec<char> = t.chars().take(40).collect();
        let mut out: String = c.iter().collect();
        while c.len() > 1 && text(&mut self.text, &out, px, false).w as f32 > width { c.pop(); out = c.iter().collect::<String>().trim_end().to_string() + "…"; }
        out
    }
    /// A click elsewhere or Esc closes the panel.
    pub(super) fn folder_outside(&mut self, p: POINT, dock: &RECT) {
        self.end_rename(false);
        let Some(f) = &self.panel else { return };
        let (click, esc) = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) != 0, GetAsyncKeyState(VK_ESCAPE.0 as i32) != 0) };
        let within = |r: &RECT| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
        if f.press.is_some() || self.rename.is_some() { return; }
        if esc || click && !within(&f.rect()) && !within(dock) || !self.visible { self.close_folder(); }
    }

    pub(super) fn panel_event(&mut self, e: PanelEv) {
        let far = 10.0 * self.geo.k;
        let Some(p) = &mut self.panel else { return };
        match e {
            PanelEv::Move(x, y) => {
                p.cur = (x, y);
                if let Some((px, py, Some(_))) = p.press { if ((x - px).abs() + (y - py).abs()) as f32 > far { p.dragging = true; } }
                let h = p.hit(x, y);
                p.dirty |= h != p.hover || p.dragging;
                p.hover = h;
            }
            PanelEv::Leave => if p.press.is_none() { p.hover = None; p.dirty = true; },
            PanelEv::Down(x, y) => {
                p.press = Some((x, y, p.hit(x, y)));
                p.dirty = true;
                self.fg = unsafe { GetForegroundWindow().0 as isize };
            }
            PanelEv::Up(x, y) => {
                let (Some((_, py, hit)), dragged) = (p.press.take(), std::mem::take(&mut p.dragging)) else { return };
                p.dirty = true;
                let over = p.hit(x, y);
                let (inside, key, on_title) = (p.inside(x, y), p.key.clone(), (py as f32) < p.m + p.title && over.is_none());
                match hit.map(|i| p.apps[i].clone()) {
                    Some(a) if dragged && !inside => self.move_out(&a.key), // pulled out: back into the dock
                    Some(a) if dragged => if let Some(to) = over {
                        if let Some(f) = self.pins.iter_mut().find(|f| f.key == key) {
                            if let Some(from) = f.items.iter().position(|q| q.key == a.key) { let q = f.items.remove(from); f.items.insert(to.min(f.items.len()), q); }
                        }
                        self.pins_changed();
                    },
                    Some(a) if over == hit => { self.close_folder(); let w = self.windows_of(&a.key); self.go(&a.key, &w); }
                    None if on_title && inside => self.begin_rename(),
                    _ => {}
                }
            }
            PanelEv::Right(x, y) => {
                let at = (p.at.x + x, p.at.y + y);
                let key = p.key.clone();
                let Some(a) = p.hit(x, y).map(|i| p.apps[i].clone()) else { return self.folder_menu(&key, at) };
                self.app_menu(&a.key, at, Some(&a));
            }
        }
    }
    /// Takes an app out of its folder and puts it right behind it.
    pub(super) fn move_out(&mut self, key: &str) {
        let Some(at) = self.pins.iter().position(|f| f.items.iter().any(|p| p.key == key)) else { return };
        if let Some(p) = pins::take(&mut self.pins, key) { let n = self.pins.len(); self.pins.insert((at + 1).min(n), p); }
        self.pins_changed();
    }

    // ================================================================ renaming
    pub(super) fn begin_rename(&mut self) {
        self.end_rename(true);
        let Some(p) = &self.panel else { return };
        let k = self.geo.k;
        let r = p.rect();
        let (w, h) = ((r.right - r.left) as f32 - 28.0 * k, 26.0 * k);
        unsafe {
            let name = crate::platform::wide(&p.name);
            let style = WS_POPUP | WS_BORDER | WINDOW_STYLE(0x0001 | 0x0080); // centred, scrolls sideways
            let Ok(e) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("EDIT"), PCWSTR(name.as_ptr()), style, r.left + (14.0 * k) as i32, r.top + (8.0 * k) as i32, w as i32, h as i32, None, None, None, None) else { return };
            let font = CreateFontW(-((14.0 * k) as i32), 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET.0 as u32, 0, 0, 5, 0, w!("Segoe UI"));
            SendMessageW(e, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
            SendMessageW(e, 0x00C5, WPARAM(40), LPARAM(0)); // EM_LIMITTEXT
            let _ = ShowWindow(e, SW_SHOW);
            let _ = SetForegroundWindow(e);
            let _ = SetFocus(e);
            SendMessageW(e, 0x00B1, WPARAM(0), LPARAM(-1)); // EM_SETSEL: everything
            self.rename = Some(Rename { edit: e, font, since: Instant::now() });
        }
    }
    /// Enter keeps the new name, Esc drops it. True when the key was used.
    pub(super) fn rename_key(&mut self, m: &MSG) -> bool {
        if m.message != WM_KEYDOWN || !self.rename.as_ref().is_some_and(|r| r.edit == m.hwnd) { return false; }
        match VIRTUAL_KEY(m.wParam.0 as u16) {
            VK_RETURN => { self.end_rename(true); true }
            VK_ESCAPE => {
                if let Some(r) = self.rename.take() { unsafe { let _ = DestroyWindow(r.edit); let _ = DeleteObject(r.font); GetAsyncKeyState(VK_ESCAPE.0 as i32); } }
                true
            }
            _ => false,
        }
    }
    /// Saves the name when asked to, or when the user has clicked somewhere else.
    fn end_rename(&mut self, now: bool) {
        let away = self.rename.as_ref().is_some_and(|r| now || r.since.elapsed() > Duration::from_millis(400) && unsafe { GetForegroundWindow() } != r.edit);
        if !away { return; }
        let Some(r) = self.rename.take() else { return };
        let name = apps::title_of(r.edit).trim().to_string();
        unsafe { let _ = DestroyWindow(r.edit); let _ = DeleteObject(r.font); GetAsyncKeyState(VK_LBUTTON.0 as i32); }
        let Some(key) = self.panel.as_ref().map(|p| p.key.clone()) else { return };
        if let Some(f) = self.pins.iter_mut().find(|f| f.key == key) { if !name.is_empty() && f.name != name { f.name = name; self.pins_changed(); } }
    }

    // ================================================================ drawing
    /// Fades in and repaints when something changed; true while moving.
    pub(super) fn tick_folder(&mut self, dt: f32) -> bool {
        let Some(p) = &mut self.panel else { return false };
        let m = near(&mut p.alpha, 1.0, 20.0, dt);
        if p.dirty { self.paint_folder(); } else if m { self.show_folder(); }
        m
    }
    fn show_folder(&self) {
        let Some(p) = &self.panel else { return };
        let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (p.alpha * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let at = POINT { x: p.at.x, y: p.at.y + ((1.0 - p.alpha) * 12.0 * self.geo.k) as i32 };
        unsafe {
            let _ = UpdateLayeredWindow(p.hwnd, None, Some(&at), Some(&SIZE { cx: p.surf.w, cy: p.surf.h }), p.surf.dc, Some(&POINT::default()), COLORREF(0), Some(&b), ULW_ALPHA);
            if !IsWindowVisible(p.hwnd).as_bool() { let _ = ShowWindow(p.hwnd, SW_SHOWNOACTIVATE); }
        }
    }
    fn paint_folder(&mut self) {
        let Some(mut p) = self.panel.take() else { return };
        p.dirty = false;
        let (k, s, dark) = (self.geo.k, self.geo.s, self.is_dark());
        let (w, h) = (p.surf.w, p.surf.h);
        let mut c = Canvas { px: unsafe { std::slice::from_raw_parts_mut(p.surf.bits, (w * h) as usize) }, w, h };
        let (r, ink) = (18.0 * k, if dark { 0xFFFFFF } else { 0x1B1D24 });
        let (hx, hy) = (w as f32 / 2.0 - p.m - r, h as f32 / 2.0 - p.m - r);
        let (alpha, shine) = (self.glass_alpha(), if dark { 0.22 } else { 0.55 });
        for y in 0..h {
            let qy = (y as f32 + 0.5 - h as f32 / 2.0).abs() - hy;
            for x in 0..w {
                let qx = (x as f32 + 0.5 - w as f32 / 2.0).abs() - hx;
                let d = if qx <= 0.0 || qy <= 0.0 { qx.max(qy) - r } else { qx.hypot(qy) - r };
                c.px[(y * w + x) as usize] = if d >= p.m { 0 } else {
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    let shadow = 0.22 * (1.0 - d.max(0.0) / p.m).powi(2) * (1.0 - cov);
                    let rim = (1.0 - (d + 1.0).abs()).max(0.0) * shine;
                    let q = if cov > 0.0 { self.backdrop(p.at.x - self.geo.mon.left + x, p.at.y - self.geo.mon.top + y, dark) } else { [0.0; 3] };
                    let v = |j: usize| (q[j] + (1.0 - q[j]) * rim) * alpha * cov;
                    pack([shadow + alpha * cov, v(0), v(1), v(2)])
                };
            }
        }
        let (big, small) = ((14.0 * k) as u32, (12.0 * k) as u32);
        let t = self.fit(&p.name, big, w as f32 - 2.0 * p.m - 20.0 * k);
        let b = text(&mut self.text, &t, big, false);
        c.text(b, (w - b.w as i32) as f32 / 2.0, p.m + (p.title - b.h as f32) / 2.0 + 2.0 * k, ink);
        for (i, a) in p.apps.iter().enumerate() {
            let (l, t) = p.cell(i);
            let cx = l + p.cw / 2.0;
            let pressed = p.press.is_some_and(|x| x.2 == Some(i));
            if p.hover == Some(i) && !(p.dragging && pressed) { c.round(l + 2.0 * k, t, l + p.cw - 2.0 * k, t + p.ch - 2.0 * k, 12.0 * k, ink, 0.10); }
            let icon = self.kids.get(&a.key);
            let y = t + 5.0 * k;
            c.icon(icon, cx - s / 2.0, y, s, if pressed { 0.62 } else { 1.0 }, if p.dragging && pressed { 0.25 } else { 1.0 });
            let b = text(&mut self.text, &p.labels[i], small, false);
            c.text(b, cx - b.w as f32 / 2.0, y + s + 3.0 * k, ink);
            if self.s.dock_dots && self.open.contains_key(&a.key) { let (r, y) = (2.0 * k, t + p.ch - 6.0 * k); c.round(cx - r, y - r, cx + r, y + r, r, ink, 0.8); }
        }
        if p.dragging { if let Some((_, _, Some(i))) = p.press { c.icon(self.kids.get(&p.apps[i].key), p.cur.0 as f32 - s / 2.0, p.cur.1 as f32 - s / 2.0, s, 1.0, if p.inside(p.cur.0, p.cur.1) { 0.95 } else { 0.6 }); } }
        dump(&c, "rafland-folder");
        self.panel = Some(p);
        self.show_folder();
    }
}
pub(super) struct Rename { edit: HWND, font: HFONT, since: Instant }

// ------------------------------------------------------------------ dropping apps, files and folders on the dock
#[windows::core::implement(IDropTarget)]
pub(super) struct Drops(pub HWND);
impl Drops {
    fn over(&self, pt: &POINTL, effect: *mut DROPEFFECT) {
        let mut p = POINT { x: pt.x, y: pt.y };
        unsafe {
            let _ = ScreenToClient(self.0, &mut p);
            // only ever a link or a copy: the original must stay where it is
            let e = *effect;
            *effect = if e.0 & DROPEFFECT_LINK.0 != 0 { DROPEFFECT_LINK } else { DROPEFFECT(e.0 & DROPEFFECT_COPY.0) };
        }
        push(Ev::DropOver(p.x));
    }
}
impl IDropTarget_Impl for Drops_Impl {
    fn DragEnter(&self, _: Option<&IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> { self.over(pt, effect); Ok(()) }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> { self.over(pt, effect); Ok(()) }
    fn DragLeave(&self) -> windows::core::Result<()> { push(Ev::DropLeave); Ok(()) }
    fn Drop(&self, data: Option<&IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.over(pt, effect);
        let mut v = vec![];
        if let Some(d) = data { unsafe {
            let add = |i: windows::core::Result<IShellItem2>, v: &mut Vec<Pin>| if let Some(p) = i.ok().and_then(|i| apps::pin_of(&i)) { v.push(p); };
            match SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(d) {
                Ok(a) => for i in 0..a.GetCount().unwrap_or(0).min(20) { add(a.GetItemAt(i).and_then(|i| i.cast()), &mut v); },
                Err(e) => if cfg!(debug_assertions) { eprintln!("drop: no shell items, {e}"); }
            }
            if v.is_empty() {
                // programs that only offer plain file names
                let f = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
                match d.GetData(&f) {
                    Ok(mut m) => {
                        let h = HDROP(m.u.hGlobal.0);
                        for i in 0..DragQueryFileW(h, u32::MAX, None).min(20) {
                            let mut b = [0u16; 1024];
                            let n = DragQueryFileW(h, i, Some(&mut b)) as usize;
                            add(SHCreateItemFromParsingName(&windows::core::HSTRING::from(String::from_utf16_lossy(&b[..n])), None), &mut v);
                        }
                        ReleaseStgMedium(&mut m);
                    }
                    Err(e) => if cfg!(debug_assertions) { eprintln!("drop: no files, {e}"); }
                }
            }
        } }
        if cfg!(debug_assertions) { eprintln!("drop: {} item(s)", v.len()); }
        push(Ev::Dropped(v));
        Ok(())
    }
}
