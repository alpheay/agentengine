//! A recorded session: seed, starting state, commands and hashes to check against.
use crate::{Simulation, StateHash};
use agentengine_core::{Fault, Result, Tick};

const MAGIC: [u8; 4] = *b"ARCR";
const VERSION: u64 = 1;

/// The most ticks in one recording, a day of play. A damaged or foreign file
/// cannot keep the computer busy for longer than that.
pub const LONGEST: u64 = 24 * 60 * 60 * Tick::RATE as u64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replay {
    pub seed: u64,
    /// The tick that `start` is the state of.
    pub from: Tick,
    pub start: Vec<u8>,
    /// The last tick of the session.
    pub until: Tick,
    /// Each command with the tick that carried it out, in order.
    pub commands: Vec<(Tick, Vec<u8>)>,
    /// The first entry belongs to `from`, the last to `until`.
    pub hashes: Vec<(Tick, u64)>,
}

/// Collects a [`Replay`] while a simulation runs. It stops after [`LONGEST`]
/// ticks.
#[derive(Clone, Debug)]
pub struct Recorder {
    replay: Replay,
    every: u64,
}

impl Recorder {
    /// `every` is the number of ticks between two hashes. 1 finds the exact
    /// tick of a difference, a larger number costs less.
    pub fn new<S: Simulation>(seed: u64, from: Tick, sim: &S, every: u32) -> Self {
        let hashes = vec![(from, sim.state_hash())];
        let replay = Replay { seed, from, start: sim.save(), until: from, commands: Vec::new(), hashes };
        Self { replay, every: u64::from(every.max(1)) }
    }

    /// Call after each step with the commands it was given.
    pub fn record<S: Simulation>(&mut self, tick: Tick, commands: &[S::Command], sim: &S) {
        if self.replay.length() >= LONGEST {
            return;
        }
        debug_assert_eq!(tick, self.replay.until.next(), "a step was not recorded");
        self.replay.until = tick;
        for command in commands.iter().chain(sim.recorded_result().iter()) {
            let mut bytes = Vec::new();
            S::write_command(command, &mut bytes);
            self.replay.commands.push((tick, bytes));
        }
        let length = self.replay.length();
        if length.is_multiple_of(self.every) || length == LONGEST {
            self.replay.hashes.push((tick, sim.state_hash()));
        }
    }

    pub fn finish<S: Simulation>(mut self, sim: &S) -> Replay {
        let end = self.replay.until;
        if self.replay.hashes.last().is_none_or(|(tick, _)| *tick != end) {
            self.replay.hashes.push((end, sim.state_hash()));
        }
        self.replay
    }
}

/// Plays a [`Replay`] back step by step.
pub struct Player<'a, S: Simulation> {
    replay: &'a Replay,
    sim: S,
    tick: Tick,
    next: usize,
}

impl<'a, S: Simulation> Player<'a, S> {
    pub fn new(replay: &'a Replay) -> Result<Self> {
        replay.verify()?;
        let sim = S::restore_replay(replay.seed, &replay.start)?;
        Ok(Self { replay, sim, tick: replay.from, next: 0 })
    }

    /// Resume a recording prefix only if the entire prefix agrees.
    pub fn resume(replay: &'a Replay) -> Result<S> {
        let mut player = Self::new(replay)?;
        if player.verify_hashes()?.difference.is_some() {
            return Err(Fault::new("Recording prefix diverged"));
        }
        Ok(player.sim)
    }

    fn verify_hashes(&mut self) -> Result<Check> {
        let mut agreed = None;
        for (index, &(tick, expected)) in self.replay.hashes.iter().enumerate() {
            self.run_to(tick)?;
            let found = self.sim.state_hash();
            if found != expected {
                return Ok(Check {
                    compared: index + 1,
                    difference: Some(Difference { tick, agreed, expected, found }),
                });
            }
            agreed = Some(tick);
        }
        Ok(Check { compared: self.replay.hashes.len(), difference: None })
    }

    /// Run one step. False at the end of the session.
    pub fn step(&mut self) -> Result<bool> {
        if self.tick >= self.replay.until {
            return Ok(false);
        }
        let tick = self.tick.next();
        let rest = &self.replay.commands[self.next..];
        let due = rest.iter().take_while(|(at, _)| *at == tick).count();
        let read = |(at, bytes): &(Tick, Vec<u8>)| {
            S::read_command(bytes).map_err(|f| Fault { cause: format!("command at tick {}: {}", at.0, f.cause), ..f })
        };
        let commands = rest[..due].iter().map(read).collect::<Result<Vec<_>>>()?;
        self.next += due;
        self.tick = tick;
        self.sim.step(tick, &commands);
        Ok(true)
    }

    /// Run until `tick` or the end, whichever comes first.
    pub fn run_to(&mut self, tick: Tick) -> Result<()> {
        while self.tick < tick && self.step()? {}
        Ok(())
    }

    pub fn sim(&self) -> &S {
        &self.sim
    }

    pub fn tick(&self) -> Tick {
        self.tick
    }
}

