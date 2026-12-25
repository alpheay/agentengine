//! What a recording of a game holds beside its commands, and how these are played again in the game of now.
use crate::base::Base;
use crate::bot::Bot;
use crate::brief;
use crate::crash::{UNFINISHED, guard};
use crate::files::Files;
use crate::game::{Game, Settings};
use crate::player::Kept;
use crate::session::{EVERY, State, first, reader};
use agentengine_core::{Fault, Result, Tick};
use agentengine_reflect::serde_json::from_slice;
use agentengine_reflect::{Value, json};
use agentengine_sim::{Difference, Player, Recorder, Replay, Simulation, first_difference};
use agentengine_world::Random;
use std::path::Path;

/// The first state in a recording is an object: this, the hash of the scene files, `STATE` and the state.
const HEAD: &str = "{\"scenes\":\"";
const STATE: &str = "\",\"state\":";
/// Before the state stands what the game had kept for the player, if that was anything, after the number of its bytes.
const KEPT: &str = "\",\"kept\":{\"bytes\":\"";
const VALUES: &str = "\",\"values\":";
const AFTER: &str = "},\"state\":";
/// Then what is known since the recording has ended. The number of its bytes comes last, so that nobody has to read
/// a large state to find it.
const MORE: &str = ",\"more\":";
const BYTES: &str = ",\"bytes\":\"";

pub(crate) struct Opened<'a> {
    /// The hash of the scene files.
    pub scenes: u64,
    pub kept: Kept,
    pub state: &'a [u8],
    more: &'a [u8],
}

pub(crate) fn wrap(scenes: u64, kept: &Kept, state: &[u8]) -> Vec<u8> {
    let head = if kept.is_empty() {
        format!("{HEAD}{scenes:016x}{STATE}")
    } else {
        let values = kept.to_json().to_string();
        format!("{HEAD}{scenes:016x}{KEPT}{:016x}{VALUES}{values}{AFTER}", values.len())
    };
    [head.as_bytes(), state, b"}"].concat()
}

pub(crate) fn unwrap(bytes: &[u8]) -> Option<Opened<'_>> {
    fn number(digits: &[u8]) -> Option<u64> {
        u64::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
    }
    let (scenes, rest) = bytes.strip_prefix(HEAD.as_bytes())?.split_at_checked(16)?;
    let (kept, rest) = match rest.strip_prefix(KEPT.as_bytes()) {
        None => (Kept::default(), rest.strip_prefix(STATE.as_bytes())?),
        Some(rest) => {
            let (count, rest) = rest.split_at_checked(16)?;
            let rest = rest.strip_prefix(VALUES.as_bytes())?;
            let (values, rest) = rest.split_at_checked(usize::try_from(number(count)?).ok()?)?;
            (Kept::from_json(&from_slice(values).ok()?)?, rest.strip_prefix(AFTER.as_bytes())?)
        }
    };
    let state = rest.strip_suffix(b"}")?;
    let split = || {
        let (rest, count) = state.strip_suffix(b"\"")?.split_last_chunk::<16>()?;
        let rest = rest.strip_suffix(BYTES.as_bytes())?;
        let (state, more) = rest.split_at_checked(rest.len().checked_sub(usize::try_from(number(count)?).ok()?)?)?;
        Some((state.strip_suffix(MORE.as_bytes())?, more))
    };
    let (state, more) = split().unwrap_or((state, b""));
    Some(Opened { scenes: number(scenes)?, kept, state, more })
}

/// Where a recording has begun.
#[derive(Clone)]
pub(crate) enum Begun {
    /// In a new game, in this scene if one was asked for.
    Anew(Option<String>),
    Later,
}

/// How it stands in a game that tells it in [`Game::playtest`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    Running,
    Won,
    Lost,
}

impl Standing {
    /// `None` when the game says nothing of it.
    pub fn of<G: Game>(game: &G) -> Option<Self> {
        let mut bot = Bot { acts: false, ..Bot::new(None, Random::new(1)) };
        // It is asked in every state here, also in those in which no bot has ever had to play. What was said before a
        // plan that fits none of them counts.
        _ = guard(|| game.playtest(&mut bot));
        match (bot.said.won, bot.said.lost) {
            (None, None) => None,
            (Some(true), _) => Some(Self::Won),
            (_, Some(true)) => Some(Self::Lost),
            _ => Some(Self::Running),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Won => "won",
            Self::Lost => "lost",
        }
    }
}

/// How it stands now, and since which tick.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Course(Option<(Standing, Tick)>);

