//! Points between the cells: lines of sight, smooth paths and walkers that have a width.
//!
//! All points here are counted in cells from the lower left corner of the grid.
use super::{Grid, middle};
use agentengine_core::{Vec2, Vec2i};

/// Walls may be touched, and rounding must not count as a hit.
const TOUCH: f32 = 0.001;

/// The point of a cell that is nearest to `point`.
fn nearest_in(cell: Vec2i, point: Vec2) -> Vec2 {
    let low = Vec2::from(cell);
    point.clamp(low, low + Vec2::ONE)
}

/// The square of the distance between a line and a cell.
fn line_to_cell(from: Vec2, to: Vec2, cell: Vec2i) -> f64 {
    let way = to - from;
    // Clip the line to the cell. If something is left, it passes through.
    let (mut enter, mut leave) = (0f32, 1f32);
    let low = Vec2::from(cell);
    for axis in 0..2 {
        if way[axis] == 0. {
            if from[axis] < low[axis] || from[axis] > low[axis] + 1. {
                leave = -1.;
            }
        } else {
            let (a, b) = ((low[axis] - from[axis]) / way[axis], (low[axis] + 1. - from[axis]) / way[axis]);
            (enter, leave) = (enter.max(a.min(b)), leave.min(a.max(b)));
        }
    }
    if enter <= leave {
        return 0.;
    }
    let ends = [from, to].map(|end| end.distance_squared_to(nearest_in(cell, end)));
    let corners = [Vec2::ZERO, Vec2::RIGHT, Vec2::DOWN, Vec2::ONE].map(|corner| {
        let corner = low + corner;
        let along = ((corner - from).dot(way) / way.length_squared().max(1e-12)).clamp(0., 1.);
        corner.distance_squared_to(from + way * along)
    });
    ends.into_iter().chain(corners).fold(f64::INFINITY, f64::min)
}

impl Grid {
    /// Whether a walker with the radius of the grid can go from cell to cell in a straight line.
    pub fn line_of_sight(&self, from: Vec2i, to: Vec2i) -> bool {
        self.is_free(from) && self.is_free(to) && self.clear(middle(from), middle(to), self.radius() / self.layout.cell)
    }

    /// Whether a circle can move along a line without touching a blocked cell.
    pub(crate) fn clear(&self, from: Vec2, to: Vec2, radius: f32) -> bool {
        // Without any width it would slip between two cells that touch at a corner.
        let radius = (radius - TOUCH).max(TOUCH);
        let (low, high) = if from.y <= to.y { (from, to) } else { (to, from) };
        let slope = if high.y - low.y > 1e-6 { (high.x - low.x) / (high.y - low.y) } else { 0. };
        let rows = (low.y - radius).floor() as i32..=(high.y + radius).floor() as i32;
        rows.into_iter().all(|y| {
            // The piece of the line that is near enough to this row to touch it.
            let (mut a, mut b) = (low.x, high.x);
            if slope != 0. {
                a = low.x + slope * ((y as f32 - radius).max(low.y) - low.y);
                b = low.x + slope * ((y as f32 + 1. + radius).min(high.y) - low.y);
            }
            let (first, last) = ((a.min(b) - radius).floor() as i32, (a.max(b) + radius).floor() as i32);
            !self.solid.any(first, last, y)
                || (first..=last).all(|x| {
                    let far = || line_to_cell(from, to, Vec2i::new(x, y)) >= f64::from(radius * radius);
                    !self.solid.blocked(x, y) || far()
                })
        })
    }

    /// Whether all free cells cost the same.
    pub(crate) fn is_plain(&self) -> bool {
        self.rough == 0
    }

