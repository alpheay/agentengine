//! From the outline of a region to a few convex polygons.
//!
//! All coordinates are whole numbers, so every decision is exact.
use super::outline::{Corner, Edge, side};
use std::collections::BTreeMap;

/// No triangle.
const NONE: u16 = u16::MAX;
/// The edge is not part of an outline.
const FREE: u16 = u16::MAX - 4;
/// More corners make a polygon slower to search than it saves.
const MOST_CORNERS: usize = 8;

/// A convex polygon, against the clock seen with X to the right and Z up.
pub(crate) struct Convex {
    pub corners: Vec<Corner>,
    /// What is on the other side of the edge that starts at each corner.
    pub sides: Vec<Beside>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Beside {
    /// Another polygon of this region, by its index.
    Polygon(usize),
    /// A wall, a region or the outside, as in an outline.
    Edge(u16),
}

/// A triangulation as a table: for each edge from `a` to `b` the third corner of the triangle on its left.
struct Table {
    points: Vec<Corner>,
    third: Vec<u16>,
    /// The other side of an edge that belongs to an outline.
    fixed: Vec<u16>,
}

/// Positive if `d` is inside of the circle through `a`, `b` and `c`, which go against the clock.
fn in_circle(a: Corner, b: Corner, c: Corner, d: Corner) -> i64 {
    let row = |p: Corner| {
        let (x, y) = (i64::from(p[0] - d[0]), i64::from(p[1] - d[1]));
        (x, y, x * x + y * y)
    };
    let ((ax, ay, a), (bx, by, b), (cx, cy, c)) = (row(a), row(b), row(c));
    ax * (by * c - b * cy) - ay * (bx * c - b * cx) + a * (bx * cy - by * cx)
}

impl Table {
    /// Three corners far outside, and then the points.
    fn new(outline: &[Edge]) -> Self {
        let mut points: Vec<Corner> = outline.iter().map(|edge| edge.from).collect();
        points.sort_unstable();
        points.dedup();
        let far = 4000;
        points.splice(0..0, [[-far, -far], [far, -far], [0, far]]);
        let size = points.len() * points.len();
        let mut table = Self { points, third: vec![NONE; size], fixed: vec![FREE; size] };
        table.add(0, 1, 2);
        let mut near = (0, 1);
        for point in 3..table.points.len() as u16 {
            near = table.insert(point, near);
        }
        table
    }

    fn at(&self, a: u16, b: u16) -> usize {
        a as usize * self.points.len() + b as usize
    }
    fn third(&self, a: u16, b: u16) -> u16 {
        self.third[self.at(a, b)]
    }
    fn side(&self, a: u16, b: u16, c: u16) -> i64 {
        side(self.points[a as usize], self.points[b as usize], self.points[c as usize])
    }
    fn is_fixed(&self, a: u16, b: u16) -> bool {
        self.fixed[self.at(a, b)] != FREE || self.fixed[self.at(b, a)] != FREE
    }
    fn write(&mut self, a: u16, b: u16, c: u16, value: [u16; 3]) {
        for ((from, to), value) in [(a, b), (b, c), (c, a)].into_iter().zip(value) {
            let at = self.at(from, to);
            self.third[at] = value;
        }
    }
    fn add(&mut self, a: u16, b: u16, c: u16) {
        self.write(a, b, c, [c, a, b]);
    }
    fn remove(&mut self, a: u16, b: u16, c: u16) {
        self.write(a, b, c, [NONE; 3]);
    }

