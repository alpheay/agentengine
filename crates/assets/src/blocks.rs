//! Pictures in blocks of 4 x 4 texels, which a graphics card reads as they are. 16 bytes for a block in place of 64
//! is a quarter of the memory, and faster to draw.
//!
//! Colors become BC7. Of its eight modes only number 6 is written: one line through the four channels with 16 steps,
//! which is good at soft pictures and fast to find. Bumps become BC5, which keeps red and green apart. Every card on
//! Windows, Linux and the Mac reads both.
use crate::texture::Format;
use agentengine_core::jobs;

type Texel = [u8; 4];
/// How far each of the 16 steps lies on the way, in 64ths.
const STEPS: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

/// One level of RGBA8 in blocks. A side that is no multiple of 4 repeats its last texel.
pub(crate) fn encode(format: Format, width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let one: fn(&[Texel; 16]) -> [u8; 16] = match format {
        Format::Bc5 => bumps,
        _ => color,
    };
    let (texels, _) = rgba.as_chunks::<4>();
    let (width, height) = (width as usize, height as usize);
    let rows: Vec<usize> = (0..height.div_ceil(4)).collect();
    let row = |row: &usize| -> Vec<u8> {
        let block = |column: usize| {
            one(&std::array::from_fn(|i| {
                let (x, y) = ((column * 4 + i % 4).min(width - 1), (row * 4 + i / 4).min(height - 1));
                texels[y * width + x]
            }))
        };
        (0..width.div_ceil(4)).flat_map(block).collect()
    };
    jobs::map(&rows, row).concat()
}

/// One level as RGBA8, for whatever cannot read blocks. The blue of bumps is made again from the other two.
pub fn decode(format: Format, width: u32, height: u32, bytes: &[u8]) -> Vec<u8> {
    let one: fn(&[u8; 16]) -> [Texel; 16] = match format {
        Format::Rgba8 => return bytes.to_vec(),
        Format::Bc3 => old_texels,
        Format::Bc5 => bump_texels,
        Format::Bc7 => color_texels,
    };
    let (width, height) = (width as usize, height as usize);
    let mut out = vec![0; width * height * 4];
    for (at, block) in bytes.as_chunks::<16>().0.iter().enumerate() {
        let (left, top) = (at % width.div_ceil(4) * 4, at / width.div_ceil(4) * 4);
        for (i, texel) in one(block).iter().enumerate() {
            let (x, y) = (left + i % 4, top + i / 4);
            if x < width && y < height {
                out[(y * width + x) * 4..][..4].copy_from_slice(texel);
            }
        }
    }
    out
}

/// An end of the line as it is stored: seven bits for each channel and one that all four share.
fn seven(end: [f32; 4], shared: i32) -> [i32; 4] {
    end.map(|v| ((v - shared as f32) * 0.5).round().clamp(0., 127.) as i32)
}
fn eight(end: [i32; 4], shared: i32) -> [i32; 4] {
    end.map(|v| v << 1 | shared)
}
fn between(a: [i32; 4], b: [i32; 4], step: i32) -> [i32; 4] {
    std::array::from_fn(|c| ((64 - step) * a[c] + step * b[c] + 32) >> 6)
}

struct Line {
    ends: [[i32; 4]; 2],
    shared: [i32; 2],
    picks: [u8; 16],
    error: i32,
}

/// The best step for each texel on the line between two ends.
fn pick(texels: &[Texel; 16], ends: [[f32; 4]; 2], shared: [i32; 2]) -> Line {
    let ends = [seven(ends[0], shared[0]), seven(ends[1], shared[1])];
    let [a, b] = [eight(ends[0], shared[0]), eight(ends[1], shared[1])];
    let line: [f32; 4] = std::array::from_fn(|c| (b[c] - a[c]) as f32);
    let length = line.iter().map(|v| v * v).sum::<f32>();
    let scale = if length > 0. { 15. / length } else { 0. };
    let (mut picks, mut error) = ([0; 16], 0);
    for (texel, pick) in texels.iter().zip(&mut picks) {
        let along = (0..4).map(|c| (f32::from(texel[c]) - a[c] as f32) * line[c]).sum::<f32>() * scale;
        let step = along.round().clamp(0., 15.) as usize;
        let found = between(a, b, STEPS[step]);
        error += (0..4).map(|c| (found[c] - i32::from(texel[c])).pow(2)).sum::<i32>();
        *pick = step as u8;
    }
    Line { ends, shared, picks, error }
}

