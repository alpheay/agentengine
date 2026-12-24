//! Joints between bodies.
use super::dim::*;
use super::events::Event;
use super::physics::{Link, Physics};
use super::sync::{global, relative};
use super::{Joint, JointKind};
use crate::common::{Motor, Refusal, refuse};
use agentengine_world::{Entity, World};
use serde::{Deserialize, Serialize};

/// How hard a motor holds its speed.
const GRIP: f32 = 1000.;
/// How fast a motor with a target goes there: the part of the way per second.
const EAGER: f32 = 10.;

/// What a motor should have done in the last step.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct Drive {
    at: f32,
    wish: f32,
    extra: f32,
}

/// The motor of a joint and the axis that it drives.
fn motor(kind: &JointKind) -> Option<(JointAxis, &Motor)> {
    match kind {
        JointKind::Hinge { motor: Some(motor), .. } => Some((JointAxis::AngX, motor)),
        JointKind::Slider { motor: Some(motor), .. } => Some((JointAxis::LinX, motor)),
        _ => None,
    }
}

/// What decides where the two are fastened. The rest can change while they hold.
fn same_place(a: &Joint, b: &Joint) -> bool {
    let axis = |kind: &JointKind| axis_of(kind).map(inward);
    a.to == b.to
        && a.anchor == b.anchor
        && a.to_anchor == b.to_anchor
        && std::mem::discriminant(&a.kind) == std::mem::discriminant(&b.kind)
        && axis(&a.kind) == axis(&b.kind)
}

impl Physics {
    /// Make, change and remove joints until they are like the components.
    pub(super) fn fasten(&mut self, world: &mut World) {
        for index in 0..self.state.links.len() {
            let Some(link) = &self.state.links[index] else { continue };
            let known = link.joint.is_some() || link.fastened.is_some();
            if !known && !world.has::<Joint>(Entity::from_bits(link.entity)) {
                continue;
            }
            let mut link = self.state.links[index].take().expect("it was just there");
            let entity = Entity::from_bits(link.entity);
            let wanted = world.get::<Joint>(entity).cloned();
            // Its own body is found through the link, so that has to be there.
            let rigid = link.rigid;
            self.state.links[index] = Some(Box::new(Link { rigid, ..Link::new(entity) }));
            let made = wanted.as_ref().map(|wanted| self.join(world, &mut link, entity, wanted));
            match made {
                Some(Ok(())) => {}
                Some(Err((cause, fix))) => {
                    link.problems.retain(|problem| problem.cause != cause);
                    link.problems.push(link.problem(cause, fix));
                    self.loosen(&mut link);
                }
                None => self.loosen(&mut link),
            }
            link.joint = wanted;
            // It broke because the other one is gone.
            if link.joint.is_some() && link.fastened.is_none() && link.length < 0. {
                world.remove::<Joint>(entity);
                link.joint = None;
                link.length = 0.;
                self.state.upcoming.push(Event::Broke { joint: entity });
            }
            self.state.links[index] = Some(link);
        }
    }

    fn loosen(&mut self, link: &mut Link) {
        if let Some(handle) = link.fastened.take() {
            self.state.joints.remove(handle, true);
        }
    }

