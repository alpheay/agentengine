//! Trees, bushes and rocks made in code: large soft shapes with few corners, darker below and lighter above.
use crate::noise::{layers, mix, step, unit};
use agentengine_core::math::real;
use agentengine_core::{Color, Vec3};
use agentengine_reflect::Reflect;
use std::collections::BTreeMap;

/// What a [`Scatter`](crate::Scatter) can place without a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
pub enum Plant {
    /// With a round crown.
    #[default]
    Tree,
    /// Pointed, with needles.
    Pine,
    /// White bark and a narrow crown.
    Birch,
    /// For a warm shore.
    Palm,
    /// Without leaves.
    DeadTree,
    Bush,
    Cactus,
    Rock,
}

/// Every shape comes in this many forms, so that a forest is not one tree again and again.
pub const FORMS: u32 = 4;

/// Colors of bark, of what lies in the shade and of what the light reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub bark: Color,
    pub shade: Color,
    pub tops: Color,
}

impl Plant {
    pub fn palette(self) -> Palette {
        let [bark, shade, tops] = match self {
            Self::Tree => [0x86684e, 0x3a6f3a, 0x8fb95a],
            Self::Pine => [0x7d6049, 0x2a5a46, 0x68a067],
            Self::Birch => [0xd9d3c4, 0x5a8a34, 0xb4cc58],
            Self::Palm => [0x9a7350, 0x3a7a3a, 0x9cc455],
            Self::DeadTree => [0x7d5c48, 0x7d5c48, 0xa38a72],
            Self::Bush => [0x7a5f48, 0x3a6d3a, 0x8fb65c],
            Self::Cactus => [0x3f7a4a, 0x2f6a45, 0x79ab62],
            Self::Rock => [0x7c7f86, 0x6d7078, 0xa4a6a8],
        }
        .map(Color::hex_rgb);
        Palette { bark, shade, tops }
    }
    /// Whether it stops bodies and walkers unless told otherwise.
    pub fn is_solid(self) -> bool {
        self != Self::Bush
    }
    /// How high it is at size 1, in metres.
    pub fn height(self) -> f32 {
        match self {
            Self::Tree => 6.,
            Self::Pine => 8.5,
            Self::Birch | Self::Palm => 7.,
            Self::DeadTree => 4.5,
            Self::Bush => 1.1,
            Self::Cactus => 3.,
            Self::Rock => 1.4,
        }
    }
}

trait Hex {
    fn hex_rgb(hex: u32) -> Self;
}
impl Hex for Color {
    fn hex_rgb(hex: u32) -> Self {
        Self::hex(hex << 8 | 0xff)
    }
}

/// Triangles with colors, and coarser triangles of the same kind for the distance. Seen from outside, their corners
/// go against the clock.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    pub points: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// The alpha is how much of the wind it feels: 0 is stiff.
    pub colors: Vec<Color>,
    /// From fine to coarse.
    pub levels: Vec<Vec<u32>>,
    /// How far the triangles of each level are from the first, in metres.
    pub errors: Vec<f32>,
}

/// What a body runs into.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Block {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

struct Maker {
    form: Form,
    palette: Palette,
    seed: u32,
    /// Height and radius of the whole crown, for its light and its wind.
    crown: (Vec3, f32),
    tall: f32,
}

fn sin_cos(turns: f64) -> (f32, f32) {
    let angle = turns * std::f64::consts::TAU;
    (real::sin(angle) as f32, real::cos(angle) as f32)
}
fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x as f32, y as f32, z as f32)
}

/// A ball of triangles. Each division makes four of one.
fn ball(divisions: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    const T: f32 = 1.618_034;
    let mut points: Vec<Vec3> = [
        [-1., T, 0.],
        [1., T, 0.],
        [-1., -T, 0.],
        [1., -T, 0.],
        [0., -1., T],
        [0., 1., T],
        [0., -1., -T],
        [0., 1., -T],
        [T, 0., -1.],
        [T, 0., 1.],
        [-T, 0., -1.],
        [-T, 0., 1.],
    ]
    .map(|[x, y, z]| Vec3::new(x, y, z).normalized())
    .into();
    let mut triangles: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..divisions {
        let mut middles: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        let mut next = Vec::with_capacity(triangles.len() * 4);
        for [a, b, c] in triangles {
            let mut middle = |a: u32, b: u32| {
                *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    points.push((points[a as usize] + points[b as usize]).normalized());
                    points.len() as u32 - 1
                })
            };
            let (ab, bc, ca) = (middle(a, b), middle(b, c), middle(c, a));
            next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        triangles = next;
    }
    (points, triangles)
}

