//! Turns battery readings into one-off events for the island animation.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Event { Low, Charging, Full }

/// Readings are (percent, on charger). `low` is the first warning level; 10% and 5% warn again.
pub fn event(old: Option<(i32, bool)>, new: (i32, bool), low: i32) -> Option<Event> {
    let (p, on) = new;
    let Some((p0, on0)) = old else { return (!on && p <= low).then_some(Event::Low) };
    if on {
        if !on0 { return Some(if p >= 99 { Event::Full } else { Event::Charging }); }
        return (p >= 100 && p0 < 100).then_some(Event::Full);
    }
    if on0 { return (p <= low).then_some(Event::Low); }
    [low, 10, 5].into_iter().any(|t| t <= low && p <= t && p0 > t).then_some(Event::Low)
}

#[cfg(test)]
mod tests {
    use super::{event, Event::*};
    #[test] fn warns_once_per_level() {
        assert_eq!(event(Some((21, false)), (20, false), 20), Some(Low));
        assert_eq!(event(Some((20, false)), (19, false), 20), None);
        assert_eq!(event(Some((11, false)), (10, false), 20), Some(Low));
        assert_eq!(event(Some((6, false)), (5, false), 20), Some(Low));
        assert_eq!(event(Some((50, false)), (49, false), 20), None);
    }
    #[test] fn plugging_in_and_full() {
        assert_eq!(event(Some((15, false)), (15, true), 20), Some(Charging));
        assert_eq!(event(Some((15, true)), (16, true), 20), None);
        assert_eq!(event(Some((99, true)), (100, true), 20), Some(Full));
        assert_eq!(event(Some((100, true)), (100, true), 20), None);
        assert_eq!(event(Some((100, false)), (100, true), 20), Some(Full));
    }
    #[test] fn unplugging_and_startup() {
        assert_eq!(event(Some((80, true)), (80, false), 20), None);
        assert_eq!(event(Some((12, true)), (12, false), 20), Some(Low));
        assert_eq!(event(None, (12, false), 20), Some(Low));
        assert_eq!(event(None, (12, true), 20), None);
    }
    #[test] fn lower_threshold_skips_higher_levels() {
        assert_eq!(event(Some((11, false)), (10, false), 5), None);
        assert_eq!(event(Some((6, false)), (5, false), 5), Some(Low));
    }
}
