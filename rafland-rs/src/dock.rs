//! Mac-style dock. Runs on its own thread inside the island process and draws straight into a
//! per-pixel-alpha window: no GPU context and no UI toolkit, so it only costs a few MB.
//! It redraws only while something moves.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Ole::{IDropTarget, OleInitialize, RegisterDragDrop, RevokeDragDrop};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::dock_apps::{self as apps, Icon, Pin};
use crate::dock_pins as pins;
use crate::dock_layout::{base_width, hit, layout, Slot};
use crate::settings::Settings;
use crate::{sys, taskbar};

#[path = "dock_folder.rs"]
mod folder;
use folder::{Drops, Panel, PanelEv, Rename};

static CHANGED: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static IMPORT: AtomicBool = AtomicBool::new(false);
static PEEK: AtomicBool = AtomicBool::new(false);
static THREAD: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

/// Starts, updates or stops the dock so it matches the settings.
pub fn apply(shared: &Arc<Mutex<Settings>>) {
    let on = shared.lock().unwrap().dock_on;
    let mut t = THREAD.lock().unwrap();
    if t.as_ref().is_some_and(|h| h.is_finished()) { *t = None; }
    if t.is_some() { CHANGED.store(true, SeqCst); return; }
    if !on { taskbar::restore(); return; } // also cleans up after a crash
    STOP.store(false, SeqCst);
    let s = shared.clone();
    *t = std::thread::Builder::new().name("dock".into()).spawn(move || run(s)).ok();
}
pub fn stop() {
    STOP.store(true, SeqCst);
    let t = THREAD.lock().unwrap().take();
    if let Some(t) = t { let _ = t.join(); }
    taskbar::restore();
}
pub fn import_pins() { IMPORT.store(true, SeqCst); }
/// Lends the screen edge back to the Windows taskbar for a while (tray icons).
pub fn peek_taskbar() { PEEK.store(true, SeqCst); }

// ------------------------------------------------------------------ window messages
enum Ev { Move(i32, i32), Leave, Down(i32, i32), Up(i32), Right(i32), Middle(i32), Wheel(i32, f32), Windows, Title, Flash(isize), Explorer, Screen, Look, End, Panel(PanelEv), DropOver(i32), DropLeave, Dropped(Vec<Pin>) }
thread_local! {
    static EVENTS: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static MSGS: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
}
fn push(e: Ev) { EVENTS.with(|q| q.borrow_mut().push_back(e)); }

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    let (hook, created) = MSGS.get();
    match m {
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            push(Ev::Move(x, y));
        }
        0x02A3 => push(Ev::Leave), // WM_MOUSELEAVE
        WM_LBUTTONDOWN => { SetCapture(h); push(Ev::Down(x, y)); }
        WM_LBUTTONUP => { let _ = ReleaseCapture(); push(Ev::Up(x)); }
        WM_RBUTTONUP => push(Ev::Right(x)),
        WM_MBUTTONUP => push(Ev::Middle(x)),
        WM_MOUSEWHEEL => {
            let mut p = POINT { x, y };
            let _ = ScreenToClient(h, &mut p);
            push(Ev::Wheel(p.x, (wp.0 >> 16 & 0xffff) as i16 as f32 / 120.0));
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_DISPLAYCHANGE | WM_DPICHANGED => push(Ev::Screen),
        WM_SETTINGCHANGE => push(Ev::Look),
        WM_ENDSESSION if wp.0 != 0 => { taskbar::restore(); push(Ev::End); }
        _ if m == hook && hook != 0 => match wp.0 as u32 & 0xffff {
            0x8006 => push(Ev::Flash(lp.0)),
            6 => push(Ev::Title),
            1 | 2 | 4 | 0x8004 => push(Ev::Windows),
            _ => {}
        },
        _ if m == created && created != 0 => push(Ev::Explorer),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}
unsafe extern "system" fn on_shown(_: HWINEVENTHOOK, _: u32, h: HWND, obj: i32, _: i32, _: u32, _: u32) {
    if obj == 0 && taskbar::is_tray(&apps::class_of(h)) { push(Ev::Explorer); }
}

// ------------------------------------------------------------------ model
#[derive(PartialEq, Clone, Copy)]
enum Kind { Start, App, Folder, Sep, Trash, Tray, Status, Clock }
struct Item {
    kind: Kind, key: String, name: String, path: String, pin: Option<Pin>, windows: Vec<isize>, icon: Option<Icon>,
    /// 0..1 while appearing or disappearing.
    grow: f32,
    gone: bool,
    /// Start and number of hops.
    bounce: Option<(Instant, f32)>,
    badge: u32,
    /// Contents a folder icon was drawn for.
    sig: String,
}
impl Item {
    fn new(kind: Kind, key: &str, name: &str, path: &str) -> Item {
        Item { kind, key: key.into(), name: name.into(), path: path.into(), pin: None, windows: vec![], icon: None, grow: 0.0, gone: false, bounce: None, badge: 0, sig: String::new() }
    }
}
struct Wall { w: usize, y0: usize, h: usize, px: Vec<u32> }
struct TextBmp { w: usize, h: usize, a: Vec<u8> }
enum Job { Icon { key: String, path: String, mac: bool, name: bool }, Wall, Network, Taskbar(Vec<u8>, bool) }
enum Done { Icon(String, Option<Icon>, Option<String>), Wall(Option<Wall>), Network(u8), Taskbar(Vec<Pin>, usize, bool) }
/// What the right end of the dock shows.
#[derive(Clone, PartialEq, Default)]
struct Status { network: u8, volume: i32, muted: bool, battery: Option<(i32, bool)>, time: String, date: String }

/// Ready-made glass pixels for the rows the bar can cover.
struct Glass { key: (i32, i32, i32, u32, bool), y0: i32, px: Vec<u32> }
struct Geo { mon: RECT, k: f32, bottom: i32, s: f32, w: i32, h: i32 }
struct Dock {
    hwnd: HWND, s: Settings, items: Vec<Item>, pins: Vec<Pin>, order: Vec<String>, scan: apps::Windows,
    geo: Geo, dib: Option<(HBITMAP, *mut u32, HDC)>, dib_size: (i32, i32), wall: Option<Wall>, wall_stamp: Option<SystemTime>, frost: Option<Glass>, dark: bool,
    mouse: f32, hover: bool, amount: f32, slide: f32, visible: bool,
    press: Option<(i32, i32, usize)>,
    /// Dragged app, cursor x, how far above the dock it is.
    drag: Option<(String, f32, f32)>,
    /// App under the dragged one and since when: becomes a folder on release.
    merge: Option<(String, Instant)>,
    /// Something from another program hovers here: place in the list, or the folder it would go into.
    drop: Option<(usize, Option<String>)>,
    panel: Option<Panel>, rename: Option<Rename>,
    /// Icons of apps inside folders, and which were asked for.
    kids: HashMap<String, Icon>, asked: Vec<String>,
    /// Open windows per app.
    open: HashMap<String, Vec<isize>>,
    blob: Vec<u8>, pins_stamp: Option<SystemTime>,
    fg: isize,
    revealed: bool, edge_at: Option<Instant>, away_at: Option<Instant>, blocked_at: Option<Instant>, peek_until: Option<Instant>,
    appbar: Option<RECT>, trash_full: bool, jobs: Sender<Job>, text: HashMap<(String, u32), TextBmp>, dirty: bool,
    status: Status, sound: sys::Volume,
}

fn wall_stamp() -> Option<SystemTime> { std::fs::metadata(sys::wallpaper_path()).and_then(|m| m.modified()).ok() }