impl Maker {
    fn new(palette: Palette, seed: u32, tall: f32) -> Self {
        let form = Form { levels: vec![Vec::new(); 3], errors: vec![0., 0.12, 0.35], ..Form::default() };
        Self { form, palette, seed, crown: (Vec3::ZERO, 1.), tall }
    }
    fn chance(&self, which: u32) -> f64 {
        unit(self.seed, 7, 3, which)
    }
    fn between(&self, which: u32, low: f64, high: f64) -> f64 {
        mix(low, high, self.chance(which))
    }

    fn corner(&mut self, at: Vec3, normal: Vec3, color: Color, sway: f32) {
        self.form.points.push(at);
        self.form.normals.push(normal);
        self.form.colors.push(color.with_alpha(sway.into()));
    }
    /// From the shade at 0 to the tops at 1.
    fn leaf(&self, light: f64) -> Color {
        self.palette.shade.lerp(self.palette.tops, light.clamp(0., 1.))
    }

    /// A part of a crown: a ball that was squeezed, with dents.
    fn blob(&mut self, middle: Vec3, radius: Vec3, finest: u32, dents: f64) {
        let (center, wide) = self.crown;
        for level in 0..3u32 {
            let (points, triangles) = ball(finest.saturating_sub(level));
            let first = self.form.points.len() as u32;
            for d in &points {
                let p = *d * 1.7;
                let dent = layers(
                    self.seed + 91,
                    [f64::from(p.x) + f64::from(middle.x) + 5., f64::from(p.y + p.z * 1.3)],
                    2,
                    0.5,
                );
                // Its lower side is flatter.
                let low = if d.y < 0. { 0.78 } else { 1. };
                let at = middle + Vec3::new(d.x * radius.x, d.y * radius.y * low, d.z * radius.z) * (1. + dents * dent);
                let own = Vec3::new(d.x / radius.x, d.y / radius.y, d.z / radius.z).normalized();
                let all = (at - center).normalized();
                let normal = (own * 0.65 + all * 0.35).normalized();
                let up = f64::from((at.y - center.y) / wide.max(0.01)) * 0.5 + 0.5;
                let light = 0.62 * step(0., 1., up) + 0.38 * step(-0.7, 0.9, f64::from(own.y));
                let sway = (at.y / self.tall.max(0.1)).clamp(0., 1.);
                let color = self.leaf(light);
                self.corner(at, normal, color, 0.4 + 0.6 * sway);
            }
            self.form.levels[level as usize].extend(triangles.iter().flatten().map(|i| i + first));
        }
    }

    /// A trunk or a branch through these points, each with its radius.
    fn tube(&mut self, line: &[(Vec3, f64)], sides: u32, sway: [f32; 2], color: [Color; 2]) {
        for level in 0..3u32 {
            let sides = (sides >> level).max(3);
            let first = self.form.points.len() as u32;
            for (i, (at, radius)) in line.iter().enumerate() {
                let before = line[i.saturating_sub(1)].0;
                let after = line[(i + 1).min(line.len() - 1)].0;
                let along = (after - before).normalized();
                let side = along.cross(if along.y.abs() > 0.9 { Vec3::RIGHT } else { Vec3::UP }).normalized();
                let other = side.cross(along);
                let t = i as f64 / (line.len() - 1) as f64;
                for k in 0..sides {
                    let (sin, cos) = sin_cos(f64::from(k) / f64::from(sides));
                    let out = side * f64::from(cos) + other * f64::from(sin);
                    let sway = sway[0] + (sway[1] - sway[0]) * t as f32;
                    self.corner(*at + out * *radius, out, color[0].lerp(color[1], t), sway);
                }
            }
            for i in 0..line.len() as u32 - 1 {
                for k in 0..sides {
                    let (a, b) = (first + i * sides + k, first + i * sides + (k + 1) % sides);
                    let (c, d) = (a + sides, b + sides);
                    self.form.levels[level as usize].extend([a, c, b, b, c, d]);
                }
            }
        }
    }

