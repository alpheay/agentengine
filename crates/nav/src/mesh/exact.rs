//! The shortest way over ground that costs the same everywhere.
//!
//! This is Polyanya (Cui, Harabor and Grastien, 2017). A node is not a point but all points of a door that one can
//! see from the last corner. Because every way of the rope around the corners is among the nodes, the first one that
//! gets to the goal is the shortest of all, and its corners are known without another step.
use super::query::{Place, side};
use super::search::{Total, crossing, same};
use super::{Joint, NavMesh};
use crate::{NoPath, Path, Stop};
use agentengine_core::Vec3;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

const NONE: u32 = u32::MAX;
/// How far a point may be beside a line and still count as on it, in metres.
const TOUCH: f64 = 5e-4;

#[derive(Clone, Copy)]
struct Node {
    before: u32,
    /// The polygon that is entered, and the one before. Both are convex, so it never pays to go back at once.
    poly: u32,
    behind: u32,
    /// The last corner, the polygon where it is, and what the way to it costs.
    corner: Vec3,
    corner_poly: u32,
    cost: f64,
    /// The part of the door that can be seen from the corner.
    left: Vec3,
    right: Vec3,
    /// Whether an end is a corner of the mesh, where the way can turn.
    turns: [bool; 2],
    /// The joint that led to the corner.
    joint: u32,
    /// Nothing is left to do after this one.
    done: bool,
}

/// The memory of a search, used again by the next one on the same thread.
#[derive(Default)]
struct Search {
    nodes: Vec<Node>,
    open: BinaryHeap<Reverse<(Total, u32)>>,
    /// The cheapest way to each corner so far. Only for looking up, never in its order.
    corners: HashMap<[i32; 3], f64>,
}

thread_local! {
    static SEARCH: RefCell<Search> = RefCell::default();
}

/// What a corner sees of something through a door.
enum Sight {
    Free,
    /// It has to go around the left or the right end first.
    Left,
    Right,
}

impl Node {
    /// The corner is in the polygon itself, so nothing limits the view.
    fn is_free(&self) -> bool {
        same(self.corner, self.left) || same(self.corner, self.right)
    }
    /// How far a point is on the inner side of the view past the left and the right end, in metres.
    fn inside(&self, point: Vec3) -> [f64; 2] {
        let far = |end: Vec3| f64::from((end.x - self.corner.x).hypot(end.z - self.corner.z)).max(1e-9);
        [side(self.corner, self.left, point) / far(self.left), -side(self.corner, self.right, point) / far(self.right)]
    }
    fn sight(&self, point: Vec3) -> Sight {
        let [left, right] = self.inside(point);
        match self.is_free() {
            false if left < -TOUCH => Sight::Left,
            false if right < -TOUCH => Sight::Right,
            _ => Sight::Free,
        }
    }
    /// The parts of another door on the left of the view, in it, and on the right of it: two shares of its width.
    fn cut(&self, left: Vec3, right: Vec3) -> (f64, f64) {
        if self.is_free() {
            return (0., 1.);
        }
        let ([ll, lr], [rl, rr]) = (self.inside(left), self.inside(right));
        let from = if ll >= -TOUCH && rl >= -TOUCH {
            0.
        } else if rl <= TOUCH || ll >= 0. {
            1.
        } else {
            ll / (ll - rl)
        };
        let to = if lr >= -TOUCH && rr >= -TOUCH {
            1.
        } else if lr <= TOUCH || rr >= 0. {
            0.
        } else {
            lr / (lr - rr)
        };
        (from, to)
    }
}

impl Search {
    /// Whether this is the cheapest way to a corner so far. Remembers it.
    fn is_best(&mut self, corner: Vec3, cost: f64) -> bool {
        // Tiles round the same corner in different ways.
        let key = [corner.x * 64., corner.z * 64., corner.y * 4.].map(|v| v.round() as i32);
        let best = self.corners.entry(key).or_insert(f64::INFINITY);
        let better = cost <= *best + 1e-3;
        *best = best.min(cost);
        better
    }
    fn push(&mut self, node: Node, total: f64) {
        self.open.push(Reverse((Total(total), self.nodes.len() as u32)));
        self.nodes.push(node);
    }
}