/// Icons and the wallpaper are loaded here so the animation never waits for the disk.
fn worker(rx: Receiver<Job>, tx: Sender<Done>) {
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    while let Ok(j) = rx.recv() {
        let d = match j {
            Job::Icon { key, path, mac, name } => {
                let n = name.then(|| apps::name_of(&key, &path));
                let i = apps::icon(&key, &path, mac);
                Done::Icon(key, i, n)
            }
            Job::Taskbar(b, all) => { let (v, n) = apps::taskbar_pins(&b); Done::Taskbar(v, n, all) }
            Job::Network => Done::Network(crate::control::network_kind()),
            Job::Wall => Done::Wall(crate::wall::blurred_desktop().map(|i| {
                // only the part the dock can ever cover
                let (w, h) = (i.width() as usize, i.height() as usize);
                let y0 = h * 3 / 5;
                Wall { w, h, y0, px: i.as_raw()[y0 * w * 4..].chunks_exact(4).map(|p| 0xFF00_0000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect() }
            })),
        };
        if tx.send(d).is_err() { return; }
    }
}

fn run(shared: Arc<Mutex<Settings>>) {
    unsafe {
        let _ = OleInitialize(None);
        let inst = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("rafLandDock");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&wc);
        let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(hwnd) = CreateWindowExW(style, class, w!("rafLand Dock"), WS_POPUP, 0, 0, 10, 10, None, None, inst, None) else { return };
        MSGS.set((RegisterWindowMessageW(w!("SHELLHOOK")), RegisterWindowMessageW(w!("TaskbarCreated"))));
        let _ = RegisterShellHookWindow(hwnd);
        let drops: IDropTarget = Drops(hwnd).into();
        let _ = RegisterDragDrop(hwnd, &drops);
        let hook = SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_shown), taskbar::explorer_pid(), 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        let (jobs, jrx) = channel();
        let (dtx, done) = channel();
        std::thread::spawn(move || worker(jrx, dtx));

        let s = shared.lock().unwrap().clone();
        let mut d = Dock {
            hwnd, items: vec![], pins: apps::load_pins(), order: vec![], scan: Default::default(),
            geo: Geo { mon: RECT::default(), k: 1.0, bottom: 0, s: 48.0, w: 0, h: 0 }, dib: None, dib_size: (0, 0),
            wall: None, wall_stamp: wall_stamp(), frost: None, dark: sys::is_dark_mode(), mouse: 0.0, hover: false, amount: 0.0, slide: 1.0, visible: false,
            press: None, drag: None, merge: None, drop: None, panel: None, rename: None, kids: HashMap::new(), asked: vec![], open: HashMap::new(), blob: vec![], pins_stamp: apps::pins_stamp(), fg: 0, revealed: false, edge_at: None, away_at: None, blocked_at: None, peek_until: None,
            appbar: None, trash_full: apps::trash_count() > 0, jobs, text: HashMap::new(), dirty: true, status: Status::default(), sound: sys::Volume::new(), s,
        };
        let _ = d.jobs.send(Job::Wall);
        d.read_status(true);
        if d.s.dock_hide_taskbar { taskbar::hide(); } else { taskbar::restore(); }
        d.refresh();
        d.check_pins(false);
        let (mut last, mut slow, mut check, mut second, mut ticks) = (Instant::now(), Instant::now(), Instant::now(), Instant::now(), 0u32);
        let mut refresh_at: Option<Instant> = None;

        loop {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() { if d.rename_key(&msg) { continue; } let _ = TranslateMessage(&msg); DispatchMessageW(&msg); }
            let mut end = STOP.load(SeqCst);
            while let Some(e) = EVENTS.with(|q| q.borrow_mut().pop_front()) {
                match e {
                    Ev::Windows => { let t = Instant::now() + Duration::from_millis(60); refresh_at = Some(refresh_at.map_or(t, |r| r.min(t))); }
                    Ev::Title => { refresh_at.get_or_insert(Instant::now() + Duration::from_millis(1500)); } // some apps animate their title
                    Ev::Explorer => if d.s.dock_hide_taskbar && d.peek_until.is_none() { taskbar::hide(); },
                    Ev::End => end = true,
                    e => d.event(e),
                }
            }
            if CHANGED.swap(false, SeqCst) {
                let s = shared.lock().unwrap().clone();
                if s.dock_on { d.reload(s); } else { end = true; }
            }
            if end { break; }
            
            if IMPORT.swap(false, SeqCst) { d.check_pins(true); }
            if PEEK.swap(false, SeqCst) { d.peek(); }
            while let Ok(r) = done.try_recv() { d.finished(r); }

            let now = Instant::now();
            if refresh_at.is_some_and(|t| now >= t) { refresh_at = None; d.refresh(); }
            if now - slow > Duration::from_secs(3) { slow = now; d.refresh(); d.check_files(); }
            if now - second > Duration::from_secs(1) { second = now; ticks += 1; d.read_status(ticks % 8 == 0); d.check_pins(false); }
            if now - check > Duration::from_millis(90) { check = now; d.check_cover(now); }
            let dt = (now - last).as_secs_f32().min(0.05);
            last = now;
            let moving = d.tick(now, dt) | d.tick_folder(dt);
            if d.dirty || moving { d.draw(now); d.dirty = false; }
            if moving {
                let t = Instant::now();
                let _ = DwmFlush();
                if t.elapsed() < Duration::from_millis(1) { std::thread::sleep(Duration::from_millis(8)); } // display is off
            } else {
                MsgWaitForMultipleObjects(None, false, if refresh_at.is_some_and(|t| t - Instant::now() < Duration::from_millis(100)) { 30 } else { 100 }, QS_ALLINPUT);
            }
        }
        d.reserve(false);
        d.close_folder();
        let _ = RevokeDragDrop(hwnd);
        let _ = UnhookWinEvent(hook);
        let _ = DeregisterShellHookWindow(hwnd);
        if let Some((b, _, dc)) = d.dib.take() { let _ = DeleteDC(dc); let _ = DeleteObject(b); }
        let _ = DestroyWindow(hwnd);
        taskbar::restore();
    }
}

/// Moves `a` smoothly towards `to`; true while it is still moving.
fn near(a: &mut f32, to: f32, rate: f32, dt: f32) -> bool {
    if *a == to { return false; }
    *a += (to - *a) * (1.0 - (-rate * dt).exp());
    if (*a - to).abs() < 0.003 { *a = to; }
    true
}

impl Dock {
    // ================================================================ settings and content
    fn reload(&mut self, s: Settings) {
        let icons = s.dock_icons != self.s.dock_icons;
        if s.dock_hide_taskbar { if self.peek_until.is_none() { taskbar::hide(); } } else { taskbar::restore(); }
        self.s = s;
        self.dark = sys::is_dark_mode();
        if icons { self.asked.clear(); for i in &self.items { self.want_icon(i, false); } }
        self.refresh();
    }
    fn want_icon(&self, i: &Item, name: bool) {
        if matches!(i.kind, Kind::App | Kind::Trash) {
            let _ = self.jobs.send(Job::Icon { key: i.key.clone(), path: i.path.clone(), mac: self.s.dock_icons == "mac", name });
        }
    }
    fn finished(&mut self, r: Done) {
        match r {
            Done::Network(n) => self.status.network = n,
            Done::Wall(w) => { self.wall = w; self.frost = None; }
            Done::Taskbar(now, n, all) => {
                let mut seen = apps::load_seen();
                let old = seen.clone();
                let changed = pins::follow(&mut self.pins, &mut seen, now, n, all);
                if seen != old { apps::save_seen(&seen); }
                if changed { self.pins_changed(); }
            }
            Done::Icon(key, icon, name) => if self.pins.iter().any(|p| p.items.iter().any(|a| a.key == key)) {
                // asked first: its old place in the dock may still be shrinking away
                let Some(icon) = icon else { return };
                for i in self.items.iter_mut().filter(|i| i.pin.as_ref().is_some_and(|p| p.items.iter().any(|a| a.key == key))) { i.sig.clear(); }
                self.kids.insert(key, icon);
                self.draw_folders();
            } else if let Some(i) = self.items.iter_mut().find(|i| i.key == key) {
                if icon.is_some() { i.icon = icon; }
                if let Some(n) = name { i.name = n; }
            },
        }
        self.dirty = true;
    }
    fn check_files(&mut self) {
        let full = apps::trash_count() > 0;
        if full != self.trash_full {
            self.trash_full = full;
            if let Some(i) = self.items.iter().find(|i| i.kind == Kind::Trash) { self.want_icon(i, false); }
        }
        let stamp = wall_stamp();
        if stamp != self.wall_stamp { self.wall_stamp = stamp; let _ = self.jobs.send(Job::Wall); }
    }

    fn read_status(&mut self, network: bool) {
        if !self.s.dock_status && !self.s.dock_clock { return; }
        if network { let _ = self.jobs.send(Job::Network); }
        let mut n = self.status.clone();
        if let Some((v, m)) = self.sound.get() { n.volume = (v * 100.0).round() as i32; n.muted = m; }
        n.battery = sys::battery();
        let (y, mo, d, h, mi, ..) = sys::local_now();
        let hour = if self.s.clock_24h { h } else { (h + 11) % 12 + 1 };
        n.time = format!("{hour:02}.{mi:02}{}", if self.s.clock_24h { "" } else if h < 12 { " AM" } else { " PM" });
        n.date = format!("{d:02}/{mo:02}/{y}");
        if n != self.status { self.status = n; self.dirty = true; }
    }

