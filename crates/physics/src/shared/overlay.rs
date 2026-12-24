//! What the physics sees, as lines for a picture.
use super::JointKind;
use super::dim::*;
use super::events::{one_way, place_of};
use super::physics::Physics;
use agentengine_core::Color;
use agentengine_world::Entity;
use rapier::geometry::Collider as Solid;

/// A line in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub from: Point,
    pub to: Point,
    pub color: Color,
}

/// What [`Physics::overlay`] shows. `Show::default()` is everything.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Show {
    pub shapes: bool,
    pub contacts: bool,
    pub joints: bool,
    pub velocities: bool,
    /// Only what is within this distance of a place.
    pub around: Option<(Point, f32)>,
}

impl Default for Show {
    fn default() -> Self {
        Self { shapes: true, contacts: true, joints: true, velocities: true, around: None }
    }
}

impl Show {
    /// Nothing but the shapes.
    pub fn shapes() -> Self {
        Self { contacts: false, joints: false, velocities: false, ..Self::default() }
    }
    /// Only what is within this distance of a place.
    pub fn around(mut self, place: Point, distance: f32) -> Self {
        self.around = Some((place, distance));
        self
    }
}

const SCENERY: Color = Color::new(0.6, 0.6, 0.65, 1.);
const AWAKE: Color = Color::new(0.3, 0.9, 0.35, 1.);
const ASLEEP: Color = Color::new(0.25, 0.45, 0.75, 1.);
const KINEMATIC: Color = Color::new(1., 0.6, 0.15, 1.);
const CHARACTER: Color = Color::new(1., 1., 1., 1.);
const SENSOR: Color = Color::new(0.2, 0.85, 0.9, 1.);
const CONTACT: Color = Color::new(1., 0.2, 0.2, 1.);
const JOINT: Color = Color::new(0.95, 0.35, 0.95, 1.);
const VELOCITY: Color = Color::new(1., 0.9, 0.2, 1.);

impl Physics {
    /// The outlines of all colliders, contacts, joints and velocities, as they are in the physics:
    /// grey scenery, green bodies, blue ones at rest, orange kinematic ones, white characters and
    /// cyan sensors. Red lines are contacts with their normals, pink ones joints, and yellow
    /// ones how far a body goes in a tenth of a second.
    pub fn overlay(&self, show: &Show) -> Vec<Line> {
        let state = &self.state;
        let unit = self.unit;
        let mut lines = Vec::new();
        let mut line = |from: Vector, to: Vector, color: Color| {
            lines.push(Line { from: outward(from), to: outward(to), color });
        };
        let near = |place: Vector, size: f32| {
            show.around.is_none_or(|(centre, distance)| inward(centre).distance(place) <= distance + size)
        };
        let visible = |solid: &Solid| {
            let sphere = solid.shape().compute_bounding_sphere(solid.position());
            near(sphere.center, sphere.radius)
        };
        for link in state.links.iter().flatten() {
            let handle = link.collider.as_ref().and_then(|outfit| outfit.handle);
            let Some(solid) = handle.and_then(|handle| state.colliders.get(handle)) else { continue };
            if !show.shapes || !visible(solid) {
                continue;
            }
            let body = solid.parent().and_then(|body| state.bodies.get(body));
            let walks =
                |body: &RigidBody| self.link(Entity::from_bits(body.user_data as u64)).is_some_and(|link| link.walks);
            let color = match body {
                _ if solid.is_sensor() => SENSOR,
                Some(body) if body.is_dynamic() => {
                    if body.is_sleeping() {
                        ASLEEP
                    } else {
                        AWAKE
                    }
                }
                Some(body) if body.is_kinematic() => {
                    if walks(body) {
                        CHARACTER
                    } else {
                        KINEMATIC
                    }
                }
                _ => SCENERY,
            };
            let pose = *solid.position();
            edges(solid.shape(), &mut |a, b| line(pose * a, pose * b, color));
            if let Some(up) = one_way(solid) {
                line(pose.translation, pose.translation + up * (0.3 * unit), color);
            }
        }
        for pair in state.narrow.contact_pairs().filter(|_| show.contacts) {
            let Some(one) = state.colliders.get(pair.collider1) else { continue };
            for manifold in pair.manifolds().iter().filter(|manifold| !manifold.data.solver_contacts.is_empty()) {
                for point in &manifold.points {
                    let place = place_of(one, manifold, point.local_p1);
                    if near(place, 0.) {
                        let half = manifold.data.normal * (0.15 * unit);
                        line(place - half, place + half, CONTACT);
                    }
                }
            }
        }
        for link in state.links.iter().flatten().filter(|_| show.joints) {
            let Some(joint) = link.held().and_then(|handle| state.joints.get(handle)) else { continue };
            let (to, own) = (&state.bodies[joint.body1()], &state.bodies[joint.body2()]);
            let (far, here) = (*to.position() * joint.data.local_frame1, *own.position() * joint.data.local_frame2);
            if !near(here.translation, 0.) {
                continue;
            }
            line(own.center_of_mass(), here.translation, JOINT);
            line(here.translation, far.translation, JOINT);
            if to.is_dynamic() || to.is_kinematic() {
                line(far.translation, to.center_of_mass(), JOINT);
            }
            if matches!(
                link.joint.as_ref().map(|joint| &joint.kind),
                Some(JointKind::Hinge { .. } | JointKind::Slider { .. })
            ) {
                let axis = here.rotation * Vector::X * (0.25 * unit);
                line(here.translation - axis, here.translation + axis, JOINT);
            }
        }
        for (_, body) in state.bodies.iter().filter(|(_, body)| show.velocities && !body.is_fixed()) {
            let (from, way) = (body.center_of_mass(), body.linvel() * 0.1);
            if near(from, 0.) && way.length() > 0.01 * unit {
                line(from, from + way, VELOCITY);
            }
        }
        lines
    }
}
