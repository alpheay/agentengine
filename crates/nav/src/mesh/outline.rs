//! The outlines of regions, with as few corners as possible.
//!
//! An outline follows the edges of the cells. Between two corners where it meets another region it is one chain,
//! and the region on the other side has the same chain in the opposite direction. Both are simplified in the same
//! order, so the edges fit together afterwards.
use super::regions::{Inside, NOWHERE, Regions};
use super::voxels::{NONE, Places, SIDES};
use std::collections::{BTreeMap, BTreeSet};

/// A corner of a cell, counted from the corner of the tile.
pub(crate) type Corner = [i32; 2];

/// What is on the other side of an edge: a wall, a region, or the tile beside this one.
pub(crate) const WALL: u16 = 0;
/// The first of four, in the order of `SIDES`.
pub(crate) const OUTSIDE: u16 = u16::MAX - 3;

/// An edge of a region, which lies on its left seen with X to the right and Z up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Edge {
    pub from: Corner,
    pub to: Corner,
    pub other: u16,
}

/// How far an outline may leave the cells, in cells. If it runs into another one, it tries the next.
const ERRORS: [f64; 3] = [1.3, 0.6, 0.];

struct Chain {
    points: Vec<Corner>,
    other: u16,
    /// Index into `ERRORS`.
    error: usize,
    /// The points that are left.
    kept: Vec<Corner>,
}

fn minus(a: Corner, b: Corner) -> Corner {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: Corner, b: Corner) -> i64 {
    i64::from(a[0]) * i64::from(b[1]) - i64::from(a[1]) * i64::from(b[0])
}
fn dot(a: Corner, b: Corner) -> i64 {
    i64::from(a[0]) * i64::from(b[0]) + i64::from(a[1]) * i64::from(b[1])
}
/// Positive if `c` is on the left of the line from `a` to `b`.
pub(crate) fn side(a: Corner, b: Corner, c: Corner) -> i64 {
    cross(minus(b, a), minus(c, a))
}

/// The outlines of all regions. The first entry belongs to no region.
pub(crate) fn outlines(places: &Places, regions: &Regions, inside: Inside) -> Vec<Vec<Edge>> {
    let mut loose: Vec<BTreeMap<Corner, Vec<Edge>>> = vec![BTreeMap::new(); regions.areas.len()];
    for place in 0..places.count() {
        let region = regions.of[place];
        if region == NOWHERE {
            continue;
        }
        let (x, z) = places.cell(place);
        let (x, z) = (x - inside.border, z - inside.border);
        for number in 0..4 {
            let other = match places.beside[place][number] {
                NONE => WALL,
                next if inside.has(places.cell(next as usize)) => regions.of[next as usize],
                _ => OUTSIDE + number as u16,
            };
            if other != region {
                // With the region on the left: down the left side, along the back, and so on.
                let (from, to) = match SIDES[number] {
                    (-1, _) => ([x, z + 1], [x, z]),
                    (_, 1) => ([x + 1, z + 1], [x, z + 1]),
                    (1, _) => ([x + 1, z], [x + 1, z + 1]),
                    _ => ([x, z], [x + 1, z]),
                };
                loose[region as usize].entry(from).or_default().push(Edge { from, to, other });
            }
        }
    }
    let loops: Vec<Vec<Vec<Edge>>> = loose.into_iter().map(tie).collect();
    // Where the other side changes for one region, all of them need a corner.
    let mut fixed = BTreeSet::new();
    for outline in loops.iter().flatten() {
        for (i, edge) in outline.iter().enumerate() {
            if outline[(i + outline.len() - 1) % outline.len()].other != edge.other {
                fixed.insert(edge.from);
            }
        }
    }
    loops.iter().map(|loops| simplify(loops, &fixed)).collect()
}

/// Tie edges together to closed loops.
fn tie(mut loose: BTreeMap<Corner, Vec<Edge>>) -> Vec<Vec<Edge>> {
    let mut loops = Vec::new();
    while let Some(mut entry) = loose.first_entry() {
        let mut edge = entry.get_mut().remove(0);
        if entry.get().is_empty() {
            entry.remove();
        }
        let start = edge.from;
        let mut outline = vec![edge];
        while edge.to != start || {
            // Two cells can touch at the start. The loop is closed when the first edge is the sharpest turn.
            let first = outline[0];
            loose.get(&start).is_some_and(|next| next.iter().any(|e| turn(edge, *e) > turn(edge, first)))
        } {
            let Some(next) = loose.get_mut(&edge.to) else { break };
            // Stay at the same cell where two of them touch.
            let best = (0..next.len()).max_by_key(|i| turn(edge, next[*i])).expect("no list is empty");
            let taken = next.remove(best);
            if next.is_empty() {
                loose.remove(&edge.to);
            }
            edge = taken;
            outline.push(edge);
        }
        loops.push(outline);
    }
    loops
}

/// Left is 1, straight on is 0 and right is -1.
fn turn(from: Edge, to: Edge) -> i64 {
    cross(minus(from.to, from.from), minus(to.to, to.from))
}

