//! How many particles an emitter has given by a moment. This is a formula and not a sum over ticks, so that a jump to
//! a tick finds the same numbers as playing until there.
use crate::emitter::Extra;
use crate::{Curve, Effect, Source};

/// When one emitter of an effect gives its particles.
#[derive(Clone, Debug, Default)]
pub(crate) struct Timing {
    duration: f64,
    again: bool,
    delay: f64,
    rate: f64,
    curve: Curve,
    /// Time and count, in order.
    bursts: Vec<(f64, u64)>,
    in_bursts: u64,
    per_metre: f64,
}

/// Where an effect is in its own time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Moment {
    /// Seconds that it has emitted.
    pub clock: f64,
    /// Metres that it has moved meanwhile.
    pub distance: f64,
    /// Particles of extra bursts.
    pub extra: u64,
}

/// Particles that come one after the other within a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Run {
    pub count: u32,
    /// When the first one comes and how long until the next, as parts of the step.
    pub begin: f32,
    pub every: f32,
}
/// Particles that are born within one step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Births {
    /// The number of the first one.
    pub first: u64,
    pub by_time: Run,
    pub by_metre: Run,
    /// These come together, after the others.
    pub burst: u32,
    /// The part of the step that has passed before the burst.
    pub burst_at: f32,
}
impl Births {
    pub fn count(&self) -> u64 {
        u64::from(self.by_time.count) + u64::from(self.by_metre.count) + u64::from(self.burst)
    }
    /// Leave out the first ones where more come than have a place.
    pub fn fit(mut self, capacity: u32) -> Self {
        let mut over = self.count().saturating_sub(u64::from(capacity));
        self.first += over;
        for run in [&mut self.by_time, &mut self.by_metre] {
            let less = over.min(u64::from(run.count));
            run.count -= less as u32;
            run.begin += run.every * less as f32;
            over -= less;
        }
        self.burst -= over as u32;
        self
    }
}

/// The number of extra particles before a tick.
pub(crate) fn extra(bursts: &[Extra], tick: i64) -> u64 {
    match bursts.iter().rfind(|burst| (burst.tick as i64) < tick) {
        Some(last) => last.before + u64::from(last.count),
        None => bursts.first().map_or(0, |first| first.before),
    }
}

/// A sum such as 0.1 + 0.2 should not lose a particle.
const ROUNDING: f64 = 1e-6;

