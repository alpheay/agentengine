//! How long the arm of a camera can be before something solid is in the way.
use super::pose::{rotation, smooth};
use crate::physics::{Filter, Layers, Physics, Shape};
use agentengine_core::math::real;
use agentengine_core::{Quat, Vec3};
use agentengine_world::{Entity, Transform};

/// Kept between the ball around the eye and a wall, so that the next question does not begin inside of it.
const SKIN: f64 = 0.02;
/// So many seconds before an edge comes between, the arm begins to get shorter, and is that short a little before it.
const EARLY: f64 = 0.4;
const READY: f64 = 0.07;
/// So many metres in a second the arm gets shorter for a wall that it turns to, and is that short so many seconds
/// before. Between two narrow walls it would be thrown forward at the end of each turn otherwise.
const YIELDS: f64 = 6.;
const SOON: f64 = 0.12;
/// Degrees a second from which the camera counts as turning, for that. At twice as many it does all of it.
const TURNS: f64 = 15.;
/// How many moments of that time it looks at.
const MOMENTS: u32 = 8;
/// Seconds after which something thin has to be thin still.
const LATER: f64 = 0.06;
/// Degrees between two lines that tell how wide something is.
const STEP: f64 = 3.;
/// What takes less than this many lines, seen from the target, or is less wide, is thin: a post, a tree, a rope.
const THIN: usize = 5;
const NARROW: f64 = 0.6;
/// Something thin that is as near to the eye as this counts all the same: it would touch.
const TOUCH: f64 = 0.9;

pub struct Walls<'a> {
    pub physics: &'a Physics,
    pub filter: Filter,
    pub radius: f32,
    /// See the field of the rig.
    pub foresees: bool,
}

/// An arm that has no end yet: it goes back from beside a point.
#[derive(Clone, Copy)]
pub struct Arm {
    pub pivot: Vec3,
    pub side: f32,
    /// Yaw and pitch.
    pub aim: [f64; 2],
}

impl<'a> Walls<'a> {
    /// What stands still, but not the target itself.
    pub fn new(physics: &'a Physics, layers: &[String], radius: f32, target: Option<Entity>) -> Self {
        let layers = if layers.is_empty() { Layers::All } else { layers.to_vec().into() };
        let filter = Filter { without: target.into_iter().collect(), ..Filter::on(layers).still() };
        Self { physics, filter, radius, foresees: false }
    }

    /// How far the eye with its room gets on this way, in metres.
    pub fn reach(&self, from: Vec3, way: Vec3) -> f64 {
        let long = way.length();
        if long < 1e-5 {
            return long;
        }
        let ball = Shape::Ball { radius: self.radius };
        let get = |from: Vec3| {
            // A little farther, or it would stop now here and now there.
            let hit = self.physics.cast(&ball, &Transform::at(from), way * ((long + SKIN) / long), &self.filter);
            hit.map_or(long, |hit| (f64::from(hit.distance) - SKIN).clamp(0., long))
        };
        let far = get(from);
        // Straight at an edge the physics can miss it. A moment beside that it does not.
        if self.is_free(from + way * (far / long)) {
            far
        } else {
            far.min(get(from + Vec3::new(0.0031, 0.0023, 0.0017)))
        }
    }
    /// How far one can see.
    fn sees(&self, from: Vec3, way: Vec3, long: f64) -> f64 {
        self.physics.ray(from, way, long as f32, &self.filter).map_or(long, |hit| f64::from(hit.distance))
    }
    /// Whether an eye can be here.
    pub fn is_free(&self, at: Vec3) -> bool {
        self.physics.closest(at, self.radius * 0.9, &self.filter).is_none()
    }

    /// How far to the side the eye gets there, with a turned arm.
    pub fn beside(&self, pivot: Vec3, turned: Quat, side: f32) -> f32 {
        if side == 0. { 0. } else { side.signum() * self.reach(pivot, turned * Vec3::new(side, 0., 0.)) as f32 }
    }
    /// How far back it gets from there.
    pub fn behind(&self, pivot: Vec3, turned: Quat, side: f32, long: f64) -> f64 {
        self.reach(pivot + turned * Vec3::new(side, 0., 0.), turned * Vec3::new(0., 0., long as f32))
    }

