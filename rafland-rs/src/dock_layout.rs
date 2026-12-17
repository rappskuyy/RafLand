//! Dock geometry: magnification around the cursor, as on a Mac. Pure maths, all in physical px.

pub struct Slot { pub w: f32, pub zoom: bool }
pub struct Placed { pub x: f32, pub w: f32, pub scale: f32 }
pub struct Layout { pub items: Vec<Placed>, pub left: f32, pub width: f32 }

pub fn base_width(slots: &[Slot]) -> f32 { slots.iter().map(|s| s.w).sum() }

/// `mouse` is relative to the unmagnified left edge, `amount` 0..1 fades the effect in and out.
/// The point of the dock under the cursor never moves, so a click always lands on what was aimed at.
pub fn layout(slots: &[Slot], mouse: f32, amount: f32, zoom: f32, reach: f32) -> Layout {
    let m = mouse.clamp(0.0, base_width(slots));
    let (mut base, mut before, mut width) = (0.0, 0.0, 0.0);
    let mut items = Vec::with_capacity(slots.len());
    for s in slots {
        let d = ((base + s.w / 2.0 - mouse).abs() / reach).min(1.0);
        let bump = (d * std::f32::consts::FRAC_PI_2).cos().powi(2);
        let scale = if s.zoom { 1.0 + (zoom - 1.0) * amount * bump } else { 1.0 };
        let w = s.w * scale;
        if s.w > 0.0 { before += (w - s.w) * ((m - base) / s.w).clamp(0.0, 1.0); }
        items.push(Placed { x: width, w, scale });
        base += s.w; width += w;
    }
    for i in &mut items { i.x -= before; }
    Layout { items, left: -before, width }
}

/// Slot under the cursor, using unmagnified positions (see `layout`).
pub fn hit(slots: &[Slot], mouse: f32) -> Option<usize> {
    let mut x = 0.0;
    for (i, s) in slots.iter().enumerate() { if mouse >= x && mouse < x + s.w { return Some(i); } x += s.w; }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dock() -> Vec<Slot> { (0..10).map(|i| if i == 6 { Slot { w: 14.0, zoom: false } } else { Slot { w: 60.0, zoom: true } }).collect() }

    #[test] fn idle_dock_is_flat() {
        let l = layout(&dock(), 200.0, 0.0, 1.6, 150.0);
        assert!(l.left.abs() < 0.01 && (l.width - base_width(&dock())).abs() < 0.01);
    }
    #[test] fn cursor_always_stays_on_the_item_it_points_at() {
        let d = dock();
        for k in 0..=100 {
            let amount = k as f32 / 100.0;
            let mut m = 0.5;
            while m < base_width(&d) {
                let (i, l) = (hit(&d, m).unwrap(), layout(&d, m, amount, 2.0, 150.0));
                let p = &l.items[i];
                assert!(m >= p.x - 0.01 && m <= p.x + p.w + 0.01, "m={m} item={i} x={} w={}", p.x, p.w);
                m += 3.7;
            }
        }
    }
    #[test] fn items_never_overlap_and_the_nearest_is_biggest() {
        let l = layout(&dock(), 150.0, 1.0, 1.6, 150.0);
        for p in l.items.windows(2) { assert!((p[0].x + p[0].w - p[1].x).abs() < 0.01); }
        assert!(l.items[2].scale > 1.59 && l.items[1].scale < l.items[2].scale && l.items[9].scale == 1.0);
    }
    #[test] fn no_item_under_cursor_outside() { assert!(hit(&dock(), -1.0).is_none() && hit(&dock(), 5000.0).is_none()); }
}
