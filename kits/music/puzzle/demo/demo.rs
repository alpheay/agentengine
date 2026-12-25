//! Blocks to the music of this piece. The slider is `heat`.
#[allow(clippy::duplicate_mod)] // Several pieces share it.
#[path = "../../explore/demo/player.rs"]
mod player;

use agentengine_game::prelude::*;
pub use player::Demo;
use player::Track;

const SCENE: &str = "music/puzzle";
static PUZZLE: Tuning<Track> = Tuning::new("puzzle.toml", include_str!("../assets/music/puzzle.toml"));
const TRACKS: &[(&str, &Tuning<Track>)] = &[("puzzle", &PUZZLE)];
