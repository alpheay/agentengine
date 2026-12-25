//! Pictures of particles that are made in code, so that no effect needs a file.
use crate::{Play, Sheet};
use agentengine_core::{Fault, Result, jobs};

/// A picture for particles: RGBA with 8 bits, in sRGB, not multiplied by alpha.
#[derive(Clone, Debug)]
pub struct Picture {
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
    /// How it is divided, for effects that do not say it themselves.
    pub sheet: Option<Sheet>,
}
impl Picture {
    pub fn new(size: [u32; 2], rgba: Vec<u8>) -> Result<Self> {
        let [w, h] = size;
        if w == 0 || h == 0 || w.max(h) > 8192 || rgba.len() != w as usize * h as usize * 4 {
            let cause = format!("{} bytes for a picture of {w} x {h}", rgba.len());
            return Err(Fault::new(cause).fix("Give 4 bytes for each pixel, and up to 8192 pixels on a side"));
        }
        Ok(Self { size, rgba, sheet: None })
    }
    pub fn sheet(mut self, sheet: Sheet) -> Self {
        self.sheet = Some(sheet);
        self
    }
    /// Half as large in both ways. Pixels count by their alpha, so that no dark edge appears.
    fn halve(&self) -> Self {
        let [w, h] = self.size.map(|n| (n / 2).max(1));
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let at = |dx: u32, dy: u32| {
                    let (x, y) = ((x * 2 + dx).min(self.size[0] - 1), (y * 2 + dy).min(self.size[1] - 1));
                    let i = ((y * self.size[0] + x) * 4) as usize;
                    [0, 1, 2, 3].map(|c| u32::from(self.rgba[i + c]))
                };
                let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                let alpha: u32 = four.iter().map(|p| p[3]).sum();
                for c in 0..3 {
                    let sum: u32 = four.iter().map(|p| p[c] * (p[3] * 255 + 1)).sum();
                    rgba.push((sum / (alpha * 255 + 4)) as u8);
                }
                rgba.push(((alpha + 2) / 4) as u8);
            }
        }
        Self { size: [w, h], rgba, sheet: None }
    }
    /// The picture and its smaller versions, until a cell of the sheet has 8 pixels.
    pub(crate) fn levels(&self, sheet: &Sheet) -> Vec<Self> {
        let cell = (self.size[0] / sheet.columns.max(1)).min(self.size[1] / sheet.rows.max(1));
        let count = if cell >= 16 { cell.ilog2() - 2 } else { 1 };
        let mut all = vec![self.clone()];
        for _ in 1..count {
            all.push(all[all.len() - 1].halve());
        }
        all
    }
}
/// What decides whether half the pixels are enough for a texture.
pub(crate) struct Detail {
    /// How many pixels a cell needs on the screen, so that at half of them nobody misses anything.
    pub enough: f32,
    /// Nothing is outside of the circle in a cell.
    pub round: bool,
}
impl Detail {
    pub fn of(levels: &[Picture], sheet: &Sheet) -> Self {
        let cells = [sheet.columns, sheet.rows].map(|n| n.max(1));
        let size = |p: &Picture| [0, 1].map(|i| (p.size[i] / cells[i]).max(1));
        let cell = |p: &Picture| size(p).map(|v| v as f32).into_iter().fold(f32::INFINITY, f32::min);
        let fine = levels.windows(2).take_while(|pair| missing(&pair[0], &pair[1]) <= 0.025);
        let enough = fine.last().map_or(levels.first().map_or(0., |p| 2. * cell(p)), |pair| cell(&pair[0]));
        let round = levels.first().is_some_and(|p| {
            let [w, h] = size(p);
            p.rgba.as_chunks::<4>().0.iter().enumerate().all(|(i, texel)| {
                let (x, y) = (i as u32 % p.size[0], i as u32 / p.size[0]);
                let from_middle = |v: u32, size: u32| ((v % size) as f32 + 0.5) / size as f32 * 2. - 1.;
                let (x, y) = (from_middle(x, w), from_middle(y, h));
                texel[3] == 0 || x * x + y * y <= 1.
            })
        });
        Self { enough, round }
    }
}
/// What a picture loses when it is drawn from its half, from 0 to 1.
fn missing(whole: &Picture, half: &Picture) -> f32 {
    let at = |p: &Picture, x: i32, y: i32| -> [f32; 4] {
        let (x, y) = (x.clamp(0, p.size[0] as i32 - 1) as usize, y.clamp(0, p.size[1] as i32 - 1) as usize);
        let i = (y * p.size[0] as usize + x) * 4;
        let [r, g, b, a] = [0, 1, 2, 3].map(|c| f32::from(p.rgba[i + c]) / 255.);
        [r * a, g * a, b * a, a]
    };
    let (mut sum, mut seen) = (0., 1e-6);
    // A part of the pixels tells enough, some of each kind.
    for y in (0..whole.size[1] as i32).step_by(3) {
        for x in (0..whole.size[0] as i32).step_by(3) {
            // The nearest pixel of the half counts three times as much as the next one, in both ways.
            let (i, j) = (x / 2, y / 2);
            let (k, l) = (i + (x % 2) * 2 - 1, j + (y % 2) * 2 - 1);
            let (own, a, b, c, d) = (at(whole, x, y), at(half, i, j), at(half, k, j), at(half, i, l), at(half, k, l));
            if own[3] + a[3] > 0. {
                let apart = |n: usize| own[n] - (a[n] * 9. + (b[n] + c[n]) * 3. + d[n]) / 16.;
                sum += (0..4).map(|n| apart(n) * apart(n)).sum::<f32>() * 0.25;
                seen += 1.;
            }
        }
    }
    (sum / seen).sqrt()
}

