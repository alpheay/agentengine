//! Walkers in a flat world: a grid around the tiles, colliders and areas that are in their way.
use super::{OFTEN, WalkArea, WalkLink};
use agentengine_core::{Fault, Rect2, Vec2, Vec2i};
use agentengine_nav::{Goal, Grid, MAX_COST, Walker};
use agentengine_reflect::{Reflect, StateHash};
use agentengine_sprite::{Art, Tilemap, global2};
use agentengine_world::{Transform2, World};

/// Where walkers can go in a flat world seen from above: around the tiles with the tag `solid` and around colliders that
/// stand still. Keep it in the state and give it to [`Step::navigate2`](crate::Step::navigate2).
///
/// With tile maps the ground is as large as they are, and a cell is a tile, or a third of one if there are colliders or
/// areas too. Without any it lies around everybody who walks, and a cell is half of the radius of the slimmest one.
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Navigation2 {
    pub grid: Grid,
    /// The hash of what it was made of. 0 is none.
    #[reflect(memory)]
    made: u64,
}

/// A grid without its cells.
#[derive(Clone, Copy, PartialEq)]
struct Layout {
    cell: f32,
    low: Vec2,
    size: Vec2i,
    radius: Option<f32>,
}

/// The longest side in cells. More would only be slow.
const MOST: f32 = 1024.;
/// Up to this many cells away from the walkers and their goals, colliders count for the size of the ground.
const FAR: f32 = 160.;

/// The tiles of a map that are in the way, in the world.
struct Tiles {
    bounds: Rect2,
    tile: f32,
    solid: Vec<Rect2>,
}

struct Area {
    space: Rect2,
    cost: f32,
}

/// What stands around, by entity. Without physics there is nothing.
#[cfg(feature = "physics-flat")]
fn blocks(world: &World) -> Vec<crate::physics::Scenery2> {
    // The tiles are known already, and exactly.
    let wanted = |entity| !super::others::goes(world, entity) && !world.has::<Tilemap>(entity);
    crate::physics::scenery2(world, &wanted)
}
#[cfg(feature = "physics-flat")]
use crate::physics::{Block2, block2};
#[cfg(not(feature = "physics-flat"))]
use without::*;
#[cfg(not(feature = "physics-flat"))]
mod without {
    use super::*;
    use agentengine_world::Entity;
    pub struct Scenery {
        pub entity: Entity,
        pub hash: u64,
    }
    pub struct Block2;
    impl Block2 {
        pub fn bounds(&self) -> Rect2 {
            Rect2::default()
        }
        pub fn covers(&self, _: Rect2) -> bool {
            false
        }
    }
    pub fn blocks(_: &World) -> Vec<Scenery> {
        Vec::new()
    }
    pub fn block2(_: &World, _: Entity) -> Option<Block2> {
        None
    }
}

/// The box around all walkers of a flat world and their goals, and the smallest and the largest radius.
fn walkers(world: &World) -> Option<(Rect2, f32, f32)> {
    let mut all: Option<(Rect2, f32, f32)> = None;
    for (entity, walker) in world.all::<Walker>() {
        let Some(place) = world.get::<Transform2>(entity) else { continue };
        let goal = walker.goal.map(|goal| match goal {
            Goal::Point(point) => Vec2::new(point.x, point.y),
            Goal::Entity(goal) => global2(world, goal).origin,
        });
        let radius = if walker.radius.is_finite() { walker.radius.max(0.) } else { 0. };
        for point in [Some(place.position), goal].into_iter().flatten().filter(|point| point.is_finite()) {
            let point = Rect2::new(point, Vec2::ZERO);
            all = Some(all.map_or((point, radius, radius), |(space, slim, wide)| {
                (space.merge(point), slim.min(radius), wide.max(radius))
            }));
        }
    }
    all
}

fn tiles(world: &World, art: &Art) -> Vec<Tiles> {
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
        let solid = map.rects(art, "solid").into_iter().map(|rect| Rect2::new(at + rect.position, rect.size)).collect();
        maps.push(Tiles { bounds: Rect2::new(corner, size), tile: map.tile_size.x.min(map.tile_size.y), solid });
    }
    maps
}

