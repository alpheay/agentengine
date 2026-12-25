//! The echo of a place: first reflections from its walls, then a dense tail.
//!
//! The tail is a network of sixteen delays that feed each other through a matrix which neither adds nor
//! takes energy. All loss is in one filter per delay, so the tail falls by exactly the wanted amount in
//! each band. Everything is made and measured off the callback; there it only runs.
use crate::{
    Frame, LowPass,
    dsp::{Coeff, Filter},
};
use agentengine_core::{Fault, Result};
use std::f32::consts::TAU;

const LINES: usize = 16;
const TAPS: usize = 24;
/// Frames that are worked on together. No delay in the network is shorter.
const CHUNK: usize = 32;
/// Metres in a second.
const SOUND: f32 = 343.;
/// Where the three decay times hold.
const BANDS: [f32; 3] = [125., 1000., 6000.];
const LONGEST_LINE: f32 = 0.14;
const LONGEST_TAP: f32 = 0.5;
const LONGEST_DELAY: f32 = 0.25;

/// How a place answers. Begin with one that is near, such as [`Reverb::CAVE`], and change it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reverb {
    /// Width, height and depth in metres. The first reflections and the density of the tail come from it.
    pub size: [f32; 3],
    /// Seconds in which low (125 Hz), middle (1 kHz) and high (6 kHz) tones fall by 60 dB.
    pub decay: [f32; 3],
    /// Loudness of the first reflections, against the sound itself.
    pub early: f32,
    /// Loudness of the tail of a steady sound, against the sound itself.
    pub late: f32,
    /// What part comes back from the sides, the ends, the floor and the ceiling. 0 is an open sky.
    pub walls: [f32; 4],
    /// 0: flat walls. 1: things all around, like the trunks of a forest.
    pub scatter: f32,
    /// How fast single echoes blur into a tail, 0 to 1. Little of it rings like metal.
    pub diffusion: f32,
    /// How much the tail drifts, 0 to 1. It hides the ringing of long tails.
    pub motion: f32,
    /// Seconds before the tail begins.
    pub delay: f32,
    /// No echo has tones above this many Hz.
    pub top: f32,
}

impl Reverb {
    pub const SMALL_ROOM: Self = Self {
        size: [5., 2.7, 4.],
        decay: [0.5, 0.45, 0.3],
        early: 0.45,
        late: 0.3,
        walls: [0.75, 0.75, 0.4, 0.7],
        scatter: 0.2,
        diffusion: 0.8,
        motion: 0.1,
        delay: 0.002,
        top: 9000.,
    };
    pub const HALL: Self = Self {
        size: [30., 14., 42.],
        decay: [2.4, 2., 1.1],
        early: 0.25,
        late: 0.42,
        walls: [0.8, 0.7, 0.5, 0.7],
        scatter: 0.1,
        diffusion: 0.9,
        motion: 0.3,
        delay: 0.018,
        top: 9000.,
    };
    pub const CAVE: Self = Self {
        size: [18., 9., 26.],
        decay: [3.4, 2.8, 1.2],
        early: 0.4,
        late: 0.55,
        walls: [0.8, 0.7, 0.6, 0.8],
        scatter: 0.6,
        diffusion: 0.75,
        motion: 0.35,
        delay: 0.012,
        top: 6500.,
    };
    pub const CATHEDRAL: Self = Self {
        size: [30., 28., 80.],
        decay: [7., 5.5, 2.2],
        early: 0.15,
        late: 0.55,
        walls: [0.85, 0.8, 0.7, 0.8],
        scatter: 0.2,
        diffusion: 1.,
        motion: 0.4,
        delay: 0.035,
        top: 8000.,
    };
    pub const FOREST: Self = Self {
        size: [36., 14., 36.],
        decay: [1., 1.2, 0.6],
        early: 0.2,
        late: 0.1,
        walls: [0., 0., 0.25, 0.],
        scatter: 0.9,
        diffusion: 0.6,
        motion: 0.2,
        delay: 0.025,
        top: 6000.,
    };
    pub const STREET: Self = Self {
        size: [14., 12., 60.],
        decay: [1.2, 1.1, 0.6],
        early: 0.4,
        late: 0.16,
        walls: [0.85, 0.2, 0.5, 0.],
        scatter: 0.1,
        diffusion: 0.6,
        motion: 0.1,
        delay: 0.02,
        top: 8000.,
    };
    pub const METAL_CORRIDOR: Self = Self {
        size: [2.4, 2.6, 24.],
        decay: [1.3, 1.8, 1.5],
        early: 0.5,
        late: 0.45,
        walls: [0.93, 0.8, 0.85, 0.9],
        scatter: 0.,
        diffusion: 0.35,
        motion: 0.05,
        delay: 0.001,
        top: 12000.,
    };
    pub const UNDERWATER: Self = Self {
        size: [16., 6., 16.],
        decay: [2.8, 1.6, 0.5],
        early: 0.15,
        late: 0.55,
        walls: [0.5, 0.5, 0.6, 0.9],
        scatter: 0.7,
        diffusion: 0.9,
        motion: 1.,
        delay: 0.004,
        top: 900.,
    };

