use crate::Frame;
use agentengine_core::{Fault, Result};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LoopMode {
    #[default]
    Disabled,
    Forward,
    PingPong,
    Backward,
}

#[derive(Clone)]
pub struct Clip {
    pub(crate) rate: u32,
    pub(crate) frames: Arc<[Frame]>,
    pub(crate) mode: LoopMode,
    pub(crate) begin: usize,
    pub(crate) end: usize,
}

fn malformed() -> Fault {
    Fault::new("Invalid or unsupported PCM WAV or QOA data")
        .fix("Use mono or stereo 8/16-bit PCM or a Godot QOA payload")
}
fn normalize(sample: i16) -> f32 {
    sample as f32 / 32767.
}

impl Clip {
    pub fn generated(rate: u32, frames: impl Into<Arc<[Frame]>>) -> Result<Self> {
        let frames = frames.into();
        if rate == 0 || rate > 768000 || frames.is_empty() || !frames.iter().flatten().all(|s| s.is_finite()) {
            return Err(malformed());
        }
        Ok(Self { rate, mode: LoopMode::Disabled, begin: 0, end: frames.len(), frames })
    }
    pub fn looping(mut self, mode: LoopMode, begin: usize, end: usize) -> Result<Self> {
        if begin >= end || end > self.frames.len() {
            return Err(Fault::new("Loop points outside clip"));
        }
        self.begin = begin;
        self.end = end;
        self.mode = mode;
        Ok(self)
    }
    pub fn rate(&self) -> u32 {
        self.rate
    }
    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }
    pub fn duration(&self) -> f64 {
        self.frames.len() as f64 / self.rate as f64
    }
    /// Signed PCM as stored by AudioStreamWAV. RIFF 8-bit uses unsigned samples.
    pub fn pcm(rate: u32, channels: u16, bits: u16, data: &[u8]) -> Result<Self> {
        decode_pcm(rate, channels, bits, data, false)
    }
    pub fn wav(mut data: &[u8]) -> Result<Self> {
        let header = take::<12>(&mut data)?;
        if &header[..4] != b"RIFF" || &header[8..] != b"WAVE" {
            return Err(malformed());
        }
        let mut format = None;
        let mut samples = None;
        let mut points = None;
        while !data.is_empty() {
            let tag = take::<4>(&mut data)?;
            let len = u32::from_le_bytes(take(&mut data)?) as usize;
            let (mut bytes, tail) = data.split_at_checked(len).ok_or_else(malformed)?;
            data = tail;
            if !len.is_multiple_of(2) && !data.is_empty() {
                data = &data[1..];
            }
            match &tag {
                b"fmt " => {
                    if u16::from_le_bytes(take(&mut bytes)?) != 1 {
                        return Err(malformed());
                    }
                    let channels = u16::from_le_bytes(take(&mut bytes)?);
                    let rate = u32::from_le_bytes(take(&mut bytes)?);
                    take::<6>(&mut bytes)?;
                    let bits = u16::from_le_bytes(take(&mut bytes)?);
                    format = Some((rate, channels, bits));
                }
                b"data" => samples = Some(bytes),
                b"smpl" if bytes.len() >= 60 => {
                    take::<28>(&mut bytes)?;
                    if u32::from_le_bytes(take(&mut bytes)?) > 0 {
                        take::<8>(&mut bytes)?;
                        let mode = match u32::from_le_bytes(take(&mut bytes)?) {
                            0 => LoopMode::Forward,
                            1 => LoopMode::PingPong,
                            2 => LoopMode::Backward,
                            _ => LoopMode::Disabled,
                        };
                        points = Some((
                            mode,
                            u32::from_le_bytes(take(&mut bytes)?) as usize,
                            u32::from_le_bytes(take(&mut bytes)?) as usize,
                        ));
                    }
                }
                _ => {}
            }
        }
        let (rate, ch, bits) = format.ok_or_else(malformed)?;
        let clip = decode_pcm(rate, ch, bits, samples.ok_or_else(malformed)?, true)?;
        if let Some((mode, a, b)) = points { clip.looping(mode, a, b) } else { Ok(clip) }
    }

    /// Decode the complete imported AudioStreamWAV.data payload off the mixer.
    pub fn qoa(mut data: &[u8]) -> Result<Self> {
        if &take::<4>(&mut data)? != b"qoaf" {
            return Err(malformed());
        }
        let count = u32::from_be_bytes(take(&mut data)?) as usize;
        let mut frames = Vec::new();
        let mut format = None;
        while frames.len() < count {
            let info = u32::from_be_bytes(take(&mut data)?);
            let channels = (info >> 24) as usize;
            let n = u16::from_be_bytes(take(&mut data)?) as usize;
            let size = u16::from_be_bytes(take(&mut data)?) as usize;
            if !(1..=2).contains(&channels)
                || !(1..=5120).contains(&n)
                || n > count - frames.len()
                || format.replace(info).is_some_and(|v| v != info)
                || size != 8 + channels * (16 + 8 * n.div_ceil(20))
            {
                return Err(malformed());
            }
            let mut states = [[0i32; 8]; 2];
            for state in &mut states[..channels] {
                for x in state {
                    *x = i16::from_be_bytes(take(&mut data)?) as i32;
                }
            }
            let base = frames.len();
            frames.resize(base + n, [0.; 2]);
            for slice in frames[base..].chunks_mut(20) {
                for (ch, state) in states[..channels].iter_mut().enumerate() {
                    let mut packed = u64::from_be_bytes(take(&mut data)?);
                    let scale = DEQUANT[(packed >> 60) as usize];
                    for frame in slice.iter_mut() {
                        let code = ((packed >> 57) & 7) as usize;
                        packed <<= 3;
                        let diff = scale[code / 2] * if code.is_multiple_of(2) { 1 } else { -1 };
                        let (hist, weights) = state.split_at_mut(4);
                        let mut prediction = 0i32;
                        for (x, w) in hist.iter().zip(weights) {
                            prediction = prediction.wrapping_add(x.wrapping_mul(*w));
                            *w += if *x < 0 { -(diff >> 4) } else { diff >> 4 };
                        }
                        let value = ((prediction >> 13) + diff).clamp(-32768, 32767);
                        hist.rotate_left(1);
                        hist[3] = value;
                        frame[ch] = normalize(value as i16);
                        if channels == 1 {
                            frame[1] = frame[0];
                        }
                    }
                }
            }
        }
        Self::generated(format.ok_or_else(malformed)? & 0xffffff, frames)
    }
}