fn hash(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.
}
fn smooth(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
fn step(a: f32, b: f32, x: f32) -> f32 {
    smooth(((x - a) / (b - a)).clamp(0., 1.))
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn noise(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let cell = [x, y, z].map(|v| v.floor() as i32);
    let [u, v, w] = [x - x.floor(), y - y.floor(), z - z.floor()].map(smooth);
    let at = |i: i32, j: i32, k: i32| hash(cell[0] + i, cell[1] + j, cell[2] + k, seed);
    let plane = |k| mix(mix(at(0, 0, k), at(1, 0, k), u), mix(at(0, 1, k), at(1, 1, k), u), v);
    mix(plane(0), plane(1), w)
}
/// Several sizes of noise on top of each other, around 0.5.
fn cloud(x: f32, y: f32, z: f32, seed: u32, sizes: u32) -> f32 {
    let (mut sum, mut share, mut all, mut scale) = (0., 0.5, 0., 1.);
    for i in 0..sizes {
        sum += noise(x * scale, y * scale, z * scale, seed + i) * share;
        all += share;
        share *= 0.5;
        scale *= 2.03;
    }
    sum / all
}

/// Draw each pixel of each cell from its place, -1 to 1 with Y up. White with an alpha, or grey and alpha.
fn draw(cell: u32, sheet: Option<Sheet>, pixel: impl Fn(u32, f32, f32) -> [f32; 2]) -> Picture {
    let (columns, rows) = sheet.map_or((1, 1), |s| (s.columns, s.rows));
    let size = [cell * columns, cell * rows];
    let mut rgba = vec![0; (size[0] * size[1] * 4) as usize];
    for (i, texel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i as u32 % size[0], i as u32 / size[0]);
        let frame = y / cell * columns + x / cell;
        let place = |v: u32| ((v % cell) as f32 + 0.5) / cell as f32 * 2. - 1.;
        let [grey, alpha] = pixel(frame, place(x), -place(y));
        let byte = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
        *texel = [byte(grey), byte(grey), byte(grey), byte(alpha)];
    }
    Picture { size, rgba, sheet }
}
fn variants(columns: u32, rows: u32) -> Option<Sheet> {
    Some(Sheet { columns, rows, play: Play::Random, smooth: false, frames: 0 })
}

fn soft(_: u32, x: f32, y: f32) -> [f32; 2] {
    let r = (x * x + y * y).min(1.);
    [1., (1. - r) * (1. - r)]
}
fn disc(_: u32, x: f32, y: f32) -> [f32; 2] {
    [1., 1. - step(0.86, 0.96, (x * x + y * y).sqrt())]
}
/// A puff: noise that is cut off by its distance from the middle, so that its edge is ragged.
fn smoke(frame: u32, x: f32, y: f32) -> [f32; 2] {
    let seed = 11 + frame * 37;
    let bend = |s: u32| (cloud(x * 1.7 + 9., y * 1.7 + 4., 0.5, seed + s, 3) - 0.5) * 0.9;
    let (u, v) = (x + bend(5), y + bend(6));
    let r = (x * x + y * y).sqrt();
    let puffs = cloud(u * 2.6 + 3., v * 2.6 + 7., 0.3, seed, 5);
    let body = 1. - r * 1.12 + (puffs - 0.5) * 1.25;
    let edge = 1. - step(0.72, 0.98, r);
    let alpha = step(0.02, 0.75, body) * edge;
    // Between the billows it is darker, which gives it a shape even without any light.
    let grey = 0.8 + 0.42 * (puffs - 0.42) + 0.1 * y;
    [grey, alpha * 0.96]
}
/// 16 pictures of a tongue of fire that rises, tears apart and goes out.
fn flame(frame: u32, x: f32, y: f32) -> [f32; 2] {
    let t = frame as f32 / 15.;
    let bend = (cloud(x * 1.3 + 2., y * 1.1 - t * 2.2, t * 0.7, 71, 3) - 0.5) * (0.5 + 0.7 * t);
    let u = x + bend * (0.7 + 0.5 * y);
    // Wide at the foot and narrow at the top.
    let width = mix(0.74, 0.34, ((y + 1.) * 0.5).clamp(0., 1.));
    let foot = y + 0.18;
    let r = ((u / width).powi(2) + (foot / 0.86).powi(2)).sqrt();
    let licks = cloud(u * 2.4 + 5., y * 1.7 - t * 3.1, t * 1.3, 83, 4);
    let body = 1. - r + (licks - 0.5) * (0.9 + 0.9 * t) - 0.35 * t;
    let edge = 1. - step(0.8, 0.98, (x * x + y * y).sqrt().max(x.abs()).max(y.abs()));
    let alpha = step(0., 0.5, body) * edge;
    [0.7 + 0.5 * step(0.1, 0.8, body), alpha]
}
fn spark(_: u32, x: f32, y: f32) -> [f32; 2] {
    let r = (x * x + y * y).sqrt();
    let glow = (1. - r).max(0.).powi(3) * 0.55;
    [1., (glow + (1. - step(0.12, 0.42, r))).min(1.)]
}
fn flare(_: u32, x: f32, y: f32) -> [f32; 2] {
    let r = (x * x + y * y).sqrt();
    let edge = (1. - r).max(0.);
    let ray = |a: f32, b: f32| 0.012 / (a.abs() + 0.012) * (1. - b.abs()).max(0.).powi(2);
    let (d, e) = ((x + y) * 0.707, (x - y) * 0.707);
    let rays = ray(x, y) + ray(y, x) + 0.35 * (ray(d, e * 1.8) + ray(e, d * 1.8));
    [1., (edge.powi(4) * 0.8 + rays * edge + (1. - step(0.04, 0.2, r))).min(1.)]
}
fn ring(_: u32, x: f32, y: f32) -> [f32; 2] {
    let r = (x * x + y * y).sqrt();
    [1., step(0.68, 0.88, r) * (1. - step(0.88, 0.97, r))]
}
/// A drop that falls: thin at the top, round and bright at the bottom.
fn drop(_: u32, x: f32, y: f32) -> [f32; 2] {
    let along = (y + 1.) * 0.5;
    let width = 0.55 * (1. - along).powf(0.6) * step(0., 0.12, along);
    let across = 1. - step(0.3, 1., x.abs() / width.max(1e-3));
    [1., across * (0.25 + 0.75 * (1. - along))]
}
/// Liquid that flies apart, with a few drops around it.
fn splash(frame: u32, x: f32, y: f32) -> [f32; 2] {
    let seed = 131 + frame * 17;
    let r = (x * x + y * y).sqrt();
    let lobes = cloud(x / r.max(0.02) * 1.6 + 4., y / r.max(0.02) * 1.6 + 4., 0.5, seed, 3);
    let body = 0.18 + 0.62 * lobes - r + (cloud(x * 5., y * 5., 0.2, seed + 7, 2) - 0.5) * 0.25;
    let mut alpha = step(0., 0.09, body);
    for i in 0..9 {
        let at = |k: i32| hash(i, k, 3, seed);
        let (a, far) = (at(1) * std::f32::consts::TAU, 0.45 + 0.42 * at(2));
        let size = 0.035 + 0.06 * at(4);
        let d = ((x - a.cos() * far).powi(2) + (y - a.sin() * far).powi(2)).sqrt();
        alpha = alpha.max(1. - step(size * 0.7, size, d));
    }
    // A wet highlight up on the left.
    let shine = 0.35 * (1. - step(0.02, 0.2, ((x + 0.14).powi(2) + (y - 0.16).powi(2)).sqrt()));
    [0.72 + 0.12 * y + shine, alpha]
}
/// Two soft flakes for far away, and two crystals.
fn flake(frame: u32, x: f32, y: f32) -> [f32; 2] {
    let r = (x * x + y * y).sqrt();
    if frame < 2 {
        let ragged = (cloud(x * 3. + 5., y * 3. + 5., 0.5, 171 + frame, 3) - 0.5) * 0.7;
        return [1., 1. - step(0.25, 0.95, r + ragged)];
    }
    let part = std::f32::consts::TAU / 6.;
    let angle = y.atan2(x).rem_euclid(part) - part * 0.5;
    let (along, across) = (r * angle.cos(), (r * angle.sin()).abs());
    let arm = 1. - step(0.035, 0.085, across);
    let mut alpha = arm * (1. - step(0.86, 0.92, along));
    for (at, long) in [(0.38, 0.2), (0.62, 0.15)].map(|(a, l)| if frame == 2 { (a, l) } else { (a - 0.08, l * 1.3) }) {
        // Side arms leave at 60 degrees.
        let (s, c) = (across - (along - at) * 1.732, across);
        alpha = alpha.max((1. - step(0.05, 0.12, s.abs() * 0.5)) * (1. - step(long, long + 0.04, c)));
    }
    [1., alpha.max(1. - step(0.1, 0.18, r))]
}
fn leaf(frame: u32, x: f32, y: f32) -> [f32; 2] {
    // Wide, slim, round and jagged.
    let (wide, tip, jag) = [(0.52, 1.1, 0.), (0.3, 0.9, 0.), (0.62, 0.8, 0.), (0.55, 1., 0.12)][frame as usize % 4];
    let x = x + 0.12 * (y * y - 0.4);
    let along = ((y + 0.72) / 1.6).clamp(0., 1.);
    let teeth = 1. - jag * (1. - ((along * 9.).fract() * 2. - 1.).abs());
    let width = wide * ((along * std::f32::consts::PI).sin().max(0.)).powf(tip) * teeth;
    let inside = if y > -0.72 && y < 0.88 { 1. - step(width - 0.03, width + 0.02, x.abs()) } else { 0. };
    let stem = (1. - step(0.02, 0.05, x.abs())) * step(-0.97, -0.94, y) * (1. - step(-0.7, -0.6, y));
    let vein = 1. - step(0.01, 0.045, x.abs());
    let side = (1. - step(0.03, 0.12, (((y - x.abs() * 0.8) * 5.).rem_euclid(1.) - 0.5).abs())) * 0.5;
    let grey = 0.86 - 0.22 * vein - 0.16 * side + 0.1 * (cloud(x * 4., y * 4., 0.1, 191 + frame, 3) - 0.5);
    [grey - 0.1 * stem, inside.max(stem)]
}
fn square(_: u32, x: f32, y: f32) -> [f32; 2] {
    [1., 1. - step(0.9, 0.98, x.abs().max(y.abs()))]
}
/// Soft on both sides and the same all along, for tails and ribbons.
fn streak(_: u32, x: f32, _: f32) -> [f32; 2] {
    let across = (1. - x * x).max(0.);
    [1., across * across]
}

/// Their names.
const NAMES: [&str; 13] =
    ["soft", "disc", "smoke", "flame", "spark", "flare", "ring", "drop", "splash", "flake", "leaf", "square", "streak"];

/// What `texture` of an effect can say, without those that a program adds.
pub fn textures() -> impl Iterator<Item = &'static str> {
    NAMES.into_iter()
}

/// The pictures of the engine by name.
pub(crate) fn all() -> Vec<(&'static str, Picture)> {
    type Pixel = fn(u32, f32, f32) -> [f32; 2];
    let burning = Some(Sheet { columns: 4, rows: 4, frames: 0, play: Play::OverLife, smooth: true });
    let list: [(&str, u32, Option<Sheet>, Pixel); 13] = [
        ("soft", 64, None, soft),
        ("disc", 128, None, disc),
        ("smoke", 256, variants(2, 2), smoke),
        ("flame", 128, burning, flame),
        ("spark", 64, None, spark),
        ("flare", 256, None, flare),
        ("ring", 256, None, ring),
        ("drop", 64, None, drop),
        ("splash", 128, variants(2, 2), splash),
        ("flake", 64, variants(2, 2), flake),
        ("leaf", 128, variants(2, 2), leaf),
        ("square", 64, None, square),
        ("streak", 32, None, streak),
    ];
    debug_assert!(list.iter().map(|(name, ..)| *name).eq(NAMES));
    jobs::map(&list, |(name, cell, sheet, pixel)| (*name, draw(*cell, *sheet, pixel)))
}