    /// What it costs to walk along a line, in cells that cost 1. A blocked cell costs nothing here.
    pub(crate) fn line_cost(&self, from: Vec2, to: Vec2) -> f64 {
        let way = to - from;
        // Every place where the line enters another cell.
        let mut cuts = vec![0f32, 1.];
        for axis in 0..2 {
            let (low, high) = (from[axis].min(to[axis]), from[axis].max(to[axis]));
            for line in low.ceil() as i32..=high.floor() as i32 {
                if way[axis] != 0. {
                    cuts.push(((line as f32 - from[axis]) / way[axis]).clamp(0., 1.));
                }
            }
        }
        cuts.sort_unstable_by(f32::total_cmp);
        let piece = |pair: &[f32]| {
            let at = from + way * f64::from((pair[0] + pair[1]) / 2.);
            let cost = self.cost(Vec2i::new(at.x.floor() as i32, at.y.floor() as i32));
            f64::from(pair[1] - pair[0]) * f64::from(cost)
        };
        cuts.windows(2).map(piece).sum::<f64>() * way.length()
    }

    /// The corners that are left of a path when everything between them is walked in a straight line. It
    /// never leads through cells that are more expensive than those of the path.
    pub fn smooth(&self, path: &[Vec2i]) -> Vec<Vec2i> {
        let points: Vec<Vec2> = path.iter().map(|cell| middle(*cell)).collect();
        self.tighten(&points, self.radius() / self.layout.cell).into_iter().map(|i| path[i]).collect()
    }

    /// Which points of a path have to stay.
    pub(crate) fn tighten(&self, points: &[Vec2], radius: f32) -> Vec<usize> {
        let Some(last) = points.len().checked_sub(1) else { return Vec::new() };
        // What the path costs up to each point.
        let mut costs = vec![0.];
        if self.rough > 0 {
            costs.extend(points.windows(2).scan(0., |sum, leg| {
                *sum += self.line_cost(leg[0], leg[1]);
                Some(*sum)
            }));
        }
        let straight = |a: usize, b: usize| {
            b <= a + 1
                || self.clear(points[a], points[b], radius)
                    && (self.rough == 0
                        || self.line_cost(points[a], points[b]) <= (costs[b] - costs[a]) * 1.0001 + 0.0001)
        };
        // Between two turns the path is straight, so look at the turns first.
        let turns = |i: &usize| {
            let (before, after) = (points[*i] - points[*i - 1], points[*i + 1] - points[*i]);
            before.cross(after).abs() > 1e-6
        };
        let turns: Vec<usize> = (1..last).filter(turns).chain([last]).collect();
        let (mut kept, mut next) = (vec![0], 0);
        while next < turns.len() {
            let from = kept[kept.len() - 1];
            if straight(from, turns[next]) {
                next += 1;
                continue;
            }
            // Somewhere before this turn a wall comes in between. Go as far as it is out of sight.
            let mut seen = if next == 0 { from + 1 } else { turns[next - 1].max(from + 1) };
            let mut hidden = turns[next];
            while hidden - seen > 1 {
                let half = seen + (hidden - seen) / 2;
                if straight(from, half) { seen = half } else { hidden = half }
            }
            kept.push(seen);
        }
        kept.push(last);
        kept.dedup();
        // A corner that was needed from one side may not be needed from the other.
        let mut i = 1;
        while i + 1 < kept.len() {
            if straight(kept[i - 1], kept[i + 1]) {
                kept.remove(i);
                i = i.max(2) - 1;
            } else {
                i += 1;
            }
        }
        kept
    }

