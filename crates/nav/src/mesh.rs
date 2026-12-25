//! Meshes to walk on, built from the triangles of a level.
mod exact;
mod outline;
mod piece;
mod query;
mod reflect;
mod regions;
mod search;
mod tile;
mod triangles;
mod voxels;

pub use piece::Piece;
pub use query::RayHit;

use crate::NoPath;
use agentengine_core::math::real;
use agentengine_core::{Fault, Result, Vec3, jobs};
use agentengine_reflect::{Reflect, StateHash};
use piece::{BLOCKED, GROUND};
use std::collections::{BTreeMap, BTreeSet};
use tile::{Part, Plan, Tile};
use voxels::{Body, SIDES};

/// Who walks on a mesh, and how exact it is. The defaults suit a person, in metres.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct NavSettings {
    /// Of the widest walker. The mesh keeps this far away from walls and ledges.
    pub radius: f32,
    /// How much room a walker needs above the ground.
    pub height: f32,
    /// The steepest ground, in degrees.
    #[reflect(min = 0, max = 85)]
    pub slope: f32,
    /// The highest step. Less than half of `height`.
    pub step: f32,
    /// How exact walls are. `null` is half the radius. A quarter of the size takes about ten times as long.
    pub cell: Option<f32>,
    /// A place smaller than this many square metres that nothing leads to is left out, such as the top of a wall.
    pub smallest: f32,
    /// What a metre costs in each area, such as `{"road": 0.5, "mud": 4}`. Other areas cost 1, and `inf`
    /// forbids one.
    pub areas: BTreeMap<String, f32>,
}

impl Default for NavSettings {
    fn default() -> Self {
        Self { radius: 0.4, height: 1.8, slope: 45., step: 0.4, cell: None, smallest: 1., areas: BTreeMap::new() }
    }
}

/// A way that is not on the ground: a jump, a ladder, a door or a teleporter. Make one with [`Link::new`] and
/// give it to [`NavMesh::put_link`].
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Link {
    pub from: Vec3,
    pub to: Vec3,
    pub both_ways: bool,
    /// What kind it is, such as `"ladder"`. It has a cost like an area on the ground, see `areas` in
    /// [`NavSettings`], so a walker can avoid all ladders.
    pub area: String,
    /// As much as walking so many metres. `null` is the distance.
    pub cost: Option<f32>,
    /// Nobody takes one that is not open.
    pub open: bool,
    /// A walker stops at the link until the game lets it go with `Walker::cross`, for example when a door is open.
    pub wait: bool,
}

impl Default for Link {
    fn default() -> Self {
        Self {
            from: Vec3::ZERO,
            to: Vec3::ZERO,
            both_ways: true,
            area: "link".into(),
            cost: None,
            open: true,
            wait: false,
        }
    }
}

impl Link {
    /// Open, and in both directions. The ends are moved to the ground nearby.
    pub fn new(from: Vec3, to: Vec3) -> Self {
        Self { from, to, ..Self::default() }
    }
    pub fn one_way(mut self) -> Self {
        self.both_ways = false;
        self
    }
    pub fn area(mut self, area: &str) -> Self {
        self.area = area.to_owned();
        self
    }
    pub fn cost(mut self, metres: f32) -> Self {
        self.cost = Some(metres);
        self
    }
    pub fn wait(mut self) -> Self {
        self.wait = true;
        self
    }
}

/// One direction of a link that has ground at both ends, for each polygon that touches its start.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Joint {
    /// Polygons by their number in the whole mesh.
    from: u32,
    to: u32,
    start: Vec3,
    end: Vec3,
    /// The place of the link among all links.
    link: u32,
    /// In metres, without the factor of its area.
    cost: f32,
}

/// The ground of a level: convex polygons where the middle of a walker can be. It is made of tiles, so a change
/// only costs as much as the tiles that it touches.
#[derive(Clone, Debug)]
pub struct NavMesh {
    settings: NavSettings,
    pieces: BTreeMap<String, Piece>,
    links: BTreeMap<String, Link>,
    version: u64,