impl NavMesh {
    /// The shortest way. Nothing if it takes too much work, which is not known to happen.
    pub(super) fn exact(
        &self,
        start: Place,
        goal: Place,
        costs: &[f32],
        link_costs: &[f32],
        least: f64,
        work: &mut u32,
    ) -> Option<Result<Path, NoPath>> {
        let metre = costs[1..].iter().copied().find(|cost| cost.is_finite()).map_or(1., f64::from);
        let is_open = |poly: u32| {
            let (tile, local) = self.split(poly);
            costs[self.tiles[tile].polys[local].area as usize].is_finite()
        };
        let (first, last) = (self.number(start.tile, start.poly), self.number(goal.tile, goal.poly));
        SEARCH.with_borrow_mut(|search| {
            search.nodes.clear();
            search.open.clear();
            search.corners.clear();
            let from = |corner: Vec3, poly: u32, cost: f64, before: u32, joint: u32| Node {
                before,
                poly,
                behind: NONE,
                corner,
                corner_poly: poly,
                cost,
                left: corner,
                right: corner,
                turns: [false; 2],
                joint,
                done: false,
            };
            if is_open(first) && is_open(last) {
                search.is_best(start.at, 0.);
                search.push(from(start.at, first, 0., NONE, NONE), start.at.distance_to(goal.at) * least);
            }
            let most = 1000 + self.doors[self.tiles.len()] as usize * 64;
            while let Some(Reverse((_, index))) = search.open.pop() {
                let node = search.nodes[index as usize];
                *work += 1;
                if node.done {
                    return Some(Ok(self.corners(&search.nodes, index, goal)));
                }
                if search.nodes.len() > most {
                    return None;
                }
                if !search.is_best(node.corner, node.cost) {
                    continue;
                }
                let bend = |search: &mut Search, end: Vec3| {
                    let cost = node.cost + node.corner.distance_to(end) * metre;
                    let turns = search.is_best(end, cost) && self.is_at_wall(end, node.poly, node.behind, is_open);
                    turns.then_some(Node {
                        before: index,
                        corner: end,
                        corner_poly: node.poly,
                        cost,
                        joint: NONE,
                        ..node
                    })
                };
                // The way to a point in this polygon, with one more corner if there is something in between.
                let reach = |search: &mut Search, point: Vec3| {
                    let (end, turns) = match node.sight(point) {
                        Sight::Free => return Some((index, node.cost + node.corner.distance_to(point) * metre)),
                        Sight::Left => (node.left, node.turns[0]),
                        Sight::Right => (node.right, node.turns[1]),
                    };
                    let bent = turns.then(|| bend(search, end)).flatten()?;
                    search.nodes.push(bent);
                    Some((search.nodes.len() as u32 - 1, bent.cost + bent.corner.distance_to(point) * metre))
                };
                if node.poly == last {
                    if let Some((before, cost)) = reach(search, goal.at) {
                        let Node { corner, corner_poly, cost: base, .. } = search.nodes[before as usize];
                        search.push(
                            Node { before, corner, corner_poly, cost: base, joint: NONE, done: true, ..node },
                            cost,
                        );
                    }
                }
                let joints = self.joints.partition_point(|joint| joint.from < node.poly);
                for (i, joint) in self.joints.iter().enumerate().skip(joints) {
                    if joint.from != node.poly {
                        break;
                    }
                    let own = f64::from(joint.cost * link_costs[joint.link as usize]);
                    if !own.is_finite() || !is_open(joint.to) {
                        continue;
                    }
                    let Some((before, cost)) = reach(search, joint.start) else { continue };
                    if search.is_best(joint.end, cost + own) {
                        let total = cost + own + joint.end.distance_to(goal.at) * least;
                        search.push(from(joint.end, joint.to, cost + own, before, i as u32), total);
                    }
                }
                let (tile, local) = self.split(node.poly);
                for portal in self.tiles[tile].portals_of(local) {
                    let next = self.number(portal.tile as usize, portal.poly as usize);
                    if next == node.behind || !is_open(next) {
                        continue;
                    }
                    let point = |part: f64| match part {
                        0. => portal.left,
                        1. => portal.right,
                        _ => portal.left.lerp(portal.right, part),
                    };
                    let see = |search: &mut Search, seen: Option<Node>, from: f64, to: f64| {
                        let (Some(seen), left, right) = (seen, point(from), point(to)) else { return };
                        // A door that is only touched leads nowhere that its neighbours do not lead to.
                        if from >= to || same(left, right) {
                            return;
                        }
                        let turns = [from == 0., to == 1.];
                        let best = crossing(seen.corner, goal.at, left, right);
                        let total = seen.cost
                            + seen.corner.distance_to(best) * least.max(metre)
                            + best.distance_to(goal.at) * least;
                        search.push(Node { poly: next, behind: node.poly, left, right, turns, ..seen }, total);
                    };
                    let (from, to) = node.cut(portal.left, portal.right);
                    see(search, Some(Node { before: index, joint: NONE, ..node }), from, to);
                    if from > 0. && node.turns[0] {
                        let bent = bend(search, node.left);
                        see(search, bent, 0., from.min(to.max(from)));
                    }
                    if to < 1. && node.turns[1] {
                        let bent = bend(search, node.right);
                        see(search, bent, to, 1.);
                    }
                }
            }
            // Nothing is left to look at, although the two are connected somehow.
            let forbidden = costs.iter().chain(link_costs).any(|cost| cost.is_infinite());
            Some(Err(if forbidden { NoPath::Forbidden } else { NoPath::Islands }))
        })
    }

    /// Whether a corner of a polygon is at the edge of the open ground. Only there a shortest way can turn.
    fn is_at_wall(&self, corner: Vec3, poly: u32, behind: u32, is_open: impl Fn(u32) -> bool) -> bool {
        // Walk around the corner. If that ends where it began, there is ground on all sides.
        let (mut at, mut before) = (poly, behind);
        for _ in 0..64 {
            let (tile, local) = self.split(at);
            let next = self.tiles[tile].portals_of(local).iter().find_map(|portal| {
                let next = self.number(portal.tile as usize, portal.poly as usize);
                let touches = same(portal.left, corner) || same(portal.right, corner);
                (touches && next != before && is_open(next)).then_some(next)
            });
            match next {
                Some(next) if next == poly => return false,
                Some(next) => (before, at) = (at, next),
                None => return true,
            }
        }
        true
    }

    /// The corners on the way to a node, from the start.
    fn corners(&self, nodes: &[Node], last: u32, goal: Place) -> Path {
        let mut stops = vec![Stop { at: goal.at, link: None }];
        let mut index = last;
        while index != NONE {
            let node = nodes[index as usize];
            let (tile, local) = self.split(node.corner_poly);
            if !same(node.corner, stops[stops.len() - 1].at) || node.before == NONE && stops.len() == 1 {
                stops.push(Stop { at: self.on_ground(tile, local, node.corner), link: None });
            }
            if node.joint != NONE {
                let Joint { start, link, .. } = self.joints[node.joint as usize];
                stops.push(Stop { at: start, link: self.links.keys().nth(link as usize).cloned() });
            }
            index = node.before;
        }
        stops.reverse();
        Path { stops }
    }
}
