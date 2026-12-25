//! Questions about places on a mesh.
use super::{NavMesh, text};
use crate::{Costs, Ground, Link, NoPath, Path};
use agentengine_core::{Fault, Vec2, Vec3};
use agentengine_world::Random;

/// Rounding must not make a gap between two polygons, in metres.
const TOUCH: f64 = 0.002;
/// How far a point may be beside a polygon and still be on it.
pub(super) const NEAR: f64 = 0.001;

/// A point on a polygon of a tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    pub tile: usize,
    pub poly: usize,
    pub at: Vec3,
}

/// Where a straight line along the ground ends too early.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    pub at: Vec3,
    /// Away from the wall or the ledge, and level.
    pub normal: Vec3,
}

/// What a line meets on its way.
pub(super) struct Cast {
    /// Whether it got to its end.
    pub clear: bool,
    /// The part of the way until the wall.
    pub part: f64,
    /// The left and the right end of the wall.
    wall: [Vec3; 2],
    pub last: Place,
    /// With what the areas cost.
    pub cost: f64,
}

/// Positive if `c` is on the inner side of the edge from `a` to `b` of a polygon, seen from above.
#[inline]
pub(super) fn side(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    let (ab, ac) = (Vec2::new(b.x - a.x, b.z - a.z), Vec2::new(c.x - a.x, c.z - a.z));
    f64::from(ab.x) * f64::from(ac.y) - f64::from(ab.y) * f64::from(ac.x)
}
#[inline]
pub(super) fn level(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}
/// The point of a line nearest to another point, seen from above.
#[inline]
pub(super) fn nearest_on(line: [Vec3; 2], point: Vec3) -> Vec3 {
    let (way, to) = (level(line[1] - line[0]), level(point - line[0]));
    let length = way.length_squared();
    let part = if length > 0. { (to.dot(way) / length).clamp(0., 1.) } else { 0. };
    line[0] + (line[1] - line[0]) * part
}

impl NavMesh {
    /// Every polygon with its corners, its walls, its ways to others and the number of its area.
    pub(crate) fn each_polygon(&self, visit: &mut dyn FnMut(&[Vec3], &[[Vec3; 2]], &[(Vec3, Vec3)], usize)) {
        for poly in (0..self.polygon_count() as u32).filter(|poly| self.island[*poly as usize] != 0) {
            let (tile, local) = self.split(poly);
            let tile = &self.tiles[tile];
            let portals: Vec<_> = tile.portals_of(local).iter().map(|portal| (portal.left, portal.right)).collect();
            visit(tile.shape(local), tile.walls_of(local), &portals, tile.polys[local].area.into());
        }
    }

    /// How far from a wrong point the right one is looked for. Enough for the middle of a body instead of its feet.
    pub(super) fn within(&self) -> f32 {
        self.plan.body.radius * 4. + self.plan.body.height * 0.5
    }

    fn is_inside(&self, tile: usize, poly: usize, point: Vec3, slack: f64) -> bool {
        let shape = self.tiles[tile].shape(poly);
        (0..shape.len()).all(|i| {
            let (a, b) = (shape[i], shape[(i + 1) % shape.len()]);
            side(a, b, point) >= -slack * level(b - a).length()
        })
    }
    /// A point of a polygon with the height of the ground.
    pub(super) fn on_ground(&self, tile: usize, poly: usize, point: Vec3) -> Vec3 {
        Vec3 { y: self.tiles[tile].height(&self.plan, poly, point.x, point.z), ..point }
    }