    /// A skirt of needles or leaves around the trunk, pointed at its top.
    fn skirt(&mut self, low: f64, high: f64, radius: f64, sides: u32, turn: f64) {
        for level in 0..3u32 {
            let sides = (sides >> level).max(4);
            let first = self.form.points.len() as u32;
            let (bottom, tip) = (self.leaf(0.), self.leaf(0.95));
            let rise = (radius / (high - low)) as f32;
            for k in 0..sides {
                let (sin, cos) = sin_cos((f64::from(k) + turn) / f64::from(sides));
                let share = 0.93 + 0.14 * unit(self.seed, k as i32, (low * 10.) as i32, 5);
                let out = Vec3::new(sin, 0., cos);
                let normal = (out + Vec3::UP * f64::from(rise)).normalized();
                let sway = (low / f64::from(self.tall)) as f32;
                let rim = out * (radius * share);
                // The rim is a little round, so that light runs along it.
                self.corner(rim * 0.9 + Vec3::UP * (low - 0.04 * radius), -Vec3::UP, bottom.darkened(0.25), sway);
                self.corner(
                    rim + Vec3::UP * (low + 0.1 * radius),
                    (normal - Vec3::UP * 0.35).normalized(),
                    bottom,
                    sway,
                );
                self.corner(rim * 0.55 + Vec3::UP * mix(low, high, 0.42), normal, self.leaf(0.55), sway + 0.1);
                self.corner(rim * 0.05 + Vec3::UP * high, normal, tip, sway + 0.25);
            }
            let middle = self.form.points.len() as u32;
            self.corner(Vec3::UP * (low + 0.12 * radius), -Vec3::UP, bottom.darkened(0.4), 0.2);
            let list = &mut self.form.levels[level as usize];
            for k in 0..sides {
                let (a, b) = (first + k * 4, first + (k + 1) % sides * 4);
                list.extend([middle, b, a]);
                for ring in 0..3 {
                    list.extend([a + ring, b + ring, b + ring + 1, a + ring, b + ring + 1, a + ring + 1]);
                }
            }
        }
    }

    /// A leaf of a palm, hanging over.
    fn frond(&mut self, root: Vec3, turn: f64, length: f64, rise: f64) {
        let (sin, cos) = sin_cos(turn);
        let (out, side) = (Vec3::new(sin, 0., cos), Vec3::new(cos, 0., -sin));
        for level in 0..3u32 {
            let parts = [6u32, 4, 2][level as usize];
            let first = self.form.points.len() as u32;
            for i in 0..=parts {
                let t = f64::from(i) / f64::from(parts);
                let at = root + out * (length * t) + Vec3::UP * (rise * t - 1.25 * length * t * t * 0.62);
                let wide = 0.36 * (1. - t).max(0.03) * step(-0.15, 0.25, t) * length * 0.55;
                let color = self.leaf(0.15 + 0.85 * t);
                let normal = (Vec3::UP + out * t).normalized();
                self.corner(
                    at - side * wide - Vec3::UP * (wide * 0.45),
                    (normal - side * 0.6).normalized(),
                    color,
                    0.8,
                );
                self.corner(at, normal, color.darkened(0.12), 0.8);
                self.corner(
                    at + side * wide - Vec3::UP * (wide * 0.45),
                    (normal + side * 0.6).normalized(),
                    color,
                    0.8,
                );
            }
            let list = &mut self.form.levels[level as usize];
            for i in 0..parts {
                let (a, b) = (first + i * 3, first + i * 3 + 3);
                // From above, and from below too.
                for [p, q, r] in [[a, b, b + 1], [a, b + 1, a + 1], [a + 1, b + 1, b + 2], [a + 1, b + 2, a + 2]] {
                    list.extend([p, q, r, p, r, q]);
                }
            }
        }
    }