    /// The nearest free cell, not farther than `within` cells away.
    pub(crate) fn nearest_free(&self, point: Vec2, within: f32) -> Option<Vec2i> {
        let cell = Vec2i::new(point.x.floor() as i32, point.y.floor() as i32);
        if self.is_free(cell) {
            return Some(cell);
        }
        let around = within.ceil().clamp(0., 64.) as i32;
        let cells = (-around..=around).flat_map(|y| (-around..=around).map(move |x| cell + Vec2i::new(x, y)));
        let far = |cell: Vec2i| nearest_in(cell, point).distance_squared_to(point);
        let near = cells.filter(|cell| self.is_free(*cell)).map(|cell| (far(cell), cell));
        let near = near.filter(|(far, _)| *far <= f64::from(within * within));
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, cell)| cell)
    }

    /// The cell nearest to a point among all that one can get to from `start`, which is free.
    pub(crate) fn nearest_from(&self, start: Vec2i, point: Vec2, work: &mut u32) -> Vec2i {
        let size = self.size();
        let inside = point.floor().clamp(Vec2::ZERO, Vec2::from(size - Vec2i::ONE));
        let middle = Vec2i::new(inside.x as i32, inside.y as i32);
        let far = |cell: Vec2i| nearest_in(cell, point).distance_squared_to(point);
        // Of several that are equally near, the one that is nearest to the start.
        let rate = |cell: Vec2i| (far(cell), nearest_in(cell, point).distance_squared_to(Vec2::from(start)), cell);
        let mut best = rate(start);
        let mut looked = 0;
        // Around the point in squares that grow. What is farther out is at least so far away.
        for ring in 0..size.x.max(size.y) {
            let least = f64::from(ring - 1).max(0.);
            if best.0 < far(middle) + least * least {
                break;
            }
            let mut look = |x: i32, y: i32| {
                let cell = middle + Vec2i::new(x, y);
                looked += 1;
                if self.is_reachable(start, cell) {
                    let found = rate(cell);
                    if found.0.total_cmp(&best.0).then(found.1.total_cmp(&best.1)).is_lt() {
                        best = found;
                    }
                }
            };
            for x in -ring..=ring {
                look(x, -ring);
                if ring > 0 {
                    look(x, ring);
                }
            }
            for y in 1 - ring..ring {
                look(-ring, y);
                look(ring, y);
            }
        }
        // That is less work than a step of a search.
        *work += looked / 16;
        best.2
    }

    /// Every blocked cell near a point, with its nearest point and how far that is.
    pub(crate) fn walls(&self, point: Vec2, within: f32, visit: &mut dyn FnMut(Vec2, f32)) {
        let low = (point - Vec2::splat(within)).floor();
        let high = (point + Vec2::splat(within)).floor();
        for y in low.y as i32..=high.y as i32 {
            for x in low.x as i32..=high.x as i32 {
                if self.solid.blocked(x, y) {
                    let nearest = nearest_in(Vec2i::new(x, y), point);
                    let far = nearest.distance_to(point) as f32;
                    if far <= within {
                        visit(nearest, far);
                    }
                }
            }
        }
    }

    /// The place nearest to `point` where a circle touches no wall. In a gap that is too narrow it stays
    /// between the walls.
    pub(crate) fn fit(&self, point: Vec2, radius: f32) -> Vec2 {
        let mut at = point;
        for _ in 0..8 {
            let mut worst = (radius - TOUCH, Vec2::ZERO);
            self.walls(at, radius, &mut |nearest, far| {
                if far < worst.0 {
                    worst = (far, nearest);
                }
            });
            if worst.0 >= radius - TOUCH {
                break;
            }
            if worst.0 > 0. {
                at = worst.1 + (at - worst.1) * f64::from(radius / worst.0);
            } else {
                // In a wall, or exactly on its edge.
                let Some(cell) = self.nearest_free(at, 64.) else { return at };
                at = nearest_in(cell, at);
                at += (middle(cell) - at).limit_length(f64::from(TOUCH * 2.));
            }
        }
        at
    }

    /// Move a circle, along walls where they are in the way.
    pub(crate) fn slide(&self, from: Vec2, to: Vec2, radius: f32) -> Vec2 {
        let way = to - from;
        // Small enough that it cannot jump over a wall.
        let steps = (way.length() / 0.45).ceil().clamp(1., 1000.);
        (0..steps as u32).fold(self.fit(from, radius), |at, _| self.fit(at + way / steps, radius))
    }
}