    /// The nearest place on the mesh.
    pub(super) fn locate(&self, point: Vec3, within: f32) -> Option<Place> {
        self.locate_on(point, within, &|_| true)
    }
    /// The same on some of the polygons.
    pub(super) fn locate_on(&self, point: Vec3, within: f32, allowed: &dyn Fn(u32) -> bool) -> Option<Place> {
        if !point.is_finite() || self.tiles.is_empty() {
            return None;
        }
        let tile_size = self.plan.tile();
        let range = |v: f32, low: i32, count: i32| {
            let at = |v: f32| (v / tile_size).floor() as i32 - low;
            at(v - within).max(0)..=at(v + within).min(count - 1)
        };
        let mut best: Option<(f64, Place)> = None;
        let mut limit = f64::from(within) * f64::from(within);
        for z in range(point.z, self.low.1, self.count.1) {
            for x in range(point.x, self.low.0, self.count.0) {
                let tile = (z * self.count.0 + x) as usize;
                for (poly, shape) in self.tiles[tile].polys.iter().enumerate() {
                    let gap = (shape.low - point).max(point - shape.high).max(Vec3::ZERO);
                    let number = self.number(tile, poly);
                    if gap.length_squared() >= limit || self.island[number as usize] == 0 || !allowed(number) {
                        continue;
                    }
                    let mut at = point;
                    // Without any slack. At a corner a point can be just outside of several polygons, and one is right.
                    if !self.is_inside(tile, poly, point, 0.) {
                        let corners = self.tiles[tile].shape(poly);
                        let edges = (0..corners.len()).map(|i| [corners[i], corners[(i + 1) % corners.len()]]);
                        let near = edges.map(|edge| nearest_on(edge, point));
                        let far = |p: &Vec3| level(*p).distance_squared_to(level(point));
                        at = near.min_by(|a, b| far(a).total_cmp(&far(b))).expect("a polygon has edges");
                    }
                    let at = self.on_ground(tile, poly, at);
                    let far = at.distance_squared_to(point);
                    if far < limit {
                        limit = far;
                        best = Some((far, Place { tile, poly, at }));
                    }
                }
            }
        }
        best.map(|(_, place)| place)
    }

    /// The nearest point where a walker can stand. `None` if it is more than a step or two away.
    pub fn nearest(&self, point: Vec3) -> Option<Vec3> {
        self.nearest_within(point, self.within())
    }
    /// The same, within this many metres.
    pub fn nearest_within(&self, point: Vec3, within: f32) -> Option<Vec3> {
        self.locate(point, within).map(|place| place.at)
    }

    pub(super) fn ends(&self, from: Vec3, to: Vec3) -> Result<(Place, Place), NoPath> {
        let start = self.locate(from, self.within()).ok_or(NoPath::NoStart)?;
        let goal = self.locate(to, self.within()).ok_or(NoPath::NoGoal)?;
        let (a, b) = (self.number(start.tile, start.poly) as usize, self.number(goal.tile, goal.poly) as usize);
        if self.island[a] != self.island[b] {
            return Err(if self.thin[a] == self.thin[b] { NoPath::TooNarrow } else { NoPath::Islands });
        }
        Ok((start, goal))
    }

    /// The place nearest to `to` on the polygons that are allowed. The start is on one of them.
    pub(super) fn nearest_to(&self, start: Place, to: Vec3, allowed: &dyn Fn(u32) -> bool) -> Place {
        // Most of the time it is not far, so do not look at everything at once.
        let (mut within, most) = (self.within(), start.at.distance_to(to) as f32 * 1.01 + 0.1);
        loop {
            if let Some(place) = self.locate_on(to, within.min(most), allowed) {
                return place;
            }
            if within >= most || within.is_nan() {
                return start;
            }
            within *= 3.;
        }
    }

    /// Whether there is a way, or why there is none. It does not search, so it costs next to nothing. A link in
    /// one direction counts for both.
    pub fn reachable(&self, from: Vec3, to: Vec3) -> Result<(), NoPath> {
        self.ends(from, to).map(|_| ())
    }