    /// Looks for apps pinned in Windows and for edits made in the settings window.
    fn check_pins(&mut self, all: bool) {
        let stamp = apps::pins_stamp();
        if stamp != self.pins_stamp { self.pins_stamp = stamp; self.pins = apps::load_pins(); self.refresh(); }
        let b = apps::taskbar_blob();
        if !b.is_empty() && (all || b != self.blob) { self.blob = b.clone(); let _ = self.jobs.send(Job::Taskbar(b, all)); }
    }
    fn pins_changed(&mut self) {
        apps::save_pins(&self.pins);
        self.pins_stamp = apps::pins_stamp();
        self.refresh();
    }
    /// Loads icons of apps inside folders and redraws folders whose contents changed.
    fn draw_folders(&mut self) {
        let inner: Vec<Pin> = self.pins.iter().flat_map(|p| p.items.iter().cloned()).collect();
        self.kids.retain(|k, _| inner.iter().any(|p| &p.key == k));
        self.asked.retain(|k| inner.iter().any(|p| &p.key == k));
        for p in &inner { if !self.asked.contains(&p.key) {
            self.asked.push(p.key.clone());
            let _ = self.jobs.send(Job::Icon { key: p.key.clone(), path: p.path.clone(), mac: self.s.dock_icons == "mac", name: false });
        } }
        for i in &mut self.items {
            let Some(p) = i.pin.as_ref().filter(|p| p.is_folder()) else { continue };
            let sig = p.items.iter().take(4).map(|a| a.key.as_str()).collect::<Vec<_>>().join("|");
            if sig != i.sig {
                i.icon = Some(apps::folder_icon(&p.items.iter().take(4).map(|a| self.kids.get(&a.key)).collect::<Vec<_>>()));
                i.sig = sig;
                self.dirty = true;
            }
        }
        if let Some(p) = &mut self.panel { p.redraw(); }
    }

    /// Brings the list in line with the open windows and the pins, keeping what is already there.
    fn refresh(&mut self) {
        let mut open: Vec<apps::Open> = vec![];
        for mut o in self.scan.scan() {
            if !pins::contains(&self.pins, &o.key) { if let Some(p) = pins::all(&self.pins).find(|p| p.owns(&o.path, &o.id)) { o.key = p.key.clone(); } }
            match open.iter_mut().find(|x| x.key == o.key) { Some(x) => x.windows.extend(o.windows), None => open.push(o) }
        }
        self.open = open.iter().map(|o| (o.key.clone(), o.windows.clone())).collect();
        self.order.retain(|k| open.iter().any(|o| &o.key == k));
        for o in open.iter().rev() { if !self.order.contains(&o.key) { self.order.push(o.key.clone()); } }

        let mut want: Vec<Item> = vec![];
        if self.s.dock_start { want.push(Item::new(Kind::Start, "start", "Start", "")); }
        for p in &self.pins { let mut i = Item::new(if p.is_folder() { Kind::Folder } else { Kind::App }, &p.key, &p.name, &p.path); i.pin = Some(p.clone()); want.push(i); }
        if self.s.dock_running {
            let extra: Vec<_> = self.order.iter().filter(|k| !pins::contains(&self.pins, k)).filter_map(|k| open.iter().find(|o| &o.key == k)).collect();
            if !extra.is_empty() && !want.is_empty() { want.push(Item::new(Kind::Sep, "sep1", "", "")); }
            for o in extra { want.push(Item::new(Kind::App, &o.key, "", &o.path)); }
        }
        if self.s.dock_trash {
            want.push(Item::new(Kind::Sep, "sep2", "", ""));
            want.push(Item::new(Kind::Trash, apps::TRASH, "Recycle Bin", ""));
        }

        if self.s.dock_status || self.s.dock_clock { want.push(Item::new(Kind::Sep, "sep3", "", "")); }
        if self.s.dock_status {
            want.push(Item::new(Kind::Tray, "tray", "Ikon tray", ""));
            want.push(Item::new(Kind::Status, "status", "Wi-Fi, suara, baterai", ""));
        }
        if self.s.dock_clock { want.push(Item::new(Kind::Clock, "clock", "Notifikasi dan kalender", "")); }

        let first = self.items.is_empty();
        let mut old: Vec<Option<Item>> = std::mem::take(&mut self.items).into_iter().map(Some).collect();
        let mut changed = old.len() != want.len();
        for w in &mut want {
            if let Some(mut o) = old.iter_mut().find(|o| o.as_ref().is_some_and(|o| o.key == w.key)).and_then(Option::take) {
                o.gone = false;
                o.pin = w.pin.take();
                if o.kind == Kind::Folder && o.name != w.name { o.name = std::mem::take(&mut w.name); changed = true; }
                if o.path.is_empty() { o.path = std::mem::take(&mut w.path); }
                *w = o;
            } else {
                changed = true;
                if first { w.grow = 1.0; }
                if w.kind == Kind::Start { w.icon = Some(apps::start_icon()); }
                self.want_icon(w, w.name.is_empty());
            }
            let win: Vec<isize> = match &w.pin {
                Some(p) if p.is_folder() => p.items.iter().filter_map(|a| self.open.get(&a.key)).flatten().copied().collect(),
                _ => self.open.get(&w.key).cloned().unwrap_or_default(),
            };
            if w.windows.is_empty() && !win.is_empty() { w.bounce = None; } // it has started
            let exe = w.path.rsplit('\\').next().unwrap_or("");
            let badge = if matches!(w.kind, Kind::App | Kind::Folder) && !crate::dodge::is_browser(exe) { win.iter().map(|h| apps::badge(&apps::title_of(HWND(*h as _)))).max().unwrap_or(0) } else { 0 };
            changed |= badge != w.badge || win.is_empty() != w.windows.is_empty();
            w.badge = badge;
            w.windows = win;
        }
        // closed apps shrink away instead of vanishing
        for (n, o) in old.into_iter().enumerate() {
            if let Some(mut o) = o { if o.grow > 0.01 { o.gone = true; o.windows.clear(); want.insert(n.min(want.len()), o); } }
        }
        self.items = want;
        self.place();
        self.draw_folders();
        self.sync_folder();
        self.dirty |= changed;
        if test_offset().is_some() {
            let (mut x, mut t) = (self.base_left(), String::new());
            for (i, s) in self.items.iter().zip(slots(&self.items, self.geo.s, true)) { t += &format!("{}\t{}\t{}\t{}\n", x + s.w / 2.0, s.w, i.key, i.name); x += s.w; }
            let _ = std::fs::write(crate::settings::dir().join("dock-items.txt"), t);
        }
    }