    // Everything below follows from what is above, whatever happened before.
    plan: Plan,
    /// The areas by number. 0 is where nobody can walk and 1 is normal ground.
    areas: Vec<String>,
    /// The tile at the lower corner, and how many there are in X and Z.
    low: (i32, i32),
    count: (i32, i32),
    tiles: Vec<Tile>,
    /// The number of the first polygon of each tile. One more than there are tiles.
    first: Vec<u32>,
    /// The number of the first portal of each tile, in the same way.
    doors: Vec<u32>,
    /// The tile of each polygon.
    tile_of: Vec<u32>,
    /// What is connected has the same number. 0 is too small to count.
    island: Vec<u32>,
    /// The same if nobody had a width.
    thin: Vec<u32>,
    /// By the polygon where they start.
    joints: Vec<Joint>,
    /// Links with an end in the air, and which end.
    loose: Vec<(String, NoPath)>,
    hash: u64,
}

/// A mesh without anything.
impl Default for NavMesh {
    fn default() -> Self {
        let settings = NavSettings::default();
        let plan = plan(&settings).expect("the defaults are right");
        let mut mesh = Self {
            settings,
            pieces: BTreeMap::new(),
            links: BTreeMap::new(),
            version: 0,
            plan,
            areas: vec![String::new(), GROUND.into()],
            low: (0, 0),
            count: (0, 0),
            tiles: Vec::new(),
            first: vec![0],
            doors: vec![0],
            tile_of: Vec::new(),
            island: Vec::new(),
            thin: Vec::new(),
            joints: Vec::new(),
            loose: Vec::new(),
            hash: 0,
        };
        // Its hash has to be the same as after it was saved and read.
        mesh.finish();
        mesh
    }
}

/// What the game has put in decides what the mesh is.
impl PartialEq for NavMesh {
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version
            && self.settings == other.settings
            && self.links == other.links
            && self.pieces == other.pieces
    }
}

/// More tiles than this are a mistake, such as one triangle far away.
const MOST_TILES: i64 = 1 << 17;

fn plan(settings: &NavSettings) -> Result<Plan> {
    let NavSettings { radius, height, slope, step, cell, .. } = *settings;
    let wrong = |cause: String, fix: String| Err(Fault::new(format!("the settings of a mesh: {cause}")).fix(fix));
    for (name, value, least) in [("radius", radius, 0.), ("height", height, 0.001), ("step", step, 0.)] {
        if !value.is_finite() || value < least {
            return wrong(format!("`{name}` cannot be {value}"), format!("give `{name}` a size in metres"));
        }
    }
    if !(0. ..=85.).contains(&slope) {
        return wrong(format!("`slope` cannot be {slope}"), "use 0 to 85 degrees".into());
    }
    if step * 2. >= height {
        let cause = format!("a step of {step} is too high for a height of {height}");
        return wrong(cause, format!("use a `step` below {}", height / 2.));
    }
    // From one cell to the next, a slope must not be higher than a step.
    let rise = real::tan(f64::from(slope).to_radians()) as f32;
    let widest = if rise > 0.001 { step / rise } else { f32::INFINITY };
    let cell = match cell {
        None => (if radius > 0. { radius / 2. } else { height / 10. }).min(widest.max(height / 100.)),
        Some(cell) if !cell.is_finite() || cell <= 0. => {
            return wrong(format!("`cell` cannot be {cell}"), "leave it out, or use half the radius".into());
        }
        Some(cell) => cell,
    };
    if cell > widest * 1.001 {
        let cause = format!("over a cell of {cell} a slope of {slope} degrees rises more than a step of {step}");
        return wrong(cause, format!("use a `cell` of at most {widest}, a higher `step` or a lower `slope`"));
    }
    if radius / cell > 40. {
        let cause = format!("a cell of {cell} is too small for a radius of {radius}");
        return wrong(cause, format!("use a `cell` of {} or more", radius / 40.));
    }
    let upright = real::cos(f64::from(slope).to_radians()) as f32 - 1e-4;
    let border = (radius / cell).ceil() as i32 + 3;
    Ok(Plan { body: Body { radius, height, step, upright }, cell, size: 64, border })
}

