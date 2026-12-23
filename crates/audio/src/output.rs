use crate::{Frame, Mixer};
use cpal::{
    Device, DeviceId, FromSample, SampleFormat, SizedSample, Stream, StreamConfig, SupportedStreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// Call advance from presentation. A live device advances on its own clock.
/// Without one, the same frame budget advances playback silently.
pub trait Output {
    fn rate(&self) -> u32;
    fn advance(&mut self, frames: usize);
}
pub struct Silent(pub Mixer);
impl Output for Silent {
    fn rate(&self) -> u32 {
        self.0.rate
    }
    fn advance(&mut self, frames: usize) {
        discard(&mut self.0, frames)
    }
}
fn discard(m: &mut Mixer, mut frames: usize) {
    let mut samples = [[0.; 2]; 512];
    while frames > 0 {
        let n = frames.min(samples.len());
        m.mix(&mut samples[..n]);
        frames -= n;
    }
}

pub struct Offline {
    mixer: Mixer,
    pub frames: Vec<Frame>,
}
impl Offline {
    pub fn new(mixer: Mixer) -> Self {
        Self { mixer, frames: Vec::new() }
    }
}
impl Output for Offline {
    fn rate(&self) -> u32 {
        self.mixer.rate
    }
    fn advance(&mut self, frames: usize) {
        let n = self.frames.len();
        self.frames.resize(n + frames, [0.; 2]);
        self.mixer.offline(&mut self.frames[n..]);
    }
}

// The callback borrows ownership for the lifetime of a device. Even if
// stream creation fails, dropping the closure sends the transport back.
struct Loan {
    mixer: Option<Mixer>,
    back: Producer<Mixer>,
}
impl Drop for Loan {
    fn drop(&mut self) {
        if let Some(mixer) = self.mixer.take() {
            let _ = self.back.push(mixer);
        }
    }
}
impl Loan {
    fn write<T: SizedSample + FromSample<f32>>(&mut self, samples: &mut [T], channels: usize) {
        let Some(mixer) = &mut self.mixer else { return };
        let mut scratch = [[0.; 2]; 512];
        for block in samples.chunks_mut(channels * 512) {
            let n = block.len() / channels;
            mixer.mix(&mut scratch[..n]);
            for (out, &[l, r]) in block.chunks_exact_mut(channels).zip(scratch.iter()) {
                if channels == 1 {
                    out[0] = T::from_sample(((l + r) * 0.5).clamp(-1., 1.));
                } else {
                    out[0] = T::from_sample(l.clamp(-1., 1.));
                    out[1] = T::from_sample(r.clamp(-1., 1.));
                    out[2..].fill(T::EQUILIBRIUM);
                }
            }
        }
    }
}

/// The sound device of the computer. Tests of a game should use [`Silent`] or [`Offline`] instead.
pub struct Cpal {
    local: Option<Mixer>,
    receiver: Option<Consumer<Mixer>>,
    stream: Option<Stream>,
    signature: Option<(DeviceId, SupportedStreamConfig)>,
    rate: u32,
    failed: Arc<AtomicBool>,
    next: Instant,
    silent: bool,
}
impl Cpal {
    pub fn new(mixer: Mixer) -> Self {
        let mut this = Self {
            rate: mixer.rate,
            local: Some(mixer),
            receiver: None,
            stream: None,
            signature: None,
            failed: Arc::default(),
            next: Instant::now(),
            silent: cfg!(test),
        };
        this.advance(0);
        this
    }
    pub fn connected(&self) -> bool {
        self.stream.is_some()
    }
    fn reclaim(&mut self) {
        if let Some(rx) = &mut self.receiver
            && let Ok(mixer) = rx.pop()
        {
            self.local = Some(mixer);
            self.receiver = None;
        }
    }
    fn refresh(&mut self, failed: bool) {
        self.next = Instant::now() + Duration::from_secs(2);
        let device = cpal::default_host().default_output_device();
        let signature = device.as_ref().and_then(|d| Some((d.id().ok()?, d.default_output_config().ok()?)));
        if !failed && self.connected() && signature == self.signature {
            return;
        }
        self.stream = None;
        self.signature = None;
        self.reclaim();
        let (Some(device), Some((id, config))) = (device, signature) else {
            return;
        };
        let Some(mut mixer) = self.local.take() else {
            return;
        };
        let (back, rx) = RingBuffer::new(1);
        self.receiver = Some(rx);
        self.rate = config.sample_rate();
        mixer.rate = self.rate;
        let loan = Loan { mixer: Some(mixer), back };
        self.failed = Arc::default();
        let error = self.failed.clone();
        let stream = match config.sample_format() {
            SampleFormat::F32 => open::<f32>(&device, config.into(), loan, error),
            SampleFormat::I16 => open::<i16>(&device, config.into(), loan, error),
            SampleFormat::U16 => open::<u16>(&device, config.into(), loan, error),
            SampleFormat::I32 => open::<i32>(&device, config.into(), loan, error),
            SampleFormat::F64 => open::<f64>(&device, config.into(), loan, error),
            _ => None,
        };
        if let Some(stream) = stream
            && stream.play().is_ok()
        {
            self.signature = Some((id, config));
            self.stream = Some(stream);
        }
    }
}
fn open<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    mut loan: Loan,
    failed: Arc<AtomicBool>,
) -> Option<Stream> {
    let channels = config.channels as usize;
    if channels == 0 {
        return None;
    }
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| loan.write(data, channels),
            move |e| {
                if !matches!(e.kind(), cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied) {
                    failed.store(true, Ordering::Release);
                }
            },
            None,
        )
        .ok()
}
impl Output for Cpal {
    fn rate(&self) -> u32 {
        self.rate
    }
    fn advance(&mut self, frames: usize) {
        let failed = self.failed.swap(false, Ordering::AcqRel);
        if !self.silent && (failed || Instant::now() >= self.next) {
            self.refresh(failed);
        }
        if self.stream.is_none() {
            self.reclaim();
            if let Some(mixer) = &mut self.local {
                discard(mixer, frames);
            }
        }
    }
}

#[test]
fn callback_returns_transport() {
    let (mut control, mixer) = Mixer::new(48000);
    let (back, mut rx) = RingBuffer::new(1);
    let mut loan = Loan { mixer: Some(mixer), back };
    let handle =
        control.play(Default::default(), crate::Clip::generated(48000, vec![[0.5; 2]; 4096]).unwrap()).unwrap();
    let mut out = [0i16; 4096];
    loan.write(&mut out, 4);
    assert!(out[4092] > 16000);
    assert_eq!(out[4095], 0);
    drop(loan);
    let mut fallback = Cpal::new(rx.pop().unwrap());
    assert!(!fallback.connected());
    fallback.advance(512);
    assert_eq!(handle.position(), Some(1536. / 48000.));
}