    // ================================================================ geometry
    fn zoom(&self) -> f32 { self.s.dock_zoom.clamp(1.0, 2.2) }
    fn gap(&self) -> f32 { self.s.dock_gap.clamp(0.0, 40.0) * self.geo.k }
    fn place(&mut self) {
        unsafe {
            let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut mi);
            let (mut dx, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let k = dx as f32 / 96.0;
            let mon = mi.rcMonitor;
            let bottom = if self.s.dock_hide_taskbar { mon.bottom } else { taskbar::top().filter(|t| *t > mon.bottom - 200 && *t < mon.bottom).unwrap_or(mon.bottom) };
            let bottom = bottom - test_offset().unwrap_or(0);
            let mw = (mon.right - mon.left) as f32;
            let units = base_width(&slots(&self.items, 1.0, true)) + 0.4;
            let s = (self.s.dock_size.clamp(28.0, 80.0) * k).min(mw * 0.96 / units); // many apps: shrink instead of running off the screen
            let z = self.zoom();
            let w = (units * s + (z - 1.0) * s * 3.4 + 40.0 * k) as i32;
            let h = (s * 1.36 + (z - 1.0) * s + 0.5 * s + (46.0 + self.s.dock_gap.clamp(0.0, 40.0)) * k) as i32;
            self.geo = Geo { mon, k, bottom, s, w: ((w + 63) / 64 * 64).min(mon.right - mon.left), h };
            if self.dib_size != (self.geo.w, self.geo.h) {
                if let Some((b, _, dc)) = self.dib.take() { let _ = DeleteDC(dc); let _ = DeleteObject(b); }
                let scr = GetDC(None);
                let dc = CreateCompatibleDC(scr);
                ReleaseDC(None, scr);
                let mut bits = std::ptr::null_mut();
                if let Ok(b) = CreateDIBSection(dc, &bitmap_info(self.geo.w, self.geo.h), DIB_RGB_COLORS, &mut bits, None, 0) {
                    SelectObject(dc, b);
                    self.dib = Some((b, bits as *mut u32, dc));
                    self.dib_size = (self.geo.w, self.geo.h);
                }
                self.dirty = true;
            }
        }
        self.reserve(self.s.dock_hide == "never");
    }
    /// Left edge of the resting dock inside the window.
    fn base_left(&self) -> f32 { (self.geo.w as f32 - base_width(&slots(&self.items, self.geo.s, false))) / 2.0 }
    fn bar_h(&self) -> f32 { self.geo.s * 1.32 }
    /// Resting dock on the screen.
    fn rect(&self) -> RECT {
        let g = &self.geo;
        let w = base_width(&slots(&self.items, g.s, false)) + g.s * 0.36;
        let cx = (g.mon.left + g.mon.right) as f32 / 2.0;
        RECT { left: (cx - w / 2.0) as i32, right: (cx + w / 2.0) as i32, top: (g.bottom as f32 - self.gap() - self.bar_h()) as i32, bottom: g.bottom }
    }
    /// "Always visible" keeps maximised windows above the dock, like the taskbar does.
    fn reserve(&mut self, on: bool) {
        let g = &self.geo;
        let rc = RECT { left: g.mon.left, right: g.mon.right, bottom: g.bottom, top: g.bottom - (self.bar_h() + self.gap() * 1.5) as i32 };
        if on && self.appbar == Some(rc) || !on && self.appbar.is_none() { return; }
        let mut d = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: self.hwnd, uCallbackMessage: WM_APP + 9, uEdge: ABE_BOTTOM, rc, ..Default::default() };
        unsafe {
            if !on { SHAppBarMessage(ABM_REMOVE, &mut d); self.appbar = None; return; }
            if self.appbar.is_none() { SHAppBarMessage(ABM_NEW, &mut d); }
            SHAppBarMessage(ABM_SETPOS, &mut d);
        }
        self.appbar = Some(rc);
    }

    // ================================================================ showing and hiding
    fn peek(&mut self) {
        self.peek_until = Some(Instant::now() + Duration::from_secs(15));
        self.revealed = false;
        self.hover = false;
        taskbar::peek();
    }
    fn check_cover(&mut self, now: Instant) {
        if self.peek_until.is_some_and(|t| now >= t) { self.peek_until = None; if self.s.dock_hide_taskbar { taskbar::hide(); } }
        let mut p = POINT::default();
        unsafe { let _ = GetCursorPos(&mut p); }
        let r = self.rect();
        self.folder_outside(p, &r);
        let (covered, full) = self.foreground(&r);
        // the bottom edge of the screen calls a hidden dock back
        let edge = p.y >= self.geo.mon.bottom - 2 && p.x >= r.left && p.x <= r.right && !full && self.peek_until.is_none();
        if edge { if now - *self.edge_at.get_or_insert(now) > Duration::from_millis(140) { self.revealed = true; } } else { self.edge_at = None; }
        let up = (self.geo.s * (self.zoom() - 1.0) * self.amount + 24.0 * self.geo.k) as i32;
        let over = p.x >= r.left - 30 && p.x <= r.right + 30 && p.y >= r.top - up && p.y <= self.geo.mon.bottom;
        if over || self.press.is_some() || self.panel.is_some() { self.away_at = None; }
        else if self.revealed && now - *self.away_at.get_or_insert(now) > Duration::from_millis(450) { self.revealed = false; self.away_at = None; }
        let wants_away = match self.s.dock_hide.as_str() { "always" => true, "never" => full, _ => covered || full };
        // ignore windows that only pass by
        let blocked = if wants_away { now - *self.blocked_at.get_or_insert(now) > Duration::from_millis(220) } else { self.blocked_at = None; false };
        let show = self.peek_until.is_none() && (!blocked || self.revealed || (self.panel.is_some() && !full) || (self.visible && over && !full && self.hover));
        if show != self.visible {
            self.visible = show;
            if show { unsafe { let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } } else { self.hover = false; }
            self.dirty = true;
        }
    }
    /// (the active window overlaps the dock, the active window is full screen)
    fn foreground(&self, dock: &RECT) -> (bool, bool) {
        const SHELL: [&str; 10] = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "rafLandIsland", "rafLandDock", "rafLandFolder", "XamlExplorerHostIslandWindow", "ForegroundStaging"];
        if test_offset().is_some() { return (false, false); }
        unsafe {
            let h = GetForegroundWindow();
            if h.is_invalid() || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || SHELL.contains(&apps::class_of(h).as_str()) { return (false, false); }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, 16).is_err() { return (false, false); }
            let m = &self.geo.mon;
            let framed = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
            let full = !framed && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
            (r.left < dock.right && r.right > dock.left && r.top < dock.bottom && r.bottom > dock.top, full)
        }
    }

    // ================================================================ mouse
    fn at(&self, x: i32) -> Option<usize> {
        hit(&slots(&self.items, self.geo.s, false), x as f32 - self.base_left()).filter(|&i| self.items[i].kind != Kind::Sep && !self.items[i].gone)
    }
    fn event(&mut self, e: Ev) {
        match e {
            Ev::Move(x, y) => {
                self.mouse = x as f32 - self.base_left();
                self.hover = self.visible;
                self.dirty = true;
                if let Some((px, py, i)) = self.press {
                    let far = (x - px).abs() + (y - py).abs() > (10.0 * self.geo.k) as i32;
                    if self.drag.is_none() && far && self.items.get(i).is_some_and(|i| matches!(i.kind, Kind::App | Kind::Folder)) { self.drag = Some((self.items[i].key.clone(), 0.0, 0.0)); }
                    self.drag_to(x, y);
                }
            }
            Ev::Leave => if self.press.is_none() { self.hover = false; self.dirty = true; },
            Ev::Down(x, y) => {
                self.fg = unsafe { GetForegroundWindow().0 as isize };
                self.press = self.at(x).map(|i| (x, y, i));
                self.dirty = true;
            }
            Ev::Up(x) => {
                let press = self.press.take();
                self.dirty = true;
                if let Some((key, _, up)) = self.drag.take() {
                    let merge = self.merge.take();
                    if up > self.geo.s * 1.3 { if !key.starts_with("folder:") { pins::take(&mut self.pins, &key); } } // pulled out of the dock
                    else if let Some((to, t)) = merge {
                        if t.elapsed() > MERGE { if let Some(p) = self.pin_for(&key) { pins::group(&mut self.pins, p, &to); } } else { self.move_pin(&key, &to); }
                    }
                    self.pins_changed();
                } else if let Some((_, _, i)) = press { if self.at(x) == Some(i) { self.click(i); } }
            }
            Ev::Middle(x) => if let Some(i) = self.at(x) { if self.items[i].kind == Kind::App { self.start(i); } },
            Ev::Right(x) => self.menu(x),
            Ev::Panel(e) => self.panel_event(e),
            Ev::DropOver(x) => { let d = Some(self.drop_place(x)); if d != self.drop { self.drop = d; self.dirty = true; } }
            Ev::DropLeave => { self.drop = None; self.dirty = true; }
            Ev::Dropped(v) => if let Some((mut at, into)) = self.drop.take() {
                self.dirty = true;
                for p in v {
                    if let Some(f) = &into { pins::group(&mut self.pins, p, f); continue; }
                    if let Some(i) = self.pins.iter().position(|q| q.key == p.key) { if i < at { at -= 1; } }
                    let p = pins::take(&mut self.pins, &p.key).unwrap_or(p);
                    at = at.min(self.pins.len());
                    self.pins.insert(at, p);
                    at += 1;
                }
                self.pins_changed();
            },
            Ev::Wheel(x, n) => if self.at(x).is_some_and(|i| self.items[i].kind == Kind::Status) {
                if let Some((v, m)) = self.sound.get() { if m { self.sound.toggle_mute(); } self.sound.set(v + n * 0.02); self.read_status(false); }
            },
            Ev::Flash(h) => if self.s.dock_bounce {
                if let Some(i) = self.items.iter_mut().find(|i| i.windows.contains(&h)) { i.bounce.get_or_insert((Instant::now(), 3.0)); }
            },
            Ev::Screen => { self.text.clear(); self.refresh(); self.dirty = true; }
            Ev::Look => { let dark = sys::is_dark_mode(); if dark != self.dark { self.dark = dark; self.dirty = true; } }
            _ => {}
        }
    }
    fn drag_to(&mut self, x: i32, y: i32) {
        let Some((key, ..)) = self.drag.clone() else { return };
        let up = (self.rect().top - (self.geo.bottom - self.geo.h + y)) as f32 + self.geo.s * 0.6;
        self.drag = Some((key.clone(), x as f32, up.max(0.0)));
        let target = if up < self.geo.s { self.at(x).filter(|&i| self.items[i].pin.is_some()) } else { None };
        let Some((i, over)) = target.map(|i| (i, self.items[i].key.clone())).filter(|t| t.1 != key) else { self.merge = None; return };
        let find = |k: &str| self.pins.iter().position(|p| p.key == k);
        let (from, f) = (find(&key), self.across(x, i));
        // the middle of an icon means "put it in there", the far side means "swap places"
        if !key.starts_with("folder:") && (0.24..0.76).contains(&f) {
            if self.merge.as_ref().map(|m| &m.0) != Some(&over) { self.merge = Some((over, Instant::now())); }
            return;
        }
        self.merge = None;
        if match from { Some(a) if Some(a) < find(&over) => f >= 0.5, Some(_) => f < 0.5, None => true } { self.move_pin(&key, &over); self.refresh(); }
    }
    /// Where in slot `i` the cursor is, 0..1.
    fn across(&self, x: i32, i: usize) -> f32 {
        let sl = slots(&self.items, self.geo.s, false);
        (x as f32 - self.base_left() - sl[..i].iter().map(|s| s.w).sum::<f32>()) / sl[i].w.max(1.0)
    }
    /// The pin of an app in the dock, or a new one for an app that is only running.
    fn pin_for(&self, key: &str) -> Option<Pin> {
        pins::all(&self.pins).find(|p| p.key == key).cloned()
            .or_else(|| self.items.iter().find(|i| i.key == key && i.kind == Kind::App).map(|i| Pin { key: key.into(), name: i.name.clone(), path: i.path.clone(), ..Default::default() }))
    }
    /// Moves an app to the place of another one, pinning it if needed.
    fn move_pin(&mut self, key: &str, to: &str) {
        let (Some(p), Some(b)) = (self.pin_for(key), self.pins.iter().position(|p| p.key == to)) else { return };
        pins::take(&mut self.pins, key);
        self.pins.insert(b.min(self.pins.len()), p);
    }
    /// Where something dropped at `x` would go.
    fn drop_place(&self, x: i32) -> (usize, Option<String>) {
        let sl = slots(&self.items, self.geo.s, false);
        let (mut left, mut n) = (self.base_left(), 0);
        for (i, s) in self.items.iter().zip(&sl) {
            if i.pin.is_some() && !i.gone {
                let f = (x as f32 - left) / s.w.max(1.0);
                if i.kind == Kind::Folder && (0.2..0.8).contains(&f) { return (n, Some(i.key.clone())); }
                if f > 0.5 { n += 1; }
            }
            left += s.w;
        }
        (n, None)
    }
    fn windows_of(&self, key: &str) -> Vec<isize> { self.open.get(key).cloned().unwrap_or_default() }
    fn start(&mut self, i: usize) {
        let it = &mut self.items[i];
        let args = it.pin.as_ref().map(|p| p.args.clone()).unwrap_or_default();
        if self.s.dock_bounce { it.bounce = Some((Instant::now(), if it.windows.is_empty() { 14.0 } else { 1.0 })); }
        apps::launch(&it.key, &it.path, &args);
    }
    fn click(&mut self, i: usize) {
        match self.items[i].kind {
            Kind::Start => sys::press(&[VK_LWIN]),
            Kind::Trash => sys::shell_open("shell:RecycleBinFolder"),
            // Windows' own panels, they open next to the dock
            Kind::Status => sys::press(&[VK_LWIN, VK_A]),
            Kind::Clock => sys::press(&[VK_LWIN, VK_N]),
            Kind::Tray => taskbar::open_tray_icons(),
            Kind::App => { let (k, w) = (self.items[i].key.clone(), self.items[i].windows.clone()); self.go(&k, &w); }
            Kind::Folder => { let k = self.items[i].key.clone(); self.toggle_folder(&k); }
            Kind::Sep => {}
        }
        if self.items[i].kind != Kind::Folder { self.close_folder(); }
    }
    /// Brings an app to the front, cycles its windows, minimises it, or starts it.
    fn go(&mut self, key: &str, w: &[isize]) {
        if w.is_empty() { return self.launch(key); }
        let min = |h: isize| unsafe { IsIconic(HWND(h as _)).as_bool() };
        if w.contains(&self.fg) && !min(self.fg) {
            if w.len() > 1 { activate(w[w.len() - 1]); } // next window of the same app
            else if self.s.dock_click_min { unsafe { let _ = ShowWindowAsync(HWND(w[0] as _), SW_MINIMIZE); } }
        } else { activate(w.iter().copied().find(|h| !min(*h)).unwrap_or(w[0])); }
    }
    fn launch(&mut self, key: &str) {
        if let Some(i) = self.items.iter().position(|i| i.key == key) { return self.start(i); }
        if let Some(p) = pins::all(&self.pins).find(|p| p.key == key) { apps::launch(&p.key, &p.path, &p.args); }
    }
    /// Shows a menu and returns the chosen id. Entries with id 0 are lines; `sub` hangs below the entry with id SUB.
    fn popup(&self, at: (i32, i32), list: &[(u32, String)], sub: &[(u32, String)]) -> u32 {
        unsafe {
            let Ok(m) = CreatePopupMenu() else { return 0 };
            let fill = |m: HMENU, l: &[(u32, String)]| for (id, t) in l {
                let t = crate::platform::wide(&t.replace('&', "&&"));
                let _ = match *id {
                    0 => AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null()),
                    SUB => { let s = CreatePopupMenu().unwrap_or_default(); for (id, t) in sub { let t = crate::platform::wide(&t.replace('&', "&&")); let _ = AppendMenuW(s, MF_STRING, *id as usize, PCWSTR(t.as_ptr())); } AppendMenuW(m, MF_POPUP, s.0 as usize, PCWSTR(t.as_ptr())) }
                    id => AppendMenuW(m, MF_STRING, id as usize, PCWSTR(t.as_ptr())),
                };
            };
            fill(m, list);
            let _ = SetForegroundWindow(self.hwnd);
            let c = TrackPopupMenu(m, TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_CENTERALIGN, at.0, at.1, 0, self.hwnd, None);
            let _ = DestroyMenu(m);
            c.0 as u32
        }
    }
    fn menu(&mut self, x: i32) {
        let at = (self.geo.mon.left + (self.geo.mon.right - self.geo.mon.left - self.geo.w) / 2 + x, self.rect().top - (6.0 * self.geo.k) as i32);
        let hit = self.at(x).map(|i| (self.items[i].kind, self.items[i].key.clone()));
        match hit {
            Some((Kind::Start, _)) => sys::press(&[VK_LWIN, VK_X]), // same menu as right-clicking Start
            Some((Kind::App, key)) => self.app_menu(&key, at, None),
            Some((Kind::Folder, key)) => self.folder_menu(&key, at),
            other => {
                let mut list: Vec<(u32, String)> = vec![];
                match other.map(|o| o.0) {
                    Some(Kind::Trash) => { list.push((4, "Buka".into())); if self.trash_full { list.push((5, "Kosongkan Recycle Bin…".into())); } }
                    Some(Kind::Status) => for (id, t) in [(20, "Pengaturan Wi-Fi"), (21, "Pengaturan Bluetooth"), (22, "Pengaturan suara"), (23, "Pengaturan baterai"), (24, "Pengaturan layar")] { list.push((id, t.into())); },
                    Some(Kind::Clock) => for (id, t) in [(25, "Atur tanggal dan waktu"), (26, "Pengaturan notifikasi")] { list.push((id, t.into())); },
                    _ => {}
                }
                if !list.is_empty() { list.push((0, String::new())); }
                self.common(&mut list);
                let c = self.popup(at, &list, &[]);
                self.command(c);
            }
        }
        self.hover = false;
        self.dirty = true;
    }
    /// Entries every dock menu ends with.
    fn common(&self, list: &mut Vec<(u32, String)>) {
        for (id, t) in [(12, "Tambah aplikasi ke dock…"), (0, ""), (9, "Task Manager"), (10, "Tampilkan desktop"), (11, "Pengaturan Windows"), (0, "")] { list.push((id, t.into())); }
        if self.s.dock_hide_taskbar { list.push((6, "Tampilkan taskbar 15 detik".into())); }
        list.push((7, "Pengaturan dock".into()));
        list.push((8, "Matikan dock".into()));
    }
    fn command(&mut self, c: u32) {
        match c {
            4 => sys::shell_open("shell:RecycleBinFolder"),
            5 => { unsafe { let _ = SHEmptyRecycleBinW(None, PCWSTR::null(), 0); } self.check_files(); } // Windows asks first
            6 => self.peek(),
            7 => crate::island_app::open_settings("dock"),
            8 => { let mut s = crate::settings::load_settings(); s.dock_on = false; crate::settings::save_settings(&s); } // the island notices the change
            9 => sys::shell_open("taskmgr.exe"),
            10 => sys::press(&[VK_LWIN, VK_D]),
            11 => sys::shell_open("ms-settings:"),
            12 => crate::island_app::open_settings("aplikasi"),
            20..=26 => sys::shell_open(["ms-settings:network-wifi", "ms-settings:bluetooth", "ms-settings:sound", "ms-settings:batterysaver", "ms-settings:display", "ms-settings:dateandtime", "ms-settings:notifications"][c as usize - 20]),
            _ => {}
        }
    }
    /// Menu of an app; `inside` when it sits in a folder.
    fn app_menu(&mut self, key: &str, at: (i32, i32), inside: Option<&Pin>) {
        let win: Vec<isize> = self.windows_of(key).into_iter().take(12).collect();
        let mut list: Vec<(u32, String)> = win.iter().enumerate().map(|(n, h)| (100 + n as u32, apps::title_of(HWND(*h as _)).chars().take(60).collect())).collect();
        if !win.is_empty() { list.push((0, String::new())); }
        list.push((1, if win.is_empty() { "Buka" } else { "Jendela baru" }.into()));
        let pinned = pins::contains(&self.pins, key);
        list.push((2, if pinned { "Lepas dari dock" } else { "Simpan di dock" }.into()));
        if inside.is_some() { list.push((13, "Keluarkan dari folder".into())); } else { list.push((SUB, "Masukkan ke folder".into())); }
        if !win.is_empty() { list.push((3, if win.len() > 1 { "Tutup semua jendela" } else { "Tutup" }.into())); }
        let folders: Vec<(String, String)> = self.pins.iter().filter(|p| p.is_folder()).map(|p| (p.key.clone(), p.name.clone())).take(20).collect();
        let mut sub: Vec<(u32, String)> = folders.iter().enumerate().map(|(n, f)| (300 + n as u32, f.1.clone())).collect();
        sub.push((299, "Folder baru".into()));
        if inside.is_none() { list.push((0, String::new())); self.common(&mut list); }
        match self.popup(at, &list, &sub) {
            1 => self.launch(key),
            2 => {
                if pinned { pins::take(&mut self.pins, key); } else if let Some(p) = self.pin_for(key) { self.pins.push(p); }
                self.pins_changed();
            }
            3 => for h in win { unsafe { let _ = PostMessageW(HWND(h as _), WM_CLOSE, WPARAM(0), LPARAM(0)); } },
            13 => self.move_out(key),
            299 => if let Some(p) = self.pin_for(key) { pins::folder_with(&mut self.pins, p); self.pins_changed(); },
            c @ 300..=320 => if let (Some(p), Some(f)) = (self.pin_for(key), folders.get(c as usize - 300)) { pins::group(&mut self.pins, p, &f.0); self.pins_changed(); },
            c @ 100..=112 => if let Some(h) = win.get(c as usize - 100) { activate(*h); },
            c => self.command(c),
        }
        self.dirty = true;
    }
    fn folder_menu(&mut self, key: &str, at: (i32, i32)) {
        let mut list: Vec<(u32, String)> = vec![(1, "Buka folder".into()), (2, "Ganti nama…".into()), (3, "Bongkar folder".into()), (0, String::new())];
        self.common(&mut list);
        match self.popup(at, &list, &[]) {
            c @ (1 | 2) => {
                if self.panel.as_ref().is_none_or(|p| p.key != key) { self.toggle_folder(key); }
                if c == 2 { self.begin_rename(); }
            }
            3 => { pins::ungroup(&mut self.pins, key); self.pins_changed(); }
            c => self.command(c),
        }
        self.dirty = true;
    }

    // ================================================================ animation
    fn tick(&mut self, now: Instant, dt: f32) -> bool {
        let mut m = near(&mut self.amount, if self.hover { 1.0 } else { 0.0 }, 18.0, dt);
        m |= near(&mut self.slide, if self.visible { 0.0 } else { 1.0 }, 13.0, dt);
        for i in &mut self.items {
            m |= near(&mut i.grow, if i.gone { 0.0 } else { 1.0 }, 14.0, dt);
            if let Some((t, n)) = i.bounce { if (now - t).as_secs_f32() > n * BOUNCE { i.bounce = None; } m = true; }
        }
        let n = self.items.len();
        if self.merge.is_some() { m = true; } // the folder hint appears after a moment
        self.items.retain(|i| !(i.gone && i.grow == 0.0));
        if self.items.len() != n { self.place(); self.dirty = true; }
        m
    }

    // ================================================================ drawing
    fn draw(&mut self, now: Instant) {
        let Some((_, bits, dc)) = self.dib else { return };
        let (w, h) = (self.geo.w, self.geo.h);
        let mut c = Canvas { px: unsafe { std::slice::from_raw_parts_mut(bits, (w * h) as usize) }, w, h };
        c.px.fill(0);
        if self.slide < 1.0 { self.paint(&mut c, now); }
        unsafe {
            let g = &self.geo;
            let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let at = POINT { x: g.mon.left + (g.mon.right - g.mon.left - w) / 2, y: g.bottom - h };
            let _ = UpdateLayeredWindow(self.hwnd, None, Some(&at), Some(&SIZE { cx: w, cy: h }), dc, Some(&POINT::default()), COLORREF(0), Some(&b), ULW_ALPHA);
            let show = self.slide < 1.0;
            if show != IsWindowVisible(self.hwnd).as_bool() { let _ = ShowWindow(self.hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE }); }
        }
        dump(&c, "rafland-dock");
    }

    fn is_dark(&self) -> bool { match self.s.dock_tone.as_str() { "light" => false, "dark" => true, _ => self.dark } }
    fn paint(&mut self, c: &mut Canvas, now: Instant) {
        let (k, s, gap, bar) = (self.geo.k, self.geo.s, self.gap(), self.bar_h());
        let sl = slots(&self.items, s, false);
        let l = layout(&sl, self.mouse, self.amount, self.zoom(), s * 2.9);
        let left = self.base_left() + l.left;
        let bot = c.h as f32 - gap + self.slide * (bar + gap + 14.0 * k);
        let pad = s * 0.18;
        let dark = self.is_dark();
        self.glass(c, left - pad, bot - bar, left + l.width + pad, bot, dark);
        let ink = if dark { 0xFFFFFF } else { 0x1B1D24 };
        let hover = if self.hover && self.press.is_none() { hit(&sl, self.mouse) } else { None };
        let mut floating = None;
        for (n, (it, p)) in self.items.iter().zip(&l.items).enumerate() {
            let cx = self.base_left() + p.x + p.w / 2.0;
            if it.kind == Kind::Sep { c.round(cx - 0.6 * k, bot - bar * 0.80, cx + 0.6 * k, bot - bar * 0.20, 0.6 * k, ink, 0.28 * it.grow); continue; }
            if let Some((dk, dx, up)) = &self.drag { if *dk == it.key { floating = Some((n, *dx, *up)); continue; } }
            if matches!(it.kind, Kind::Tray | Kind::Status | Kind::Clock) {
                let half = p.w / 2.0 - 1.5 * k;
                let lit = if hover == Some(n) { 0.12 } else { 0.0 } + if self.press.is_some_and(|x| x.2 == n) { 0.08 } else { 0.0 };
                if lit > 0.0 { c.round(cx - half, bot - bar * 0.86, cx + half, bot - bar * 0.14, s * 0.18, ink, lit); }
                draw_status(c, &mut self.text, &self.status, it.kind, cx, bot - bar / 2.0, s, ink, it.grow);
            }
            let size = s * p.scale * it.grow.max(0.02);
            if self.merge.as_ref().is_some_and(|m| m.0 == it.key && m.1.elapsed() > MERGE) || self.drop.as_ref().is_some_and(|d| d.1.as_ref() == Some(&it.key)) {
                let (g, y) = (size * 0.10, bot - pad * 1.05 - size);
                c.round(cx - size / 2.0 - g, y - g, cx + size / 2.0 + g, y + size + g, size * 0.30, ink, 0.32);
            }
            let jump = it.bounce.map(|(t, _)| ((now - t).as_secs_f32() / BOUNCE * std::f32::consts::PI).sin().abs() * s * 0.42).unwrap_or(0.0);
            let (ix, iy) = (cx - size / 2.0, bot - pad * 1.05 - size - jump);
            let shade = if self.press.is_some_and(|x| x.2 == n) { 0.62 } else { 1.0 };
            if !matches!(it.kind, Kind::Tray | Kind::Status | Kind::Clock) { c.icon(it.icon.as_ref(), ix, iy, size, shade, it.grow); }
            if self.s.dock_dots && !it.windows.is_empty() { let (r, y) = (2.1 * k, bot - pad * 0.46); c.round(cx - r, y - r, cx + r, y + r, r, ink, 0.8); }
            if self.s.dock_badges && it.badge > 0 {
                let t = if it.badge > 99 { "99+".to_string() } else { it.badge.to_string() };
                let r = size * 0.19;
                let b = text(&mut self.text, &t, (r * 1.25) as u32, false);
                let (bx, by) = (ix + size - r * 0.9, iy + r * 0.9);
                let half = r.max(b.w as f32 / 2.0 + r * 0.45);
                c.round(bx - half, by - r, bx + half, by + r, r, 0xFF3B30, 1.0);
                c.text(b, bx - b.w as f32 / 2.0, by - b.h as f32 / 2.0, 0xFFFFFF);
            }
            if hover == Some(n) && self.panel.is_none() && self.s.dock_labels && !it.name.is_empty() && self.slide < 0.2 {
                let (fill, pen) = if dark { (0x24262E, 0xFFFFFF) } else { (0xF6F7F9, 0x1B1D24) };
                let b = text(&mut self.text, &it.name, (13.0 * k) as u32, false);
                let (bw, bh) = (b.w as f32 / 2.0 + 11.0 * k, b.h as f32 + 9.0 * k);
                let x = cx.clamp(bw + 4.0, (c.w as f32 - bw - 4.0).max(bw + 4.0));
                let y = iy - 9.0 * k;
                c.round(x - bw, y - bh, x + bw, y, 7.0 * k, fill, 0.96);
                c.text(b, x - b.w as f32 / 2.0, y - bh / 2.0 - b.h as f32 / 2.0, pen);
            }
        }
        if let Some((at, None)) = &self.drop {
            let pinned: Vec<_> = self.items.iter().zip(&l.items).filter(|(i, _)| i.pin.is_some() && !i.gone).map(|(_, p)| p).collect();
            let x = match pinned.get(*at) { Some(p) => p.x, None => pinned.last().map(|p| p.x + p.w).unwrap_or(l.left + s) } + self.base_left();
            c.round(x - 1.6 * k, bot - bar * 0.84, x + 1.6 * k, bot - bar * 0.16, 1.6 * k, 0x38BDF8, 1.0);
        }
        if let Some((n, x, up)) = floating {
            let a = if up > s * 1.3 && self.items[n].pin.is_some() && self.items[n].kind != Kind::Folder { 0.5 } else { 1.0 }; // will be removed when dropped here
            c.icon(self.items[n].icon.as_ref(), x - s * 0.6, (bot - pad - s * 1.2 - up).max(0.0), s * 1.2, 1.0, a);
        }
    }

    /// Frosted bar: the blurred wallpaper behind this exact spot, tinted, with a bright rim and a soft shadow.
    fn glass(&mut self, c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, dark: bool) {
        self.prepare_glass(c.w, c.h, dark);
        let Some(f) = &self.frost else { return };
        let r = (y1 - y0) * 0.31;
        let soft = 11.0 * self.geo.k;
        let alpha = self.glass_alpha();
        let shine = if dark { 0.22 } else { 0.55 };
        let (cx, cy, hx, hy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
        for y in ((y0 - soft) as i32).max(f.y0)..((y1 + soft) as i32 + 1).min(c.h) {
            let qy = (y as f32 + 0.5 - cy).abs() - hy;
            let row = ((y - f.y0) * c.w) as usize;
            for x in ((x0 - soft) as i32).max(0)..((x1 + soft) as i32 + 1).min(c.w) {
                let qx = (x as f32 + 0.5 - cx).abs() - hx;
                let d = if qx <= 0.0 || qy <= 0.0 { qx.max(qy) - r } else { qx.hypot(qy) - r };
                if d >= soft { continue; }
                let p = f.px[row + x as usize];
                c.px[(y * c.w + x) as usize] = if d < -2.0 { p } else {
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    let shadow = 0.20 * (1.0 - d.max(0.0) / soft).powi(2) * (1.0 - cov);
                    let rim = (1.0 - (d + 1.0).abs()).max(0.0) * shine;
                    let q = apps::un(p);
                    let v = |j: usize| (q[j] + (alpha - q[j]) * rim) * cov;
                    pack([shadow + alpha * cov, v(1), v(2), v(3)])
                };
            }
        }
    }
    fn glass_alpha(&self) -> f32 { if self.wall.is_some() { 0.97 } else { 0.82 } }
    /// Tinted, blurred wallpaper at a place on the screen.
    fn backdrop(&self, x: i32, y: i32, dark: bool) -> [f32; 3] {
        let m = &self.geo.mon;
        let clear = self.s.dock_clear.clamp(0.0, 1.0);
        let (tint, mix) = if dark { ([0.07, 0.08, 0.11], 0.86 - 0.50 * clear) } else { ([1.0, 1.0, 1.0], 0.80 - 0.50 * clear) };
        let b = self.wall.as_ref().map(|w| {
            let (mw, mh) = ((m.right - m.left) as f32, (m.bottom - m.top) as f32);
            let z = (mw / w.w as f32).max(mh / w.h as f32);
            w.at((x as f32 - (mw - w.w as f32 * z) / 2.0) / z, (y as f32 - (mh - w.h as f32 * z) / 2.0) / z)
        }).unwrap_or(tint);
        std::array::from_fn(|j| b[j] * (1.0 - mix) + tint[j] * mix)
    }
    fn prepare_glass(&mut self, w: i32, h: i32, dark: bool) {
        let g = &self.geo;
        let key = (w, h, g.s as i32, self.s.dock_clear.to_bits(), dark);
        if self.frost.as_ref().is_some_and(|f| f.key == key) { return; }
        let (bar, gap) = (self.bar_h(), self.gap());
        let top = h as f32 - gap - bar;
        let y0 = (top - 13.0 * g.k).max(0.0) as i32;
        let (sx, sy) = ((g.mon.right - g.mon.left - w) / 2, g.bottom - g.mon.top - h);
        let alpha = self.glass_alpha();
        let mut px = Vec::with_capacity(((h - y0) * w) as usize);
        for y in y0..h {
            let lift = (1.0 - ((y as f32 - top) / bar).clamp(0.0, 1.0)) * if dark { 0.05 } else { 0.10 };
            for x in 0..w {
                let b = self.backdrop(x + sx, y + sy, dark);
                let v = |j: usize| (b[j] + (1.0 - b[j]) * lift) * alpha;
                px.push(pack([alpha, v(0), v(1), v(2)]));
            }
        }
        self.frost = Some(Glass { key, y0, px });
    }
}