    fn join(&mut self, world: &World, link: &mut Link, entity: Entity, wanted: &Joint) -> Result<(), Refusal> {
        let Some(carrier) = self.carrier(world, entity) else {
            return refuse("its joint has nothing to hold", "give the entity, or one above it, a `Body`");
        };
        let this = self.link(carrier).and_then(|link| link.rigid).expect("a carrier has a body");
        let there = wanted.to.filter(|to| world.contains(*to));
        if wanted.to.is_some() && there.is_none() {
            if link.fastened.is_some() {
                self.loosen(link);
                // See above: this joint has done its work.
                link.length = -1.;
                return Ok(());
            }
            return refuse("its joint goes to an entity that does not exist", "set `to` to an entity, or remove it");
        }
        let other = there.and_then(|to| self.carrier(world, to));
        if other == Some(carrier) {
            return refuse("its joint holds a body to itself", "set `to` to an entity with another `Body`");
        }
        let axis = match axis_of(&wanted.kind) {
            Some(axis) => inward(axis).normalize_or_zero(),
            None => Vector::X,
        };
        let numbers = [Some(wanted.anchor), wanted.to_anchor].into_iter().flatten().all(|point| point.is_finite());
        if axis == Vector::ZERO || !axis.is_finite() || !numbers {
            return refuse("the axis or an anchor of its joint has no direction", "use finite numbers, not all 0");
        }

        let state = &mut *self.state;
        let that = match other {
            Some(other) => {
                state.links[other.index()].as_ref().and_then(|link| link.rigid).expect("a carrier has a body")
            }
            None => *state.world.get_or_insert_with(|| state.bodies.insert(RigidBodyBuilder::fixed())),
        };
        let old = link.fastened.and_then(|handle| Some((handle, state.joints.get(handle)?)));
        let old = old.filter(|(_, joint)| (joint.body1(), joint.body2()) == (that, this));
        let holds = link.joint.as_ref().is_some_and(|seen| same_place(seen, wanted));
        if let Some((handle, _)) = old
            && holds
        {
            if link.joint.as_ref() != Some(wanted) {
                let length = link.length;
                let joint = state.joints.get_mut(handle, true).expect("it was just there");
                let mut data = rule(wanted, length)?;
                (data.local_frame1, data.local_frame2) = (joint.data.local_frame1, joint.data.local_frame2);
                joint.data = data;
            }
            return Ok(());
        }

        let (seen, scale) = relative(world, entity, carrier);
        let own = Pose::from_parts(seen * (inward(wanted.anchor) * scale), seen.rotation * facing(axis));
        let (this_pose, that_pose) = (*state.bodies[this].position(), *state.bodies[that].position());
        let loose = matches!(wanted.kind, JointKind::Spring { .. } | JointKind::Rope { .. });
        let anchor = match (there, wanted.to_anchor) {
            (None, Some(place)) => inward(place),
            (Some(to), place) if place.is_some() || loose => {
                let (seen, scale) = other.map_or_else(|| global(world, to), |other| relative(world, to, other));
                seen * (inward(place.unwrap_or_default()) * scale)
            }
            _ => that_pose.inverse() * (this_pose * own.translation),
        };
        let far = Pose::from_parts(anchor, that_pose.rotation.inverse() * this_pose.rotation * own.rotation);
        let length = (this_pose * own.translation).distance(that_pose * anchor);
        let mut data = rule(wanted, length)?;
        (data.local_frame1, data.local_frame2) = (far, own);
        if let Some(old) = link.fastened.take() {
            state.joints.remove(old, true);
        }
        (link.length, link.drive) = (length, None);
        link.fastened = Some(state.joints.insert(that, this, data, true));
        Ok(())
    }

    /// Hinges and sliders: how far they are from the start, in degrees or in metres.
    pub(super) fn joint_at(&self, link: &Link) -> Option<f32> {
        let joint = self.state.joints.get(link.held()?)?;
        let place = |body: RigidBodyHandle, frame: &Pose| *self.state.bodies[body].position() * *frame;
        let (a, b) = (place(joint.body1(), &joint.data.local_frame1), place(joint.body2(), &joint.data.local_frame2));
        match link.joint.as_ref()?.kind {
            JointKind::Hinge { .. } => {
                let angle = angle(a.rotation.inverse() * b.rotation).to_degrees();
                Some(if angle > 180. { angle - 360. } else { angle })
            }
            JointKind::Slider { .. } => Some((a.inverse() * b.translation).x),
            _ => None,
        }
    }

