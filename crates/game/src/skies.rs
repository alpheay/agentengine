//! What the picture of a sky says about its light: where the sun stands, how bright it is all around, and the color of
//! the haze at the horizon.
use crate::library::Library;
use agentengine_assets::Texture as Stored;
use agentengine_core::{Color, Fault, Result, Vec3};
use std::collections::HashMap;

/// Linear light, and directions with the middle of the picture in the north.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Light {
    /// Points to the sun.
    pub sun: Vec3,
    pub sun_color: Vec3,
    pub sun_energy: f64,
    /// What a surface gets from everywhere, and what one gets more that faces +X, +Y or +Z.
    pub ambient: Vec3,
    pub ambient_along: [Vec3; 3],
    /// The horizon, and what it has more towards +X and +Z.
    pub horizon: Vec3,
    pub horizon_along: [Vec3; 2],
}

impl Light {
    /// With the picture turned to the right by so many degrees.
    pub fn turned(self, degrees: f32) -> Self {
        let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
        // What lay in the east lies in the south after a quarter.
        let flat = |east: Vec3, south: Vec3| (east * cos - south * sin, east * sin + south * cos);
        let (x, z) = (f64::from(self.sun.x), f64::from(self.sun.z));
        let [east, up, south] = self.ambient_along;
        let (ambient_east, ambient_south) = flat(east, south);
        let (east, south) = flat(self.horizon_along[0], self.horizon_along[1]);
        Self {
            sun: Vec3::new((x * cos - z * sin) as f32, self.sun.y, (x * sin + z * cos) as f32),
            ambient_along: [ambient_east, up, ambient_south],
            horizon_along: [east, south],
            ..self
        }
    }
    /// On the way to another sky.
    pub fn mix(self, to: Self, by: f64) -> Self {
        let mix = |a: Vec3, b: Vec3| a + (b - a) * by;
        let sun = mix(self.sun, to.sun);
        Self {
            sun: if sun.length() > 1e-3 { sun.normalized() } else { self.sun },
            sun_color: mix(self.sun_color, to.sun_color),
            sun_energy: self.sun_energy + (to.sun_energy - self.sun_energy) * by,
            ambient: mix(self.ambient, to.ambient),
            ambient_along: std::array::from_fn(|i| mix(self.ambient_along[i], to.ambient_along[i])),
            horizon: mix(self.horizon, to.horizon),
            horizon_along: std::array::from_fn(|i| mix(self.horizon_along[i], to.horizon_along[i])),
        }
    }
    pub fn stronger(self, by: f64) -> Self {
        Self {
            ambient: self.ambient * by,
            ambient_along: self.ambient_along.map(|v| v * by),
            horizon: self.horizon * by,
            horizon_along: self.horizon_along.map(|v| v * by),
            ..self
        }
    }
}

/// The light of each picture that was asked for, until a file changes.
#[derive(Default)]
pub struct Skies {
    known: HashMap<(String, bool), Option<Light>>,
    version: u32,
}

impl Skies {
    /// Nothing if the picture is missing or has the wrong shape, which is told once. With `haze` one does not see
    /// what the picture has below the horizon.
    pub fn light(&mut self, file: &str, haze: bool, library: &Library) -> Option<Light> {
        if self.version != library.version() {
            self.known.clear();
            self.version = library.version();
        }
        if let Some(known) = self.known.get(&(file.to_owned(), haze)) {
            return *known;
        }
        let made = library.find::<Stored>(file).and_then(|(path, stored)| measure(&path, &stored, haze));
        let made = made.map_err(|fault| library.fault(fault)).ok();
        self.known.insert((file.to_owned(), haze), made);
        made
    }
}

pub fn brightness(c: Vec3) -> f64 {
    f64::from(c.x) * 0.21 + f64::from(c.y) * 0.72 + f64::from(c.z) * 0.07
}

/// One texel: the direction to it, its light, and how much of the sky it covers.
struct Spot {
    to: Vec3,
    light: Vec3,
    size: f64,
}

/// The texels of the first level that is not wider than `most`.
fn spots(stored: &Stored, most: u32) -> Vec<Spot> {
    let level = (0..stored.levels).find(|level| stored.level_size(*level).0 <= most).unwrap_or(stored.levels - 1);
    let (width, height) = stored.level_size(level);
    let table: Vec<f32> = (0..=255).map(|v| Color::from_rgba8(v, 0, 0, 255).srgb_to_linear().r).collect();
    let spot = |(texel, i): (&[u8; 4], u32)| {
        let part = |at: u32, count: u32| (f64::from(at) + 0.5) / f64::from(count);
        let (sin, cos) = ((part(i % width, width) - 0.5) * std::f64::consts::TAU).sin_cos();
        let (flat, up) = (part(i / width, height) * std::f64::consts::PI).sin_cos();
        let [r, g, b] = [texel[0], texel[1], texel[2]].map(|v| table[usize::from(v)]);
        Spot {
            to: Vec3::new((sin * flat) as f32, up as f32, (-cos * flat) as f32),
            light: Vec3::new(r, g, b),
            size: flat,
        }
    };
    stored.rgba(0, level).as_chunks().0.iter().zip(0u32..).map(spot).collect()
}