/// Debug builds only: runs the dock this many pixels higher, next to an installed rafLand.
#[cfg(debug_assertions)]
fn test_offset() -> Option<i32> { std::env::var("RAFLAND_DOCK_TEST").ok()?.parse().ok() }
#[cfg(not(debug_assertions))]
fn test_offset() -> Option<i32> { None }
/// How long an app has to be held over another one to make a folder.
const MERGE: Duration = Duration::from_millis(280);
/// Menu entry that opens the submenu.
const SUB: u32 = 900;
/// Debug: saves the current frame to %TEMP%\<name>.png when <name>.req exists there.
fn dump(c: &Canvas, name: &str) {
    let req = std::env::temp_dir().join(format!("{name}.req"));
    if !req.exists() { return; }
    let _ = std::fs::remove_file(&req);
    let rgba: Vec<u8> = c.px.iter().flat_map(|p| {
        let i = 255 - (p >> 24);
        [(p >> 16 & 255) + 110 * i / 255, (p >> 8 & 255) + 120 * i / 255, (p & 255) + 150 * i / 255, 255].map(|v| v.min(255) as u8)
    }).collect();
    let _ = image::save_buffer(std::env::temp_dir().join(format!("{name}.png")), &rgba, c.w as u32, c.h as u32, image::ExtendedColorType::Rgba8);
}
/// Seconds per hop.
const BOUNCE: f32 = 0.56;
/// Widths of all slots for icon size `s`; `full` ignores the grow-in animation.
fn slots(items: &[Item], s: f32, full: bool) -> Vec<Slot> {
    items.iter().map(|i| {
        let g = if full { 1.0 } else { i.grow };
        let (w, zoom) = match i.kind { Kind::Sep => (0.34, false), Kind::Tray => (0.50, false), Kind::Status => (2.20, false), Kind::Clock => (1.72, false), _ => (1.10, true) };
        Slot { w: s * w * g, zoom }
    }).collect()
}
fn activate(h: isize) {
    let h = HWND(h as _);
    unsafe {
        if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
        let _ = SetForegroundWindow(h);
    }
}
fn bitmap_info(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() }
}