impl Course {
    pub fn look<G: Game>(&mut self, tick: Tick, game: &G) {
        let now = Standing::of(game);
        if now != self.0.map(|(standing, _)| standing) {
            self.0 = now.map(|standing| (standing, tick));
        }
    }
    pub fn is_won(&self) -> bool {
        matches!(self.0, Some((Standing::Won, _)))
    }
    /// For whoever plays a recording or makes one: `end` and `end_since`.
    pub fn tell(&self, answer: &mut Value) {
        if let Some((standing, since)) = self.0 {
            answer["end"] = standing.name().into();
            answer["end_since"] = since.0.into();
        }
    }
    /// The same in words.
    pub fn text(&self, until: Tick) -> String {
        match self.0 {
            None => "the game does not say whether it is won".into(),
            Some((Standing::Running, _)) => format!("it is not over at its end, tick {}", until.0),
            Some((standing, since)) => format!("it is {} at tick {}", standing.name(), since.0),
        }
    }
}

/// Add how it began and ended, so that `again` can tell what is different. A game that is won here has to be won
/// whenever this is played.
pub(crate) fn complete<G: Game>(mut replay: Replay, begun: &Begun, end: &G) -> Replay {
    let mut more = match begun {
        Begun::Anew(scene) => json!({"scene": scene}),
        Begun::Later => json!({"later": true}),
    };
    if Standing::of(end) == Some(Standing::Won) {
        more["won"] = true.into();
    }
    let mut more = more.to_string();
    more.pop();
    let more = format!("{more},\"end\":{}}}", end.to_save());
    if replay.start.pop().is_some() {
        replay.start.extend(format!("{MORE}{more}{BYTES}{:016x}\"}}", more.len()).into_bytes());
    }
    replay
}

/// Whether the scene files still mean what they did when a recording was made.
pub(crate) fn same_scenes(replay: &Replay, base: &Base) -> bool {
    unwrap(&replay.start).is_none_or(|opened| opened.scenes == base.scenes.hash())
}

/// Whether the game was won when this was recorded.
pub(crate) fn was_won(replay: &Replay) -> bool {
    let more = unwrap(&replay.start).and_then(|opened| from_slice::<Value>(opened.more).ok());
    more.is_some_and(|more| more["won"] == true)
}

/// Play a recording to its end, also when it comes to another state than it did, for then somebody wants to know what
/// became of it.
pub(crate) fn play<G: Game>(replay: &Replay) -> (Result<Option<Difference>>, Course) {
    let (mut difference, mut agreed, mut course) = (None, None, Course::default());
    let played = guard(|| -> Result<()> {
        let mut player = Player::<State<G>>::new(replay)?;
        let mut hashes = replay.hashes.iter().peekable();
        loop {
            let tick = player.tick();
            course.look(tick, &player.sim().game);
            while difference.is_none()
                && let Some(&(tick, expected)) = hashes.next_if(|(at, _)| *at <= tick)
            {
                let found = player.sim().state_hash();
                if found == expected {
                    agreed = Some(tick);
                } else {
                    difference = Some(Difference { tick, agreed, expected, found });
                }
            }
            if !player.step()? {
                return Ok(());
            }
        }
    });
    let result = match (played.and_then(|played| played), difference) {
        // What comes after the first difference is only for the curious.
        (Err(fault), None) => Err(fault),
        (_, difference) => Ok(difference),
    };
    (result, course)
}

