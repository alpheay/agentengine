//! A square of the mesh, which can be built again without the rest.
use super::outline::{Corner, Edge, OUTSIDE, WALL, outlines};
use super::regions::{Inside, NOWHERE, Regions, thin};
use super::triangles::{Beside, polygons};
use super::voxels::{Body, NONE, Places, SIDES, Solid};
use agentengine_core::{Vec2, Vec3};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Everything that a tile needs to know about the mesh.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plan {
    pub body: Body,
    pub cell: f32,
    /// Cells along one side of a tile.
    pub size: i32,
    /// Cells around a tile that are looked at because they change what is inside.
    pub border: i32,
}

impl Plan {
    pub fn tile(&self) -> f32 {
        self.cell * self.size as f32
    }
    /// The box in X and Z from which a tile takes triangles.
    pub fn reach(&self, (x, z): (i32, i32)) -> (Vec2, Vec2) {
        let border = self.border as f32 * self.cell;
        let low = Vec2::new(x as f32 * self.tile(), z as f32 * self.tile());
        (low - Vec2::splat(border), low + Vec2::splat(self.tile() + border))
    }
}

/// A piece as a tile sees it.
pub(crate) enum Part {
    Surface { triangles: Vec<[Vec3; 3]>, area: u8, two_sided: bool, solid: bool },
    Zone { low: Vec3, high: Vec3, area: u8 },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Poly {
    /// Its corners in the list of the tile.
    pub first: u32,
    pub count: u32,
    pub area: u8,
    region: u16,
    /// The box around it, with the heights of the ground inside.
    pub low: Vec3,
    pub high: Vec3,
    /// In square metres, seen from above.
    pub size: f32,
}

/// An edge at the side of a tile that leads to the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Gate {
    pub poly: u32,
    /// Index into `SIDES`.
    pub side: u8,
    region: u16,
    /// Along the side, in cells, from the lower to the higher.
    from: i32,
    to: i32,
}

/// The way from one polygon to another, with its left and its right end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Portal {
    pub tile: u32,
    pub poly: u32,
    pub left: Vec3,
    pub right: Vec3,
}

/// Heights of the ground, for the cells of a tile and one around it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Heights {
    first: Vec<u32>,
    region: Vec<u16>,
    floor: Vec<f32>,
}

/// How a cell at the side of a tile is connected when nobody has a width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Thin {
    side: u8,
    along: i32,
    floor: f32,
    pub number: u16,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tile {
    pub at: (i32, i32),
    pub corners: Vec<Vec3>,
    pub polys: Vec<Poly>,
    /// Ways inside of the tile, by polygon.
    inner: Vec<(u32, Portal)>,
    /// Walls, by polygon.
    solid: Vec<(u32, [Vec3; 2])>,
    pub gates: Vec<Gate>,
    /// Most of the memory. A copy of the mesh shares it.
    heights: Arc<Heights>,
    /// The height of each region that is flat.
    flat: Vec<Option<f32>>,
    pub thin: Vec<Thin>,
    /// For each polygon the number that `thin` has for it.
    pub thin_of: Vec<u16>,

    // From here on it depends on the tiles around: see `NavMesh::connect`.
    pub portals: Vec<Portal>,
    /// Where those of a polygon start. One more than there are polygons.
    pub portal_first: Vec<u32>,
    pub walls: Vec<[Vec3; 2]>,
    pub wall_first: Vec<u32>,
}

impl Tile {
    pub fn empty(at: (i32, i32)) -> Self {
        Self { at, portal_first: vec![0], wall_first: vec![0], ..Self::default() }
    }
    pub fn build(plan: &Plan, at: (i32, i32), parts: &[Part]) -> Self {
        let mut tile = Self::empty(at);
        let width = plan.size + 2 * plan.border;
        let corner = plan.reach(at).0;
        let mut solid = Solid::new((corner.x, corner.y), plan.cell, width as usize, plan.body);
        for part in parts {
            if let Part::Surface { triangles, area, two_sided, solid: filled } = part {
                solid.add(triangles.iter().copied(), *area, *two_sided, *filled);
            }
        }
        let mut places = Places::new(&solid);
        if places.count() == 0 {
            return tile;
        }
        for part in parts {
            if let Part::Zone { low, high, area } = part {
                let local = |v: &Vec3| ((v.x - corner.x) / plan.cell, v.y, (v.z - corner.y) / plan.cell);
                places.mark(local(low), local(high), *area);
            }
        }
        let inside = Inside { border: plan.border, size: plan.size };
        let connected = thin(&places, inside);
        places.shrink(plan.body.radius / plan.cell);
        let regions = Regions::new(&places, inside, connected);
        tile.keep_thin(&places, &regions, inside);
        tile.keep_heights(&places, &regions, inside);
        tile.make_polygons(plan, &outlines(&places, &regions, inside), &regions, &places, inside);
        tile
    }

