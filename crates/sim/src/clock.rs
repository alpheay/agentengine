//! Turns elapsed time into a whole number of fixed steps.
use agentengine_core::Tick;
use std::time::Duration;

const SECOND: u128 = 1_000_000_000;

/// Counts in units of one nanosecond divided by the step rate, so a step is a
/// whole number of units and no rounding builds up over a long session.
#[derive(Clone, Debug)]
pub struct Clock {
    rate: u32,
    most: u32,
    carry: u128,
}

/// What one call to [`Clock::advance`] asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Advance {
    pub steps: u32,
    /// Steps given up because the computer fell behind. The world runs slow
    /// for a moment instead of falling further and further behind.
    pub dropped: u64,
}

impl Default for Clock {
    /// The game's step rate, and as many steps per frame as Godot allows.
    fn default() -> Self {
        Self::new(Tick::RATE, 8)
    }
}

impl Clock {
    /// `rate` steps per second, and at most `most` steps per call.
    pub fn new(rate: u32, most: u32) -> Self {
        assert!(rate > 0 && most > 0, "a clock needs a step rate and at least one step");
        Self { rate, most, carry: 0 }
    }

    pub fn advance(&mut self, elapsed: Duration) -> Advance {
        self.carry += elapsed.as_nanos() * u128::from(self.rate);
        let due = self.carry / SECOND;
        self.carry %= SECOND;
        let steps = due.min(u128::from(self.most));
        Advance { steps: steps as u32, dropped: u64::try_from(due - steps).unwrap_or(u64::MAX) }
    }

    /// Time until the next step is due.
    pub fn wait(&self) -> Duration {
        let missing = (SECOND - self.carry).div_ceil(u128::from(self.rate));
        // At most a second.
        Duration::from_nanos(missing as u64)
    }

    /// Steps per second.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Time since the last step was due.
    pub fn past(&self) -> Duration {
        Duration::from_nanos((self.carry / u128::from(self.rate)) as u64)
    }

    /// How far the present lies between the last step and the next, from 0 up to
    /// but not including 1. For drawing between two snapshots, never for a step.
    pub fn fraction(&self) -> f64 {
        self.carry as f64 / SECOND as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_drift() {
        let mut clock = Clock::default();
        // An hour of 144 Hz frames, each rounded down to a whole nanosecond.
        let frame = Duration::from_nanos(6_944_444);
        let steps: u64 = (0..144 * 3600).map(|_| u64::from(clock.advance(frame).steps)).sum();
        let exact = 6_944_444 * 144 * 3600 * 60 / 1_000_000_000;
        assert_eq!(steps, exact);
    }

    #[test]
    fn slices_do_not_matter() {
        let (mut whole, mut parts) = (Clock::new(60, 100), Clock::new(60, 100));
        let one = whole.advance(Duration::from_millis(1000));
        let many: u32 = (0..1000).map(|_| parts.advance(Duration::from_millis(1)).steps).sum();
        assert_eq!((one.steps, many), (60, 60));
        assert_eq!(whole.fraction(), parts.fraction());
    }

    #[test]
    fn waits_exactly_long_enough() {
        let mut clock = Clock::new(60, 8);
        for used in [0, 1, 5_000_000, 16_666_665] {
            clock.advance(Duration::from_nanos(used));
            let wait = clock.wait();
            let mut early = clock.clone();
            assert_eq!(early.advance(wait - Duration::from_nanos(1)).steps, 0);
            assert_eq!(clock.advance(wait).steps, 1);
        }
    }

    #[test]
    fn falls_behind_gracefully() {
        let mut clock = Clock::default();
        assert_eq!(clock.advance(Duration::from_secs(1)), Advance { steps: 8, dropped: 52 });
        assert_eq!(clock.advance(Duration::ZERO), Advance::default());
        assert_eq!(clock.advance(Duration::MAX).steps, 8);
        assert!((0.0..1.0).contains(&clock.fraction()));
    }
}
