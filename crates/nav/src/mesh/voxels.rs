//! From triangles to places where somebody can stand.
//!
//! The space of a tile is cut into columns. Each column has a list of solid spans, and the gap above a span is
//! a place if it is high enough. In contrast to Recast the heights are not rounded, so floors stay exact.
use agentengine_core::Vec3;

/// No place.
pub(crate) const NONE: u32 = u32::MAX;
/// Left, back, right, forward: -X, +Z, +X, -Z.
pub(crate) const SIDES: [(i32, i32); 4] = [(-1, 0), (0, 1), (1, 0), (0, -1)];
/// Rounding must not decide.
const EPSILON: f32 = 0.001;

/// Who walks here, in metres.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Body {
    pub radius: f32,
    pub height: f32,
    pub step: f32,
    /// The least that the normal of a floor points up.
    pub upright: f32,
}

#[derive(Clone, Copy, Debug)]
struct Span {
    low: f32,
    high: f32,
    /// The height in the middle of the column.
    floor: f32,
    /// 0 is too steep.
    area: u8,
    next: u32,
}

/// Solid spans in columns.
pub(crate) struct Solid {
    /// The world at the corner of the first column, and the size of one.
    corner: (f32, f32),
    cell: f32,
    width: usize,
    columns: Vec<u32>,
    spans: Vec<Span>,
    body: Body,
}

/// A convex polygon that is being cut to the size of a column.
#[derive(Clone, Copy)]
struct Cut {
    count: usize,
    points: [[f32; 3]; 12],
}

impl Cut {
    /// The parts below and above a line across an axis.
    fn split(&self, axis: usize, at: f32) -> (Self, Self) {
        let empty = Self { count: 0, points: [[0.; 3]; 12] };
        let (mut below, mut above) = (empty, empty);
        let mut push = |to_above: bool, point: [f32; 3]| {
            let part = if to_above { &mut above } else { &mut below };
            part.points[part.count] = point;
            part.count += 1;
        };
        for i in 0..self.count {
            let (a, b) = (self.points[i], self.points[(i + 1) % self.count]);
            let (da, db) = (a[axis] - at, b[axis] - at);
            if da <= 0. {
                push(false, a);
            }
            if da >= 0. {
                push(true, a);
            }
            if da * db < 0. {
                let t = da / (da - db);
                let mut middle = [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t);
                middle[axis] = at;
                push(false, middle);
                push(true, middle);
            }
        }
        (below, above)
    }
    fn range(&self, axis: usize) -> (f32, f32) {
        let values = self.points[..self.count].iter().map(|p| p[axis]);
        values.fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), v| (low.min(v), high.max(v)))
    }
}

impl Solid {
    pub fn new(corner: (f32, f32), cell: f32, width: usize, body: Body) -> Self {
        Self { corner, cell, width, columns: vec![NONE; width * width], spans: Vec::new(), body }
    }

    /// Add a surface. A `filled` one is a convex body without a hollow inside. It may be open at the bottom.
    pub fn add(&mut self, triangles: impl Iterator<Item = [Vec3; 3]>, area: u8, two_sided: bool, filled: bool) {
        // Of a body only the lowest and the highest point in each column matter.
        let mut whole: Vec<Option<Span>> = if filled { vec![None; self.width * self.width] } else { Vec::new() };
        for triangle in triangles {
            self.cut(triangle, area, two_sided, &mut |solid, column, span| match whole.get_mut(column) {
                Some(Some(all)) => {
                    let (low, top) = (all.low.min(span.low), if solid.is_top(&span, all) { span } else { *all });
                    *all = Span { low, ..top };
                }
                Some(empty) => *empty = Some(span),
                None => solid.insert(column, span),
            });
        }
        let bottom = whole.iter().flatten().fold(f32::INFINITY, |low, span| low.min(span.low));
        for (column, span) in whole.into_iter().enumerate() {
            if let Some(mut span) = span {
                // Models often have no face where they stand on the ground.
                if span.high - span.low < EPSILON {
                    span.low = bottom;
                }
                self.insert(column, span);
            }
        }
    }

