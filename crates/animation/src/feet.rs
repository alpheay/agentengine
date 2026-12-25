//! Feet that stand on uneven ground.
use crate::animator::Animator;
use crate::ik::limb;
use crate::library::{Library, Own};
use crate::rig::{Foot, Rig};
use crate::skeleton::Pose;
use crate::space::{self, By, between, turn, turn_to};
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
    /// The other two of an animal on four legs, in front of the first two or behind them. The bones in front have `fore`
    /// or `front` in their names, such as `forefoot.l` beside `foot.l`.
    #[reflect(added)]
    pub other_left: Sole,
    #[reflect(added)]
    pub other_right: Sole,
    /// How far the body of an animal on four legs is tilted because the ground is, in radians. Above 0 it looks up.
    #[reflect(added)]
    pub pitch: f64,
    /// A foot that stands stays where it is in the world while the body goes on, turns or stops, and catches up with a
    /// step of its own. Without it a figure that turns on the spot slides over the ground.
    #[reflect(added)]
    pub stay: bool,
    /// Where the figure was in the last step.
    #[reflect(added, memory)]
    pub was: Option<Vec3>,
}

/// The ground below a foot.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Sole {
    /// Metres above the ground on which the entity stands.
    pub lift: f64,
    pub normal: Vec3,
    /// How far the foot is from where the clip has it, in the world, because it stays where it stands.
    #[reflect(added)]
    pub away: Vec3,
    /// The same for its direction, in radians to the left.
    #[reflect(added)]
    pub turned: f64,
    /// It carries the figure.
    #[reflect(added)]
    pub stands: bool,
    /// How much of a step to catch up is done, or 0.
    #[reflect(added)]
    pub step: f64,
    /// Where the clip had the toes in the last step, and their direction.
    #[reflect(added, memory)]
    pub toe: Vec3,
    #[reflect(added, memory)]
    pub heading: f64,
}

impl Default for Sole {
    fn default() -> Self {
        Self {
            lift: 0.0,
            normal: Vec3::UP,
            away: Vec3::ZERO,
            turned: 0.0,
            stands: false,
            step: 0.0,
            toe: Vec3::ZERO,
            heading: 0.0,
        }
    }
}

impl Default for Feet {
    fn default() -> Self {
        let sole = Sole::default();
        Self {
            reach: 0.4,
            hips: 0.0,
            left: sole,
            right: sole,
            other_left: sole,
            other_right: sole,
            pitch: 0.0,
            stay: false,
            was: None,
        }
    }
}

impl Feet {
    fn soles(&self) -> [Sole; 4] {
        [self.left, self.right, self.other_left, self.other_right]
    }

    fn soles_mut(&mut self) -> [&mut Sole; 4] {
        [&mut self.left, &mut self.right, &mut self.other_left, &mut self.other_right]
    }
}

/// What is below a foot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor {
    pub point: Vec3,
    pub normal: Vec3,
    /// How far this point went since the last step, on a lift or a ship. A foot with `stay` goes along.
    pub moved: Vec3,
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
    plant_feet_on(world, library, seconds, |entity, from, depth| {
        ground(entity, from, depth).map(|(point, normal)| Floor { point, normal, moved: Vec3::ZERO })
    });
}