fn measure(path: &str, stored: &Stored, haze: bool) -> Result<Light> {
    if stored.width != stored.height * 2 || stored.layers != 1 {
        let cause = format!("the picture of a sky is {} x {} texels", stored.width, stored.height);
        let fix = "use an equirectangular one, which shows everything around and is twice as wide as high";
        return Err(Fault::new(cause).at(format!("assets/{path}"), 0).fix(fix));
    }
    let spots = self::spots(stored, 256);
    // The sky alone first, because the ground of the game is not that of the picture.
    let mean = |part: &mut dyn FnMut(&Spot) -> Option<(Vec3, f64)>| -> Vec3 {
        let parts = spots.iter().filter_map(part);
        let (sum, weight) = parts.fold((Vec3::ZERO, 0.), |(sum, all), (light, size)| (sum + light * size, all + size));
        sum / weight.max(1e-9)
    };
    let sky = brightness(mean(&mut |s| (s.to.y > 0.).then(|| (s.light, s.size * f64::from(s.to.y)))));
    let ground = Vec3::splat((sky * 0.3) as f32);
    let seen = |s: &Spot| if haze && s.to.y < 0. { ground } else { s.light };
    let all = mean(&mut |s| Some((seen(s), s.size)));
    let along: [Vec3; 3] =
        std::array::from_fn(|i| mean(&mut |s| Some((seen(s) * f64::from(s.to.to_array()[i]), s.size))) * 2.);
    // From the horizon to six degrees above it.
    let far = |s: &Spot| (0. ..0.1).contains(&s.to.y);
    let side = |i: usize| mean(&mut |s| far(s).then(|| (s.light * f64::from(s.to.to_array()[i]), 1.))) * 2.;
    // The shaders dim the light from below by themselves: to 1 above, 0.72 at the sides and 0.44 below.
    let (top, bottom) = (all + along[1], (all - along[1]).max(Vec3::ZERO) / 0.44);
    let (sun, sun_color, sun_energy) = find_sun(stored, sky);
    let horizon = mean(&mut |s| far(s).then_some((s.light, 1.)));
    let mut horizon_along = [side(0), side(2)];
    // A side that is very bright would pull the opposite one below black. That one gets the darkest light that the
    // picture has at its horizon.
    let steepest = |i: usize| f64::from(horizon_along[0].to_array()[i]).hypot(horizon_along[1].to_array()[i].into());
    let whole = horizon.to_array().map(f64::from);
    if (0..3).any(|i| steepest(i) > whole[i]) {
        let round = |i: u32| {
            Vec3::new(
                (f64::from(i) * 22.5).to_radians().sin() as f32,
                0.,
                (f64::from(i) * 22.5).to_radians().cos() as f32,
            )
        };
        let sides = (0..16).map(|i| mean(&mut |s| (far(s) && s.to.dot(round(i)) > 0.97).then_some((s.light, 1.))));
        let least = sides.fold([f64::MAX; 3], |least, c| std::array::from_fn(|i| least[i].min(c.to_array()[i].into())));
        let fits = |i: usize| (whole[i] - least[i]) / steepest(i).max(1e-9);
        let by = (0..3).map(fits).fold(1., f64::min).max(0.);
        horizon_along = horizon_along.map(|v| v * by);
    }
    Ok(Light {
        sun,
        sun_color,
        sun_energy,
        ambient: (top + bottom) * 0.5,
        ambient_along: [along[0] / 0.72, (top - bottom) * 0.5, along[2] / 0.72],
        horizon,
        horizon_along,
    })
}

