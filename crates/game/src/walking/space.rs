//! Walkers in space: the ground is made of colliders that stand still.
use super::others::goes;
use super::{OFTEN, WalkArea, WalkLink};
use crate::physics::{Character, Collider, Heights, Physics, Shape};
use agentengine_core::{Aabb, Fault, Result, Vec3};
use agentengine_nav::{Link, NavMesh, NavSettings, Piece, Walker};
use agentengine_reflect::{Reflect, StateHash};
use agentengine_world::{Entity, Transform, World};
use std::collections::{BTreeMap, BTreeSet};

/// Where walkers can go in space: on the colliders that stand still. Keep it in the state and give it to
/// [`Step::navigate`](crate::Step::navigate).
///
/// Links and pieces of your own can be put into `mesh`. A piece of scenery has the name of its entity, and so has a
/// [`WalkLink`].
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Navigation {
    pub mesh: NavMesh,
    /// Which scenery it was made of, by name, and the hash of each.
    #[reflect(memory)]
    made: BTreeMap<String, u64>,
    /// The links that come from entities.
    links: BTreeSet<String>,
}

impl Navigation {
    /// For walkers of another size, or steeper ground. The defaults suit a person.
    pub fn new(settings: NavSettings) -> Result<Self> {
        Ok(Self { mesh: NavMesh::build(settings, Vec::<(String, Piece)>::new())?, ..Self::default() })
    }
    pub(crate) fn is_new(&self) -> bool {
        self.made.is_empty()
    }
    /// Take over the scenery, the areas and the links that have come, gone or changed.
    pub(crate) fn look(&mut self, world: &World, physics: &Physics, tick: u64) -> Vec<Fault> {
        let mut faults = Vec::new();
        let due = self.is_new() || tick.is_multiple_of(OFTEN);
        if due {
            faults.extend(self.ground(world, physics).err());
        }
        self.connect(world, due, &mut faults);
        if due {
            let own = |fault: &Fault| self.links.iter().any(|link| fault.cause.starts_with(&format!("link `{link}`")));
            faults.extend(self.mesh.problems().into_iter().filter(own));
        }
        faults
    }

    fn ground(&mut self, world: &World, physics: &Physics) -> Result<(), Fault> {
        let mut now: BTreeMap<String, (Entity, u64)> = physics
            .scenery()
            .into_iter()
            .filter(|one| !goes(world, one.entity))
            .map(|one| (world.label(one.entity), (one.entity, one.hash)))
            .collect();
        for (entity, area) in world.all::<WalkArea>().filter(|(entity, _)| world.has::<Transform>(*entity)) {
            let mut hash = StateHash::new();
            (area.size, area.name.clone(), world.global(entity).origin).hash_state(&mut hash);
            now.insert(world.label(entity) + AREA, (entity, hash.finish()));
            let known = self.mesh.settings().areas.get(&kind(world, entity, area));
            if let Some(cost) = area.cost.filter(|cost| known != Some(cost)) {
                self.mesh.set_area_cost(&kind(world, entity, area), cost);
            }
        }
        let gone = self.made.keys().filter(|name| !now.contains_key(*name)).map(|name| (name.clone(), None));
        let mut changes: Vec<(String, Option<Piece>)> = gone.collect();
        for (name, (entity, hash)) in &now {
            if self.made.get(name) != Some(hash) {
                let area = world.get::<WalkArea>(*entity).filter(|_| name.ends_with(AREA));
                let zone = area.map(|area| zone(world, *entity, area));
                changes.push((name.clone(), zone.or_else(|| ground(physics, *entity))));
            }
        }
        if changes.is_empty() {
            return Ok(());
        }
        self.made = now.into_iter().map(|(name, (_, hash))| (name, hash)).collect();
        self.mesh.put_all(changes)
    }

    /// The links of entities. One that opens or closes is seen at once. One without ground is tried again when it is `due`.
    fn connect(&mut self, world: &World, due: bool, faults: &mut Vec<Fault>) {
        let mut now = BTreeSet::new();
        for (entity, link) in world.all::<WalkLink>().filter(|(entity, _)| world.has::<Transform>(*entity)) {
            let (name, place) = (world.label(entity), world.global(entity));
            let link = Link {
                from: place.origin,
                to: place * link.to,
                both_ways: link.both_ways,
                area: link.area.clone(),
                cost: link.cost,
                open: link.open,
                wait: link.wait,
            };
            let known = self.mesh.links().get(&name);
            let same = |known: &Link| Link { open: link.open, ..known.clone() } == link;
            if known.is_some_and(same) {
                self.mesh.open_link(&name, link.open);
            } else if known.is_some() || due {
                self.mesh.remove_link(&name);
                faults.extend(self.mesh.put_link(&name, link).err());
            }
            now.insert(name);
        }
        for name in self.links.difference(&now) {
            self.mesh.remove_link(name);
        }
        if self.links != now {
            self.links = now;
        }
    }
}

/// What follows the name of an entity for its area: it can have a collider too.
const AREA: &str = " (area)";

fn kind(world: &World, entity: Entity, area: &WalkArea) -> String {
    if area.name.is_empty() { world.label(entity) } else { area.name.clone() }
}

fn zone(world: &World, entity: Entity, area: &WalkArea) -> Piece {
    // One without a height would only touch the ground.
    let size = area.size.abs().max(Vec3::new(0., 0.5, 0.));
    Piece::zone(Aabb::new(world.global(entity).origin - size / 2., size), &kind(world, entity, area))
}

fn ground(physics: &Physics, entity: Entity) -> Option<Piece> {
    if let Some(Heights { place, size, columns, mut heights }) = physics.heights(entity) {
        // A mesh to walk on is not more exact than this, and whole millimetres are short to save.
        heights.iter_mut().for_each(|height| *height = (*height * 1000.).round() / 1000.);
        return Some(Piece::heights(place, size, columns, heights));
    }
    let surface = physics.surface(entity)?;
    let corners: Vec<u32> = surface.triangles.into_iter().flatten().collect();
    let piece = Piece::triangles(&surface.points, &corners);
    Some(if surface.solid { piece.solid() } else { piece })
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