/// Follow the parts of a group up to the one that stands for all.
fn root(parent: &mut [u32], mut item: u32) -> u32 {
    while parent[item as usize] != item {
        parent[item as usize] = parent[parent[item as usize] as usize];
        item = parent[item as usize];
    }
    item
}
fn unite(parent: &mut [u32], a: u32, b: u32) {
    let (a, b) = (root(parent, a), root(parent, b));
    parent[a.max(b) as usize] = a.min(b);
}

impl NavMesh {
    /// Build the mesh of a level from its parts, each with a name of its own.
    ///
    /// ```
    /// # use agentengine_nav::*;
    /// # use agentengine_core::{Aabb, Vec3};
    /// let floor = [Vec3::new(0., 0., 0.), Vec3::new(0., 0., 10.), Vec3::new(10., 0., 10.), Vec3::new(10., 0., 0.)];
    /// let wall = Piece::block(Aabb::new(Vec3::new(4., 0., 0.), Vec3::new(1., 3., 8.)));
    /// let floor = Piece::triangles(&floor, &[0, 1, 2, 0, 2, 3]);
    /// let mesh = NavMesh::build(NavSettings::default(), [("floor", floor), ("wall", wall)])?;
    /// let path = mesh.path(Vec3::new(1., 0., 1.), Vec3::new(9., 0., 1.)).unwrap();
    /// assert!((17. ..19.).contains(&path.length()));
    /// # Ok::<(), agentengine_core::Fault>(())
    /// ```
    pub fn build<N: Into<String>>(settings: NavSettings, pieces: impl IntoIterator<Item = (N, Piece)>) -> Result<Self> {
        let mut mesh = Self { plan: plan(&settings)?, settings, ..Self::default() };
        mesh.put_all(pieces.into_iter().map(|(name, piece)| (name, Some(piece))))?;
        mesh.version = 0;
        mesh.finish();
        if mesh.polygon_count() == 0 && !mesh.pieces.is_empty() {
            return Err(mesh.nothing());
        }
        Ok(mesh)
    }

    /// Why no polygon has come out.
    fn nothing(&self) -> Fault {
        let (mut up, mut down, mut steep) = (0, 0, 0);
        for [a, b, c] in self.pieces.values().filter(|piece| !piece.zone).flat_map(Piece::each_triangle) {
            let normal = (b - a).cross(c - a).normalized();
            match normal.y {
                y if y >= self.plan.body.upright => up += 1,
                y if y <= -self.plan.body.upright => down += 1,
                _ => steep += 1,
            }
        }
        let fault = Fault::new(format!(
            "there is nothing to walk on: {up} triangles face up, {down} face down and {steep} are too steep"
        ));
        fault.fix(match (up, down) {
            (0, 1..) => "the triangles go around in the wrong direction: call `two_sided()` on the piece",
            (0, 0) => "check that Y is up in the level, or allow a steeper `slope`",
            _ => "the ground may be too narrow for the `radius`, too low for the `height` or below `smallest`",
        })
    }

    pub fn settings(&self) -> &NavSettings {
        &self.settings
    }
    pub fn pieces(&self) -> &BTreeMap<String, Piece> {
        &self.pieces
    }
    pub fn links(&self) -> &BTreeMap<String, Link> {
        &self.links
    }
    /// Grows with every change.
    pub fn version(&self) -> u64 {
        self.version
    }
    pub fn polygon_count(&self) -> usize {
        self.tile_of.len()
    }
    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    /// Add a piece, or replace the one of this name, while the game runs: a wall that somebody has built or a
    /// door that has closed. Only the tiles that it touches are built again.
    pub fn put(&mut self, name: &str, piece: Piece) -> Result<()> {
        self.put_all([(name, Some(piece))])
    }
    /// Take a piece away. `false` if there is none of this name.
    pub fn remove(&mut self, name: &str) -> bool {
        self.pieces.contains_key(name) && self.put_all([(name, None)]).is_ok()
    }

