//! What the emitter of one entity did: its time and its places, as far back as a living particle can remember.
use crate::emitter::Emitter;
use crate::timing::{Moment, extra};
use agentengine_render::Pose;
use agentengine_world::Entity;

/// From this tick on it runs at this speed.
#[derive(Clone, Copy, Debug)]
struct Pace {
    tick: i64,
    /// Seconds of the effect, and those of them in which it emitted.
    time: f64,
    clock: f64,
    speed: f64,
    on: bool,
}
/// It stayed here from one tick to another. Between two of these it moved evenly.
#[derive(Clone, Copy, Debug)]
struct Stay {
    from: i64,
    to: i64,
    pose: Pose,
    /// Metres that it had moved until then while it emitted.
    distance: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Track {
    pub entity: Entity,
    pub emitter: Emitter,
    pub flat: bool,
    /// When its clock begins, which is before `since` with a `warm_up`.
    pub begin: i64,
    /// No more particles from here on.
    pub until: Option<i64>,
    /// Its entity is gone, or runs something else now.
    pub gone: bool,
    tick: f64,
    paces: Vec<Pace>,
    stays: Vec<Stay>,
}

/// Ticks of places that are kept in any case, for a change of the effect while it runs.
const KEPT: i64 = 600;

impl Track {
    pub fn new(entity: Entity, emitter: Emitter, warm_up: f32, pose: Pose, flat: bool, now: i64, tick: f64) -> Self {
        let speed = f64::from(emitter.speed.max(0.));
        let warm = if speed > 0. { (f64::from(warm_up) / (tick * speed)).round() as i64 } else { 0 };
        let begin = emitter.since as i64 - warm;
        let pace = Pace { tick: begin, time: 0., clock: 0., speed, on: emitter.on };
        let until = emitter.until.map(|t| t as i64);
        let stays = vec![Stay { from: now, to: now, pose, distance: 0. }];
        Self { entity, emitter, flat, begin, until, gone: false, tick, paces: vec![pace], stays }
    }
    /// Whether a component still means the same run of the same effect.
    pub fn continues(&self, emitter: &Emitter, flat: bool) -> bool {
        let old = &self.emitter;
        (&old.effect, old.seed, old.since) == (&emitter.effect, emitter.seed, emitter.since) && self.flat == flat
    }
    /// What the state says at a tick that is not before the last one.
    pub fn follow(&mut self, emitter: &Emitter, pose: Pose, now: i64) {
        let speed = f64::from(emitter.speed.max(0.));
        let last = self.paces[self.paces.len() - 1];
        if last.speed != speed || last.on != emitter.on {
            let next = Pace { tick: now, time: self.time(now), clock: self.clock(now), speed, on: emitter.on };
            self.paces.push(next);
        }
        let until = emitter.until.map(|t| t as i64);
        let emits = last.on && self.until.is_none_or(|t| t >= now);
        self.until = until;
        if self.emitter != *emitter {
            self.emitter = emitter.clone();
        }
        let stay = self.stays.last_mut().expect("a track has a place");
        if stay.pose == pose {
            stay.to = now;
        } else {
            let way: f64 = (0..3).map(|i| (pose.origin[i] - stay.pose.origin[i]).powi(2)).sum();
            let distance = stay.distance + if emits { way.sqrt() } else { 0. };
            let next = Stay { from: now, to: now, pose, distance };
            if stay.from == now { *stay = next } else { self.stays.push(next) }
        }
    }
    /// Let go of the entity. What does not end by itself stops now.
    pub fn leave(&mut self, now: i64, ends: bool) {
        self.gone = true;
        if !ends {
            self.until = Some(self.until.map_or(now, |t| t.min(now)));
        }
    }
    pub fn forget_before(&mut self, tick: i64) {
        let tick = tick.min(self.stays.last().map_or(tick, |s| s.to) - KEPT);
        let old = self.stays.iter().take_while(|s| s.to < tick).count().saturating_sub(1);
        self.stays.drain(..old);
        let old = self.paces.windows(2).take_while(|p| p[1].tick <= tick).count();
        self.paces.drain(..old);
    }

    fn pace(&self, tick: i64) -> &Pace {
        let after = self.paces.partition_point(|p| p.tick <= tick);
        &self.paces[after.saturating_sub(1)]
    }
    pub fn time(&self, tick: i64) -> f64 {
        let pace = self.pace(tick);
        pace.time + (tick - pace.tick) as f64 * self.tick * pace.speed
    }
    fn clock(&self, tick: i64) -> f64 {
        let pace = self.pace(tick);
        pace.clock + if pace.on { (tick - pace.tick) as f64 * self.tick * pace.speed } else { 0. }
    }
    /// Seconds that pass for the effect from this tick to the next one.
    pub fn step(&self, tick: i64) -> f64 {
        self.pace(tick).speed * self.tick
    }
    pub fn moment(&self, tick: i64) -> Moment {
        let tick = self.until.map_or(tick, |until| tick.min(until));
        Moment {
            clock: self.clock(tick).max(0.),
            distance: self.distance(tick),
            extra: extra(&self.emitter.bursts, tick),
        }
    }
    /// The latest tick at which its time was at most this.
    pub fn when(&self, time: f64, now: i64) -> i64 {
        let (mut low, mut high) = (self.begin, now);
        while low < high {
            let middle = low + (high - low + 1) / 2;
            if self.time(middle) <= time { low = middle } else { high = middle - 1 }
        }
        low
    }