fn simplify(loops: &[Vec<Edge>], fixed: &BTreeSet<Corner>) -> Vec<Edge> {
    let mut chains: Vec<Chain> = loops.iter().flat_map(|outline| split(outline, fixed)).collect();
    loop {
        for chain in &mut chains {
            chain.kept = reduce(&chain.points, ERRORS[chain.error]);
        }
        let edges: Vec<(usize, Edge)> = chains
            .iter()
            .enumerate()
            .flat_map(|(i, chain)| {
                let edge = |pair: &[Corner]| Edge { from: pair[0], to: pair[1], other: chain.other };
                chain.kept.windows(2).map(move |pair| (i, edge(pair)))
            })
            .collect();
        let mut finer = vec![false; chains.len()];
        for (i, (a, first)) in edges.iter().enumerate() {
            for (b, second) in &edges[i + 1..] {
                if (chains[*a].error < 2 || chains[*b].error < 2) && conflict(first, second) {
                    (finer[*a], finer[*b]) = (true, true);
                }
            }
        }
        let mut changed = false;
        for (chain, finer) in chains.iter_mut().zip(finer) {
            if finer && chain.error < 2 {
                (chain.error, changed) = (chain.error + 1, true);
            }
        }
        if !changed {
            return edges.into_iter().map(|(_, edge)| edge).filter(|edge| edge.from != edge.to).collect();
        }
    }
}

/// Cut a loop at the fixed corners. One without any is cut at two that both sides choose alike.
fn split(outline: &[Edge], fixed: &BTreeSet<Corner>) -> Vec<Chain> {
    let count = outline.len();
    let mut cuts: Vec<usize> = (0..count).filter(|i| fixed.contains(&outline[*i].from)).collect();
    if cuts.is_empty() {
        let low = (0..count).min_by_key(|i| outline[*i].from).expect("a loop has edges");
        let far = |i: &usize| {
            let way = minus(outline[*i].from, outline[low].from);
            (dot(way, way), outline[*i].from)
        };
        cuts = vec![low, (0..count).max_by_key(far).expect("a loop has edges")];
        cuts.sort_unstable();
    }
    (0..cuts.len())
        .map(|i| {
            let (from, to) = (cuts[i], if i + 1 < cuts.len() { cuts[i + 1] } else { cuts[0] + count });
            let points = (from..=to).map(|i| outline[i % count].from).collect();
            Chain { points, other: outline[from].other, error: 0, kept: Vec::new() }
        })
        .collect()
}

/// Douglas and Peucker. The result does not depend on the direction.
fn reduce(points: &[Corner], error: f64) -> Vec<Corner> {
    let last = points.len() - 1;
    let mut kept = vec![points[0]];
    let mut open = vec![(0, last)];
    while let Some((from, to)) = open.pop() {
        let (a, b) = (points[from], points[to]);
        let length = dot(minus(b, a), minus(b, a));
        // The square of the distance, times the square of the length of the line if it has one.
        let far = |i: usize| {
            let (way, line) = (minus(points[i], a), minus(b, a));
            let along = dot(way, line);
            if length == 0 {
                dot(way, way)
            } else if along < 0 {
                dot(way, way) * length
            } else if along > length {
                dot(minus(points[i], b), minus(points[i], b)) * length
            } else {
                cross(way, line) * cross(way, line)
            }
        };
        let worst = (from + 1..to).max_by_key(|i| (far(*i), points[*i]));
        match worst {
            Some(worst) if far(worst) as f64 > error * error * length.max(1) as f64 => {
                open.push((worst, to));
                open.push((from, worst));
            }
            _ => kept.push(b),
        }
    }
    kept
}

/// Whether two edges of one region touch where they should not. Corners may meet, because cells do.
fn conflict(a: &Edge, b: &Edge) -> bool {
    let apart = |axis: usize| {
        a.from[axis].max(a.to[axis]) < b.from[axis].min(b.to[axis])
            || b.from[axis].max(b.to[axis]) < a.from[axis].min(a.to[axis])
    };
    if apart(0) || apart(1) {
        return false;
    }
    let (c, d) = (side(a.from, a.to, b.from).signum(), side(a.from, a.to, b.to).signum());
    let (e, f) = (side(b.from, b.to, a.from).signum(), side(b.from, b.to, a.to).signum());
    // The end of one inside of the other.
    let inside = |edge: &Edge, point: Corner| {
        side(edge.from, edge.to, point) == 0 && dot(minus(edge.from, point), minus(edge.to, point)) < 0
    };
    let same = (a.from == b.to && a.to == b.from) || (a.from == b.from && a.to == b.to);
    c * d < 0 && e * f < 0 || same || inside(a, b.from) || inside(a, b.to) || inside(b, a.from) || inside(b, a.to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_directions_give_the_same_corners() {
        let mut random = agentengine_world::Random::new(3);
        for _ in 0..200 {
            let mut points = vec![[0, 0]];
            for _ in 0..random.whole(1, 60) {
                let [x, z] = points[points.len() - 1];
                points.push(if random.chance(0.6) { [x + 1, z] } else { [x, z + random.whole(-1, 1) as i32] });
            }
            let forward = reduce(&points, ERRORS[0]);
            points.reverse();
            let mut backward = reduce(&points, ERRORS[0]);
            backward.reverse();
            assert_eq!(forward, backward);
        }
    }
}