    fn keep_thin(&mut self, places: &Places, regions: &Regions, inside: Inside) {
        for place in 0..places.count() {
            let (x, z) = places.cell(place);
            let (x, z, last) = (x - inside.border, z - inside.border, inside.size - 1);
            if regions.thin[place] == NOWHERE {
                continue;
            }
            for (side, (edge, along)) in [(x == 0, z), (z == last, x), (x == last, z), (z == 0, x)].iter().enumerate() {
                if *edge {
                    let (side, floor, number) = (side as u8, places.floor[place], regions.thin[place]);
                    self.thin.push(Thin { side, along: *along, floor, number });
                }
            }
        }
    }

    fn keep_heights(&mut self, places: &Places, regions: &Regions, inside: Inside) {
        let mut heights = Heights::default();
        let mut ranges = vec![(f32::INFINITY, f32::NEG_INFINITY); regions.areas.len()];
        for (region, floor) in regions.near.iter().zip(&places.floor) {
            let range = &mut ranges[*region as usize];
            *range = (range.0.min(*floor), range.1.max(*floor));
        }
        self.flat = ranges.iter().map(|(low, high)| (high - low < 1e-4).then_some(*low)).collect();
        if self.flat.iter().skip(1).all(Option::is_some) {
            return;
        }
        for z in -1..=inside.size {
            for x in -1..=inside.size {
                heights.first.push(heights.floor.len() as u32);
                for place in places.at(x + inside.border, z + inside.border) {
                    let region = regions.near[place];
                    if region != NOWHERE && self.flat[region as usize].is_none() {
                        heights.region.push(region);
                        heights.floor.push(places.floor[place]);
                    }
                }
            }
        }
        heights.first.push(heights.floor.len() as u32);
        heights.first.shrink_to_fit();
        heights.region.shrink_to_fit();
        heights.floor.shrink_to_fit();
        self.heights = heights.into();
    }

    /// The height of a region in a cell.
    fn floor(&self, size: i32, region: u16, x: i32, z: i32) -> Option<f32> {
        if let Some(flat) = self.flat[region as usize] {
            return Some(flat);
        }
        if x < -1 || z < -1 || x > size || z > size {
            return None;
        }
        let cell = (z + 1) as usize * (size + 2) as usize + (x + 1) as usize;
        let range = self.heights.first[cell] as usize..self.heights.first[cell + 1] as usize;
        let at = self.heights.region[range.clone()].iter().position(|r| *r == region)?;
        Some(self.heights.floor[range.start + at])
    }

