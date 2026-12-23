//! The Quite OK Audio format: 16-bit sound in a fifth of the space.
//!
//! The reference game compresses its recordings with this codec, so the encoder
//! makes the same choices bit for bit, and what the player hears is the same.
//! <https://qoaformat.org>
use agentengine_core::{Fault, Result};

/// Samples per channel in one slice of 8 bytes.
const SLICE: usize = 20;
/// Samples per channel in one frame.
pub(crate) const FRAME: usize = 256 * SLICE;

const SCALES: [i32; 16] = [1, 7, 21, 45, 84, 138, 211, 304, 421, 562, 731, 928, 1157, 1419, 1715, 2048];
/// 65536 / scale, rounded up.
const RECIPROCALS: [i32; 16] = [65536, 9363, 3121, 1457, 781, 475, 311, 216, 156, 117, 90, 71, 57, 47, 39, 32];
/// Code for a scaled residual from -8 to 8.
const CODES: [u8; 17] = [7, 7, 7, 5, 5, 3, 3, 1, 0, 0, 2, 2, 4, 4, 6, 6, 6];
/// Residual for each scale and code: 0.75, 2.5, 4.5 and 7 times the scale,
/// rounded, with alternating signs.
const RESIDUALS: [[i32; 8]; 16] = {
    let mut table = [[0; 8]; 16];
    let quarters = [3, 10, 18, 28];
    let mut i = 0;
    while i < 128 {
        let size = (SCALES[i / 8] * quarters[i % 8 / 2] + 2) / 4;
        table[i / 8][i % 8] = if i.is_multiple_of(2) { size } else { -size };
        i += 1;
    }
    table
};

/// Predicts the next sample from the last four.
#[derive(Clone, Copy)]
struct Predictor {
    history: [i32; 4],
    weights: [i32; 4],
}

impl Predictor {
    const START: Self = Self { history: [0; 4], weights: [0, 0, -(1 << 13), 1 << 14] };

    fn predict(&self) -> i32 {
        self.history.iter().zip(self.weights).fold(0i32, |sum, (h, w)| sum.wrapping_add(h.wrapping_mul(w))) >> 13
    }

    fn update(&mut self, sample: i32, residual: i32) {
        let delta = residual >> 4;
        for (weight, history) in self.weights.iter_mut().zip(self.history) {
            *weight += if history < 0 { -delta } else { delta };
        }
        self.history = [self.history[1], self.history[2], self.history[3], sample];
    }

    /// Growing weights lead to a wrong prediction later on.
    fn penalty(&self) -> u64 {
        let sum = self.weights.iter().fold(0i32, |sum, w| sum.wrapping_add(w.wrapping_mul(*w)));
        ((sum >> 18) - 0x8ff).max(0) as u64
    }
}

fn divide(value: i32, scale: usize) -> i32 {
    // Wraps for a jump across half the range, as in the reference encoder. Such
    // a scale is never the best one.
    let n = value.wrapping_mul(RECIPROCALS[scale]).wrapping_add(1 << 15) >> 16;
    // Round away from zero.
    n + value.signum() - n.signum()
}

fn limit(value: i32) -> i32 {
    value.clamp(-32768, 32767)
}

fn four(numbers: [i32; 4]) -> [u8; 8] {
    let mut bytes = [0; 8];
    for (to, n) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(numbers) {
        *to = (n as i16).to_be_bytes();
    }
    bytes
}