    /// The same walls around a place of another size. A larger one also sounds longer.
    pub fn sized(self, size: [f32; 3]) -> Self {
        let size = size.map(|side| if side.is_finite() { side.clamp(1., 200.) } else { 10. });
        let longer = (path(size) / path(self.size)).clamp(0.3, 3.);
        Self { size, decay: self.decay.map(|seconds| seconds * longer), ..self }
    }

    /// The same place with a tail that takes this long, in the middle band.
    pub fn lasting(self, seconds: f32) -> Self {
        let longer = seconds / self.decay[1];
        Self { decay: self.decay.map(|own| own * longer), ..self }
    }

    pub(crate) fn check(&self) -> Result<()> {
        let within = |value: f32, from: f32, to: f32| (from..=to).contains(&value);
        let good = self.size.iter().all(|&side| within(side, 0.5, 500.))
            && self.decay.iter().all(|&seconds| within(seconds, 0.05, 30.))
            && self.walls.iter().all(|&wall| within(wall, 0., 1.))
            && [self.scatter, self.diffusion, self.motion].iter().all(|&part| within(part, 0., 1.))
            && [self.early, self.late].iter().all(|&loud| within(loud, 0., 4.))
            && within(self.delay, 0., LONGEST_DELAY)
            && within(self.top, 20., 100_000.);
        if good {
            return Ok(());
        }
        Err(Fault::new(format!("a reverb that cannot be: {self:?}"))
            .fix("sides of 0.5 to 500 m, decays of 0.05 to 30 s, and parts between 0 and 1"))
    }
}

/// The mean way between two walls, in metres.
fn path([w, h, d]: [f32; 3]) -> f32 {
    2. * w * h * d / (w * h + h * d + w * d)
}

/// The last samples of a signal. One index, which only grows, serves all rings of a unit.
struct Ring(Box<[f32]>);
impl Ring {
    fn new(frames: usize) -> Self {
        Self(vec![0.; frames.max(CHUNK).next_power_of_two()].into())
    }
    #[inline]
    fn get(&self, at: usize) -> f32 {
        self.0[at & (self.0.len() - 1)]
    }
    #[inline]
    fn set(&mut self, at: usize, value: f32) {
        let mask = self.0.len() - 1;
        self.0[at & mask] = value;
    }
}

struct Diffuser {
    ring: Ring,
    length: usize,
}

/// One pole that keeps low tones, for all lines at once.
type Lanes = [f32; LINES];

/// The loss of one way through each line: a gain, more or less of it below 300 Hz and above 3500 Hz.
struct Damp {
    gain: Lanes,
    low: Lanes,
    high: Lanes,
    poles: [f32; 2],
    lows: Lanes,
    highs: Lanes,
}

