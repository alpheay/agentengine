use crate::Frame;
use agentengine_core::{Basis, Vec3};

pub fn db_to_linear(db: f32) -> f32 {
    (db * std::f32::consts::LN_10 / 20.).exp()
}

pub fn linear_to_db(gain: f32) -> f32 {
    20. * gain.ln() / std::f32::consts::LN_10
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Listener {
    pub position: Vec3,
    /// Orthonormal, with the local X axis pointing right and -Z forward.
    pub basis: Basis,
}

#[derive(Clone, Copy, Default, Debug)]
pub enum Attenuation {
    #[default]
    Inverse,
    InverseSquare,
    Logarithmic,
    Disabled,
}
#[derive(Clone, Copy, Debug)]
pub struct Spatial {
    pub position: Vec3,
    pub model: Attenuation,
    pub max_db: f32,
    pub unit_size: f32,
    pub max_distance: f32,
    pub panning_strength: f32,
    pub filter_db: f32,
    pub cutoff_hz: f32,
}
impl Default for Spatial {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            model: Attenuation::Inverse,
            max_db: 3.,
            unit_size: 10.,
            max_distance: 0.,
            panning_strength: 1.,
            filter_db: -24.,
            cutoff_hz: 5000.,
        }
    }
}

impl Spatial {
    /// Godot 4.6.3 AudioStreamPlayer3D stereo panning. Elevation affects
    /// attenuation but is discarded before taking the horizontal cosine.
    pub fn gains(self, listener: Listener, volume_db: f32) -> (Frame, f32) {
        let offset = self.position - listener.position;
        let [a, b, c] = listener.basis.rows;
        let local = a * offset.x() + b * offset.y() + c * offset.z();
        let dist = (local.x * local.x + local.y * local.y + local.z * local.z).sqrt();
        let d = dist / self.unit_size.max(0.00001);
        let att = match self.model {
            Attenuation::Inverse => -linear_to_db(d + 0.00001),
            Attenuation::InverseSquare => -linear_to_db(d * d + 0.00001),
            Attenuation::Logarithmic => -20. * (d + 0.00001).ln(),
            Attenuation::Disabled => 0.,
        };
        let mut gain = db_to_linear((att + volume_db).min(self.max_db));
        if self.max_distance > 0. {
            gain *= (1. - dist / self.max_distance).max(0.);
        }
        let shelf = db_to_linear((1. - gain.min(1.)) * self.filter_db);
        let radius = (local.x * local.x + local.z * local.z).sqrt();
        let cos = if radius == 0. { 0. } else { (local.x as f64 / radius as f64).clamp(-1., 1.) };
        let g = (1. - self.panning_strength as f64 * 0.5).powi(2).clamp(0., 1.);
        let pan = cos * (1. - g) / (1. + g);
        ([gain * ((1. - pan) / 2.).sqrt() as f32, gain * ((1. + pan) / 2.).sqrt() as f32], shelf)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LowPass {
    pub cutoff_hz: f32,
    pub resonance: f32,
    /// One biquad per 6 dB setting in AudioEffectLowPassFilter.
    pub stages: u8,
}
impl Default for LowPass {
    fn default() -> Self {
        Self { cutoff_hz: 2000., resonance: 0.5, stages: 1 }
    }
}

fn angles(rate: u32, hz: f32) -> (f64, f64) {
    // Both biquads need positive damping. Leave room below Nyquist even
    // on a headset, while keeping the entire 20 kHz range at 44.1 kHz.
    let rate = f64::from(rate);
    let cutoff = f64::from(hz).max(1.).min(0.475 * rate);
    (std::f64::consts::TAU * cutoff / rate).sin_cos()
}

// AudioFilterSW uses double coefficients with single-precision delay lines.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Coeff([f64; 5]);
impl Coeff {
    /// Changes nothing.
    pub const SAME: Self = Self([1., 0., 0., 0., 0.]);
    pub fn low(rate: u32, low: LowPass) -> Self {
        let (s, c) = angles(rate, low.cutoff_hz);
        let mut q = low.resonance as f64;
        if q <= 0. {
            q = 0.0001;
        }
        if q > 1. {
            q = q.powf(1. / low.stages.clamp(1, 4) as f64);
        }
        let alpha = s / (2. * q);
        let b = (1. - c) * 0.5;
        Self([b, 2. * b, b, 2. * c, alpha - 1.].map(|v| v / (1. + alpha)))
    }
    pub fn shelf(rate: u32, hz: f32, gain: f32) -> Self {
        let (s, c) = angles(rate, hz);
        let g = (gain as f64).max(0.001);
        let (a, b, t) = (g + 1., g - 1., g.sqrt() * s);
        Self(
            [g * (a + b * c + t), -2. * g * (b + a * c), g * (a + b * c - t), -2. * (b - a * c), -(a - b * c - t)]
                .map(|v| v / (a - b * c + t)),
        )
    }
}

#[derive(Default)]
pub(crate) struct Filter {
    history: [Frame; 4],
    coeff: Coeff,
    target: Coeff,
    step: Coeff,
    left: u32,
}
impl Filter {
    pub fn configure(&mut self, coeff: Coeff, ramp: u32) {
        if self.target == coeff {
            return;
        }
        self.target = coeff;
        self.left = ramp;
        if ramp == 0 {
            self.coeff = coeff;
        } else {
            self.step = Coeff(std::array::from_fn(|i| (coeff.0[i] - self.coeff.0[i]) / ramp as f64));
        }
    }
    #[inline]
    pub fn process(&mut self, frame: Frame) -> Frame {
        let [x1, x2, y1, y2] = self.history;
        let [b0, b1, b2, a1, a2] = self.coeff.0;
        let y = std::array::from_fn(|i| {
            let sample =
                (frame[i] as f64 * b0 + x1[i] as f64 * b1 + x2[i] as f64 * b2 + y1[i] as f64 * a1 + y2[i] as f64 * a2)
                    as f32;
            if sample.is_subnormal() { 0. } else { sample }
        });
        self.history = [frame, x1, y, y1];
        if self.left > 0 {
            self.left -= 1;
            for i in 0..5 {
                self.coeff.0[i] += self.step.0[i];
            }
            if self.left == 0 {
                self.coeff = self.target;
            }
        }
        y
    }
}