/// The same with ground that can move, such as a lift.
pub fn plant_feet_on(
    world: &mut World,
    library: &Library,
    seconds: f64,
    mut ground: impl FnMut(Entity, Vec3, f64) -> Option<Floor>,
) {
    for entity in world.having::<(&Animator, &Feet)>() {
        let (Some(animator), Some(feet)) = (world.get::<Animator>(entity), world.get::<Feet>(entity)) else { continue };
        let Ok(machine) = library.machine(&animator.model, &animator.graph) else { continue };
        let soles: Vec<Foot> = machine.rig.all_feet().collect();
        if soles.is_empty() {
            continue;
        }
        // Where the feet would be on flat ground.
        let own = Own { feet: None, ..Own::of(world, entity) };
        let pose = machine.pose(animator, &own);
        let (place, legs) = (own.place, own.build.map_or(1.0, |build| build.legs));
        let away = feet.soles().map(|sole| Vec3::new(sole.away.x, 0.0, sole.away.z));
        let reach = feet.reach.max(0.0);
        let mut look = |at: Vec3| {
            let from = Vec3::new(at.x, place.origin.y + reach as f32, at.z);
            let Floor { point, normal, moved } = ground(entity, from, 2.0 * reach)?;
            let normal = space::direction(normal, Vec3::UP);
            // A wall is no ground.
            (normal.y > 0.5).then(|| (f64::from(point.y - place.origin.y), normal, moved))
        };
        // Who jumps or falls does not stretch the legs to the ground.
        let here = look(place.origin).filter(|(height, ..)| *height > -0.15);
        let (stands, carried) = (here.is_some(), here.map_or(Vec3::ZERO, |(.., moved)| moved));
        let toes: Vec<Vec3> = soles.iter().map(|foot| place * pose.position(&machine.rig.skeleton, foot.toe)).collect();
        let below =
            |(toe, away): (&Vec3, &Vec3)| look(*toe + *away).filter(|_| stands).unwrap_or((0.0, Vec3::UP, carried));
        let mut found: Vec<(f64, Vec3, Vec3)> = toes.iter().zip(&away).map(below).collect();
        // Over an edge one foot finds nothing. It does not go down further than the leg can.
        found.iter_mut().for_each(|(height, ..)| *height = height.clamp(-reach, reach));

        let whole = space::unit(place.basis.get_rotation_quaternion());
        // The line below an animal on four legs, from its hind feet to its front feet.
        let ahead = |toe: Vec3| f64::from(space::dot(toe - place.origin, turn(whole, Vec3::FORWARD)));
        let mut pitch = 0.0;
        if let (&[a, b, c, d], &[(e, ..), (f, ..), (g, ..), (h, ..)]) = (&toes[..], &found[..]) {
            let way = ahead(c) + ahead(d) - ahead(a) - ahead(b);
            let up = (g + h - e - f) * way.signum();
            pitch = real::atan2(up, way.abs().max(1e-3)).clamp(-STEEP, STEEP);
        }

        let gait = |pair: usize| {
            let size = f64::from(space::length(place.basis.column(1)));
            let leg = size * f64::from(leg_height(&machine.rig, soles[pair].ankle, legs, &pose)).max(1e-3);
            let clip = [pair, pair + 1].map(|i| Clipped {
                toe: toes[i],
                moved: found[i].2,
                heading: {
                    let bone = Some(soles[i].ankle);
                    let rest = machine.rig.skeleton.rest.heading(&machine.rig.skeleton, bone);
                    let turned = pose.heading(&machine.rig.skeleton, bone) * space::conjugate(rest);
                    let front = turn(whole * turned, Vec3::FORWARD);
                    real::atan2(-front.x(), -front.z())
                },
                height: size
                    * f64::from(
                        pose.position(&machine.rig.skeleton, soles[i].toe).y
                            - rest_height(&machine.rig, soles[i].toe, legs, &pose),
                    ),
            });
            let way = feet.was.map_or(Vec3::ZERO, |was| place.origin - was - carried);
            Gait {
                clip,
                leg,
                stands,
                speed: (way.x() * way.x() + way.z() * way.z()).sqrt() / seconds.max(1e-6),
                seconds,
            }
        };
        let gaits = feet.stay.then(|| (0..soles.len()).step_by(2).map(gait).collect::<Vec<_>>());
        let slope = real::sin(pitch) / real::cos(pitch);
        // The feet that have the lowest ground, compared to that line, decide how far the body comes down.
        let lowest =
            found.iter().zip(&toes).map(|((height, ..), toe)| height - slope * ahead(*toe)).fold(0.0, f64::min);

        let Some(feet) = world.get_mut::<Feet>(entity) else { continue };
        if let Some(gaits) = gaits {
            let [a, b, c, d] = feet.soles_mut();
            gaits.iter().zip([[a, b], [c, d]]).for_each(|(gait, pair)| gait.settle(pair));
            feet.was = Some(place.origin);
        }
        let near = |rate: f64| 1.0 - real::exp(-seconds * rate);
        for (sole, (height, normal, _)) in feet.soles_mut().into_iter().zip(found) {
            sole.lift += (height - sole.lift) * near(18.0);
            sole.normal = space::direction(sole.normal.lerp(normal, near(18.0)), Vec3::UP);
        }
        feet.hips += (lowest - feet.hips) * near(10.0);
        feet.pitch += (pitch - feet.pitch) * near(10.0);
    }
}

/// An animal does not stand up on its hind legs in front of a step. In radians.
const STEEP: f64 = 0.7;

/// Where a foot is, for whoever measures whether it slides or sinks in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footing {
    /// The toes in the world, or the ankle of a foot without any.
    pub toe: Vec3,
    /// Where the ground would be if the foot stood on it flat.
    pub sole: Vec3,
}