/// How much a pole lets through at a frequency, as a complex number.
fn pole(k: f32, turn: f32) -> [f32; 2] {
    let (sin, cos) = turn.sin_cos();
    let (re, im) = (1. - (1. - k) * cos, (1. - k) * sin);
    let size = re * re + im * im;
    [k * re / size, -k * im / size]
}

impl Damp {
    fn new(lengths: &[usize; LINES], decay: [f32; 3], rate: f32) -> Self {
        let turn = |hz: f32| TAU * (hz / rate).min(0.4);
        let poles = [300., 3500.].map(|hz| 1. - (-turn(hz)).exp());
        let mut damp = Self {
            gain: [1.; LINES],
            low: [1.; LINES],
            high: [1.; LINES],
            poles,
            lows: [0.; LINES],
            highs: [0.; LINES],
        };
        for (line, &length) in lengths.iter().enumerate() {
            let wanted = decay.map(|seconds| 10f32.powf(-3. * length as f32 / (rate * seconds)));
            let (mut gain, mut low, mut high) = (wanted[1], wanted[0] / wanted[1], wanted[2] / wanted[1]);
            // Each part leaks into the bands of the others. A few rounds make all three exact.
            for _ in 0..16 {
                let there = |hz: f32| {
                    let [a, b] = pole(poles[1], turn(hz));
                    let one = [high + (1. - high) * a, (1. - high) * b];
                    let [c, d] = pole(poles[0], turn(hz));
                    let two = [1. + (low - 1.) * c, (low - 1.) * d];
                    let all = [one[0] * two[0] - one[1] * two[1], one[0] * two[1] + one[1] * two[0]];
                    gain * (all[0] * all[0] + all[1] * all[1]).sqrt()
                };
                let off = [0, 1, 2].map(|band| wanted[band] / there(BANDS[band]).max(1e-9));
                gain *= off[1];
                low = (low * off[0] / off[1]).clamp(0.01, 100.);
                high = (high * off[2] / off[1]).clamp(0.0001, 100.);
            }
            // Never louder than it came, at any frequency.
            let loudest = gain * low.max(1.) * high.max(1.);
            (damp.gain[line], damp.low[line], damp.high[line]) = (gain * (0.9999 / loudest).min(1.), low - 1., high);
        }
        damp
    }
    #[inline]
    fn process(&mut self, x: &mut Lanes) {
        let [slow, fast] = self.poles;
        for i in 0..LINES {
            self.highs[i] += fast * (x[i] - self.highs[i]);
            let y = self.highs[i] + self.high[i] * (x[i] - self.highs[i]);
            self.lows[i] += slow * (y - self.lows[i]);
            x[i] = self.gain[i] * (y + self.low[i] * self.lows[i]);
        }
    }
}

/// Spreads each line over all, and keeps the energy: a Hadamard matrix with its rows in another order.
#[inline]
fn spread(x: &Lanes) -> Lanes {
    #[inline]
    fn half(x: &Lanes) -> Lanes {
        let mut y = [0.; LINES];
        for i in 0..4 {
            let (a, b, c, d) = (x[i], x[i + 4], x[i + 8], x[i + 12]);
            let (e, f, g, h) = (a + b, a - b, c + d, c - d);
            // Turned on its side, so that the second half works on the other direction.
            y[i * 4] = 0.5 * (e + g);
            y[i * 4 + 1] = 0.5 * (f + h);
            y[i * 4 + 2] = 0.5 * (e - g);
            y[i * 4 + 3] = 0.5 * (f - h);
        }
        y
    }
    half(&half(x))
}