    /// Cut a triangle into columns.
    fn cut(&mut self, triangle: [Vec3; 3], area: u8, two_sided: bool, found: &mut dyn FnMut(&mut Self, usize, Span)) {
        let [a, b, c] = triangle;
        let normal = (b - a).cross(c - a);
        let length = normal.length() as f32;
        if length <= f32::MIN_POSITIVE {
            return;
        }
        let up = normal.y / length;
        let walkable = if two_sided { up.abs() } else { up } >= self.body.upright;
        let local = |v: Vec3| [(v.x - self.corner.0) / self.cell, v.y, (v.z - self.corner.1) / self.cell];
        let mut rest = Cut { count: 3, points: [[0.; 3]; 12] };
        for (point, vertex) in rest.points.iter_mut().zip(triangle) {
            *point = local(vertex);
        }
        let last = self.width as f32 - 1.;
        let (low, high) = rest.range(2);
        if high < 0. || low >= last + 1. {
            return;
        }
        let first_row = low.floor().max(0.);
        rest = rest.split(2, first_row).1;
        for row in first_row as usize..=high.floor().min(last) as usize {
            let (mut strip, after) = rest.split(2, row as f32 + 1.);
            rest = after;
            if strip.count < 3 {
                continue;
            }
            let (low, high) = strip.range(0);
            if high < 0. || low >= last + 1. {
                continue;
            }
            let first = low.floor().max(0.);
            strip = strip.split(0, first).1;
            for column in first as usize..=high.floor().min(last) as usize {
                let (piece, after) = strip.split(0, column as f32 + 1.);
                strip = after;
                if piece.count < 3 {
                    continue;
                }
                let (low, high) = piece.range(1);
                let floor = if walkable {
                    // The height of the plane in the middle of the column.
                    let x = self.corner.0 + (column as f32 + 0.5) * self.cell - a.x;
                    let z = self.corner.1 + (row as f32 + 0.5) * self.cell - a.z;
                    a.y - (normal.x * x + normal.z * z) / normal.y
                } else {
                    high
                };
                let span = Span { low, high, floor, area: if walkable { area } else { 0 }, next: NONE };
                found(self, row * self.width + column, span);
            }
        }
    }

    /// Which of two surfaces one stands on.
    fn is_top(&self, new: &Span, old: &Span) -> bool {
        if (new.high - old.high).abs() < EPSILON { new.area > old.area } else { new.high > old.high }
    }

    /// Add a span to a column and unite it with those that it touches.
    fn insert(&mut self, column: usize, mut new: Span) {
        let (mut before, mut at) = (NONE, self.columns[column]);
        while at != NONE {
            let old = self.spans[at as usize];
            if old.low > new.high {
                break;
            }
            if old.high < new.low {
                (before, at) = (at, old.next);
                continue;
            }
            let (top, under) = if self.is_top(&new, &old) { (new, old) } else { (old, new) };
            // One can step from the lower surface onto the edge of the other, however steep that is.
            let area = if top.area == 0 && top.high - under.high <= self.body.step { under.area } else { top.area };
            new = Span { low: new.low.min(old.low), area, ..top };
            // Take the old one out.
            at = old.next;
            if before == NONE { self.columns[column] = at } else { self.spans[before as usize].next = at }
        }
        let place = self.spans.len() as u32;
        self.spans.push(Span { next: at, ..new });
        if before == NONE { self.columns[column] = place } else { self.spans[before as usize].next = place }
    }
}

/// The places where somebody can stand, column by column and from the bottom to the top.
pub(crate) struct Places {
    pub width: usize,
    /// Where the places of a column start. One more than there are columns.
    pub first: Vec<u32>,
    pub column: Vec<u32>,
    pub floor: Vec<f32>,
    ceiling: Vec<f32>,
    /// 0 after somebody has found out that nobody can be here.
    pub area: Vec<u8>,
    /// The place beside it on each of the [`SIDES`], if one can step there.
    pub beside: Vec<[u32; 4]>,
}

impl Places {
    pub fn new(solid: &Solid) -> Self {
        let body = solid.body;
        let mut places = Self {
            width: solid.width,
            first: Vec::with_capacity(solid.columns.len() + 1),
            column: Vec::new(),
            floor: Vec::new(),
            ceiling: Vec::new(),
            area: Vec::new(),
            beside: Vec::new(),
        };
        for (column, first) in solid.columns.iter().enumerate() {
            places.first.push(places.floor.len() as u32);
            let mut at = *first;
            // The surface below, if one can stand there.
            let mut below: Option<(f32, u8)> = None;
            while at != NONE {
                let span = solid.spans[at as usize];
                at = span.next;
                let ceiling = if at == NONE { f32::INFINITY } else { solid.spans[at as usize].low };
                // A steep thing that is low enough to step over does not count.
                let over = below.filter(|(floor, _)| span.floor - floor <= body.step + EPSILON).map(|(_, area)| area);
                let area = if span.area == 0 { over.unwrap_or(0) } else { span.area };
                below = (span.area != 0).then_some((span.floor, span.area));
                if area != 0 && ceiling - span.floor >= body.height - EPSILON {
                    places.column.push(column as u32);
                    places.floor.push(span.floor);
                    places.ceiling.push(ceiling);
                    places.area.push(area);
                }
            }
        }
        places.first.push(places.floor.len() as u32);
        places.beside = vec![[NONE; 4]; places.floor.len()];
        places.connect(body);
        places
    }

