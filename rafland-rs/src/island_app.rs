//! The island process: wires the Slint UI to system services, timers and the AI bridge.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slint::{Color, ComponentHandle, ModelRc, Timer, TimerMode, VecModel};

use crate::ai::{self, Event, Request};
use crate::platform::{self, IslandWindow};
use crate::settings::{self, Settings, UserData};
use crate::sys::{self, Media};
use crate::*;

const MONTHS: [&str; 12] = ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];
const DAYS: [&str; 7] = ["Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"];
const DS: [&str; 7] = ["Min", "Sen", "Sel", "Rab", "Kam", "Jum", "Sab"];
const HOLIDAYS: [(i32, i32, &str); 5] = [(1, 1, "Tahun Baru Masehi"), (5, 1, "Hari Buruh"), (6, 1, "Hari Lahir Pancasila"), (8, 17, "Hari Kemerdekaan RI"), (12, 25, "Natal")];
const PR_NAMES: [&str; 5] = ["Subuh", "Dzuhur", "Ashar", "Maghrib", "Isya"];

struct Skin { key: &'static str, name: &'static str, t1: u32, t2: u32, sheen: f32, glow: u32, wall: f32, sw1: u32, sw2: u32, adaptive: bool }
const SKINS: [Skin; 8] = [
    Skin { key: "klasik", name: "Klasik", t1: 0x0C0D10EB, t2: 0x0C0D10EB, sheen: 0.35, glow: 0, wall: 0.0, sw1: 0x0C0D10FF, sw2: 0x1F2937FF, adaptive: false },
    Skin { key: "aurora", name: "Aurora", t1: 0x182E5C99, t2: 0x0A162CA8, sheen: 0.8, glow: 0x60A5FA80, wall: 1.0, sw1: 0x1E3A8AFF, sw2: 0x0E7490FF, adaptive: true },
    Skin { key: "kaca", name: "Kaca", t1: 0x0E101685, t2: 0x0E10166B, sheen: 1.0, glow: 0, wall: 1.0, sw1: 0xE2E8F0FF, sw2: 0x94A3B8FF, adaptive: false },
    Skin { key: "matcha", name: "Matcha", t1: 0x284030B8, t2: 0x1E3324C0, sheen: 0.7, glow: 0, wall: 1.0, sw1: 0x5F8A5CFF, sw2: 0x3F6B4AFF, adaptive: false },
    Skin { key: "senja", name: "Senja", t1: 0x5B21B6A8, t2: 0xEA580C94, sheen: 0.7, glow: 0, wall: 1.0, sw1: 0x7C3AEDFF, sw2: 0xF97316FF, adaptive: false },
    Skin { key: "neon", name: "Neon", t1: 0x08080CE0, t2: 0x08080CE0, sheen: 0.4, glow: 0xE879F9D0, wall: 0.4, sw1: 0xE879F9FF, sw2: 0x22D3EEFF, adaptive: true },
    Skin { key: "sakura", name: "Sakura", t1: 0x78284E9E, t2: 0x5A1E3CA8, sheen: 0.8, glow: 0, wall: 1.0, sw1: 0xF9A8D4FF, sw2: 0xBE185DFF, adaptive: false },
    Skin { key: "laut", name: "Laut", t1: 0x082F5CB3, t2: 0x06223FC0, sheen: 0.7, glow: 0, wall: 1.0, sw1: 0x0C4A6EFF, sw2: 0x082F49FF, adaptive: false },
];
fn rgba(c: u32) -> Color { Color::from_argb_u8((c & 255) as u8, (c >> 24) as u8, (c >> 16 & 255) as u8, (c >> 8 & 255) as u8) }
fn hex(s: &str) -> Color { u32::from_str_radix(s.trim_start_matches('#'), 16).map(|v| rgba(v << 8 | 0xFF)).unwrap_or(rgba(0x60A5FAFF)) }