    /// Add a point, starting to look for its place at an edge. Returns an edge near the new point.
    fn insert(&mut self, p: u16, near: (u16, u16)) -> (u16, u16) {
        let (mut a, mut b) = near;
        let c = loop {
            let c = self.third(a, b);
            // Leave the triangle through an edge that has the point on the other side.
            if self.side(b, c, p) < 0 {
                (a, b) = (c, b);
            } else if self.side(c, a, p) < 0 {
                (a, b) = (a, c);
            } else if self.side(a, b, p) < 0 {
                (a, b) = (b, a);
            } else {
                break c;
            }
        };
        self.remove(a, b, c);
        let mut check = Vec::new();
        for (from, to) in [(a, b), (b, c), (c, a)] {
            if self.side(from, to, p) != 0 {
                self.add(from, to, p);
                check.push((from, to));
                continue;
            }
            // On the edge, so the triangle behind it is cut as well.
            let other = self.third(to, from);
            if other != NONE {
                self.remove(to, from, other);
                self.add(from, other, p);
                self.add(other, to, p);
                check.extend([(from, other), (other, to)]);
            }
        }
        let known = check[0];
        self.improve(check);
        // The first edge can be gone now, but the point is still connected to its start.
        if self.third(known.0, known.1) != NONE { known } else { (p, self.spoke(p)) }
    }
    /// A corner that is connected to this one.
    fn spoke(&self, a: u16) -> u16 {
        (0..self.points.len() as u16).find(|b| self.third(a, *b) != NONE).expect("every point is in a triangle")
    }

    /// Turn the edge of two triangles where that makes them less narrow.
    fn improve(&mut self, mut open: Vec<(u16, u16)>) {
        while let Some((a, b)) = open.pop() {
            let (c, d) = (self.third(a, b), self.third(b, a));
            if c == NONE || d == NONE || self.is_fixed(a, b) {
                continue;
            }
            let point = |i: u16| self.points[i as usize];
            if in_circle(point(a), point(b), point(c), point(d)) > 0 && self.can_flip(a, b, c, d) {
                self.flip(a, b, c, d);
                open.extend([(a, d), (d, b), (b, c), (c, a)]);
            }
        }
    }
    /// Whether the two triangles form a convex shape.
    fn can_flip(&self, a: u16, b: u16, c: u16, d: u16) -> bool {
        self.side(c, d, b) > 0 && self.side(d, c, a) > 0
    }
    fn flip(&mut self, a: u16, b: u16, c: u16, d: u16) {
        self.remove(a, b, c);
        self.remove(b, a, d);
        self.add(d, c, a);
        self.add(c, d, b);
    }

