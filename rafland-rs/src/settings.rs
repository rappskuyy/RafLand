//! Settings + persisted user data, stored as JSON in %APPDATA%\rafLand-native.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    // Dasar
    pub autostart: bool,
    pub display: String,            // primary | cursor
    pub update_notify: bool,
    pub tour_done: bool,
    pub tray_icon: bool,
    // Tampilan
    pub shape: String,              // dynamic | notch
    pub idle: String,               // clock-battery | clock-robot | robot
    pub skin: String,
    pub glass_strength: f32,        // 0..1 how much wallpaper shows through
    pub panel_width: f32,           // 440..560
    pub text_scale: f32,            // 0.9..1.2
    pub shadow: bool,
    pub clock_24h: bool,
    pub clock_seconds: bool,
    pub battery_pct: bool,
    pub mini_music: bool,           // album art + bars in the pill while playing
    // Perilaku
    pub visibility: String,         // always | activity | hidden
    pub position: String,           // left | center | right
    pub offset_y: f32,              // extra gap from the top edge
    pub wheel: bool,
    pub middle_hide: bool,
    pub middle_hide_minutes: f32,
    pub music_auto_show: bool,
    pub uniform_height: bool,
    pub dodge: String,              // always-visible | browser | auto (every app)
    pub dodge_pill: String,         // off | clock | clock-date
    pub hover_expand: bool,
    pub hover_delay_ms: f32,
    pub auto_collapse_s: f32,
    pub anim_ms: f32,               // 120..450
    pub low_power: bool,            // fewer redraws, no eye tracking
    pub notify_seconds: f32,
    pub sounds: bool,
    pub sound_volume: f32,
    pub hotkey_open: bool,          // Ctrl+Alt+Space opens the panel
    pub tabs_hidden: Vec<String>,
    // Dock
    pub dock_on: bool,
    pub dock_hide_taskbar: bool,    // the dock takes the place of the Windows taskbar
    pub dock_hide: String,          // smart | always | never
    pub dock_size: f32,             // icon size, logical px
    pub dock_zoom: f32,             // 1 = no magnification
    pub dock_gap: f32,              // distance from the bottom edge
    pub dock_tone: String,          // auto | light | dark
    pub dock_clear: f32,            // 0..1 how much wallpaper shows through
    pub dock_icons: String,         // mac (rounded tiles) | asli
    pub dock_start: bool,
    pub dock_trash: bool,
    pub dock_status: bool,          // tray icons, network, sound and battery at the right end
    pub dock_clock: bool,
    pub dock_running: bool,         // also show open apps that are not pinned
    pub dock_dots: bool,
    pub dock_bounce: bool,
    pub dock_labels: bool,
    pub dock_badges: bool,
    pub dock_click_min: bool,       // clicking the active app minimises it
    // Robot
    pub eye_color: String,
    pub mascot: String,             // mata robot kucing panda hantu kelinci kodok rubah astronot
    pub accessory: String,          // none glasses sunglasses cap headphone crown bow santa
    pub eye_motion: String,         // relax | follow
    pub robot_on_idle: bool,
    pub robot_idle_seconds: f32,
    pub battery_expression: bool,
    pub battery_anim: bool,         // island animation when low, charging or full
    pub battery_low: f32,           // first low-battery warning, percent
    pub robot_holds: bool,
    pub sleepy_at_night: bool,
    // Musik
    pub lyric_offset: f32,
    pub lyric_anim: bool,
    pub lyric_style: String,        // sweep | scroll
    pub lyric_px: f32,              // in the music panel, logical px
    pub lyrics_online: bool,
    pub show_lyrics: bool,
    pub lyrics_in_pill: bool,       // live lyric line inside the collapsed pill
    // Hari ini / cuaca / sholat
    pub city: String,
    pub lat: f64,
    pub lon: f64,
    pub weather_online: bool,
    pub temp_unit: String,          // c | f
    pub prayer_notify: bool,
    pub prayer_method: String,      // kemenag | mwl | isna | umm
    pub asr_hanafi: bool,
    pub ihtiyat: f32,
    pub week_start_monday: bool,
    // Shelf / clipboard / tangkap
    pub clipboard_history: bool,
    pub clipboard_size: f32,
    pub shot_folder: String,
    pub shot_copy: bool,
    // Kesehatan
    pub eye_interval: i32,
    pub eye_alarm: bool,
    pub water_on: bool,
    pub water_target: f32,
    pub water_start: i32,
    pub water_end: i32,
    pub water_every: i32,
    pub water_sound: bool,
    // Wallpaper
    pub wallpaper_source: String,
    pub wallpaper_folder: String,
    pub original_wallpaper: String,
    // AI coding
    pub ai_claude: bool,
    pub ai_vscode: bool,            // also handle requests coming from the VS Code extension
    pub ai_terminal: bool,          // ... and from the CLI in a terminal
    pub ai_desktop: bool,           // ... and from the Claude desktop app
    pub ai_codex: bool,
    pub ai_timeout: f32,            // seconds before handing back to the CLI (<=110)
    pub ai_sound: bool,
    pub ai_done_notify: bool,
    pub ai_history: bool,
    pub ai_history_days: f32,
    pub update_repo: String,
    #[serde(default)]               // missing in files from older versions -> 0
    pub migration: u32,             // one-time fixes for settings saved by older versions
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            autostart: false, display: "primary".into(), update_notify: true, tour_done: false, tray_icon: true,
            shape: "dynamic".into(), idle: "clock-battery".into(), skin: "kaca".into(), glass_strength: 0.75,
            panel_width: 500.0, text_scale: 1.0, shadow: true, clock_24h: true, clock_seconds: false, battery_pct: true, mini_music: true,
            visibility: "always".into(), position: "center".into(), offset_y: 0.0, wheel: true, middle_hide: true, middle_hide_minutes: 10.0,
            music_auto_show: true, uniform_height: true, dodge: "browser".into(), dodge_pill: "off".into(), hover_expand: false,
            hover_delay_ms: 450.0, auto_collapse_s: 2.0, anim_ms: 280.0, low_power: false, notify_seconds: 3.0, sounds: true, sound_volume: 0.5,
            hotkey_open: true, tabs_hidden: vec![],
            dock_on: true, dock_hide_taskbar: true, dock_hide: "smart".into(), dock_size: 48.0, dock_zoom: 1.5, dock_gap: 6.0, dock_tone: "auto".into(),
            dock_clear: 0.65, dock_icons: "mac".into(), dock_start: true, dock_trash: true, dock_status: true, dock_clock: true, dock_running: true, dock_dots: true, dock_bounce: true,
            dock_labels: true, dock_badges: true, dock_click_min: true,
            eye_color: "#60A5FA".into(), mascot: "robot".into(), accessory: "none".into(), eye_motion: "follow".into(), robot_on_idle: true, robot_idle_seconds: 30.0,
            battery_expression: true, battery_anim: true, battery_low: 20.0, robot_holds: true, sleepy_at_night: true,
            lyric_offset: 0.0, lyric_anim: true, lyric_style: "sweep".into(), lyric_px: 17.0, lyrics_online: true, show_lyrics: true, lyrics_in_pill: true,
            city: "Bogor".into(), lat: -6.5971, lon: 106.806, weather_online: true, temp_unit: "c".into(), prayer_notify: true,
            prayer_method: "kemenag".into(), asr_hanafi: false, ihtiyat: 2.0, week_start_monday: true,
            clipboard_history: true, clipboard_size: 12.0, shot_folder: String::new(), shot_copy: true,
            eye_interval: 20, eye_alarm: true, water_on: true, water_target: 2.0, water_start: 480, water_end: 1320, water_every: 60, water_sound: true,
            wallpaper_source: "rafland".into(), wallpaper_folder: String::new(), original_wallpaper: String::new(),
            ai_claude: false, ai_vscode: true, ai_terminal: true, ai_desktop: true, ai_codex: false, ai_timeout: 110.0, ai_sound: true, ai_done_notify: true, ai_history: true,
            ai_history_days: 30.0, update_repo: "rappskuyy/RafLand".into(), migration: 3,
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Task { pub text: String, pub done: bool }
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ShelfEntry { pub name: String, pub path: String }
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipEntry { pub text: String, pub at: u64 }