/// The ends that fit the texels best if each stays at its step.
fn fit(texels: &[Texel; 16], picks: &[u8; 16]) -> Option<[[f32; 4]; 2]> {
    let (mut aa, mut ab, mut bb) = (0f32, 0f32, 0f32);
    let (mut a, mut b) = ([0f32; 4], [0f32; 4]);
    for (texel, pick) in texels.iter().zip(picks) {
        let t = STEPS[usize::from(*pick)] as f32 / 64.;
        aa += (1. - t) * (1. - t);
        ab += (1. - t) * t;
        bb += t * t;
        for c in 0..4 {
            a[c] += (1. - t) * f32::from(texel[c]);
            b[c] += t * f32::from(texel[c]);
        }
    }
    let area = aa * bb - ab * ab;
    (area.abs() > 1e-4).then(|| {
        [
            std::array::from_fn(|c| (a[c] * bb - b[c] * ab) / area),
            std::array::from_fn(|c| (b[c] * aa - a[c] * ab) / area),
        ]
    })
}

fn color(texels: &[Texel; 16]) -> [u8; 16] {
    let mean: [f32; 4] = std::array::from_fn(|c| texels.iter().map(|t| f32::from(t[c])).sum::<f32>() / 16.);
    let away = texels.map(|t| -> [f32; 4] { std::array::from_fn(|c| f32::from(t[c]) - mean[c]) });
    // The direction in which the texels differ most. Three rounds are enough for so few of them.
    let far = away.iter().max_by(|a, b| length(a).total_cmp(&length(b))).copied().unwrap_or_default();
    let mut axis = far;
    for _ in 0..3 {
        let mut next = [0f32; 4];
        for one in &away {
            let along: f32 = (0..4).map(|c| one[c] * axis[c]).sum();
            (0..4).for_each(|c| next[c] += one[c] * along);
        }
        let size = length(&next).sqrt();
        if size < 1e-3 {
            break;
        }
        axis = next.map(|v| v / size);
    }
    let size = length(&axis).sqrt().max(1e-6);
    axis = axis.map(|v| v / size);
    let (mut low, mut high) = (0f32, 0f32);
    for one in &away {
        let along: f32 = (0..4).map(|c| one[c] * axis[c]).sum();
        (low, high) = (low.min(along), high.max(along));
    }
    let end = |along: f32| -> [f32; 4] { std::array::from_fn(|c| (mean[c] + axis[c] * along).clamp(0., 255.)) };
    let ends = [end(low), end(high)];
    // Without the shared bit, something solid would become a little transparent.
    let solid = texels.iter().all(|t| t[3] == 255);
    let choices: &[[i32; 2]] = if solid { &[[1, 1]] } else { &[[0, 0], [0, 1], [1, 0], [1, 1]] };
    let mut best: Option<Line> = None;
    let mut keep = |line: Line| {
        if best.as_ref().is_none_or(|best| line.error < best.error) {
            best = Some(line);
        }
    };
    for shared in choices {
        let first = pick(texels, ends, *shared);
        let mut picks = first.picks;
        keep(first);
        for _ in 0..2 {
            let Some(ends) = fit(texels, &picks) else { break };
            let line = pick(texels, ends, *shared);
            picks = line.picks;
            keep(line);
        }
    }
    let Line { mut ends, mut shared, mut picks, .. } = best.unwrap_or_else(|| pick(texels, ends, [1, 1]));
    // The first pick has only three bits, so it has to lie in the first half.
    if picks[0] > 7 {
        ends.swap(0, 1);
        shared.swap(0, 1);
        picks = picks.map(|p| 15 - p);
    }
    let mut bits = Bits::default();
    bits.put(1 << 6, 7);
    (0..4).for_each(|c| ends.iter().for_each(|end| bits.put(end[c] as u32, 7)));
    shared.iter().for_each(|bit| bits.put(*bit as u32, 1));
    picks.iter().enumerate().for_each(|(i, p)| bits.put(u32::from(*p), if i == 0 { 3 } else { 4 }));
    bits.all.to_le_bytes()
}

