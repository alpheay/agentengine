//! What a recording of a game holds beside its commands, and how these are played again in the game of now.
use crate::base::Base;
use crate::brief;
use crate::crash::{UNFINISHED, guard};
use crate::files::Files;
use crate::game::{Game, Settings};
use crate::session::{EVERY, State, first, reader};
use agentengine_core::{Fault, Result};
use agentengine_reflect::serde_json::from_slice;
use agentengine_reflect::{Value, json};
use agentengine_sim::{Recorder, Replay, Simulation, first_difference};
use std::path::Path;

/// The first state in a recording is an object: this, the hash of the scene files, `STATE` and the state.
const HEAD: &str = "{\"scenes\":\"";
const STATE: &str = "\",\"state\":";
/// Then what is known since the recording has ended. The number of its bytes comes last, so that nobody has to read
/// a large state to find it.
const MORE: &str = ",\"more\":";
const BYTES: &str = ",\"bytes\":\"";

pub(crate) struct Kept<'a> {
    /// The hash of the scene files.
    pub scenes: u64,
    pub state: &'a [u8],
    more: &'a [u8],
}

pub(crate) fn wrap(scenes: u64, state: &[u8]) -> Vec<u8> {
    [format!("{HEAD}{scenes:016x}{STATE}").as_bytes(), state, b"}"].concat()
}

pub(crate) fn unwrap(bytes: &[u8]) -> Option<Kept<'_>> {
    fn number(digits: &[u8]) -> Option<u64> {
        u64::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
    }
    let (scenes, rest) = bytes.strip_prefix(HEAD.as_bytes())?.split_at_checked(16)?;
    let state = rest.strip_prefix(STATE.as_bytes())?.strip_suffix(b"}")?;
    let split = || {
        let (rest, count) = state.strip_suffix(b"\"")?.split_last_chunk::<16>()?;
        let rest = rest.strip_suffix(BYTES.as_bytes())?;
        let (state, more) = rest.split_at_checked(rest.len().checked_sub(usize::try_from(number(count)?).ok()?)?)?;
        Some((state.strip_suffix(MORE.as_bytes())?, more))
    };
    let (state, more) = split().unwrap_or((state, b""));
    Some(Kept { scenes: number(scenes)?, state, more })
}

/// Where a recording has begun.
#[derive(Clone)]
pub(crate) enum Begun {
    /// In a new game, in this scene if one was asked for.
    Anew(Option<String>),
    Later,
}

/// Add how it began and ended, so that `again` can tell what is different.
pub(crate) fn complete<G: Game>(mut replay: Replay, begun: &Begun, end: &G) -> Replay {
    let mut more = match begun {
        Begun::Anew(scene) => json!({"scene": scene}).to_string(),
        Begun::Later => json!({"later": true}).to_string(),
    };
    more.pop();
    let more = format!("{more},\"end\":{}}}", end.to_save());
    if replay.start.pop().is_some() {
        replay.start.extend(format!("{MORE}{more}{BYTES}{:016x}\"}}", more.len()).into_bytes());
    }
    replay
}

/// Whether the scene files still mean what they did when a recording was made.
pub(crate) fn same_scenes(replay: &Replay, base: &Base) -> bool {
    unwrap(&replay.start).is_none_or(|kept| kept.scenes == base.scenes.hash())
}

/// Play the commands of a recording in the game as it is now, and write what comes out into `out`. The answer tells
/// what is different. Nothing is written when nothing is, or when the game breaks.
pub(crate) fn again<G: Game>(old: &Replay, folder: &Path, out: &Path) -> Result<Value> {
    old.verify()?;
    let base = Base::open::<G>(folder)?;
    Files::new(folder, &Settings::of::<G>().tables).read(true);
    let kept = unwrap(&old.start).ok_or_else(|| Fault::new("the recording is of another version of the engine"))?;
    let more: Value = from_slice(kept.more).unwrap_or_default();
    let begun = more.get("scene").map_or(Begun::Later, |scene| Begun::Anew(scene.as_str().map(str::to_owned)));
    let scenes_changed = !same_scenes(old, &base);
    let types = base.types.clone();
    let (new, game) = guard(|| -> Result<(Replay, G)> {
        let mut state = match &begun {
            // From the files, because they are a part of what is accepted.
            Begun::Anew(scene) => State::new(first::<G>(old.seed, scene.as_deref(), &base)?, base),
            Begun::Later => State::<G>::restore_replay(old.seed, &old.start)?,
        };
        let mut recorder = Recorder::new(old.seed, old.from, &state, EVERY);
        let (mut rest, mut tick) = (&old.commands[..], old.from);
        while tick < old.until {
            tick = tick.next();
            let (due, later) = rest.split_at(rest.iter().take_while(|(at, _)| *at == tick).count());
            rest = later;
            let commands = due.iter().map(|(_, bytes)| State::<G>::read_command(bytes)).collect::<Result<Vec<_>>>();
            let commands = commands.map_err(|f| Fault { cause: format!("{} (in tick {})", f.cause, tick.0), ..f })?;
            guard(|| state.step(tick, &commands))
                .map_err(|f| Fault { cause: format!("{} (in tick {})", f.cause, tick.0), ..f })?;
            recorder.record(tick, &commands, &state);
        }
        Ok((recorder.finish(&state), state.game))
    })??;
    // It was left by a panic, which has not come back.
    let mut hashes = old.hashes.clone();
    let mended = hashes.pop_if(|(_, hash)| *hash == UNFINISHED).is_some();
    let differs = first_difference(&hashes, &new.hashes).map(|difference| difference.tick.0);
    let mut answer = json!({
        "same": differs.is_none() && !mended,
        "from": old.from.0,
        "until": old.until.0,
        "differs_at": differs,
        "mended": mended,
        "anew": matches!(begun, Begun::Anew(_)),
        "scenes_changed": scenes_changed,
    });
    let known = more.get("end").is_some();
    if differs.is_some() || mended {
        // Both take the same way, so that only what the game of now knows is compared.
        let shown =
            |bytes: &[u8]| agentengine_reflect::load_with::<G>(bytes, reader(&types)).map(|(game, _)| game.to_value());
        let before = more.get("end").and_then(|end| shown(end.to_string().as_bytes()).ok());
        if let Some(before) = before {
            answer["before"] = before;
            answer["after"] = shown(&agentengine_reflect::save(&game))?;
            answer["marks"] = brief::marks(&game, &types);
        }
    }
    if differs.is_some() || mended || !known {
        let file = |e: std::io::Error| Fault::from(e).at(out.display().to_string(), 0);
        std::fs::write(out, complete(new, &begun, &game).to_bytes()).map_err(file)?;
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_is_found_with_and_without_the_rest() {
        let start = wrap(7, b"{\"a\":1}");
        let kept = unwrap(&start).unwrap();
        assert_eq!((kept.scenes, kept.state, kept.more), (7, &b"{\"a\":1}"[..], &b""[..]));
        let whole = [&start[..start.len() - 1], b",\"more\":{\"end\":2},\"bytes\":\"0000000000000009\"}"].concat();
        let kept = unwrap(&whole).unwrap();
        assert_eq!((kept.scenes, kept.state, kept.more), (7, &b"{\"a\":1}"[..], &b"{\"end\":2}"[..]));
        assert_eq!(from_slice::<Value>(&whole).unwrap()["state"], json!({"a": 1}));
        assert!(unwrap(b"{\"scenes\":\"").is_none() && unwrap(b"").is_none());
    }
}
