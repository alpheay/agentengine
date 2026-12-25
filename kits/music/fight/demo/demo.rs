//! Two fight to the music of this piece. The slider is `heat`.
#[allow(clippy::duplicate_mod)] // Several pieces share it.
#[path = "../../explore/demo/player.rs"]
mod player;

use agentengine_game::prelude::*;
pub use player::Demo;
use player::Track;

const SCENE: &str = "music/fight";
static FIGHT: Tuning<Track> = Tuning::new("fight.toml", include_str!("../assets/music/fight.toml"));
static FIGHT_DARK: Tuning<Track> = Tuning::new("fight-dark.toml", include_str!("../assets/music/fight-dark.toml"));
const TRACKS: &[(&str, &Tuning<Track>)] = &[("fight", &FIGHT), ("fight-dark", &FIGHT_DARK)];
