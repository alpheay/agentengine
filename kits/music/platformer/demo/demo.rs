//! A small hero to the music of this piece. The slider is `heat`.
#[allow(clippy::duplicate_mod)] // Several pieces share it.
#[path = "../../explore/demo/player.rs"]
mod player;

use agentengine_game::prelude::*;
pub use player::Demo;
use player::Track;

const SCENE: &str = "music/platformer";
static PLATFORMER: Tuning<Track> = Tuning::new("platformer.toml", include_str!("../assets/music/platformer.toml"));
static CHEEKY: Tuning<Track> = Tuning::new("cheeky.toml", include_str!("../assets/music/cheeky.toml"));
const TRACKS: &[(&str, &Tuning<Track>)] = &[("platformer", &PLATFORMER), ("cheeky", &CHEEKY)];