    /// A stone: what is left of a block after some flat cuts.
    fn stone(&mut self, size: Vec3, cuts: u32) {
        let mut planes: Vec<(Vec3, f32)> = Vec::new();
        for i in 0..cuts {
            // Spread evenly over the ball, and then moved a little.
            let share = (f64::from(i) + 0.5) / f64::from(cuts);
            let y = 1. - 2. * share + 0.25 * (unit(self.seed, i as i32, 1, 0) - 0.5);
            let turn = f64::from(i) * 0.381_966 + 0.12 * unit(self.seed, i as i32, 2, 0);
            let ((sin, cos), flat) = (sin_cos(turn), (1. - (y * y).min(1.)).sqrt());
            let away = v(f64::from(sin) * flat, y, f64::from(cos) * flat).normalized();
            planes.push((away, mix(0.74, 1., unit(self.seed, i as i32, 3, 0)) as f32));
        }
        for (nth, (out, far)) in planes.iter().enumerate() {
            let side = out.cross(if out.y.abs() > 0.9 { Vec3::RIGHT } else { Vec3::UP }).normalized();
            let other = out.cross(side);
            let start = *out * f64::from(*far);
            let mut face: Vec<Vec3> =
                [(-4., -4.), (4., -4.), (4., 4.), (-4., 4.)].map(|(a, b)| start + side * a + other * b).into();
            for (cut, limit) in planes.iter().enumerate().filter(|(i, _)| *i != nth).map(|(_, plane)| plane) {
                let mut left = Vec::with_capacity(face.len() + 1);
                for i in 0..face.len() {
                    let (a, b) = (face[i], face[(i + 1) % face.len()]);
                    let (da, db) = (cut.dot(a) - f64::from(*limit), cut.dot(b) - f64::from(*limit));
                    if da <= 0. {
                        left.push(a);
                    }
                    if (da < 0. && db > 0.) || (da > 0. && db < 0.) {
                        left.push(a + (b - a) * (da / (da - db)));
                    }
                }
                face = left;
            }
            if face.len() < 3 {
                continue;
            }
            let normal = Vec3::new(out.x / size.x, out.y / size.y, out.z / size.z).normalized();
            let first = self.form.points.len() as u32;
            let shade = unit(self.seed, nth as i32, 4, 0) * 0.16;
            for at in &face {
                let light = 0.55 * step(-0.6, 0.9, f64::from(normal.y)) + 0.3 * f64::from(at.y * 0.5 + 0.5) + shade;
                let at = Vec3::new(at.x * size.x, at.y * size.y, at.z * size.z);
                let color = self.leaf(light);
                self.corner(at, normal, color, 0.);
            }
            for i in 1..face.len() as u32 - 1 {
                self.form.levels[0].extend([first, first + i, first + i + 1]);
            }
        }
    }
}

