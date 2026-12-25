//! `film`: steps as one strip of pictures. The game chooses and draws them, see `film.rs` of `agentengine-game`.
use crate::play::Player;
use crate::problem::{Kind, Result};
use serde_json::{Value, json};
use std::path::PathBuf;

/// A strip, and what there is to say about it.
pub struct Film {
    pub tick: u64,
    /// The `file`, its `size` and `tokens`, and the ticks of its `frames`.
    pub value: Value,
    pub text: Vec<String>,
}

/// Film a game while `play` lets time pass in it, and write one strip of pictures to `file`.
///
/// `wish` is an object. Everything can be left out: `frames` (how many, 12), or `every` (one each so many ticks), or `at`
/// (a list of ticks, or of texts such as `"+4"` that count from here); `around` (an entity) or `whole` (all of the
/// picture); `view` and `overlays` as for a shot; `ticks`, how many it will be, which makes a long film faster.
///
/// If `play` fails because something is not as expected, the strip until then comes with the problem.
pub fn film(
    player: &mut Player,
    wish: &Value,
    file: PathBuf,
    play: impl FnOnce(&mut Player) -> Result<()>,
) -> Result<Film> {
    let mut start = wish.clone();
    start["start"] = true.into();
    player.call("film", start)?;
    let played = play(player);
    if played.as_ref().is_err_and(|problem| problem.kind != Kind::No) {
        // Or it would go on.
        let _ = player.call("film", json!({"stop": true}));
    }
    let failed = match played {
        Err(problem) if problem.kind != Kind::No => return Err(problem),
        played => played.err(),
    };
    if let Some(problem) = &failed
        && player.call("film", json!({})).is_ok_and(|answer| answer.value["ticks"] == 0)
    {
        // Nothing has happened that could be shown.
        let _ = player.call("film", json!({"stop": true}));
        return Err(problem.clone());
    }
    let answer = player.call("film", json!({"file": file}));
    let done = answer.map(|answer| {
        let mut value = answer.value;
        let about = value.as_object_mut().and_then(|all| all.shift_remove("text")).unwrap_or_default();
        let shown = player.pictured(answer.tick, file);
        value.as_object_mut().into_iter().zip(shown.value.as_object()).for_each(|(all, own)| all.extend(own.clone()));
        let mut text = shown.text;
        text.extend(about.as_str().map(str::to_owned));
        Film { tick: answer.tick, value, text }
    });
    match (failed, done) {
        (None, done) => done,
        (Some(mut problem), Ok(done)) => {
            problem.cause = format!("{}\nuntil then:\n{}", problem.cause.trim_end(), done.text.join("\n"));
            Err(problem)
        }
        (Some(problem), Err(_)) => Err(problem),
    }
}
