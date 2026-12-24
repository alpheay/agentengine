//! Walkers from a scene file: the ground that they can walk on is made of whatever stands still.
use agentengine_core::{Fault, Result, Vec2, Vec2i};
use agentengine_nav::{Grid, Walker};
use agentengine_reflect::{Reflect, StateHash};
use agentengine_sprite::{Art, Tilemap};
use agentengine_world::{Transform2, World};

/// How many ticks pass until a change of the scenery is seen. Not each: to compare a large level takes a while.
const OFTEN: u64 = 15;

/// Where walkers can go in a flat world: around the tiles with the tag `solid` of all tile maps. Keep it in the state
/// and give it to [`Step::navigate2`](crate::Step::navigate2).
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Navigation2 {
    pub grid: Grid,
    /// The hash of the tiles that it was made of. 0 is none.
    made: u64,
}

impl Navigation2 {
    pub(crate) fn look(&mut self, world: &World, art: &Art, tick: u64) {
        if self.made != 0 && !tick.is_multiple_of(OFTEN) {
            return;
        }
        let mut hash = StateHash::new();
        let mut maps = Vec::new();
        for (entity, map) in world.all::<Tilemap>() {
            let bounds = map.layers.iter().filter_map(|layer| layer.cells.bounds());
            let Some([left, low, right, top]) = bounds
                .map(|[x, y, width, height]| [x, y, x + width, y + height])
                .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
            else {
                continue;
            };
            let at = world.get::<Transform2>(entity).map_or(Vec2::ZERO, |place| place.position);
            let corner = at + Vec2::new(left as f32 * map.tile_size.x, low as f32 * map.tile_size.y);
            let size = Vec2::new((right - left) as f32 * map.tile_size.x, (top - low) as f32 * map.tile_size.y);
            let rects = map.rects(art, "solid");
            [at.x, at.y, map.tile_size.x, map.tile_size.y].into_iter().for_each(|number| hash.float32(number));
            [left, low, right, top].into_iter().for_each(|number| hash.int(number.into()));
            for rect in &rects {
                [rect.position.x, rect.position.y, rect.size.x, rect.size.y].iter().for_each(|n| hash.float32(*n));
            }
            maps.push((corner, corner + size, at, map.tile_size.x.min(map.tile_size.y), rects));
        }
        let Some(cell) = maps.iter().map(|map| map.3).reduce(f32::min) else { return };
        let hash = hash.finish().max(1);
        if hash == self.made {
            return;
        }
        self.made = hash;
        let low = maps.iter().map(|map| map.0).reduce(|a, b| Vec2::new(a.x.min(b.x), a.y.min(b.y)));
        let top = maps.iter().map(|map| map.1).reduce(|a, b| Vec2::new(a.x.max(b.x), a.y.max(b.y)));
        let (Some(low), Some(top)) = (low, top) else { return };
        let count = |length: f32| (length / cell).round().max(1.) as i32;
        let mut grid = Grid::new(count(top.x - low.x), count(top.y - low.y)).with_cell_size(cell).with_origin(low);
        for (_, _, at, _, rects) in &maps {
            for rect in rects {
                let from = (*at + rect.position - low) / f64::from(cell);
                let size = rect.size / f64::from(cell);
                for y in from.y.round() as i32..(from.y + size.y).round() as i32 {
                    for x in from.x.round() as i32..(from.x + size.x).round() as i32 {
                        grid.block(Vec2i::new(x, y));
                    }
                }
            }
        }
        self.grid = grid;
    }
}

/// Characters go where their walkers want to.
#[cfg(feature = "physics-flat")]
pub(crate) fn lead2(world: &mut World) {
    use crate::physics::Character2;
    let mut ways = Vec::new();
    for (entity, walker) in world.all::<Walker>() {
        if let Some(character) = world.get::<Character2>(entity) {
            let walk = Vec2::new(walker.wanted.x, walker.wanted.y);
            if character.walk != walk {
                ways.push((entity, walk));
            }
        }
    }
    for (entity, walk) in ways {
        if let Some(character) = world.get_mut::<Character2>(entity) {
            character.walk = walk;
        }
    }
}

/// Those that a character moves are not moved by the walker. `lift` gives how far their feet are below them.
pub(crate) fn prepare(world: &mut World, lift: impl Fn(&World, agentengine_world::Entity) -> Option<f32>) {
    let mut news = Vec::new();
    for (entity, walker) in world.all::<Walker>() {
        if let Some(lift) = lift(world, entity)
            && (walker.moves || walker.lift != lift)
        {
            news.push((entity, lift));
        }
    }
    for (entity, lift) in news {
        if let Some(walker) = world.get_mut::<Walker>(entity) {
            (walker.moves, walker.lift) = (false, lift);
        }
    }
}

#[cfg(feature = "physics")]
pub use space::Navigation;
#[cfg(feature = "physics")]
pub(crate) use space::{feet, lead};
#[cfg(feature = "physics")]
mod space {
    use super::*;
    use crate::physics::{Character, Collider, Physics, Shape};
    use agentengine_nav::{NavMesh, NavSettings, Piece};
    use agentengine_world::Entity;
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
}
