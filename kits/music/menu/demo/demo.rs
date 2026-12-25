//! A quiet table to the music of this piece.
#[allow(clippy::duplicate_mod)] // Several pieces share it.
#[path = "../../explore/demo/player.rs"]
mod player;

use agentengine_game::prelude::*;
pub use player::Demo;
use player::Track;

const SCENE: &str = "music/menu";
static MENU: Tuning<Track> = Tuning::new("menu.toml", include_str!("../assets/music/menu.toml"));
const TRACKS: &[(&str, &Tuning<Track>)] = &[("menu", &MENU)];