/// Signs that are at right angles to each other, so that the ears hear different tails.
const EARS: [[f32; LINES]; 2] = [
    [1., -1., 1., 1., -1., 1., -1., 1., 1., 1., -1., -1., 1., -1., -1., 1.],
    [1., 1., 1., -1., -1., -1., -1., -1., 1., -1., -1., 1., 1., 1., -1., -1.],
];
const FEED: [f32; LINES] =
    [0.25, 0.25, -0.25, 0.25, -0.25, 0.25, 0.25, -0.25, 0.25, -0.25, 0.25, 0.25, 0.25, -0.25, -0.25, -0.25];

#[derive(Clone, Copy, Default)]
struct Tap {
    delay: usize,
    gain: Frame,
}

/// A place that runs. It holds all its memory from the start.
pub(crate) struct Unit {
    chunk: usize,
    at: usize,
    heard: Ring,
    taps: [Tap; TAPS],
    count: usize,
    /// How long the tail waits for the first reflections.
    wait: usize,
    blur: f32,
    diffusers: [Diffuser; 4],
    lines: [Ring; LINES],
    lengths: [usize; LINES],
    damp: Damp,
    /// Frames by which a line is longer at most, over two.
    drift: f32,
    phases: Lanes,
    speeds: Lanes,
    level: f32,
    top: Filter,
    quiet: usize,
    tail: usize,
}

/// The next number that only 1 and itself divide. Delays of such lengths never meet.
fn prime(from: usize) -> usize {
    (from.max(3) | 1..).step_by(2).find(|n| (3..).step_by(2).take_while(|d| d * d <= *n).all(|d| n % d != 0)).unwrap()
}

/// Numbers from 0 to 1 that look like chance, and are the same each time.
fn chance(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*seed >> 8) as f32 / (1 << 24) as f32
}

/// The first reflections: seconds, gain and side of each.
fn reflections(reverb: &Reverb) -> ([(f32, f32, f32); TAPS], usize) {
    let [w, h, d] = reverb.size;
    let [sides, ends, floor, ceiling] = reverb.walls;
    // Two places in the room, none in the middle: from there several walls would answer at once.
    let height = 1.7f32.min(h * 0.6) - h * 0.5;
    let ear = [0.06 * w, height, 0.11 * d];
    let sound = [ear[0] - (0.23 * w).min(6.), height, ear[2] - (0.32 * d).min(6.)];
    // What comes right after the sound only colours it, and says nothing about the place.
    let soon = (path(reverb.size) / SOUND * 0.2).min(0.003);
    let far = |at: [f32; 3]| at.iter().zip(ear).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt();
    let direct = far(sound);
    let mut found = Vec::new();
    for x in -3i32..=3 {
        for y in -3i32..=3 {
            for z in -3i32..=3 {
                let bounces = x.abs() + y.abs() + z.abs();
                if bounces == 0 || bounces > 3 {
                    continue;
                }
                // Behind each wall lies a mirrored room.
                let mirrored = |n: i32, side: f32, at: f32| n as f32 * side + if n % 2 == 0 { at } else { -at };
                let at = [mirrored(x, w, sound[0]), mirrored(y, h, sound[1]), mirrored(z, d, sound[2])];
                let (one, other) = ((y.abs() + 1) / 2, y.abs() / 2);
                let (down, up) = if y < 0 { (one, other) } else { (other, one) };
                let gain = sides.powi(x.abs()) * ends.powi(z.abs()) * floor.powi(down) * ceiling.powi(up);
                let far = far(at);
                let seconds = (far - direct) / SOUND;
                if gain > 0. && (soon..LONGEST_TAP).contains(&seconds) {
                    found.push((seconds, gain * direct / far, (at[0] - ear[0]) / far));
                }
            }
        }
    }
    found.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.total_cmp(&b.0)));
    let mut taps = [(0., 0., 0.); TAPS];
    let scattered = (reverb.scatter * TAPS as f32).round() as usize;
    let flat = found.len().min(TAPS - scattered);
    taps[..flat].copy_from_slice(&found[..flat]);
    let square = |taps: &[(f32, f32, f32)]| taps.iter().map(|tap| tap.1 * tap.1).sum::<f32>();
    // Things in the way: nearer ones are louder, on no side in particular.
    let mut seed = 41;
    let reach = (path(reverb.size) / SOUND * 3.).clamp(0.02, LONGEST_TAP * 0.6);
    for (index, tap) in taps[flat..flat + scattered].iter_mut().enumerate() {
        let part = (index as f32 + chance(&mut seed)) / scattered as f32;
        let sign = if chance(&mut seed) < 0.5 { -1. } else { 1. };
        *tap = (0.004 + part * reach, sign * (1. - 0.8 * part), chance(&mut seed) * 1.8 - 0.9);
    }
    let count = flat + scattered;
    let [one, other] = [square(&taps[..flat]), square(&taps[flat..count])];
    let share = if flat == 0 { 1. } else { reverb.scatter };
    for (index, tap) in taps[..count].iter_mut().enumerate() {
        let (part, all) = if index < flat { (1. - share, one) } else { (share, other) };
        tap.1 *= reverb.early * (part / all.max(1e-12)).sqrt();
    }
    (taps, count)
}

