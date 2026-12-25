//! Travels through hills to the music of this piece. The slider is `heat`.
#[allow(clippy::duplicate_mod)] // Several pieces share it.
mod player;

use agentengine_game::prelude::*;
pub use player::Demo;
use player::Track;

const SCENE: &str = "music/explore";
static EXPLORE: Tuning<Track> = Tuning::new("explore.toml", include_str!("../assets/music/explore.toml"));
const TRACKS: &[(&str, &Tuning<Track>)] = &[("explore", &EXPLORE)];
