//! What lies between a sound and the ear. It is set for each play, while it runs, without a command.
use crate::{LowPass, dsp::Coeff, dsp::db_to_linear};

/// The way of a sound to the ear, and which places answer it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Air {
    /// 0: nothing in between. 1: a thick wall, which takes 14 dB, and nearly all above 450 Hz.
    pub wall: f32,
    /// How much of the sound each of the two rooms gets, 0 to 1. See [`Controller::room`](crate::Controller::room).
    pub rooms: [f32; 2],
}

const PARTS: f32 = 65535.;

impl Air {
    /// Three numbers in one word, so that the callback never sees half a change.
    pub(crate) fn pack(self) -> u64 {
        let part = |value: f32| (value.clamp(0., 1.) * PARTS).round() as u64;
        part(self.wall) | part(self.rooms[0]) << 16 | part(self.rooms[1]) << 32
    }
    pub(crate) fn unpack(bits: u64) -> Self {
        let part = |shift: u32| (bits >> shift & 0xffff) as f32 / PARTS;
        Self { wall: part(0), rooms: [part(16), part(32)] }
    }
    pub(crate) fn good(&self) -> bool {
        [self.wall, self.rooms[0], self.rooms[1]].iter().all(|part| (0. ..=1.).contains(part))
    }
    /// How loud it still is.
    pub(crate) fn gain(&self) -> f32 {
        if self.wall == 0. { 1. } else { db_to_linear(-14. * self.wall) }
    }
    /// What is left of the high tones. Nothing in between changes no bit.
    pub(crate) fn filter(&self, rate: u32) -> Coeff {
        if self.wall == 0. {
            return Coeff::SAME;
        }
        let cutoff_hz = 16000. * (450f32 / 16000.).powf(self.wall);
        Coeff::low(rate, LowPass { cutoff_hz, ..LowPass::default() })
    }
}
