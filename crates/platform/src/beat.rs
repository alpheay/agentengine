//! Even moments for the pictures of a window.
use std::time::{Duration, Instant};

const KEPT: usize = 31;

/// Tells for which moment to draw a picture.
///
/// The screen shows pictures at a steady rate, but a program begins them a little early or late each time. Motion
/// that is drawn for the moment of the beginning then moves unevenly on the screen, which the eye sees at once
/// when the camera turns. This gives moments that are as even as the screen, and that stay close to the clock.
#[derive(Clone, Debug, Default)]
pub struct Beat {
    /// The last picture: when it began, and the moment that it was drawn for.
    last: Option<(Instant, Instant)>,
    /// How long the last ones took, in seconds.
    gaps: Vec<f64>,
    next: usize,
    /// More than one picture in advance.
    deep: bool,
    /// The share of late pictures lately.
    late: f64,
    /// So many in a row had time left.
    early: u32,
}

impl Beat {
    /// The moment to draw for, of a picture that begins `now`. It never goes back.
    pub fn picture(&mut self, now: Instant) -> Instant {
        let Some((began, drawn)) = self.last else {
            self.last = Some((now, now));
            return now;
        };
        let gap = now.saturating_duration_since(began).as_secs_f64();
        if gap > 0.25 {
            // The window was covered or the computer slept.
            *self = Self { deep: self.deep, ..Self::default() };
            return self.picture(now);
        }
        if self.gaps.len() < KEPT {
            self.gaps.push(gap);
        } else {
            self.gaps[self.next] = gap;
            self.next = (self.next + 1) % KEPT;
        }
        let period = self.period();
        // A picture that comes too late for one refresh is shown at a later one.
        let step = period * refreshes(gap, period);
        let even = drawn + Duration::from_secs_f64(step);
        let off = if now > even { (now - even).as_secs_f64() } else { -(even - now).as_secs_f64() };
        let at = if off.abs() > (0.75 * period).max(0.004) {
            now
        } else {
            drawn + Duration::from_secs_f64((step + off * 0.1).max(0.))
        };
        let at = at.max(drawn);
        self.last = Some((now, at));
        at
    }
    /// How many pictures the window may have in advance, for `desired_maximum_frame_latency`. Call it once a picture.
    ///
    /// With one the player sees a movement at the next refresh of the screen. But a picture that is not ready by
    /// then waits for the one after it, so on a screen of 60 Hz a slow computer would fall to 30 pictures a
    /// second. It then gets two, until there is time to spare. A faster screen still shows 60 with one.
    ///
    /// `refresh` is the time between two refreshes in seconds, `waited` how long the window let this picture wait.
    pub fn ahead(&mut self, refresh: f64, waited: Duration) -> u32 {
        let last = (self.next + KEPT - 1) % KEPT;
        let gap = if self.gaps.len() < KEPT { self.gaps.last() } else { self.gaps.get(last) };
        let late = gap.is_some_and(|gap| *gap > 1.5 * refresh);
        self.late += (f64::from(late) - self.late) / 60.;
        if self.deep {
            self.early = if waited.as_secs_f64() > 0.3 * refresh { self.early + 1 } else { 0 };
            if self.early >= 240 {
                (self.deep, self.early, self.late) = (false, 0, 0.);
            }
        } else if self.late > 0.3 && refresh > 0.012 {
            (self.deep, self.early) = (true, 0);
        }
        1 + u32::from(self.deep)
    }
    /// How long one picture stays on the screen, in seconds, if every one is in time. Zero before the second one.
    pub fn period(&self) -> f64 {
        let mut gaps = self.gaps.clone();
        gaps.sort_by(f64::total_cmp);
        let Some(&middle) = gaps.get(gaps.len() / 2) else { return 0. };
        // The average of many is more exact than one of them. One that came late took several refreshes.
        let refreshes: f64 = gaps.iter().map(|gap| refreshes(*gap, middle)).sum();
        (gaps.iter().sum::<f64>() / refreshes).max(1e-4)
    }
}

fn refreshes(gap: f64, period: f64) -> f64 {
    (gap / period.max(1e-4)).round().max(1.)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Steps in milliseconds between the moments of the pictures that begin at these.
    fn steps(starts: impl Iterator<Item = f64>) -> Vec<f64> {
        let (mut beat, zero) = (Beat::default(), Instant::now());
        let drawn: Vec<_> = starts.map(|ms| beat.picture(zero + Duration::from_secs_f64(ms / 1e3))).collect();
        drawn.windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1e3).collect()
    }
    /// Between -1 and 1, without a pattern.
    fn noise(n: usize) -> f64 {
        ((n * 7919 % 101) as f64 - 50.) / 50.
    }

    #[test]
    fn a_shaky_start_gives_an_even_picture() {
        for rate in [60., 120., 144.] {
            let period = 1e3 / rate;
            let steps = steps((0..600).map(|n| 2. + n as f64 * period + 1.5 * noise(n)));
            for step in &steps[60..] {
                assert!((step - period).abs() < 0.35, "{step} ms at {rate} Hz, up to 3 ms without this");
            }
        }
    }

    #[test]
    fn a_missed_refresh_takes_two_steps_and_nothing_drifts() {
        // Every twentieth picture misses one.
        let mut at = 0.;
        let starts = (0..600).map(|n| {
            at += if n % 20 == 0 { 2. } else { 1. } * 1e3 / 120.;
            at
        });
        let steps = steps(starts);
        for (n, step) in steps.iter().enumerate().skip(60) {
            let wanted = if (n + 1) % 20 == 0 { 2. } else { 1. } * 1e3 / 120.;
            assert!((step - wanted).abs() < 0.05, "{step} instead of {wanted} ms");
        }
    }

    #[test]
    fn a_slow_computer_gets_a_second_picture_in_advance() {
        for (rate, needs, wanted) in [(60., 9., 1), (60., 19., 2), (120., 11., 1)] {
            let (mut beat, refresh, mut now) = (Beat::default(), 1. / rate, Instant::now());
            let mut ahead = 1;
            let mut run = |needs: f64, pictures: usize| {
                for _ in 0..pictures {
                    // With one in advance it takes whole refreshes. With two it goes on at once.
                    let whole = if ahead == 1 { (needs / 1e3 / refresh).ceil() * refresh } else { needs / 1e3 };
                    let took = whole.max(refresh);
                    now += Duration::from_secs_f64(took);
                    beat.picture(now);
                    ahead = beat.ahead(refresh, Duration::from_secs_f64(took - needs / 1e3));
                }
                ahead
            };
            assert_eq!(run(needs, 300), wanted, "{needs} ms at {rate} Hz");
            assert_eq!(run(5., 300), 1, "with time to spare");
        }
    }

    #[test]
    fn a_long_gap_starts_anew() {
        let (mut beat, zero) = (Beat::default(), Instant::now());
        for ms in [0, 16, 33, 50] {
            beat.picture(zero + Duration::from_millis(ms));
        }
        let late = zero + Duration::from_secs(9);
        assert_eq!(beat.picture(late), late);
        assert_eq!(beat.period(), 0.);
    }
}
