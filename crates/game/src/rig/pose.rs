//! How a camera stands, in numbers that can be mixed.
use crate::look::Camera;
use crate::view::Eye;
use agentengine_core::math::real;
use agentengine_core::math::scalar::wrapf;
use agentengine_core::{Basis, Quat, Transform3D, Vec3};
use agentengine_reflect::Reflect;

/// A camera on an arm: it stands behind a point and looks past it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Pose {
    /// What the arm turns around.
    pub pivot: Vec3,
    /// Degrees to the left and up.
    pub yaw: f32,
    pub pitch: f32,
    /// How far the eye is behind the pivot and to the right of it.
    pub arm: f32,
    pub side: f32,
    /// Degrees from top to bottom, or metres without perspective.
    pub lens: f32,
    /// What shaking, a kick and steps add: to the right, up and back, and degrees up, to the left and around.
    pub shift: Vec3,
    pub tilt: Vec3,
}

pub fn rotation(yaw: f64, pitch: f64) -> Quat {
    Quat::from_axis_angle(Vec3::UP, yaw.to_radians()) * Quat::from_axis_angle(Vec3::RIGHT, pitch.to_radians())
}
/// Yaw and pitch of something that looks along -Z.
pub fn angles(basis: Basis) -> [f32; 2] {
    let back = basis.z().normalized();
    let flat = real::sqrt(back.x() * back.x() + back.z() * back.z());
    // Straight up or down, the upper edge of the picture tells the direction.
    let up = basis.y() * back.y().signum();
    let yaw = if flat > 1e-4 { real::atan2(back.x(), back.z()) } else { real::atan2(up.x(), up.z()) };
    [yaw.to_degrees() as f32, real::atan2(-back.y(), flat).to_degrees() as f32]
}

impl Pose {
    /// Every number of two poses. The yaw of the first is moved next to the other, the short way around.
    pub fn with(self, other: Self, mix: impl Fn(f64, f64) -> f64) -> Self {
        let one = |a: f32, b: f32| mix(a.into(), b.into()) as f32;
        let all = |a: Vec3, b: Vec3| Vec3::new(one(a.x, b.x), one(a.y, b.y), one(a.z, b.z));
        let yaw = f64::from(other.yaw) + wrapf(f64::from(self.yaw) - f64::from(other.yaw), -180., 180.);
        Self {
            pivot: all(self.pivot, other.pivot),
            yaw: mix(yaw, other.yaw.into()) as f32,
            pitch: one(self.pitch, other.pitch),
            arm: one(self.arm, other.arm),
            side: one(self.side, other.side),
            lens: one(self.lens, other.lens),
            shift: all(self.shift, other.shift),
            tilt: all(self.tilt, other.tilt),
        }
    }
    /// From this one, 0, to the next one, 1.
    pub fn between(self, next: Self, weight: f64) -> Self {
        if weight >= 1. { next } else { self.with(next, |a, b| a + (b - a) * weight) }
    }

    pub fn rotation(&self) -> Quat {
        rotation(self.yaw.into(), self.pitch.into())
    }
    /// The eye, without what shakes it.
    pub fn place(&self) -> Transform3D {
        let turned = self.rotation();
        Transform3D { basis: Basis::from(turned), origin: self.pivot + turned * Vec3::new(self.side, 0., self.arm) }
    }
    pub fn eye(&self, lens: &Camera) -> Eye {
        let mut place = self.place();
        if self.shift != Vec3::ZERO {
            place.origin += place.basis * self.shift;
        }
        if self.tilt != Vec3::ZERO {
            let turn = |axis: Vec3, degrees: f64| Quat::from_axis_angle(axis, degrees.to_radians());
            let back = Vec3::new(0., 0., 1.);
            let tilt = rotation(self.tilt.y(), self.tilt.x()) * turn(back, self.tilt.z());
            place.basis *= Basis::from(tilt);
        }
        let mut lens = *lens;
        match &mut lens.ortho {
            Some(height) => *height = self.lens,
            None => lens.fov = self.lens,
        }
        Eye { place, lens }
    }
}

/// The way from the camera before: what is left of it gets smaller, and begins as fast as the picture moved.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Blend {
    /// How far the picture was from where it goes, and how fast that changed, for each second.
    pub rest: Pose,
    pub speed: Pose,
    pub past: f32,
    pub all: f32,
    /// One of the two goes through walls, and so does the way.
    pub through: bool,
}

impl Blend {
    /// What is seen at this moment of the way.
    pub fn on(&self, to: Pose) -> Pose {
        let all = f64::from(self.all.max(1e-3));
        let t = (f64::from(self.past) / all).min(1.);
        let (far, fast) = ((2. * t - 3.) * t * t + 1., ((t - 2.) * t + 1.) * t * all);
        let left = |rest: f64, speed: f64| {
            // It never goes back farther than it has come.
            let most = 3. * rest.abs() / all;
            rest * far + speed.clamp(-most, most) * fast
        };
        // This yaw is a difference, which goes the way that it has and not the short one.
        let yaw = left(self.rest.yaw.into(), self.speed.yaw.into());
        let rest = Pose { yaw: 0., ..self.rest }.with(Pose { yaw: 0., ..self.speed }, left);
        Pose { yaw: (f64::from(to.yaw) + yaw) as f32, ..to.with(Pose { yaw: to.yaw, ..rest }, |to, rest| to + rest) }
    }
}

/// Critically damped: as fast as it can be without going past the goal. It is about `lag` seconds behind a goal that
/// moves evenly. Exact, so that it does not depend on how long a step is.
pub fn spring(at: &mut f32, speed: &mut f32, goal: f64, lag: f64, seconds: f64) {
    let (now, fast) = (f64::from(*at), f64::from(*speed));
    if lag < 1e-3 {
        (*at, *speed) = (goal as f32, ((goal - now) / seconds) as f32);
        return;
    }
    let pull = 2. / lag;
    let (away, left) = (now - goal, real::exp(-pull * seconds));
    let push = (fast + pull * away) * seconds;
    *at = (goal + (away + push) * left) as f32;
    *speed = ((fast - pull * push) * left) as f32;
}
/// Along the ground and up have a lag of their own.
pub fn spring3(at: &mut Vec3, speed: &mut Vec3, goal: Vec3, [flat, up]: [f64; 2], seconds: f64) {
    spring(&mut at.x, &mut speed.x, goal.x(), flat, seconds);
    spring(&mut at.y, &mut speed.y, goal.y(), up, seconds);
    spring(&mut at.z, &mut speed.z, goal.z(), flat, seconds);
}
/// From 0 to 1, slowly at both ends.
pub fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
