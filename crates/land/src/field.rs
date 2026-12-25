//! The land as numbers: heights and colors of a grid, and what lies between.
use crate::noise::{layers, mix, step};
use crate::shape::{Form, Picture};
use crate::terrain::{Landform, Paint, Stamp, Terrain};
use agentengine_core::math::real;
use agentengine_core::{Fault, Result, Vec2, Vec3, jobs};
use agentengine_reflect::StateHash;

/// The most cells along one side.
pub const MOST: u32 = 2048;
/// Cells along one side of a piece that is drawn at once. The size of a terrain is a multiple of it.
pub const PIECE: u32 = 32;

/// A stamp with its place on the terrain.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub stamp: Stamp,
    pub at: [f64; 2],
    /// Cosine and sine of its turn.
    pub turn: [f64; 2],
    /// Of its entity, above the terrain.
    pub height: f64,
}

impl Placed {
    pub fn still(stamp: Stamp) -> Self {
        Self { stamp, at: [0.; 2], turn: [1., 0.], height: 0. }
    }
    fn place(&self, at: Vec2) -> [f64; 2] {
        let ([x, z], [cos, sin]) = ([f64::from(at.x), f64::from(at.y)], self.turn);
        [self.at[0] + x * cos + z * sin, self.at[1] - x * sin + z * cos]
    }
    /// The other way around, for a place on the terrain.
    fn within(&self, [x, z]: [f64; 2]) -> [f64; 2] {
        let ([x, z], [cos, sin]) = ([x - self.at[0], z - self.at[1]], self.turn);
        [x * cos - z * sin, x * sin + z * cos]
    }
    pub fn hash_state(&self, hash: &mut StateHash) {
        use agentengine_reflect::Reflect;
        self.stamp.hash_state(hash);
        for number in [self.at[0], self.at[1], self.turn[0], self.turn[1], self.height] {
            hash.word(number.to_bits());
        }
    }
}

/// A place on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub height: f32,
    /// Away from the ground.
    pub normal: Vec3,
    /// How much of the colors `path`, `shore`, `cliff` and `peak` was painted there, from 0 to 1.
    pub paint: [f32; 4],
}

impl Spot {
    /// 0 is level, 90 is a wall.
    pub fn slope(&self) -> f32 {
        real::acosf(self.normal.y).to_degrees()
    }
}

/// Heights of a grid whose middle is at 0. Between four corners lie two triangles, which meet along the line from
/// the south-west corner to the north-east one, as in the physics.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// Cells along x and z.
    pub columns: u32,
    pub rows: u32,
    pub size: Vec2,
    /// Row after row from north to south, each from west to east.
    pub heights: Vec<f32>,
    /// For each corner how much of `path`, `shore`, `cliff` and `peak` was painted there.
    pub paint: Vec<[u8; 4]>,
    pub low: f32,
    pub high: f32,
}

/// How many cells a side gets.
fn cells(size: f32, cell: f32) -> u32 {
    let wanted = (f64::from(size) / f64::from(cell.max(0.01)) / f64::from(PIECE)).ceil();
    (wanted.clamp(1., f64::from(MOST / PIECE)) as u32) * PIECE
}

/// Why this land cannot be as it is written, or what is different.
pub fn problem(land: &Terrain) -> Option<Fault> {
    let sides = [land.size.x, land.size.y];
    if sides.iter().any(|side| !side.is_finite() || *side < 1. || *side > 20_000.) {
        let fault = Fault::new(format!("a terrain of {} x {} metres is not possible", land.size.x, land.size.y));
        return Some(fault.fix("give `size` two numbers from 1 to 20000"));
    }
    let most = sides[0].max(sides[1]) / land.cell.max(0.01);
    if most > MOST as f32 {
        let least = sides[0].max(sides[1]) / MOST as f32;
        let fault =
            Fault::new(format!("a terrain has at most {MOST} cells along a side, and this one asks for {most:.0}"));
        return Some(
            fault.fix(format!("its cells are now {least:.2} m wide; write `cell = {least:.2}` or a smaller size")),
        );
    }
    None
}