impl Wall {
    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let x = x.clamp(0.0, self.w as f32 - 1.01);
        let y = (y - self.y0 as f32).clamp(0.0, (self.h - self.y0) as f32 - 1.01);
        let (ix, iy, fx, fy) = (x as usize, y as usize, x.fract(), y.fract());
        let p = |a: usize, b: usize| self.px[(iy + b) * self.w + ix + a];
        let q = [p(0, 0), p(1, 0), p(0, 1), p(1, 1)];
        std::array::from_fn(|j| {
            let v = |n: usize| (q[n] >> (16 - 8 * j) & 255) as f32 / 255.0;
            (v(0) * (1.0 - fx) + v(1) * fx) * (1.0 - fy) + (v(2) * (1.0 - fx) + v(3) * fx) * fy
        })
    }
}

fn pack(o: [f32; 4]) -> u32 { o.iter().fold(0, |p, v| p << 8 | (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32) }
struct Canvas<'a> { px: &'a mut [u32], w: i32, h: i32 }
impl Canvas<'_> {
    /// Premultiplied source over destination.
    fn over(&mut self, x: i32, y: i32, s: [f32; 4]) {
        let p = &mut self.px[(y * self.w + x) as usize];
        let d = apps::un(*p);
        *p = pack(std::array::from_fn(|i| s[i] + d[i] * (1.0 - s[0])));
    }
    #[allow(clippy::too_many_arguments)]
    fn round(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, rgb: u32, alpha: f32) {
        let (cx, cy, hx, hy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
        let c = apps::un(rgb);
        for y in (y0 as i32 - 1).max(0)..(y1 as i32 + 2).min(self.h) {
            for x in (x0 as i32 - 1).max(0)..(x1 as i32 + 2).min(self.w) {
                let (qx, qy) = ((x as f32 + 0.5 - cx).abs() - hx, (y as f32 + 0.5 - cy).abs() - hy);
                let a = (0.5 - (qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r)).clamp(0.0, 1.0) * alpha;
                if a > 0.0 { self.over(x, y, [a, c[1] * a, c[2] * a, c[3] * a]); }
            }
        }
    }
    fn icon(&mut self, icon: Option<&Icon>, x: f32, y: f32, size: f32, shade: f32, alpha: f32) {
        let Some(i) = icon else { return self.round(x + size * 0.05, y + size * 0.05, x + size * 0.95, y + size * 0.95, size * 0.21, 0x9AA3B2, 0.35 * alpha) };
        let (src, n) = if size <= 76.0 { (&i.small, apps::ICON / 2) } else { (&i.big, apps::ICON) };
        let k = n as f32 / size;
        for py in (y as i32).max(0)..((y + size) as i32 + 1).min(self.h) {
            for px in (x as i32).max(0)..((x + size) as i32 + 1).min(self.w) {
                let p = apps::sample(src, n, (px as f32 + 0.5 - x) * k, (py as f32 + 0.5 - y) * k);
                if p[0] > 0.0 { self.over(px, py, [p[0] * alpha, p[1] * alpha * shade, p[2] * alpha * shade, p[3] * alpha * shade]); }
            }
        }
    }
    fn text(&mut self, t: &TextBmp, x: f32, y: f32, rgb: u32) {
        let c = apps::un(rgb);
        let (x, y) = (x.round() as i32, y.round() as i32);
        for j in 0..t.h as i32 {
            for i in 0..t.w as i32 {
                let a = t.a[(j * t.w as i32 + i) as usize] as f32 / 255.0;
                if a > 0.0 && x + i >= 0 && x + i < self.w && y + j >= 0 && y + j < self.h { self.over(x + i, y + j, [a, c[1] * a, c[2] * a, c[3] * a]); }
            }
        }
    }
}