    /// Change many pieces at once, which builds each tile only once. `None` takes one away.
    pub fn put_all<N: Into<String>>(&mut self, changes: impl IntoIterator<Item = (N, Option<Piece>)>) -> Result<()> {
        let changes: Vec<(String, Option<Piece>)> = changes.into_iter().map(|(name, p)| (name.into(), p)).collect();
        for (name, piece) in &changes {
            piece.as_ref().map_or(Ok(()), |piece| piece.check(name))?;
        }
        let mut pieces = self.pieces.clone();
        // Where something has changed, before and after.
        let mut touched = Vec::new();
        for (name, piece) in changes {
            let old = match piece {
                Some(piece) => {
                    touched.extend(piece.bounds());
                    pieces.insert(name, piece)
                }
                None => pieces.remove(&name),
            };
            touched.extend(old.and_then(|old| old.bounds()));
        }
        let (low, count) = self.extent(&pieces)?;
        let areas = self.names(&pieces)?;

        self.pieces = pieces;
        self.version += 1;
        let areas_before = std::mem::replace(&mut self.areas, areas);
        if areas_before != self.areas {
            let number = |name: &String| self.areas.iter().position(|new| new == name).unwrap_or(0) as u8;
            let new: Vec<u8> = areas_before.iter().map(number).collect();
            for poly in self.tiles.iter_mut().flat_map(|tile| &mut tile.polys) {
                poly.area = new[poly.area as usize];
            }
        }
        let mut before = std::mem::take(&mut self.tiles);
        let place = |at: (i32, i32), low: (i32, i32), count: (i32, i32)| {
            let (x, z) = (at.0 - low.0, at.1 - low.1);
            ((0..count.0).contains(&x) && (0..count.1).contains(&z)).then(|| (z * count.0 + x) as usize)
        };
        let mut tiles = Vec::with_capacity((count.0 * count.1) as usize);
        for z in 0..count.1 {
            for x in 0..count.0 {
                let at = (low.0 + x, low.1 + z);
                let old = place(at, self.low, self.count).map(|old| std::mem::take(&mut before[old]));
                tiles.push(old.unwrap_or_else(|| Tile::empty(at)));
            }
        }
        let moved = (low, count) != (self.low, self.count);
        (self.tiles, self.low, self.count) = (tiles, low, count);

        let mut again = BTreeSet::new();
        for (from, to) in touched {
            let (a, b) = (self.tile_at(from, 1), self.tile_at(to, -1));
            for z in a.1.max(low.1)..=b.1.min(low.1 + count.1 - 1) {
                for x in a.0.max(low.0)..=b.0.min(low.0 + count.0 - 1) {
                    again.extend(place((x, z), low, count));
                }
            }
        }
        let again: Vec<usize> = again.into_iter().collect();
        let parts = self.parts(&again);
        let work: Vec<(usize, &Vec<Part>)> = again.iter().copied().zip(&parts).collect();
        let built = jobs::map(&work, |(tile, parts)| Tile::build(&self.plan, self.tiles[*tile].at, parts));
        for (place, tile) in again.iter().zip(built) {
            self.tiles[*place] = tile;
        }
        // The numbers of all tiles have changed when the mesh has grown.
        let near: BTreeSet<usize> = if moved {
            (0..self.tiles.len()).collect()
        } else {
            again.iter().flat_map(|tile| self.around(*tile).into_iter().flatten().chain([*tile])).collect()
        };
        self.connect(&near.into_iter().collect::<Vec<_>>());
        self.finish();
        Ok(())
    }

    /// The tile of a point, moved by the border of a tile to the lower or the higher side.
    fn tile_at(&self, point: Vec3, lower: i32) -> (i32, i32) {
        let border = (lower * (self.plan.border + 1)) as f32 * self.plan.cell;
        let at = |v: f32| ((v - border) / self.plan.tile()).floor() as i32;
        (at(point.x), at(point.z))
    }

