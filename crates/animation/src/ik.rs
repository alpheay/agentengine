//! Bones that reach for something: arms, legs, chains and eyes.
use crate::animator::{Goal, GoalKind, Grip};
use crate::retarget::limb_of;
use crate::skeleton::{Pose, Skeleton, plain};
use crate::space::By;
use crate::space::{self, between, direction, dot, length, mix, turn, turn_to};
use agentengine_core::math::real;
use agentengine_core::{Quat, Transform3D, Vec3};

/// Go for a goal. `place` is where the figure stands in the world.
pub(crate) fn pursue(skeleton: &Skeleton, bone: usize, goal: &Goal, place: &Transform3D, pose: &mut Pose) {
    let weight = {
        let now = goal.now.clamp(0.0, 1.0);
        (now * now * (3.0 - 2.0 * now)) as f32
    };
    if weight <= 0.0 {
        return;
    }
    let inward = place.affine_inverse();
    let target = inward * goal.target;
    if goal.kind == GoalKind::Look {
        return look(skeleton, bone, target, weight, pose);
    }
    let whole = space::unit(place.basis.get_rotation_quaternion());
    let heading = pose.heading(skeleton, Some(bone));
    let bend = goal.bend.map(|bend| turn(space::conjugate(whole), bend));
    let goal_heading = goal.rotation.map(|rotation| space::conjugate(whole) * space::unit(rotation));
    if goal.bones == 0 {
        if let Some((upper, lower)) = limb_of(skeleton, bone) {
            joints(skeleton, [upper, lower, bone], target, bend, weight, pose);
        }
    } else if goal.bones <= 2 {
        limb(skeleton, bone, target, bend, weight, pose);
    } else {
        chain(skeleton, bone, goal.bones as usize, target, weight, pose);
    }
    // A chain lets its end follow. A hand or a foot keeps its direction.
    if let Some(wanted) = goal_heading.or((goal.bones <= 2).then_some(heading)) {
        let now = pose.heading(skeleton, Some(bone));
        let wanted = between(heading, wanted, weight);
        pose.turn_bone(skeleton, bone, wanted * space::conjugate(now));
    }
}

/// Bend an arm or a leg so that its end comes to `target`, which is in the space of the model. If it is too far
/// away, the limb points there.
pub(crate) fn limb(skeleton: &Skeleton, end: usize, target: Vec3, bend: Option<Vec3>, weight: f32, pose: &mut Pose) {
    let parent = |bone: usize| skeleton.bones[bone].parent;
    let Some(lower) = parent(end) else { return };
    let Some(upper) = parent(lower) else { return };
    joints(skeleton, [upper, lower, end], target, bend, weight, pose);
}

/// The same for two bones that are not right above the end, such as those above a wrist.
pub(crate) fn joints(
    skeleton: &Skeleton,
    [upper, lower, end]: [usize; 3],
    target: Vec3,
    bend: Option<Vec3>,
    weight: f32,
    pose: &mut Pose,
) {
    let [a, b, c] = [upper, lower, end].map(|bone| pose.position(skeleton, bone));
    let target = mix(c, target, weight);
    let (first, second) = (length(b - a), length(c - b));
    if first < 1e-6 || second < 1e-6 {
        return;
    }
    let old = direction(c - a, Vec3::DOWN);
    let new = direction(target - a, old);
    // Not quite straight, or the knee would snap at the last bit.
    let reach = length(target - a).max((first - second).abs() + 1e-4).min((first + second) * 0.9995);
    let side = |v: Vec3, along: Vec3| v - along.by(dot(v, along));
    // The joint bends the way it does already, seen along with the limb.
    let own = side(b - a, old);
    let pole = match bend {
        Some(bend) => side(bend, new),
        None if length(own) > 0.02 * first => side(turn(turn_to(old, new), own), new),
        None => {
            // A knee points forward and an elbow back.
            let name = plain(&skeleton.bones[end].name);
            let is_leg = ["foot", "ankle", "toe", "ball"].iter().any(|part| name.contains(part));
            side(if is_leg { Vec3::FORWARD } else { Vec3::BACK }, new)
        }
    };
    let pole = direction(pole, new.get_any_perpendicular());
    let along = (first * first - second * second + reach * reach) / (2.0 * reach);
    let out = (first * first - along * along).max(0.0).sqrt();
    let joint = a + new.by(along) + pole.by(out);
    pose.turn_bone(skeleton, upper, turn_to(b - a, joint - a));
    let (joint, c) = (pose.position(skeleton, lower), pose.position(skeleton, end));
    pose.turn_bone(skeleton, lower, turn_to(c - joint, a + new.by(reach) - joint));
}