    fn between<T>(&self, tick: i64, one: impl Fn(&Stay) -> T, two: impl Fn(&Stay, &Stay, f64) -> T) -> T {
        let after = self.stays.partition_point(|s| s.from <= tick);
        let stay = &self.stays[after.saturating_sub(1)];
        match self.stays.get(after) {
            Some(next) if after > 0 && tick > stay.to => {
                two(stay, next, (tick - stay.to) as f64 / (next.from - stay.to) as f64)
            }
            _ => one(stay),
        }
    }
    pub fn pose(&self, tick: i64) -> Pose {
        self.between(tick, |s| s.pose, |a, b, t| blend(&a.pose, &b.pose, t))
    }
    pub fn distance(&self, tick: i64) -> f64 {
        self.between(tick, |s| s.distance, |a, b, t| a.distance + (b.distance - a.distance) * t)
    }
    /// All places since a tick: the box around them, the fastest motion and whether it turned.
    pub fn places(&self, since: i64, now: i64) -> Places {
        let last = self.pose(now);
        let (mut low, mut high) = (last.origin, last.origin);
        let (mut fastest, mut turned) = (0f64, false);
        let mut later: Option<&Stay> = None;
        for stay in self.stays.iter().rev() {
            for i in 0..3 {
                low[i] = low[i].min(stay.pose.origin[i]);
                high[i] = high[i].max(stay.pose.origin[i]);
            }
            turned |= stay.pose.axes != last.axes;
            if let Some(later) = later {
                let way: f64 = (0..3).map(|i| (later.pose.origin[i] - stay.pose.origin[i]).powi(2)).sum();
                fastest = fastest.max(way.sqrt() / ((later.from - stay.to).max(1) as f64 * self.tick));
            }
            if stay.from < since {
                break;
            }
            later = Some(stay);
        }
        Places { low, high, fastest, turned }
    }
}
pub(crate) struct Places {
    pub low: [f64; 3],
    pub high: [f64; 3],
    pub fastest: f64,
    pub turned: bool,
}

pub(crate) fn blend(a: &Pose, b: &Pose, t: f64) -> Pose {
    let mix = |a: [f64; 3], b: [f64; 3]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
    Pose { axes: std::array::from_fn(|i| mix(a.axes[i], b.axes[i])), origin: mix(a.origin, b.origin) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(x: f64) -> Pose {
        Pose { origin: [x, 0., 0.], ..Pose::default() }
    }
    fn track(emitter: &Emitter, now: i64) -> Track {
        let mut world = agentengine_world::World::new();
        Track::new(world.spawn("a"), emitter.clone(), 0.5, at(0.), false, now, 1. / 60.)
    }
    #[test]
    fn time_goes_on_while_nothing_is_emitted() {
        let mut emitter = Emitter::new("fire", 100);
        let mut t = track(&emitter, 100);
        assert_eq!((t.begin, t.time(100)), (70, 0.5));
        emitter.on = false;
        t.follow(&emitter, at(0.), 130);
        (emitter.on, emitter.speed) = (true, 2.);
        t.follow(&emitter, at(0.), 160);
        assert!((t.moment(160).clock - 1.).abs() < 1e-9 && (t.time(160) - 1.5).abs() < 1e-9);
        assert!((t.moment(190).clock - 2.).abs() < 1e-9 && (t.time(190) - 2.5).abs() < 1e-9);
        assert_eq!((t.when(1.5, 500), t.when(2.501, 500), t.when(-1., 500)), (160, 190, 70));
        emitter.stop(190);
        t.follow(&emitter, at(0.), 191);
        assert_eq!(t.moment(400), t.moment(190));
    }
    #[test]
    fn it_remembers_where_it_was() {
        let emitter = Emitter::new("dust", 0);
        let mut t = track(&emitter, 0);
        for (tick, x) in [(1, 0.), (10, 0.), (11, 1.), (15, 5.), (16, 5.), (20, 5.)] {
            t.follow(&emitter, at(x), tick);
        }
        let x = |tick| t.pose(tick).origin[0];
        assert_eq!([x(-5), x(9), x(10), x(11), x(13), x(15), x(18), x(99)], [0., 0., 0., 1., 3., 5., 5., 5.]);
        assert_eq!((t.distance(13), t.distance(30)), (3., 5.));
        let places = t.places(12, 20);
        assert_eq!((places.low[0], places.high[0], places.turned), (1., 5., false));
        assert!((places.fastest - 60.).abs() < 1e-9);
        t.follow(&emitter, at(5.), 2000);
        t.forget_before(1500);
        assert_eq!(t.pose(1700).origin[0], 5.);
    }
}
