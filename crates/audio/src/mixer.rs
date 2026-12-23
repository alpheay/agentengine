use crate::{
    Frame, Listener, LowPass, Source, Spatial, db_to_linear,
    dsp::{Coeff, Filter},
    source::Cursor,
};
use agentengine_core::{Fault, Result};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

const VOICES: usize = 256;
const COMMANDS: usize = 1024;
const BLOCK: usize = 512;
pub const BUSES: usize = 16;

#[derive(Clone, Copy, Debug)]
pub struct Player {
    /// Concurrent plays with the same id share controls and a voice limit.
    pub id: u32,
    pub polyphony: usize,
    /// Per-play offset in seconds. Updates leave running voices in place.
    pub start_seconds: Option<f64>,
    pub volume_db: f32,
    pub pitch: f32,
    pub bus: usize,
    pub spatial: Option<Spatial>,
}
impl Default for Player {
    fn default() -> Self {
        Self { id: 0, polyphony: 1, start_seconds: None, volume_db: 0., pitch: 1., bus: 0, spatial: None }
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Bus {
    pub volume_db: f32,
    pub mute: bool,
    /// Destination must have a lower index. Zero is master.
    pub send: usize,
    pub filter: Option<LowPass>,
}

#[derive(Clone)]
pub struct Playback {
    position: Arc<AtomicU64>,
    duration: f64,
}
impl Playback {
    /// Source length in seconds at the original pitch, before any looping.
    pub fn duration(&self) -> f64 {
        self.duration
    }
    pub fn playing(&self) -> bool {
        self.position.load(Ordering::Relaxed) != u64::MAX
    }
    pub fn position(&self) -> Option<f64> {
        let bits = self.position.load(Ordering::Relaxed);
        (bits != u64::MAX).then(|| f64::from_bits(bits))
    }
}

enum Command {
    Play(Box<Voice>),
    Update(Player),
    Stop(u32),
    Pause(u32, bool),
    Seek(u32, f64),
    Listen(Listener),
    Bus(usize, Bus),
}

/// Single producer. Resources returned by the callback are destroyed here.
pub struct Controller {
    queue: Producer<Command>,
    returned: Consumer<Box<Voice>>,
    outstanding: usize,
}

fn full() -> Fault {
    Fault::new("Audio command queue full").fix("Retry next frame")
}
fn validate(p: Player) -> Result<()> {
    if p.bus >= BUSES
        || p.polyphony == 0
        || p.start_seconds.is_some_and(|t| !t.is_finite() || t < 0.)
        || !p.pitch.is_finite()
        || p.pitch <= 0.
        || !valid_volume(p.volume_db)
        || p.spatial.is_some_and(|s| {
            !s.position.is_finite()
                || !s.cutoff_hz.is_finite()
                || !s.filter_db.is_finite()
                || s.filter_db > 0.
                || !s.panning_strength.is_finite()
                || !s.max_distance.is_finite()
                || !s.unit_size.is_finite()
                || s.unit_size <= 0.
                || !valid_volume(s.max_db)
        })
    {
        return Err(Fault::new("Invalid audio player settings"));
    }
    Ok(())
}

fn valid_volume(v: f32) -> bool {
    v <= 80.
}

impl Controller {
    pub fn collect(&mut self) {
        while self.returned.pop().is_ok() {
            self.outstanding -= 1;
        }
    }
    fn send(&mut self, cmd: Command) -> Result<()> {
        self.collect();
        self.queue.push(cmd).map_err(|_| full())
    }
    pub fn play(&mut self, player: Player, source: impl Into<Source>) -> Result<Playback> {
        let mut handles = self.play_together([(player, source.into())])?;
        Ok(handles.remove(0))
    }

    /// Publish all voices in one SPSC commit. Use for the four score stems.
    pub fn play_together(&mut self, group: impl IntoIterator<Item = (Player, Source)>) -> Result<Vec<Playback>> {
        self.collect();
        let mut handles = Vec::new();
        let mut commands = Vec::new();
        for (player, mut source) in group {
            validate(player)?;
            if self.outstanding + commands.len() >= COMMANDS {
                return Err(full());
            }
            let cursor = source.start(player.start_seconds);
            let handle = Playback {
                position: Arc::new(AtomicU64::new(cursor.position(source.rate).to_bits())),
                duration: source.duration(),
            };
            commands.push(Command::Play(Box::new(Voice {
                player,
                source,
                handle: handle.clone(),
                cursor,
                gain: Ramp::default(),
                shelf: Filter::default(),
                stopping: false,
                paused: false,
                first: true,
            })));
            handles.push(handle);
        }
        if !commands.is_empty() {
            let chunk = self.queue.write_chunk_uninit(commands.len()).map_err(|_| full())?;
            self.outstanding += chunk.fill_from_iter(commands);
        }
        Ok(handles)
    }
    pub fn update(&mut self, player: Player) -> Result<()> {
        validate(player)?;
        self.send(Command::Update(player))
    }
    pub fn pause(&mut self, id: u32, paused: bool) -> Result<()> {
        self.send(Command::Pause(id, paused))
    }
    pub fn stop(&mut self, id: u32) -> Result<()> {
        self.send(Command::Stop(id))
    }
    pub fn seek(&mut self, id: u32, seconds: f64) -> Result<()> {
        self.seek_together(&[id], seconds)
    }
    /// Commit all stem seeks at once, so a callback cannot split them.
    pub fn seek_together(&mut self, ids: &[u32], seconds: f64) -> Result<()> {
        if !seconds.is_finite() {
            return Err(Fault::new("Invalid playback time"));
        }
        self.collect();
        if !ids.is_empty() {
            let chunk = self.queue.write_chunk_uninit(ids.len()).map_err(|_| full())?;
            chunk.fill_from_iter(ids.iter().map(|&id| Command::Seek(id, seconds.max(0.))));
        }
        Ok(())
    }
    pub fn listener(&mut self, listener: Listener) -> Result<()> {
        if !listener.position.is_finite() || listener.basis.rows.iter().any(|v| !v.is_finite()) {
            return Err(Fault::new("Invalid listener transform"));
        }
        self.send(Command::Listen(listener))
    }
    pub fn bus(&mut self, index: usize, bus: Bus) -> Result<()> {
        if index >= BUSES
            || bus.send >= index.max(1)
            || !valid_volume(bus.volume_db)
            || bus
                .filter
                .is_some_and(|f| !(1..=4).contains(&f.stages) || !f.cutoff_hz.is_finite() || !f.resonance.is_finite())
        {
            return Err(Fault::new("Invalid audio bus or cyclic send"));
        }
        self.send(Command::Bus(index, bus))
    }
}

#[derive(Default)]
struct Ramp {
    value: Frame,
    target: Frame,
    step: Frame,
    left: usize,
}
impl Ramp {
    fn to(&mut self, target: Frame) {
        if self.target == target {
            return;
        }
        self.target = target;
        self.left = BLOCK;
        self.step = std::array::from_fn(|i| (target[i] - self.value[i]) / BLOCK as f32);
    }
    #[inline]
    fn next(&mut self) -> Frame {
        let value = self.value;
        if self.left != 0 {
            self.left -= 1;
            self.value[0] += self.step[0];
            self.value[1] += self.step[1];
            if self.left == 0 {
                self.value = self.target;
            }
        }
        value
    }
}
struct Voice {
    player: Player,
    source: Source,
    handle: Playback,
    cursor: Cursor,
    gain: Ramp,
    shelf: Filter,
    stopping: bool,
    paused: bool,
    first: bool,
}
impl Voice {
    fn stop(&mut self) {
        self.stopping = true;
        self.gain.to([0.; 2]);
    }
    fn mix(&mut self, output: &mut [Frame], rate: u32, listener: Listener) -> bool {
        if self.paused && self.gain.left == 0 {
            return !self.stopping;
        }
        let p = self.player;
        if !self.stopping && !self.paused {
            if let Some(spatial) = p.spatial {
                let (gain, shelf) = spatial.gains(listener, p.volume_db);
                self.gain.to(gain);
                self.shelf.configure(Coeff::shelf(rate, spatial.cutoff_hz, shelf), BLOCK as u32);
            } else {
                self.gain.to([db_to_linear(p.volume_db); 2]);
            }
        }
        if self.first {
            // Preserve the attack. Godot seeds volume with the first target,
            // but starts the high shelf during its 64 silent lookahead frames.
            self.first = false;
            self.gain.value = self.gain.target;
            self.gain.left = 0;
            if p.spatial.is_some() {
                for _ in 0..64 {
                    self.shelf.process([0.; 2]);
                }
            }
        }
        let step = Cursor::step(self.source.rate, p.pitch, rate);
        for out in output {
            if (self.stopping || self.paused) && self.gain.left == 0 {
                break;
            }
            let Some(frame) = self.cursor.sample(&mut self.source, step) else {
                return false;
            };
            let gain = self.gain.next();
            let mut value = [frame[0] * gain[0], frame[1] * gain[1]];
            if p.spatial.is_some() {
                value = self.shelf.process(value);
            }
            out[0] += value[0];
            out[1] += value[1];
        }
        self.handle.position.store(self.cursor.position(self.source.rate).to_bits(), Ordering::Relaxed);
        !(self.stopping && self.gain.left == 0)
    }
}

struct Channel {
    bus: Bus,
    gain: Ramp,
    filters: [Filter; 4],
    frames: [Frame; BLOCK],
}
impl Default for Channel {
    fn default() -> Self {
        Self {
            bus: Bus::default(),
            gain: Ramp { value: [1.; 2], target: [1.; 2], ..Ramp::default() },
            filters: Default::default(),
            frames: [[0.; 2]; BLOCK],
        }
    }
}
impl Channel {
    fn process(&mut self, n: usize, rate: u32) {
        let stages = if let Some(filter) = self.bus.filter {
            let coeff = Coeff::low(rate, filter);
            for f in &mut self.filters[..filter.stages as usize] {
                f.configure(coeff, 0);
            }
            filter.stages as usize
        } else {
            0
        };
        for frame in &mut self.frames[..n] {
            for f in &mut self.filters[..stages] {
                *frame = f.process(*frame);
            }
            let gain = self.gain.next()[0];
            frame[0] *= gain;
            frame[1] *= gain;
        }
    }
}

pub struct Mixer {
    pub(crate) rate: u32,
    listener: Listener,
    queue: Consumer<Command>,
    returned: Producer<Box<Voice>>,
    // Moving ownership through the queues must never move or free sample buffers.
    #[allow(clippy::vec_box)]
    voices: Vec<Box<Voice>>,
    buses: Vec<Channel>,
}
impl Mixer {
    pub fn new(rate: u32) -> (Controller, Self) {
        let (tx, queue) = RingBuffer::new(COMMANDS);
        let (returned, rx) = RingBuffer::new(COMMANDS);
        (
            Controller { queue: tx, returned: rx, outstanding: 0 },
            Self {
                rate: rate.max(1),
                listener: Listener::default(),
                queue,
                returned,
                voices: Vec::with_capacity(VOICES),
                buses: (0..BUSES).map(|_| Channel::default()).collect(),
            },
        )
    }
    pub fn rate(&self) -> u32 {
        self.rate
    }
    fn retire(&mut self, index: usize) {
        let voice = self.voices.remove(index);
        voice.handle.position.store(u64::MAX, Ordering::Relaxed);
        // Every play reserves one return slot until the controller reclaims it.
        assert!(self.returned.push(voice).is_ok());
    }
    fn apply(&mut self, command: Command) {
        match command {
            Command::Play(voice) => {
                let p = voice.player;
                let mut count = 1;
                for v in self.voices.iter_mut().rev().filter(|v| v.player.id == p.id && !v.stopping) {
                    count += 1;
                    if count > p.polyphony {
                        v.stop();
                    }
                }
                if self.voices.len() == VOICES {
                    let oldest = self.voices.iter().position(|v| v.stopping).unwrap_or(0);
                    self.retire(oldest);
                }
                self.voices.push(voice);
            }
            Command::Listen(l) => self.listener = l,
            Command::Bus(index, bus) => {
                let channel = &mut self.buses[index];
                channel.bus = bus;
                channel.gain.to([if bus.mute { 0. } else { db_to_linear(bus.volume_db) }; 2]);
            }
            Command::Update(p) => {
                for v in &mut self.voices {
                    if v.player.id == p.id && !v.stopping {
                        v.player = p;
                    }
                }
            }
            Command::Pause(id, paused) => {
                for v in &mut self.voices {
                    if v.player.id == id && !v.stopping {
                        v.paused = paused;
                        if paused {
                            // Consume one fade block before freezing the transport.
                            v.gain.to([0.; 2]);
                            v.first = false;
                        }
                    }
                }
            }
            Command::Stop(id) => {
                for v in &mut self.voices {
                    if v.player.id == id {
                        v.stop();
                    }
                }
            }
            Command::Seek(id, t) => {
                for v in &mut self.voices {
                    if v.player.id == id && !v.stopping {
                        v.cursor.seek(&mut v.source, t);
                    }
                }
            }
        }
    }
    fn commands(&mut self) {
        for _ in 0..self.queue.slots() {
            if let Ok(cmd) = self.queue.pop() {
                self.apply(cmd);
            }
        }
    }
    pub(crate) fn offline(&mut self, output: &mut [Frame]) {
        // 128 frames at the highest supported ratio fit the decode ring.
        for block in output.chunks_mut(128) {
            self.commands();
            for voice in &mut self.voices {
                if voice.paused && voice.gain.left == 0 {
                    continue;
                }
                let step = Cursor::step(voice.source.rate, voice.player.pitch, self.rate);
                let needed = (step * block.len() as u64).div_ceil(65536) as usize;
                voice.source.prefetch(needed.max(1));
            }
            self.render(block);
        }
    }
    /// Bounded callback work. All queues, voices, filters and bus storage
    /// are provisioned off this thread, including places to return dead voices.
    pub fn mix(&mut self, output: &mut [Frame]) {
        for block in output.chunks_mut(BLOCK) {
            self.commands();
            self.render(block);
        }
    }
    fn render(&mut self, block: &mut [Frame]) {
        let n = block.len();
        for channel in &mut self.buses {
            channel.frames[..n].fill([0.; 2]);
        }
        let mut index = 0;
        while index < self.voices.len() {
            let voice = &mut self.voices[index];
            let dest = &mut self.buses[voice.player.bus].frames[..n];
            if voice.mix(dest, self.rate, self.listener) {
                index += 1;
            } else {
                self.retire(index);
            }
        }
        for i in (1..BUSES).rev() {
            let (lower, upper) = self.buses.split_at_mut(i);
            let bus = &mut upper[0];
            bus.process(n, self.rate);
            let dest = &mut lower[bus.bus.send];
            for (x, y) in dest.frames[..n].iter_mut().zip(bus.frames.iter()) {
                x[0] += y[0];
                x[1] += y[1];
            }
        }
        self.buses[0].process(n, self.rate);
        block.copy_from_slice(&self.buses[0].frames[..n]);
    }
}