/// Right end of the dock: tray arrow, network + sound + battery, clock.
#[allow(clippy::too_many_arguments)]
fn draw_status(c: &mut Canvas, cache: &mut HashMap<(String, u32), TextBmp>, st: &Status, kind: Kind, cx: f32, cy: f32, s: f32, ink: u32, grow: f32) {
    if grow < 0.9 { return; }
    let (glyph, font) = ((s * 0.30) as u32, (s * 0.24) as u32);
    let mut put = |c: &mut Canvas, t: &str, px: u32, icon: bool, x: f32, y: f32| { let b = text(cache, t, px, icon); c.text(b, x - b.w as f32 / 2.0, y - b.h as f32 / 2.0, ink); };
    match kind {
        Kind::Tray => put(c, "\u{E70E}", (s * 0.22) as u32, true, cx, cy),
        Kind::Clock => {
            put(c, &st.time, font, false, cx, cy - s * 0.155);
            put(c, &st.date, font, false, cx, cy + s * 0.155);
        }
        _ => {
            let net = match st.network { 0 => "\u{E871}", 1 => "\u{E701}", _ => "\u{E839}" };
            let vol = if st.muted { "\u{E74F}" } else { match st.volume { 0 => "\u{E992}", 1..=33 => "\u{E993}", 34..=66 => "\u{E994}", _ => "\u{E995}" } };
            put(c, net, glyph, true, cx - s * 0.84, cy);
            put(c, vol, glyph, true, cx - s * 0.40, cy);
            let Some((pct, plugged)) = st.battery else { return };
            let (x, w, h, l) = (cx - s * 0.07, s * 0.36, s * 0.19, (s * 0.022).max(1.0));
            let fill = if plugged { 0x34C759 } else if pct <= 20 { 0xFF3B30 } else { ink };
            // outline drawn as four thin bars, then the level inside
            for (a, b, d, e) in [(x, -h / 2.0, x + w, -h / 2.0 + l), (x, h / 2.0 - l, x + w, h / 2.0), (x, -h / 2.0, x + l, h / 2.0), (x + w - l, -h / 2.0, x + w, h / 2.0)] { c.round(a, cy + b, d, cy + e, l * 0.4, ink, 0.75); }
            c.round(x + w + l * 0.6, cy - h * 0.2, x + w + l * 2.2, cy + h * 0.2, l * 0.5, ink, 0.75);
            let inner = (w - 4.0 * l) * pct as f32 / 100.0;
            if inner > 0.5 { c.round(x + 2.0 * l, cy - h / 2.0 + 2.0 * l, x + 2.0 * l + inner, cy + h / 2.0 - 2.0 * l, l * 0.4, fill, 1.0); }
            let b = text(cache, &format!("{pct}%"), font, false);
            c.text(b, cx + s * 0.38, cy - b.h as f32 / 2.0, ink);
        }
    }
}

