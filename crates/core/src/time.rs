//! Simulation time is a count of fixed steps, never a wall clock.

/// A step number since the start of a session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub struct Tick(pub u64);

impl Tick {
    /// Steps per second. The reference game is tested at 60 fixed frames per second.
    pub const RATE: u32 = 60;
    pub const DT: f64 = 1.0 / Self::RATE as f64;

    pub fn seconds(self) -> f64 {
        self.0 as f64 * Self::DT
    }
    pub fn next(self) -> Self {
        Self(self.0 + 1)
    }
}
