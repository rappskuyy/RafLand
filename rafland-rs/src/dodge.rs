//! Decides when the island gets out of the way of the cursor. Pure logic, no Win32, so it can be tested.
use std::time::{Duration, Instant};

const LEAVE: Duration = Duration::from_millis(280);
const EDGE_DWELL: Duration = Duration::from_millis(350);

#[derive(Default)]
pub struct Dodge {
    /// Pill centre and half width while it was visible; the pill shrinks once hidden.
    cx: f32,
    half: f32,
    left_at: Option<Instant>,
    edge_at: Option<Instant>,
    /// Called back through the top edge: stay visible until the cursor leaves the area.
    hold: bool,
}

/// Cursor and pill in logical px relative to the island window; `top` is the gap above that window.
pub struct Input { pub x: f32, pub y: f32, pub pill_cx: f32, pub pill_w: f32, pub top: f32 }

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Action { Keep, Hide, Show }

impl Dodge {
    /// `over_target` says whether the app under the cursor is one to make room for; asked only near the island.
    pub fn step(&mut self, hidden: bool, i: &Input, now: Instant, over_target: impl FnOnce() -> bool) -> Action {
        if !hidden { self.cx = i.pill_cx; self.half = i.pill_w / 2.0; }
        let dx = (i.x - self.cx).abs();
        let near = dx < (self.half + 60.0).max(150.0) && i.y >= -i.top - 4.0 && i.y < 64.0;
        if !near {
            self.hold = false;
            self.edge_at = None;
            if !hidden { self.left_at = None; return Action::Keep; }
            let since = *self.left_at.get_or_insert(now);
            if now.duration_since(since) > LEAVE { self.left_at = None; return Action::Show; }
            return Action::Keep;
        }
        self.left_at = None;
        if !over_target() { self.edge_at = None; return if hidden { Action::Show } else { Action::Keep }; }
        if !hidden { return if self.hold { Action::Keep } else { Action::Hide }; }
        // resting on the very top edge of the screen calls the island back
        if dx < self.half.max(70.0) && i.y <= -i.top + 2.0 {
            let since = *self.edge_at.get_or_insert(now);
            if now.duration_since(since) >= EDGE_DWELL { self.edge_at = None; self.hold = true; return Action::Show; }
        } else { self.edge_at = None; }
        Action::Keep
    }
}

/// `exe` is a file name such as "chrome.exe".
pub fn is_browser(exe: &str) -> bool {
    const B: [&str; 22] = ["chrome", "msedge", "firefox", "brave", "opera", "opera_gx", "vivaldi", "arc", "chromium", "thorium", "librewolf",
        "waterfox", "floorp", "zen", "browser", "duckduckgo", "iexplore", "maxthon", "palemoon", "ucbrowser", "comet", "dia"];
    let e = exe.to_lowercase();
    B.contains(&e.strip_suffix(".exe").unwrap_or(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(x: f32, y: f32, w: f32) -> Input { Input { x, y, pill_cx: 280.0, pill_w: w, top: 0.0 } }
    fn ms(t: Instant, n: u64) -> Instant { t + Duration::from_millis(n) }

    #[test] fn stays_put_over_other_apps() {
        let (mut d, t) = (Dodge::default(), Instant::now());
        assert_eq!(d.step(false, &at(280.0, 60.0, 172.0), t, || false), Action::Keep);
        assert_eq!(d.step(false, &at(280.0, 30.0, 172.0), t, || false), Action::Keep);
    }
    #[test] fn hides_over_browser_and_returns_after_leaving() {
        let (mut d, t) = (Dodge::default(), Instant::now());
        assert_eq!(d.step(false, &at(280.0, 200.0, 172.0), t, || true), Action::Keep);
        assert_eq!(d.step(false, &at(280.0, 60.0, 172.0), t, || true), Action::Hide);
        assert_eq!(d.step(true, &at(280.0, 30.0, 150.0), ms(t, 50), || true), Action::Keep);
        assert_eq!(d.step(true, &at(280.0, 200.0, 150.0), ms(t, 100), || true), Action::Keep);
        assert_eq!(d.step(true, &at(280.0, 200.0, 150.0), ms(t, 500), || true), Action::Show);
    }
    #[test] fn fast_cursor_landing_on_the_pill_still_hides_it() {
        let (mut d, t) = (Dodge::default(), Instant::now());
        assert_eq!(d.step(false, &at(280.0, 30.0, 172.0), t, || true), Action::Hide);
    }
    #[test] fn wide_lyric_pill_uses_its_own_width() {
        let (mut d, t) = (Dodge::default(), Instant::now());
        assert_eq!(d.step(false, &at(490.0, 30.0, 440.0), t, || true), Action::Hide);
        // the hidden pill is narrower, the area must not shrink with it (that would flicker)
        assert_eq!(d.step(true, &at(490.0, 30.0, 150.0), ms(t, 600), || true), Action::Keep);
        assert_eq!(d.step(true, &at(490.0, 30.0, 150.0), ms(t, 1200), || true), Action::Keep);
    }
    #[test] fn resting_on_top_edge_brings_it_back_and_it_can_be_clicked() {
        let (mut d, t) = (Dodge::default(), Instant::now());
        d.step(false, &at(280.0, 30.0, 172.0), t, || true);
        assert_eq!(d.step(true, &at(280.0, 0.0, 150.0), ms(t, 10), || true), Action::Keep);
        assert_eq!(d.step(true, &at(280.0, 0.0, 150.0), ms(t, 400), || true), Action::Show);
        assert_eq!(d.step(false, &at(280.0, 30.0, 172.0), ms(t, 500), || true), Action::Keep);
        d.step(false, &at(280.0, 300.0, 172.0), ms(t, 600), || true);
        assert_eq!(d.step(false, &at(280.0, 30.0, 172.0), ms(t, 700), || true), Action::Hide);
    }
    #[test] fn switching_to_another_app_shows_it() {
        let (mut d, t) = (Dodge::default(), Instant::now());
        d.step(false, &at(280.0, 30.0, 172.0), t, || true);
        assert_eq!(d.step(true, &at(280.0, 30.0, 150.0), ms(t, 50), || false), Action::Show);
    }
    #[test] fn top_gap_is_respected() {
        let (mut d, t) = (Dodge::default(), Instant::now());
        let i = |y| Input { x: 280.0, y, pill_cx: 280.0, pill_w: 172.0, top: 20.0 };
        assert_eq!(d.step(false, &i(-15.0), t, || true), Action::Hide);
        d.step(true, &i(5.0), t, || true);
        assert_eq!(d.step(true, &i(5.0), ms(t, 900), || true), Action::Keep); // on the pill, not the screen edge
    }
    #[test] fn browser_names() {
        for b in ["chrome.exe", "MSEDGE.EXE", "firefox.exe", "brave.exe"] { assert!(is_browser(b), "{b}"); }
        for b in ["Code.exe", "explorer.exe", "Spotify.exe", "chromedriver.exe", ""] { assert!(!is_browser(b), "{b}"); }
    }
}
