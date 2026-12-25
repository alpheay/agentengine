//! `film`: steps as one strip of pictures. The game chooses and draws them, see `film.rs` of `agentengine-game`.
use crate::play::Player;
use crate::problem::{Kind, Problem, Result};
use agentengine_remote::Answer;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// A strip, and what there is to say about it.
pub struct Film {
    pub tick: u64,
    /// The `file`, its `size` and `tokens`, and the ticks of its `frames`.
    pub value: Value,
    pub text: Vec<String>,
}

/// Film a game while `play` lets time pass in it, and write one strip of pictures to `file`, and all of it as a video to
/// `clip`.
///
/// `wish` is an object. Everything can be left out: `frames` (how many, 12), or `every` (one each so many ticks), or `at`
/// (a list of ticks, or of texts such as `"+4"` that count from here); `around` (an entity) or `whole` (all of the
/// picture); `view` and `overlays` as for a shot; `ticks`, how many it will be, which makes a long film faster. With
/// `last` it shows so many ticks that have passed already, and nothing is played.
///
/// If `play` fails because something is not as expected, the strip until then comes with the problem.
pub fn film(
    player: &mut Player,
    wish: &Value,
    file: PathBuf,
    clip: Option<PathBuf>,
    play: impl FnOnce(&mut Player) -> Result<()>,
) -> Result<Film> {
    let mut start = wish.clone();
    if wish["last"].is_u64() {
        start["clip"] = Value::Null;
        start["file"] = json!(file);
        let (answer, video) = written(player, start, clip.as_deref())?;
        return told(player, answer, file, clip, video);
    }
    start["clip"] = clip.is_some().into();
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
    let done = written(player, json!({"file": file}), clip.as_deref())
        .and_then(|(answer, video)| told(player, answer, file, clip, video));
    match (failed, done) {
        (None, done) => done,
        (Some(mut problem), Ok(done)) => {
            problem.cause = format!("{}\nuntil then:\n{}", problem.cause.trim_end(), done.text.join("\n"));
            Err(problem)
        }
        (Some(problem), Err(_)) => Err(problem),
    }
}

/// Let the game write the strip, and make the video of the pictures that it sends meanwhile.
fn written(player: &mut Player, mut ask: Value, clip: Option<&Path>) -> Result<(Answer, Result<()>)> {
    let Some(clip) = clip else { return Ok((player.call("film", ask)?, Ok(()))) };
    let (answer, video) = crate::clip::receive(clip, |to| {
        ask["clip"] = to;
        player.call("film", ask)
    })?;
    let why = &answer.value["clip"];
    let video = video.map_err(|own| {
        own.unwrap_or_else(|| {
            let cause = why["cause"].as_str().unwrap_or("the game has not sent all the pictures");
            Problem::no(cause).fix(why["fix"].as_str().unwrap_or_default())
        })
    });
    Ok((answer, video))
}

fn told(player: &mut Player, answer: Answer, file: PathBuf, clip: Option<PathBuf>, video: Result<()>) -> Result<Film> {
    let mut value = answer.value;
    let about = value.as_object_mut().and_then(|all| all.shift_remove("text")).unwrap_or_default();
    let shown = player.pictured(answer.tick, file);
    value.as_object_mut().into_iter().zip(shown.value.as_object()).for_each(|(all, own)| all.extend(own.clone()));
    let mut text = shown.text;
    text.extend(about.as_str().map(str::to_owned));
    if let Err(mut problem) = video {
        problem.cause = format!("there is no video, only the strip: {}\n{}", problem.cause, text.join("\n"));
        return Err(problem);
    }
    if let Some(clip) = clip {
        let number = |value: &Value| value.as_u64().unwrap_or(0);
        let (frames, rate) = (number(&value["clip"]["frames"]), number(&value["clip"]["rate"]).max(1));
        let (size, all) = (&value["clip"]["size"], number(&value["ticks"]));
        let part = if frames < all { ", only the end of it, as far as the game remembers" } else { "" };
        text.push(format!(
            "video: {}, {}x{}, {:.1} s, {rate} a second, without sound{part}",
            clip.display(),
            number(&size[0]),
            number(&size[1]),
            frames as f64 / rate as f64
        ));
        value["clip"]["file"] = json!(clip);
    }
    Ok(Film { tick: answer.tick, value, text })
}
