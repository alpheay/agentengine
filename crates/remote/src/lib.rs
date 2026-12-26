//! Local control socket of a running game: one JSON object per line on 127.0.0.1.
//!
//! The client needs only `serde_json`, because command line tools contain it and must build
//! quickly. The side of the game is behind the feature `server`.
mod client;
mod compare;
mod crash;
mod distance;
mod entry;
mod lines;
#[cfg(feature = "server")]
mod server;

pub use client::{Answer, Client, Failure, Lost};
pub use compare::{Compare, Meant};
pub use crash::{Crash, crashes};
pub use distance::distance;
pub use entry::{Entry, entries};
#[cfg(feature = "server")]
pub use server::{
    Brief, Flow, Input, KEEP, LATE_CARD, Options, Picture, RenderPort, RenderSide, Server, SimPort, SimSide, works,
};

/// Raised with every change that an older client or game would misunderstand.
pub const PROTOCOL: u64 = 1;
/// The longest line that a game reads, in bytes.
pub const REQUEST_LIMIT: usize = 1 << 20;
/// The longest line that a client reads. A larger answer becomes an error.
pub const ANSWER_LIMIT: usize = 1 << 28;