impl Unit {
    pub fn new(reverb: &Reverb, rate: u32) -> Self {
        let per = rate as f32;
        let frames = |seconds: f32| (seconds * per).round() as usize;
        // Lines around the mean way between walls. A long tail needs more of them, or it rings.
        let mean = (path(reverb.size) / SOUND).max(reverb.decay[1] * 0.12 / LINES as f32);
        let mut last = CHUNK.min(frames(0.002)) + 6;
        let lengths = std::array::from_fn(|i| {
            let part = 0.55 * (1.75f32 / 0.55).powf(i as f32 / (LINES - 1) as f32);
            last = prime(frames((mean * part).clamp(0.003, LONGEST_LINE)).max(last + 2));
            last
        });
        let drift = reverb.motion * 0.0002 * per;
        let damp = Damp::new(&lengths, reverb.decay, per);
        let kept = lengths.iter().map(|&length| 10f32.powf(-6. * length as f32 / (per * reverb.decay[1]))).sum::<f32>()
            / LINES as f32;
        let small = (mean / 0.03).clamp(0.3, 1.2);
        let diffusers = [0.00477, 0.00359, 0.01273, 0.00931].map(|seconds| {
            let length = prime(frames(seconds * small).max(5));
            Diffuser { ring: Ring::new(length + CHUNK), length }
        });
        let shortest = diffusers.iter().map(|d| d.length).chain(lengths).min().expect("there are lines");
        let (list, count) = reflections(reverb);
        let taps = list.map(|(seconds, gain, side)| Tap {
            delay: frames(seconds),
            gain: [gain * ((1. - side) * 0.5).max(0.).sqrt(), gain * ((1. + side) * 0.5).max(0.).sqrt()],
        });
        let mut top = Filter::default();
        top.configure(Coeff::low(rate, LowPass { cutoff_hz: reverb.top, ..LowPass::default() }), 0);
        let mut seed = 7;
        let longest = reverb.decay.iter().copied().fold(0., f32::max);
        Self {
            chunk: CHUNK.min(shortest - 3).max(1),
            at: 0,
            heard: Ring::new(frames(LONGEST_TAP.max(LONGEST_DELAY)) + CHUNK + 1),
            taps,
            count,
            wait: frames(reverb.delay),
            blur: 0.72 * reverb.diffusion,
            diffusers,
            lines: lengths.map(|length| Ring::new(length + (2. * drift) as usize + CHUNK + 4)),
            lengths,
            damp,
            drift,
            phases: std::array::from_fn(|_| chance(&mut seed) * 2. - 1.),
            speeds: std::array::from_fn(|i| 2. * (0.31 + 0.053 * i as f32) / per),
            // As much energy comes out as `late` says, for both ears together.
            level: reverb.late * ((1. - kept) * 0.5).sqrt(),
            top,
            quiet: usize::MAX,
            // 72 dB down. What is left in the lines then stands still, and goes on with the next sound.
            tail: frames(longest * 1.2 + 0.8),
        }
    }