    /// The height of the ground at a point of a polygon, from the four cells around it.
    pub fn height(&self, plan: &Plan, poly: usize, x: f32, z: f32) -> f32 {
        let poly = &self.polys[poly];
        if let Some(flat) = self.flat[poly.region as usize] {
            return flat;
        }
        let low = Vec2::new(self.at.0 as f32, self.at.1 as f32) * f64::from(plan.tile());
        let (x, z) = ((x - low.x) / plan.cell - 0.5, (z - low.y) / plan.cell - 0.5);
        let (cx, cz) = (x.floor(), z.floor());
        let (mut sum, mut weights) = (0., 0.);
        for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let share = |d: i32, part: f32| if d == 0 { 1. - part } else { part };
            let weight = share(dx, x - cx) * share(dz, z - cz);
            if let Some(floor) = self.floor(plan.size, poly.region, cx as i32 + dx, cz as i32 + dz) {
                (sum, weights) = (sum + floor * weight, weights + weight);
            }
        }
        if weights > 1e-3 {
            return sum / weights;
        }
        // Outside of what is known, take the nearest.
        let (x, z) = (cx as i32, cz as i32);
        let around = (-3..=3).flat_map(|dz| (-3..=3).map(move |dx| (dx, dz)));
        let near = around
            .filter_map(|(dx, dz)| Some((dx * dx + dz * dz, self.floor(plan.size, poly.region, x + dx, z + dz)?)));
        near.min_by_key(|(far, _)| *far).map_or((poly.low.y + poly.high.y) / 2., |(_, floor)| floor)
    }

    fn make_polygons(
        &mut self,
        plan: &Plan,
        outlines: &[Vec<Edge>],
        regions: &Regions,
        places: &Places,
        inside: Inside,
    ) {
        let low = Vec2::new(self.at.0 as f32, self.at.1 as f32) * f64::from(plan.tile());
        let mut thin_of_region = vec![NOWHERE; regions.areas.len()];
        for place in 0..places.count() {
            thin_of_region[regions.of[place] as usize] = regions.thin[place];
        }
        // Edges between two regions, to find the polygon on the other side.
        let mut seams: BTreeMap<(u16, u16, Corner, Corner), u32> = BTreeMap::new();
        let mut open = Vec::new();
        for (region, outline) in outlines.iter().enumerate() {
            let region = region as u16;
            // What a cell of the region around a corner has as its height.
            let height = |tile: &Self, [x, z]: Corner| {
                let around = [(-1, -1), (0, -1), (-1, 0), (0, 0)].map(|(dx, dz)| (x + dx, z + dz));
                let floors = around.iter().filter_map(|(x, z)| tile.floor(inside.size, region, *x, *z));
                let (sum, count) = floors.fold((0., 0.), |(sum, count), floor| (sum + floor, count + 1.));
                (count > 0.).then(|| sum / count)
            };
            let base = self.polys.len() as u32;
            for shape in polygons(outline) {
                let number = self.polys.len() as u32;
                let first = self.corners.len() as u32;
                let known: Vec<Option<f32>> = shape.corners.iter().map(|corner| height(self, *corner)).collect();
                let any = known.iter().flatten().next().copied().unwrap_or(0.);
                for (corner, height) in shape.corners.iter().zip(&known) {
                    self.corners.push(Vec3::new(
                        low.x + corner[0] as f32 * plan.cell,
                        height.unwrap_or(any),
                        low.y + corner[1] as f32 * plan.cell,
                    ));
                }
                let points = &self.corners[first as usize..];
                let (mut from, mut to) =
                    points.iter().fold((points[0], points[0]), |(low, high), p| (low.min(*p), high.max(*p)));
                // The ground between the corners can be higher or lower.
                if self.flat[region as usize].is_none() {
                    let bound = |v: f32, low: f32| ((v - low) / plan.cell).round() as i32;
                    for z in bound(from.z, low.y)..=bound(to.z, low.y) {
                        for x in bound(from.x, low.x)..=bound(to.x, low.x) {
                            if let Some(floor) = self.floor(inside.size, region, x, z) {
                                (from.y, to.y) = (from.y.min(floor), to.y.max(floor));
                            }
                        }
                    }
                }
                let count = shape.corners.len();
                let size: f64 = (2..count)
                    .map(|i| {
                        let (a, b) = (points[i - 1] - points[0], points[i] - points[0]);
                        f64::from(a.x * b.z - a.z * b.x) / 2.
                    })
                    .sum();
                for (i, beside) in shape.sides.iter().enumerate() {
                    let (a, b) = (shape.corners[i], shape.corners[(i + 1) % count]);
                    // Seen from inside, the edge goes against the clock in X and Z. With Z towards the viewer
                    // that is with the clock, so it starts at the left.
                    let (left, right) = (points[i], points[(i + 1) % count]);
                    let to = |poly: u32| Portal { tile: u32::MAX, poly, left, right };
                    match *beside {
                        Beside::Polygon(other) => self.inner.push((number, to(base + other as u32))),
                        Beside::Edge(WALL) => self.solid.push((number, [left, right])),
                        Beside::Edge(side) if side >= OUTSIDE => {
                            let side = (side - OUTSIDE) as u8;
                            let axis = usize::from(SIDES[side as usize].0 != 0);
                            let (from, to) = (a[axis].min(b[axis]), a[axis].max(b[axis]));
                            self.gates.push(Gate { poly: number, side, region, from, to });
                        }
                        Beside::Edge(other) => {
                            seams.insert((region, other, a, b), number);
                            open.push((region, other, a, b, to(NONE)));
                        }
                    }
                }
                self.polys.push(Poly {
                    first,
                    count: count as u32,
                    area: regions.areas[region as usize],
                    region,
                    low: from,
                    high: to,
                    size: size.abs() as f32,
                });
                self.thin_of.push(thin_of_region[region as usize]);
            }
        }
        for (region, other, a, b, portal) in open {
            let number = seams[&(region, other, a, b)];
            match seams.get(&(other, region, b, a)) {
                Some(poly) => self.inner.push((number, Portal { poly: *poly, ..portal })),
                None => self.solid.push((number, [portal.left, portal.right])),
            }
        }
    }

    /// The corners of a polygon.
    pub fn shape(&self, poly: usize) -> &[Vec3] {
        let poly = &self.polys[poly];
        &self.corners[poly.first as usize..(poly.first + poly.count) as usize]
    }
    pub fn portals_of(&self, poly: usize) -> &[Portal] {
        &self.portals[self.portal_first[poly] as usize..self.portal_first[poly + 1] as usize]
    }
    pub fn walls_of(&self, poly: usize) -> &[[Vec3; 2]] {
        &self.walls[self.wall_first[poly] as usize..self.wall_first[poly + 1] as usize]
    }

    /// Find the ways to the tiles around, which are given in the order of `SIDES` with their numbers.
    pub fn connect(&self, own: u32, plan: &Plan, around: [Option<(u32, &Self)>; 4]) -> Links {
        let mut portals: Vec<(u32, Portal)> =
            self.inner.iter().map(|(poly, portal)| (*poly, Portal { tile: own, ..*portal })).collect();
        let mut walls = self.solid.clone();
        let last = plan.size - 1;
        let base = Vec2::new(self.at.0 as f32, self.at.1 as f32) * f64::from(plan.tile());
        for gate in &self.gates {
            // Where a cell along the side is, here and there.
            let cells = |along: i32| match gate.side {
                0 => ((0, along), (last, along)),
                1 => ((along, last), (along, 0)),
                2 => ((last, along), (0, along)),
                _ => ((along, 0), (along, last)),
            };
            let point = |along: i32| {
                let (x, z) = match gate.side {
                    0 => (0, along),
                    1 => (along, plan.size),
                    2 => (plan.size, along),
                    _ => (along, 0),
                };
                let (x, z) = (base.x + x as f32 * plan.cell, base.y + z as f32 * plan.cell);
                Vec3::new(x, self.height(plan, gate.poly as usize, x, z), z)
            };
            // Along the left and the back side the left end of an edge has the higher number.
            let edge = |from: i32, to: i32| {
                let (low, high) = (point(from), point(to));
                if gate.side < 2 { (high, low) } else { (low, high) }
            };
            let mut covered = Vec::new();
            if let Some((number, tile)) = around[gate.side as usize] {
                for other in tile.gates.iter().filter(|other| other.side == (gate.side + 2) % 4) {
                    let (from, to) = (gate.from.max(other.from), gate.to.min(other.to));
                    if from >= to {
                        continue;
                    }
                    let ((x, z), (ox, oz)) = cells((from + to) / 2);
                    let here = self.floor(plan.size, gate.region, x, z);
                    let there = tile.floor(plan.size, other.region, ox, oz);
                    if here.zip(there).is_some_and(|(a, b)| (a - b).abs() <= plan.body.step + 0.001) {
                        let (left, right) = edge(from, to);
                        portals.push((gate.poly, Portal { tile: number, poly: other.poly, left, right }));
                        covered.push((from, to));
                    }
                }
            }
            covered.sort_unstable();
            covered.push((gate.to, gate.to));
            let mut at = gate.from;
            for (from, to) in covered {
                if from > at {
                    let (left, right) = edge(at, from);
                    walls.push((gate.poly, [left, right]));
                }
                at = at.max(to);
            }
        }
        let (portals, portal_first) = by_polygon(portals, self.polys.len());
        let (walls, wall_first) = by_polygon(walls, self.polys.len());
        Links { portals, portal_first, walls, wall_first }
    }
    pub fn take(&mut self, links: Links) {
        (self.portals, self.portal_first) = (links.portals, links.portal_first);
        (self.walls, self.wall_first) = (links.walls, links.wall_first);
    }

    /// Pairs of numbers of `thin` that belong together here and in the tile to the right or behind.
    pub fn thin_pairs<'a>(&'a self, side: u8, other: &'a Self, step: f32) -> impl Iterator<Item = (u16, u16)> + 'a {
        let ours = self.thin.iter().filter(move |thin| thin.side == side);
        ours.flat_map(move |a| {
            let theirs = other.thin.iter().filter(move |b| b.side == (side + 2) % 4 && b.along == a.along);
            theirs.filter(move |b| (a.floor - b.floor).abs() <= step + 0.001).map(|b| (a.number, b.number))
        })
    }
}

/// What [`Tile::connect`] finds.
pub(crate) struct Links {
    portals: Vec<Portal>,
    portal_first: Vec<u32>,
    walls: Vec<[Vec3; 2]>,
    wall_first: Vec<u32>,
}

/// Sort by polygon, and note where each starts.
fn by_polygon<T: Clone>(mut items: Vec<(u32, T)>, polys: usize) -> (Vec<T>, Vec<u32>) {
    items.sort_by_key(|(poly, _)| *poly);
    let mut first = vec![0; polys + 1];
    items.iter().for_each(|(poly, _)| first[*poly as usize + 1] += 1);
    for i in 0..polys {
        first[i + 1] += first[i];
    }
    (items.into_iter().map(|(_, item)| item).collect(), first)
}
