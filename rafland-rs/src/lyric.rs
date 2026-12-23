//! Timing of the typewriter effect. Pure logic, so it can be tested.

/// How long typing a line of `n` characters takes when the next line starts after `gap` seconds:
/// a comfortable pace, but always done well before the next line.
pub fn typing_time(n: usize, gap: Option<f64>) -> f64 {
    let t = n as f64 * 0.06;
    gap.map_or(t, |g| t.min(g.max(0.0) * 0.7))
}

/// Characters visible `since` seconds after the line started.
pub fn typed(n: usize, since: f64, time: f64) -> usize {
    if since >= time { return n; }
    ((since.max(0.0) / time * n as f64) as usize + 1).min(n)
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
    #[test] fn types_from_first_to_last_character() {
        let t = typing_time(20, Some(10.0));
        assert_eq!((typed(20, 0.0, t), typed(20, t / 2.0, t), typed(20, t, t)), (1, 11, 20));
        assert_eq!(typed(0, 0.0, 0.0), 0);
    }
    #[test] fn fast_songs_finish_before_the_next_line() { assert!(typing_time(60, Some(1.0)) <= 0.7); }
    #[test] fn small_steps_back_do_not_retype() {
        let start = |i: i32| i as f64 * 5.0;
        assert_eq!(steady((2, 0.1), 1, 9.8, start), (2, 0.1));
        assert_eq!(steady((2, 1.0), 2, 10.7, start), (2, 1.0));
        assert_eq!(steady((2, 1.0), 0, 2.0, start), (0, 2.0));
        assert_eq!(steady((2, 4.0), 2, 10.5, start), (2, 0.5));
        assert_eq!(steady((2, 4.9), 3, 15.2, start).0, 3);
    }
}
