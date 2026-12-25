//! Noise from whole numbers and the four operations only, so that every computer makes the same land.

/// A number for a place in a grid. Neighbours have nothing in common.
pub fn hash(seed: u32, x: i32, y: i32) -> u32 {
    let mut h = seed ^ 0x9e37_79b9;
    for v in [x as u32, y as u32] {
        h = (h ^ v).wrapping_mul(0xcc9e_2d51);
        h = (h ^ (h >> 15)).wrapping_mul(0x1b87_3593);
        h ^= h >> 13;
    }
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^ (h >> 16)
}

/// From 0 up to 1, without 1. Each `which` is another number of the same place.
pub fn unit(seed: u32, x: i32, y: i32, which: u32) -> f64 {
    f64::from(hash(seed.wrapping_add(which.wrapping_mul(0x5bd1_e995)), x, y)) / 4_294_967_296.
}

/// Sixteen directions, written out because a sine could differ in the last digit.
const TURNS: [[f64; 2]; 16] = {
    const A: f64 = 0.923_879_532_511_286_7;
    const B: f64 = 0.382_683_432_365_089_8;
    const C: f64 = 0.707_106_781_186_547_6;
    [
        [1., 0.],
        [A, B],
        [C, C],
        [B, A],
        [0., 1.],
        [-B, A],
        [-C, C],
        [-A, B],
        [-1., 0.],
        [-A, -B],
        [-C, -C],
        [-B, -A],
        [0., -1.],
        [B, -A],
        [C, -C],
        [A, -B],
    ]
};

/// A value from about -1 to 1 with its slope along x and y. Its hills are one unit apart.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wave {
    pub value: f64,
    pub slope: [f64; 2],
}

pub fn wave(seed: u32, x: f64, y: f64) -> Wave {
    let (left, top) = (x.floor(), y.floor());
    let (fx, fy) = (x - left, y - top);
    let (ix, iy) = (left as i32, top as i32);
    let corner = |dx: i32, dy: i32| {
        let [gx, gy] = TURNS[(hash(seed, ix.wrapping_add(dx), iy.wrapping_add(dy)) >> 28) as usize];
        [gx, gy, gx * (fx - f64::from(dx)) + gy * (fy - f64::from(dy))]
    };
    let (a, b, c, d) = (corner(0, 0), corner(1, 0), corner(0, 1), corner(1, 1));
    let fade = |t: f64| t * t * t * (t * (t * 6. - 15.) + 10.);
    let steep = |t: f64| 30. * t * t * (t * (t - 2.) + 1.);
    let (u, v, du, dv) = (fade(fx), fade(fy), steep(fx), steep(fy));
    let mix = |i: usize| {
        let (low, high) = (a[i] + (b[i] - a[i]) * u, c[i] + (d[i] - c[i]) * u);
        low + (high - low) * v
    };
    const LOUD: f64 = 1.5;
    Wave {
        value: mix(2) * LOUD,
        slope: [
            (mix(0) + du * ((b[2] - a[2]) + (a[2] - b[2] - c[2] + d[2]) * v)) * LOUD,
            (mix(1) + dv * ((c[2] - a[2]) + (a[2] - b[2] - c[2] + d[2]) * u)) * LOUD,
        ],
    }
}

/// Turns the next octave, so that the grids of all do not lie on each other.
fn turned([x, y]: [f64; 2]) -> [f64; 2] {
    [0.8 * x - 0.6 * y, 0.6 * x + 0.8 * y]
}

/// Several waves, each half as wide as the one before and `rough` times as high. About -1 to 1.
pub fn layers(seed: u32, at: [f64; 2], count: u32, rough: f64) -> f64 {
    let (mut place, mut sum, mut high, mut all) = (at, 0., 1., 0.);
    for octave in 0..count {
        sum += wave(seed.wrapping_add(octave), place[0], place[1]).value * high;
        all += high;
        high *= rough;
        place = turned(place).map(|v| v * 2. + 17.3);
    }
    sum / all.max(1e-9)
}

/// The same, but what is steep stays smooth. It looks as if water had carved it: soft tops and clear valleys.
pub fn worn(seed: u32, at: [f64; 2], count: u32, rough: f64) -> f64 {
    let (mut place, mut sum, mut high, mut all) = (at, 0., 1., 0.);
    let mut steep = [0.; 2];
    for octave in 0..count {
        let one = wave(seed.wrapping_add(octave), place[0], place[1]);
        steep = [steep[0] + one.slope[0] * high, steep[1] + one.slope[1] * high];
        sum += one.value * high / (1. + 0.55 * (steep[0] * steep[0] + steep[1] * steep[1]));
        all += high;
        high *= rough;
        place = turned(place).map(|v| v * 2. + 17.3);
        steep = turned(steep);
    }
    sum / all.max(1e-9)
}

/// Sharp crests with smaller ones on their sides, from 0 to 1.
pub fn crests(seed: u32, at: [f64; 2], count: u32, rough: f64) -> f64 {
    let (mut place, mut sum, mut high, mut all, mut above) = (at, 0., 1., 0., 1.);
    for octave in 0..count {
        let one = 1. - wave(seed.wrapping_add(octave), place[0], place[1]).value.abs().min(1.);
        // Between a tent, which looks like a roof, and a spike.
        let one = one * (0.45 + 0.55 * one);
        sum += one * high * above;
        all += high;
        // Only what is high already gets crests of its own.
        above = one.clamp(0., 1.);
        high *= rough;
        place = turned(place).map(|v| v * 2. + 17.3);
    }
    sum / all.max(1e-9)
}

/// From 0 at `low` to 1 at `high`, softly.
pub fn step(low: f64, high: f64, v: f64) -> f64 {
    if high <= low {
        return if v < low { 0. } else { 1. };
    }
    let t = ((v - low) / (high - low)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slopes_are_those_of_the_values() {
        let near = 1e-5;
        for i in 0..200 {
            let (x, y) = (f64::from(i) * 0.37 - 20., f64::from(i) * 0.61 - 50.);
            let one = wave(7, x, y);
            let along =
                |dx: f64, dy: f64| (wave(7, x + dx, y + dy).value - wave(7, x - dx, y - dy).value) / (2. * near);
            assert!((along(near, 0.) - one.slope[0]).abs() < 1e-4, "{x} {y}");
            assert!((along(0., near) - one.slope[1]).abs() < 1e-4, "{x} {y}");
            assert!(one.value.abs() < 1.2);
        }
    }

    /// A last digit that differs moves hills in a saved game, so these are the bits of the first computer.
    #[test]
    fn every_computer_makes_the_same_noise() {
        assert_eq!(hash(1, -5, 9), 0xa4503de8);
        assert_eq!(worn(3, [1.25, -7.5], 6, 0.5).to_bits(), 0xbfc1d4d612571597);
    }
}