impl Timing {
    pub fn new(effect: &Effect, source: &Source) -> Self {
        let first = (source.burst > 0).then_some((0., u64::from(source.burst)));
        let more = source.bursts.iter().flat_map(|b| {
            (0..b.times).map(move |i| (f64::from(b.at) + f64::from(i) * f64::from(b.every), u64::from(b.count)))
        });
        let (duration, delay) = (f64::from(effect.duration), f64::from(source.delay));
        let mut bursts: Vec<_> = first.into_iter().chain(more).map(|(at, count)| (at + delay, count)).collect();
        bursts.retain(|(at, count)| *at < duration && *count > 0);
        bursts.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            duration,
            again: effect.r#loop,
            delay,
            rate: f64::from(source.rate),
            curve: source.rate_over_time.clone(),
            in_bursts: bursts.iter().map(|b| b.1).sum(),
            bursts,
            per_metre: f64::from(source.per_metre),
        }
    }

    /// Whole runs, and the time in the present one.
    fn split(&self, clock: f64) -> (f64, f64) {
        if !self.again {
            return (0., clock.clamp(0., self.duration));
        }
        let runs = (clock.max(0.) / self.duration).floor();
        (runs, clock.max(0.) - runs * self.duration)
    }
    fn area(&self, time: f64) -> f64 {
        let at = |time: f64| self.curve.area(time / self.duration) * self.duration;
        (at(time) - at(self.delay.min(time))).max(0.) * self.rate
    }
    fn by_time(&self, moment: &Moment) -> f64 {
        let (runs, time) = self.split(moment.clock);
        if self.rate > 0. { runs * self.area(self.duration) + self.area(time) } else { 0. }
    }
    fn sudden(&self, moment: &Moment) -> u64 {
        let (runs, time) = self.split(moment.clock);
        let now: u64 = self.bursts.iter().take_while(|b| b.0 < time - 1e-9).map(|b| b.1).sum();
        runs as u64 * self.in_bursts + now + moment.extra
    }
    /// All particles until now.
    pub fn total(&self, moment: &Moment) -> u64 {
        whole(self.by_time(moment)) + whole(moment.distance * self.per_metre) + self.sudden(moment)
    }
    pub fn between(&self, from: &Moment, to: &Moment) -> Births {
        let run = |a: f64, b: f64| {
            let count = whole(b).saturating_sub(whole(a)).min(u64::from(u32::MAX / 4)) as u32;
            let length = (b - a).max(1e-12);
            let begin = ((a + ROUNDING).floor() + 1. - a) / length;
            Run { count, begin: begin as f32, every: (1. / length) as f32 }
        };
        let burst = self.sudden(to).saturating_sub(self.sudden(from)).min(u64::from(u32::MAX / 4)) as u32;
        let time = self.split(from.clock).1;
        let next = self.bursts.iter().map(|b| b.0).find(|at| *at >= time - 1e-9);
        let length = to.clock - from.clock;
        let burst_at = match next {
            Some(at) if length > 0. && to.extra == from.extra => ((at - time) / length).clamp(0., 1.) as f32,
            _ => 0.,
        };
        Births {
            first: self.total(from),
            by_time: run(self.by_time(from), self.by_time(to)),
            by_metre: run(from.distance * self.per_metre, to.distance * self.per_metre),
            burst,
            burst_at,
        }
    }
    /// The most particles that are born within any time of this length, without the extra ones. `speed` is that of the
    /// emitter in metres per second.
    pub fn most(&self, window: f64, speed: f64) -> u64 {
        let emitting = if self.again { window } else { window.min(self.duration - self.delay.min(self.duration)) };
        let steady = (self.rate * f64::from(self.curve.limits().1.max(0.)) * emitting).ceil() as u64;
        let moving = (self.per_metre * speed * window).ceil() as u64;
        let mut sudden = 0;
        // A few hundred bursts against all others are enough to be sure.
        for first in self.bursts.iter().take(256) {
            let runs = if self.again { (window / self.duration).ceil() as usize + 1 } else { 1 };
            let all =
                (0..runs).flat_map(|run| self.bursts.iter().map(move |b| (b.0 + run as f64 * self.duration, b.1)));
            let within = all.filter(|(at, _)| *at >= first.0 && *at <= first.0 + window);
            sudden = sudden.max(within.map(|b| b.1).sum());
        }
        steady + moving + sudden + u64::from(steady > 0) + u64::from(moving > 0)
    }
}
fn whole(count: f64) -> u64 {
    (count + ROUNDING).floor() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Burst;

    fn timing(again: bool, source: Source) -> Timing {
        Timing::new(&Effect { duration: 2., r#loop: again, ..Effect::default() }, &source)
    }
    fn at(clock: f64) -> Moment {
        Moment { clock, distance: clock * 3., ..Moment::default() }
    }
    #[test]
    fn steps_add_up_to_the_total() {
        let source = Source {
            rate: 33.,
            burst: 5,
            bursts: vec![Burst { at: 0.5, count: 7, times: 3, every: 0.25 }],
            rate_over_time: Curve::new([(0., 1.), (1., 0.2)]),
            per_metre: 1.5,
            ..Source::default()
        };
        for again in [true, false] {
            let t = timing(again, source.clone());
            let mut sum = 0;
            for tick in 0..600 {
                let births = t.between(&at(f64::from(tick) / 60.), &at(f64::from(tick + 1) / 60.));
                assert_eq!(births.first, sum);
                sum += births.count();
                for run in [births.by_time, births.by_metre].iter().filter(|run| run.count > 0) {
                    let last = run.begin + run.every * (run.count - 1) as f32;
                    assert!(run.begin >= 0. && last < 1.0001, "{run:?}");
                }
            }
            // 26 in bursts and 39.6 by rate in each run of two seconds, and 45 for 30 metres.
            assert_eq!(sum, 45 + if again { 5 * 26 + 198 } else { 26 + 39 });
            assert_eq!(sum, t.total(&at(10.)));
        }
    }
    #[test]
    fn the_most_is_never_exceeded() {
        let source = Source {
            rate: 40.,
            burst: 9,
            delay: 0.3,
            bursts: vec![Burst { at: 1., count: 20, times: 2, every: 0.4 }],
            ..Source::default()
        };
        for again in [true, false] {
            let t = timing(again, source.clone());
            for window in [0.1, 0.45, 1.3, 5.] {
                let count = |c: f64| t.total(&at(c + window)) - t.total(&at(c));
                let most = (0..600).map(|i| count(f64::from(i) / 60.)).max().unwrap();
                let bound = t.most(window, 0.);
                assert!(most <= bound && bound <= most * 6 / 5 + 24, "{window} {most} {bound}");
            }
        }
    }
    #[test]
    fn a_burst_knows_its_moment_and_the_last_ones_fit() {
        let source =
            Source { rate: 100., bursts: vec![Burst { at: 0.05, count: 4, ..Burst::default() }], ..Source::default() };
        let t = timing(true, source);
        assert_eq!(t.between(&at(0.), &at(0.04)).burst, 0);
        let births = t.between(&at(0.04), &at(0.08));
        assert_eq!((births.burst, (births.burst_at * 100.).round()), (4, 25.));
        assert_eq!((births.by_time.count, births.first), (4, 4));
        let less = births.fit(5);
        assert_eq!((less.first, less.by_time.count, less.burst), (7, 1, 4));
        assert_eq!(births.fit(3).burst, 3);
    }
}