/// Data the island owns (not edited in the settings window).
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserData {
    pub tasks: Vec<Task>,
    pub shelf: Vec<ShelfEntry>,
    pub clips: Vec<ClipEntry>,
    pub water_day: String,
    pub water_ml: i32,
    pub win_dark: bool,
    pub last_update_check: u64,
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let d = base.join("rafLand-native");
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn settings_path() -> PathBuf { dir().join("settings.json") }
pub fn data_path() -> PathBuf { dir().join("data.json") }

pub fn write_atomic(path: &PathBuf, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

fn strip_bom(b: &[u8]) -> &[u8] { b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b) }

pub fn load_settings() -> Settings {
    let mut s: Settings = std::fs::read(settings_path()).ok().and_then(|b| serde_json::from_slice(strip_bom(&b)).ok()).unwrap_or_default();
    if s.lyric_style == "type" { s.lyric_style = "sweep".into(); }     // 2.5.1 had a typewriter instead
    if s.migration < 1 {
        // 2.1.1: the small clock pill over browser tabs got in the way; hide it while dodging
        if s.dodge_pill == "clock-date" { s.dodge_pill = "off".into(); }
        s.migration = 1;
        save_settings(&s);
    }
    if s.migration < 2 {
        // 2.1.2: the placeholder update repo never existed
        if s.update_repo.trim().is_empty() || s.update_repo == "rafland/rafland" { s.update_repo = "rappskuyy/RafLand".into(); }
        s.migration = 2;
        save_settings(&s);
    }
    if s.migration < 3 {
        // 2.1.3: only make room for browsers; hiding over every app was too much
        if s.dodge == "auto" { s.dodge = "browser".into(); }
        s.migration = 3;
        save_settings(&s);
    }
    s
}
pub fn save_settings(s: &Settings) { let _ = write_atomic(&settings_path(), &serde_json::to_vec_pretty(s).unwrap()); }
pub fn load_data() -> UserData {
    std::fs::read(data_path()).ok().and_then(|b| serde_json::from_slice(strip_bom(&b)).ok()).unwrap_or_default()
}
pub fn save_data(d: &UserData) { let _ = write_atomic(&data_path(), &serde_json::to_vec_pretty(d).unwrap()); }
pub fn settings_mtime() -> Option<SystemTime> { std::fs::metadata(settings_path()).and_then(|m| m.modified()).ok() }

/// Generic get/set by key so the data-driven settings window can edit any field.
impl Settings {
    pub fn to_map(&self) -> serde_json::Map<String, serde_json::Value> {
        match serde_json::to_value(self).unwrap() { serde_json::Value::Object(m) => m, _ => Default::default() }
    }
    pub fn set(&mut self, key: &str, v: serde_json::Value) {
        let mut m = self.to_map();
        if let Some(old) = m.get(key) {
            // keep the stored JSON type (ints stay ints)
            let v = match (old, &v) {
                (serde_json::Value::Number(o), serde_json::Value::Number(n)) if o.is_i64() => serde_json::json!(n.as_f64().unwrap_or(0.0).round() as i64),
                _ => v,
            };
            m.insert(key.to_string(), v);
            if let Ok(s) = serde_json::from_value(serde_json::Value::Object(m)) { *self = s; }
        }
    }
}