    /// Why there is no way, with places and names. `None` if there is one.
    pub fn explain(&self, from: Vec3, to: Vec3) -> Option<Fault> {
        self.explain_for(from, to, &Costs::new())
    }
    /// The same for a walker with costs of its own.
    pub fn explain_for(&self, from: Vec3, to: Vec3, costs: &Costs) -> Option<Fault> {
        let why = self.path_for(from, to, costs).err()?;
        let off = |end: &str, point: Vec3| match self.locate(point, self.within() * 20.) {
            Some(near) => {
                let far = near.at.distance_to(point);
                format!("no ground near the {end} {}: the nearest is {far:.1} m away at {}", text(point), text(near.at))
            }
            None => format!("no ground anywhere near the {end} {}", text(point)),
        };
        let cause = match why {
            NoPath::NoStart => off("start", from),
            NoPath::NoGoal => off("goal", to),
            NoPath::TooNarrow => {
                format!("between {} and {} there are only gaps too narrow for a radius of {}", text(from), text(to), {
                    self.plan.body.radius
                })
            }
            _ => format!("from {} to {}: {why}", text(from), text(to)),
        };
        // A closed door between the two is most likely the reason.
        let closed: Vec<String> =
            self.links.iter().filter(|(_, link)| !link.open).map(|(name, _)| format!("`{name}`")).collect();
        let fix = match why {
            NoPath::Islands if !closed.is_empty() => format!("{}. Closed links: {}", why.fix(), closed.join(", ")),
            _ => why.fix().to_owned(),
        };
        Some(Fault::new(cause).fix(fix))
    }

    /// Follow a straight line, seen from above, from polygon to polygon.
    ///
    /// It visits every polygon that the line touches through an edge which it touches too. So a line through a
    /// corner, or along an edge, cannot slip out of the mesh between two polygons.
    pub(super) fn cast(&self, from: Place, to: Vec3, cost: &[f32]) -> Cast {
        let mut seen = vec![(from.tile as u32, from.poly as u32)];
        let mut cast = Cast { clear: false, part: -1., wall: [from.at; 2], last: from, cost: 0. };
        let way = level(to - from.at);
        let length = way.length();
        let mut done = 0f64;
        let mut next = 0;
        while next < seen.len() {
            let (tile, poly) = (seen[next].0 as usize, seen[next].1 as usize);
            next += 1;
            let shape = self.tiles[tile].shape(poly);
            // The part of the line that is in this polygon.
            let (mut enter, mut leave, mut exit) = (0f64, 1f64, None);
            for i in 0..shape.len() {
                let edge = [shape[i], shape[(i + 1) % shape.len()]];
                let slack = TOUCH * level(edge[1] - edge[0]).length();
                let (a, b) = (side(edge[0], edge[1], from.at) + slack, side(edge[0], edge[1], to) + slack);
                if a >= 0. && b < 0. {
                    if a / (a - b) < leave {
                        (leave, exit) = (a / (a - b), Some(edge));
                    }
                } else if a < 0. && b >= 0. {
                    enter = enter.max(a / (a - b));
                } else if a < 0. {
                    leave = -1.;
                }
            }
            if leave < enter {
                continue;
            }
            cast.cost += (leave - enter.max(done)).max(0.)
                * length
                * f64::from(cost[self.tiles[tile].polys[poly].area as usize]);
            done = done.max(leave);
            if leave > cast.part {
                let at = from.at + (to - from.at) * leave;
                (cast.part, cast.last) = (leave, Place { tile, poly, at });
                cast.wall = exit.unwrap_or(cast.wall);
            }
            if exit.is_none() {
                cast.clear = true;
                cast.last.at = to;
                break;
            }
            for portal in self.tiles[tile].portals_of(poly) {
                let other = (portal.tile, portal.poly);
                if meets(from.at, to, portal.left, portal.right)
                    && !seen.contains(&other)
                    && cost[self.tiles[other.0 as usize].polys[other.1 as usize].area as usize].is_finite()
                {
                    seen.push(other);
                }
            }
        }
        cast.last.at = self.on_ground(cast.last.tile, cast.last.poly, cast.last.at);
        cast
    }