    /// Replaces `out` with what comes back of `input`.
    pub fn process(&mut self, input: &[f32], out: &mut [Frame]) {
        for (input, out) in input.chunks(self.chunk).zip(out.chunks_mut(self.chunk)) {
            self.quiet = if input.iter().all(|&x| x == 0.) { self.quiet.saturating_add(input.len()) } else { 0 };
            if self.quiet > self.tail {
                out.fill([0.; 2]);
            } else {
                self.run(input, out);
            }
        }
    }

    /// At most `chunk` frames, so that whatever is read has been written before.
    fn run(&mut self, input: &[f32], out: &mut [Frame]) {
        let (at, n) = (self.at, input.len());
        for (i, &x) in input.iter().enumerate() {
            self.heard.set(at + i, x);
        }
        out.fill([0.; 2]);
        for tap in &self.taps[..self.count] {
            for (i, out) in out.iter_mut().enumerate() {
                let x = self.heard.get((at + i).wrapping_sub(tap.delay));
                out[0] += x * tap.gain[0];
                out[1] += x * tap.gain[1];
            }
        }
        let mut fed = [0.; CHUNK];
        for (i, x) in fed[..n].iter_mut().enumerate() {
            *x = self.heard.get((at + i).wrapping_sub(self.wait));
        }
        for Diffuser { ring, length } in &mut self.diffusers {
            for (i, x) in fed[..n].iter_mut().enumerate() {
                let old = ring.get((at + i).wrapping_sub(*length));
                let new = *x + self.blur * old;
                ring.set(at + i, new);
                *x = old - self.blur * new;
            }
        }
        let mut lanes = [[0.; LINES]; CHUNK];
        for (line, ring) in self.lines.iter().enumerate() {
            let start = at.wrapping_sub(self.lengths[line]);
            if self.drift == 0. {
                for (i, lanes) in lanes[..n].iter_mut().enumerate() {
                    lanes[line] = ring.get(start.wrapping_add(i));
                }
                continue;
            }
            let mut phase = self.phases[line];
            for (i, lanes) in lanes[..n].iter_mut().enumerate() {
                // A parabola is near enough to a sine.
                let later = self.drift * (1. + 4. * phase * (1. - phase.abs()));
                phase += self.speeds[line];
                if phase >= 1. {
                    phase -= 2.;
                }
                let whole = later as usize;
                let t = later - whole as f32;
                let from = start.wrapping_add(i).wrapping_sub(whole);
                let [a, b, c, d] = [1, 0, usize::MAX, usize::MAX - 1].map(|step| ring.get(from.wrapping_add(step)));
                // Between b and c, with a curve through all four.
                let bend = 1.5 * (b - c) + 0.5 * (d - a);
                lanes[line] = ((bend * t + a - 2.5 * b + 2. * c - 0.5 * d) * t + 0.5 * (c - a)) * t + b;
            }
            self.phases[line] = phase;
        }
        for (i, (lanes, out)) in lanes[..n].iter_mut().zip(out.iter_mut()).enumerate() {
            let mut ears = [0.; 2];
            for (ear, signs) in ears.iter_mut().zip(&EARS) {
                *ear = lanes.iter().zip(signs).map(|(x, sign)| x * sign).sum();
            }
            *out = self.top.process([out[0] + self.level * ears[0], out[1] + self.level * ears[1]]);
            self.damp.process(lanes);
            let mixed = spread(lanes);
            for (line, ring) in self.lines.iter_mut().enumerate() {
                ring.set(at + i, mixed[line] + FEED[line] * fed[i]);
            }
        }
        self.at = at.wrapping_add(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const ALL: [(&str, Reverb); 8] = [
        ("small room", Reverb::SMALL_ROOM),
        ("hall", Reverb::HALL),
        ("cave", Reverb::CAVE),
        ("cathedral", Reverb::CATHEDRAL),
        ("forest", Reverb::FOREST),
        ("street", Reverb::STREET),
        ("metal corridor", Reverb::METAL_CORRIDOR),
        ("underwater", Reverb::UNDERWATER),
    ];

    fn answer(reverb: &Reverb, rate: u32, seconds: f32, split: usize) -> Vec<Frame> {
        let mut unit = Unit::new(reverb, rate);
        let mut input = vec![0.; (seconds * rate as f32) as usize];
        input[0] = 1.;
        let mut out = vec![[0.; 2]; input.len()];
        for (input, out) in input.chunks(split).zip(out.chunks_mut(split)) {
            unit.process(input, out);
        }
        out
    }

    /// Only what lies around a frequency.
    fn band(frames: &[Frame], rate: u32, hz: f32) -> Vec<Frame> {
        let turn = f64::from(TAU * hz / rate as f32);
        let alpha = turn.sin() / 2.8;
        let whole = 1. + alpha;
        let coeff = [alpha / whole, 0., -alpha / whole, 2. * turn.cos() / whole, (alpha - 1.) / whole];
        let mut out = frames.to_vec();
        for _ in 0..2 {
            let mut past = [[0f64; 2]; 4];
            for frame in &mut out {
                let x = frame.map(f64::from);
                let y = [0, 1]
                    .map(|i| coeff[0] * x[i] + coeff[2] * past[1][i] + coeff[3] * past[2][i] + coeff[4] * past[3][i]);
                past = [x, past[0], y, past[2]];
                *frame = y.map(|y| y as f32);
            }
        }
        out
    }

    /// One ear, with its fall taken out, so that a window has the same loudness everywhere.
    fn sound_of(frames: &[Frame]) -> Vec<f64> {
        let step = 480;
        let parts = frames.chunks(step).flat_map(|part| {
            let loud = (energy(part) / part.len() as f64).sqrt().max(1e-12);
            part.iter().map(move |frame| f64::from(frame[0]) / loud)
        });
        parts.collect()
    }

    fn energy(frames: &[Frame]) -> f64 {
        frames.iter().flatten().map(|&x| f64::from(x) * f64::from(x)).sum()
    }

    /// Seconds for 60 dB, from the slope between 5 and 30 dB below the start (Schroeder).
    fn falls_in(frames: &[Frame], rate: u32) -> f32 {
        let mut left = energy(frames);
        let whole = left;
        let (mut from, mut to) = (None, None);
        for (index, frame) in frames.iter().enumerate() {
            let level = 10. * (left / whole).max(1e-30).log10();
            if level < -5. && from.is_none() {
                from = Some(index);
            }
            if level < -30. && to.is_none() {
                to = Some(index);
            }
            left -= energy(std::slice::from_ref(frame));
        }
        (to.unwrap() - from.unwrap()) as f32 / rate as f32 * 60. / 25.
    }

    /// The tail alone, since the first reflections of a dry place would bend the slope.
    fn tail(reverb: Reverb) -> Reverb {
        Reverb { early: 0., top: 100_000., ..reverb }
    }

    #[test]
    fn each_band_falls_in_its_time() {
        for (name, reverb) in ALL {
            let longest = reverb.decay.iter().copied().fold(0., f32::max);
            let out = answer(&tail(reverb), 48000, longest * 1.4 + 0.5, 512);
            let mut said = format!("{name:15}");
            for (hz, wanted) in BANDS.into_iter().zip(reverb.decay) {
                let found = falls_in(&band(&out, 48000, hz), 48000);
                said += &format!(" {hz:>5} Hz {found:.2} s ({wanted:.2})");
                assert!((found / wanted - 1.).abs() < 0.2, "{name}, {hz} Hz: {found} s and not {wanted} s");
            }
            eprintln!("{said}");
        }
    }

    #[test]
    fn the_echo_is_as_loud_as_it_says_and_differs_between_the_ears() {
        for (name, reverb) in ALL {
            let sound = energy(&band(&answer(&tail(reverb), 48000, reverb.decay[1] * 1.5 + 0.3, 512), 48000, 1000.));
            let mut one = vec![[0.; 2]; 48000];
            one[0] = [1., 0.];
            let itself = energy(&band(&one, 48000, 1000.));
            let late = (sound / itself).sqrt() as f32;
            assert!((0.7..1.4).contains(&(late / reverb.late)), "{name}: {late} and not {}", reverb.late);
            let first = answer(&Reverb { late: 0., top: 100_000., ..reverb }, 48000, 0.6, 512);
            let early = energy(&first).sqrt() as f32;
            assert!((0.9..1.1).contains(&(early / reverb.early)), "{name}: {early} and not {}", reverb.early);
            let out = answer(&reverb, 48000, 1., 512);
            let both: f64 = out[4800..].iter().map(|f| f64::from(f[0]) * f64::from(f[1])).sum();
            let alike = both / (energy(&out[4800..]) / 2.);
            assert!(alike.abs() < 0.35, "{name}: the ears hear the same, {alike}");
            // Single echoes stick out of a tail. When there are enough, it is like noise: 3.
            let part: Vec<f64> = sound_of(&out[7200..16800]);
            let square = part.iter().map(|x| x * x).sum::<f64>() / part.len() as f64;
            let peaks = part.iter().map(|x| x.powi(4)).sum::<f64>() / part.len() as f64 / (square * square);
            eprintln!("{name:15} tail {late:.2} early {early:.2} ears {alike:+.2} density {peaks:.1}");
            if !["small room", "forest", "street", "metal corridor"].contains(&name) {
                assert!(peaks < 5.5, "{name}: single echoes in the tail, {peaks}");
            }
        }
    }

    #[test]
    fn no_tone_grows_and_no_rate_breaks_it() {
        for (name, reverb) in ALL {
            for rate in [8000, 11025, 44100, 48000, 96000, 192000] {
                let seconds = reverb.decay.iter().copied().fold(0., f32::max) * 1.3;
                let out = answer(&reverb, rate, seconds.min(4.), 480);
                assert!(out.iter().flatten().all(|x| x.is_finite() && x.abs() < 1.), "{name} at {rate} Hz");
                let half = out.len() / 2;
                assert!(energy(&out[half..]) < energy(&out[..half]) * 0.1, "{name} at {rate} Hz does not fall");
            }
        }
    }

    #[test]
    fn it_does_not_depend_on_how_the_callback_is_split() {
        let whole = answer(&Reverb::CAVE, 48000, 0.5, 512);
        for split in [1, 7, 33, 480] {
            assert_eq!(answer(&Reverb::CAVE, 48000, 0.5, split), whole, "{split}");
        }
    }

    #[test]
    fn a_larger_place_answers_later_and_longer() {
        let middle = |reverb: &Reverb| {
            let out = answer(&Reverb { late: 0., scatter: 0., ..*reverb }, 48000, 0.6, 512);
            let late: f64 = out.iter().enumerate().map(|(i, frame)| i as f64 * energy(&[*frame])).sum();
            late / energy(&out) / 48.
        };
        let (small, large) = (Reverb::HALL.sized([8., 4., 10.]), Reverb::HALL.sized([60., 25., 90.]));
        let (near, far) = (middle(&small), middle(&large));
        eprintln!("first reflections after {near:.0} ms in a small hall, {far:.0} ms in a large one");
        assert!(near * 2. < far);
        assert!(small.decay[1] < Reverb::HALL.decay[1] && Reverb::HALL.decay[1] < large.decay[1]);
        assert_eq!(large.lasting(1.5).decay[1], 1.5);
    }
}
