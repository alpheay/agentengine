use crate::{
    Air, Frame, Listener, LowPass, Reverb, Source, Spatial, db_to_linear,
    dsp::{Coeff, Filter},
    reverb::Unit,
    source::Cursor,
};
use agentengine_core::{Fault, Result};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    Arc,
    atomic::{AtomicU32, AtomicU64, Ordering},
};

const VOICES: usize = 256;
const COMMANDS: usize = 1024;
const BLOCK: usize = 512;
pub const BUSES: usize = 16;
/// How many places can answer at once.
pub const ROOMS: usize = 2;
/// Blocks in which a place falls silent before another takes over.
const LEAVE: usize = 12;

/// When another player gets to a place in its source, to the sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// The other player. When it is gone, the moment is now.
    pub id: u32,
    /// Seconds in the source, as [`Playback::position`] has them. A loop comes back to them.
    pub seconds: f64,
}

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
    /// Seconds that a change of the volume takes. 0 is as fast as it goes without a click.
    pub glide: f32,
    /// What lies in between at the start. [`Playback::set_air`] changes it, and an update does not.
    pub air: Air,
    /// When it begins. Without it: with the next block.
    pub at: Option<Moment>,
}
impl Default for Player {
    fn default() -> Self {
        Self {
            id: 0,
            polyphony: 1,
            start_seconds: None,
            volume_db: 0.,
            pitch: 1.,
            bus: 0,
            spatial: None,
            glide: 0.,
            air: Air::default(),
            at: None,
        }
    }
}