/// Let a hand hold on to something that another bone carries, such as the shaft of an axe.
pub(crate) fn grip(skeleton: &Skeleton, bone: usize, grip: &Grip, pose: &mut Pose) {
    let (Some(on), Some((upper, lower))) = (skeleton.find(&grip.on), limb_of(skeleton, bone)) else { return };
    let now = grip.now.clamp(0.0, 1.0);
    let weight = (now * now * (3.0 - 2.0 * now)) as f32;
    let heading = pose.heading(skeleton, Some(on));
    let target = pose.position(skeleton, on) + turn(heading, grip.at);
    let old = pose.heading(skeleton, Some(bone));
    joints(skeleton, [upper, lower, bone], target, None, weight, pose);
    let wanted = grip.rotation.map_or(old, |rotation| between(old, space::unit(heading * rotation), weight));
    let now = pose.heading(skeleton, Some(bone));
    pose.turn_bone(skeleton, bone, wanted * space::conjugate(now));
}

/// Bend a chain of bones so that its end comes to `target`, by reaching from both ends in turn.
fn chain(skeleton: &Skeleton, end: usize, bones: usize, target: Vec3, weight: f32, pose: &mut Pose) {
    let mut list = vec![end];
    while let Some(parent) = skeleton.bones[list[list.len() - 1]].parent.filter(|_| list.len() <= bones) {
        list.push(parent);
    }
    list.reverse();
    if list.len() < 2 {
        return;
    }
    let mut points: Vec<Vec3> = list.iter().map(|bone| pose.position(skeleton, *bone)).collect();
    let sizes: Vec<f32> = points.windows(2).map(|w| length(w[1] - w[0]).max(1e-6)).collect();
    let (root, last) = (points[0], points.len() - 1);
    let target = mix(points[last], target, weight);
    let whole: f32 = sizes.iter().sum();
    if length(target - root) >= whole * 0.9995 {
        let way = direction(target - root, Vec3::UP);
        for i in 0..last {
            points[i + 1] = points[i] + way.by(sizes[i]);
        }
    } else {
        for _ in 0..24 {
            points[last] = target;
            for i in (0..last).rev() {
                let way = direction(points[i] - points[i + 1], Vec3::UP);
                points[i] = points[i + 1] + way.by(sizes[i]);
            }
            points[0] = root;
            for i in 0..last {
                let way = direction(points[i + 1] - points[i], Vec3::UP);
                points[i + 1] = points[i] + way.by(sizes[i]);
            }
            if length(points[last] - target) < 1e-3 * whole {
                break;
            }
        }
    }
    for i in 0..last {
        let (own, next) = (pose.position(skeleton, list[i]), pose.position(skeleton, list[i + 1]));
        pose.turn_bone(skeleton, list[i], turn_to(next - own, points[i + 1] - own));
    }
}

/// How far eyes and neck turn away from the front of the body, in radians.
const WIDEST: f32 = 1.3;

/// Turn the front of a bone to `target`, which is in the space of the model. The two bones above help.
fn look(skeleton: &Skeleton, bone: usize, target: Vec3, weight: f32, pose: &mut Pose) {
    // What is the front of the bone while the model stands at rest.
    let front = |pose: &Pose| {
        let rest = skeleton.rest.heading(skeleton, Some(bone));
        let own = turn(space::conjugate(rest), Vec3::FORWARD);
        turn(pose.heading(skeleton, Some(bone)), own)
    };
    let wanted = direction(target - pose.position(skeleton, bone), Vec3::FORWARD);
    let angle = real::acosf(dot(wanted, Vec3::FORWARD).clamp(-1.0, 1.0));
    // Nobody looks straight behind. The interest fades instead of jumping from one shoulder to the other.
    let weight = weight * ((2.7 - angle) / 0.6).clamp(0.0, 1.0);
    let wanted = if angle > WIDEST {
        turn(between(Quat::IDENTITY, turn_to(Vec3::FORWARD, wanted), WIDEST / angle), Vec3::FORWARD)
    } else {
        wanted
    };
    let wanted = turn(between(Quat::IDENTITY, turn_to(front(pose), wanted), weight), front(pose));
    let mut helpers = Vec::new();
    let mut above = skeleton.bones[bone].parent;
    while let Some(helper) = above.filter(|_| helpers.len() < 2) {
        helpers.push(helper);
        above = skeleton.bones[helper].parent;
    }
    for (helper, share) in helpers.into_iter().rev().zip([0.2, 0.35]) {
        // A root turns the whole figure, which is not what a look does.
        if skeleton.bones[helper].parent.is_some() {
            let rest = turn_to(front(pose), wanted);
            pose.turn_bone(skeleton, helper, between(Quat::IDENTITY, rest, share));
        }
    }
    pose.turn_bone(skeleton, bone, turn_to(front(pose), wanted));
}