impl Layout {
    fn of(grid: &Grid) -> Self {
        // A radius that nobody has set is half a cell.
        let radius = Some(grid.radius()).filter(|radius| *radius != grid.cell_size() / 2.);
        Self { cell: grid.cell_size(), low: grid.origin(), size: grid.size(), radius }
    }
    fn space(&self) -> Rect2 {
        Rect2::new(self.low, Vec2::from(self.size) * f64::from(self.cell))
    }
    /// The ground is as large as the tile maps.
    fn of_tiles(maps: &[Tiles], fine: bool, widest: f32) -> Option<Self> {
        let tile = maps.iter().map(|map| map.tile).reduce(f32::min)?;
        let space = maps.iter().map(|map| map.bounds).reduce(Rect2::merge)?;
        let count = |parts: f32| {
            let count = |length: f32| (length / tile * parts).round().max(1.) as i32;
            Vec2i::new(count(space.size.x), count(space.size.y))
        };
        // Three, because then the middle of a tile is the middle of a cell, and one tile is still wide enough.
        if fine && count(3.).x.max(count(3.).y) as f32 <= MOST {
            let radius = Some(widest.min(tile / 2.));
            return Some(Self { cell: tile / 3., low: space.position, size: count(3.), radius });
        }
        Some(Self { cell: tile, low: space.position, size: count(1.), radius: None })
    }
    /// The ground is around everybody who walks, with enough room to go around what stands there.
    fn of_walkers((near, slim, wide): (Rect2, f32, f32), blocks: &[Block2]) -> Self {
        let slim = if slim > 0. {
            slim
        } else if wide > 0. {
            wide
        } else {
            0.4
        };
        let longest = near.size.x.max(near.size.y);
        // One hundred times as wide as the slimmest one would take for ever.
        let cell = (slim / 2.).max(wide / 6.).max(longest / (MOST / 2.));
        let far = near.grow(f64::from(cell * FAR));
        let blocks = blocks.iter().map(Block2::bounds).filter(|block| far.intersects(*block));
        let space =
            blocks.map(|block| far.intersection(block)).fold(near, Rect2::merge).grow(f64::from(wide * 2. + cell * 8.));
        // On whole cells, so that the same wall has the same cells after the ground has grown.
        let low = (space.position / f64::from(cell)).floor();
        let high = (space.end() / f64::from(cell)).ceil();
        let size = Vec2i::new((high.x - low.x) as i32, (high.y - low.y) as i32);
        Self { cell, low: low * f64::from(cell), size, radius: Some(wide) }
    }
    /// Whether this one can stay when the other one would be right. To change it means that all paths are looked for
    /// again.
    fn is_enough_for(&self, other: &Self) -> bool {
        let room = |layout: &Self| f64::from(layout.size.x) * f64::from(layout.size.y);
        (self.cell, self.radius) == (other.cell, other.radius)
            && self.space().encloses(other.space().grow(f64::from(-other.cell * 4.)))
            && room(self) <= room(other) * 8.
    }
    /// The cells that a rectangle covers for the most part, or all that it touches.
    fn cells(&self, space: Rect2, touched: bool) -> impl Iterator<Item = Vec2i> + use<> {
        let from = (space.position - self.low) / f64::from(self.cell);
        let to = (space.end() - self.low) / f64::from(self.cell);
        let (from, to) = if touched { (from.floor(), to.ceil()) } else { (from.round(), to.round()) };
        let (from, to) = (Vec2i::from(from).maxi(0), Vec2i::from(to).min(self.size));
        (from.y..to.y).flat_map(move |y| (from.x..to.x).map(move |x| Vec2i::new(x, y)))
    }
    fn costs(&self, tiles: &[Tiles], areas: &[Area], blocks: &[Block2]) -> Vec<u8> {
        // A cell cannot cost less than 1, so where something is cheap all others cost more.
        let cheap = areas.iter().map(|area| area.cost).filter(|cost| *cost > 0.).fold(1f32, f32::min);
        let unit = (1. / cheap).clamp(1., 8.);
        let mut costs = vec![unit.round() as u8; self.size.x as usize * self.size.y as usize];
        let index = |cell: Vec2i| cell.y as usize * self.size.x as usize + cell.x as usize;
        for area in areas {
            let cost = (area.cost * unit).round().clamp(1., f32::from(MAX_COST));
            let cost = if area.cost.is_finite() { cost as u8 } else { 0 };
            self.cells(area.space, false).for_each(|cell| costs[index(cell)] = cost);
        }
        for rect in tiles.iter().flat_map(|map| &map.solid) {
            self.cells(*rect, false).for_each(|cell| costs[index(cell)] = 0);
        }
        for block in blocks {
            // What only touches the edge of a cell does not close it.
            for cell in self.cells(block.bounds(), true).filter(|cell| costs[index(*cell)] != 0).collect::<Vec<_>>() {
                let corner = self.low + Vec2::from(cell) * f64::from(self.cell);
                if block.covers(Rect2::new(corner, Vec2::splat(self.cell)).grow(f64::from(-self.cell * 0.2))) {
                    costs[index(cell)] = 0;
                }
            }
        }
        costs
    }
}