    /// The tiles that cover all pieces.
    fn extent(&self, pieces: &BTreeMap<String, Piece>) -> Result<((i32, i32), (i32, i32))> {
        let mut all: Option<(Vec3, Vec3)> = None;
        let mut widest = ("", 0f32);
        for (name, piece) in pieces.iter().filter(|(_, piece)| !piece.zone) {
            let Some((low, high)) = piece.bounds() else { continue };
            let far = [low, high].map(|v| v.x.abs().max(v.z.abs()));
            if far[0].max(far[1]) >= widest.1 {
                widest = (name, far[0].max(far[1]));
            }
            all = Some(all.map_or((low, high), |(a, b)| (a.min(low), b.max(high))));
        }
        let Some((low, high)) = all else { return Ok(((0, 0), (0, 0))) };
        let tile = f64::from(self.plan.tile());
        let at = |v: f32| (f64::from(v) / tile).floor();
        let (wide, deep) = (at(high.x) - at(low.x) + 1., at(high.z) - at(low.z) + 1.);
        // Beyond this, a float is not exact enough for a cell.
        if wide * deep > MOST_TILES as f64 || f64::from(widest.1) > f64::from(self.plan.cell) * 4e6 {
            let cause = format!(
                "the level is too large for a cell of {}: {:.0} x {:.0} metres, and `{}` reaches {:.0} metres away",
                self.plan.cell,
                high.x - low.x,
                high.z - low.z,
                widest.0,
                widest.1
            );
            return Err(Fault::new(cause).fix("look for a stray triangle, use a larger `cell`, or several meshes"));
        }
        Ok(((at(low.x) as i32, at(low.z) as i32), (wide as i32, deep as i32)))
    }

    /// All areas that something has, in an order that depends on nothing else.
    fn names(&self, pieces: &BTreeMap<String, Piece>) -> Result<Vec<String>> {
        let used = pieces.values().map(|piece| &piece.area).chain(self.settings.areas.keys());
        let used: BTreeSet<&String> = used.filter(|name| !matches!(name.as_str(), "" | GROUND | BLOCKED)).collect();
        if used.len() > 250 {
            return Err(Fault::new(format!("a mesh cannot have {} areas", used.len())).fix("use at most 250"));
        }
        Ok([String::new(), GROUND.into()].into_iter().chain(used.into_iter().cloned()).collect())
    }
    fn area(&self, name: &str) -> u8 {
        match name {
            "" => 1,
            BLOCKED => 0,
            _ => self.areas.iter().position(|area| area == name).unwrap_or(1) as u8,
        }
    }

    /// What lies in each of these tiles.
    fn parts(&self, tiles: &[usize]) -> Vec<Vec<Part>> {
        let mut parts: Vec<Vec<Part>> = tiles.iter().map(|_| Vec::new()).collect();
        let mut wanted = vec![usize::MAX; self.tiles.len()];
        tiles.iter().enumerate().for_each(|(i, tile)| wanted[*tile] = i);
        // Which of them a box touches.
        let within = |low: Vec3, high: Vec3| {
            let (a, b) = (self.tile_at(low, 1), self.tile_at(high, -1));
            let (x0, z0) = ((a.0 - self.low.0).max(0), (a.1 - self.low.1).max(0));
            let (x1, z1) = ((b.0 - self.low.0).min(self.count.0 - 1), (b.1 - self.low.1).min(self.count.1 - 1));
            let count = self.count.0;
            (z0..=z1).flat_map(move |z| (x0..=x1).map(move |x| (z * count + x) as usize))
        };
        for piece in self.pieces.values() {
            let Some((low, high)) = piece.bounds() else { continue };
            let area = self.area(&piece.area);
            let mut near = within(low, high).map(|tile| wanted[tile]).filter(|i| *i != usize::MAX).peekable();
            if near.peek().is_none() {
                continue;
            }
            if piece.zone {
                near.for_each(|i| parts[i].push(Part::Zone { low, high, area }));
                continue;
            }
            // The list of a tile is made when the first triangle comes.
            let mut lists: BTreeMap<usize, Vec<[Vec3; 3]>> = BTreeMap::new();
            for [a, b, c] in piece.each_triangle() {
                for tile in within(a.min(b).min(c), a.max(b).max(c)) {
                    if wanted[tile] != usize::MAX {
                        lists.entry(wanted[tile]).or_default().push([a, b, c]);
                    }
                }
            }
            for (i, triangles) in lists {
                let (two_sided, solid) = (piece.two_sided, piece.solid);
                parts[i].push(Part::Surface { triangles, area, two_sided, solid });
            }
        }
        parts
    }

