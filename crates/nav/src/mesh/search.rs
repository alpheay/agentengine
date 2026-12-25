//! The way between two places of a mesh, when its areas have different costs. For all others see `exact`.
use super::NavMesh;
use super::query::{Place, level, side};
use crate::{Costs, NoPath, Path, Stop};
use agentengine_core::Vec3;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const NONE: u32 = u32::MAX;

/// How the search came through a door. A node is a door and not a polygon, because the best way into a large
/// polygon is often not the best one to its other end. After all portals come the joints, and then the start.
#[derive(Clone, Copy)]
struct Node {
    /// The search that wrote it.
    search: u32,
    from: u32,
    /// The polygon behind it.
    poly: u32,
    at: Vec3,
    cost: f64,
    /// With what is left at best.
    total: f64,
}

/// The same point, seen from above.
pub(super) fn same(a: Vec3, b: Vec3) -> bool {
    level(a).distance_squared_to(level(b)) < 1e-6
}

/// For a heap of numbers that are never NaN.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Total(pub f64);
impl Eq for Total {}
impl PartialOrd for Total {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Total {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// The memory of a search, used again by the next one on the same thread.
#[derive(Default)]
struct Search {
    number: u32,
    nodes: Vec<Node>,
    open: BinaryHeap<Reverse<(Total, u32)>>,
}

thread_local! {
    static SEARCH: RefCell<Search> = RefCell::default();
}

/// One leg of the way: a line that has to be crossed, or a link.
enum Step {
    Portal { left: Vec3, right: Vec3, after: (usize, usize) },
    Joint(u32),
}

/// The point of a door through which the way from here to the goal is shortest.
pub(super) fn crossing(from: Vec3, goal: Vec3, left: Vec3, right: Vec3) -> Vec3 {
    let (a, mut b) = (side(left, right, from), side(left, right, goal));
    if a * b > 0. {
        // Both on one side: as if the goal was mirrored.
        b = -b;
    }
    let part = if (a - b).abs() > 1e-9 { a / (a - b) } else { 0.5 };
    // Where the line crosses the one through the door, as a part of the door.
    let way = level(right - left);
    let length = way.length_squared();
    if length <= 0. {
        return left;
    }
    let along = |point: Vec3| level(point - left).dot(way) / length;
    let (start, end) = (along(from), along(goal));
    left + (right - left) * (start + (end - start) * part).clamp(0., 1.)
}

impl NavMesh {
    /// The shortest way between two points, or why there is none. Points a step or two beside the ground are moved to
    /// it. For a goal in the middle of something large there is [`path_near`](Self::path_near).
    pub fn path(&self, from: Vec3, to: Vec3) -> Result<Path, NoPath> {
        self.search(from, to, &Costs::new(), &mut 0)
    }
    /// The way as near to `to` as one can get, which may be a fire, somebody's house or a place behind a closed door.
    /// `None` only if there is no ground at the start.
    pub fn path_near(&self, from: Vec3, to: Vec3) -> Option<Path> {
        self.search_near(from, to, &Costs::new(), &mut 0)
    }
    /// The same for a walker for which areas or links cost something else.
    pub fn path_for(&self, from: Vec3, to: Vec3, costs: &Costs) -> Result<Path, NoPath> {
        self.search(from, to, costs, &mut 0)
    }

    /// What a metre costs in each area.
    pub(super) fn costs(&self, own: &Costs) -> Vec<f32> {
        self.areas.iter().map(|area| self.cost_of(area, own)).collect()
    }
    fn cost_of(&self, area: &str, own: &Costs) -> f32 {
        let cost = own.get(area).or_else(|| self.settings.areas.get(area)).copied().unwrap_or(1.);
        // A cost of nothing would make every detour free, and NaN has no order.
        if cost >= 0. { cost.max(0.01) } else { 1. }
    }