/// Makes a bus quieter while another one is loud, such as the music under speech.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duck {
    /// The other bus. It has a higher index.
    pub by: usize,
    /// From this level on the bus is as quiet as it gets. From half of it on it begins to give way.
    pub threshold_db: f32,
    /// How much quieter, below 0.
    pub depth_db: f32,
    /// Seconds to give way, and to come back.
    pub attack: f32,
    pub release: f32,
}
impl Default for Duck {
    fn default() -> Self {
        Self { by: BUSES - 1, threshold_db: -26., depth_db: -9., attack: 0.08, release: 0.9 }
    }
}
impl Duck {
    fn good(&self, own: usize) -> bool {
        let time = |seconds: f32| (0.001..=60.).contains(&seconds);
        (own + 1..BUSES).contains(&self.by)
            && (-90. ..=20.).contains(&self.threshold_db)
            && (-90. ..=0.).contains(&self.depth_db)
            && time(self.attack)
            && time(self.release)
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Bus {
    pub volume_db: f32,
    pub mute: bool,
    /// Destination must have a lower index. Zero is master.
    pub send: usize,
    pub filter: Option<LowPass>,
    pub duck: [Option<Duck>; 2],
}

#[derive(Clone)]
pub struct Playback {
    position: Arc<AtomicU64>,
    air: Arc<AtomicU64>,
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
    /// What lies between this play and the ear from now on. It takes no command, so it can change
    /// for each sound in each picture. The change is smooth over 512 frames.
    pub fn set_air(&self, air: Air) {
        self.air.store(air.pack(), Ordering::Relaxed);
    }
}

enum Command {
    Play(Box<Voice>),
    Update(Player),
    Stop(u32, Option<Moment>, f32),
    Room(usize, Option<Box<Unit>>),
    Pause(u32, bool),
    Seek(u32, f64),
    Listen(Listener),
    Bus(usize, Bus),
}

/// What the callback is done with. It is destroyed on the other side.
enum Spent {
    Voice(#[expect(dead_code)] Box<Voice>),
    Room(#[expect(dead_code)] Box<Unit>),
}

/// Single producer. Resources returned by the callback are destroyed here.
pub struct Controller {
    queue: Producer<Command>,
    returned: Consumer<Spent>,
    outstanding: usize,
    rate: Arc<AtomicU32>,
    rooms: [Option<(Reverb, u32)>; ROOMS],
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
        || !(0. ..=600.).contains(&p.glide)
        || !p.air.good()
        || p.at.is_some_and(|at| !valid_moment(at))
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

fn valid_moment(at: Moment) -> bool {
    at.seconds.is_finite() && at.seconds >= 0.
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
                air: Arc::new(AtomicU64::new(player.air.pack())),
                duration: source.duration(),
            };
            commands.push(Command::Play(Box::new(Voice {
                player,
                source,
                handle: handle.clone(),
                cursor,
                gain: Ramp::default(),
                shelf: Filter::default(),
                muffle: Filter::default(),
                air: 0,
                sent: Ramp::default(),
                begin: 0,
                end: None,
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
        self.send(Command::Stop(id, None, 0.))
    }
    /// Lets players fall silent within `fade` seconds, from a moment on. All of them at the same sample.
    pub fn stop_at(&mut self, ids: &[u32], at: Option<Moment>, fade: f32) -> Result<()> {
        if !(0. ..=600.).contains(&fade) || at.is_some_and(|at| !valid_moment(at)) {
            return Err(Fault::new("Invalid time to stop"));
        }
        self.collect();
        if !ids.is_empty() {
            let chunk = self.queue.write_chunk_uninit(ids.len()).map_err(|_| full())?;
            chunk.fill_from_iter(ids.iter().map(|&id| Command::Stop(id, at, fade)));
        }
        Ok(())
    }
    /// What answers in one of the [`ROOMS`] slots: each play says with [`Air::rooms`] how much it sends
    /// there. A slot that sounds falls silent before it becomes another place, so use the two in turns to
    /// go from one place to the next. Call it as often as you like: the same place again costs nothing.
    pub fn room(&mut self, slot: usize, room: Option<Reverb>) -> Result<()> {
        if slot >= ROOMS {
            return Err(Fault::new(format!("there is no room {slot}")).fix(format!("use a slot below {ROOMS}")));
        }
        room.iter().try_for_each(Reverb::check)?;
        // The device can have changed. Then the delays have to be made for its rate.
        let rate = self.rate.load(Ordering::Relaxed);
        let wanted = room.map(|room| (room, rate));
        if self.rooms[slot] == wanted {
            return Ok(());
        }
        self.collect();
        if self.outstanding >= COMMANDS || self.queue.is_full() {
            return Err(full());
        }
        let unit = room.map(|room| Box::new(Unit::new(&room, rate)));
        let more = usize::from(unit.is_some());
        self.queue.push(Command::Room(slot, unit)).map_err(|_| full())?;
        self.outstanding += more;
        self.rooms[slot] = wanted;
        Ok(())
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
            || bus.duck.iter().flatten().any(|duck| !duck.good(index))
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
        self.within(target, BLOCK);
    }
    fn within(&mut self, target: Frame, frames: usize) {
        if self.target == target {
            return;
        }
        self.target = target;
        self.left = frames.max(BLOCK);
        self.step = std::array::from_fn(|i| (target[i] - self.value[i]) / self.left as f32);
    }
    /// At its end at once.
    fn jump(&mut self) {
        self.value = self.target;
        self.left = 0;
    }
    fn silent(&self) -> bool {
        self.left == 0 && self.value == [0.; 2]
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
/// What all voices of a block share.
#[derive(Clone, Copy)]
struct Around {
    rate: u32,
    listener: Listener,
    /// What the bus of the voice lets through. A place answers what it lets through, and no more.
    bus: f32,
}

struct Voice {
    player: Player,
    source: Source,
    handle: Playback,
    cursor: Cursor,
    gain: Ramp,
    shelf: Filter,
    /// What a wall leaves. It is only in the way of voices that ever had one.
    muffle: Filter,
    /// What `air` was last, packed.
    air: u64,
    sent: Ramp,
    /// Where in the block it begins, while it waits for its moment.
    begin: usize,
    /// When it stops, how fast, and where in the block that is.
    end: Option<(Moment, f32, usize)>,
    stopping: bool,
    paused: bool,
    first: bool,
}
impl Voice {
    fn stop(&mut self, frames: usize) {
        self.stopping = true;
        self.gain.within([0.; 2], frames);
        self.sent.within([0.; 2], frames);
    }
    /// The whole block, with a beginning or an end somewhere in it.
    fn run(&mut self, output: &mut [Frame], sent: [&mut [f32]; ROOMS], around: Around) -> bool {
        let n = output.len();
        if self.player.at.is_some() {
            if self.begin >= n {
                return !self.stopping;
            }
            self.player.at = None;
        } else {
            self.begin = 0;
        }
        let from = self.begin;
        let [one, other] = sent;
        let end = self.end.map_or(n, |(.., end)| end.clamp(from, n));
        if end > from {
            let rooms = [&mut one[from..end], &mut other[from..end]];
            if !self.mix(&mut output[from..end], rooms, around) {
                return false;
            }
        }
        if end < n
            && let Some((_, fade, _)) = self.end.take()
        {
            if self.first {
                return false;
            }
            self.stop((fade * around.rate as f32) as usize);
            return self.mix(&mut output[end..], [&mut one[end..], &mut other[end..]], around);
        }
        true
    }
    fn mix(&mut self, output: &mut [Frame], sent: [&mut [f32]; ROOMS], around: Around) -> bool {
        let Around { rate, listener, bus } = around;
        if self.paused && self.gain.left == 0 {
            return !self.stopping;
        }
        let p = self.player;
        let bits = self.handle.air.load(Ordering::Relaxed);
        let air = Air::unpack(bits);
        if !self.stopping && !self.paused {
            let frames = (p.glide * rate as f32) as usize;
            let volume = db_to_linear(p.volume_db);
            let (mut gain, near) = if let Some(spatial) = p.spatial {
                let (gain, shelf) = spatial.gains(listener, p.volume_db);
                self.shelf.configure(Coeff::shelf(rate, spatial.cutoff_hz, shelf), BLOCK as u32);
                // An echo comes from everywhere, so it falls more slowly with the distance.
                (gain, (gain[0].hypot(gain[1]) * volume).sqrt())
            } else {
                ([volume; 2], volume)
            };
            if bits != 0 {
                let wall = air.gain();
                gain = [gain[0] * wall, gain[1] * wall];
                self.sent.within(air.rooms.map(|room| room * near * wall * bus), frames);
            } else {
                self.sent.within([0.; 2], frames);
            }
            self.gain.within(gain, frames);
        }
        if self.first {
            // Preserve the attack. Godot seeds volume with the first target,
            // but starts the high shelf during its 64 silent lookahead frames.
            self.first = false;
            self.gain.jump();
            self.sent.jump();
            self.muffle.configure(air.filter(rate), 0);
            self.air = bits;
            if p.spatial.is_some() {
                for _ in 0..64 {
                    self.shelf.process([0.; 2]);
                }
            }
        }
        // From here on each frame goes through the wall, also when it has none any more: a filter that
        // stops in the middle would click.
        let walled = bits != 0 || self.air != 0;
        if walled {
            self.air = bits | 1 << 63;
            self.muffle.configure(air.filter(rate), BLOCK as u32);
        }
        let heard = !self.sent.silent() || self.sent.target != [0.; 2];
        let step = Cursor::step(self.source.rate, p.pitch, rate);
        let [one, other] = sent;
        for (index, out) in output.iter_mut().enumerate() {
            if (self.stopping || self.paused) && self.gain.left == 0 {
                break;
            }
            let Some(mut frame) = self.cursor.sample(&mut self.source, step) else {
                return false;
            };
            if walled {
                frame = self.muffle.process(frame);
            }
            if heard {
                let middle = 0.5 * (frame[0] + frame[1]);
                let sent = self.sent.next();
                one[index] += middle * sent[0];
                other[index] += middle * sent[1];
            }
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

/// A slot for a place that answers.
struct Place {
    unit: Option<Box<Unit>>,
    /// Who takes over once the present one is silent, which can be nobody.
    next: Option<Box<Unit>>,
    leaving: bool,
    gain: Ramp,
    fed: Ramp,
    input: [f32; BLOCK],
}
impl Default for Place {
    fn default() -> Self {
        Self { unit: None, next: None, leaving: false, gain: Ramp::default(), fed: Ramp::default(), input: [0.; BLOCK] }
    }
}
impl Place {
    /// Lets another one in, and returns the one that is out of use.
    fn enter(&mut self, unit: Option<Box<Unit>>) -> Option<Box<Unit>> {
        if self.unit.is_some() {
            self.leaving = true;
            self.gain.within([0.; 2], LEAVE * BLOCK);
            return std::mem::replace(&mut self.next, unit);
        }
        self.install(unit)
    }
    fn install(&mut self, unit: Option<Box<Unit>>) -> Option<Box<Unit>> {
        self.leaving = false;
        self.gain = Ramp { value: [1.; 2], target: [1.; 2], ..Ramp::default() };
        // The sounds are in the middle of something. To begin with them at once would click.
        self.fed = Ramp::default();
        self.fed.to([1.; 2]);
        std::mem::replace(&mut self.unit, unit)
    }
    /// Adds the echo, and returns a place that has fallen silent.
    fn answer(&mut self, output: &mut [Frame]) -> Option<Box<Unit>> {
        let unit = self.unit.as_mut()?;
        let input = &mut self.input[..output.len()];
        if self.fed.left != 0 {
            input.iter_mut().for_each(|x| *x *= self.fed.next()[0]);
        }
        let mut wet = [[0.; 2]; BLOCK];
        unit.process(input, &mut wet[..output.len()]);
        for (out, wet) in output.iter_mut().zip(&wet) {
            let gain = self.gain.next()[0];
            out[0] += wet[0] * gain;
            out[1] += wet[1] * gain;
        }
        if self.leaving && self.gain.left == 0 {
            let next = self.next.take();
            return self.install(next);
        }
        None
    }
}

struct Channel {
    bus: Bus,
    gain: Ramp,
    filters: [Filter; 4],
    frames: [Frame; BLOCK],
    /// Level of the other bus, and how much is left of this one.
    ducks: [[f32; 2]; 2],
}
impl Default for Channel {
    fn default() -> Self {
        Self {
            bus: Bus::default(),
            gain: Ramp { value: [1.; 2], target: [1.; 2], ..Ramp::default() },
            filters: Default::default(),
            frames: [[0.; 2]; BLOCK],
            ducks: [[0., 1.]; 2],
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
    /// Gives way to `other`, which is done with this block.
    fn duck(&mut self, which: usize, duck: Duck, other: &[Frame], rate: u32) {
        let near = |seconds: f32| 1. - (-1. / (seconds * rate as f32)).exp();
        let (falls, attack, release) = (1. - near(0.1), near(duck.attack), near(duck.release));
        let (high, depth) = (db_to_linear(duck.threshold_db), db_to_linear(duck.depth_db));
        let [mut level, mut gain] = self.ducks[which];
        for (frame, other) in self.frames.iter_mut().zip(other) {
            level = other[0].abs().max(other[1].abs()).max(level * falls);
            let much = (level / high * 2. - 1.).clamp(0., 1.);
            let target = 1. - much * (1. - depth);
            gain += (target - gain) * if target < gain { attack } else { release };
            frame[0] *= gain;
            frame[1] *= gain;
        }
        // So that silence ends as nothing, and not as numbers that a processor is slow with.
        self.ducks[which] = [if level < 1e-9 { 0. } else { level }, gain];
    }
}

pub struct Mixer {
    pub(crate) rate: u32,
    listener: Listener,
    queue: Consumer<Command>,
    returned: Producer<Spent>,
    told: Arc<AtomicU32>,
    // Moving ownership through the queues must never move or free sample buffers.
    #[allow(clippy::vec_box)]
    voices: Vec<Box<Voice>>,
    buses: Vec<Channel>,
    rooms: Box<[Place; ROOMS]>,
    /// What the whole is turned down by, as long as it is louder than a loudspeaker can be.
    held: f32,
}
/// Seconds in which most of that comes back.
const RECOVERS: f32 = 0.2;

impl Mixer {
    pub fn new(rate: u32) -> (Controller, Self) {
        let (tx, queue) = RingBuffer::new(COMMANDS);
        let (returned, rx) = RingBuffer::new(COMMANDS);
        let rate = rate.max(1);
        let told = Arc::new(AtomicU32::new(rate));
        (
            Controller { queue: tx, returned: rx, outstanding: 0, rate: told.clone(), rooms: [None; ROOMS] },
            Self {
                rate,
                told,
                listener: Listener::default(),
                queue,
                returned,
                voices: Vec::with_capacity(VOICES),
                buses: (0..BUSES).map(|_| Channel::default()).collect(),
                rooms: Box::default(),
                held: 1.,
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
        assert!(self.returned.push(Spent::Voice(voice)).is_ok());
    }
    fn give_back(&mut self, unit: Option<Box<Unit>>) {
        if let Some(unit) = unit {
            assert!(self.returned.push(Spent::Room(unit)).is_ok());
        }
    }
    fn apply(&mut self, command: Command) {
        match command {
            Command::Play(voice) => {
                let p = voice.player;
                let mut count = 1;
                for v in self.voices.iter_mut().rev().filter(|v| v.player.id == p.id && !v.stopping) {
                    count += 1;
                    if count > p.polyphony {
                        v.stop(BLOCK);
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
                        v.player = Player { at: v.player.at, ..p };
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
                            v.sent.to([0.; 2]);
                            v.first = false;
                        }
                    }
                }
            }
            Command::Stop(id, at, fade) => {
                for v in self.voices.iter_mut().filter(|v| v.player.id == id) {
                    match at {
                        // One that already fades goes on with it.
                        Some(at) if !v.stopping => v.end = Some((at, fade, 0)),
                        Some(_) => {}
                        None => v.stop((fade * self.rate as f32) as usize),
                    }
                }
            }
            Command::Room(slot, unit) => {
                let spent = self.rooms[slot].enter(unit);
                self.give_back(spent);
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
        self.told.store(self.rate, Ordering::Relaxed);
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
        self.told.store(self.rate, Ordering::Relaxed);
        for block in output.chunks_mut(BLOCK) {
            self.commands();
            self.render(block);
        }
    }
    /// Finds where in the next block the moments are for which voices wait.
    fn moments(&mut self) {
        for index in 0..self.voices.len() {
            let voice = &self.voices[index];
            if voice.player.at.is_none() && voice.end.is_none() {
                continue;
            }
            let until = |at: Moment| {
                let other = self.voices.iter().rev().find(|v| v.player.id == at.id && v.player.at.is_none())?;
                let step = Cursor::step(other.source.rate, other.player.pitch, self.rate);
                // One that stands still does not get there.
                let still = other.paused && !other.stopping;
                Some(if still { usize::MAX } else { other.cursor.until(&other.source, at.seconds, step) })
            };
            let begin = voice.player.at.and_then(until).unwrap_or(0);
            let end = voice.end.map(|(at, fade, _)| (at, fade, until(at).unwrap_or(0)));
            let voice = &mut self.voices[index];
            (voice.begin, voice.end) = (begin, end);
        }
    }
    fn render(&mut self, block: &mut [Frame]) {
        let n = block.len();
        self.moments();
        for place in self.rooms.iter_mut() {
            place.input[..n].fill(0.);
        }
        for channel in &mut self.buses {
            channel.frames[..n].fill([0.; 2]);
        }
        let mut through = [1.; BUSES];
        for i in 1..BUSES {
            through[i] = self.buses[i].gain.target[0] * through[self.buses[i].bus.send];
        }
        let mut index = 0;
        while index < self.voices.len() {
            let voice = &mut self.voices[index];
            let dest = &mut self.buses[voice.player.bus].frames[..n];
            let [one, other] = &mut *self.rooms;
            let around = Around { rate: self.rate, listener: self.listener, bus: through[voice.player.bus] };
            if voice.run(dest, [&mut one.input[..n], &mut other.input[..n]], around) {
                index += 1;
            } else {
                self.retire(index);
            }
        }
        for i in (1..BUSES).rev() {
            let (lower, upper) = self.buses.split_at_mut(i);
            let (bus, higher) = upper.split_first_mut().expect("there are buses above the first");
            bus.process(n, self.rate);
            for (which, duck) in bus.bus.duck.into_iter().enumerate() {
                if let Some(duck) = duck {
                    bus.duck(which, duck, &higher[duck.by - i - 1].frames[..n], self.rate);
                }
            }
            let dest = &mut lower[bus.bus.send];
            for (x, y) in dest.frames[..n].iter_mut().zip(bus.frames.iter()) {
                x[0] += y[0];
                x[1] += y[1];
            }
        }
        for slot in 0..ROOMS {
            let spent = self.rooms[slot].answer(&mut self.buses[0].frames[..n]);
            self.give_back(spent);
        }
        self.buses[0].process(n, self.rate);
        block.copy_from_slice(&self.buses[0].frames[..n]);
        self.hold(block);
    }
    /// Many loud sounds at once go over 1, where a device cuts them off with a crackle. Then everything together is turned
    /// down for a moment, before the first sample that would be too loud. What stays below 1 is not touched.
    fn hold(&mut self, block: &mut [Frame]) {
        let loud = |frame: &Frame| frame[0].abs().max(frame[1].abs());
        let peak = block.iter().map(loud).fold(0., f32::max);
        if self.held == 1. && peak <= 1. || !peak.is_finite() {
            return;
        }
        let (old, n) = (self.held, block.len());
        let back = 1. - (1. - old) * (-(n as f32) / (RECOVERS * self.rate as f32)).exp();
        let new = if back > 0.9999 { 1. } else { back }.min(1. / peak.max(1e-9));
        // Up over the whole block, but down in time.
        let over = || block.iter().position(|frame| loud(frame) * old > 1.).unwrap_or(n);
        let way = if new < old { over() } else { n };
        for (i, frame) in block.iter_mut().enumerate() {
            let gain = if i < way { old + (new - old) * (i as f32 / way as f32) } else { new };
            *frame = frame.map(|value| (value * gain).clamp(-1., 1.));
        }
        self.held = new;
    }
}
