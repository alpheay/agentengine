//! Fixed-step loop, snapshots, replay and the state hash.
//!
//! Only [`Worker`] reads a clock and starts a thread. Everything else is told
//! how much time has passed and runs on the thread of the caller.
pub mod buffer;
pub mod clock;
pub mod driver;
pub mod hash;
pub mod replay;
pub mod worker;

pub use buffer::{Reader, Writer, triple};
pub use clock::{Advance, Clock};
pub use driver::Driver;
pub use hash::StateHash;
pub use replay::{Check, Difference, Player, Recorder, Replay, check, first_difference};
pub use worker::{Host, HostDriver, Stopped, Worker};

use agentengine_core::{Result, Tick};

/// A world that advances in fixed steps and depends on nothing but its start,
/// its seed and its commands. The same three must always give the same hashes.
pub trait Simulation: Sized {
    /// Everything the outside may ask of the simulation.
    type Command;

    /// Continue from bytes written by [`save`](Self::save).
    fn restore(seed: u64, state: &[u8]) -> Result<Self>;

    /// Restore a recording start. Games can require more information here than in a save.
    fn restore_replay(seed: u64, state: &[u8]) -> Result<Self> {
        Self::restore(seed, state)
    }

    /// The whole state, enough for `restore` to reach the same hash.
    fn save(&self) -> Vec<u8>;

    /// Compute the state of `tick` from the state of the tick before.
    /// No clock, no global random state, no result that depends on threads.
    fn step(&mut self, tick: Tick, commands: &[Self::Command]);

    /// Hash of everything that can influence a later step.
    fn state_hash(&self) -> u64;

    /// Optional result of a synchronous host operation during this tick.
    /// The recorder appends it to the same tick as the requesting command.
    fn recorded_result(&self) -> Option<Self::Command> {
        None
    }

    /// Append one command to a replay.
    fn write_command(command: &Self::Command, out: &mut Vec<u8>);

    /// Read one command. `bytes` holds exactly what `write_command` appended.
    fn read_command(bytes: &[u8]) -> Result<Self::Command>;
}