/// Text as a coverage mask, drawn once by GDI and then reused. `icon` uses Windows' symbol font.
fn text<'a>(cache: &'a mut HashMap<(String, u32), TextBmp>, t: &str, px: u32, icon: bool) -> &'a TextBmp {
    if cache.len() > 200 { cache.clear(); }
    cache.entry((t.to_string(), px)).or_insert_with(|| unsafe {
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(-(px as i32), 0, 0, 0, if icon { 400 } else { 600 }, 0, 0, 0, DEFAULT_CHARSET.0 as u32, OUT_DEFAULT_PRECIS.0 as u32, CLIP_DEFAULT_PRECIS.0 as u32, ANTIALIASED_QUALITY.0 as u32, 0, if icon { w!("Segoe MDL2 Assets") } else { w!("Segoe UI") });
        let old_font = SelectObject(dc, font);
        let wide: Vec<u16> = t.chars().take(48).collect::<String>().encode_utf16().collect();
        let mut s = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &wide, &mut s);
        let (w, h) = (s.cx.max(1), s.cy.max(1));
        let mut bits = std::ptr::null_mut();
        let mut a = vec![0u8; (w * h) as usize];
        if let Ok(b) = CreateDIBSection(dc, &bitmap_info(w, h), DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, b);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0xFFFFFF));
            let _ = TextOutW(dc, 0, 0, &wide);
            let _ = GdiFlush();
            let src = std::slice::from_raw_parts(bits as *const u32, a.len());
            for (o, p) in a.iter_mut().zip(src) { *o = (p >> 8 & 255) as u8; }
            SelectObject(dc, old);
            let _ = DeleteObject(b);
        }
        SelectObject(dc, old_font);
        let _ = DeleteObject(font);
        let _ = DeleteDC(dc);
        TextBmp { w: w as usize, h: h as usize, a }
    })
}
