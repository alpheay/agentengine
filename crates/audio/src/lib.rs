//! Mixer with positional players, generated buffers and filtered buses.
//!
//! A simulation should not call this. Let it send events, and turn them into players elsewhere.

mod clip;
mod dsp;
pub use clip::*;
pub use dsp::*;
pub type Frame = [f32; 2];
mod music;
pub use music::Music;
mod source;
pub use source::Source;
/// The way of a player through its samples, for tests against other mixers.
#[doc(hidden)]
pub mod reference {
    pub use crate::source::Cursor;
}
mod mixer;
pub use mixer::*;
mod output;
pub use output::*;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod allocation;