fn length(v: &[f32; 4]) -> f32 {
    v.iter().map(|v| v * v).sum()
}

#[derive(Default)]
struct Bits {
    all: u128,
    at: u32,
}
impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        self.all |= u128::from(value) << self.at;
        self.at += count;
    }
    fn take(&mut self, count: u32) -> i32 {
        let value = (self.all >> self.at) as u32 & ((1 << count) - 1);
        self.at += count;
        value as i32
    }
}

/// Of the mode that [`color`] writes. Another one, which only a damaged file has, is pink.
fn color_texels(block: &[u8; 16]) -> [Texel; 16] {
    let mut bits = Bits { all: u128::from_le_bytes(*block), at: 0 };
    if bits.take(7) != 1 << 6 {
        return [[255, 0, 255, 255]; 16];
    }
    let mut ends = [[0; 4]; 2];
    for c in 0..4 {
        ends[0][c] = bits.take(7);
        ends[1][c] = bits.take(7);
    }
    let [a, b] = ends.map(|end| eight(end, bits.take(1)));
    std::array::from_fn(|i| {
        let step = bits.take(if i == 0 { 3 } else { 4 });
        between(a, b, STEPS[step as usize]).map(|v| v as u8)
    })
}

/// Red and green, each with 8 steps between its smallest and its largest value.
fn bumps(texels: &[Texel; 16]) -> [u8; 16] {
    let mut out = [0; 16];
    for c in 0..2 {
        out[c * 8..][..8].copy_from_slice(&channel(texels.map(|t| t[c])));
    }
    out
}

fn channel(values: [u8; 16]) -> [u8; 8] {
    let (low, high) = values.iter().fold((255, 0), |(low, high), v| (low.min(*v), high.max(*v)));
    let mut best = (u32::MAX, [0; 8]);
    // Ends a little inside are often better, because few values lie at the edge.
    for inset in 0..=(high - low).min(24) / 8 {
        let (first, last) = (high - inset, low + inset);
        if first <= last && inset > 0 {
            break;
        }
        let shades = shades(first, last);
        let (mut bits, mut error) = (Bits::default(), 0);
        for value in values {
            let far = |i: &usize| u32::from(shades[*i].abs_diff(value)).pow(2);
            let step = (0..8).min_by_key(far).unwrap_or(0);
            error += far(&step);
            bits.put(step as u32, 3);
        }
        if error < best.0 {
            let mut block = [0; 8];
            (block[0], block[1]) = (first, last);
            block[2..].copy_from_slice(&bits.all.to_le_bytes()[..6]);
            best = (error, block);
        }
    }
    best.1
}

fn shades(first: u8, last: u8) -> [u8; 8] {
    let (a, b) = (u32::from(first), u32::from(last));
    let mix = |i: u32, steps: u32| ((a * (steps - i) + b * i + steps / 2) / steps) as u8;
    if first > last {
        [first, last, mix(1, 7), mix(2, 7), mix(3, 7), mix(4, 7), mix(5, 7), mix(6, 7)]
    } else {
        [first, last, mix(1, 5), mix(2, 5), mix(3, 5), mix(4, 5), 0, 255]
    }
}

fn channel_texels(block: &[u8]) -> [u8; 16] {
    let shades = shades(block[0], block[1]);
    let mut six = [0; 16];
    six[..6].copy_from_slice(&block[2..8]);
    let mut bits = Bits { all: u128::from_le_bytes(six), at: 0 };
    std::array::from_fn(|_| shades[bits.take(3) as usize])
}

fn bump_texels(block: &[u8; 16]) -> [Texel; 16] {
    let (red, green) = (channel_texels(&block[..8]), channel_texels(&block[8..]));
    std::array::from_fn(|i| {
        let [x, y] = [red[i], green[i]].map(|v| f32::from(v) / 127.5 - 1.);
        let up = (1. - x * x - y * y).max(0.).sqrt();
        [red[i], green[i], (up * 127.5 + 127.5).round() as u8, 255]
    })
}