    /// Make a line an edge.
    fn force(&mut self, a: u16, b: u16, other: u16) {
        if a == b {
            return;
        }
        if self.third(a, b) == NONE && self.third(b, a) == NONE {
            // Find the edge across the line in one of the triangles around the start.
            let count = self.points.len() as u16;
            let mut across = None;
            for v in 0..count {
                let w = self.third(a, v);
                if v == a || w == NONE {
                    continue;
                }
                let (right, left) = (self.side(a, b, v), self.side(a, b, w));
                for (point, side) in [(v, right), (w, left)] {
                    if side == 0 && point != b && self.is_between(a, point, b) {
                        self.force(a, point, other);
                        return self.force(point, b, other);
                    }
                }
                if right < 0 && left > 0 {
                    across = Some((v, w));
                }
            }
            let Some(mut across) = across else { return };
            // All edges from there to the end.
            let mut open = std::collections::VecDeque::new();
            loop {
                open.push_back(across);
                let (v, w) = across;
                let next = self.third(w, v);
                if next == b || next == NONE {
                    break;
                }
                let place = self.side(a, b, next);
                if place == 0 {
                    self.force(a, next, other);
                    return self.force(next, b, other);
                }
                across = if place > 0 { (v, next) } else { (next, w) };
            }
            // Turning them one after the other takes them out of the way. It ends, but nobody should wait
            // for it if an outline is broken.
            let mut patience = open.len() * open.len() * 4 + 100;
            while let Some((v, w)) = open.pop_front() {
                patience -= 1;
                if patience == 0 {
                    return;
                }
                let (c, d) = (self.third(v, w), self.third(w, v));
                if c == NONE || d == NONE {
                    continue;
                }
                if !self.can_flip(v, w, c, d) || self.is_fixed(v, w) {
                    open.push_back((v, w));
                    continue;
                }
                self.flip(v, w, c, d);
                let (left, right) = (self.side(a, b, c), self.side(a, b, d));
                if left != 0 && right != 0 && (left > 0) != (right > 0) {
                    open.push_back(if left > 0 { (d, c) } else { (c, d) });
                }
            }
        }
        let at = self.at(a, b);
        self.fixed[at] = other;
    }
    fn is_between(&self, a: u16, point: u16, b: u16) -> bool {
        let [a, point, b] = [a, point, b].map(|i| self.points[i as usize]);
        (0..2).all(|axis| point[axis] >= a[axis].min(b[axis]) && point[axis] <= a[axis].max(b[axis]))
    }
}

/// Cut a region into convex polygons.
pub(crate) fn polygons(outline: &[Edge]) -> Vec<Convex> {
    if outline.len() < 3 {
        return Vec::new();
    }
    let mut table = Table::new(outline);
    let number: BTreeMap<Corner, u16> = table.points.iter().enumerate().map(|(i, p)| (*p, i as u16)).collect();
    let edges: Vec<(u16, u16)> = outline.iter().map(|edge| (number[&edge.from], number[&edge.to])).collect();
    for ((a, b), edge) in edges.iter().zip(outline) {
        table.force(*a, *b, edge.other);
    }
    let count = table.points.len() as u16;
    let all = |table: &Table| {
        let pairs = (0..count).flat_map(|a| (a + 1..count).map(move |b| (a, b)));
        pairs.filter(|(a, b)| table.third(*a, *b) != NONE && table.third(*b, *a) != NONE).collect::<Vec<_>>()
    };
    let free = all(&table).into_iter().filter(|(a, b)| !table.is_fixed(*a, *b)).collect();
    table.improve(free);

    // Everything on the left of an outline belongs to the region, up to the next outline.
    let mut shapes: Vec<Vec<u16>> = Vec::new();
    let mut owner = vec![usize::MAX; table.third.len()];
    let mut open: Vec<(u16, u16)> = edges;
    open.reverse();
    while let Some((a, b)) = open.pop() {
        let c = table.third(a, b);
        if c == NONE || owner[table.at(a, b)] != usize::MAX {
            continue;
        }
        for (from, to) in [(a, b), (b, c), (c, a)] {
            owner[table.at(from, to)] = shapes.len();
            if !table.is_fixed(from, to) {
                open.push((to, from));
            }
        }
        shapes.push(vec![a, b, c]);
    }

    // Unite them across the longest edges first, as long as they stay convex.
    let length = |(a, b): &(u16, u16)| {
        let (a, b) = (table.points[*a as usize], table.points[*b as usize]);
        (a[0] - b[0]).pow(2) + (a[1] - b[1]).pow(2)
    };
    let mut inner: Vec<(u16, u16)> = all(&table).into_iter().filter(|(a, b)| !table.is_fixed(*a, *b)).collect();
    inner.sort_by_key(|edge| (-length(edge), *edge));
    for (a, b) in inner {
        let (left, right) = (owner[table.at(a, b)], owner[table.at(b, a)]);
        if left == usize::MAX || right == usize::MAX || left == right {
            continue;
        }
        if shapes[left].len() + shapes[right].len() - 2 > MOST_CORNERS {
            continue;
        }
        // From `b` around the left one back to `a`, then around the right one.
        let around = |shape: &[u16], start: u16| {
            let at = shape.iter().position(|v| *v == start).expect("a corner of its own edge");
            (0..shape.len() - 1).map(|i| shape[(at + i) % shape.len()]).collect::<Vec<_>>()
        };
        let mut whole = around(&shapes[left], b);
        whole.extend(around(&shapes[right], a));
        let corner = |i: usize| {
            let n = whole.len();
            table.side(whole[(i + n - 1) % n], whole[i], whole[(i + 1) % n])
        };
        // Only the ends of the edge have changed.
        if corner(0) < 0 || corner(shapes[left].len() - 1) < 0 {
            continue;
        }
        for i in 0..whole.len() {
            owner[table.at(whole[i], whole[(i + 1) % whole.len()])] = left;
        }
        shapes[left] = whole;
        shapes[right].clear();
    }
    let mut index = vec![usize::MAX; shapes.len()];
    let mut used = 0;
    for (shape, index) in shapes.iter().zip(&mut index) {
        if !shape.is_empty() {
            (*index, used) = (used, used + 1);
        }
    }
    let convex = |shape: &Vec<u16>| {
        let next = |i: usize| shape[(i + 1) % shape.len()];
        let beside = |i: usize| {
            let (a, b) = (shape[i], next(i));
            match (table.fixed[table.at(a, b)], owner[table.at(b, a)]) {
                // An edge that only the other side has cannot happen with a closed outline.
                (FREE, _) if table.is_fixed(a, b) => Beside::Edge(super::outline::WALL),
                (FREE, usize::MAX) => Beside::Edge(super::outline::WALL),
                (FREE, other) => Beside::Polygon(index[other]),
                (edge, _) => Beside::Edge(edge),
            }
        };
        Convex {
            corners: shape.iter().map(|v| table.points[*v as usize]).collect(),
            sides: (0..shape.len()).map(beside).collect(),
        }
    };
    shapes.iter().filter(|shape| !shape.is_empty()).map(convex).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::outline::WALL;

    fn area(corners: &[Corner]) -> i64 {
        (2..corners.len()).map(|i| side(corners[0], corners[i - 1], corners[i])).sum()
    }
    fn closed(corners: &[Corner]) -> Vec<Edge> {
        let edge = |i: usize| Edge { from: corners[i], to: corners[(i + 1) % corners.len()], other: WALL };
        (0..corners.len()).map(edge).collect()
    }

    #[test]
    fn a_square_with_a_hole_is_covered_once() {
        let mut outline = closed(&[[0, 0], [10, 0], [10, 10], [0, 10]]);
        outline.extend(closed(&[[4, 4], [4, 6], [6, 6], [6, 4]]));
        let parts = polygons(&outline);
        assert_eq!(parts.iter().map(|p| area(&p.corners)).sum::<i64>(), 2 * (100 - 4));
        assert!(parts.len() <= 5, "{} polygons", parts.len());
        for (i, part) in parts.iter().enumerate() {
            let n = part.corners.len();
            assert!((0..n).all(|i| side(part.corners[i], part.corners[(i + 1) % n], part.corners[(i + 2) % n]) >= 0));
            for beside in &part.sides {
                if let Beside::Polygon(other) = beside {
                    assert!(parts[*other].sides.contains(&Beside::Polygon(i)));
                }
            }
        }
    }

    /// Stars have narrow corners, long lines across many triangles, and points on a line.
    #[test]
    fn any_star_is_covered_once() {
        let mut random = agentengine_world::Random::new(1);
        for _ in 0..300 {
            let count = random.whole(3, 40) as usize;
            let mut star = Vec::new();
            for i in 0..count {
                let angle = i as f64 / count as f64 * std::f64::consts::TAU;
                let far = random.range(3., 60.);
                let (sin, cos) = (agentengine_core::math::real::sin(angle), agentengine_core::math::real::cos(angle));
                star.push([(far * cos) as i32, (far * sin) as i32]);
            }
            star.dedup();
            let outline = closed(&star);
            // Rounding can make a star touch itself.
            let touches = |i: usize| {
                (0..star.len()).any(|j| {
                    let (a, b) = (star[i], star[(i + 1) % star.len()]);
                    star[j] != a
                        && star[j] != b
                        && side(a, b, star[j]) == 0
                        && (0..2).all(|k| star[j][k] >= a[k].min(b[k]) && star[j][k] <= a[k].max(b[k]))
                })
            };
            let mut unique = star.clone();
            unique.sort_unstable();
            unique.dedup();
            if star.len() < 3 || area(&star) <= 0 || unique.len() < star.len() || (0..star.len()).any(touches) {
                continue;
            }
            let covered: i64 = polygons(&outline).iter().map(|p| area(&p.corners)).sum();
            assert_eq!(covered, area(&star), "{star:?}");
        }
    }
}