    /// How long the arm should be at most, for an edge that will come between when all goes on as it does: it moves with
    /// `speed` and turns by `turns` degrees a second. Without that the picture jumps at every corner.
    pub fn comes(&self, now: Arm, long: f64, speed: Vec3, turns: [f64; 2]) -> f64 {
        let fast = speed.length();
        if fast < 0.05 && turns[0].abs().max(turns[1].abs()) < 1. {
            return long;
        }
        // Whoever walks to a wall beside the arm is stopped by it.
        let walks = if fast < 0.05 { 0. } else { self.reach(now.pivot, speed * EARLY) / fast };
        let then = |t: f64| {
            let (pivot, aim) =
                (now.pivot + speed * t.min(walks), [now.aim[0] + turns[0] * t, now.aim[1] + turns[1] * t]);
            let side = self.beside(pivot, rotation(aim[0], aim[1]), now.side);
            // It stays a little narrower than it has to, as the real one does most of the time.
            let less = if self.foresees { 0. } else { 0.05 };
            Arm { pivot, aim, side: side.signum() * (side.abs() - less).max(0.) }
        };
        let reach = |t: f64| {
            let Arm { pivot, side, aim: [yaw, pitch] } = then(t);
            self.behind(pivot, rotation(yaw, pitch), side, long)
        };
        // Whoever hardly looks around does not see it coming, and in a door it would only be too near.
        let yields = self.foresees && turns[0].abs() > TURNS;
        let mut limit = long;
        let mut last = (0., reach(0.));
        for moment in 1..=MOMENTS {
            let t = EARLY * f64::from(moment) / f64::from(MOMENTS);
            let next = (t, reach(t));
            if yields {
                // For the turn alone: on stairs the arm would get shorter and longer with each step.
                let (yaw, pitch) = (now.aim[0] + turns[0] * t, now.aim[1] + turns[1] * t);
                let hard = self.behind(now.pivot, rotation(yaw, pitch), now.side, long);
                let slow = 1. - smooth(turns[0].abs() / TURNS - 1.);
                limit = limit.min(hard + YIELDS * (t - SOON).max(0.) + long * slow);
            }
            // A wall that comes nearer is no edge, and the arm just gets shorter with it.
            let (mut near, mut far) = (last, next);
            last = next;
            for _ in 0..5 {
                if near.1 < far.1 + 0.3 {
                    break;
                }
                let half = (near.0 + far.0) * 0.5;
                let half = (half, reach(half));
                if half.1 - far.1 < near.1 - half.1 { far = half } else { near = half }
            }
            if near.1 < far.1 + 0.3 {
                continue;
            }
            // The end of a wall looks like a post at first. A moment later it does not.
            let later = far.0 + LATER;
            let thin = |t: f64, hard: f64| hard >= long || self.is_thin(then(t), hard, long);
            if !(thin(far.0, far.1) && (!self.foresees || thin(later, reach(later)))) {
                limit = limit.min(far.1 + (long - far.1) * smooth((far.0 - READY) / (EARLY - READY)));
            }
        }
        limit
    }

    /// Whether what stops the arm after `hard` metres is only a post or a beam, and one can look past it.
    pub fn is_thin(&self, Arm { pivot, side, aim: [yaw, pitch] }: Arm, hard: f64, long: f64) -> bool {
        let from = pivot + rotation(yaw, pitch) * Vec3::new(side, 0., 0.);
        let far = hard + f64::from(self.radius);
        let lines = |wide: f64| (real::atan(wide / far).to_degrees() / STEP).ceil() as usize;
        // A little wider than the ball that has touched it.
        let (ball, thin) = (lines(self.radius.into()) + 1, lines(NARROW).max(THIN));
        let count = (ball + thin) as i32;
        // A post is thin from left to right, and a beam up and down.
        [true, false].into_iter().any(|level| {
            let along = |i: i32| {
                let angle = f64::from(i) * STEP;
                let turned = if level { rotation(yaw + angle, pitch) } else { rotation(yaw, pitch + angle) };
                let seen = self.sees(from, turned * Vec3::new(0., 0., 1.), long);
                // Along the arm, so that all of a wall behind the eye is equally far away.
                if seen < long { seen * real::cos(angle.to_radians()) } else { long }
            };
            let seen: Vec<f64> = (-count..=count).map(along).collect();
            let far = |seen: &[f64]| seen[thin..=thin + 2 * ball].iter().all(|seen| *seen > hard + 0.3);
            // What these lines do not even see is none of their business.
            !far(&seen) && far(&without_thin(&seen, thin, long))
        })
    }

    /// Where the eye really can be: how far to the side, and how far back. `past` lets it look past something thin.
    pub fn settle(&self, pivot: Vec3, turned: Quat, [side, arm]: [f32; 2], past: bool) -> [f32; 2] {
        let side = self.beside(pivot, turned, side);
        let (from, back) = (pivot + turned * Vec3::new(side, 0., 0.), turned * Vec3::new(0., 0., 1.));
        let long = f64::from(arm);
        let hard = self.behind(pivot, turned, side, long);
        // Nothing may be between, or only something thin. Then the ball is too thick, and the eye is not.
        let seen = hard >= long || (past || self.sees(from, back, long) >= long) && self.is_free(from + back * long);
        [side, if seen { arm } else { hard as f32 }]
    }
}

/// Fill every gap between two lines that see far with what is seen beside it, if it is less than `thin` lines wide.
fn without_thin(seen: &[f64], thin: usize, long: f64) -> Vec<f64> {
    // The farthest around, then the nearest of these.
    let over = |list: &[f64], pick: fn(f64, f64) -> f64, start: f64, back: usize, ahead: usize| -> Vec<f64> {
        let one = |i: usize| {
            let part = &list[i.saturating_sub(back)..(i + ahead + 1).min(list.len())];
            // Nobody knows what is beyond the last line.
            let ends = i < back || i + ahead >= list.len();
            part.iter().copied().fold(if ends { long } else { start }, pick)
        };
        (0..list.len()).map(one).collect()
    };
    let far = over(seen, f64::max, 0., thin / 2, thin - thin / 2);
    let near = over(&far, f64::min, long, thin - thin / 2, thin / 2);
    near.iter().zip(seen).map(|(near, seen)| if *seen > long - TOUCH { *seen } else { near.max(*seen) }).collect()
}

#[test]
fn thin_things_are_told_from_walls() {
    let post = [3., 3., 3., 1., 1., 1., 3., 3., 3., 3., 3., 3., 3.];
    assert_eq!(without_thin(&post, THIN, 3.), [3.; 13]);
    let near_the_eye = [3., 3., 3., 3., 3., 3., 2.5, 3., 3., 3., 3., 3., 3.];
    assert_eq!(without_thin(&near_the_eye, THIN, 3.), near_the_eye);
    let wall = [3., 3., 3., 1., 1., 1., 1., 1., 1., 1., 1., 1., 1.];
    assert_eq!(without_thin(&wall, THIN, 3.)[3..7], [1.; 4]);
}