/// BC3, which files of others have: alpha like one channel of bumps, and four colors.
fn old_texels(block: &[u8; 16]) -> [Texel; 16] {
    let alpha = channel_texels(&block[..8]);
    let word = |i: usize| u16::from_le_bytes([block[i], block[i + 1]]);
    let wide = |c: u16| {
        let part = |shift: u16, bits: u16| {
            let v = c >> shift & ((1 << bits) - 1);
            i32::from(v << (8 - bits) | v >> (2 * bits - 8))
        };
        [part(11, 5), part(5, 6), part(0, 5)]
    };
    let (a, b) = (wide(word(8)), wide(word(10)));
    let picks = u32::from_le_bytes([block[12], block[13], block[14], block[15]]);
    std::array::from_fn(|i| {
        let (x, y) = [(3, 0), (0, 3), (2, 1), (1, 2)][(picks >> (2 * i) & 3) as usize];
        let c: [u8; 3] = std::array::from_fn(|c| ((a[c] * x + b[c] * y + 1) / 3) as u8);
        [c[0], c[1], c[2], alpha[i]]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mean of the squares of all differences, in the channels that count.
    fn error(format: Format, width: u32, height: u32, rgba: &[u8], channels: usize) -> f64 {
        let bytes = encode(format, width, height, rgba);
        assert_eq!(bytes.len(), format.size(width, height));
        let back = decode(format, width, height, &bytes);
        let far =
            |(i, (a, b)): (usize, (&u8, &u8))| if i % 4 < channels { f64::from(a.abs_diff(*b)).powi(2) } else { 0. };
        rgba.iter().zip(&back).enumerate().map(far).sum::<f64>() / f64::from(width * height) / channels as f64
    }

    #[test]
    fn blocks_look_like_what_they_were_made_of() {
        let (width, height) = (20u32, 14u32);
        let picture = |shade: fn(f32, f32) -> [f32; 4]| -> Vec<u8> {
            (0..width * height)
                .flat_map(|i| shade((i % width) as f32 / 20., (i / width) as f32 / 14.).map(|v| (v * 255.) as u8))
                .collect()
        };
        let soft = picture(|x, y| [0.3 + 0.4 * x, 0.5 + 0.2 * y, 0.9 - 0.3 * x, 1.]);
        assert!(error(Format::Bc7, width, height, &soft, 4) < 5.);
        let leaf = picture(|x, y| [0.2, 0.6 * x, 0.1, if x + y > 1. { 1. } else { 0. }]);
        assert!(error(Format::Bc7, width, height, &leaf, 4) < 40.);
        let wave = picture(|x, y| [0.5 + 0.3 * (x * 9.).sin(), 0.5 + 0.3 * (y * 7.).cos(), 1., 1.]);
        assert!(error(Format::Bc5, width, height, &wave, 2) < 12.);
        // Every computer makes the same blocks. The pictures here come from products alone.
        let made = [(Format::Bc7, &soft), (Format::Bc7, &leaf), (Format::Bc5, &soft)];
        let made = made.map(|(format, picture)| encode(format, width, height, picture)).concat();
        assert_eq!(&blake3::hash(&made).to_hex()[..16], "0fe945b0159a3b30");
        // A single color stays exactly as it is, and solid is solid.
        let plain = [200, 77, 31, 255].repeat(16);
        assert_eq!(decode(Format::Bc7, 4, 4, &encode(Format::Bc7, 4, 4, &plain))[..4], [201, 77, 31, 255]);
    }

    #[test]
    fn blocks_of_other_tools_can_be_read() {
        // Red to black, alpha 255 to 0, and each texel of the first row takes another step.
        let mut block = [0u8; 16];
        (block[0], block[1], block[2]) = (255, 0, 0b1000);
        (block[8], block[9], block[12]) = (0, 0xf8, 0b1110_0100);
        let texels = old_texels(&block);
        assert_eq!(texels[..4], [[255, 0, 0, 255], [0, 0, 0, 0], [170, 0, 0, 255], [85, 0, 0, 255]]);
    }
}