/// The same numbers always give the same shape. `form` counts to [`FORMS`].
pub fn form(plant: Plant, form: u32, palette: Palette) -> Form {
    let seed = 6007 * (plant as u32 + 1) + form % FORMS * 37;
    let tall = plant.height();
    let mut make = Maker::new(palette, seed, tall);
    let bark = [palette.bark.darkened(0.22), palette.bark.lightened(0.05)];
    match plant {
        Plant::Tree => {
            let lean = v(make.between(1, -0.35, 0.35), 0., make.between(2, -0.35, 0.35));
            let top = Vec3::UP * 3. + lean;
            make.tube(
                &[(Vec3::UP * -0.4, 0.42), (Vec3::UP * 0.25, 0.27), (Vec3::UP * 1.3 + lean * 0.3, 0.19), (top, 0.13)],
                8,
                [0., 0.4],
                bark,
            );
            make.crown = (Vec3::UP * 4.1 + lean, 2.1);
            let wide = make.between(3, 1.55, 1.85);
            make.blob(Vec3::UP * 4.2 + lean, v(wide, wide * 0.92, wide), 2, 0.12);
            let parts = 2 + form % 2;
            for i in 0..parts {
                let turn = (f64::from(i) + 0.5 * make.chance(10 + i)) / f64::from(parts) + make.chance(4);
                let ((sin, cos), size) = (sin_cos(turn), make.between(20 + i, 0.75, 1.15));
                let away = make.between(30 + i, 1.1, 1.5) as f32;
                let up = make.between(40 + i, 3., 3.9);
                let at = Vec3::new(sin * away, 0., cos * away) + Vec3::UP * up + lean;
                make.tube(&[(top * 0.72, 0.1), (at, 0.05)], 5, [0.25, 0.5], bark);
                make.blob(at, v(size, size * 0.85, size), 2, 0.12);
            }
        }
        Plant::Birch => {
            let lean = v(make.between(1, -0.3, 0.3), 0., make.between(2, -0.3, 0.3));
            make.tube(
                &[
                    (Vec3::UP * -0.4, 0.2),
                    (Vec3::UP * 1.5 + lean * 0.2, 0.14),
                    (Vec3::UP * 3.4 + lean * 0.7, 0.1),
                    (Vec3::UP * 5.4 + lean, 0.05),
                ],
                7,
                [0., 0.7],
                [palette.bark.darkened(0.3), palette.bark],
            );
            make.crown = (Vec3::UP * 4.7 + lean, 2.1);
            for (i, (up, size)) in [(3.6, 1.05), (4.8, 1.2), (5.9, 0.85)].into_iter().enumerate() {
                let i = i as u32;
                let away = v(make.between(5 + i, -0.3, 0.3), 0., make.between(9 + i, -0.3, 0.3));
                make.blob(Vec3::UP * up + lean + away, v(size, size * 0.95, size), 2, 0.14);
            }
        }
        Plant::Pine => {
            make.tube(&[(Vec3::UP * -0.4, 0.3), (Vec3::UP * 0.3, 0.2), (Vec3::UP * 6.5, 0.06)], 7, [0., 0.6], bark);
            let layers = 4 + form % 2;
            let wide = make.between(1, 1.65, 2.05);
            let low = make.between(2, 1.3, 2.);
            for i in 0..layers {
                let t = f64::from(i) / f64::from(layers);
                let from = mix(low, 7.2, t);
                let to = (from + mix(3.2, 1.7, t)).min(8.5);
                make.skirt(from, to, wide * (1. - 0.78 * t), 10, f64::from(i) * 0.37 + make.chance(8));
            }
        }
        Plant::Palm => {
            let (sin, cos) = sin_cos(make.chance(1));
            let lean = Vec3::new(sin, 0., cos) * make.between(2, 0.5, 1.6);
            let line: Vec<(Vec3, f64)> = (0..7)
                .map(|i| {
                    let t = f64::from(i) / 6.;
                    (Vec3::UP * (-0.4 + 6.2 * t) + lean * (t * t), mix(0.24, 0.13, t))
                })
                .collect();
            make.tube(&line, 7, [0., 0.6], bark);
            let top = line[line.len() - 1].0;
            for i in 0..9u32 {
                let turn = (f64::from(i) + 0.6 * make.chance(20 + i)) / 9.;
                make.frond(top, turn, make.between(40 + i, 2.2, 2.9), make.between(60 + i, 0.9, 2.));
            }
        }
        Plant::DeadTree => {
            let lean = v(make.between(1, -0.5, 0.5), 0., make.between(2, -0.5, 0.5));
            let bark = [palette.shade.darkened(0.2), palette.tops];
            let line = [
                (Vec3::UP * -0.4, 0.42),
                (Vec3::UP * 0.4, 0.25),
                (Vec3::UP * 1.6 + lean * 0.4, 0.17),
                (Vec3::UP * 3. + lean * 0.6, 0.1),
                (Vec3::UP * 4.5 + lean * 1.4, 0.015),
            ];
            make.tube(&line, 8, [0., 0.4], bark);
            for i in 0..4 + form % 2 {
                let (sin, cos) = sin_cos(f64::from(i) * 0.31 + make.chance(10 + i) * 0.2);
                let out = Vec3::new(sin, 0., cos);
                let up = make.between(20 + i, 1.4, 3.1);
                let from = Vec3::UP * up + lean * (up / 4.5);
                let far = make.between(30 + i, 0.8, 1.6);
                let elbow = from + out * (far * 0.6) + Vec3::UP * (far * 0.25);
                make.tube(
                    &[(from, 0.09), (elbow, 0.055), (elbow + out * (far * 0.3) + Vec3::UP * (far * 0.75), 0.01)],
                    5,
                    [0.2, 0.5],
                    bark,
                );
            }
        }
        Plant::Bush => {
            make.crown = (Vec3::UP * 0.45, 0.8);
            make.blob(Vec3::UP * 0.42, v(0.72, 0.6, 0.72), 2, 0.16);
            for i in 0..2 + form % 3 {
                let (sin, cos) = sin_cos(f64::from(i) * 0.37 + make.chance(4 + i) * 0.2);
                let size = make.between(10 + i, 0.34, 0.52);
                let away = Vec3::new(sin, 0., cos) * make.between(20 + i, 0.5, 0.72);
                make.blob(away + Vec3::UP * (size * 0.6), v(size, size * 0.85, size), 2, 0.16);
            }
        }
        Plant::Cactus => {
            let high = make.between(1, 2.3, 3.);
            let mut arm = |line: &[(Vec3, f64)]| {
                let (at, radius) = line[line.len() - 1];
                let before = line[line.len() - 2].0;
                let along = (at - before).normalized();
                let mut line = line.to_vec();
                line.push((at + along * (radius * 0.7), radius * 0.72));
                line.push((at + along * radius, 0.01));
                make.tube(&line, 9, [0., 0.15], [palette.shade, palette.tops]);
            };
            arm(&[(Vec3::UP * -0.4, 0.3), (Vec3::UP * 0.5, 0.33), (Vec3::UP * (high - 0.3), 0.29)]);
            for i in 0..1 + form % 3 {
                let (sin, cos) = sin_cos(f64::from(i) * 0.47 + unit(seed, 1, 1, i) * 0.2);
                let (out, up) = (Vec3::new(sin, 0., cos), mix(0.7, 1.5, unit(seed, 2, 1, i)));
                let more = mix(0.5, 1.1, unit(seed, 3, 1, i));
                arm(&[
                    (Vec3::UP * up, 0.16),
                    (Vec3::UP * up + out * 0.5, 0.18),
                    (Vec3::UP * (up + 0.22) + out * 0.68, 0.18),
                    (Vec3::UP * (up + more) + out * 0.7, 0.17),
                ]);
            }
        }
        Plant::Rock => {
            let wide = [make.between(1, 0.75, 1.1), make.between(2, 0.55, 0.95), make.between(3, 0.75, 1.1)];
            make.stone(v(wide[0], wide[1], wide[2]), 15);
            // It lies in the ground, not on it.
            make.form.points.iter_mut().for_each(|p| p.y += (wide[1] * 0.45) as f32);
            make.form.levels.truncate(1);
            make.form.errors.truncate(1);
        }
    }
    make.form
}

