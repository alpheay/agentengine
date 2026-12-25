//! Everything that can be heard: the sounds of the engine, what entities say about theirs, and the loudspeaker.
//!
//! A tick only tells which sounds there are. So a game without a loudspeaker, or that nobody listens to, is the same
//! game, and an agent can read what it would hear.
mod ear;
mod events;
mod made;
mod names;
mod now;
mod parts;
mod score;
mod space;
mod speaker;

pub use ear::Ear;
pub use events::figures;
#[cfg(feature = "physics")]
pub use events::{heard, standing};
#[cfg(feature = "physics-flat")]
pub use events::{heard2, standing2};
pub use made::{LOOPS, SOUNDS};
pub use names::{find, problems};
pub use now::{Asked, Cue, Now, place_of};
pub use parts::{Change, Echo, Hearing, Music, Room, SoundSource, Sounds, Surface};
pub use score::{FOLDER as MUSIC, Piece, has_music, has_stinger, mistakes, read};
pub use space::{Around, wall_in};
pub use speaker::Speaker;

/// A file for a test, with one channel.
#[cfg(test)]
pub fn wav(rate: u32, samples: &[i16]) -> Vec<u8> {
    let bytes: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
    let mut out = b"RIFF".to_vec();
    out.extend((36 + bytes.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend(bytes);
    out
}
