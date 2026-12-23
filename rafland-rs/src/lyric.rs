//! Timing and layout of the line being sung. Pure logic, so it can be tested.

/// Letters lit at the same time, see `SweepText`.
pub const TAIL: f64 = 3.0;

/// How long lighting up a line of `n` characters takes when the next line starts after `gap` seconds. LRC files only
/// say when a line starts, so this is a singing pace that is always done before the next line.
pub fn sweep_time(n: usize, gap: Option<f64>) -> f64 {
    let t = n as f64 * 0.11;
    gap.map_or(t, |g| t.min(g.max(0.0) * 0.88))
}

/// How far the light has come `since` seconds after the line started; `n + TAIL` once all letters are lit.
pub fn sweep(n: usize, since: f64, time: f64) -> f64 {
    let end = n as f64 + TAIL;
    if since >= time { end } else { since.max(0.0) / time * end }
}

/// Scripts whose letters join or combine cannot be drawn one by one.
pub fn separable(s: &str) -> bool {
    !s.chars().any(|c| matches!(c as u32, 0x300..=0x36F | 0x590..=0x10FF | 0x1780..=0x18AF | 0x200D..=0x200F | 0xFB1D..=0xFDFF | 0xFE00..=0xFE0F | 0xFE70..=0xFEFF | 0x1F000..))
}

/// Places every visible character: (character, index, x, row, width). Wraps between words like the text box does.
pub fn place(line: &str, max: f32, mut width: impl FnMut(&str) -> f32) -> Vec<(char, usize, f32, usize, f32)> {
    let (mut out, mut row, mut text, mut i) = (Vec::new(), 0, String::new(), 0);
    for word in line.split_inclusive(' ') {
        if !text.is_empty() && width(&format!("{text}{}", word.trim_end())) > max { row += 1; text.clear(); }
        for c in word.chars() {
            text.push(c);
            if !c.is_whitespace() {
                let w = width(c.encode_utf8(&mut [0; 4]));
                let mut end = width(&text);
                // a word longer than the box, or a script without spaces
                if end > max && end > w { row += 1; text.clear(); text.push(c); end = w; }
                out.push((c, i, end - w, row, w));
            }
            i += 1;
        }
    }
    out
}

/// Players report their position with a little jitter. Returns the line and the time since it started without
/// jumping back for less than a second; `start` gives the start of a line.
pub fn steady(last: (i32, f64), idx: i32, pos: f64, start: impl Fn(i32) -> f64) -> (i32, f64) {
    let since = pos - start(idx);
    let (li, ls) = last;
    let back = start(li) + ls - pos;
    if li >= 0 && (idx == li || idx == li - 1) && back > 0.0 && back < 1.0 { return last; }
    (idx, since)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn lights_up_the_whole_line_before_the_next_one() {
        let t = sweep_time(60, Some(2.0));
        assert!(t < 2.0);
        assert_eq!((sweep(60, 0.0, t), sweep(60, t, t)), (0.0, 63.0));
        assert_eq!(sweep(0, 0.0, 0.0), TAIL);
    }
    #[test] fn places_letters_and_wraps_between_words() {
        let w = |s: &str| s.chars().count() as f32;
        let p = place("ab cd ef", 5.0, w);
        assert_eq!(p.iter().map(|g| (g.0, g.1, g.2, g.3)).collect::<Vec<_>>(),
            [('a', 0, 0.0, 0), ('b', 1, 1.0, 0), ('c', 3, 3.0, 0), ('d', 4, 4.0, 0), ('e', 6, 0.0, 1), ('f', 7, 1.0, 1)]);
        assert_eq!(place("abcdef", 4.0, w).last().map(|g| (g.2, g.3)), Some((1.0, 1)));
    }
    #[test] fn joined_scripts_are_not_split() { assert!(separable("Kaulah jawaban, é 君") && !separable("حبيبي")); }
    #[test] fn small_steps_back_do_not_retype() {
        let start = |i: i32| i as f64 * 5.0;
        assert_eq!(steady((2, 0.1), 1, 9.8, start), (2, 0.1));
        assert_eq!(steady((2, 1.0), 2, 10.7, start), (2, 1.0));
        assert_eq!(steady((2, 1.0), 0, 2.0, start), (0, 2.0));
        assert_eq!(steady((2, 4.0), 2, 10.5, start), (2, 0.5));
        assert_eq!(steady((2, 4.9), 3, 15.2, start).0, 3);
    }
}