impl Field {
    /// The land without stamps.
    pub fn new(land: &Terrain, picture: Option<&Picture>) -> Result<Self> {
        let sane = land.size.x.is_finite() && land.size.y.is_finite();
        let size = if sane { land.size } else { Vec2::splat(32.) };
        let size = Vec2::new(size.x.clamp(1., 20_000.), size.y.clamp(1., 20_000.));
        let (columns, rows) = (cells(size.x, land.cell), cells(size.y, land.cell));
        let mut field = Self {
            columns,
            rows,
            size,
            heights: Vec::new(),
            paint: vec![[0; 4]; ((columns + 1) * (rows + 1)) as usize],
            low: 0.,
            high: 0.,
        };
        let form = Form::new(land, picture);
        let lines: Vec<u32> = (0..=rows).collect();
        let share = |i: u32, n: u32| f64::from(i) / f64::from(n) * 2. - 1.;
        let made = jobs::map(&lines, |row| {
            let v = share(*row, rows);
            let line = (0..=columns).map(|column| {
                let u = share(column, columns);
                form.at(u * f64::from(size.x) / 2., v * f64::from(size.y) / 2., [u, v])
            });
            line.collect::<Vec<f64>>()
        });
        let mut all: Vec<f64> = made.into_iter().flatten().collect();
        let (low, high) = all.iter().fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(*v), high.max(*v)));
        let tall = f64::from(land.height);
        for v in &mut all {
            *v = match land.kind {
                _ if !form.stretched() => *v * tall,
                // The sea is not as deep as the land is high.
                Landform::Islands => *v / high.max(1e-6) * tall,
                _ => (*v - low) / (high - low).max(1e-9) * tall,
            };
        }
        field.border(land, &mut all);
        field.heights = all.into_iter().map(|v| v as f32).collect();
        if let Some(wrong) = field.heights.iter().position(|v| !v.is_finite() || v.abs() > 1e5) {
            return Err(Fault::new(format!("the height of corner {wrong} of a terrain is {}", field.heights[wrong]))
                .fix("look at `height` and `rim`, or at the numbers of its picture"));
        }
        field.measure();
        Ok(field)
    }

    /// Nothing but level ground.
    pub(crate) fn empty() -> Self {
        let n = PIECE as usize + 1;
        let (heights, paint) = (vec![0.; n * n], vec![[0; 4]; n * n]);
        Self { columns: PIECE, rows: PIECE, size: Vec2::splat(32.), heights, paint, low: 0., high: 0. }
    }

    /// The level middle and the edge.
    fn border(&self, land: &Terrain, all: &mut [f64]) {
        let (flat, rim) = (f64::from(land.flat), f64::from(land.rim));
        if flat <= 0. && rim == 0. {
            return;
        }
        let half = [f64::from(self.size.x) / 2., f64::from(self.size.y) / 2.];
        let short = half[0].min(half[1]);
        let mut middle = (0., 0.);
        for (place, v) in all.iter().enumerate() {
            let [x, z] = self.corner(place);
            if x * x + z * z <= flat * flat {
                middle = (middle.0 + v, middle.1 + 1.);
            }
        }
        let level = middle.0 / f64::max(middle.1, 1.);
        for (place, v) in all.iter_mut().enumerate() {
            let [x, z] = self.corner(place);
            if flat > 0. {
                *v = mix(level, *v, step(flat, flat * 1.7 + 6., (x * x + z * z).sqrt()));
            }
            if rim != 0. {
                let inside = (half[0] - x.abs()).min(half[1] - z.abs()) / short;
                let sway = 0.12 * layers(land.seed + 501, [x / short * 3., z / short * 3.], 3, 0.5);
                *v += rim * (1. - step(0., 0.42, inside + sway)) * (1. + sway * 2.);
            }
        }
    }

    /// Where a corner lies, from the middle.
    fn corner(&self, place: usize) -> [f64; 2] {
        let wide = self.columns as usize + 1;
        let along = |i: usize, n: u32, size: f32| (i as f64 / f64::from(n) - 0.5) * f64::from(size);
        [along(place % wide, self.columns, self.size.x), along(place / wide, self.rows, self.size.y)]
    }
    /// Metres between two corners.
    pub fn cell(&self) -> [f64; 2] {
        [f64::from(self.size.x) / f64::from(self.columns), f64::from(self.size.y) / f64::from(self.rows)]
    }
    fn measure(&mut self) {
        let start = (f32::MAX, f32::MIN);
        (self.low, self.high) = self.heights.iter().fold(start, |(low, high), v| (low.min(*v), high.max(*v)));
    }

    /// The cell with a place, and where in it that is. `None` beside the land.
    fn cell_at(&self, x: f64, z: f64) -> Option<([usize; 2], [f64; 2])> {
        let u = (x / f64::from(self.size.x) + 0.5) * f64::from(self.columns);
        let v = (z / f64::from(self.size.y) + 0.5) * f64::from(self.rows);
        if !(u >= 0. && v >= 0. && u <= f64::from(self.columns) && v <= f64::from(self.rows)) {
            return None;
        }
        let (i, j) = (u.floor().min(f64::from(self.columns) - 1.), v.floor().min(f64::from(self.rows) - 1.));
        Some(([i as usize, j as usize], [u - i, v - j]))
    }
    fn four(&self, [i, j]: [usize; 2]) -> [f64; 4] {
        let first = j * (self.columns as usize + 1) + i;
        let below = first + self.columns as usize + 1;
        [first, first + 1, below, below + 1].map(|place| f64::from(self.heights[place]))
    }

    /// At metres from the middle. `None` beside the land.
    pub fn height(&self, x: f64, z: f64) -> Option<f64> {
        let (cell, [u, v]) = self.cell_at(x, z)?;
        let [a, b, c, d] = self.four(cell);
        Some(if u + v <= 1. { a + (b - a) * u + (c - a) * v } else { d + (c - d) * (1. - u) + (b - d) * (1. - v) })
    }
    pub fn spot(&self, x: f64, z: f64) -> Option<Spot> {
        let (cell, [u, v]) = self.cell_at(x, z)?;
        let ([a, b, c, d], [wide, long]) = (self.four(cell), self.cell());
        let first = u + v <= 1.;
        let height = if first { a + (b - a) * u + (c - a) * v } else { d + (c - d) * (1. - u) + (b - d) * (1. - v) };
        let (along, down) = if first { (b - a, c - a) } else { (d - c, d - b) };
        let (x, z) = (-along / wide, -down / long);
        let length = (x * x + z * z + 1.).sqrt();
        let normal = Vec3::new((x / length) as f32, (1. / length) as f32, (z / length) as f32);
        let near = cell[1] * (self.columns as usize + 1) + cell[0];
        let below = near + self.columns as usize + 1;
        let of = |place: usize, layer: usize| f64::from(self.paint[place][layer]) / 255.;
        let paint = std::array::from_fn(|layer| {
            let top = mix(of(near, layer), of(near + 1, layer), u);
            mix(top, mix(of(below, layer), of(below + 1, layer), u), v) as f32
        });
        Some(Spot { height: height as f32, normal, paint })
    }

    /// Change the land. The order counts.
    pub fn stamp(&mut self, stamps: &[Placed]) {
        for one in stamps {
            self.press(one);
        }
        if !stamps.is_empty() {
            self.measure();
        }
    }

    /// Visit the corners within some metres of a box, with their places.
    fn near(&self, [low, high]: [[f64; 2]; 2], mut visit: impl FnMut(usize, [f64; 2])) {
        let range = |low: f64, high: f64, size: f32, n: u32| {
            let at = |v: f64| (v / f64::from(size) + 0.5) * f64::from(n);
            let first = at(low).ceil().clamp(0., f64::from(n) + 1.) as usize;
            let last = at(high).floor().clamp(-1., f64::from(n));
            first..(last + 1.) as usize
        };
        for j in range(low[1], high[1], self.size.y, self.rows) {
            for i in range(low[0], high[0], self.size.x, self.columns) {
                let place = j * (self.columns as usize + 1) + i;
                visit(place, self.corner(place));
            }
        }
    }
    fn around(&self, [x, z]: [f64; 2], radius: f64, visit: impl FnMut(usize, [f64; 2])) {
        self.near([[x - radius, z - radius], [x + radius, z + radius]], visit);
    }
    /// The height at a place, or of the nearest one on the land.
    fn nearest(&self, [x, z]: [f64; 2]) -> f64 {
        let (x_half, z_half) = (f64::from(self.size.x) / 2., f64::from(self.size.y) / 2.);
        self.height(x.clamp(-x_half, x_half), z.clamp(-z_half, z_half)).unwrap_or(0.)
    }

    fn press(&mut self, one: &Placed) {
        match &one.stamp {
            Stamp::Raise { at, radius, height } => {
                let (at, radius) = (one.place(*at), f64::from(*radius));
                let mut news = Vec::new();
                self.around(at, radius, |place, p| {
                    let share = 1. - step(0., radius, distance(at, p));
                    news.push((place, share * f64::from(*height)));
                });
                for (place, more) in news {
                    self.heights[place] = (f64::from(self.heights[place]) + more) as f32;
                }
            }
            Stamp::Dig { at, radius, depth, soft, level } => {
                let (at, radius, soft) = (one.place(*at), f64::from(*radius), f64::from(*soft));
                let edge = || {
                    let mut low = f64::MAX;
                    self.around(at, radius + soft, |place, p| {
                        if distance(at, p) >= radius + soft * 0.5 {
                            low = low.min(self.heights[place].into());
                        }
                    });
                    if low == f64::MAX { self.nearest(at) } else { low }
                };
                let level_at = level.map_or_else(edge, |level| one.height + f64::from(level));
                let bed = level_at - f64::from(*depth);
                // A hill beside it slides down to the shore, no steeper than the shore itself.
                let steep = (f64::from(*depth) / soft.max(0.1)).max(0.5);
                let slide = (self.heights.iter().fold(f32::MIN, |high, v| high.max(*v)) as f64 - level_at).max(0.);
                let mut news = Vec::new();
                self.around(at, radius + 2.4 * soft + slide / steep, |place, p| {
                    // No lake is a circle.
                    let wide = (radius * 1.8).max(1.);
                    let sway = 0.6 * soft.min(radius) * layers(4243, p.map(|v| v / wide), 2, 0.4);
                    let away = distance(at, p) + sway;
                    let old = f64::from(self.heights[place]);
                    let most = level_at + 0.35 + (away - radius - soft).max(0.) * steep;
                    // Where both meet it goes over softly.
                    let near = (0.5 + (old - most) / (2. * soft.max(0.1))).clamp(0., 1.);
                    let slid = mix(old, most, near) - 0.5 * soft * near * (1. - near);
                    // With a level of its own it gets a bank where the land lies lower.
                    let bank = if level.is_some() { slid.max(level_at + 0.35) } else { slid.max(level_at.min(old)) };
                    let inside = mix(bed.min(old), bank, step(radius, radius + soft, away));
                    let outside = if old > level_at { slid.max(level_at.min(old)) } else { old };
                    let new = mix(inside, outside, step(radius + soft, radius + 2. * soft, away));
                    let wet = 1. - step(radius + soft * 0.7, radius + soft * 1.15, away);
                    news.push((place, new, wet));
                });
                for (place, new, wet) in news {
                    self.heights[place] = new as f32;
                    self.color(place, Paint::Shore, wet);
                }
            }
            Stamp::Flatten { at, radius, size, height, soft } => {
                let (soft, within) = (f64::from(*soft), [f64::from(at.x), f64::from(at.y)]);
                let half = size.map(|size| [f64::from(size.x) / 2., f64::from(size.y) / 2.]);
                let reach = half.map_or(f64::from(*radius), |[x, z]| real::hypot(x, z)) + soft;
                let away = |p: [f64; 2]| {
                    let [x, z] = one.within(p);
                    let (x, z) = ((x - within[0]).abs(), (z - within[1]).abs());
                    match half {
                        Some([wide, long]) => {
                            let (x, z) = ((x - wide).max(0.), (z - long).max(0.));
                            (x * x + z * z).sqrt()
                        }
                        None => ((x * x + z * z).sqrt() - f64::from(*radius)).max(0.),
                    }
                };
                let at = one.place(*at);
                let mean = || {
                    let mut sum = (0., 0.);
                    self.around(at, reach, |place, p| {
                        if away(p) <= 0. {
                            sum = (sum.0 + f64::from(self.heights[place]), sum.1 + 1.);
                        }
                    });
                    if sum.1 > 0. { sum.0 / sum.1 } else { self.nearest(at) }
                };
                let level = height.map_or_else(mean, |height| one.height + f64::from(height));
                let mut news = Vec::new();
                self.around(at, reach, |place, p| {
                    news.push((place, mix(level, self.heights[place].into(), step(0., soft, away(p)))));
                });
                for (place, new) in news {
                    self.heights[place] = new as f32;
                }
            }
            Stamp::Path { points, width, soft, depth, paint } => {
                let points: Vec<[f64; 2]> = points.iter().map(|point| one.place(*point)).collect();
                self.road(&points, f64::from(*width) / 2., f64::from(*soft), f64::from(*depth), *paint);
            }
            Stamp::Paint { at, radius, paint, soft } => {
                let (at, radius, soft) = (one.place(*at), f64::from(*radius), f64::from(*soft));
                let mut news = Vec::new();
                self.around(at, radius + soft, |place, p| {
                    news.push((place, 1. - step(radius, radius + soft, distance(at, p))));
                });
                news.into_iter().for_each(|(place, share)| self.color(place, *paint, share));
            }
        }
    }

    fn color(&mut self, place: usize, paint: Paint, share: f64) {
        let own = paint.index();
        for (layer, old) in self.paint[place].iter_mut().enumerate() {
            let was = f64::from(*old) / 255.;
            let new = if layer == own { was.max(share) } else { was * (1. - share) };
            *old = (new * 255.).round() as u8;
        }
    }

    fn road(&mut self, points: &[[f64; 2]], half: f64, soft: f64, depth: f64, paint: Paint) {
        let [wide, long] = self.cell();
        let short = wide.min(long) * 0.5;
        let line = curve(points, short.max(0.25));
        if line.is_empty() {
            return;
        }
        // The road goes up and down with the land, but not over each bump.
        let mut heights: Vec<f64> = line.iter().map(|p| self.nearest(*p)).collect();
        let reach = ((half * 2. + soft * 2. + 4.) / short.max(0.25)).ceil() as usize;
        for _ in 0..3 {
            heights = smoothed(&heights, reach);
        }
        let all = half + soft + 1.;
        let mut best: std::collections::BTreeMap<usize, (f64, f64)> = std::collections::BTreeMap::new();
        for i in 0..line.len().max(2) - 1 {
            let (a, b) = (line[i], line[(i + 1).min(line.len() - 1)]);
            let (from, to) = (heights[i], heights[(i + 1).min(line.len() - 1)]);
            let low = [a[0].min(b[0]) - all, a[1].min(b[1]) - all];
            let high = [a[0].max(b[0]) + all, a[1].max(b[1]) + all];
            self.near([low, high], |place, p| {
                let along = [b[0] - a[0], b[1] - a[1]];
                let length = (along[0] * along[0] + along[1] * along[1]).max(1e-12);
                let t = (((p[0] - a[0]) * along[0] + (p[1] - a[1]) * along[1]) / length).clamp(0., 1.);
                let away = distance([a[0] + along[0] * t, a[1] + along[1] * t], p);
                let one = best.entry(place).or_insert((f64::MAX, 0.));
                if away < one.0 {
                    *one = (away, mix(from, to, t));
                }
            });
        }
        for (place, (away, height)) in best {
            let p = self.corner(place);
            let old = f64::from(self.heights[place]);
            self.heights[place] = mix(height - depth, old, step(half, half + soft.max(1e-3), away)) as f32;
            // Its edge is a little ragged, as if worn by feet.
            let sway = 0.35 * half.min(1.5) * layers(977, p.map(|v| v / 3.), 2, 0.5);
            self.color(place, paint, 1. - step(half * 0.75 - 0.3, half + 0.55, away + sway));
        }
    }
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (x, z) = (a[0] - b[0], a[1] - b[1]);
    (x * x + z * z).sqrt()
}

