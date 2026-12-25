//! Small pictures made in code that repeat without a seam, so that a color on the ground does not look like plastic.
use agentengine_core::jobs;
use agentengine_land::Grain;
use agentengine_render::{Format, Pixels, Texture, TextureKind};

const SIDE: usize = 512;

fn hash(x: i32, y: i32, which: u32) -> f32 {
    let mut h =
        (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ which.wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.
}
fn soft(low: f32, high: f32, v: f32) -> f32 {
    let t = ((v - low) / (high - low)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Soft spots, `count` of them along a side.
fn spots(at: [f32; 2], count: i32, which: u32) -> f32 {
    let [x, y] = at.map(|v| v * count as f32);
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (soft(0., 1., x - i), soft(0., 1., y - j));
    let get = |a: i32, b: i32| hash((i as i32 + a).rem_euclid(count), (j as i32 + b).rem_euclid(count), which);
    let top = get(0, 0) + (get(1, 0) - get(0, 0)) * u;
    let below = get(0, 1) + (get(1, 1) - get(0, 1)) * u;
    top + (below - top) * v
}
fn layers(at: [f32; 2], count: i32, octaves: i32, which: u32) -> f32 {
    let (mut sum, mut all, mut part) = (0., 0., 1.);
    for i in 0..octaves {
        sum += part * spots(at, count << i, which + i as u32);
        all += part;
        part *= 0.5;
    }
    sum / all
}
/// The distances to the nearest and the second nearest of `count` x `count` scattered points, and the number of the first.
fn cells(at: [f32; 2], count: i32, which: u32) -> (f32, f32, f32) {
    let [x, y] = at.map(|v| v * count as f32);
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (mut first, mut second, mut own) = (9f32, 9f32, 0.);
    for b in -1..=1 {
        for a in -1..=1 {
            let (p, q) = ((i + a).rem_euclid(count), (j + b).rem_euclid(count));
            let there = [(i + a) as f32 + hash(p, q, which), (j + b) as f32 + hash(p, q, which + 1)];
            let far = (there[0] - x).hypot(there[1] - y);
            if far < first {
                (second, first, own) = (first, far, hash(p, q, which + 2));
            } else if far < second {
                second = far;
            }
        }
    }
    (first, second, own)
}

/// Brightness around a half, and height, both from 0 to 1.
fn draw(grain: Grain, at: [f32; 2]) -> [f32; 2] {
    match grain {
        Grain::Plain => [0.5, 0.5],
        Grain::Earth => {
            let lumps = layers(at, 8, 4, 10);
            let bent = at.map(|v| v + (lumps - 0.5) * 0.03);
            let (near, next, own) = cells(bent, 18, 20);
            // A few flat stones.
            let stone = if own > 0.78 { soft(0.18, 0.4, next - near) } else { 0. };
            let bright = 0.5 + (lumps - 0.5) * 0.42 + stone * 0.1;
            [bright, 0.45 * lumps + 0.28 * stone + 0.1]
        }
        Grain::Sand => {
            let bend = layers(at, 4, 3, 30);
            // A whole number of waves, so that it repeats.
            let wave = ((at[1] * 14. + at[0] * 3. + (bend - 0.5) * 2.4) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let dust = spots(at, 256, 33);
            [0.5 + (wave - 0.5) * 0.12 + (dust - 0.5) * 0.1 + (bend - 0.5) * 0.2, 0.2 + wave * 0.3]
        }
        Grain::Rock => {
            let bent = [at[0] + (layers(at, 6, 3, 40) - 0.5) * 0.12, at[1] + (layers(at, 6, 3, 45) - 0.5) * 0.12];
            let (near, next, own) = cells(bent, 5, 50);
            let (fine, further, small) = cells(bent, 13, 55);
            let crack = soft(0.02, 0.16, next - near);
            let split = soft(0.0, 0.14, further - fine);
            let rough = layers(at, 16, 4, 60);
            let height = 0.25 + crack * 0.25 + own * 0.2 + split * 0.1 + small * 0.08 + (rough - 0.5) * 0.3;
            [0.5 + (own - 0.5) * 0.22 + (small - 0.5) * 0.1 + (rough - 0.5) * 0.3 - (1. - crack) * 0.16, height]
        }
        Grain::Snow => {
            let drift = layers(at, 3, 4, 70);
            [0.5 + (drift - 0.5) * 0.1, drift * 0.7]
        }
        Grain::Grass => unreachable!("drawn by `turf`"),
    }
}

/// Short strokes in all directions over each other, like a painted meadow.
fn turf() -> Vec<[f32; 2]> {
    let mut all: Vec<[f32; 2]> = Vec::with_capacity(SIDE * SIDE);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = [x, y].map(|v| v as f32 / SIDE as f32);
            let base = layers(at, 7, 4, 80);
            all.push([0.42 + (base - 0.5) * 0.3, base * 0.25]);
        }
    }
    let count = 5200;
    for i in 0..count {
        let of = |which: u32| hash(i, 7, 90 + which);
        let (x, y) = (of(0) * SIDE as f32, of(1) * SIDE as f32);
        let turn = (of(2) - 0.5) * 2.2 + if of(3) > 0.5 { std::f32::consts::PI } else { 0. };
        let (long, wide) = (9. + 15. * of(4), 1.1 + 1.1 * of(5));
        let (side, ahead) = (turn.sin(), turn.cos());
        let bright = 0.36 + 0.34 * of(6);
        let top = 0.25 + 0.6 * i as f32 / count as f32;
        for step in 0..(long * 1.5) as i32 {
            let t = step as f32 / (long * 1.5);
            let half = wide * (1. - t * t);
            let (cx, cy) = (x + side * t * long, y + ahead * t * long);
            let reach = half.ceil() as i32;
            for b in -reach..=reach {
                for a in -reach..=reach {
                    let far = (a as f32).hypot(b as f32);
                    let share = soft(half + 0.6, half - 0.6, far);
                    let p = (cx as i32 + a).rem_euclid(SIDE as i32) as usize;
                    let q = (cy as i32 + b).rem_euclid(SIDE as i32) as usize;
                    let texel = &mut all[q * SIDE + p];
                    texel[0] += (bright + 0.12 * t - texel[0]) * share * 0.85;
                    texel[1] += (top * (0.4 + 0.6 * t) - texel[1]) * share;
                }
            }
        }
    }
    all
}

/// Half as large on each side, again and again. `bytes` has four numbers for each texel.
pub fn smaller(mut bytes: Vec<u8>, side: usize) -> (Vec<u8>, u32) {
    let (mut from, mut side, mut levels) = (0, side, 1);
    while side > 1 {
        let next = side / 2;
        for y in 0..next {
            for x in 0..next {
                for part in 0..4 {
                    let get = |a: usize, b: usize| u32::from(bytes[from + ((y * 2 + b) * side + x * 2 + a) * 4 + part]);
                    let sum = get(0, 0) + get(1, 0) + get(0, 1) + get(1, 1);
                    bytes.push(((sum + 2) / 4) as u8);
                }
            }
        }
        from += side * side * 4;
        side = next;
        levels += 1;
    }
    (bytes, levels)
}

fn picture(bytes: Vec<u8>) -> Texture {
    let (bytes, levels) = smaller(bytes, SIDE);
    let pixels = Pixels { size: [SIDE as u32, SIDE as u32, 1], kind: TextureKind::D2, format: Format::Rgba8, bytes };
    Texture::mipmapped(pixels, levels).unwrap_or(Texture::White)
}

/// The pattern with its height in the alpha, and its bumps.
pub fn pattern(grain: Grain) -> [Texture; 2] {
    let all: Vec<[f32; 2]> = if grain == Grain::Grass {
        turf()
    } else {
        let lines: Vec<usize> = (0..SIDE).collect();
        let line = |y: &usize| -> Vec<[f32; 2]> {
            (0..SIDE).map(|x| draw(grain, [x, *y].map(|v| (v as f32 + 0.5) / SIDE as f32))).collect()
        };
        jobs::map(&lines, line).into_iter().flatten().collect()
    };
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    let steep = match grain {
        Grain::Rock => 5.,
        Grain::Earth => 3.5,
        Grain::Sand => 6.,
        Grain::Snow => 14.,
        _ => 2.2,
    };
    let (mut colors, mut bumps) = (Vec::with_capacity(SIDE * SIDE * 6), Vec::with_capacity(SIDE * SIDE * 6));
    for y in 0..SIDE {
        for x in 0..SIDE {
            let [bright, height] = all[y * SIDE + x];
            let bright = byte(bright);
            colors.extend([bright, bright, bright, byte(height)]);
            let at = |a: usize, b: usize| all[(b % SIDE) * SIDE + a % SIDE][1];
            let east = (at(x + 1, y) - at(x + SIDE - 1, y)) * steep;
            let south = (at(x, y + 1) - at(x, y + SIDE - 1)) * steep;
            let length = (east * east + south * south + 1.).sqrt();
            // Up in the picture is the second number, as in the files of others.
            let parts = [-east / length, south / length, 1. / length];
            bumps.extend(parts.map(|v| byte(v * 0.5 + 0.5)));
            bumps.push(255);
        }
    }
    [picture(colors), picture(bumps)]
}

/// No bumps at all.
pub fn level() -> Texture {
    Texture::rgba8(1, 1, vec![128, 128, 255, 255]).unwrap_or(Texture::White)
}