/// Where two runs parted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Difference {
    /// The first tick whose hash differs.
    pub tick: Tick,
    /// The last tick before it whose hash was compared and agreed. `None` when
    /// the starting states already differ.
    pub agreed: Option<Tick>,
    pub expected: u64,
    pub found: u64,
}

/// The outcome of [`check`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Check {
    /// How many hashes were compared.
    pub compared: usize,
    pub difference: Option<Difference>,
}

/// Play the session back and stop at the first hash that differs. Without a
/// difference every command was carried out and the end was compared.
pub fn check<S: Simulation>(replay: &Replay) -> Result<Check> {
    Player::<S>::new(replay)?.verify_hashes()
}

/// Compare the hashes of two runs at the ticks that both recorded.
pub fn first_difference(expected: &[(Tick, u64)], found: &[(Tick, u64)]) -> Option<Difference> {
    let mut agreed = None;
    let mut others = found.iter().peekable();
    for (tick, expected) in expected {
        while others.next_if(|(at, _)| at < tick).is_some() {}
        let Some((_, found)) = others.next_if(|(at, _)| at == tick) else {
            continue;
        };
        if expected != found {
            return Some(Difference { tick: *tick, agreed, expected: *expected, found: *found });
        }
        agreed = Some(*tick);
    }
    None
}

impl Replay {
    fn length(&self) -> u64 {
        self.until.0.saturating_sub(self.from.0)
    }

    /// Whether playing it back proves anything: the commands belong to the
    /// session in their order, and the hashes reach from its start to its end.
    pub fn verify(&self) -> Result<()> {
        let refuse = |cause: &str| Err(Fault::new(cause));
        if self.until < self.from {
            return refuse("the replay ends before it starts");
        }
        if self.length() > LONGEST {
            return Err(Fault::new(format!(
                "the replay has {} ticks, at most {LONGEST} can be played back",
                self.length()
            )));
        }
        // Playback finds each tick's commands by walking this list once.
        let inside = |tick: &Tick| *tick > self.from && *tick <= self.until;
        if !self.commands.is_sorted_by_key(|(tick, _)| *tick) || !self.commands.iter().all(|(tick, _)| inside(tick)) {
            return refuse("the replay's commands are out of order");
        }
        if !self.hashes.is_sorted_by(|(a, _), (b, _)| a < b) {
            return refuse("the replay's hashes are out of order");
        }
        let ends = [self.hashes.first(), self.hashes.last()].map(|end| end.map(|(tick, _)| *tick));
        if ends != [Some(self.from), Some(self.until)] {
            return refuse("the replay's hashes do not reach from its first tick to its last");
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        let word = |out: &mut Vec<u8>, word: u64| out.extend(word.to_le_bytes());
        for value in [VERSION, self.seed, self.from.0, self.until.0, self.start.len() as u64] {
            word(&mut out, value);
        }
        out.extend(&self.start);
        word(&mut out, self.commands.len() as u64);
        for (tick, bytes) in &self.commands {
            word(&mut out, tick.0);
            word(&mut out, bytes.len() as u64);
            out.extend(bytes);
        }
        word(&mut out, self.hashes.len() as u64);
        for (tick, hash) in &self.hashes {
            word(&mut out, tick.0);
            word(&mut out, *hash);
        }
        let sum = checksum(&out);
        word(&mut out, sum);
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let Some(body) = bytes.strip_prefix(&MAGIC) else {
            return Err(Fault::new("not a replay file"));
        };
        let version = Input(body).word()?;
        if version != VERSION {
            return Err(Fault::new(format!("replay format {version}, but this build reads format {VERSION}")));
        }
        let (body, sum) = body.split_last_chunk::<8>().ok_or_else(torn)?;
        if checksum(&bytes[..bytes.len() - sum.len()]) != u64::from_le_bytes(*sum) {
            return Err(torn());
        }
        let mut input = Input(body);
        input.word()?; // The version.
        let mut replay = Self {
            seed: input.word()?,
            from: Tick(input.word()?),
            until: Tick(input.word()?),
            start: input.block()?.to_vec(),
            ..Self::default()
        };
        for _ in 0..input.word()? {
            replay.commands.push((Tick(input.word()?), input.block()?.to_vec()));
        }
        for _ in 0..input.word()? {
            replay.hashes.push((Tick(input.word()?), input.word()?));
        }
        if !input.0.is_empty() {
            return Err(torn());
        }
        replay.verify()?;
        Ok(replay)
    }
}

fn checksum(bytes: &[u8]) -> u64 {
    let mut hash = StateHash::new();
    hash.bytes(bytes);
    hash.finish()
}

fn torn() -> Fault {
    Fault::new("the replay file is damaged or cut short")
}

struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn word(&mut self) -> Result<u64> {
        let (word, rest) = self.0.split_first_chunk().ok_or_else(torn)?;
        self.0 = rest;
        Ok(u64::from_le_bytes(*word))
    }
    fn block(&mut self) -> Result<&'a [u8]> {
        let size = usize::try_from(self.word()?).map_err(|_| torn())?;
        let (block, rest) = self.0.split_at_checked(size).ok_or_else(torn)?;
        self.0 = rest;
        Ok(block)
    }
}
