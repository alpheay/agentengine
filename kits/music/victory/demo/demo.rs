//! A cup to the music of this piece.
#[allow(clippy::duplicate_mod)] // Several pieces share it.
#[path = "../../explore/demo/player.rs"]
mod player;

use agentengine_game::prelude::*;
pub use player::Demo;
use player::Track;

const SCENE: &str = "music/victory";
static VICTORY: Tuning<Track> = Tuning::new("victory.toml", include_str!("../assets/music/victory.toml"));
const TRACKS: &[(&str, &Tuning<Track>)] = &[("victory", &VICTORY)];