// ------------------------------------------------------------------ dates
fn days_from_civil(y: i32, m: i32, d: i32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
fn civil(z: i64) -> (i32, i32, i32) {
    let z = z + 719468; let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097; let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((if m <= 2 { y + 1 } else { y }) as i32, m as i32, d as i32)
}
fn weekday(y: i32, m: i32, d: i32) -> usize { (days_from_civil(y, m, d) + 4).rem_euclid(7) as usize }
fn hm(min: i32) -> String { format!("{:02}.{:02}", (min / 60).rem_euclid(24), min.rem_euclid(60)) }
fn fmt_min(m: u32) -> String { if m >= 60 { format!("{} j {} m", m / 60, m % 60) } else { format!("{m} menit") } }
fn fmt_t(s: f64) -> String { let s = s.max(0.0) as i64; format!("{}:{:02}", s / 60, s % 60) }

// ------------------------------------------------------------------ state
struct St {
    mode: String,
    after_notify: String,
    tab: i32,
    media: Option<Media>,
    media_at: Instant,
    art_rgba: Option<image::RgbaImage>,
    album: Option<([u8; 3], [u8; 3])>,
    lyrics: Option<(String, bool, Vec<crate::net::Lyric>)>,
    lyrics_loading: String,
    /// Track whose lines the panel shows.
    ly_shown: String,
    /// Current line and the seconds since it started.
    ly_at: (i32, f64),
    /// Line and sizes the letters were placed for.
    ly_key: String,
    sleep_at: Option<Instant>,
    sleep_min: i32,
    vol: f32, muted: bool, vol_hold: Instant,
    battery: Option<(i32, bool)>, plug_at: Option<Instant>,
    cam: bool, mic: bool, idle: u32,
    cal: (i32, i32), sel: (i32, i32, i32),
    eye_next: Option<Instant>,
    water_slot: i32,
    last_prayer: String,
    ai_queue: VecDeque<Request>,
    outside_since: Option<Instant>, hover_since: Option<Instant>,
    walls: Vec<(String, String)>, // (path, url)
    clip_seq: u32,
    weather: String,
    settings_mtime: Option<std::time::SystemTime>,
    wheel_lock: Instant,
    hidden_until: Option<Instant>,
    wall_img: Option<(u32, u32)>,
    focused: bool,
    ctl: control::State, bright_hold: Instant, ctl_tick: u32,
    eye_angle: f32,
}

pub struct App {
    ui: Island,
    iw: Rc<IslandWindow>,
    s: RefCell<Settings>,
    d: RefCell<UserData>,
    st: RefCell<St>,
    sys_tx: Sender<String>,
    ctl_tx: Sender<control::Cmd>,
    bridge: RefCell<Option<ai::Bridge>>,
    shared: Arc<Mutex<Settings>>,
    timers: RefCell<Vec<Timer>>,
    ntimer: Timer,
    ltimer: Timer,
    dodge: RefCell<crate::dodge::Dodge>,
}

thread_local! { static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) }; }
fn app() -> Rc<App> { APP.with(|a| a.borrow().clone().unwrap()) }
/// Runs `f` on the UI thread with the app.
fn on_ui(f: impl FnOnce(&App) + Send + 'static) { let _ = slint::invoke_from_event_loop(move || { let a = app(); f(&a); }); }

pub fn run() {
    let win = platform::WinPlatform::install();
    let ui = Island::new().unwrap();
    let s = settings::load_settings();
    let iw = IslandWindow::create(win, 620.0, 440.0);
    unsafe {
        use windows::Win32::System::Ole::OleInitialize;
        let _ = OleInitialize(None);
    }
    let (sys_tx, sys_rx) = channel::<String>();
    let (y, m, d, ..) = sys::local_now();
    let a = Rc::new(App {
        ui, iw: iw.clone(), shared: Arc::new(Mutex::new(s.clone())), s: RefCell::new(s), d: RefCell::new(settings::load_data()),
        st: RefCell::new(St {
            mode: "collapsed".into(), after_notify: "collapsed".into(), tab: 0, media: None, media_at: Instant::now(), art_rgba: None, album: None,
            lyrics: None, lyrics_loading: String::new(), ly_shown: String::new(), ly_at: (-1, 0.0), ly_key: String::new(), sleep_at: None, sleep_min: 0, vol: 0.5, muted: false, vol_hold: Instant::now(),
            battery: None, plug_at: None, cam: false, mic: false, idle: 0, cal: (y, m), sel: (y, m, d), eye_next: None, water_slot: -1,
            last_prayer: String::new(), ai_queue: VecDeque::new(), outside_since: None, hover_since: None, walls: vec![],
            clip_seq: sys::clipboard_seq(), weather: String::new(), settings_mtime: settings::settings_mtime(), wheel_lock: Instant::now(),
            hidden_until: None, wall_img: None, focused: false, ctl: control::State::default(), bright_hold: Instant::now(), ctl_tick: 0, eye_angle: 0.0,
        }),
        sys_tx, ctl_tx: control::start(|r| on_ui(move |a| a.on_control(r))), bridge: RefCell::new(None), timers: RefCell::new(vec![]), ntimer: Timer::default(), ltimer: Timer::default(), dodge: RefCell::default(),
    });
    APP.with(|x| *x.borrow_mut() = Some(a.clone()));

    a.bind_callbacks();
    a.bind_platform_hooks();
    a.apply_settings();
    a.render_cal(); a.render_prayer(); a.render_tasks(); a.render_shelf(); a.render_water(); a.render_history(); a.tick_clock();
    if a.s.borrow().tray_icon { crate::tray::add(iw.hwnd); }
    a.register_hotkeys();

    // ---- background threads
    spawn_sys_thread(sys_rx);
    a.refresh_weather();
    a.refresh_wall();
    a.start_bridge();
    ai::hist_prune(a.s.borrow().ai_history_days);

    // ---- UI timers
    let t1 = Timer::default();
    t1.start(TimerMode::Repeated, Duration::from_millis(1000), || app().every_second());
    let t2 = Timer::default();
    t2.start(TimerMode::Repeated, Duration::from_millis(250), || app().every_quarter());
    let t3 = Timer::default();
    t3.start(TimerMode::Repeated, Duration::from_millis(4300), || { let a = app(); if !a.s.borrow().low_power { a.ui.set_blink(true); Timer::single_shot(Duration::from_millis(130), || app().ui.set_blink(false)); } });
    let t4 = Timer::default();
    t4.start(TimerMode::Repeated, Duration::from_secs(20 * 60), || app().refresh_weather());
    a.timers.borrow_mut().extend([t1, t2, t3, t4]);

    a.place();
    a.ui.show().unwrap();
    let vis = a.s.borrow().visibility.clone();
    iw.show(vis != "hidden");
    if !a.s.borrow().tour_done { Timer::single_shot(Duration::from_millis(1500), || app().run_tour()); }
    // automatic update check, at most every 12 hours
    Timer::single_shot(Duration::from_secs(20), || {
        let a = app();
        let (on, repo) = { let s = a.s.borrow(); (s.update_notify, s.update_repo.clone()) };
        if !on || ai::now_secs().saturating_sub(a.d.borrow().last_update_check) < 12 * 3600 { return; }
        a.d.borrow_mut().last_update_check = ai::now_secs(); a.save_data();
        std::thread::spawn(move || {
            if let Ok(r) = crate::net::latest_release(&repo) {
                if crate::net::newer(&r.version, env!("CARGO_PKG_VERSION")) {
                    on_ui(move |a| a.notify(&a.icons().get_refresh(), &format!("rafLand {} tersedia", r.version), "Buka Pengaturan › Tentang untuk memperbarui", 6.0, false));
                }
            }
        });
    });
    let _ = slint::run_event_loop();
    crate::dock::stop();
    if let Some(b) = a.bridge.borrow().as_ref() { b.cancel_all(); }
    crate::tray::remove(iw.hwnd);
}

/// Splits the line into letters that light up one by one, for the panel and for the pill.
fn place_line(ui: &Island, line: &str) {
    let scale = ui.global::<T>().get_text_scale();
    let make = |size: f32, max: &dyn Fn(f32) -> f32| {
        ui.set_probe_size(size);
        let mut width = |t: &str| { ui.set_probe(t.into()); ui.get_probe_w() };
        let max = max(width(line));
        let v = crate::lyric::place(line, max, &mut width);
        let h = ui.get_probe_h();
        ModelRc::new(VecModel::from(v.into_iter().map(|(c, i, x, row, w)| Glyph { t: c.to_string().into(), i: i as f32, x, y: row as f32 * h, w }).collect::<Vec<_>>()))
    };
    let panel = ui.get_panel_w() - 32.0;
    ui.set_ly_glyphs(make(ui.get_ly_size() * scale, &|_| panel));
    ui.set_pill_glyphs(make(13.0 * scale, &|w| ui.invoke_line_w(w)));
}
fn clear_line(ui: &Island) { ui.set_ly_glyphs(Default::default()); ui.set_pill_glyphs(Default::default()); }

/// Next line for the pill: it goes into the slot that is not on screen and slides in from below.
fn pill_line(ui: &Island, line: &str) {
    if ui.get_pill_lyric() == line { return; }
    let n = ui.get_pill_n() + 1;
    if n % 2 == 0 { ui.set_pill_a(line.into()); } else { ui.set_pill_b(line.into()); }
    ui.set_pill_lyric(line.into());
    ui.set_pill_n(n);
}

/// Test builds only: plays made-up lyrics in an off-screen island, `slow` times slower, and saves frames to `dir`
/// ("-" saves none, to measure the CPU).
#[cfg(any(debug_assertions, feature = "selftest"))]
pub fn lyric_test(dir: &str, slow: i32) {
    let ui = { let win = platform::WinPlatform::install(); let ui = Island::new().unwrap(); let iw = IslandWindow::create(win, 620.0, 440.0); iw.pos.set((-6000, -6000)); std::mem::forget(iw.clone()); ui.show().unwrap(); iw.show(true); iw.pos.set((-6000, -6000)); ui };
    let lines = ["Pagi datang membawa cerita baru", "Kopi hangat di meja kayu", "Aku menulis baris yang cukup panjang supaya harus turun ke baris kedua di panel ini", "Lalu hujan", "Berhenti di jendela", "Semua orang pulang", "Lampu kota menyala satu per satu dan jalanan panjang ini masih saja menunggu langkahmu kembali", "Dan kita menunggu"];
    ui.set_m_title("Lagu Uji".into()); ui.set_m_sub("rafLand · Uji".into()); ui.set_has_media(true); ui.set_playing(true); ui.set_m_frac(0.4);
    ui.set_ly_lines(ModelRc::new(VecModel::from(lines.iter().map(|l| (*l).into()).collect::<Vec<slint::SharedString>>())));
    ui.set_lyric_ms(520 * slow); ui.set_anim_ms(280 * slow);
    ui.on_lyric_click(|i| println!("clicked line {i}"));
    let (dir, t0, step) = (dir.to_string(), Instant::now(), std::cell::Cell::new(0));
    let (req, png) = (std::env::temp_dir().join("rafland-dump.req"), std::env::temp_dir().join("rafland-frame.png"));
    let w = ui.as_weak();
    let t = Timer::default();
    t.start(TimerMode::Repeated, Duration::from_millis(30), move || {
        let (ui, ms, n) = (w.unwrap(), t0.elapsed().as_millis() as i32 / slow, step.get());
        ui.set_ly_tick(ms * slow / 250);
        // 0-5 s panel, then the pill; a new line every 1.2 s
        ui.set_mode(if ms < 5600 { "expanded" } else { "collapsed" }.into());
        let i = ms / 1200;
        if ui.get_ly_idx() != i { println!("line {i} at {ms} ms"); }
        ui.set_ly_idx(i); ui.set_pill_lyric_on(true);
        let line = lines[(i as usize).min(lines.len() - 1)];
        let c = line.chars().count();
        if ui.get_pill_lyric() != line && std::env::var_os("RAF_SCROLL").is_none() { place_line(&ui, line); }
        pill_line(&ui, line);
        ui.set_ly_sweep(crate::lyric::sweep(c, (ms % 1200) as f64 / 1000.0, crate::lyric::sweep_time(c, Some(1.2))) as f32);
        if dir != "-" { if png.exists() { let _ = std::fs::rename(&png, format!("{dir}/ly-{ms:05}.png")); }
        let _ = std::fs::write(&req, ""); }
        if n == 0 && ms > 5200 {
            step.set(1);
            let p = slint::LogicalPosition::new(200.0, 185.0);
            for e in [slint::platform::WindowEvent::PointerMoved { position: p }, slint::platform::WindowEvent::PointerPressed { position: p, button: slint::platform::PointerEventButton::Left }, slint::platform::WindowEvent::PointerReleased { position: p, button: slint::platform::PointerEventButton::Left }] { ui.window().dispatch_event(e); }
        }
        if ms > 9000 { let _ = std::fs::remove_file(&req); std::process::exit(0); }
    });
    let _ = slint::run_event_loop();
}

// ------------------------------------------------------------------ background: media, volume, battery, cam/mic
struct SysSnap { media: Option<Media>, thumb: Option<image::RgbaImage>, new_track: bool, vol: Option<(f32, bool)>, battery: Option<(i32, bool)>, cam: Option<(bool, bool)>, idle: u32 }

fn spawn_sys_thread(rx: std::sync::mpsc::Receiver<String>) {
    std::thread::spawn(move || {
        let mc = sys::MediaClient::new();
        let vol = sys::Volume::new();
        let mut last_key = String::new();
        let mut tick = 0u32;
        loop {
            // commands first (keeps buttons snappy)
            while let Ok(cmd) = rx.recv_timeout(Duration::from_millis(if tick == 0 { 0 } else { 700 })) {
                match cmd.as_str() {
                    c if c.starts_with("vol ") => vol.set(c[4..].parse().unwrap_or(0.5)),
                    "mute" => vol.toggle_mute(),
                    c => mc.command(c),
                }
                if rx.try_recv().is_err() { break; }
            }
            let media = mc.read();
            let mut thumb = None; let mut new_track = false;
            if let Some(m) = &media {
                if m.key != last_key {
                    last_key = m.key.clone(); new_track = true;
                    thumb = mc.thumbnail().and_then(|b| sys::decode_square(&b, 96));
                }
            } else { last_key.clear(); }
            let cam = if tick % 5 == 0 { Some(sys::cam_mic()) } else { None };
            let snap = SysSnap { media, thumb, new_track, vol: vol.get(), battery: sys::battery(), cam, idle: sys::idle_seconds() };
            on_ui(move |a| a.on_sys(snap));
            tick += 1;
        }
    });
}

/// Every character with every accessory and expression on one picture (debug only).
#[cfg(debug_assertions)]
pub fn mascot_sheet() {
    let win = platform::WinPlatform::install();
    let ui = MascotSheet::new().unwrap();
    let iw = IslandWindow::create(win, 900.0, 1000.0);
    iw.pos.set((-6000, -6000)); ui.show().unwrap(); iw.show(true); iw.pos.set((-6000, -6000));
    let req = std::env::temp_dir().join("rafland-dump.req");
    let t = Timer::default(); let n = std::cell::Cell::new(0);
    t.start(TimerMode::Repeated, Duration::from_millis(400), move || { let _ = std::fs::write(&req, ""); ui.set_nudge(n.get()); n.set(n.get() + 1); if n.get() > 5 { std::process::exit(0); } });
    let _ = slint::run_event_loop();
}

impl App {
    fn icons(&self) -> Icons<'_> { self.ui.global::<Icons>() }

    // ================================================================ settings
    fn apply_settings(&self) {
        let s = self.s.borrow().clone();
        *self.shared.lock().unwrap() = s.clone();
        crate::dock::apply(&self.shared);
        let ui = &self.ui;
        ui.global::<T>().set_text_scale(s.text_scale.clamp(0.85, 1.25));
        ui.set_idle(s.idle.clone().into());
        ui.set_notch(s.shape == "notch");
        ui.set_align(s.position.clone().into());
        ui.set_dodge_pill(s.dodge_pill.clone().into());
        ui.set_panel_w(s.panel_width.clamp(440.0, 560.0));
        ui.set_anim_ms(if s.low_power { 160 } else { s.anim_ms.clamp(100.0, 500.0) as i32 });
        ui.set_show_shadow(s.shadow);
        ui.set_show_battery_pct(s.battery_pct);
        ui.set_show_lyrics(s.show_lyrics);
        ui.set_lyric_ms(if s.lyric_anim && !s.low_power { 520 } else { 0 });
        ui.set_ly_size(s.lyric_px.clamp(12.0, 28.0));
        ui.set_eye(hex(&s.eye_color));
        ui.set_accessory(s.accessory.clone().into());
        ui.set_mascot(s.mascot.clone().into());
        ui.set_eye_interval(s.eye_interval);
        ui.set_eye_alarm(s.eye_alarm);
        ui.set_wp_src(s.wallpaper_source.clone().into());
        ui.set_skins(ModelRc::new(VecModel::from(SKINS.iter().map(|k| SkinItem { name: k.name.into(), c1: rgba(k.sw1), c2: rgba(k.sw2) }).collect::<Vec<_>>())));
        self.apply_skin();
        self.set_panel_height();
        if s.eye_interval > 0 && self.st.borrow().eye_next.is_none() { self.st.borrow_mut().eye_next = Some(Instant::now() + Duration::from_secs(s.eye_interval as u64 * 60)); }
        if s.eye_interval == 0 { self.st.borrow_mut().eye_next = None; }
        if (s.dodge == "always-visible" || s.hover_expand) && self.st.borrow().mode == "dodge" { self.set_mode("collapsed"); }
        let hidden = s.visibility == "hidden";
        if hidden != self.iw.hidden.get() && self.st.borrow().hidden_until.is_none() { self.iw.show(!hidden); }
        self.render_water(); self.render_prayer(); self.update_face(); self.update_ghost(); self.tick_clock();
        self.ui.set_city(s.city.clone().into());
    }
    fn save(&self) { settings::save_settings(&self.s.borrow()); self.st.borrow_mut().settings_mtime = settings::settings_mtime(); }
    fn save_data(&self) { settings::save_data(&self.d.borrow()); }
    fn set_setting(&self, key: &str, v: serde_json::Value) { self.s.borrow_mut().set(key, v); self.save(); self.apply_settings(); }

    fn apply_skin(&self) {
        let s = self.s.borrow();
        let k = SKINS.iter().position(|k| k.key == s.skin).unwrap_or(2);
        let sk = &SKINS[k];
        let mut t1 = rgba(sk.t1); let mut t2 = rgba(sk.t2); let mut glow = if sk.glow == 0 { Color::from_argb_u8(0, 0, 0, 0) } else { rgba(sk.glow) };
        if sk.adaptive {
            if let Some((a, b)) = self.st.borrow().album {
                if sk.key == "aurora" { t1 = Color::from_argb_u8(150, a[0] / 2, a[1] / 2, a[2] / 2); t2 = Color::from_argb_u8(170, b[0] / 3, b[1] / 3, b[2] / 3); }
                if sk.key == "neon" { glow = Color::from_argb_u8(220, a[0], a[1], a[2]); }
            }
        }
        // glass strength scales how much tint covers the wallpaper
        let g = s.glass_strength.clamp(0.0, 1.0);
        let adj = |c: Color| if sk.wall > 0.0 { Color::from_argb_u8((c.alpha() as f32 * (1.45 - g * 0.6)).min(250.0) as u8, c.red(), c.green(), c.blue()) } else { c };
        self.ui.set_tint1(adj(t1)); self.ui.set_tint2(adj(t2));
        self.ui.set_sheen(sk.sheen); self.ui.set_glow(glow);
        self.ui.set_wall_opacity(sk.wall);
        self.ui.set_skin_idx(k as i32); self.ui.set_skin_name(sk.name.into());
    }
    fn set_panel_height(&self) {
        let uniform = self.s.borrow().uniform_height;
        let tab = self.st.borrow().tab;
        let h = if uniform { 334.0 } else { [250.0, 334.0, 300.0, 300.0, 290.0, 300.0, 270.0, 300.0, 300.0, 334.0][tab.clamp(0, 9) as usize] };
        self.ui.set_panel_h(h);
    }

    // ================================================================ window placement + glass geometry
    fn monitor(&self) -> (i32, i32, i32, i32) {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Gdi::*;
        unsafe {
            let mut p = POINT::default();
            if self.s.borrow().display == "cursor" { let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p); }
            let mon = MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(mon, &mut mi);
            (mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right - mi.rcMonitor.left, mi.rcMonitor.bottom - mi.rcMonitor.top)
        }
    }
    fn place(&self) {
        let (mx, my, mw, mh) = self.monitor();
        let sc = self.iw.scale.get();
        let s = self.s.borrow();
        let cw = (s.panel_width.clamp(440.0, 560.0) + 60.0).max(560.0);
        self.iw.resize(cw, 440.0);
        let (w, _) = self.iw.size.get();
        let x = match s.position.as_str() { "left" => mx, "right" => mx + mw - w, _ => mx + (mw - w) / 2 };
        let y = my + (s.offset_y * sc) as i32;
        let (x, y) = if cfg!(debug_assertions) && std::env::var_os("RAF_PORT").is_some() { (-6000, -6000) } else { (x, y) }; // test run: off screen
        self.iw.move_to(x, y);
        // wallpaper "cover" geometry in logical px relative to the canvas
        if let Some((iw_, ih_)) = self.st.borrow().wall_img {
            let (lw, lh) = (mw as f32 / sc, mh as f32 / sc);
            let k = (lw / iw_ as f32).max(lh / ih_ as f32);
            let (ww, wh) = (iw_ as f32 * k, ih_ as f32 * k);
            self.ui.set_wall_w(ww); self.ui.set_wall_h(wh);
            self.ui.set_wall_x((lw - ww) / 2.0 - (x - mx) as f32 / sc);
            self.ui.set_wall_y((lh - wh) / 2.0 - (y - my) as f32 / sc);
        }
    }
    fn refresh_wall(&self) {
        std::thread::spawn(|| {
            let img = crate::wall::blurred_desktop();
            on_ui(move |a| {
                if let Some(img) = img {
                    a.st.borrow_mut().wall_img = Some((img.width(), img.height()));
                    a.ui.set_wall(sys::to_slint(&img));
                }
                a.place();
            });
        });
    }

    // ================================================================ modes
    fn set_mode(&self, m: &str) {
        self.st.borrow_mut().mode = m.to_string();
        self.ui.set_mode(m.into());
        if m == "expanded" { self.render_tab(); }
        self.update_ghost();
    }
    fn notify(&self, icon: &str, title: &str, text: &str, secs: f32, art: bool) {
        let mode = self.st.borrow().mode.clone();
        if mode == "alert" { return; }
        let ui = &self.ui;
        ui.set_n_icon(icon.into()); ui.set_n_title(title.into()); ui.set_n_text(text.into()); ui.set_n_art(art); ui.set_n_bar(-1.0);
        let after: String = if mode == "expanded" { "expanded".into() } else if mode == "notify" || mode == "battery" { self.st.borrow().after_notify.clone() } else { "collapsed".into() };
        self.st.borrow_mut().after_notify = after;
        self.set_mode("notify");
        self.schedule_notify_end(secs);
    }
    fn schedule_notify_end(&self, secs: f32) {
        self.ntimer.start(TimerMode::SingleShot, Duration::from_secs_f32(secs.max(0.8)), || {
            let a = app();
            if !matches!(a.st.borrow().mode.as_str(), "notify" | "battery") { return; }
            if !a.st.borrow().ai_queue.is_empty() { a.show_ai(); return; }
            let after = a.st.borrow().after_notify.clone();
            a.set_mode(&after);
        });
    }
    /// Big animated pill for battery events.
    fn show_battery(&self, e: crate::battery::Event) {
        use crate::battery::Event::*;
        let mode = self.st.borrow().mode.clone();
        if mode == "alert" { return; }
        let pct = self.st.borrow().battery.map(|b| b.0).unwrap_or(50) as f32 / 100.0;
        let (kind, title, sub, from, to) = match e {
            Low => ("low", "Baterai lemah", match sys::battery_minutes() { Some(m) if m > 0 => format!("Sisa {}, pasang charger", fmt_min(m)), _ => "Pasang charger sekarang".into() }, (pct + 0.4).min(1.0), pct),
            Charging => ("charge", "Mengisi daya", "Charger terpasang".to_string(), 0.0, pct),
            Full => ("full", "Baterai penuh", "Charger boleh dilepas".to_string(), 0.6, 1.0),
        };
        let after: String = match mode.as_str() { "expanded" => "expanded".into(), "notify" | "battery" => self.st.borrow().after_notify.clone(), _ => "collapsed".into() };
        self.st.borrow_mut().after_notify = after;
        let ui = &self.ui;
        ui.set_mode("collapsed".into());           // level jumps to its start without animating
        ui.set_bat_kind(kind.into()); ui.set_bat_title(title.into()); ui.set_bat_sub(sub.into()); ui.set_bat_fill(from);
        let _ = ui.get_bat_shown();                // evaluates it now, so the jump really happens
        self.play_sound(e == Low);
        Timer::single_shot(Duration::from_millis(40), move || {
            let a = app();
            if a.st.borrow().mode == "alert" { return; }
            let _ = a.ui.get_bat_shown();
            a.set_mode("battery");
            a.schedule_notify_end(if kind == "low" { 5.5 } else { 4.5 });
            Timer::single_shot(Duration::from_millis(260), move || app().ui.set_bat_fill(to));
        });
    }

    // ================================================================ control panel
    fn open_control(&self) {
        self.ui.set_ctl_msg("".into());
        self.ui.set_ctl_dark(sys::is_dark_mode());
        self.ui.set_ctl_tray({ let s = self.s.borrow(); s.dock_on && s.dock_hide_taskbar });
        let _ = self.ctl_tx.send(control::Cmd::Refresh);
        self.render_control();
    }
    fn render_control(&self) {
        let st = self.st.borrow(); let c = &st.ctl; let ui = &self.ui;
        let tri = |v: Option<bool>| v.map_or(-1, |b| b as i32);
        let onoff = |v: Option<bool>| match v { Some(true) => "Aktif", Some(false) => "Mati", None => "Tidak ada" }.to_string();
        if Instant::now() > st.bright_hold { ui.set_ctl_bright(c.brightness.unwrap_or(-1.0)); }
        ui.set_ctl_wifi(tri(c.wifi));
        ui.set_ctl_wifi_sub(if c.wifi == Some(true) { if c.network.is_empty() { "Tidak tersambung".into() } else { c.network.clone() } } else { onoff(c.wifi) }.into());
        ui.set_ctl_bt(tri(c.bluetooth)); ui.set_ctl_bt_sub(onoff(c.bluetooth).into());
        ui.set_ctl_hs(tri(c.hotspot));
        ui.set_ctl_hs_sub(match c.hotspot { None => "Perlu internet".to_string(), Some(true) if c.hotspot_clients > 0 => format!("{} perangkat", c.hotspot_clients), Some(true) => c.hotspot_name.clone(), _ => "Mati".into() }.into());
        ui.set_ctl_mic(c.mic_muted.map_or(-1, |m| !m as i32));
        ui.set_ctl_mic_sub(match c.mic_muted { None => "Tidak ada", Some(true) => "Bisu", Some(false) => "Aktif" }.into());
        ui.set_ctl_bat(match st.battery {
            Some((p, true)) => format!("Baterai {p}% · charger terpasang"),
            Some((p, false)) => format!("Baterai {p}%{}", sys::battery_minutes().map(|m| format!(" · sisa {}", fmt_min(m))).unwrap_or_default()),
            None => String::new(),
        }.into());
    }
    fn on_control(&self, r: control::Reply) {
        match r {
            control::Reply::State(s) => { self.st.borrow_mut().ctl = s; self.render_control(); }
            control::Reply::Error(e) => {
                self.ui.set_ctl_msg(e.clone().into());
                Timer::single_shot(Duration::from_secs(6), move || { let a = app(); if a.ui.get_ctl_msg() == e.as_str() { a.ui.set_ctl_msg("".into()); } });
            }
            control::Reply::HotspotKey(k) => {
                sys::set_clipboard_text(&k);
                self.st.borrow_mut().clip_seq = sys::clipboard_seq();   // keep the password out of the clipboard history
                self.notify(&self.icons().get_copy(), "Sandi hotspot disalin", "Tempel di perangkat yang mau tersambung", 2.2, false);
            }
        }
    }
    fn control_toggle(&self, k: &str) {
        use control::Cmd::*;
        let c = self.st.borrow().ctl.clone();
        let ui = &self.ui;
        ui.set_ctl_msg("".into());
        let busy = || slint::SharedString::from("Mengubah…");
        let cmd = match k {
            "wifi" => { ui.set_ctl_wifi_sub(busy()); Wifi(c.wifi != Some(true)) }
            "bt" => { ui.set_ctl_bt_sub(busy()); Bluetooth(c.bluetooth != Some(true)) }
            "hotspot" => { ui.set_ctl_hs_sub(busy()); Hotspot(c.hotspot != Some(true)) }
            "mic" => MicMute(c.mic_muted == Some(false)),
            "hotspot-key" => CopyHotspotKey,
            "notif" => { use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LWIN, VK_N}; self.set_mode("collapsed"); sys::press(&[VK_LWIN, VK_N]); return; }
            "tray" => { self.set_mode("collapsed"); crate::dock::peek_taskbar(); return; }
            _ => {
                let dark = !sys::is_dark_mode();
                sys::set_dark_mode(dark); ui.set_ctl_dark(dark);
                self.d.borrow_mut().win_dark = dark; self.save_data();
                return;
            }
        };
        let _ = self.ctl_tx.send(cmd);
    }
    fn update_ghost(&self) {
        let s = self.s.borrow();
        let st = self.st.borrow();
        let playing = st.media.as_ref().map(|m| m.playing).unwrap_or(false);
        self.ui.set_ghost(s.visibility == "activity" && st.mode == "collapsed" && !playing);
        self.ui.set_mini_music(s.mini_music && playing && st.media.is_some());
    }
    fn expand(&self, tab: Option<i32>) {
        if let Some(t) = tab { self.select_tab(t); }
        self.set_mode("expanded");
        self.iw.set_click_through(false);
        self.iw.focus();
    }

    // ================================================================ platform hooks
    fn bind_platform_hooks(&self) {
        let mut h = self.iw.hooks.borrow_mut();
        h.on_cursor = Some(Box::new(|cx, cy| app().on_cursor(cx, cy)));
        h.on_deactivate = Some(Box::new(|| { let a = app(); a.st.borrow_mut().focused = false; if a.st.borrow().mode == "expanded" { a.set_mode("collapsed"); } }));
        h.on_files = Some(Box::new(|files| {
            let a = app();
            {
                let mut d = a.d.borrow_mut();
                for f in files {
                    if d.shelf.iter().any(|x| x.path == f) { continue; }
                    let name = std::path::Path::new(&f).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(f.clone());
                    d.shelf.push(settings::ShelfEntry { name, path: f });
                }
            }
            a.save_data(); a.render_shelf();
            a.ui.set_clip_mode(false);
            a.expand(Some(3));
        }));
        h.on_middle = Some(Box::new(|| {
            let a = app();
            if !a.s.borrow().middle_hide { return; }
            let mins = a.s.borrow().middle_hide_minutes.max(1.0);
            a.set_mode("collapsed");
            a.iw.show(false);
            a.st.borrow_mut().hidden_until = Some(Instant::now() + Duration::from_secs_f32(mins * 60.0));
        }));
        h.on_tray = Some(Box::new(|ev| {
            let a = app();
            use windows::Win32::UI::WindowsAndMessaging::*;
            if ev == WM_LBUTTONUP { a.unhide(); a.expand(None); }
            if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                let cmd = { let (d, t) = { let s = a.s.borrow(); (s.dock_on, s.dock_on && s.dock_hide_taskbar) }; crate::tray::menu(a.iw.hwnd, !a.iw.hidden.get(), d, t) };
                a.tray_command(cmd);
            }
        }));
        h.on_hotkey = Some(Box::new(|id| {
            let a = app();
            a.unhide();
            match id { 1 => a.expand(Some(6)), 2 => { if a.st.borrow().mode == "expanded" { a.set_mode("collapsed"); } else { a.expand(None); } } _ => {} }
        }));
        h.on_display_change = Some(Box::new(|| { let a = app(); a.place(); }));
    }
    fn unhide(&self) {
        self.st.borrow_mut().hidden_until = None;
        if self.s.borrow().visibility == "hidden" { self.set_setting("visibility", "always".into()); }
        self.iw.show(true);
    }
    fn tray_command(&self, cmd: u32) {
        match cmd {
            crate::tray::CMD_OPEN => { self.unhide(); self.expand(None); }
            crate::tray::CMD_CONTROL => { self.unhide(); self.expand(Some(9)); }
            crate::tray::CMD_TOGGLE => { if self.iw.hidden.get() { self.unhide(); } else { self.set_setting("visibility", "hidden".into()); } }
            crate::tray::CMD_DOCK => { let on = !self.s.borrow().dock_on; self.set_setting("dock_on", on.into()); }
            crate::tray::CMD_TASKBAR => crate::dock::peek_taskbar(),
            crate::tray::CMD_HISTORY => open_settings("riwayat"),
            crate::tray::CMD_SETTINGS => open_settings(""),
            crate::tray::CMD_QUIT => { let _ = slint::quit_event_loop(); }
            _ => {}
        }
    }
    fn register_hotkeys(&self) {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        unsafe {
            let _ = RegisterHotKey(self.iw.hwnd, 1, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, 'S' as u32);
            if self.s.borrow().hotkey_open { let _ = RegisterHotKey(self.iw.hwnd, 2, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_SPACE.0 as u32); }
        }
    }

    fn on_cursor(&self, cx: i32, cy: i32) {
        let sc = self.iw.scale.get();
        let (lx, ly) = (cx as f32 / sc, cy as f32 / sc);
        let (px, py, pw, ph) = (self.ui.get_pill_x(), self.ui.get_pill_y(), self.ui.get_pill_w(), self.ui.get_pill_h());
        let ghost = self.ui.get_ghost();
        // while dodging, the island never catches clicks: they go straight to the app underneath
        let dodging = self.st.borrow().mode == "dodge";
        self.iw.hit.set(if ghost || dodging { (0.0, 0.0, 0.0, 0.0) } else { (px, py, pw, ph) });
        let inside = !ghost && !dodging && lx >= px - 2.0 && lx <= px + pw + 2.0 && ly >= py - 2.0 && ly <= py + ph + 2.0;
        let s = self.s.borrow().clone();
        let mode = self.st.borrow().mode.clone();
        let now = Instant::now();

        // get out of the way of browser tabs (or any app, if the user picked that)
        if s.dodge != "always-visible" && !s.hover_expand && (mode == "collapsed" || mode == "dodge") && !ghost {
            let input = crate::dodge::Input { x: lx, y: ly, pill_cx: px + pw / 2.0, pill_w: pw, top: s.offset_y };
            let (wx, wy) = self.iw.pos.get();
            let hwnd = self.iw.hwnd;
            let all = s.dodge == "auto";
            let act = self.dodge.borrow_mut().step(mode == "dodge", &input, now,
                || all || sys::exe_at(cx + wx, cy + wy, hwnd).is_some_and(|e| crate::dodge::is_browser(&e)));
            match act {
                crate::dodge::Action::Hide => self.set_mode("dodge"),
                crate::dodge::Action::Show => self.set_mode("collapsed"),
                crate::dodge::Action::Keep => {}
            }
        }
        // hover to expand
        if s.hover_expand && mode == "collapsed" {
            let mut st = self.st.borrow_mut();
            if inside { let since = *st.hover_since.get_or_insert(now); if now.duration_since(since) > Duration::from_millis(s.hover_delay_ms as u64) { st.hover_since = None; drop(st); self.set_mode("expanded"); } }
            else { st.hover_since = None; }
        }
        // auto-collapse a panel that isn't focused once the cursor stays away
        if mode == "expanded" {
            let focused = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } == self.iw.hwnd;
            let mut st = self.st.borrow_mut();
            if inside || focused { st.outside_since = None; }
            else if st.outside_since.is_none() { st.outside_since = Some(now); }
            else if now.duration_since(st.outside_since.unwrap()).as_secs_f32() > s.auto_collapse_s.max(0.5) { st.outside_since = None; drop(st); self.set_mode("collapsed"); }
        }
        // eyes follow the cursor
        if s.eye_motion == "follow" && !s.low_power {
            let (dx, dy) = (lx - (px + pw / 2.0), ly - (py + ph / 2.0));
            let l = (dx * dx + dy * dy).sqrt().max(1.0);
            let k = (l / 260.0).min(1.0);
            self.ui.set_ex(dx / l * k * 3.0); self.ui.set_ey(dy / l * k * 2.1);
        }
    }

    // ================================================================ callbacks
    fn bind_callbacks(&self) {
        let ui = &self.ui;
        ui.on_pill_click(|| { let a = app(); let m = a.st.borrow().mode.clone(); if m == "collapsed" || m == "dodge" || m == "notify" || m == "battery" { a.expand(None); } });
        ui.on_pill_dblclick(|| { let a = app(); if a.st.borrow().media.is_some() { let _ = a.sys_tx.send("play".into()); } });
        ui.on_wheel(|dy| app().on_wheel(dy));
        ui.on_tab_select(|t| app().select_tab(t));
        ui.on_open_settings(|p| { app().set_mode("collapsed"); open_settings(&p); });
        // music
        ui.on_media(|c| { let a = app(); let c = c.to_string(); if c == "mute" { let m = !a.st.borrow().muted; a.st.borrow_mut().muted = m; a.st.borrow_mut().vol_hold = Instant::now() + Duration::from_millis(1500); a.ui.set_muted(m); } let _ = a.sys_tx.send(c); });
        ui.on_seek(|f| { let a = app(); let dur = a.st.borrow().media.as_ref().map(|m| m.dur).unwrap_or(0.0); if dur > 0.0 { a.seek(dur * f.clamp(0.0, 1.0) as f64); } });
        ui.on_set_volume(|f| { let a = app(); a.set_volume(f); });
        ui.on_lyric_click(|k| app().lyric_click(k));
        ui.on_lyric_more(|| { app().set_mode("collapsed"); open_settings("musik"); });
        ui.on_sleep_click(|| app().sleep_click());
        // today
        ui.on_cal_nav(|d| { let a = app(); { let mut st = a.st.borrow_mut(); let (y, m) = st.cal; let mm = m - 1 + d; st.cal = (y + mm.div_euclid(12), mm.rem_euclid(12) + 1); } a.render_cal(); });
        ui.on_cal_select(|i| { let a = app(); let (y, m) = a.st.borrow().cal; let off = weekday(y, m, 1) as i64; let first = days_from_civil(y, m, 1) - (off + 6) % 7; let (yy, mm, dd) = civil(first + i as i64); { let mut st = a.st.borrow_mut(); st.sel = (yy, mm, dd); st.cal = (yy, mm); } a.render_cal(); });
        ui.on_task_add(|t| { let a = app(); a.d.borrow_mut().tasks.push(settings::Task { text: t.to_string(), done: false }); a.save_data(); a.render_tasks(); });
        ui.on_task_toggle(|i| { let a = app(); if let Some(t) = a.d.borrow_mut().tasks.get_mut(i as usize) { t.done = !t.done; } a.save_data(); a.render_tasks(); });
        ui.on_task_del(|i| { let a = app(); { let mut d = a.d.borrow_mut(); if (i as usize) < d.tasks.len() { d.tasks.remove(i as usize); } } a.save_data(); a.render_tasks(); });
        // shelf
        ui.on_shelf_mode(|c| { let a = app(); a.ui.set_clip_mode(c); a.render_clips(); });
        ui.on_shelf_remove(|i| { let a = app(); { let mut d = a.d.borrow_mut(); if (i as usize) < d.shelf.len() { d.shelf.remove(i as usize); } } a.save_data(); a.render_shelf(); });
        ui.on_shelf_open(|i| { let a = app(); let p = a.d.borrow().shelf.get(i as usize).map(|f| f.path.clone()); if let Some(p) = p { sys::shell_open(&p); } });
        ui.on_shelf_drag(|i| {
            let a = app();
            let p = a.d.borrow().shelf.get(i as usize).map(|f| f.path.clone());
            if let Some(p) = p {
                // release Slint's pointer grab first, then run the OLE drag loop
                a.iw.window.dispatch_event(slint::platform::WindowEvent::PointerReleased { position: slint::LogicalPosition::new(-1.0, -1.0), button: slint::platform::PointerEventButton::Left });
                unsafe { let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture(); }
                sys::drag_file_out(a.iw.hwnd, &p);
            }
        });
        ui.on_clip_copy(|i| { let a = app(); let c = a.d.borrow().clips.get(i as usize).cloned(); if let Some(c) = c { sys::set_clipboard_text(&c.text); a.st.borrow_mut().clip_seq = sys::clipboard_seq(); a.notify(&a.icons().get_copy(), "Disalin ke clipboard", &c.text.chars().take(60).collect::<String>(), 1.8, false); } });
        ui.on_phone(|| { let a = app(); sys::shell_open("ms-phone:"); a.notify(&a.icons().get_phone(), "Membuka Phone Link", "Sambungkan HP lewat aplikasi Phone Link Windows", 2.6, false); });
        // eye / water
        ui.on_eye_set(|v| { let a = app(); a.st.borrow_mut().eye_next = if v > 0 { Some(Instant::now() + Duration::from_secs(v as u64 * 60)) } else { None }; a.set_setting("eye_interval", v.into()); });
        ui.on_eye_alarm_toggle(|| { let a = app(); let v = !a.s.borrow().eye_alarm; a.set_setting("eye_alarm", v.into()); });
        ui.on_eye_try(|| app().eye_alert());
        ui.on_water_add(|| { let a = app(); a.water_today(); let ml = a.water_plan().1; a.d.borrow_mut().water_ml += ml; a.save_data(); a.render_water(); });
        ui.on_water_toggle(|| { let a = app(); let v = !a.s.borrow().water_on; a.set_setting("water_on", v.into()); });
        ui.on_water_step(|k, d| {
            let a = app(); let s = a.s.borrow().clone(); let d = d as f32;
            match k.as_str() {
                "target" => a.set_setting("water_target", ((s.water_target + d * 0.25).clamp(0.5, 5.0)).into()),
                "start" => a.set_setting("water_start", ((s.water_start + d as i32 * 30).clamp(0, s.water_end - 60)).into()),
                "end" => a.set_setting("water_end", ((s.water_end + d as i32 * 30).clamp(s.water_start + 60, 1410)).into()),
                _ => a.set_setting("water_every", ((s.water_every + d as i32 * 15).clamp(15, 180)).into()),
            }
        });
        ui.on_water_test(|| app().water_alert());
        ui.on_water_sound(|| { let a = app(); let v = !a.s.borrow().water_sound; a.set_setting("water_sound", v.into()); });
        // capture / style
        ui.on_ctl_toggle(|k| app().control_toggle(&k));
        ui.on_ctl_bright_set(|v| { let a = app(); a.st.borrow_mut().bright_hold = Instant::now() + Duration::from_millis(1500); a.ui.set_ctl_bright(v); let _ = a.ctl_tx.send(control::Cmd::Brightness(v)); });
        ui.on_ctl_open(|u| { app().set_mode("collapsed"); sys::shell_open(&u); });
        ui.on_capture(|m| app().capture(&m));
        ui.on_skin_select(|i| { let a = app(); a.set_setting("skin", SKINS[i.clamp(0, 7) as usize].key.into()); });
        ui.on_wp_source(|src| {
            let a = app();
            if src == "folder" {
                if let Some(f) = pick_folder(a.iw.hwnd, "Pilih folder wallpaper") { a.s.borrow_mut().wallpaper_folder = f; } else if a.s.borrow().wallpaper_folder.is_empty() { return; }
            }
            a.set_setting("wallpaper_source", src.to_string().into());
            a.load_walls();
        });
        ui.on_wp_select(|i| app().set_wall(i));
        ui.on_wp_shuffle(|| { let a = app(); let n = a.st.borrow().walls.len(); if n > 0 { let i = (ai::now_secs() as usize * 7 + 3) % n; a.set_wall(i as i32); } });
        ui.on_wp_reset(|| {
            let a = app(); let o = a.s.borrow().original_wallpaper.clone();
            if !o.is_empty() && std::path::Path::new(&o).exists() { sys::set_wallpaper(&o); a.ui.set_wp_status("Wallpaper dikembalikan".into()); a.ui.set_wp_sel(-1); a.refresh_wall(); }
            else { a.ui.set_wp_status("Belum ada wallpaper asli tersimpan".into()); }
        });
        ui.on_wp_dark(|| { let a = app(); let dark = !a.d.borrow().win_dark; a.d.borrow_mut().win_dark = dark; a.save_data(); sys::set_dark_mode(dark); a.ui.set_wp_status(if dark { "Mode gelap Windows" } else { "Mode terang Windows" }.into()); });
        // AI
        ui.on_ai_decide(|ok| app().ai_decide(ok));
    }

    fn select_tab(&self, t: i32) {
        let t = t.rem_euclid(10);
        self.st.borrow_mut().tab = t;
        self.ui.set_tab(t);
        self.set_panel_height();
        self.render_tab();
    }
    fn render_tab(&self) {
        match self.st.borrow().tab { 1 => self.render_cal(), 2 => self.render_prayer(), 3 => { self.render_shelf(); self.render_clips(); } 7 => self.load_walls(), 8 => self.render_history(), 9 => self.open_control(), _ => {} }
    }
    fn on_wheel(&self, dy: f32) {
        if !self.s.borrow().wheel { return; }
        let mode = self.st.borrow().mode.clone();
        if mode == "expanded" {
            if self.st.borrow().wheel_lock > Instant::now() { return; }
            self.st.borrow_mut().wheel_lock = Instant::now() + Duration::from_millis(260);
            // same order as the dock
            const ORDER: [i32; 10] = [0, 9, 1, 2, 3, 4, 5, 6, 7, 8];
            let i = ORDER.iter().position(|&t| t == self.st.borrow().tab).unwrap_or(0) as i32;
            self.select_tab(ORDER[(i + if dy < 0.0 { 1 } else { -1 }).rem_euclid(10) as usize]);
        } else if mode == "collapsed" || mode == "dodge" || mode == "notify" {
            let v = (self.st.borrow().vol + if dy > 0.0 { 0.04 } else { -0.04 }).clamp(0.0, 1.0);
            self.set_volume(v);
            self.ui.set_n_icon(if v == 0.0 { self.icons().get_mute() } else { self.icons().get_vol() });
            self.ui.set_n_bar(v); self.ui.set_n_art(false);
            if mode != "notify" { self.st.borrow_mut().after_notify = "collapsed".into(); }
            self.st.borrow_mut().mode = "notify".into(); self.ui.set_mode("notify".into());
            self.schedule_notify_end(1.3);
        }
    }
    fn set_volume(&self, v: f32) {
        { let mut st = self.st.borrow_mut(); st.vol = v; st.vol_hold = Instant::now() + Duration::from_millis(1500); }
        self.ui.set_volume(v);
        let _ = self.sys_tx.send(format!("vol {v:.2}"));
    }
    fn seek(&self, t: f64) {
        { let mut st = self.st.borrow_mut(); if let Some(m) = st.media.as_mut() { m.pos = t; } st.media_at = Instant::now(); }
        let _ = self.sys_tx.send(format!("seek {t:.2}"));
        self.every_quarter();
    }
    fn lyric_click(&self, i: i32) {
        let lines = {
            let st = self.st.borrow();
            let Some((_, true, lines)) = st.lyrics.as_ref() else { return };
            lines.clone()
        };
        let Some(t) = lines.get(i.max(0) as usize).map(|l| l.t) else { return };
        let off = self.s.borrow().lyric_offset as f64;
        self.seek((t - off).max(0.0));
    }
    fn sleep_click(&self) {
        let opts = [0, 15, 30, 60];
        let cur = self.st.borrow().sleep_min;
        let next = opts[(opts.iter().position(|&o| o == cur).unwrap_or(0) + 1) % 4];
        { let mut st = self.st.borrow_mut(); st.sleep_min = next; st.sleep_at = if next > 0 { Some(Instant::now() + Duration::from_secs(next as u64 * 60)) } else { None }; }
        self.ui.set_sleep_min(next);
        let (_, _, _, h, mi, ..) = sys::local_now();
        self.notify(&self.icons().get_sleep(), &if next > 0 { format!("Sleep timer {next} menit") } else { "Sleep timer mati".into() },
            &if next > 0 { format!("Musik dijeda pukul {}", hm(h * 60 + mi + next)) } else { "Musik terus diputar".into() }, 2.2, false);
    }

    // ================================================================ periodic
    fn on_sys(&self, snap: SysSnap) {
        let s = self.s.borrow().clone();
        let mut track_changed = None;
        let mut bat_event = None;
        {
            let mut st = self.st.borrow_mut();
            if let Some((v, m)) = snap.vol { if Instant::now() > st.vol_hold { st.vol = v; st.muted = m; } }
            if let Some(b) = snap.battery { bat_event = crate::battery::event(st.battery, b, s.battery_low as i32); }
            if let Some(b) = snap.battery { if let Some(old) = st.battery { if b.1 && !old.1 { st.plug_at = Some(Instant::now()); } } st.battery = Some(b); }
            if let Some((c, m)) = snap.cam { st.cam = c; st.mic = m; }
            st.idle = snap.idle;
            let had = st.media.is_some();
            st.media = snap.media.clone(); st.media_at = Instant::now();
            if snap.new_track { st.art_rgba = snap.thumb.clone(); st.album = snap.thumb.as_ref().map(sys::ambient); st.lyrics = None; track_changed = snap.media.clone(); }
            if had && st.media.is_none() { st.lyrics = None; }
        }
        let st = self.st.borrow();
        let ui = &self.ui;
        ui.set_volume(st.vol); ui.set_muted(st.muted);
        match st.battery { Some((p, c)) => { ui.set_battery(p); ui.set_charging(c); } None => ui.set_battery(-1) }
        ui.set_has_media(st.media.is_some());
        if st.media.is_none() {
            // RAF_DEMO_LYRIC lets us check the lyric pill without playing music
            match std::env::var("RAF_DEMO_LYRIC") {
                Ok(t) => { pill_line(ui, &t); ui.set_pill_lyric_on(true); ui.set_playing(true); }
                Err(_) => ui.set_pill_lyric_on(false),
            }
        }
        if let Some(m) = &st.media {
            ui.set_playing(m.playing);
            if snap.new_track {
                ui.set_m_title(m.title.clone().into());
                ui.set_m_sub([m.artist.clone(), sys::app_name(&m.app)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ").into());
                ui.set_has_art(st.art_rgba.is_some());
                if let Some(img) = &st.art_rgba { ui.set_art(sys::to_slint(img)); }
                if let Some((a, b)) = st.album { ui.set_album_a(Color::from_rgb_u8(a[0], a[1], a[2])); ui.set_album_b(Color::from_rgb_u8(b[0], b[1], b[2])); }
            }
        }
        drop(st);
        let idle_robot = s.robot_on_idle && snap.idle as f32 >= s.robot_idle_seconds && s.idle == "clock-battery";
        ui.set_idle(if idle_robot { "clock-robot".into() } else { s.idle.clone().into() });
        self.update_face();
        self.update_ghost();
        if let (Some(e), true) = (bat_event, s.battery_anim) { self.show_battery(e); }
        if let Some(m) = track_changed {
            self.apply_skin();
            if s.music_auto_show && m.playing && matches!(self.st.borrow().mode.as_str(), "collapsed" | "dodge") {
                let art = self.st.borrow().art_rgba.is_some();
                self.notify(&self.icons().get_music(), &m.title, if m.artist.is_empty() { "" } else { &m.artist }, s.notify_seconds.max(1.5) + 0.5, art);
            }
            if s.lyrics_online {
                let key = m.key.clone();
                self.st.borrow_mut().lyrics_loading = key.clone();
                std::thread::spawn(move || {
                    let r = crate::net::lyrics(&m.title, &m.artist, &m.album, m.dur);
                    on_ui(move |a| {
                        if a.st.borrow().lyrics_loading != key { return; }
                        a.st.borrow_mut().lyrics = Some(match r { Some((sync, l)) => (key, sync, l), None => (key, false, vec![]) });
                    });
                });
            }
        }
    }

    fn lyric_index(&self, st: &St, lines: &[crate::net::Lyric]) -> i32 {
        let pos = self.cur_pos(st) + self.s.borrow().lyric_offset as f64;
        let mut i = -1;
        for (k, l) in lines.iter().enumerate() { if l.t <= pos { i = k as i32; } else { break; } }
        i
    }
    fn cur_pos(&self, st: &St) -> f64 {
        let Some(m) = &st.media else { return 0.0 };
        let p = m.pos + if m.playing { st.media_at.elapsed().as_secs_f64() } else { 0.0 };
        if m.dur > 0.0 { p.min(m.dur) } else { p }
    }

    fn every_quarter(&self) {
        let st = self.st.borrow();
        let Some(m) = st.media.clone() else { return };
        let pos = self.cur_pos(&st);
        let ui = &self.ui;
        ui.set_m_cur(fmt_t(pos).into()); ui.set_m_dur(fmt_t(m.dur).into());
        ui.set_m_frac(if m.dur > 0.0 { (pos / m.dur) as f32 } else { 0.0 });
        ui.set_ly_tick(ui.get_ly_tick().wrapping_add(1));
        let sleep_due = st.sleep_at.map(|t| Instant::now() >= t).unwrap_or(false);
        drop(st);
        self.render_lyric();
        if sleep_due {
            { let mut st = self.st.borrow_mut(); st.sleep_at = None; st.sleep_min = 0; }
            self.ui.set_sleep_min(0);
            if m.playing { let _ = self.sys_tx.send("pause".into()); }
            self.notify(&self.icons().get_sleep(), "Sleep timer selesai", "Musik dijeda", 3.0, false);
        }
    }

    /// Puts the current line on screen, in the panel and in the pill.
    fn render_lyric(&self) {
        let (s, ui) = (self.s.borrow(), &self.ui);
        let mut st = self.st.borrow_mut();
        let Some(m) = st.media.clone() else { return };
        let found = st.lyrics.as_ref().filter(|(k, _, l)| k == &m.key && !l.is_empty() && s.lyrics_online);
        let synced = found.is_some_and(|l| l.1);
        ui.set_ly_msg(if found.is_some() { "" } else if !s.lyrics_online { "Pencarian lirik online dimatikan" }
            else if st.lyrics.is_none() { if st.lyrics_loading == m.key { "Mencari lirik…" } else { "" } } else { "Lirik tidak tersedia untuk lagu ini" }.into());
        let (mut line, mut idx, mut key) = ("♪".to_string(), -1, String::new());
        let sweeping = s.lyric_anim && !s.low_power && s.lyric_style != "scroll";
        let seen = (st.mode == "expanded" && st.tab == 0) || (st.mode == "collapsed" && s.lyrics_in_pill);
        let mut at = (-1, 0.0);
        let mut show = if found.is_none() && !st.ly_shown.is_empty() { Some((String::new(), vec![])) } else { None };
        if let Some((k, _, l)) = found {
            let text = |t: &str| if t.trim().is_empty() { "♪".to_string() } else { t.to_string() };
            if &st.ly_shown != k { show = Some((k.clone(), l.iter().map(|x| text(&x.text).into()).collect::<Vec<slint::SharedString>>())); }
            if synced {
                let pos = self.cur_pos(&st) + s.lyric_offset as f64;
                let start = |i: i32| l.get(i as usize).map_or(0.0, |x| x.t);
                at = crate::lyric::steady(if show.is_some() { (-1, 0.0) } else { st.ly_at }, self.lyric_index(&st, l), pos, start);
                idx = at.0;
                // the timer only runs four times a second: catch the next line exactly when it starts
                let mut next = l.get((idx + 1) as usize).map(|n| n.t - pos).filter(|w| *w > 0.0 && *w < 0.25);
                if let Some(x) = l.get(idx as usize) {
                    line = text(&x.text);
                    let n = line.chars().count();
                    if sweeping && crate::lyric::separable(&line) {
                        let time = crate::lyric::sweep_time(n, l.get(idx as usize + 1).map(|y| y.t - x.t));
                        ui.set_ly_sweep(crate::lyric::sweep(n, at.1, time) as f32);
                        if at.1 < time && seen { next = Some(next.map_or(0.028, |w| w.min(0.028))); }
                        key = format!("{idx} {} {} {} {line}", ui.get_ly_size(), ui.get_panel_w(), s.text_scale);
                    }
                }
                if let Some(w) = next.filter(|_| m.playing) { self.ltimer.start(TimerMode::SingleShot, Duration::from_secs_f64(w + 0.002), || app().render_lyric()); }
            }
        }
        st.ly_at = at;
        if st.ly_key != key {
            if key.is_empty() { clear_line(ui); } else { place_line(ui, &line); }
            st.ly_key = key;
        }
        if let Some((k, v)) = show { st.ly_shown = k; ui.set_ly_lines(ModelRc::new(VecModel::from(v))); }
        ui.set_ly_synced(synced);
        ui.set_ly_idx(idx);
        // live lyric in the collapsed pill: only for synced lyrics of the playing track
        let on = s.lyrics_in_pill && m.playing && synced;
        if on { pill_line(ui, &line); }
        if ui.get_pill_lyric_on() != on { ui.set_pill_lyric_on(on); }
    }

    fn every_second(&self) {
        self.tick_clock();
        self.check_reminders();
        self.poll_clipboard();
        self.update_ai_timer();
        // settings changed by the settings window?
        let mt = settings::settings_mtime();
        if mt != self.st.borrow().settings_mtime {
            self.st.borrow_mut().settings_mtime = mt;
            let old = self.s.borrow().clone();
            *self.s.borrow_mut() = settings::load_settings();
            let new = self.s.borrow().clone();
            if old.position != new.position || old.display != new.display || old.offset_y != new.offset_y || old.panel_width != new.panel_width { self.place(); }
            if old.lat != new.lat || old.lon != new.lon || old.temp_unit != new.temp_unit || old.weather_online != new.weather_online { self.refresh_weather(); }
            if old.tray_icon != new.tray_icon { if new.tray_icon { crate::tray::add(self.iw.hwnd); } else { crate::tray::remove(self.iw.hwnd); } }
            if old.tour_done && !new.tour_done { self.run_tour(); }
            self.apply_settings();
        }
        // timed hide (middle click)
        let until = self.st.borrow().hidden_until;
        if let Some(t) = until { if Instant::now() >= t { self.st.borrow_mut().hidden_until = None; if self.s.borrow().visibility != "hidden" { self.iw.show(true); } } }
        // relaxed eye glances
        if self.s.borrow().eye_motion == "relax" && !self.s.borrow().low_power {
            let mut st = self.st.borrow_mut();
            st.eye_angle += 2.3;
            let (a, on) = (st.eye_angle, (st.eye_angle as i32) % 3 != 0);
            drop(st);
            self.ui.set_ex(if on { a.cos() * 3.0 } else { 0.0 }); self.ui.set_ey(if on { a.sin() * 1.8 } else { 0.0 });
        }
        if self.st.borrow().mode == "expanded" && self.st.borrow().tab == 2 { self.render_prayer(); }
        if self.st.borrow().mode == "expanded" && self.st.borrow().tab == 9 {
            let t = { let mut st = self.st.borrow_mut(); st.ctl_tick += 1; st.ctl_tick };
            if t % 3 == 0 { let _ = self.ctl_tx.send(control::Cmd::Refresh); }
        }
    }

    fn tick_clock(&self) {
        let s = self.s.borrow();
        let (y, mo, d, h, mi, sec, wd) = sys::local_now();
        let hh = if s.clock_24h { h } else { let x = h % 12; if x == 0 { 12 } else { x } };
        let mut t = format!("{:02}.{:02}", hh, mi);
        if s.clock_seconds { t += &format!(".{sec:02}"); }
        if !s.clock_24h { t += if h < 12 { " AM" } else { " PM" }; }
        self.ui.set_clock(t.into());
        self.ui.set_date_short(format!("{} {} {}", DS[wd as usize], d, &MONTHS[(mo - 1) as usize][..3]).into());
        if h == 0 && mi == 0 && sec == 0 { self.render_cal(); self.render_water(); }
        let _ = y;
    }

    fn update_face(&self) {
        let s = self.s.borrow(); let st = self.st.borrow();
        let (_, _, _, h, ..) = sys::local_now();
        let plugged_recent = st.plug_at.map(|t| t.elapsed() < Duration::from_secs(8)).unwrap_or(false);
        let mut face = "";
        if s.battery_expression {
            if let Some((p, c)) = st.battery {
                if !c && p < 10 { face = "critical"; } else if !c && p <= 20 { face = "angry"; } else if c && (p >= 99 || plugged_recent) { face = "happy"; }
            }
        }
        if face.is_empty() && s.sleepy_at_night && (h >= 23 || h < 5) { face = "sleepy"; }
        self.ui.set_face(face.into());
        let hold = if !s.robot_holds { "" } else if st.cam { "camera" } else if st.mic { "mic" } else if plugged_recent { "plug" } else { "" };
        self.ui.set_holding(hold.into());
    }

    // ================================================================ reminders
    fn play_sound(&self, alert: bool) {
        if !self.s.borrow().sounds { return; }
        use windows::Win32::Media::Audio::*;
        let name = crate::platform::wide(if alert { "Notification.Reminder" } else { "Notification.Default" });
        unsafe { let _ = PlaySoundW(windows::core::PCWSTR(name.as_ptr()), None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT); }
    }
    fn eye_alert(&self) {
        if self.s.borrow().eye_alarm { self.play_sound(false); }
        self.notify(&self.icons().get_eye(), "Istirahatkan matamu", "Lihat sejauh 6 meter selama 20 detik", 6.0, false);
    }
    fn water_plan(&self) -> (i32, i32) {
        let s = self.s.borrow();
        let n = ((s.water_end - s.water_start) / s.water_every.max(15)).max(1);
        (n, (((s.water_target * 1000.0) / n as f32 / 10.0).round() * 10.0) as i32)
    }
    fn water_today(&self) {
        let (y, m, d, ..) = sys::local_now();
        let day = format!("{y}-{m:02}-{d:02}");
        let mut dd = self.d.borrow_mut();
        if dd.water_day != day { dd.water_day = day; dd.water_ml = 0; }
    }
    fn water_alert(&self) {
        if self.s.borrow().water_sound { self.play_sound(false); }
        let ml = self.water_plan().1;
        self.notify(&self.icons().get_drop(), "Waktunya minum", &format!("Satu gelas, sekitar {ml} ml"), 5.0, false);
    }
    fn render_water(&self) {
        self.water_today();
        let s = self.s.borrow().clone();
        let (n, ml) = self.water_plan();
        let drunk = self.d.borrow().water_ml;
        let frac = (drunk as f32 / (s.water_target * 1000.0)).min(1.0);
        let l = |v: f32| format!("{} L", format!("{:.2}", v).trim_end_matches('0').trim_end_matches('.').replace('.', ","));
        let ui = &self.ui;
        ui.set_water_on(s.water_on); ui.set_w_now(l(drunk as f32 / 1000.0).into());
        ui.set_w_of(format!("dari {} · {}%", l(s.water_target), (frac * 100.0).round()).into()); ui.set_w_frac(frac);
        ui.set_w_add(format!("+{ml} ml").into()); ui.set_w_freq(format!("{n} kali sehari, sekitar {ml} ml").into());
        ui.set_w_target(l(s.water_target).into()); ui.set_w_start(hm(s.water_start).into()); ui.set_w_end(hm(s.water_end).into());
        ui.set_w_every(format!("{} mnt", s.water_every).into()); ui.set_w_sound(s.water_sound);
    }
    fn check_reminders(&self) {
        let s = self.s.borrow().clone();
        let now = Instant::now();
        let eye_due = self.st.borrow().eye_next.map(|t| now >= t).unwrap_or(false);
        if s.eye_interval > 0 && eye_due { self.st.borrow_mut().eye_next = Some(now + Duration::from_secs(s.eye_interval as u64 * 60)); self.eye_alert(); }
        let (y, mo, d, h, mi, sec, _) = sys::local_now();
        let min = h * 60 + mi;
        if s.water_on && min >= s.water_start && min <= s.water_end {
            let slot = (min - s.water_start) / s.water_every.max(15);
            let last = self.st.borrow().water_slot;
            if last == -1 { self.st.borrow_mut().water_slot = slot; } else if slot != last { self.st.borrow_mut().water_slot = slot; self.water_alert(); }
        }
        if s.prayer_notify && sec < 2 {
            let p = prayer::compute(y, mo, d, s.lat, s.lon, sys::tz_hours(), &s.prayer_method, s.asr_hanafi, s.ihtiyat as f64);
            for (i, n) in PR_NAMES.iter().enumerate() {
                let t = p[[0, 2, 3, 4, 5][i]];
                let key = format!("{n}{y}{mo}{d}");
                if t == min && self.st.borrow().last_prayer != key {
                    self.st.borrow_mut().last_prayer = key;
                    self.play_sound(true);
                    self.notify(&self.icons().get_moon(), &format!("Waktu {n}"), &format!("{} · {}", hm(t), s.city), 8.0, false);
                }
            }
        }
    }
    fn poll_clipboard(&self) {
        if !self.s.borrow().clipboard_history { return; }
        let seq = sys::clipboard_seq();
        if seq == self.st.borrow().clip_seq { return; }
        self.st.borrow_mut().clip_seq = seq;
        let Some(t) = sys::clipboard_text() else { return };
        if t.trim().is_empty() { return; }
        let size = self.s.borrow().clipboard_size.clamp(3.0, 50.0) as usize;
        {
            let mut d = self.d.borrow_mut();
            d.clips.retain(|c| c.text != t);
            d.clips.insert(0, settings::ClipEntry { text: t.chars().take(2000).collect(), at: ai::now_secs() });
            d.clips.truncate(size);
        }
        self.save_data();
        if self.ui.get_clip_mode() { self.render_clips(); }
    }

    // ================================================================ renderers
    fn render_tasks(&self) {
        let v: Vec<TaskItem> = self.d.borrow().tasks.iter().map(|t| TaskItem { text: t.text.clone().into(), done: t.done }).collect();
        self.ui.set_tasks(ModelRc::new(VecModel::from(v)));
    }
    fn render_shelf(&self) {
        let v: Vec<ShelfFile> = self.d.borrow().shelf.iter().map(|f| ShelfFile { name: f.name.clone().into(), path: f.path.clone().into() }).collect();
        self.ui.set_files(ModelRc::new(VecModel::from(v)));
    }
    fn render_clips(&self) {
        let now = ai::now_secs();
        let v: Vec<ClipItem> = self.d.borrow().clips.iter().map(|c| {
            let m = (now.saturating_sub(c.at)) / 60;
            ClipItem { text: c.text.split_whitespace().collect::<Vec<_>>().join(" ").into(), ago: if m < 1 { "baru".into() } else if m < 60 { format!("{m} mnt").into() } else { format!("{} j", m / 60).into() } }
        }).collect();
        self.ui.set_clips(ModelRc::new(VecModel::from(v)));
    }
    fn render_history(&self) {
        let v: Vec<HistItem> = ai::hist_read().into_iter().take(40).map(|e| HistItem {
            time: ai::fmt_ts(e.ts).into(), agent: e.agent.into(), source: e.source.into(), project: e.project.into(), detail: e.detail.into(), decision: e.decision.into(),
        }).collect();
        self.ui.set_history(ModelRc::new(VecModel::from(v)));
    }
    fn render_cal(&self) {
        let (ty, tm, td, ..) = sys::local_now();
        let (y, m) = self.st.borrow().cal;
        let sel = self.st.borrow().sel;
        let ui = &self.ui;
        ui.set_today_title(format!("{}, {} {} {}", DAYS[weekday(ty, tm, td)], td, MONTHS[(tm - 1) as usize], ty).into());
        ui.set_month_title(format!("{} {}", MONTHS[(m - 1) as usize], y).into());
        let off = (weekday(y, m, 1) + 6) % 7;
        let first = days_from_civil(y, m, 1) - off as i64;
        let dim = (days_from_civil(if m == 12 { y + 1 } else { y }, if m == 12 { 1 } else { m + 1 }, 1) - days_from_civil(y, m, 1)) as usize;
        let cells = (off + dim).div_ceil(7) * 7;
        let mut v = vec![];
        for i in 0..cells {
            let (cy, cm, cd) = civil(first + i as i64);
            let wd = weekday(cy, cm, cd);
            v.push(DayCell { day: cd, out: cm != m, today: (cy, cm, cd) == (ty, tm, td), sel: (cy, cm, cd) == sel,
                red: cm == m && (wd == 0 || HOLIDAYS.iter().any(|h| h.0 == cm && h.1 == cd)) });
        }
        ui.set_days(ModelRc::new(VecModel::from(v)));
        // events for the selected day + next holiday
        let today = days_from_civil(ty, tm, td);
        let (sy, sm, sd) = sel;
        ui.set_evt_head(if (sy, sm, sd) == (ty, tm, td) { "HARI INI".into() } else { format!("{}, {} {}", DS[weekday(sy, sm, sd)].to_uppercase(), sd, MONTHS[(sm - 1) as usize][..3].to_uppercase()).into() });
        let hol = HOLIDAYS.iter().find(|h| h.0 == sm && h.1 == sd);
        ui.set_evt_main(match hol { Some(h) => format!("Libur nasional: {}", h.2), None => "Tidak ada acara.".into() }.into());
        let next = (1..370).find_map(|k| { let (yy, mm, dd) = civil(today + k); HOLIDAYS.iter().find(|h| h.0 == mm && h.1 == dd).map(|h| (yy, mm, dd, h.2, k)) });
        ui.set_evt_sub(next.map(|(yy, mm, dd, n, k)| format!("Libur: {n} · {}, {dd} {} ({k} hari lagi)", DS[weekday(yy, mm, dd)], &MONTHS[(mm - 1) as usize][..3])).unwrap_or_default().into());
        let w = self.st.borrow().weather.clone();
        ui.set_weather(if w.is_empty() { if self.s.borrow().weather_online { "Memuat cuaca…".into() } else { "".into() } } else { w.into() });
    }
    fn render_prayer(&self) {
        let s = self.s.borrow().clone();
        let (y, mo, d, h, mi, sec, _) = sys::local_now();
        let p = prayer::compute(y, mo, d, s.lat, s.lon, sys::tz_hours(), &s.prayer_method, s.asr_hanafi, s.ihtiyat as f64);
        let list: Vec<(&str, i32)> = PR_NAMES.iter().enumerate().map(|(i, n)| (*n, p[[0, 2, 3, 4, 5][i]])).collect();
        let now = (h * 60 + mi) as f32 + sec as f32 / 60.0;
        let (ni, next, prev) = match list.iter().position(|x| x.1 as f32 > now) {
            Some(0) => (0, list[0].1 as f32, list[4].1 as f32 - 1440.0),
            Some(i) => (i, list[i].1 as f32, list[i - 1].1 as f32),
            None => (0, list[0].1 as f32 + 1440.0, list[4].1 as f32),
        };
        let left = (next - now).max(0.0).round() as i32;
        let f = ((now - prev) / (next - prev)).clamp(0.0, 1.0);
        let ui = &self.ui;
        ui.set_nx_name(format!("{} {}", list[ni].0, hm(list[ni].1)).into());
        ui.set_nx_cd(if left >= 60 { format!("{} j {} m lagi", left / 60, left % 60) } else { format!("{left} m lagi") }.into());
        let hf = h as f32 + mi as f32 / 60.0;
        let (rise, set) = (p[1] as f32 / 60.0, p[4] as f32 / 60.0);
        let night = hf >= set + 1.0 || hf < rise - 1.2;
        let dawn = hf >= rise - 1.2 && hf < rise + 1.0;
        let dusk = hf >= set - 1.5 && hf < set + 1.0;
        let (c1, c2) = if night { (0x060914, 0x1e3a8a) } else if dawn { (0x1e3a8a, 0xfb923c) } else if dusk { (0x312e81, 0xf97316) } else { (0x0369a1, 0xbae6fd) };
        ui.set_sky1(rgba(c1 << 8 | 0xFF)); ui.set_sky2(rgba(c2 << 8 | 0xFF));
        ui.set_stars(night || dawn); ui.set_moon(night || hf < rise);
        let u = 1.0 - f;
        let (x, yy) = (u * u * 16.0 + 2.0 * u * f * 150.0 + f * f * 284.0, u * u * 118.0 + 2.0 * u * f * -14.0 + f * f * 118.0);
        ui.set_orb_x(x / 300.0); ui.set_orb_y(yy / 126.0);
        ui.set_prayers(ModelRc::new(VecModel::from(list.iter().enumerate().map(|(i, (n, t))| PrayerItem { name: (*n).into(), time: hm(*t).into(), next: i == ni }).collect::<Vec<_>>())));
    }
    fn refresh_weather(&self) {
        let s = self.s.borrow().clone();
        if !s.weather_online { self.st.borrow_mut().weather.clear(); self.render_cal(); return; }
        std::thread::spawn(move || {
            let w = crate::net::weather(s.lat, s.lon, s.temp_unit == "f");
            on_ui(move |a| { a.st.borrow_mut().weather = w.unwrap_or_else(|| "Cuaca tidak tersedia".into()); a.render_cal(); });
        });
    }

    // ================================================================ wallpapers / capture
    fn load_walls(&self) {
        let s = self.s.borrow().clone();
        self.ui.set_wp_src(s.wallpaper_source.clone().into());
        std::thread::spawn(move || {
            let list = crate::wall::list(&s.wallpaper_source, &s.wallpaper_folder);
            on_ui(move |a| {
                a.st.borrow_mut().walls = list.iter().map(|w| (w.path.clone(), w.url.clone())).collect();
                a.ui.set_walls(ModelRc::new(VecModel::from(list.iter().map(|w| WallItem { thumb: sys::to_slint(&w.thumb), title: w.title.clone().into() }).collect::<Vec<_>>())));
            });
        });
    }
    fn set_wall(&self, i: i32) {
        let Some((path, url)) = self.st.borrow().walls.get(i as usize).cloned() else { return };
        if self.s.borrow().original_wallpaper.is_empty() { let o = sys::wallpaper_path(); self.s.borrow_mut().original_wallpaper = o; self.save(); }
        self.ui.set_wp_status("Mengganti…".into()); self.ui.set_wp_sel(i);
        std::thread::spawn(move || {
            let ok = crate::wall::materialize(&path, &url).map(|p| sys::set_wallpaper(&p)).is_some();
            on_ui(move |a| { a.ui.set_wp_status(if ok { "Wallpaper diganti" } else { "Gagal mengunduh wallpaper" }.into()); a.refresh_wall(); });
        });
    }
    fn capture(&self, m: &str) {
        self.set_mode("collapsed");
        if m != "full" {
            sys::shell_open(if m == "record" { "ms-screenclip:?type=recording" } else { "ms-screenclip:" });
            return;
        }
        self.iw.show(false);
        Timer::single_shot(Duration::from_millis(220), || {
            let a = app();
            let (x, y, w, h) = a.monitor();
            let s = a.s.borrow().clone();
            let r = sys::screenshot(x, y, w, h, &s.shot_folder, s.shot_copy);
            if s.visibility != "hidden" { a.iw.show(true); }
            match r {
                Ok(f) => { let name = std::path::Path::new(&f).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    a.notify(&a.icons().get_camera(), "Tangkapan tersimpan", &format!("{name}{}", if s.shot_copy { " · disalin ke clipboard" } else { "" }), 3.2, false); }
                Err(e) => a.notify(&a.icons().get_x(), "Gagal menangkap layar", &e, 3.0, false),
            }
        });
    }

    // ================================================================ AI
    fn start_bridge(&self) {
        let shared = self.shared.clone();
        let emit: Arc<dyn Fn(Event) + Send + Sync> = Arc::new(|e| on_ui(move |a| a.on_ai_event(e)));
        let policy: ai::Policy = Arc::new(move |agent, source| {
            let s = shared.lock().unwrap();
            let on = if agent == "Codex" { s.ai_codex } else { s.ai_claude };
            let from = if source.starts_with("VS Code") { s.ai_vscode } else if source == "Claude Desktop" { s.ai_desktop } else { s.ai_terminal };
            (on && from, s.ai_timeout)
        });
        *self.bridge.borrow_mut() = ai::Bridge::start(emit, policy);
        // rafLand was moved or reinstalled: point the agents to the new place
        #[cfg(not(debug_assertions))]
        {
            let s = self.s.borrow();
            for (on, a) in [(s.ai_claude, ai::Agent::Claude), (s.ai_codex, ai::Agent::Codex)] {
                if on && matches!(ai::link(a), ai::Link::Missing | ai::Link::OtherExe) { let _ = ai::install(a); }
            }
        }
    }
    fn on_ai_event(&self, e: Event) {
        match e {
            Event::Request(r) => {
                self.st.borrow_mut().ai_queue.push_back(r);
                if self.s.borrow().ai_sound { self.play_sound(true); }
                if self.iw.hidden.get() { self.iw.show(true); }
                if self.st.borrow().mode != "alert" { self.show_ai(); } else { self.ui.set_ai_queue(self.st.borrow().ai_queue.len() as i32 - 1); }
            }
            Event::Cancel(id, why) => {
                let (was_head, req) = {
                    let mut st = self.st.borrow_mut();
                    let head = st.ai_queue.front().map(|r| r.id == id).unwrap_or(false);
                    let pos = st.ai_queue.iter().position(|r| r.id == id);
                    (head, pos.and_then(|p| st.ai_queue.remove(p)))
                };
                if let Some(r) = req { self.log_ai(&r, why); }
                if was_head {
                    if !self.st.borrow().ai_queue.is_empty() { self.show_ai(); }
                    else {
                        self.set_mode("collapsed");
                        if why == "Waktu habis" { self.notify(&self.icons().get_term(), "Waktu habis", "Izin dikembalikan ke aplikasi AI-nya", 3.2, false); }
                    }
                } else { self.ui.set_ai_queue((self.st.borrow().ai_queue.len() as i32 - 1).max(0)); }
            }
            Event::Done { agent, source, message } => {
                if !self.s.borrow().ai_done_notify { return; }
                self.play_sound(false);
                self.notify(&self.icons().get_term(), &format!("{agent} selesai · {source}"), &message, 4.2, false);
            }
            Event::Command(c) => match c.as_str() {
                "tour" => self.run_tour(),
                "hist" => self.render_history(),
                "open" => { self.unhide(); self.expand(None); }
                "test-ai" => self.on_ai_event(Event::Request(Request { id: 0, agent: "Claude Code".into(), source: "Contoh".into(), project: "rafland".into(), tool: "Bash".into(),
                    question: "Izinkan menjalankan perintah ini?".into(), detail: "$ npm test".into(), body: "$ npm test".into(),
                    expires: Instant::now() + Duration::from_secs(20), timeout: Duration::from_secs(20), pid: 0, test: true })),
                "control" => { self.unhide(); self.expand(Some(9)); }
                "dock-peek" => crate::dock::peek_taskbar(),
                "dock-import" => crate::dock::import_pins(),
                #[cfg(debug_assertions)]
                c if c.starts_with("click-") => {
                    let v: Vec<f32> = c[6..].split('-').filter_map(|n| n.parse().ok()).collect();
                    let position = slint::LogicalPosition::new(v[0], v[1]);
                    use slint::platform::{PointerEventButton::Left, WindowEvent::*};
                    for e in [PointerMoved { position }, PointerPressed { position, button: Left }, PointerReleased { position, button: Left }] { self.ui.window().dispatch_event(e); }
                }
                "quit" => { let _ = slint::quit_event_loop(); }
                "bat-low" => self.show_battery(crate::battery::Event::Low),
                "bat-charge" => self.show_battery(crate::battery::Event::Charging),
                "bat-full" => self.show_battery(crate::battery::Event::Full),
                "test-notify" | "notify" => self.notify(&self.icons().get_spark(), "Contoh notifikasi", "Beginilah notifikasi rafLand tampil", 3.0, false),
                _ => {}
            },
        }
    }
    fn show_ai(&self) {
        let st = self.st.borrow();
        let Some(r) = st.ai_queue.front() else { return };
        let ui = &self.ui;
        ui.set_ai_agent(r.agent.clone().into());
        ui.set_ai_source(if r.project.is_empty() { r.source.clone() } else { format!("{} · {}", r.source, r.project) }.into());
        ui.set_ai_q(r.question.clone().into()); ui.set_ai_cmd(r.body.clone().into());
        ui.set_ai_queue(st.ai_queue.len() as i32 - 1);
        drop(st);
        self.update_ai_timer();
        self.set_mode("alert");
        self.iw.set_click_through(false);
    }
    fn update_ai_timer(&self) {
        let st = self.st.borrow();
        let Some(r) = st.ai_queue.front() else { return };
        let left = r.expires.saturating_duration_since(Instant::now()).as_secs_f32();
        self.ui.set_ai_left(left.ceil() as i32);
        self.ui.set_ai_frac(left / r.timeout.as_secs_f32().max(1.0));
        if r.id == 0 && left <= 0.0 { drop(st); self.on_ai_event(Event::Cancel(0, "Waktu habis")); }
    }
    fn ai_decide(&self, ok: bool) {
        platform::dlog(&format!("ai_decide {ok} queue={}", self.st.borrow().ai_queue.len()));
        let Some(r) = self.st.borrow_mut().ai_queue.pop_front() else { return };
        if r.id != 0 { if let Some(b) = self.bridge.borrow().as_ref() { b.decide(r.id, ok); } self.log_ai(&r, if ok { "Disetujui" } else { "Ditolak" }); }
        if !self.st.borrow().ai_queue.is_empty() { self.show_ai(); return; }
        self.st.borrow_mut().mode = "collapsed".into();
        self.notify(&if ok { self.icons().get_check() } else { self.icons().get_x() }, if ok { "Disetujui" } else { "Ditolak" },
            &if r.test { "Sambungan ke rafLand berfungsi".to_string() } else if ok { format!("{} melanjutkan pekerjaannya", r.agent) } else { format!("{} diberi tahu, aksi tidak dijalankan", r.agent) }, 2.4, false);
    }
    fn log_ai(&self, r: &Request, decision: &str) {
        if !self.s.borrow().ai_history || r.test { return; }
        ai::hist_append(&ai::HistEntry { ts: ai::now_secs(), agent: r.agent.clone(), source: r.source.clone(), project: r.project.clone(), tool: r.tool.clone(), detail: r.detail.clone(), decision: decision.into() });
        self.render_history();
    }

    fn run_tour(&self) {
        let steps: [(&str, &str, &str); 5] = [("spark", "Selamat datang di rafLand", "Island ini selalu ada di atas layarmu"), ("cal", "Klik island", "untuk membuka panel fitur"),
            ("music", "Scroll di atas island", "mengatur volume, atau pindah tab saat terbuka"), ("eye", "Klik tengah", "menyembunyikan island sementara"),
            ("gear", "Ubah semuanya", "di Pengaturan, lewat ikon gir atau tray")];
        for (i, (ic, t, x)) in steps.into_iter().enumerate() {
            let (ic, t, x) = (ic.to_string(), t.to_string(), x.to_string());
            Timer::single_shot(Duration::from_millis(i as u64 * 3500 + 10), move || {
                let a = app();
                let icon = match ic.as_str() { "spark" => a.icons().get_spark(), "cal" => a.icons().get_cal(), "music" => a.icons().get_music(), "eye" => a.icons().get_eye(), _ => a.icons().get_gear() };
                a.notify(&icon, &t, &x, 3.3, false);
            });
        }
        Timer::single_shot(Duration::from_millis(5 * 3500), || { let a = app(); if !a.s.borrow().tour_done { a.set_setting("tour_done", true.into()); } });
    }
}

// ------------------------------------------------------------------ helpers
pub fn open_settings(page: &str) {
    if let Ok(exe) = std::env::current_exe() {
        let mut c = std::process::Command::new(exe);
        c.arg("--settings");
        if !page.is_empty() { c.arg(page); }
        let _ = c.spawn();
    }
}

pub fn pick_folder(owner: windows::Win32::Foundation::HWND, title: &str) -> Option<String> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::*;
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dlg.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
        let _ = dlg.SetTitle(&windows::core::HSTRING::from(title));
        dlg.Show(owner).ok()?;
        let item = dlg.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}