fn decode_pcm(rate: u32, channels: u16, bits: u16, data: &[u8], unsigned: bool) -> Result<Clip> {
    if !matches!(channels, 1 | 2) || !matches!(bits, 8 | 16) {
        return Err(malformed());
    }
    let width = bits as usize / 8;
    let stride = channels as usize * width;
    if !data.len().is_multiple_of(stride) {
        return Err(malformed());
    }
    let sample = |b: &[u8]| {
        normalize(if bits == 16 {
            i16::from_le_bytes([b[0], b[1]])
        } else {
            ((b[0] ^ if unsigned { 128 } else { 0 }) as i16) << 8
        })
    };
    let frames = data.chunks_exact(stride).map(|b| [sample(b), sample(&b[stride - width..])]).collect::<Vec<_>>();
    Clip::generated(rate, frames)
}

fn take<const N: usize>(data: &mut &[u8]) -> Result<[u8; N]> {
    let (bytes, tail) = data.split_first_chunk::<N>().ok_or_else(malformed)?;
    *data = tail;
    Ok(*bytes)
}

// Positive half of the QOA residual codebook, indexed by scale and magnitude.
const DEQUANT: [[i32; 4]; 16] = [
    [1, 3, 5, 7],
    [5, 18, 32, 49],
    [16, 53, 95, 147],
    [34, 113, 203, 315],
    [63, 210, 378, 588],
    [104, 345, 621, 966],
    [158, 528, 950, 1477],
    [228, 760, 1368, 2128],
    [316, 1053, 1895, 2947],
    [422, 1405, 2529, 3934],
    [548, 1828, 3290, 5117],
    [696, 2320, 4176, 6496],
    [868, 2893, 5207, 8099],
    [1064, 3548, 6386, 9933],
    [1286, 4288, 7718, 12005],
    [1536, 5120, 9216, 14336],
];