/// The middle of the brightest place in the sky, with a color and a strength like those of the moods. A picture with
/// 8 bits does not say how bright a sun really is. `sky` is what a flat ground gets without it.
fn find_sun(stored: &Stored, sky: f64) -> (Vec3, Vec3, f64) {
    let brightest = |spots: &[Spot]| {
        let above = spots.iter().filter(|s| s.to.y > -0.02).map(|s| (brightness(s.light), s.to));
        above.fold((1e-6, Vec3::UP), |most, spot| if spot.0 > most.0 { spot } else { most })
    };
    // Three degrees at a time, a sun is brighter than the clouds. Then look closer.
    let mut sun = brightest(&spots(stored, 128)).1;
    let fine = spots(stored, 512);
    for window in [0.985, 0.996, 0.999] {
        let near = fine.iter().filter(|s| s.to.dot(sun) >= window);
        let sum = near.fold(Vec3::ZERO, |sum, s| sum + s.to * (brightness(s.light).powi(8) * s.size));
        if sum.length() > 1e-12 {
            sun = sum.normalized();
        }
    }
    let step = |from: f64, to: f64, v: f64| {
        let t = ((v - from) / (to - from)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    // A sun is as bright as a picture can be, unless clouds hide it. A moon only stands out.
    let most = brightest(&spots(stored, 256)).0;
    let clear = step(0.92, 0.98, most).max(step(5., 10., most / sky.max(1e-4)));
    let strength = (0.35 + 0.95 * clear) * (sky / 0.25).clamp(0., 1.).powf(0.6);
    let mix = |a: Vec3, b: Vec3, by: f64| a + (b - a) * by;
    let (low, middle, high) = (Vec3::new(1., 0.42, 0.12), Vec3::new(1., 0.79, 0.55), Vec3::new(1., 0.95, 0.87));
    let up = f64::from(sun.y);
    let warm = mix(mix(low, middle, step(0., 0.33, up)), high, step(0.3, 0.7, up));
    // That of a night is the moon.
    (sun, mix(Vec3::new(0.42, 0.57, 1.), warm, step(0.05, 0.12, sky)), strength)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A blue sky over a dark ground, with a sun in the east at 45 degrees and a red horizon in the south.
    fn picture() -> Stored {
        let (width, height) = (128u32, 64u32);
        let texel = |x: u32, y: u32| match (x, y) {
            (95..=96, 15..=16) => [255, 255, 255, 255],
            (0..16 | 112.., 29..32) => [200, 60, 60, 255],
            (_, 0..32) => [90, 130, 200, 255],
            _ => [30, 30, 30, 255],
        };
        let data: Vec<u8> = (0..height).flat_map(|y| (0..width).flat_map(move |x| texel(x, y))).collect();
        Stored::new(width, height, data).unwrap()
    }
    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 0.05
    }

    #[test]
    fn finds_the_sun_and_turns_everything_with_it() {
        let light = measure("sky.png", &picture(), true).unwrap();
        let half = 0.5f32.sqrt();
        assert!(near(light.sun, Vec3::new(half, half, 0.)), "{:?}", light.sun);
        assert!(light.ambient.z > light.ambient.x, "blue light from a blue sky");
        assert!(light.ambient_along[1].z > 0., "more of it from above");
        assert!(light.horizon_along[1].x > 0.02 && light.horizon_along[0].x.abs() < 0.01, "red in the south");

        // East becomes south, and south becomes west.
        let turned = light.turned(90.);
        assert!(near(turned.sun, Vec3::new(0., half, half)), "{:?}", turned.sun);
        assert!(turned.horizon_along[0].x < -0.02 && turned.horizon_along[1].x.abs() < 0.01);
        assert!((turned.horizon - light.horizon).length() < 1e-6);
    }

    #[test]
    fn a_bright_side_leaves_no_black_haze_on_the_other() {
        // Dusk: a fifth of the horizon is as bright as can be, and the rest is a dark blue.
        let texel = |x: u32| if (52..76).contains(&x) { [255, 220, 160, 255] } else { [40, 50, 90, 255] };
        let data: Vec<u8> = (0..64).flat_map(|_| (0..128).flat_map(texel)).collect();
        let light = measure("sky.png", &Stored::new(128, 64, data).unwrap(), true).unwrap();
        let towards = |z: f64| light.horizon + light.horizon_along[1] * z;
        let (bright, dark) = (towards(-1.), towards(1.));
        let real = [40, 50, 90].map(|v| Color::from_rgba8(v, 0, 0, 255).srgb_to_linear().r);
        assert!(dark.x >= real[0] * 0.99 && dark.y >= real[1] * 0.99 && dark.z >= real[2] * 0.99, "{dark:?} {real:?}");
        assert!(bright.x > 2. * dark.x && bright.x > bright.z, "{bright:?}");
    }

    #[test]
    fn refuses_a_picture_that_does_not_go_around() {
        let square = Stored::new(4, 4, vec![9; 64]).unwrap();
        assert!(measure("sky.png", &square, true).unwrap_err().to_string().contains("twice as wide as high"));
    }
}
