//! Feet that stand on uneven ground.
use crate::animator::Animator;
use crate::ik::limb;
use crate::library::Library;
use crate::rig::{Foot, Rig};
use crate::skeleton::Pose;
use crate::space::{self, between, turn, turn_to};
use agentengine_core::math::real;
use agentengine_core::{Quat, Transform3D, Vec3};
use agentengine_reflect::{Component, Reflect};
use agentengine_world::{Entity, World};

/// Lets a figure with an [`Animator`] put its feet on slopes and stairs. Somebody has to call [`plant_feet`]
/// in each step; `step.physics` of `agentengine-game` does.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Feet {
    /// How far a foot goes up or down to find the ground, in metres.
    #[reflect(min = 0)]
    pub reach: f64,
    /// How far the body has come down, so that the lower foot gets there.
    pub hips: f64,
    pub left: Sole,
    pub right: Sole,
}

/// The ground below a foot.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Sole {
    /// Metres above the ground on which the entity stands.
    pub lift: f64,
    pub normal: Vec3,
}

impl Default for Sole {
    fn default() -> Self {
        Self { lift: 0.0, normal: Vec3::UP }
    }
}

impl Default for Feet {
    fn default() -> Self {
        Self { reach: 0.4, hips: 0.0, left: Sole::default(), right: Sole::default() }
    }
}

/// Look for the ground below every figure with [`Feet`]. Call it after [`crate::animate`].
///
/// `ground(entity, from, depth)` looks straight down from a point, at most `depth` metres, and gives the first
/// point that is hit and the normal there. It should not hit the figure itself.
pub fn plant_feet(
    world: &mut World,
    library: &Library,
    seconds: f64,
    mut ground: impl FnMut(Entity, Vec3, f64) -> Option<(Vec3, Vec3)>,
) {
    for entity in world.having::<(&Animator, &Feet)>() {
        let (Some(animator), Some(feet)) = (world.get::<Animator>(entity), world.get::<Feet>(entity)) else { continue };
        let Ok(machine) = library.machine(&animator.model, &animator.graph) else { continue };
        let Some(soles) = machine.rig.feet else { continue };
        let place = world.global(entity);
        // Where the feet would be on flat ground.
        let pose = machine.pose(animator, None, &place);
        let reach = feet.reach.max(0.0);
        let mut look = |at: Vec3| {
            let from = Vec3::new(at.x, place.origin.y + reach as f32, at.z);
            let (point, normal) = ground(entity, from, 2.0 * reach)?;
            let normal = space::direction(normal, Vec3::UP);
            // A wall is no ground.
            (normal.y > 0.5).then(|| (f64::from(point.y - place.origin.y), normal))
        };
        // Who jumps or falls does not stretch the legs to the ground.
        let stands = look(place.origin).is_some_and(|(height, _)| height > -0.15);
        let mut found = soles.map(|foot| {
            let at = place * pose.position(&machine.rig.skeleton, foot.toe);
            look(at).filter(|_| stands).unwrap_or((0.0, Vec3::UP))
        });
        // Over an edge one foot finds nothing. It does not go down further than the leg can.
        found.iter_mut().for_each(|(height, _)| *height = height.clamp(-reach, reach));

        let Some(feet) = world.get_mut::<Feet>(entity) else { continue };
        let near = |rate: f64| 1.0 - real::exp(-seconds * rate);
        for (sole, (height, normal)) in [&mut feet.left, &mut feet.right].into_iter().zip(found) {
            sole.lift += (height - sole.lift) * near(18.0);
            sole.normal = space::direction(sole.normal.lerp(normal, near(18.0)), Vec3::UP);
        }
        let lowest = found[0].0.min(found[1].0).min(0.0);
        feet.hips += (lowest - feet.hips) * near(10.0);
    }
}

/// Lower the body and bend the legs so that the soles are on the ground.
pub(crate) fn stand(rig: &Rig, feet: &Feet, place: &Transform3D, pose: &mut Pose) {
    let Some(soles) = rig.feet else { return };
    if feet.hips == 0.0 && feet.left == Sole::default() && feet.right == Sole::default() {
        return;
    }
    let skeleton = &rig.skeleton;
    let whole = space::unit(place.basis.get_rotation_quaternion());
    let size = space::length(place.basis.column(1)).max(1e-6);
    let before = soles.map(|foot| pose.position(skeleton, foot.ankle));
    let arms = soles.map(|foot| pose.position(skeleton, foot.toe) - pose.position(skeleton, foot.ankle));
    let headings = soles.map(|foot| pose.heading(skeleton, Some(foot.ankle)));
    let heights = soles.map(|Foot { ankle, .. }| pose.position(skeleton, ankle).y - rest_height(rig, ankle, pose));

    // The hips are where both legs meet.
    let hips = {
        let above = |bone: usize| std::iter::successors(Some(bone), |bone| skeleton.bones[*bone].parent);
        above(soles[0].ankle).find(|bone| skeleton.is_below(soles[1].ankle, *bone))
    };
    if let Some(hips) = hips {
        let parent = skeleton.bones[hips].parent.map_or(Transform3D::IDENTITY, |bone| pose.place(skeleton, bone));
        let at = parent * pose.bones[hips].position + Vec3::new(0.0, feet.hips as f32 / size, 0.0);
        pose.bones[hips].position = parent.affine_inverse() * at;
    }
    for (i, sole) in [feet.left, feet.right].into_iter().enumerate() {
        // A foot in the air is not laid onto the slope.
        let down = 1.0 - (heights[i] * size / 0.15).clamp(0.0, 1.0);
        let normal = turn(space::conjugate(whole), sole.normal);
        let tilt = between(Quat::IDENTITY, turn_to(Vec3::UP, normal), down);
        // The ground was found below the toes, so the foot turns about them. About the ankle it would sink in.
        let turned = arms[i] - turn(tilt, arms[i]);
        let target = before[i] + turned + Vec3::new(0.0, sole.lift as f32 / size, 0.0);
        limb(skeleton, soles[i].ankle, target, None, 1.0, pose);
        let now = pose.heading(skeleton, Some(soles[i].ankle));
        pose.turn_bone(skeleton, soles[i].ankle, tilt * headings[i] * space::conjugate(now));
    }
}

/// How high the ankle is when the foot stands flat, in the size that the pose has.
fn rest_height(rig: &Rig, ankle: usize, pose: &Pose) -> f32 {
    let skeleton = &rig.skeleton;
    let root = std::iter::successors(Some(ankle), |bone| skeleton.bones[*bone].parent).last().unwrap_or(ankle);
    let scale = pose.bones[root].scale.y / skeleton.rest.bones[root].scale.y;
    skeleton.rest.position(skeleton, ankle).y * scale
}