/// Where the feet of a figure at `place` are in this pose, left and right, and then the other two of an animal on four
/// legs. `legs` is that of its [`Build`](crate::Build), else 1. Empty for a model without feet.
pub fn footing(rig: &Rig, legs: f64, pose: &Pose, place: &Transform3D) -> Vec<Footing> {
    let of = |Foot { ankle, toe }: Foot| {
        let at = |bone: usize| {
            let own = pose.position(&rig.skeleton, bone);
            (*place * own, *place * Vec3::new(own.x, own.y - rest_height(rig, bone, legs, pose), own.z))
        };
        // On its toes or on its heel: what is lower carries the body.
        let ((point, toe), (_, heel)) = (at(toe), at(ankle));
        Footing { toe: point, sole: if heel.y < toe.y { heel } else { toe } }
    };
    rig.all_feet().map(of).collect()
}

/// Where a clip has a foot in the world.
struct Clipped {
    toe: Vec3,
    /// How far the ground below it went since the last step.
    moved: Vec3,
    /// In radians to the left.
    heading: f64,
    /// Of the toes above where they are when the figure stands, in metres.
    height: f64,
}

/// What decides whether a foot stays.
struct Gait {
    clip: [Clipped; 2],
    /// The length of a leg in metres. A child makes smaller steps.
    leg: f64,
    /// Whether the figure is on the ground at all.
    stands: bool,
    /// Of the figure over the ground, in metres per second.
    speed: f64,
    seconds: f64,
}

/// How long a step to catch up takes, in seconds.
const CATCH_UP: f64 = 0.24;