    pub(super) fn search(&self, from: Vec3, to: Vec3, own: &Costs, work: &mut u32) -> Result<Path, NoPath> {
        *work += 1;
        let (start, goal) = self.ends(from, to)?;
        self.search_between(start, goal, own, work)
    }

    /// The way to the place nearest to `to` that one can get to.
    pub(super) fn search_near(&self, from: Vec3, to: Vec3, own: &Costs, work: &mut u32) -> Option<Path> {
        let start = self.locate(from, self.within())?;
        let first = self.number(start.tile, start.poly);
        let island = self.island[first as usize];
        // Nearly always it can get to all of its island.
        let near = self.nearest_to(start, to, &|poly| self.island[poly as usize] == island);
        // Finding it is about as much work as a short search.
        *work += 16;
        if let Ok(path) = self.search_between(start, near, own, work) {
            return Some(path);
        }
        // But for links in one direction and what is forbidden.
        let reached = self.reached(first, own, work);
        let near = self.nearest_to(start, to, &|poly| reached[poly as usize]);
        self.search_between(start, near, own, work).ok()
    }

    /// Which polygons one can get to.
    fn reached(&self, first: u32, own: &Costs, work: &mut u32) -> Vec<bool> {
        let costs = self.costs(own);
        let open = |poly: u32| {
            let (tile, local) = self.split(poly);
            costs[self.tiles[tile].polys[local].area as usize].is_finite()
        };
        let links: Vec<f32> = self.links.values().map(|link| self.cost_of(&link.area, own)).collect();
        let mut reached = vec![false; self.polygon_count()];
        let mut next = vec![first];
        reached[first as usize] = true;
        while let Some(poly) = next.pop() {
            *work += 1;
            let mut go = |poly: u32| {
                if !reached[poly as usize] && open(poly) {
                    reached[poly as usize] = true;
                    next.push(poly);
                }
            };
            let (tile, local) = self.split(poly);
            for portal in self.tiles[tile].portals_of(local) {
                go(self.number(portal.tile as usize, portal.poly as usize));
            }
            let joints = &self.joints[self.joints.partition_point(|joint| joint.from < poly)..];
            for joint in joints.iter().take_while(|joint| joint.from == poly) {
                if (joint.cost * links[joint.link as usize]).is_finite() {
                    go(joint.to);
                }
            }
        }
        reached
    }

    fn search_between(&self, start: Place, goal: Place, own: &Costs, work: &mut u32) -> Result<Path, NoPath> {
        let costs = self.costs(own);
        let cheap = costs.iter().copied().fold(1f32, f32::min);
        let link_costs: Vec<f32> = self.links.values().map(|link| self.cost_of(&link.area, own)).collect();
        // The least that a metre towards the goal can cost. A teleporter can make it cheap.
        let least = self.joints.iter().fold(f64::from(cheap), |least, joint| {
            let far = joint.start.distance_to(joint.end);
            let cost = f64::from(joint.cost * link_costs[joint.link as usize]);
            if far > 0. { least.min(cost / far) } else { least }
        });
        // Where all ground costs the same, or is forbidden, the shortest way can be found exactly.
        let mut used = costs[1..].iter().copied().filter(|cost| cost.is_finite());
        if used.next().is_none_or(|first| used.all(|other| other == first)) {
            if let Some(found) = self.exact(start, goal, &costs, &link_costs, least, work) {
                return Ok(found);
            }
        }
        SEARCH.with_borrow_mut(|search| {
            let steps = self.explore(search, start, goal, &costs, &link_costs, least, work)?;
            Ok(self.pull(start, goal, &steps, &costs))
        })
    }

