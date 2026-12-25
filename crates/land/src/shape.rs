//! The landforms: a height for every place, before anything is stamped into it.
use crate::noise::{crests, layers, mix, step, worn};
use crate::terrain::{Landform, Terrain};

/// Heights in rows from north to south, from 0 to 1 or, in a picture, as they are there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub columns: usize,
    pub values: Vec<f32>,
}

impl Picture {
    fn at(&self, column: i64, row: i64) -> f64 {
        let rows = (self.values.len() / self.columns.max(1)) as i64;
        let place = row.clamp(0, rows - 1) * self.columns as i64 + column.clamp(0, self.columns as i64 - 1);
        f64::from(self.values[place as usize])
    }
    /// Between the pixels along a smooth curve, because a straight line would show every pixel as a facet.
    pub fn smooth(&self, x: f64, y: f64) -> f64 {
        if self.values.is_empty() || self.columns == 0 {
            return 0.;
        }
        let rows = self.values.len() / self.columns;
        let (x, y) = (x * (self.columns - 1) as f64, y * (rows - 1) as f64);
        let (left, top) = (x.floor(), y.floor());
        let curve = |a: f64, b: f64, c: f64, d: f64, t: f64| {
            b + 0.5 * t * (c - a + t * (2. * a - 5. * b + 4. * c - d + t * (3. * (b - c) + d - a)))
        };
        let row = |j: i64| {
            let at = |i: i64| self.at(left as i64 + i, top as i64 + j);
            curve(at(-1), at(0), at(1), at(2), x - left)
        };
        curve(row(-1), row(0), row(1), row(2), y - top)
    }
}

/// A form before it is stretched to the wanted height.
pub struct Form<'a> {
    land: &'a Terrain,
    picture: Option<&'a Picture>,
    octaves: u32,
    rough: f64,
}

impl<'a> Form<'a> {
    pub fn new(land: &'a Terrain, picture: Option<&'a Picture>) -> Self {
        // Waves shorter than two cells could not be seen.
        let (mut octaves, mut wide) = (1, f64::from(land.width) / 2.);
        while wide > 2. * f64::from(land.cell) && octaves < 9 {
            (octaves, wide) = (octaves + 1, wide / 2.);
        }
        Self { land, picture, octaves, rough: f64::from(land.rough) }
    }

    /// Whether the lowest and the highest place decide what 0 and `height` are.
    pub fn stretched(&self) -> bool {
        self.picture.is_none() && !matches!(self.land.kind, Landform::Flat | Landform::Plateaus | Landform::Canyon)
    }

    /// At a place in metres from the middle, and the same from -1 to 1.
    pub fn at(&self, x: f64, z: f64, [u, v]: [f64; 2]) -> f64 {
        if let Some(picture) = self.picture {
            return picture.smooth(u * 0.5 + 0.5, v * 0.5 + 0.5);
        }
        let (seed, wide) = (self.land.seed.wrapping_mul(1013), f64::from(self.land.width));
        let p = [x / wide, z / wide];
        let detail = 0.26 + 0.34 * self.rough;
        let steps = f64::from(self.land.steps.max(1));
        match self.land.kind {
            Landform::Flat => {
                0.5 * self.rough * layers(seed, p.map(|v| v * 4.), self.octaves.saturating_sub(2).max(1), 0.5)
            }
            Landform::Hills => worn(seed, p, self.octaves, detail),
            Landform::Mountains => {
                let bend = [layers(seed + 11, p, 2, 0.5), layers(seed + 13, p, 2, 0.5)];
                let q = [p[0] + 0.35 * bend[0], p[1] + 0.35 * bend[1]];
                let sharp = crests(seed, q, self.octaves, 0.3 + 0.28 * self.rough);
                let soft = 0.5 + 0.5 * worn(seed + 5, p, self.octaves, detail);
                let mass = step(-0.35, 0.45, layers(seed + 9, p.map(|v| v * 0.45), 2, 0.5));
                mix(0.18 * soft, 0.1 * soft + sharp * (0.5 + 0.5 * sharp), 0.12 + 0.88 * mass)
            }
            Landform::Islands => {
                let away = u.abs().max(v.abs()).max((u * u + v * v).sqrt() * 0.9);
                let land = worn(seed, p, self.octaves, detail) + 0.28 - 1.3 * step(0.45, 1., away);
                // What is just above the water becomes a wide beach.
                if land > 0. { land * land / (land + 0.12) } else { (land * 0.5).max(-0.4) }
            }
            Landform::Canyon => {
                let river = layers(seed, p.map(|v| v * 0.7), 3, 0.35).abs();
                let bumps = layers(seed + 3, p.map(|v| v * 3.), self.octaves.saturating_sub(1).max(1), 0.5);
                let side = step(0.035, 0.5, river + 0.05 * bumps * (0.3 + self.rough));
                let level = side * steps;
                let (base, rest) = (level.floor(), level - level.floor());
                let cut = (base + mix(rest, step(0.5, 0.86, rest), 0.88)) / steps;
                cut + 0.05 * self.rough * bumps * step(0., 0.3, side)
            }
            Landform::Plateaus => {
                let level = (0.5 + 0.72 * worn(seed, p, 4.min(self.octaves), 0.34)).clamp(0., 1.) * steps;
                let (base, rest) = (level.floor(), level - level.floor());
                let ramp = step(0.12, 0.3, layers(seed + 77, p.map(|v| v * 1.3), 2, 0.4));
                let edge = 0.5 + 0.12 * layers(seed + 5, p.map(|v| v * 9.), 3, 0.5) * (0.4 + self.rough);
                let cliff = step(edge - 0.07, edge + 0.07, rest);
                let bumps = 0.05 * self.rough * layers(seed + 3, p.map(|v| v * 5.), 4, 0.5);
                ((base + mix(cliff, rest, ramp)) / steps).min(1.) + bumps / steps
            }
            Landform::Dunes => {
                let wave = |seed: u32, p: [f64; 2], sway: f64| {
                    let along = p[0] + sway * layers(seed, [p[0] * 0.35, p[1] * 0.55], 3, 0.4);
                    let t = along - along.floor();
                    let side = if t < 0.7 { step(0., 1., t / 0.7).powi(1) } else { step(0., 1., (1. - t) / 0.3) };
                    let high = 0.35 + 0.65 * step(-0.6, 0.6, layers(seed + 1, [p[0] * 0.45, p[1] * 0.4], 2, 0.5));
                    side * high
                };
                let small = wave(seed + 31, [p[0] * 2.7 + 0.3 * p[1], p[1] * 2.7 - 0.5 * p[0]], 1.5);
                wave(seed, p, 1.7) + (0.08 + 0.2 * self.rough) * small
            }
        }
    }
}
