//! Per-topic publish throttling.
//!
//! A topic is marked dirty when new data arrives and published at most once
//! per period. The driver checks every topic on its own fast timer, so a
//! topic is never published faster than its period nor later than one timer
//! step after its period has passed.

use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct Throttle {
    period: Duration,
    last: Option<Instant>,
    dirty: bool,
}

impl Throttle {
    pub fn new(period: Duration) -> Self {
        Self {
            period,
            last: None,
            dirty: false,
        }
    }

    /// New data is waiting.
    pub fn mark(&mut self) {
        self.dirty = true;
    }

    /// True (and clean again) when there is new data and the period passed.
    pub fn ready(&mut self, now: Instant) -> bool {
        if !self.dirty || self.last.is_some_and(|t| now.duration_since(t) < self.period) {
            return false;
        }
        self.dirty = false;
        self.last = Some(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Duration = Duration::from_millis(33);

    #[test]
    fn nothing_to_publish_without_data() {
        let mut t = Throttle::new(P);
        assert!(!t.ready(Instant::now()));
    }

    #[test]
    fn publishes_at_most_once_per_period() {
        let t0 = Instant::now();
        let mut t = Throttle::new(P);
        t.mark();
        assert!(t.ready(t0), "first data goes out at once");
        t.mark();
        assert!(!t.ready(t0 + Duration::from_millis(10)), "too soon");
        assert!(!t.ready(t0 + Duration::from_millis(32)));
        assert!(t.ready(t0 + P), "period passed");
        assert!(!t.ready(t0 + P * 3), "clean: nothing new");
    }

    #[test]
    fn many_marks_make_one_publication() {
        let t0 = Instant::now();
        let mut t = Throttle::new(P);
        for _ in 0..10 {
            t.mark();
        }
        assert!(t.ready(t0));
        assert!(!t.ready(t0 + P));
    }
}