    fn straight_for(&self, from: Vec3, to: Vec3, costs: &[f32]) -> Option<f64> {
        let cast = self.cast(self.locate(from, self.within())?, to, costs);
        // Above or below it may be the wrong floor.
        (cast.clear && (cast.last.at.y - to.y).abs() <= self.plan.body.height * 0.5).then_some(cast.cost)
    }

    /// Walk in a straight line along the ground until something is in the way. `None` if nothing is, or if there is
    /// no ground at the start.
    pub fn ray(&self, from: Vec3, to: Vec3) -> Option<RayHit> {
        let start = self.locate(from, self.within())?;
        let cast = self.cast(start, to, &self.costs(&Costs::new()));
        (!cast.clear).then(|| {
            let wall = level(cast.wall[1] - cast.wall[0]).normalized();
            RayHit { at: cast.last.at, normal: Vec3::new(-wall.y, 0., wall.x) }
        })
    }

    /// Visit the polygons around a place that are connected to it within a circle.
    pub(super) fn spread(&self, from: Place, center: Vec3, radius: f64, visit: &mut dyn FnMut(usize, usize) -> bool) {
        let mut seen = vec![(from.tile as u32, from.poly as u32)];
        let mut next = 0;
        while next < seen.len() {
            let (tile, poly) = (seen[next].0 as usize, seen[next].1 as usize);
            next += 1;
            if visit(tile, poly) {
                return;
            }
            for portal in self.tiles[tile].portals_of(poly) {
                let near = nearest_on([portal.left, portal.right], center);
                let other = (portal.tile, portal.poly);
                if level(near).distance_squared_to(level(center)) <= radius * radius && !seen.contains(&other) {
                    seen.push(other);
                }
            }
        }
    }

    /// Every polygon that a place belongs to. On an edge or a corner a way may lead through any of them.
    pub(super) fn touching(&self, place: Place) -> Vec<u32> {
        let mut polys = Vec::new();
        self.spread(place, place.at, NEAR, &mut |tile, poly| {
            polys.push(self.number(tile, poly));
            false
        });
        polys
    }

    /// Go from one place towards a point, along walls where they are in the way.
    pub(super) fn slide_from(&self, from: Place, to: Vec3) -> Place {
        let center = (from.at + to) * 0.5;
        let mut best = (f64::INFINITY, from);
        self.spread(from, center, level(from.at).distance_to(level(to)) * 0.5 + 0.01, &mut |tile, poly| {
            if self.is_inside(tile, poly, to, TOUCH) {
                best = (0., Place { tile, poly, at: to });
                return true;
            }
            for wall in self.tiles[tile].walls_of(poly) {
                let near = nearest_on(*wall, to);
                let far = level(near).distance_squared_to(level(to));
                if far < best.0 {
                    best = (far, Place { tile, poly, at: near });
                }
            }
            false
        });
        let Place { tile, poly, at } = best.1;
        Place { tile, poly, at: self.on_ground(tile, poly, at) }
    }

