//! What a body does on top of its clips: other proportions, hips that turn to where it walks, aiming, and giving way
//! to a blow.
use crate::retarget::part;
use crate::skeleton::{Pose, Skeleton};
use crate::space::{self, By, between, turn};
use agentengine_core::{Quat, Transform3D, Vec3};
use agentengine_reflect::{Component, Reflect};

/// Other proportions for a figure with an [`Animator`](crate::Animator), compared to its model: `build = { head = 1.2,
/// legs = 0.9 }`. The feet stay on the ground, the steps fit, and all clips go on working.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Build {
    /// Of the whole figure.
    #[reflect(min = 0.1, max = 10)]
    pub height: f64,
    /// To the sides and to the front, of the whole figure.
    #[reflect(min = 0.1, max = 10)]
    pub width: f64,
    #[reflect(min = 0.1, max = 10)]
    pub head: f64,
    #[reflect(min = 0.1, max = 10)]
    pub arms: f64,
    #[reflect(min = 0.1, max = 10)]
    pub legs: f64,
}

impl Default for Build {
    fn default() -> Self {
        Self { height: 1.0, width: 1.0, head: 1.0, arms: 1.0, legs: 1.0 }
    }
}

impl Build {
    /// How much longer a step is.
    pub(crate) fn stride(&self) -> f64 {
        self.height * self.width * self.legs
    }
}

/// The bones that matter here, as far as their names tell.
#[derive(Clone, Debug, Default)]
pub(crate) struct Parts {
    pub hips: Option<usize>,
    /// From above the hips to where the arms begin.
    pub trunk: Vec<usize>,
    pub head: Option<usize>,
    pub arms: Vec<usize>,
    pub thighs: Vec<usize>,
}

impl Parts {
    pub fn of(skeleton: &Skeleton) -> Self {
        let both = |name: &str| -> Vec<usize> {
            [0, 1].into_iter().filter_map(|side| part(skeleton, name, Some(side))).collect()
        };
        let (hips, arms) = (part(skeleton, "hips", None), both("upper_arm"));
        let above = |bone: usize| std::iter::successors(Some(bone), |bone| skeleton.bones[*bone].parent).skip(1);
        let mut trunk = Vec::new();
        if let (Some(hips), &[a, b]) = (hips, &arms[..])
            && let Some(chest) = above(a).find(|bone| skeleton.is_below(b, *bone))
            && skeleton.is_below(chest, hips)
        {
            trunk = std::iter::once(chest).chain(above(chest)).take_while(|bone| *bone != hips).collect();
            trunk.reverse();
        }
        Self { hips, trunk, head: part(skeleton, "head", None), arms, thighs: both("thigh") }
    }

    /// Bend the trunk, and what hangs on it, by a rotation in the space of the model.
    pub fn bend(&self, skeleton: &Skeleton, by: Quat, pose: &mut Pose) {
        let part = between(Quat::IDENTITY, by, 1.0 / self.trunk.len().max(1) as f32);
        self.trunk.iter().for_each(|bone| pose.turn_bone(skeleton, *bone, part));
    }

    /// Turn the legs to the left by an angle in radians. The trunk goes on looking ahead.
    pub fn warp(&self, skeleton: &Skeleton, angle: f64, pose: &mut Pose) {
        let Some(hips) = self.hips.filter(|_| angle != 0.0 && !self.trunk.is_empty()) else { return };
        pose.turn_bone(skeleton, hips, Quat::from_axis_angle(Vec3::UP, angle));
        self.bend(skeleton, Quat::from_axis_angle(Vec3::UP, -angle), pose);
    }

