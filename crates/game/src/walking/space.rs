//! Walkers in space: the ground is made of colliders that stand still.
use super::OFTEN;
use crate::physics::{Character, Collider, Physics, Shape};
use agentengine_core::{Fault, Result};
use agentengine_nav::{NavMesh, NavSettings, Piece, Walker};
use agentengine_reflect::Reflect;
use agentengine_world::{Entity, World};
use std::collections::BTreeMap;

/// Where walkers can go in space: on the colliders that stand still. Keep it in the state and give it to
/// [`Step::navigate`](crate::Step::navigate).
///
/// Links and pieces of your own can be put into `mesh`. A piece of scenery has the name of its entity.
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Navigation {
    pub mesh: NavMesh,
    /// Which scenery it was made of, by name, and the hash of each.
    #[reflect(memory)]
    made: BTreeMap<String, u64>,
}

impl Navigation {
    /// For walkers of another size, or steeper ground. The defaults suit a person.
    pub fn new(settings: NavSettings) -> Result<Self> {
        Ok(Self { mesh: NavMesh::build(settings, Vec::<(String, Piece)>::new())?, made: BTreeMap::new() })
    }
    pub(crate) fn is_new(&self) -> bool {
        self.made.is_empty()
    }
    /// Take over the scenery that has come, gone or changed.
    pub(crate) fn look(&mut self, world: &World, physics: &Physics, tick: u64) -> Result<(), Fault> {
        if !self.is_new() && !tick.is_multiple_of(OFTEN) {
            return Ok(());
        }
        let now: BTreeMap<String, (Entity, u64)> =
            physics.scenery().into_iter().map(|one| (world.label(one.entity), (one.entity, one.hash))).collect();
        let gone = self.made.keys().filter(|name| !now.contains_key(*name)).map(|name| (name.clone(), None));
        let mut changes: Vec<(String, Option<Piece>)> = gone.collect();
        for (name, (entity, hash)) in &now {
            if self.made.get(name) != Some(hash) {
                changes.push((name.clone(), physics.surface(*entity).map(piece)));
            }
        }
        if changes.is_empty() {
            return Ok(());
        }
        self.made = now.into_iter().map(|(name, (_, hash))| (name, hash)).collect();
        self.mesh.put_all(changes)
    }
}

fn piece(surface: crate::physics::Surface) -> Piece {
    let corners: Vec<u32> = surface.triangles.into_iter().flatten().collect();
    let piece = Piece::triangles(&surface.points, &corners);
    if surface.solid { piece.solid() } else { piece }
}

/// How far the feet of a character are below its origin.
pub fn feet(world: &World, entity: Entity) -> Option<f32> {
    world.get::<Character>(entity)?;
    let Some(collider) = world.get::<Collider>(entity) else { return Some(0.9) };
    let half = match &collider.shape {
        Shape::Box { size } => size.y / 2.,
        Shape::Ball { radius } => *radius,
        Shape::Capsule { height, .. } | Shape::Cylinder { height, .. } | Shape::Cone { height, .. } => height / 2.,
        _ => 0.,
    };
    Some(half - collider.offset.y)
}

pub fn lead(world: &mut World) {
    let mut ways = Vec::new();
    for (entity, walker) in world.all::<Walker>() {
        if world.get::<Character>(entity).is_some_and(|character| character.walk != walker.wanted) {
            ways.push((entity, walker.wanted));
        }
    }
    for (entity, walk) in ways {
        if let Some(character) = world.get_mut::<Character>(entity) {
            character.walk = walk;
        }
    }
}