impl Navigation2 {
    pub(crate) fn look(&mut self, world: &World, art: &Art, tick: u64) -> Vec<Fault> {
        if self.made != 0 && !tick.is_multiple_of(OFTEN) {
            return Vec::new();
        }
        let links = world.all::<WalkLink>().filter(|(entity, _)| world.has::<Transform2>(*entity));
        let link = |entity| {
            let cause = format!("`{}` has a `link` in a flat world, where walkers know none", world.label(entity));
            Fault::new(cause).fix("leave a gap in the wall, or move the walker over with code")
        };
        let faults: Vec<Fault> = links.map(|(entity, _)| link(entity)).collect();
        let walkers = walkers(world);
        let tiles = tiles(world, art);
        if tiles.is_empty() && walkers.is_none() {
            return faults;
        }
        let areas: Vec<Area> = world
            .all::<WalkArea>()
            .filter(|(entity, _)| world.has::<Transform2>(*entity))
            .map(|(entity, area)| {
                let size = Vec2::new(area.size.x.abs(), area.size.y.abs());
                let space = Rect2::new(global2(world, entity).origin - size / 2., size);
                Area { space, cost: area.cost.unwrap_or(1.) }
            })
            .filter(|area| area.space.is_finite())
            .collect();
        let scenery = blocks(world);
        let (slim, wide) = walkers.map_or((0., 0.), |(_, slim, wide)| (slim, wide));

        let mut hash = StateHash::new();
        let rect = |rect: &Rect2, hash: &mut StateHash| {
            [rect.position.x, rect.position.y, rect.size.x, rect.size.y].iter().for_each(|n| hash.float32(*n));
        };
        [slim, wide].iter().for_each(|radius| hash.float32(*radius));
        for map in &tiles {
            rect(&map.bounds, &mut hash);
            hash.float32(map.tile);
            map.solid.iter().for_each(|solid| rect(solid, &mut hash));
        }
        for area in &areas {
            rect(&area.space, &mut hash);
            hash.float32(area.cost);
        }
        for block in &scenery {
            hash.word(block.entity.to_bits());
            hash.word(block.hash);
        }
        let hash = hash.finish().max(1);
        let old = Layout::of(&self.grid);
        let inside = !tiles.is_empty()
            || walkers.is_some_and(|(near, _, wide)| old.space().grow(f64::from(-wide - old.cell * 2.)).encloses(near));
        if hash == self.made && inside {
            return faults;
        }
        self.made = hash;

        let blocks: Vec<Block2> = scenery.iter().filter_map(|block| block2(world, block.entity)).collect();
        let layout = match walkers {
            // A crate that rolls away does not make the cells larger again.
            _ if !tiles.is_empty() => {
                let was_fine = tiles.iter().any(|map| old.cell < map.tile * 0.5) && old.size != Vec2i::ONE;
                Layout::of_tiles(&tiles, was_fine || !blocks.is_empty() || !areas.is_empty(), wide)
            }
            Some(walkers) => Some(Layout::of_walkers(walkers, &blocks)),
            None => None,
        };
        let Some(mut layout) = layout else { return faults };
        if tiles.is_empty() && old.is_enough_for(&layout) {
            layout = old;
        }
        let costs = layout.costs(&tiles, &areas, &blocks);
        if layout != old {
            let grid = Grid::new(layout.size.x, layout.size.y).with_cell_size(layout.cell).with_origin(layout.low);
            let grid = layout.radius.map_or(grid.clone(), |radius| grid.with_radius(radius));
            self.grid = grid.after(&self.grid);
        }
        self.grid.set_costs(&costs);
        faults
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