    /// The tiles on the four sides of one.
    fn around(&self, tile: usize) -> [Option<usize>; 4] {
        let (x, z) = (tile as i32 % self.count.0, tile as i32 / self.count.0);
        SIDES.map(|(dx, dz)| {
            let (x, z) = (x + dx, z + dz);
            let inside = x >= 0 && z >= 0 && x < self.count.0 && z < self.count.1;
            inside.then(|| (z * self.count.0 + x) as usize)
        })
    }
    fn connect(&mut self, tiles: &[usize]) {
        let links = jobs::map(tiles, |tile| {
            let around = self.around(*tile).map(|other| other.map(|other| (other as u32, &self.tiles[other])));
            self.tiles[*tile].connect(*tile as u32, &self.plan, around)
        });
        for (tile, links) in tiles.iter().zip(links) {
            self.tiles[*tile].take(links);
        }
    }

    /// Everything that concerns the whole mesh. It is little enough to do it again after each change.
    fn finish(&mut self) {
        (self.first, self.doors) = (vec![0], vec![0]);
        self.tile_of.clear();
        for (i, tile) in self.tiles.iter().enumerate() {
            self.tile_of.extend(std::iter::repeat_n(i as u32, tile.polys.len()));
            self.first.push(self.tile_of.len() as u32);
            self.doors.push(self.doors[i] + tile.portals.len() as u32);
        }
        let count = self.tile_of.len() as u32;

        // Links hold on to the ground first, so that a small platform with a ladder counts.
        self.island = vec![1; count as usize];
        self.joints.clear();
        self.loose.clear();
        for (number, (name, link)) in self.links.iter().enumerate() {
            let ends = [(link.from, NoPath::NoStart), (link.to, NoPath::NoGoal)].map(|(end, why)| {
                self.locate(end, self.within()).map(|place| (self.touching(place), place.at)).ok_or(why)
            });
            match ends {
                [Ok((from, start)), Ok((to, end))] => {
                    if link.open {
                        let cost = link.cost.filter(|cost| *cost >= 0.).unwrap_or(start.distance_to(end) as f32);
                        let joint = Joint { from: 0, to: to[0], start, end, link: number as u32, cost };
                        self.joints.extend(from.iter().map(|poly| Joint { from: *poly, ..joint }));
                        if link.both_ways {
                            let back = Joint { to: from[0], start: end, end: start, ..joint };
                            self.joints.extend(to.iter().map(|poly| Joint { from: *poly, ..back }));
                        }
                    }
                }
                [start, end] => {
                    self.loose.extend([start, end].into_iter().filter_map(|e| Some((name.clone(), e.err()?))))
                }
            }
        }
        self.joints.sort_by_key(|joint| (joint.from, joint.link));

        let mut island: Vec<u32> = (0..count).collect();
        for poly in 0..count {
            let (tile, local) = self.split(poly);
            for portal in self.tiles[tile].portals_of(local) {
                unite(&mut island, poly, self.number(portal.tile as usize, portal.poly as usize));
            }
        }
        self.joints.iter().for_each(|joint| unite(&mut island, joint.from, joint.to));
        let mut size = vec![0f32; count as usize];
        for poly in 0..count {
            let (tile, local) = self.split(poly);
            size[root(&mut island, poly) as usize] += self.tiles[tile].polys[local].size;
        }
        self.joints.iter().for_each(|joint| size[root(&mut island, joint.from) as usize] = f32::INFINITY);
        self.island = (0..count)
            .map(|poly| {
                let root = root(&mut island, poly);
                if size[root as usize] < self.settings.smallest { 0 } else { root + 1 }
            })
            .collect();
        self.thin = self.thin_islands();

        let mut hash = StateHash::new();
        self.settings.hash_state(&mut hash);
        self.pieces.hash_state(&mut hash);
        self.pieces.values().filter_map(|piece| piece.grid.as_ref()).for_each(|grid| grid.hash_state(&mut hash));
        self.links.hash_state(&mut hash);
        hash.word(self.version);
        self.hash = hash.finish();
    }