    /// Motors with a target get their speed from what is left of the way. A load makes every motor
    /// a little slower than it was told, so add what was missing in the last step.
    pub(super) fn steer(&mut self) {
        let small_step = Self::SECONDS / self.parameters().num_solver_iterations as f32;
        for index in 0..self.state.links.len() {
            let Some(link) = &self.state.links[index] else { continue };
            let Some((axis, motor)) = link.joint.as_ref().and_then(|joint| motor(&joint.kind)) else { continue };
            let (Some(now), Some(handle)) = (self.joint_at(link), link.fastened) else { continue };
            let turns = axis == JointAxis::AngX;
            let short = |angle: f32| if turns { (angle + 180.).rem_euclid(360.) - 180. } else { angle };
            let wish = match motor.target {
                Some(target) => {
                    let fastest = if motor.speed.abs() > 0. { motor.speed.abs() } else { f32::INFINITY };
                    let limited = limits(link.joint.as_ref()).is_some();
                    let left = if limited { target - now } else { short(target - now) };
                    // Near enough. Looking for the last bit would keep it awake for ever.
                    let there = left.abs() < if turns { 0.05 } else { 1e-3 * self.unit };
                    if there { 0. } else { (left * EAGER).clamp(-fastest, fastest) }
                }
                None => motor.speed,
            };
            let data = &self.state.joints.get(handle).expect("it has a place").data.motors[axis as usize];
            // One that already does what it can must not store up more.
            let tired = data.impulse.abs() > 0.9 * data.max_force * small_step;
            let mut extra = 0.;
            if let Some(drive) = link.drive {
                let missing = drive.wish - short(now - drive.at) / Self::SECONDS;
                let most = if turns { 60. } else { self.unit };
                extra = (drive.extra + if tired { 0. } else { 0.3 * missing }).clamp(-most, most);
            }
            let speed = if turns { (wish + extra).to_radians() } else { wish + extra };
            // The last small corrections must not keep it awake.
            let wakes = (data.target_vel - speed).abs() > if turns { 1e-3 } else { 1e-3 * self.unit };
            if data.target_vel != speed
                && let Some(joint) = self.state.joints.get_mut(handle, wakes)
            {
                joint.data.set_motor_velocity(axis, speed, GRIP);
            }
            let link = self.state.links[index].as_mut().expect("it was just there");
            link.drive = Some(Drive { at: now, wish, extra });
        }
    }

    /// Joints that were pulled too hard go away.
    pub(super) fn break_joints(&mut self, world: &mut World) {
        for index in 0..self.state.links.len() {
            let Some(link) = &self.state.links[index] else { continue };
            let Some(strength) = link.joint.as_ref().and_then(|joint| joint.strength) else { continue };
            let entity = Entity::from_bits(link.entity);
            if self.joint_force(entity).is_none_or(|force| force <= strength) {
                continue;
            }
            // The next step takes it apart, see `sync`.
            self.state.links[index].as_mut().expect("it was just there").joint = None;
            world.remove::<Joint>(entity);
            self.state.events.push(Event::Broke { joint: entity });
        }
    }

    /// How hard the joint of an entity was pulled in the last step, in newtons.
    pub fn joint_force(&self, entity: Entity) -> Option<f32> {
        let joint = self.state.joints.get(self.link(entity)?.held()?)?;
        let mut pull = Vector::ZERO;
        for axis in 0..pull.to_array().len() {
            pull[axis] = joint.impulses[axis] + joint.data.motors[axis].impulse + joint.data.limits[axis].impulse;
        }
        // Each iteration is a small step of its own, and this is the impulse of the last one.
        Some(pull.length() * self.parameters().num_solver_iterations as f32 / Self::SECONDS)
    }
}

fn limits(joint: Option<&Joint>) -> Option<[f32; 2]> {
    match joint?.kind {
        JointKind::Hinge { limits, .. } | JointKind::Slider { limits, .. } => limits,
        _ => None,
    }
}

/// What a joint allows. `length` is the distance at the start.
fn rule(joint: &Joint, length: f32) -> Result<GenericJoint, Refusal> {
    let mut data: GenericJoint = match &joint.kind {
        JointKind::Spring { length: own, stiffness, damping } => {
            let (length, stiffness, damping) = (own.unwrap_or(length), stiffness.max(0.), damping.max(0.));
            SpringJoint::new(length.max(0.), stiffness, damping).into()
        }
        JointKind::Rope { length: own } => RopeJoint::new(own.unwrap_or(length).max(1e-3)).into(),
        other => GenericJoint::new(held_axes(other)),
    };
    let axis = if matches!(joint.kind, JointKind::Slider { .. }) { JointAxis::LinX } else { JointAxis::AngX };
    let inner = |value: f32| if axis == JointAxis::AngX { value.to_radians() } else { value };
    if let Some([low, high]) = limits(Some(joint)) {
        if !(low.is_finite() && high.is_finite() && low <= high) {
            return refuse(
                format!("the limits {low} and {high} of its joint leave no room"),
                "give the smaller one first",
            );
        }
        data.set_limits(axis, [inner(low), inner(high)]);
    }
    if let Some((axis, motor)) = motor(&joint.kind) {
        data.set_motor_velocity(axis, if motor.target.is_some() { 0. } else { inner(motor.speed) }, GRIP);
        data.set_motor_max_force(axis, motor.strength.max(0.));
    }
    data.set_contacts_enabled(joint.collide);
    Ok(data)
}