/// The mean of the neighbours up to `reach` away. The ends stay where they are.
fn smoothed(values: &[f64], reach: usize) -> Vec<f64> {
    let mut sums = vec![0.];
    for v in values {
        sums.push(sums[sums.len() - 1] + v);
    }
    let mean = |i: usize| {
        let reach = reach.min(i).min(values.len() - 1 - i);
        (sums[i + reach + 1] - sums[i - reach]) / (2 * reach + 1) as f64
    };
    (0..values.len()).map(mean).collect()
}

/// A smooth line through all points, with a point every `every` metres.
fn curve(points: &[[f64; 2]], every: f64) -> Vec<[f64; 2]> {
    let Some(first) = points.first() else { return Vec::new() };
    let mut line = vec![*first];
    for i in 0..points.len().saturating_sub(1) {
        let at = |k: isize| points[(i as isize + k).clamp(0, points.len() as isize - 1) as usize];
        let (a, b, c, d) = (at(-1), at(0), at(1), at(2));
        let steps = (distance(b, c) / every).ceil().clamp(1., 100_000.) as usize;
        for k in 1..=steps {
            let t = k as f64 / steps as f64;
            line.push(std::array::from_fn(|n| {
                let (a, b, c, d) = (a[n], b[n], c[n], d[n]);
                b + 0.5 * t * (c - a + t * (2. * a - 5. * b + 4. * c - d + t * (3. * (b - c) + d - a)))
            }));
        }
    }
    line
}