    /// Give a pose other proportions. It stands on y = 0 as before.
    pub fn build(&self, skeleton: &Skeleton, build: &Build, pose: &mut Pose) {
        if let (Some(hips), false) = (self.hips, self.thighs.is_empty() || build.legs == 1.0) {
            // The legs grow at the hips, which come up by as much as the feet would go down.
            let high = self.thighs.iter().map(|bone| pose.position(skeleton, *bone).y).sum::<f32>();
            let up = high / self.thighs.len() as f32 * (build.legs - 1.0) as f32;
            let above =
                skeleton.bones[hips].parent.map_or(Transform3D::IDENTITY, |parent| pose.place(skeleton, parent));
            let at = above * pose.bones[hips].position + Vec3::new(0.0, up, 0.0);
            pose.bones[hips].position = above.affine_inverse() * at;
        }
        let head: Vec<usize> = self.head.into_iter().collect();
        for (bones, size) in [(&self.thighs, build.legs), (&self.arms, build.arms), (&head, build.head)] {
            bones.iter().for_each(|bone| pose.bones[*bone].scale = pose.bones[*bone].scale.by(size as f32));
        }
        let (wide, high) = ((build.width * build.height) as f32, build.height as f32);
        if (wide, high) == (1.0, 1.0) {
            return;
        }
        let grown = |v: Vec3| Vec3::new(v.x * wide, v.y * high, v.z * wide);
        for (_, own) in skeleton.bones.iter().zip(&mut pose.bones).filter(|(bone, _)| bone.parent.is_none()) {
            own.position = grown(own.position);
            // The size of a bone counts along its own axes, which may lie on their side.
            let along = |axis: Vec3| space::length(grown(turn(own.rotation, axis)));
            let size = Vec3::new(along(Vec3::RIGHT), along(Vec3::UP), along(Vec3::BACK));
            own.scale = space::times(own.scale, size);
        }
    }
}

/// How a figure gives way to a blow: it leans over like a spring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Sway {
    /// To where in the world, in radians.
    pub lean: Vec3,
    /// Radians per second.
    pub speed: Vec3,
}

/// Swings in a second, in radians, and how much of the swing is lost.
const SPRING: f32 = 15.0;
const LOSS: f32 = 0.55;
/// The speed of a lean by a blow with the strength 1. Its top is about 25 degrees.
const BLOW: f64 = 12.0;

impl Sway {
    pub fn push(&mut self, way: Vec3, strength: f64) {
        let way = space::direction(Vec3::new(way.x, 0.0, way.z), Vec3::ZERO);
        self.speed += way * (BLOW * strength);
    }

    /// Whether there is still something to see after this step.
    pub fn step(&mut self, seconds: f64) -> bool {
        // Two small steps, so that a slow tick does not shake it up.
        let part = seconds as f32 / 2.0;
        for _ in 0..2 {
            self.speed += (self.lean.by(-SPRING * SPRING) + self.speed.by(-2.0 * LOSS * SPRING)).by(part);
            self.lean += self.speed.by(part);
        }
        let size = space::length(self.lean);
        self.lean = self.lean.by((0.8 / size.max(1e-6)).min(1.0));
        size > 1e-3 || space::length(self.speed) > 1e-2
    }

    pub(crate) fn apply(&self, skeleton: &Skeleton, parts: &Parts, place: &Transform3D, pose: &mut Pose) {
        let whole = space::unit(place.basis.get_rotation_quaternion());
        let lean = turn(space::conjugate(whole), self.lean);
        let angle = space::length(lean);
        if angle < 1e-5 {
            return;
        }
        let axis = space::direction(Vec3::UP.cross(lean), Vec3::RIGHT);
        let by = Quat::from_axis_angle(axis, angle.into());
        parts.bend(skeleton, by, pose);
        if let Some(head) = parts.head {
            // It is heavy, and swings a little further.
            pose.turn_bone(skeleton, head, between(Quat::IDENTITY, by, 0.4));
        }
    }
}

#[test]
fn a_blow_swings_out() {
    let mut sway = Sway::default();
    sway.push(Vec3::new(2.0, 1.0, 0.0), 1.0);
    let mut highest = 0.0f32;
    let mut steps = 0;
    while sway.step(1.0 / 60.0) {
        highest = highest.max(sway.lean.x);
        steps += 1;
        assert!(steps < 90, "{sway:?}");
    }
    assert!((0.35..0.5).contains(&highest) && steps > 20, "{highest} after {steps}");
}