    /// Any point that can be reached from here and is not farther away than `within`, seen from above. All are
    /// equally likely. For a walk without a goal, and to place things in a level.
    pub fn random_point(&self, from: Vec3, within: f32, random: &mut Random) -> Option<Vec3> {
        let start = self.locate(from, self.within())?;
        let island = self.island[self.number(start.tile, start.poly) as usize];
        // Triangles that may lie in the circle, with the sum of their sizes so far.
        let mut choice: Vec<(f64, usize, usize, usize)> = Vec::new();
        let mut sum = 0.;
        for (number, _) in self.island.iter().enumerate().filter(|(_, other)| **other == island) {
            let (tile, poly) = self.split(number as u32);
            let around = &self.tiles[tile].polys[poly];
            let gap = (around.low - start.at).max(start.at - around.high).max(Vec3::ZERO);
            if level(gap).length() > f64::from(within) {
                continue;
            }
            let shape = self.tiles[tile].shape(poly);
            for i in 2..shape.len() {
                sum += side(shape[0], shape[i - 1], shape[i]).abs() / 2.;
                choice.push((sum, tile, poly, i));
            }
        }
        for _ in 0..64 {
            let at = random.unit() * sum;
            let (_, tile, poly, i) = *choice.get(choice.partition_point(|(sum, ..)| *sum <= at))?;
            let shape = self.tiles[tile].shape(poly);
            let (a, mut b) = (random.unit(), random.unit());
            let a = a.sqrt();
            b *= a;
            let point = shape[0] + (shape[i - 1] - shape[0]) * (a - b) + (shape[i] - shape[0]) * b;
            if level(point).distance_to(level(start.at)) <= f64::from(within) {
                return Some(self.on_ground(tile, poly, point));
            }
        }
        // The circle is small and nearly everything around it is far away.
        Some(start.at)
    }
}

/// Whether two lines touch, seen from above.
fn meets(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> bool {
    let near = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| {
        let slack = TOUCH * level(b - a).length();
        let (c, d) = (side(a, b, c), side(a, b, d));
        !(c > slack && d > slack || c < -slack && d < -slack)
    };
    let apart = |a: f32, b: f32, c: f32, d: f32| a.max(b) + 0.002 < c.min(d) || c.max(d) + 0.002 < a.min(b);
    !apart(a.x, b.x, c.x, d.x) && !apart(a.z, b.z, c.z, d.z) && near(a, b, c, d) && near(c, d, a, b)
}

impl Ground for NavMesh {
    fn version(&self) -> u64 {
        self.version
    }
    fn radius(&self) -> f32 {
        self.plan.body.radius
    }
    fn nearest(&self, point: Vec3) -> Option<Vec3> {
        self.nearest(point)
    }
    fn find_path(&self, from: Vec3, to: Vec3, _: f32, costs: &Costs, work: &mut u32) -> Result<Path, NoPath> {
        self.search(from, to, costs, work)
    }
    fn find_nearest(&self, from: Vec3, to: Vec3, _: f32, costs: &Costs, work: &mut u32) -> Option<Path> {
        self.search_near(from, to, costs, work)
    }
    fn is_clear(&self, from: Vec3, to: Vec3, _: f32) -> bool {
        self.straight_for(from, to, &vec![1.; self.areas.len()]).is_some()
    }
    fn straight(&self, from: Vec3, to: Vec3, _: f32, costs: &Costs) -> Option<f64> {
        self.straight_for(from, to, &self.costs(costs))
    }
    fn link(&self, name: &str) -> Option<&Link> {
        self.links.get(name)
    }
    fn slide(&self, from: Vec3, to: Vec3, _: f32) -> Vec3 {
        self.locate(from, self.within()).map_or(from, |start| self.slide_from(start, to).at)
    }
    fn walls(&self, point: Vec3, _: f32, within: f32, visit: &mut dyn FnMut(Vec2, f32)) {
        let Some(start) = self.locate(point, self.within()) else { return };
        self.spread(start, point, f64::from(within), &mut |tile, poly| {
            for wall in self.tiles[tile].walls_of(poly) {
                let (along, from) = (level(wall[1] - wall[0]), level(point - wall[0]));
                let long = along.length();
                let part = from.dot(along) / long.max(1e-9);
                // Beside its ends one can go around it. A little before them counts too, because nobody stands
                // exactly in a corner.
                if part < 0.03 || part > long - 0.03 {
                    continue;
                }
                let away = Vec2::new(-along.y, along.x).normalized();
                let far = from.dot(away) as f32;
                if (-0.01..=within).contains(&far) {
                    visit(Vec2::new(away.x, -away.y), far.max(0.));
                }
            }
            false
        });
    }
}