    pub fn count(&self) -> usize {
        self.floor.len()
    }
    /// The places of a column.
    pub fn at(&self, x: i32, z: i32) -> std::ops::Range<usize> {
        if x < 0 || z < 0 || x >= self.width as i32 || z >= self.width as i32 {
            return 0..0;
        }
        let column = z as usize * self.width + x as usize;
        self.first[column] as usize..self.first[column + 1] as usize
    }
    pub fn cell(&self, place: usize) -> (i32, i32) {
        let column = self.column[place] as usize;
        ((column % self.width) as i32, (column / self.width) as i32)
    }

    fn connect(&mut self, body: Body) {
        for place in 0..self.count() {
            let (x, z) = self.cell(place);
            for (side, (dx, dz)) in SIDES.iter().enumerate() {
                let steps = |other: &usize| (self.floor[*other] - self.floor[place]).abs();
                let fits = |other: &usize| {
                    let floor = self.floor[*other].max(self.floor[place]);
                    let ceiling = self.ceiling[*other].min(self.ceiling[place]);
                    steps(other) <= body.step + EPSILON && ceiling - floor >= body.height - EPSILON
                };
                let best = self.at(x + dx, z + dz).filter(fits).min_by(|a, b| steps(a).total_cmp(&steps(b)));
                self.beside[place][side] = best.map_or(NONE, |other| other as u32);
            }
        }
    }

    /// Give all places in a box an area.
    pub fn mark(&mut self, low: (f32, f32, f32), high: (f32, f32, f32), area: u8) {
        for place in 0..self.count() {
            let (x, z) = self.cell(place);
            let (x, z) = (x as f32 + 0.5, z as f32 + 0.5);
            let y = self.floor[place];
            if x >= low.0 && x <= high.0 && z >= low.2 && z <= high.2 && y >= low.1 - EPSILON && y <= high.1 {
                self.area[place] = area;
            }
        }
        self.close();
    }
    /// Nobody steps to a place where nobody can be.
    fn close(&mut self) {
        for place in 0..self.count() {
            for side in 0..4 {
                let other = self.beside[place][side];
                if other != NONE && (self.area[place] == 0 || self.area[other as usize] == 0) {
                    self.beside[place][side] = NONE;
                }
            }
        }
    }

    /// Take away the places that are too near to a wall or a ledge. A step to the side counts 10 and a diagonal
    /// one 14, which is right up to a few percent.
    pub fn shrink(&mut self, cells: f32) {
        // Of a place at the wall, half a cell.
        const EDGE: u32 = 5;
        // The outer side of a place has to be far enough away. A quarter of a cell is less than walls are off.
        let least = ((cells - 0.25) * 10.).max(0.) as u32 + EDGE;
        let count = self.count();
        let mut far = vec![u32::MAX / 2; count];
        for place in 0..count {
            if self.area[place] == 0 || self.beside[place].contains(&NONE) {
                far[place] = EDGE;
            }
        }
        // First from the lower corner, then from the upper one, each time over the two sides that are done.
        for (order, sides) in [(false, [(0, 3), (3, 2)]), (true, [(2, 1), (1, 0)])] {
            for i in 0..count {
                let place = if order { count - 1 - i } else { i };
                let mut best = far[place];
                for (side, corner) in sides {
                    let next = self.beside[place][side];
                    if next != NONE {
                        best = best.min(far[next as usize] + 10);
                        let diagonal = self.beside[next as usize][corner];
                        if diagonal != NONE {
                            best = best.min(far[diagonal as usize] + 14);
                        }
                    }
                }
                far[place] = best;
            }
        }
        for place in 0..count {
            if far[place] < least {
                self.area[place] = 0;
            }
        }
        self.close();
    }
}