/// An angle between -180 and 180 degrees, in radians.
fn wrapped(angle: f64) -> f64 {
    (angle + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

impl Gait {
    fn settle(&self, soles: [&mut Sole; 2]) {
        let walks = self.speed > 0.45 * self.leg;
        // A foot goes up before it goes on.
        let ease = |part: f64| {
            let part = ((part - 0.12) / 0.76).clamp(0.0, 1.0);
            part * part * (3.0 - 2.0 * part)
        };
        // How badly a foot stands, where 1 is as far as it may.
        let mut need = [0.0; 2];
        let mut soles = soles;
        for ((sole, clip), need) in soles.iter_mut().zip(&self.clip).zip(&mut need) {
            let low = self.stands && clip.height < self.leg * if sole.stands { 0.08 } else { 0.05 };
            if sole.step > 0.0 && !walks && self.stands {
                let part = (sole.step + self.seconds / CATCH_UP).min(1.0);
                let left = (1.0 - ease(part)) / (1.0 - ease(sole.step)).max(1e-9);
                sole.away = Vec3::new(sole.away.x, 0.0, sole.away.z).by(left as f32);
                sole.away.y = (0.28 * self.leg * part * (1.0 - part)) as f32;
                sole.turned *= left;
                sole.step = if part >= 1.0 { 0.0 } else { part };
                sole.stands = part >= 1.0;
            } else if sole.stands && low {
                // The same place on the ground as before.
                let away = sole.toe + sole.away + clip.moved - clip.toe;
                sole.away = Vec3::new(away.x, 0.0, away.z);
                sole.turned = wrapped(sole.heading + sole.turned - clip.heading);
                let gap = f64::from(space::length(sole.away)) / self.leg;
                *need = (gap / if walks { 0.45 } else { 0.15 }).max(sole.turned.abs() / if walks { 1.0 } else { 0.5 });
                // A body that is somewhere else at once did not walk there.
                if walks && *need > 1.0 || gap > 1.2 {
                    (sole.stands, *need) = (false, 0.0);
                }
            } else {
                let left = real::exp(-self.seconds / 0.06);
                sole.away = if space::length(sole.away) > 1e-4 { sole.away.by(left as f32) } else { Vec3::ZERO };
                sole.turned *= left;
                sole.step = 0.0;
                sole.stands = low;
            }
            sole.toe = clip.toe;
            sole.heading = clip.heading;
        }
        // One foot after the other, unless the body turns too quickly for that.
        let busy = soles.iter().any(|sole| sole.step > 0.0);
        let first = usize::from(need[1] > need[0]);
        for (i, sole) in soles.into_iter().enumerate() {
            if !walks && need[i] > 1.0 && (need[i] > 2.4 || !busy && i == first) {
                sole.step = 1e-3;
            }
        }
    }
}

/// How high the hip joint is when the figure stands.
fn leg_height(rig: &Rig, ankle: usize, legs: f64, pose: &Pose) -> f32 {
    let above = |bone: usize| rig.skeleton.bones[bone].parent;
    let hip = above(ankle).and_then(above).unwrap_or(ankle);
    rest_height(rig, hip, legs, pose)
}

/// Lower the body and bend the legs so that the soles are on the ground. The legs may be longer than in the model.
pub(crate) fn stand(rig: &Rig, feet: &Feet, legs: f64, place: &Transform3D, pose: &mut Pose) {
    let soles: Vec<Foot> = rig.all_feet().collect();
    let Some(first) = soles.first() else { return };
    if feet.hips == 0.0 && feet.pitch == 0.0 && feet.soles().iter().all(|sole| *sole == Sole::default()) {
        return;
    }
    let skeleton = &rig.skeleton;
    let whole = space::unit(place.basis.get_rotation_quaternion());
    let size = space::length(place.basis.column(1)).max(1e-6);
    let goal = |(Foot { ankle, toe }, sole): (&Foot, Sole)| {
        let at = pose.position(skeleton, *ankle);
        // A foot in the air is not laid onto the slope.
        let height = at.y - rest_height(rig, *ankle, legs, pose);
        let down = 1.0 - (height * size / 0.15).clamp(0.0, 1.0);
        let normal = turn(space::conjugate(whole), sole.normal);
        let mut tilt = between(Quat::IDENTITY, turn_to(Vec3::UP, normal), down);
        if sole.turned != 0.0 {
            tilt = space::unit(tilt * Quat::from_axis_angle(Vec3::UP, sole.turned));
        }
        // The ground was found below the toes, so the foot turns about them. About the ankle it would sink in.
        let arm = pose.position(skeleton, *toe) - at;
        let turned = arm - turn(tilt, arm);
        let mut target = at + turned + Vec3::new(0.0, sole.lift as f32 / size, 0.0);
        if sole.away != Vec3::ZERO {
            target += turn(space::conjugate(whole), sole.away).by(1.0 / size);
        }
        Planted { ankle: *ankle, target, heading: tilt * pose.heading(skeleton, Some(*ankle)), down }
    };
    let goals: Vec<Planted> = soles.iter().zip(feet.soles()).map(goal).collect();

    // The hips are where all legs meet.
    let hips = {
        let above = |bone: usize| std::iter::successors(Some(bone), |bone| skeleton.bones[*bone].parent);
        above(first.ankle).find(|bone| soles[1..].iter().all(|foot| skeleton.is_below(foot.ankle, *bone)))
    };
    if let Some(hips) = hips {
        let parent = skeleton.bones[hips].parent.map_or(Transform3D::IDENTITY, |bone| pose.place(skeleton, bone));
        let mut at = parent * pose.bones[hips].position;
        if feet.pitch != 0.0 {
            // About its middle, so that the legs stay upright below it.
            let tilt = Quat::from_axis_angle(Vec3::RIGHT, feet.pitch);
            pose.turn_bone(skeleton, hips, tilt);
            let middle = Vec3::new(0.0, at.y, 0.0);
            at = middle + turn(tilt, at - middle);
        }
        at += Vec3::new(0.0, feet.hips as f32 / size, 0.0);
        pose.bones[hips].position = parent.affine_inverse() * at;
        if goals.len() > 2 {
            // The front legs of a horse are nearly straight, so the body comes down until all feet can stand.
            let short = goals.iter().map(|goal| goal.down * too_short(rig, goal, pose)).fold(0.0, f32::max);
            pose.bones[hips].position = parent.affine_inverse() * (at - Vec3::new(0.0, short, 0.0));
        }
    }
    for Planted { ankle, target, heading, .. } in goals {
        limb(skeleton, ankle, target, None, 1.0, pose);
        let now = pose.heading(skeleton, Some(ankle));
        pose.turn_bone(skeleton, ankle, heading * space::conjugate(now));
    }
}

/// Where a foot goes, in the space of the model.
struct Planted {
    ankle: usize,
    target: Vec3,
    heading: Quat,
    /// From 0 in the air to 1 on the ground.
    down: f32,
}

/// How far a hip has to come down so that its foot gets where it should be.
fn too_short(rig: &Rig, goal: &Planted, pose: &Pose) -> f32 {
    let above = |bone: usize| rig.skeleton.bones[bone].parent;
    let Some((lower, upper)) = above(goal.ankle).and_then(|lower| Some((lower, above(lower)?))) else { return 0.0 };
    let [hip, knee, ankle] = [upper, lower, goal.ankle].map(|bone| pose.position(&rig.skeleton, bone));
    let reach = (space::length(knee - hip) + space::length(ankle - knee)) * 0.998;
    let way = goal.target - hip;
    let aside = way.x * way.x + way.z * way.z;
    (-way.y - (reach * reach - aside).max(0.0).sqrt()).max(0.0)
}

/// How high a bone of a leg is when the foot stands flat, in the size that the pose has.
fn rest_height(rig: &Rig, bone: usize, legs: f64, pose: &Pose) -> f32 {
    let skeleton = &rig.skeleton;
    let root = std::iter::successors(Some(bone), |bone| skeleton.bones[*bone].parent).last().unwrap_or(bone);
    let scale = pose.bones[root].scale.y / skeleton.rest.bones[root].scale.y;
    skeleton.rest.position(skeleton, bone).y * scale * legs as f32
}
