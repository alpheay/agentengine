#![doc = include_str!("../README.md")]
mod amount;
mod effect;
mod emitter;
mod file;
pub use amount::{Amount, Curve, Start, Tint};
pub use effect::*;
pub use emitter::{Emitter, Extra, play, sweep, types};
pub use file::read;
