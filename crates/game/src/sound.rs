//! Everything that can be heard: the sounds of the engine, what entities say about theirs, and the loudspeaker.
//!
//! A tick only tells which sounds there are. So a game without a loudspeaker, or that nobody listens to, is the same
//! game, and an agent can read what it would hear.
mod ear;
mod events;
mod made;
mod now;
mod parts;
mod speaker;

pub use ear::Ear;
pub use events::figures;
#[cfg(feature = "physics")]
pub use events::{heard, standing};
#[cfg(feature = "physics-flat")]
pub use events::{heard2, standing2};
pub use made::{LOOPS, SOUNDS};
pub use now::Now;
pub use parts::{SoundSource, Sounds};
pub use speaker::Speaker;