    /// A*. A polygon is reached at the point where the way to the goal is shortest as far as one can tell.
    fn explore(
        &self,
        search: &mut Search,
        start: Place,
        goal: Place,
        costs: &[f32],
        link_costs: &[f32],
        least: f64,
        work: &mut u32,
    ) -> Result<Vec<Step>, NoPath> {
        let joints = self.doors[self.tiles.len()];
        let origin = joints + self.joints.len() as u32;
        search.number = search.number.wrapping_add(1);
        if search.nodes.len() <= origin as usize || search.number == 0 {
            let empty = Node { search: 0, from: NONE, poly: 0, at: Vec3::ZERO, cost: 0., total: 0. };
            (search.nodes, search.number) = (vec![empty; origin as usize + 1], 1);
        }
        search.open.clear();
        let number = search.number;
        let (first, last) = (self.number(start.tile, start.poly), self.number(goal.tile, goal.poly));
        let cost_of = |poly: u32| {
            let (tile, local) = self.split(poly);
            f64::from(costs[self.tiles[tile].polys[local].area as usize])
        };
        let left = |poly: u32, at: Vec3| {
            let metre = if poly == last { cost_of(poly) } else { least };
            at.distance_to(goal.at) * metre
        };
        let total = left(first, start.at);
        search.nodes[origin as usize] = Node { search: number, from: NONE, poly: first, at: start.at, cost: 0., total };
        search.open.push(Reverse((Total(total), origin)));
        while let Some(Reverse((Total(total), door))) = search.open.pop() {
            let node = search.nodes[door as usize];
            if total > node.total {
                continue; // A better way came later.
            }
            *work += 1;
            let poly = node.poly;
            if poly == last {
                return Ok(self.steps(search, door));
            }
            let (tile, local) = self.split(poly);
            let metre = cost_of(poly);
            let before = if node.from == NONE || door >= joints { NONE } else { search.nodes[node.from as usize].poly };
            let from = door;
            let mut reach = |door: u32, poly: u32, at: Vec3, cost: f64| {
                if !cost.is_finite() || !cost_of(poly).is_finite() {
                    return;
                }
                let total = cost + left(poly, at);
                let old = &mut search.nodes[door as usize];
                // One can come through a door at different points, so compare the whole. The margin ends the
                // search where rounding could make a circle.
                if old.search != number || total < old.total - 1e-6 {
                    *old = Node { search: number, from, poly, at, cost, total };
                    search.open.push(Reverse((Total(total), door)));
                }
            };
            let base = self.doors[tile] + self.tiles[tile].portal_first[local];
            for (i, portal) in self.tiles[tile].portals_of(local).iter().enumerate() {
                let next = self.number(portal.tile as usize, portal.poly as usize);
                if next != before {
                    let at = crossing(node.at, goal.at, portal.left, portal.right);
                    reach(base + i as u32, next, at, node.cost + node.at.distance_to(at) * metre);
                }
            }
            let first = self.joints.partition_point(|joint| joint.from < poly);
            for (i, joint) in self.joints.iter().enumerate().skip(first).take_while(|(_, joint)| joint.from == poly) {
                let own = f64::from(joint.cost * link_costs[joint.link as usize]);
                let cost = node.cost + node.at.distance_to(joint.start) * metre + own;
                reach(joints + i as u32, joint.to, joint.end, cost);
            }
        }
        // Nothing is left to look at, although the two are connected somehow.
        let forbidden = costs.iter().chain(link_costs).any(|cost| cost.is_infinite());
        Err(if forbidden { NoPath::Forbidden } else { NoPath::Islands })
    }

    /// The way that a search has found, from the start.
    fn steps(&self, search: &Search, last: u32) -> Vec<Step> {
        let joints = self.doors[self.tiles.len()];
        let mut steps = Vec::new();
        let mut door = last;
        while search.nodes[door as usize].from != NONE && steps.len() <= search.nodes.len() {
            let Node { from, poly, .. } = search.nodes[door as usize];
            steps.push(if door >= joints {
                Step::Joint(door - joints)
            } else {
                let (tile, _) = self.split(search.nodes[from as usize].poly);
                let portal = self.tiles[tile].portals[(door - self.doors[tile]) as usize];
                Step::Portal { left: portal.left, right: portal.right, after: self.split(poly) }
            });
            door = from;
        }
        steps.reverse();
        steps
    }

