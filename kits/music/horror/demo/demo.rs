//! A house at night to the music of this piece.
#[allow(clippy::duplicate_mod)] // Several pieces share it.
#[path = "../../explore/demo/player.rs"]
mod player;

use agentengine_game::prelude::*;
pub use player::Demo;
use player::Track;

const SCENE: &str = "music/horror";
static HORROR: Tuning<Track> = Tuning::new("horror.toml", include_str!("../assets/music/horror.toml"));
static HORROR_HUNT: Tuning<Track> = Tuning::new("horror-hunt.toml", include_str!("../assets/music/horror-hunt.toml"));
const TRACKS: &[(&str, &Tuning<Track>)] = &[("horror", &HORROR), ("horror-hunt", &HORROR_HUNT)];