/// What a body runs into at a model that nobody has described: a prism with eight sides around whatever is lower than a
/// man, so a trunk for a tree and all of a rock.
pub fn wrap(points: &[Vec3]) -> Block {
    let Some(first) = points.first() else { return Block::default() };
    let (low, high) = points.iter().fold((first.y, first.y), |(low, high), p| (low.min(p.y), high.max(p.y)));
    let reach = (high - low).min(1.3).max((high - low) * 0.12) + low + 1e-3;
    let near: Vec<&Vec3> = points.iter().filter(|p| p.y <= reach).collect();
    // The part of a tree that is as wide as its trunk.
    let top = if high - low > 2.6 { mix(low.into(), high.into(), 0.5) as f32 } else { high };
    let mut far = [0f32; 8];
    let way: [(f32, f32); 8] = std::array::from_fn(|k| sin_cos(k as f64 / 8.));
    for (k, (sin, cos)) in way.iter().enumerate() {
        far[k] = near.iter().map(|p| p.x * sin + p.z * cos).fold(f32::MIN, f32::max);
    }
    let mut block = Block::default();
    for y in [low, top] {
        for k in 0..8 {
            // Where two sides meet.
            let ((a, b), (c, d)) = (way[k], way[(k + 1) % 8]);
            let (p, q) = (far[k], far[(k + 1) % 8]);
            let det = a * d - b * c;
            block.points.push(Vec3::new((p * d - b * q) / det, y, (a * q - p * c) / det));
        }
    }
    block.triangles = prism(8);
    block
}

/// The triangles around two rings of corners, the lower one first, with a lid.
fn prism(sides: u32) -> Vec<[u32; 3]> {
    let mut all = Vec::new();
    for k in 0..sides {
        let (a, b) = (k, (k + 1) % sides);
        all.extend([[a, b, b + sides], [a, b + sides, a + sides]]);
    }
    all.extend((1..sides - 1).map(|k| [sides, sides + k, sides + k + 1]));
    all
}

/// What a body runs into: a trunk, or the whole stone. The crown is too soft for that.
pub fn block(plant: Plant, nth: u32) -> Block {
    if plant == Plant::Rock {
        let stone = form(plant, nth, plant.palette());
        let triangles = stone.levels[0].as_chunks::<3>().0.to_vec();
        return Block { points: stone.points, triangles };
    }
    let (radius, high) = match plant {
        Plant::Birch => (0.16, 5.),
        Plant::Palm => (0.24, 3.),
        Plant::Pine => (0.24, 5.),
        Plant::Cactus => (0.42, 2.4),
        Plant::Bush => (0.6, 0.8),
        _ => (0.28, 3.4),
    };
    const SIDES: u32 = 6;
    let mut block = Block::default();
    for y in [-0.3, high] {
        for k in 0..SIDES {
            let (sin, cos) = sin_cos(f64::from(k) / f64::from(SIDES));
            block.points.push(Vec3::new(sin * radius, y, cos * radius));
        }
    }
    block.triangles = prism(SIDES);
    block
}
