//! What touches what, and when it began.
use super::dim::*;
use super::physics::Physics;
use agentengine_reflect::Reflect;
use agentengine_world::Entity;
use rapier::geometry::{Collider as Solid, ContactPair};
use rapier::pipeline::{ContactModificationContext, EventHandler, PhysicsHooks};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, PoisonError};

/// Two colliders that touch. The entities are those with the colliders, which can be below the
/// one with the body.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Serialize, Deserialize)]
pub struct Touch {
    #[serde(with = "one")]
    pub a: Entity,
    #[serde(with = "one")]
    pub b: Entity,
    /// One of them is a sensor. There is no place and no impulse then.
    pub sensor: bool,
    /// The place in the world where they are deepest in each other.
    pub point: Point,
    /// Away from `b`.
    pub normal: Point,
    /// How far they are in each other. Below 0 there is still a gap.
    pub depth: f32,
    /// How hard they pushed each other in this step: kilograms times metres per second. Tells
    /// how loud a hit is.
    pub impulse: f32,
}

/// Something that began or ended in the last step.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Serialize, Deserialize)]
pub enum Event {
    /// They began to touch.
    Enter(Touch),
    /// They touch no longer, or one is gone. There is no place.
    Leave(Touch),
    /// The joint of this entity was pulled too hard, or what it held is gone.
    Broke {
        #[serde(with = "one")]
        joint: Entity,
    },
}

mod one {
    use agentengine_world::Entity;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(entity: &Entity, to: S) -> Result<S::Ok, S::Error> {
        entity.to_bits().serialize(to)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Entity, D::Error> {
        Ok(Entity::from_bits(u64::deserialize(from)?))
    }
}

impl Touch {
    fn of(a: u64, b: u64, sensor: bool) -> Self {
        let (a, b) = (Entity::from_bits(a), Entity::from_bits(b));
        Self { a, b, sensor, point: Point::ZERO, normal: Point::ZERO, depth: 0., impulse: 0. }
    }
    fn turned(self) -> Self {
        Self { a: self.b, b: self.a, normal: outward(-inward(self.normal)), ..self }
    }
    /// Seen from one of the two, which is then `a`.
    fn from(self, entity: Entity) -> Option<Self> {
        if self.a == entity {
            Some(self)
        } else if self.b == entity {
            Some(self.turned())
        } else {
            None
        }
    }
    fn sorted(self) -> Self {
        if self.b < self.a { self.turned() } else { self }
    }
}

fn number(handle: ColliderHandle) -> u64 {
    let (index, generation) = handle.into_raw_parts();
    u64::from(generation) << 32 | u64::from(index)
}
fn owner(solid: &Solid) -> u64 {
    solid.user_data as u64
}

/// Collects what Rapier tells while it steps. It can tell it from several threads.
#[derive(Default)]
pub(super) struct Listener(Mutex<Vec<(ColliderHandle, ColliderHandle, bool)>>);

impl EventHandler for Listener {
    fn handle_collision_event(
        &self,
        _: &RigidBodySet,
        _: &ColliderSet,
        event: CollisionEvent,
        _: Option<&ContactPair>,
    ) {
        let told = (event.collider1(), event.collider2(), event.started());
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(told);
    }
    fn handle_contact_force_event(&self, _: Real, _: &RigidBodySet, _: &ColliderSet, _: &ContactPair, _: Real) {}
    fn handle_soft_body_tear_event(&self, _: &SoftBodySet, _: &SoftBodyTearEvent) {}
}

/// Platforms that only stop what comes from above. It knows how many units a metre has.
pub(super) struct Rules(pub f32);

/// Whether a collider is a one-way platform, and where it is solid.
pub(super) fn one_way(solid: &Solid) -> Option<Vector> {
    (solid.user_data >> 64 & 1 == 1).then(|| solid.position().rotation * Vector::Y)
}

impl PhysicsHooks for Rules {
    fn modify_solver_contacts(&self, context: &mut ContactModificationContext) {
        /// The contact is one from above. Without a mark it is new.
        const SOLID: u32 = 1;
        /// It came from somewhere else, and goes through until it is out again.
        const THROUGH: u32 = 2;
        let up = |handle| context.colliders.get(handle).and_then(one_way);
        // The normal points from the first to the second.
        let up = match (up(context.collider1), up(context.collider2)) {
            (Some(up), _) => up,
            (None, Some(up)) => -up,
            (None, None) => return,
        };
        let Some(contact) = context.rigid_mut() else { return };
        let above = contact.normal.dot(up) > 0.7;
        let out = contact.solver_contacts.iter().all(|contact| contact.dist > -0.01 * self.0);
        if contact.solver_contacts.is_empty() {
            *contact.user_data = 0;
        } else if *contact.user_data == SOLID || (above && (out || *contact.user_data == 0)) {
            *contact.user_data = SOLID;
        } else {
            *contact.user_data = THROUGH;
            contact.solver_contacts.clear();
        }
    }
}

impl Physics {
    pub(super) fn take_events(&mut self, listener: Listener) {
        let state = &mut *self.state;
        let mut events = std::mem::take(&mut state.upcoming);
        for (a, b, started) in listener.0.into_inner().unwrap_or_else(PoisonError::into_inner) {
            let key = (number(a).min(number(b)), number(a).max(number(b)));
            if !started {
                let gone = state.touching.remove(&key);
                events.extend(gone.map(|(a, b, sensor)| Event::Leave(Touch::of(a, b, sensor).sorted())));
                continue;
            }
            let (Some(one), Some(other)) = (state.colliders.get(a), state.colliders.get(b)) else { continue };
            let sensor = one.is_sensor() || other.is_sensor();
            state.touching.insert(key, (owner(one), owner(other), sensor));
            let pair = state.narrow.contact_pair(a, b);
            let touch = pair.and_then(|pair| contact(&state.colliders, pair));
            events.push(Event::Enter(touch.unwrap_or_else(|| Touch::of(owner(one), owner(other), sensor)).sorted()));
        }
        events.sort_by_key(|event| match event {
            Event::Leave(touch) => (0, touch.a, touch.b),
            Event::Enter(touch) => (1, touch.a, touch.b),
            Event::Broke { joint } => (2, *joint, *joint),
        });
        state.events = events;
    }