    /// Pull a rope tight through all the doors, link by link.
    fn pull(&self, start: Place, goal: Place, steps: &[Step], costs: &[f32]) -> Path {
        let mut path = Path::default();
        let mut from = start;
        let mut doors = Vec::new();
        for step in steps {
            match step {
                Step::Portal { left, right, after } => doors.push((*left, *right, *after)),
                Step::Joint(joint) => {
                    let joint = self.joints[*joint as usize];
                    let place = |poly: u32, at: Vec3| {
                        let (tile, poly) = self.split(poly);
                        Place { tile, poly, at }
                    };
                    self.section(from, place(joint.from, joint.start), &doors, costs, &mut path);
                    if let Some(stop) = path.stops.last_mut() {
                        stop.link = self.links.keys().nth(joint.link as usize).cloned();
                    }
                    from = place(joint.to, joint.end);
                    doors.clear();
                }
            }
        }
        self.section(from, goal, &doors, costs, &mut path);
        path
    }

    /// The corners between two places on the ground.
    fn section(
        &self,
        start: Place,
        goal: Place,
        doors: &[(Vec3, Vec3, (usize, usize))],
        costs: &[f32],
        path: &mut Path,
    ) {
        let door = |i: usize| doors.get(i).map_or((goal.at, goal.at), |(left, right, _)| (*left, *right));
        // The polygon behind a door.
        let behind = |i: usize| doors.get(i).map_or((goal.tile, goal.poly), |(.., after)| *after);
        let mut corners = vec![start];
        let (mut tip, mut left, mut right) = (start.at, start.at, start.at);
        let (mut left_door, mut right_door) = (0, 0);
        let mut i = 0;
        while i <= doors.len() {
            let (l, r) = door(i);
            // The funnel gets narrower as long as the new end is inside of it. If one side crosses the other, the
            // corner there is a corner of the path, and everything starts again from it.
            if side(tip, right, r) <= 0. {
                if same(tip, right) || side(tip, left, r) > 0. {
                    (right, right_door) = (r, i);
                } else {
                    let (tile, poly) = behind(left_door);
                    corners.push(Place { tile, poly, at: left });
                    (tip, right) = (left, left);
                    i = left_door + 1;
                    right_door = left_door;
                    continue;
                }
            }
            if side(tip, left, l) >= 0. {
                if same(tip, left) || side(tip, right, l) < 0. {
                    (left, left_door) = (l, i);
                } else {
                    let (tile, poly) = behind(right_door);
                    corners.push(Place { tile, poly, at: right });
                    (tip, left) = (right, right);
                    i = right_door + 1;
                    left_door = right_door;
                    continue;
                }
            }
            i += 1;
        }
        corners.push(goal);
        corners.dedup_by(|b, a| same(a.at, b.at) && (a.at.y - b.at.y).abs() < self.plan.body.step);
        // The row of polygons may have led around the wrong side of something small. Cut corners that nothing needs.
        let leg = |a: &Place, b: &Place| {
            let cast = self.cast(*a, b.at, costs);
            let there = (cast.last.at.y - b.at.y).abs() < self.plan.body.height * 0.5;
            if cast.clear && there { cast.cost } else { f64::INFINITY }
        };
        let mut i = 1;
        while i + 1 < corners.len() {
            let straight = leg(&corners[i - 1], &corners[i + 1]);
            if straight.is_finite()
                && straight <= leg(&corners[i - 1], &corners[i]) + leg(&corners[i], &corners[i + 1]) + 1e-3
            {
                corners.remove(i);
                i = i.max(2) - 1;
            } else {
                i += 1;
            }
        }
        if corners.len() == 1 {
            corners.push(goal);
        }
        path.stops.extend(
            corners.iter().map(|place| Stop { at: self.on_ground(place.tile, place.poly, place.at), link: None }),
        );
    }
}