/// `samples` are interleaved.
pub(crate) fn encode(samples: &[i16], channels: usize, rate: u32) -> Vec<u8> {
    let mut out = b"qoaf".to_vec();
    out.extend(((samples.len() / channels) as u32).to_be_bytes());
    let mut predictors = vec![Predictor::START; channels];
    for frame in samples.chunks(FRAME * channels) {
        let length = frame.len() / channels;
        let size = 8 + 16 * channels + 8 * length.div_ceil(SLICE) * channels;
        out.extend(
            ((channels as u64) << 56 | u64::from(rate) << 32 | (length as u64) << 16 | size as u64).to_be_bytes(),
        );
        for predictor in &predictors {
            out.extend(four(predictor.history));
            out.extend(four(predictor.weights));
        }
        // Neighbouring slices tend to share a scale, so try the last one first.
        let mut last = vec![0; channels];
        for block in frame.chunks(SLICE * channels) {
            for channel in 0..channels {
                let slice = block.iter().skip(channel).step_by(channels).map(|s| i32::from(*s));
                let mut best = (u64::MAX, 0, predictors[channel], 0);
                for scale in (0..16).map(|i| (i + last[channel]) % 16) {
                    let mut predictor = predictors[channel];
                    let (mut rank, mut bits) = (0u64, scale as u64);
                    for sample in slice.clone() {
                        let predicted = predictor.predict();
                        let code = CODES[(divide(sample - predicted, scale).clamp(-8, 8) + 8) as usize];
                        let residual = RESIDUALS[scale][code as usize];
                        let result = limit(predicted + residual);
                        let error = i64::from(sample - result);
                        rank += (error * error) as u64 + predictor.penalty().pow(2);
                        if rank > best.0 {
                            break;
                        }
                        predictor.update(result, residual);
                        bits = bits << 3 | u64::from(code);
                    }
                    if rank < best.0 {
                        best = (rank, bits, predictor, scale);
                    }
                }
                let (_, bits, predictor, scale) = best;
                predictors[channel] = predictor;
                last[channel] = scale;
                let missing = SLICE - block.len() / channels;
                out.extend((bits << (3 * missing)).to_be_bytes());
            }
        }
    }
    out
}

/// What the headers of a file say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Info {
    pub channels: usize,
    pub rate: u32,
    pub frames: usize,
}

pub(crate) fn info(file: &[u8]) -> Result<Info> {
    let bad = || Fault::new("damaged QOA sound");
    let head = file.first_chunk::<16>().filter(|h| h.starts_with(b"qoaf")).ok_or_else(bad)?;
    let frames = u32::from_be_bytes([head[4], head[5], head[6], head[7]]) as usize;
    let info = Info { channels: head[8] as usize, rate: u32::from_be_bytes([0, head[9], head[10], head[11]]), frames };
    if info.channels == 0 || info.channels > 8 || frames == 0 {
        return Err(bad());
    }
    let whole = 8 + 16 * info.channels;
    let size = 8 + frames.div_ceil(FRAME) * whole + frames.div_ceil(SLICE) * 8 * info.channels;
    if file.len() != size { Err(bad()) } else { Ok(info) }
}

/// Decode frame number `index` to interleaved samples, or an empty list after
/// the end. Frames do not depend on each other.
pub(crate) fn decode_frame(file: &[u8], info: Info, index: usize) -> Vec<i16> {
    let channels = info.channels;
    let head = 8 + 16 * channels;
    let start = 8 + index * (head + 256 * 8 * channels);
    let length = info.frames.saturating_sub(index * FRAME).min(FRAME);
    let mut out = vec![0; length * channels];
    let word = |at: usize| {
        file.get(at..at + 8).map_or(0, |b| u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    };
    let four = |at: usize| [48, 32, 16, 0].map(|shift| i32::from((word(at) >> shift) as i16));
    for channel in 0..channels {
        let at = start + 8 + 16 * channel;
        let mut predictor = Predictor { history: four(at), weights: four(at + 8) };
        for slice in 0..length.div_ceil(SLICE) {
            let bits = word(start + head + 8 * (slice * channels + channel));
            let residuals = &RESIDUALS[(bits >> 60) as usize];
            for i in 0..SLICE.min(length - slice * SLICE) {
                let residual = residuals[(bits >> (57 - 3 * i)) as usize & 7];
                let sample = limit(predictor.predict() + residual);
                predictor.update(sample, residual);
                out[(slice * SLICE + i) * channels + channel] = sample as i16;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_what_it_encodes() {
        // Two frames and a bit, two different channels.
        let count = 2 * FRAME + 33;
        let wave: Vec<i16> = (0..count)
            .flat_map(|i| [(f64::sin(i as f64 * 0.05) * 9000.0) as i16, (f64::sin(i as f64 * 0.013) * 20000.0) as i16])
            .collect();
        let file = encode(&wave, 2, 24000);
        let info = info(&file).unwrap();
        assert_eq!(info, Info { channels: 2, rate: 24000, frames: count });
        let back: Vec<i16> = (0..4).flat_map(|i| decode_frame(&file, info, i)).collect();
        assert_eq!(back.len(), wave.len());
        let worst = wave.iter().zip(&back).map(|(a, b)| (i32::from(*a) - i32::from(*b)).abs()).max().unwrap();
        assert!(worst < 200, "off by {worst}");
        assert!(super::info(&file[..file.len() - 1]).is_err());
    }
}