    /// What began and ended in the last step, sorted by entity. First what ended.
    pub fn events(&self) -> &[Event] {
        &self.state.events
    }
    /// What began to touch an entity in the last step. It is `a` in all of them:
    /// `for touch in physics.entered(coin) { if touch.b == player { .. } }`
    pub fn entered(&self, entity: Entity) -> impl Iterator<Item = Touch> + '_ {
        self.events().iter().filter_map(move |event| match event {
            Event::Enter(touch) => touch.from(entity),
            _ => None,
        })
    }
    /// What stopped touching an entity in the last step. It is `a` in all of them.
    pub fn left(&self, entity: Entity) -> impl Iterator<Item = Touch> + '_ {
        self.events().iter().filter_map(move |event| match event {
            Event::Leave(touch) => touch.from(entity),
            _ => None,
        })
    }

    /// Everything that touches now, sorted by entity.
    pub fn contacts(&self) -> Vec<Touch> {
        let state = &self.state;
        let touch = |(key, (a, b, sensor)): (&(u64, u64), &(u64, u64, bool))| {
            let handle = |number: u64| ColliderHandle::from_raw_parts(number as u32, (number >> 32) as u32);
            let pair = state.narrow.contact_pair(handle(key.0), handle(key.1));
            let touch = pair.and_then(|pair| contact(&state.colliders, pair));
            touch.unwrap_or_else(|| Touch::of(*a, *b, *sensor)).sorted()
        };
        let mut all: Vec<_> = state.touching.iter().map(touch).collect();
        all.sort_by_key(|touch| (touch.a, touch.b));
        all
    }
    /// What touches an entity now. It is `a` in all of them.
    pub fn touching(&self, entity: Entity) -> Vec<Touch> {
        let state = &self.state;
        let handle = self.link(entity).and_then(|link| link.collider.as_ref()?.handle);
        let Some(handle) = handle else { return Vec::new() };
        let pairs = state.narrow.contact_pairs_with(handle).filter(|pair| pair.has_any_active_contact());
        let mut all: Vec<_> = pairs.filter_map(|pair| contact(&state.colliders, pair)?.from(entity)).collect();
        let sensors = state.narrow.intersection_pairs_with(handle).filter(|(.., touches)| *touches);
        all.extend(sensors.filter_map(|(a, b, _)| {
            Touch::of(owner(state.colliders.get(a)?), owner(state.colliders.get(b)?), true).from(entity)
        }));
        all.sort_by_key(|touch| touch.b);
        all
    }
}

/// The deepest place of a contact, and all of its impulse.
fn contact(colliders: &ColliderSet, pair: &ContactPair) -> Option<Touch> {
    let (one, other) = (colliders.get(pair.collider1)?, colliders.get(pair.collider2)?);
    let mut touch = Touch::of(owner(one), owner(other), false);
    let mut deepest = f32::INFINITY;
    for manifold in pair.manifolds().iter().filter(|manifold| !manifold.data.solver_contacts.is_empty()) {
        for point in &manifold.points {
            if point.dist < deepest {
                deepest = point.dist;
                touch.point = outward(place_of(one, manifold, point.local_p1));
                touch.normal = outward(-manifold.data.normal);
            }
        }
    }
    touch.depth = -deepest;
    touch.impulse = pair.total_impulse_magnitude();
    deepest.is_finite().then_some(touch)
}

/// A place of a contact in the world, from one on the first collider.
pub(super) fn place_of(one: &Solid, manifold: &ContactManifold, local: Vector) -> Vector {
    let within = manifold.subshape_pos1().map_or(local, |part| part * local);
    *one.position() * within
}