/// Play the commands of a recording in the game as it is now, and write what comes out into `out`. The answer tells
/// what is different. Nothing is written when nothing is, or when the game breaks.
pub(crate) fn again<G: Game>(old: &Replay, folder: &Path, out: &Path) -> Result<Value> {
    old.verify()?;
    let base = Base::open::<G>(folder)?;
    Files::new(folder, &Settings::of::<G>().tables).read(true);
    let opened = unwrap(&old.start).ok_or_else(|| Fault::new("the recording is of another version of the engine"))?;
    let more: Value = from_slice(opened.more).unwrap_or_default();
    let begun = more.get("scene").map_or(Begun::Later, |scene| Begun::Anew(scene.as_str().map(str::to_owned)));
    let scenes_changed = !same_scenes(old, &base);
    let types = base.types.clone();
    let (new, game, course) = guard(|| -> Result<(Replay, G, Course)> {
        let mut state = match &begun {
            // From the files, because they are a part of what is accepted.
            Begun::Anew(scene) => {
                let (game, _) = first::<G>(old.seed, scene.as_deref(), &base, &opened.kept)?;
                State::new(game, base, opened.kept)
            }
            Begun::Later => State::<G>::restore_replay(old.seed, &old.start)?,
        };
        let mut recorder = Recorder::new(old.seed, old.from, &state, EVERY);
        let (mut rest, mut tick) = (&old.commands[..], old.from);
        let mut course = Course::default();
        course.look(tick, &state.game);
        while tick < old.until {
            tick = tick.next();
            let (due, later) = rest.split_at(rest.iter().take_while(|(at, _)| *at == tick).count());
            rest = later;
            let commands = due.iter().map(|(_, bytes)| State::<G>::read_command(bytes)).collect::<Result<Vec<_>>>();
            let commands = commands.map_err(|f| Fault { cause: format!("{} (in tick {})", f.cause, tick.0), ..f })?;
            guard(|| state.step(tick, &commands))
                .map_err(|f| Fault { cause: format!("{} (in tick {})", f.cause, tick.0), ..f })?;
            recorder.record(tick, &commands, &state);
            course.look(tick, &state.game);
        }
        Ok((recorder.finish(&state), state.game, course))
    })??;
    if more["won"] == true && !course.is_won() {
        return Err(Fault::new(format!("this was a game that is won, and now {}", course.text(old.until)))
            .fix("repair the game, or play it anew: `agentengine record FILE SCRIPT --won --replace`"));
    }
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
    course.tell(&mut answer);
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
        for kept in [json!({}), json!({"levels": 3, "name": "a\"}"})] {
            let kept = Kept::from_json(&kept).unwrap();
            let start = wrap(7, &kept, b"{\"a\":1}");
            let opened = unwrap(&start).unwrap();
            assert_eq!((opened.scenes, opened.state, opened.more), (7, &b"{\"a\":1}"[..], &b""[..]));
            assert_eq!(opened.kept, kept);
            let whole = [&start[..start.len() - 1], b",\"more\":{\"end\":2},\"bytes\":\"0000000000000009\"}"].concat();
            let opened = unwrap(&whole).unwrap();
            assert_eq!((opened.scenes, opened.state, opened.more), (7, &b"{\"a\":1}"[..], &b"{\"end\":2}"[..]));
            assert_eq!(opened.kept, kept);
            let value = from_slice::<Value>(&whole).unwrap();
            assert_eq!(
                (&value["state"], value["kept"]["values"]["levels"].as_u64()),
                (&json!({"a": 1}), kept.read("levels").unwrap())
            );
        }
        // A game that keeps nothing has the recordings that it always had.
        assert_eq!(wrap(7, &Kept::default(), b"{}"), b"{\"scenes\":\"0000000000000007\",\"state\":{}}");
        assert!(unwrap(b"{\"scenes\":\"").is_none() && unwrap(b"").is_none());
    }

    /// Three steps to the right win. Whoever takes one to the left has lost.
    #[derive(Clone, agentengine_reflect::Reflect)]
    struct Way {
        at: i32,
        speed: i32,
    }
    impl Game for Way {
        const NAME: &str = "way";
        type Command = i32;
        fn new(_: &mut crate::Start) -> Result<Self> {
            Ok(Self { at: 0, speed: 1 })
        }
        fn step(&mut self, step: &mut crate::Step<i32>) {
            self.at += self.speed * step.commands.iter().sum::<i32>();
        }
        fn playtest(&self, bot: &mut Bot) {
            bot.won(self.at >= 3);
            bot.lost(self.at < 0);
            assert_ne!(self.at, 1, "nobody who plays well comes here");
        }
    }

    #[test]
    fn a_recording_tells_how_it_ends_and_a_win_has_to_stay_one() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("tests/way.replay");
        let mut play = crate::Play::<Way>::in_folder(folder.path(), 1, None).unwrap();
        assert!(play.record(&file).unwrap_err().cause.contains("nothing was played"));
        play.step(4).send(1).step(1);
        assert!(play.record_win(&file).unwrap_err().cause.contains("not won at tick 5") && !file.exists());
        play.record(&file).unwrap();
        let read = |file: &Path| Replay::from_bytes(&std::fs::read(file).unwrap()).unwrap();
        let end = |replay: &Replay| {
            let (difference, course) = super::play::<Way>(replay);
            let mut told = json!({});
            course.tell(&mut told);
            (difference.unwrap().map(|one| one.tick.0), told["end"].clone(), told["end_since"].as_u64())
        };
        assert_eq!(end(&read(&file)), (None, "running".into(), Some(0)));
        assert!(!was_won(&read(&file)));
        play.send(2).step(3);
        // It can be written more than once, and looked at in between.
        play.check().unwrap();
        play.record_win(&file).unwrap();
        let won = read(&file);
        assert!(was_won(&won));
        assert_eq!(end(&won), (None, "won".into(), Some(6)));

        // The same steps in a game in which they lead to the left.
        let (mut other, new) = (won.clone(), folder.path().join("new"));
        assert_eq!(again::<Way>(&won, folder.path(), &new).unwrap()["end"], "won");
        for (_, bytes) in &mut other.commands {
            *bytes = b"-1".to_vec();
        }
        let (at, end, since) = end(&other);
        assert!(at.is_some() && end == "lost" && since == Some(5));
        let fault = again::<Way>(&other, folder.path(), &new).unwrap_err().to_string();
        assert!(fault.contains("lost at tick 5") && fault.contains("--won") && !new.exists(), "{fault}");
    }
}