    /// What would be connected if walkers had no width.
    fn thin_islands(&self) -> Vec<u32> {
        // Each tile has its own numbers. Put them one after the other.
        let mut starts = vec![0u32];
        for tile in &self.tiles {
            let highest = tile.thin.iter().map(|thin| thin.number).chain(tile.thin_of.iter().copied()).max();
            starts.push(starts[starts.len() - 1] + u32::from(highest.unwrap_or(0)) + 1);
        }
        let mut parent: Vec<u32> = (0..starts[self.tiles.len()]).collect();
        for tile in 0..self.tiles.len() {
            let around = self.around(tile);
            for side in [1, 2] {
                let Some(other) = around[side as usize] else { continue };
                for (a, b) in self.tiles[tile].thin_pairs(side, &self.tiles[other], self.plan.body.step) {
                    unite(&mut parent, starts[tile] + u32::from(a), starts[other] + u32::from(b));
                }
            }
        }
        let of = |poly: u32| {
            let (tile, local) = self.split(poly);
            starts[tile] + u32::from(self.tiles[tile].thin_of[local])
        };
        self.joints.iter().for_each(|joint| unite(&mut parent, of(joint.from), of(joint.to)));
        (0..self.tile_of.len() as u32).map(|poly| root(&mut parent, of(poly))).collect()
    }

    /// The number of a polygon in the whole mesh.
    fn number(&self, tile: usize, poly: usize) -> u32 {
        self.first[tile] + poly as u32
    }
    /// The tile of a polygon, and its number there.
    fn split(&self, poly: u32) -> (usize, usize) {
        let tile = self.tile_of[poly as usize] as usize;
        (tile, (poly - self.first[tile]) as usize)
    }

    /// Add a way that is not on the ground, or replace the one of this name. It fails if there is nothing to walk
    /// on at one of its ends. Walkers show the name while they are on it.
    pub fn put_link(&mut self, name: &str, link: Link) -> Result<()> {
        for (end, point, why) in [("start", link.from, NoPath::NoStart), ("end", link.to, NoPath::NoGoal)] {
            if self.locate(point, self.within()).is_none() {
                let far = self.locate(point, self.within() * 20.);
                let near = far.map_or(String::new(), |place| format!(". The nearest place is {}", text(place.at)));
                let cause = format!("link `{name}`: no ground near its {end} at {}{near}", text(point));
                return Err(Fault::new(cause).fix(why.fix()));
            }
        }
        self.links.insert(name.to_owned(), link);
        self.version += 1;
        self.finish();
        Ok(())
    }
    pub fn remove_link(&mut self, name: &str) -> bool {
        let found = self.links.remove(name).is_some();
        if found {
            self.version += 1;
            self.finish();
        }
        found
    }
    /// Open or close a link, such as a door. It costs much less than a piece that comes and goes. `false` if there
    /// is no link of this name.
    pub fn open_link(&mut self, name: &str, open: bool) -> bool {
        let Some(link) = self.links.get_mut(name) else { return false };
        if link.open != open {
            link.open = open;
            self.version += 1;
            self.finish();
        }
        true
    }
    /// Change what a metre costs in an area.
    pub fn set_area_cost(&mut self, area: &str, cost: f32) {
        let area_is_new = !self.areas.iter().any(|known| known == area);
        self.settings.areas.insert(area.to_owned(), cost);
        self.version += 1;
        if !area_is_new || self.put_all(std::iter::empty::<(String, _)>()).is_err() {
            self.finish();
        }
    }

    /// What is wrong with the mesh although it could be built: links with an end in the air.
    pub fn problems(&self) -> Vec<Fault> {
        let fault = |(name, why): &(String, NoPath)| {
            let link = &self.links[name];
            let (end, at) = if *why == NoPath::NoStart { ("start", link.from) } else { ("end", link.to) };
            Fault::new(format!("link `{name}`: no ground near its {end} at {}", text(at)))
                .fix("move it onto the ground, or remove it together with the ground")
        };
        self.loose.iter().map(fault).collect()
    }
}

/// A point as it is easy to read.
pub(crate) fn text(point: Vec3) -> String {
    let short = |v: f32| (f64::from(v) * 100.).round() / 100.;
    format!("({}, {}, {})", short(point.x), short(point.y), short(point.z))
}
