//! What stands still in a flat world and what moves, for whoever has to find a way seen from above.
//!
//! It is read from the components, not from the state of the physics, so it is there before the first step and in games
//! that move everything themselves.
use super::dim::*;
use super::posts::{Post, posts};
use super::shape::build;
use super::sync::{figure, global};
use super::{Body2, Character2, Collider2};
use crate::common::BodyKind;
use agentengine_core::{Rect2, Vec2};
use agentengine_reflect::{Reflect, StateHash};
use agentengine_world::{Entity, World};
use std::collections::BTreeMap;

/// A collider that stands still.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scenery {
    pub entity: Entity,
    /// Another number when its shape or its place is another one.
    pub hash: u64,
}

/// The shape of a collider at its place in the world.
pub struct Block {
    shape: SharedShape,
    pose: Pose,
}

impl Block {
    /// The box around it.
    pub fn bounds(&self) -> Rect2 {
        let bounds = self.shape.compute_aabb(&self.pose);
        Rect2::new(outward(bounds.mins), outward(bounds.maxs - bounds.mins))
    }
    /// Whether some of it is in a rectangle.
    pub fn covers(&self, area: Rect2) -> bool {
        let half = inward(area.size) / 2.;
        let place = Pose::from_translation(inward(area.position) + half);
        let found = rapier::parry::query::intersection_test(&self.pose, &*self.shape, &place, &Cuboid::new(half));
        found.is_ok_and(|found| found.intersecting)
    }
}

/// What a collider belongs to.
enum Kind<'a> {
    Still,
    Moves(Entity, &'a Body2),
    Walks(Entity, &'a Character2),
}

fn kind(world: &World, entity: Entity) -> Kind<'_> {
    let mut next = Some(entity);
    while let Some(entity) = next {
        if let Some(character) = world.get::<Character2>(entity) {
            return Kind::Walks(entity, character);
        }
        if let Some(body) = world.get::<Body2>(entity) {
            let rests = body.kind == BodyKind::Fixed || (body.velocity == Vec2::ZERO && body.spin == 0.);
            return if rests { Kind::Still } else { Kind::Moves(entity, body) };
        }
        next = world.parent(entity);
    }
    Kind::Still
}

/// All colliders that stand still and stop others, in the order of their entities: those without a [`Body2`], those of a
/// fixed one, and those of any other one while it rests. Sensors, characters and platforms with only one side are left
/// out, and so is every entity that is not `wanted`.
pub fn scenery(world: &World, wanted: &dyn Fn(Entity) -> bool) -> Vec<Scenery> {
    let mut all = Vec::new();
    for (entity, collider) in world.all::<Collider2>() {
        if collider.sensor || collider.one_way || !wanted(entity) || !matches!(kind(world, entity), Kind::Still) {
            continue;
        }
        let mut hash = StateHash::new();
        hash.word(figure(&collider.shape, false));
        (collider.offset, collider.degrees).hash_state(&mut hash);
        let (pose, scale) = global(world, entity);
        let numbers = [pose.translation, Vector::new(pose.rotation.re, pose.rotation.im), scale];
        numbers.iter().flat_map(|vector| vector.to_array()).for_each(|number| hash.float32(number));
        all.push(Scenery { entity, hash: hash.finish() });
    }
    all
}

/// The collider of an entity. `None` if it has none, or one that is not possible, which the physics tells about.
pub fn block(world: &World, entity: Entity) -> Option<Block> {
    let collider = world.get::<Collider2>(entity)?;
    let (pose, scale) = global(world, entity);
    let (own, scale) = super::shape::scaled(scale, &offset(collider));
    let shape = build(&collider.shape, scale, &BTreeMap::new()).ok()?;
    Some(Block { shape, pose: pose * own })
}

/// The bodies that move with not more than `fastest`, and all characters, also those that stand. It is what
/// [`scenery`] leaves out: who goes somewhere has to go around it.
pub fn moving(world: &World, fastest: f32) -> Vec<Post> {
    let mut all = Vec::new();
    for (entity, collider) in world.all::<Collider2>().filter(|(_, collider)| !collider.sensor) {
        let (carrier, velocity) = match kind(world, entity) {
            Kind::Still => continue,
            Kind::Moves(carrier, body) => (carrier, body.velocity),
            Kind::Walks(carrier, character) => (carrier, character.velocity),
        };
        if collider.one_way || !velocity.is_finite() || velocity.length_squared() > f64::from(fastest * fastest) {
            continue;
        }
        let Some(block) = block(world, entity) else { continue };
        posts(&*block.shape, &block.pose, &mut |middle, radius, _| {
            all.push(Post { entity: carrier, at: outward(middle), radius, height: 0., velocity });
        });
    }
    all
}
