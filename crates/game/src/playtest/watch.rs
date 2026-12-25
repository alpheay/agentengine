//! `agentengine watch`: one game of one bot, told from its start to its end with a script that plays it again, or how
//! often such games are won. The bots are those of [`playtest`](super::playtest), but nobody looks around first, where
//! the game itself says what a player would do.
use super::checks::{many, show};
use super::diary::{Diary, Told};
use super::explore::{Explorer, Follower, Root, Shared, plan};
use super::heads::{Closing, Heads};
use super::moves::{Move, script};
use super::player;
use super::report::{clock, counted, spots, table};
use super::runner::Runner;
use super::skill::{Play, Run, SKILLS, Worth, skill, split};
use super::{Ground, Options, ground, rooted, together};
use crate::base::Base;
use crate::film::{Filming, Pick};
use crate::game::Game;
use crate::picture::encode_small;
use agentengine_core::{Fault, Result, Vec3};
use agentengine_reflect::{Value, find, json, write};
use agentengine_world::Random;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

/// What shall be watched.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    /// How often it is won in so many games of each kind, and no diary.
    pub games: Option<usize>,
    pub skills: Vec<usize>,
    /// The first of them is that of the options. None is the usual start.
    pub scenes: Vec<Option<String>>,
    /// Paths, and what they are at the first tick. Several values are several kinds of games.
    pub sets: Vec<(String, Vec<String>)>,
    /// A saved state to begin with.
    pub state: Option<PathBuf>,
    pub seconds: f64,
    /// Tell every line.
    pub all: bool,
}

impl Wish {
    /// `None` if nobody asks for it.
    pub fn read(value: &Value) -> Result<Option<Self>> {
        if value.is_null() {
            return Ok(None);
        }
        let words = |all: &Value| -> Vec<String> {
            all.as_array().into_iter().flatten().filter_map(|one| Some(one.as_str()?.to_owned())).collect()
        };
        let mut skills = words(&value["skills"]).iter().map(|name| skill(name)).collect::<Result<Vec<_>>>()?;
        if skills.is_empty() {
            skills.push(SKILLS.len() - 1);
        }
        let mut scenes: Vec<_> = words(&value["scenes"]).into_iter().map(Some).collect();
        if scenes.is_empty() {
            scenes.push(None);
        }
        let sets = value["set"].as_array().into_iter().flatten();
        Ok(Some(Self {
            games: value["games"].as_u64().map(|n| n.clamp(1, 10_000) as usize),
            skills,
            scenes,
            sets: sets.filter_map(|one| Some((one[0].as_str()?.to_owned(), words(&one[1])))).collect(),
            state: value["state"].as_str().map(PathBuf::from),
            seconds: value["time"].as_f64().unwrap_or(30.).max(0.1),
            all: value["all"] == true,
        }))
    }
}

/// How one kind of game begins.
#[derive(Clone, Default)]
struct Start {
    scene: Option<String>,
    sets: Vec<(String, String)>,
    skill: usize,
}

impl Start {
    fn begin<G: Game>(&self, base: Base, seed: u64, state: Option<&[u8]>) -> Result<Runner<G>> {
        let mut runner = Runner::<G>::begin(base, self.scene.as_deref(), seed)?;
        if let Some(bytes) = state {
            runner.host.session.load(bytes)?;
        }
        let game = &mut runner.host.session.state.game;
        for (path, value) in &self.sets {
            let all = find(game, path)?;
            if all.is_empty() {
                return Err(Fault::new(format!("there is nothing at `{path}` when the game begins")));
            }
            for (path, _) in all {
                write(game, &path, value)?;
            }
        }
        if !self.sets.is_empty() {
            runner.host.session.edited();
        }
        Ok(runner)
    }
    /// All kinds of games that were asked for: each scene, with each skill, with all values.
    fn all(wish: &Wish) -> Vec<Self> {
        let mut all = Vec::new();
        for scene in &wish.scenes {
            for skill in &wish.skills {
                let mut own = vec![Self { scene: scene.clone(), skill: *skill, sets: Vec::new() }];
                for (path, values) in &wish.sets {
                    let with = |start: &Self| {
                        let one = |value: &String| {
                            let mut start = start.clone();
                            start.sets.push((path.clone(), value.clone()));
                            start
                        };
                        values.iter().map(one).collect::<Vec<_>>()
                    };
                    own = own.iter().flat_map(with).collect();
                }
                all.extend(own);
            }
        }
        all
    }
    fn name(&self, wish: &Wish) -> String {
        let mut parts = Vec::new();
        if wish.scenes.len() > 1 {
            parts.extend(self.scene.clone());
        }
        if wish.skills.len() > 1 || wish.scenes.len() == 1 && wish.sets.iter().all(|(_, values)| values.len() < 2) {
            parts.push(SKILLS[self.skill].name.to_owned());
        }
        let several = wish.sets.iter().zip(&self.sets).filter(|((_, values), _)| values.len() > 1);
        parts.extend(several.map(|(_, (path, value))| {
            // `mage` says enough, and `2` does not.
            let says = value.starts_with(char::is_alphabetic) && !["true", "false"].contains(&value.as_str());
            let last = path.rsplit('/').next().unwrap_or(path);
            if says { value.clone() } else { format!("{last} {value}") }
        }));
        parts.join(" ")
    }
}

/// The longest game, in ticks, when nobody says it: five minutes.
const LIMIT: u32 = 18_000;
/// So many copies of the bot help it to think.
const HELPERS: usize = 5;
/// Lines of a diary that somebody reads.
const LINES: usize = 40;
/// Moments that are worth a picture.
const MOMENTS: usize = 6;
/// After so many ticks a state is kept to go back to.
const KEEP: u32 = 60;
/// So many bots look for a way to win, on every computer, or each would find another one.
const LEARNERS: usize = 6;
/// So often each of them goes back and on again, and after how many of these all is sorted.
const TRIES: usize = 900;
const ROUND: usize = 60;
/// So many states each of them can go back to.
const ROOM: usize = 600;

pub fn watch<G: Game>(folder: &Path, options: &Options, wish: &Wish) -> Result<Value> {
    let began = Instant::now();
    let until = began + Duration::from_secs_f64(wish.seconds);
    let Ground { base, rules, paths, first, .. } = ground::<G>(folder, options)?;
    drop(first);
    let state = wish.state.as_ref().map(|file| {
        std::fs::read(file).map_err(|e| Fault::new(format!("{}: {e}", file.display())).fix("`save FILE` writes one"))
    });
    let state = state.transpose()?;
    let kinds = Start::all(wish);
    let mut limit = LIMIT;
    let jobs = if wish.games.is_some() { options.bots() } else { 2 };
    // Each kind of game has to begin at all, before anybody plays.
    for kind in &kinds {
        kind.begin::<G>(base.clone(), options.seed, state.as_deref())?;
    }
    let (common, first) = (base.common(), &kinds[0]);
    // What one bot knows, or several.
    let ground = || {
        let base = Base::with::<G>(common.clone());
        let own = paths.read().map(|paths| paths.clone()).unwrap_or_default();
        let paths = Arc::new(RwLock::new(own));
        let runner = first.begin::<G>(base, options.seed, state.as_deref())?;
        let root = Root { scene: first.scene.clone(), seed: options.seed };
        let root = rooted(runner, (0, root), &rules, &paths)?;
        let shared = Shared::<G>::new(common.clone(), vec![root], rules.clone(), paths, ROOM, jobs);
        if let Ok(mut keys) = shared.keys.lock() {
            keys.timeless = true;
        }
        Ok(shared)
    };
    let hang = |_: usize| {
        let fault = "a tick never ends: the bot gave up after 10 s of computing the same one";
        println!("{}", json!({"fault": format!("{fault}. `agentengine playtest` finds the shortest way to it")}));
        std::process::exit(0);
    };
    let start = first.begin::<G>(base.clone(), options.seed, state.as_deref())?.moment();
    let mut shared = ground()?;
    let says = together(&shared, 1, options.seed, &hang, |bot, _| says_what_to_do(bot, &start, until))?;
    let (mut worth, mut looked) = (Worth::default(), None);
    // Nobody looks around where the game says what to do.
    if !says.into_iter().next().unwrap_or(Ok(false))? {
        // Whoever learns has half of the time.
        let stop = began + Duration::from_secs_f64(wish.seconds * 0.5);
        let (best, found) = learn(&ground, options.seed, &hang, stop)?;
        if best.won.lock().is_ok_and(|won| won.is_some()) {
            looked = Some(found);
        } else {
            // Nobody wants to read of five minutes in which somebody walks around.
            (looked, limit) = (Some(found), LIMIT / 3);
        }
        shared = best;
        let known = together(&shared, 1, options.seed, &hang, |bot, _| known(bot, stop))?;
        worth = known.into_iter().next().ok_or_else(|| Fault::new("the bot has ended before its time"))??;
    }
    let limit = options.limit.unwrap_or(limit);
    let job = Job { folder, options, wish, state: state.as_deref(), shared: &shared, worth: &worth, limit, until };
    let mut told = match wish.games {
        Some(games) => job.rates(&kinds, games, jobs, &hang)?,
        None => job.diary(&kinds[0], &hang)?,
    };
    if let Some(note) = looked
        && let Some(text) = told["text"].as_array_mut()
    {
        text.push(note.into());
    }
    told["seconds"] = began.elapsed().as_secs_f64().into();
    Ok(told)
}

/// Whether [`Game::playtest`] says what a player would do, at the start or a little later.
fn says_what_to_do<G: Game>(bot: &mut Explorer<G>, start: &super::runner::Moment<G>, until: Instant) -> Result<bool> {
    bot.runner.back_to(start);
    for _ in 0..6 {
        if !plan(bot.runner.game(), None, &mut Random::new(1)).is_empty() {
            return Ok(true);
        }
        bot.runner.play(&Move::wait(10));
    }
    // Perhaps only behind the title.
    Ok(Play::run(bot, &Worth::default(), (2, SKILLS[2]), start, 300, until)?.planned)
}

/// Some bots look around for a way to win, each for itself, so that they find the same each time. Gives what the first of
/// them knows that has found one, or else the one that came farthest, and a note about it for the answer.
fn learn<G: Game>(
    ground: &(dyn Fn() -> Result<Shared<G>> + Sync),
    seed: u64,
    hang: &(dyn Fn(usize) + Sync),
    until: Instant,
) -> Result<(Shared<G>, String)> {
    // After how many tries the first one has won.
    let first = AtomicUsize::new(usize::MAX);
    let look = |bot: &mut Explorer<G>| {
        let (mut tries, mut won) = (0, usize::MAX);
        while tries < TRIES && Instant::now() < until {
            bot.explore_for(ROUND as u32, until);
            bot.shared.sort();
            tries += ROUND;
            if won == usize::MAX && bot.shared.won.lock().is_ok_and(|won| won.is_some()) {
                won = tries;
                first.fetch_min(won, Relaxed);
            }
            // The first one goes on for as long again, for a shorter way, and the others are not needed any more.
            let best = first.load(Relaxed);
            if tries >= if won <= best { won.saturating_mul(2) } else { best } {
                break;
            }
        }
        won
    };
    let all = std::thread::scope(|scope| {
        let bots = (0..LEARNERS as u64).map(|i| {
            let (tables, look) = (crate::tuning::apart(), &look);
            scope.spawn(move || {
                crate::tuning::go_on_with(tables);
                let shared = ground()?;
                let won = together(&shared, 1, seed.wrapping_mul(31).wrapping_add(i), hang, |bot, _| look(bot))?;
                let far = shared.archive.lock().map_or(0., |archive| archive.best);
                Ok((won.into_iter().next().unwrap_or(usize::MAX), far, shared))
            })
        });
        let bots: Vec<_> = bots.collect();
        let done = bots.into_iter().map(|bot| bot.join().map_err(|_| Fault::new("a bot has ended before its time"))?);
        done.collect::<Result<Vec<_>>>()
    })?;
    // The first one of those that are as good.
    let best = all.into_iter().min_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    let (won, _, shared) = best.ok_or_else(|| Fault::new("the bots have ended before their time"))?;
    let mut note = "`Game::playtest` does not say what a player would do, so bots have looked around first".to_owned();
    note += if won < usize::MAX { "." } else { ", and have found no way to win." };
    if Instant::now() >= until {
        note += " They had too little time, so the next call can go another way: `--time 1m`.";
    }
    note += " A plan there makes it quick and sure, such as `bot.go(place)`: `agentengine describe playtest`.";
    Ok((shared, note))
}

/// What is worth something on the way that was found.
fn known<G: Game>(bot: &mut Explorer<G>, until: Instant) -> Result<Worth> {
    let shared = bot.shared;
    let pace =
        shared.who.read().ok().and_then(|who| who.as_ref().map(|(_, far)| f64::from(player::TRY) / far.max(1e-6)));
    let known = shared.archive.lock().map(|archive| Worth::of(&archive, pace.unwrap_or(0.)));
    let (mut worth, ends) = known.map_err(|_| Fault::new("the bots have ended before their time"))?;
    worth.learn(bot, &ends, until.max(Instant::now() + Duration::from_millis(500)));
    Ok(worth)
}

/// A game that somebody has followed.
struct Followed {
    told: Told,
    end: String,
    moves: Vec<Move>,
    replay: Vec<u8>,
    /// Of the last state, if the game has one.
    hash: Option<u64>,
    /// What is worth a look, by its tick.
    moments: Vec<(u32, String)>,
    /// Whether there is a picture of them.
    shown: bool,
}

/// One picture of all these moments. For each the game goes back to one of the `kept` states, and plays on from there.
fn shoot<G: Game>(
    runner: &mut Runner<G>,
    kept: &[(u32, super::runner::Moment<G>)],
    moves: &[Move],
    moments: &[(u32, String)],
    file: &Path,
) -> Result<()> {
    let Some((_, first)) = kept.first() else { return Err(Fault::new("nothing was kept")) };
    // The diary counts from the start of the watching, and the game perhaps from that of a saved one.
    let begins = first.tick();
    let says: Vec<(u64, String)> = moments.iter().map(|(at, what)| (begins + u64::from(*at), what.clone())).collect();
    runner.back_to(first);
    // All of the picture: what counts may lie anywhere in it, such as a page.
    let pick = Pick::At(says.iter().map(|(tick, _)| *tick).collect());
    runner.host.film(Filming { pick, says, whole: true, ..Filming::default() })?;
    for (tick, _) in moments {
        // What is seen is also what happened shortly before, such as sparks.
        let near = kept.iter().rev().find(|(own, _)| own + KEEP / 2 <= *tick);
        let (own, moment) = near.map_or((0, first), |(own, moment)| (*own, moment));
        runner.back_to(moment);
        runner.play_all(&split(&split(moves, own).1, tick - own).0);
        runner.host.film_now();
    }
    let strip = runner.host.filmed()?;
    std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
    encode_small(&strip.picture, file)
}

struct Job<'a, G: Game> {
    folder: &'a Path,
    options: &'a Options,
    wish: &'a Wish,
    state: Option<&'a [u8]>,
    shared: &'a Shared<G>,
    worth: &'a Worth,
    limit: u32,
    until: Instant,
}

impl<G: Game> Job<'_, G> {
    /// One game of a bot. The same kind with the same seed is always the same game, in a diary and in a table.
    fn play(&self, bot: &mut Explorer<G>, kind: &Start, seed: u64) -> Result<Run> {
        bot.policy.random = Random::new(seed * 31 + kind.skill as u64);
        let start = kind.begin::<G>(bot.runner.host.session.base().clone(), seed, self.state)?.moment();
        Play::run(bot, self.worth, (kind.skill, SKILLS[kind.skill]), &start, self.limit, self.until)
    }

    /// The words after `agentengine run` or `watch` that begin the same game.
    fn how(&self, kind: &Start, seed: u64) -> String {
        let mut words = Vec::new();
        words.extend(kind.scene.as_ref().map(|scene| format!("--scene {scene}")));
        words.extend(
            self.wish
                .state
                .as_ref()
                .map(|file| format!("--state {}", file.strip_prefix(self.folder).unwrap_or(file).display())),
        );
        if seed != 1 {
            words.push(format!("--seed {seed}"));
        }
        words.iter().map(|word| format!("{word} ")).collect()
    }

    fn diary(&self, kind: &Start, hang: &(dyn Fn(usize) + Sync)) -> Result<Value> {
        let (seed, skill) = (self.options.seed, SKILLS[kind.skill].name);
        // One plays, and the other one does the same in a new game and tells it. So what is told is what the script plays,
        // and nobody waits for a second game.
        let (sender, receiver) = std::sync::mpsc::channel();
        let (sender, receiver) = (Mutex::new(Some(sender)), Mutex::new(Some(receiver)));
        let hash = Mutex::new(0);
        let heads = Arc::new(Heads::default());
        let parts =
            together(self.shared, 2 + self.options.bots().saturating_sub(2).min(HELPERS), seed, hang, |bot, me| {
                if me > 1 {
                    heads.help(bot);
                    return Ok(None);
                }
                if me > 0 {
                    let moves = receiver.lock().ok().and_then(|mut all| all.take());
                    return moves.map(|moves| self.follow(kind, seed, moves)).transpose();
                }
                let _closing = Closing(&heads);
                bot.heads = heads.clone();
                let sender = sender.lock().ok().and_then(|mut all| all.take());
                bot.follower = sender.map(|sender| -> Follower<G> {
                    Box::new(move |moves, _, _| {
                        // Whoever plays goes on alone, and the other one tells why it has stopped.
                        let _ = sender.send(moves.to_vec());
                        true
                    })
                });
                let done = self.play(bot, kind, seed);
                // The other one hears that this was all.
                bot.follower = None;
                if let Ok(mut hash) = hash.lock() {
                    *hash = bot.runner.host.session.hash();
                }
                done.map(|_| None)
            })?;
        let parts = parts.into_iter().collect::<Result<Vec<_>>>()?;
        let one = parts.into_iter().flatten().next().ok_or_else(|| Fault::new("the bot has ended before its time"))?;
        let Followed { told, end, moves, replay, moments, shown: is_shown, .. } = one;
        let is_same = one.hash.is_none_or(|own| hash.lock().is_ok_and(|hash| *hash == own));

        let (won, lost) = (end == "won", end == "lost");
        let time = clock(told.ticks().into());
        let how = match (won, lost) {
            (true, _) => format!("won in {time}"),
            (_, true) => format!("lost after {time}"),
            _ if end.starts_with("goes on") => format!("neither won nor lost in {time}"),
            _ => format!("over after {time}: {end}"),
        };
        let begins = self.how(kind, seed);
        let command = |file: &str| format!("agentengine run {begins}{file}");
        let (place, name) = (kind.scene.as_deref().unwrap_or(G::NAME), self.file(kind, seed));
        let shown = format!(".x/watch/{name}");
        let sets: String = kind.sets.iter().map(|(path, value)| format!("set {} {value}\n", quoted(path))).collect();
        let play = command(&format!("{shown}.play"));
        let head = format!("# A bot, {skill}, in {place} with seed {seed}: {how}\n# {play}\n");
        let out = self.folder.join(".x/watch");
        std::fs::create_dir_all(&out)?;
        std::fs::write(out.join(format!("{name}.play")), format!("{head}{sets}{}", script(&moves)))?;
        std::fs::write(out.join(format!("{name}.replay")), replay)?;

        let mut text = vec![format!("{place}, a bot that is `{skill}`, seed {seed}: {how}"), String::new()];
        text.extend(told.text());
        text.push(String::new());
        if !is_same {
            text.push(
                "warning: the same keys have not led to the same state a second time. The diary is that of the script. \
                 Something counts that is not in the state: `agentengine playtest` looks for it"
                    .into(),
            );
        }
        if told.is_empty() && !won && !lost {
            let names = self.shared.base().names::<G>();
            let names = if names.is_empty() { String::new() } else { format!(" The scenes: {}.", names.join(", ")) };
            text.push(format!(
                "Nothing has happened. Perhaps this is a title, and `Game::playtest` says nothing of how a game begins \
                 there: `bot.click(\"menu/play\")`. `--scene NAME` begins elsewhere.{names}"
            ));
        }
        text.push(format!("Play it again  {play}"));
        let ticks: Vec<String> = moments.iter().map(|(tick, _)| tick.to_string()).collect();
        text.push(format!("Worth a look   ticks {}", ticks.join(", ")));
        let look = moments.iter().map(|(tick, what)| json!({"tick": tick, "what": what})).collect::<Value>();
        Ok(json!({
            "text": text, "scene": kind.scene, "skill": skill, "seed": seed, "won": won, "lost": lost, "end": end,
            "ticks": told.ticks(), "lines": told.data(), "look": look, "same": is_same,
            "script": format!("{shown}.play"), "replay": format!("{shown}.replay"), "picture": is_shown.then(|| format!("{shown}.png")),
        }))
    }
    /// The files of a game, without an ending.
    fn file(&self, kind: &Start, seed: u64) -> String {
        let place = kind.scene.as_deref().unwrap_or(G::NAME);
        format!("{}-{}-{seed}", place.replace(['/', ' '], "-"), SKILLS[kind.skill].name)
    }

    /// The same moves in a new game, tick by tick.
    fn follow(&self, kind: &Start, seed: u64, all: Receiver<Vec<Move>>) -> Result<Followed> {
        let rules = &self.shared.rules;

        let mut runner = kind.begin::<G>(self.shared.base(), seed, self.state)?;
        if self.options.pictures {
            // By the end of the game it is open.
            runner.host.warm();
        }
        let who = self.shared.who.read().ok().and_then(|who| Some(who.as_ref()?.0.clone()));
        let mut diary = Diary::new(&runner.host, self.shared.paths.clone(), who);
        diary.look(&runner.host, rules);
        runner.host.session.record()?;
        let (mut moves, mut end, mut replay): (Vec<Move>, Option<String>, _) = (Vec::new(), None, None);
        // States to go back to for the pictures, fewer when there are many.
        let (mut kept, mut every, mut tick) = (vec![(0, runner.moment())], KEEP, 0);
        for one in all.iter().flatten() {
            let mut now = Move { ticks: 1, ..one.clone() };
            let (mut ticks, mut act) = (0, one.act.clone());
            for _ in 0..one.ticks.max(1) {
                diary.hands(&now);
                let done = runner.play(&now);
                // What the interface refuses has no effect here, and would end a script.
                act = act.filter(|_| now.act.is_none() || !done.refused);
                now = now.after();
                if end.is_some() {
                    // Only to compare how both have ended.
                    continue;
                }
                (ticks, tick) = (ticks + 1, tick + 1);
                let said = diary.look(&runner.host, rules);
                end = if let Some(fault) = done.broken {
                    Some(format!("the game breaks: {}", fault.cause))
                } else if said.won == Some(true) {
                    Some("won".into())
                } else if said.lost == Some(true) {
                    Some("lost".into())
                } else {
                    done.quit.then(|| "the game ends itself".into())
                };
                if end.is_some() {
                    replay = Some(runner.host.session.finish()?);
                } else if self.options.pictures && tick % every == 0 {
                    kept.push((tick, runner.moment()));
                    if kept.len() > 64 {
                        every *= 2;
                        kept.retain(|(tick, _)| tick % every == 0);
                    }
                }
            }
            if ticks > 0 {
                moves.push(Move { ticks, act, ..one });
            }
        }
        let hash = runner.host.session.broken.is_none().then(|| runner.host.session.hash());
        let replay = replay.map_or_else(|| runner.host.session.finish(), Ok)?;
        let end = end.unwrap_or_else(|| match tick >= self.limit {
            true => "goes on: `--limit` lets it play longer".into(),
            false => format!("goes on: the bot has thought for {:.0} s, and `--time` gives it more", self.wish.seconds),
        });
        let told = diary.finish(end.clone(), if self.wish.all { usize::MAX } else { LINES });
        let moments = told.moments(MOMENTS);
        let file = self.folder.join(".x/watch").join(format!("{}.png", self.file(kind, seed)));
        // That of another run would show something else.
        let _ = std::fs::remove_file(&file);
        // Nothing is told of a computer without a graphics card.
        let shown = self.options.pictures
            && !moments.is_empty()
            && crate::crash::guard(|| shoot(&mut runner, &kept, &moves, &moments, &file))
                .is_ok_and(|done| done.is_ok());
        Ok(Followed { told, end, moves, replay: replay.to_bytes(), hash, moments, shown })
    }

    fn rates(&self, kinds: &[Start], games: usize, jobs: usize, hang: &(dyn Fn(usize) + Sync)) -> Result<Value> {
        let (next, total) = (AtomicUsize::new(0), kinds.len() * games);
        let faults: Mutex<BTreeMap<String, u64>> = Mutex::default();
        let began = Instant::now();
        let all = together(self.shared, jobs, self.options.seed, hang, |bot, _| {
            let (mut own, mut took): (Vec<(usize, Run)>, f64) = (Vec::new(), 0.);
            loop {
                let number = next.load(Relaxed);
                // Each kind of game gets its first one before any gets its second. And nobody begins what they cannot end.
                let left = self.until.saturating_duration_since(Instant::now()).as_secs_f64();
                if number >= total || left < took * 1.1 || left <= 0. {
                    return own;
                }
                if next.compare_exchange(number, number + 1, Relaxed, Relaxed).is_err() {
                    continue;
                }
                let (kind, seed) = (number % kinds.len(), self.options.seed + (number / kinds.len()) as u64);
                let from = Instant::now();
                match self.play(bot, &kinds[kind], seed) {
                    Ok(run) => own.push((
                        kind,
                        Run { moves: Vec::new(), trail: run.trail.last().copied().into_iter().collect(), ..run },
                    )),
                    Err(fault) => {
                        if let Ok(mut faults) = faults.lock() {
                            faults.entry(fault.cause).or_insert(seed);
                        }
                    }
                }
                took = took.max(from.elapsed().as_secs_f64());
            }
        })?;
        let mut all: Vec<(usize, Run)> = all.into_iter().flatten().collect();
        all.sort_by_key(|(kind, run)| (*kind, run.seed));
        let rows: Vec<(String, Vec<&Run>)> = kinds
            .iter()
            .enumerate()
            .map(|(i, kind)| {
                (kind.name(self.wish), all.iter().filter(|(own, _)| *own == i).map(|(_, run)| run).collect())
            })
            .collect();
        let ended = all.iter().filter(|(_, run)| !run.cut).count();
        let place = match &self.wish.scenes[..] {
            [Some(scene)] => scene.as_str(),
            _ => G::NAME,
        };
        let long = clock(self.limit.into());
        let seconds = began.elapsed().as_secs_f64();
        let mut text =
            vec![format!("{place}: {} in {seconds:.1} s, each {long} at most", many(ended, "game")), String::new()];
        text.extend(table(&rows.iter().filter(|(_, own)| !own.is_empty()).cloned().collect::<Vec<_>>()));
        text.push(String::new());
        let mut data = Vec::new();
        for ((name, own), kind) in rows.iter().zip(kinds) {
            let seeds =
                |is: &dyn Fn(&Run) -> bool| own.iter().filter(|run| is(run)).map(|run| run.seed).collect::<Vec<_>>();
            let (won, lost) = (seeds(&|run| run.won), seeds(&|run| run.lost));
            let late = seeds(&|run| !run.won && !run.lost && !run.cut);
            let mut parts: Vec<String> = Vec::new();
            let died = spots(own);
            if !died.is_empty() {
                let of: usize = died.iter().map(|(_, count)| count).sum();
                let all = died.iter().take(3).map(|(at, count)| format!("{} ({count} of {of})", show(*at)));
                // Whoever comes in last in a race is not dead.
                let is = if of > lost.len() { "dies" } else { "loses" };
                parts.push(format!("{is} at {}", all.collect::<Vec<_>>().join("; ")));
            }
            let stands: Vec<Vec3> =
                own.iter().filter(|run| late.contains(&run.seed)).filter_map(|run| Some(run.trail.last()?.1)).collect();
            if !stands.is_empty() {
                let all = stands.iter().take(3).map(|at| show(*at)).collect::<Vec<_>>().join("; ");
                parts.push(format!("at the end of the time at {all}"));
            }
            for (what, seeds) in [("lost", &lost), ("not over", &late)] {
                // With one game of each kind the table says it already.
                if !seeds.is_empty() && games > 1 {
                    let all: Vec<String> = seeds.iter().take(8).map(u64::to_string).collect();
                    parts.push(format!(
                        "{what} with seed {}{}",
                        all.join(", "),
                        if seeds.len() > 8 { " .." } else { "" }
                    ));
                }
            }
            if !parts.is_empty() {
                text.push(format!("  {name}: {}", parts.join(", ")));
            }
            let mut row = counted(own);
            row["name"] = name.as_str().into();
            row["scene"] = json!(kind.scene);
            row["skill"] = SKILLS[kind.skill].name.into();
            row["set"] = kind.sets.iter().map(|(path, value)| (path.clone(), Value::from(value.as_str()))).collect();
            row["seeds"] = json!({"won": won, "lost": lost, "late": late});
            row["died"] = died.iter().map(|(at, count)| json!({"at": [at.x, at.y, at.z], "times": count})).collect();
            data.push(row);
        }
        for (fault, seed) in faults.into_inner().unwrap_or_default() {
            text.push(format!("  seed {seed} does not begin: {fault}"));
        }
        for path in no_difference(kinds, &all) {
            text.push(format!(
                "  `{path}` makes no difference: the games are the same with each value. Perhaps it is read only before the \
                 first tick, and another path has what counts then: `state` shows all"
            ));
        }
        let missing = total - ended;
        if missing > 0 {
            let more = (self.wish.seconds * total as f64 / ended.max(1) as f64 * 1.2).ceil();
            text.push(format!(
                "  {missing} of the {total} games were not finished in {:.0} s: `--time {more:.0}s`, or fewer kinds of games",
                self.wish.seconds
            ));
        }
        // One that is worth a diary: rather one that was not won.
        let one = all.iter().filter(|(_, run)| !run.cut).min_by_key(|(_, run)| (run.won, !run.lost));
        if let Some((kind, run)) = one {
            let kind = &kinds[*kind];
            let sets: String = kind
                .sets
                .iter()
                .map(|(path, value)| format!(" --set {}", quoted(&format!("{path}={value}"))))
                .collect();
            text.push(format!(
                "  One of them as a diary: agentengine watch {}--skill {}{sets}",
                self.how(kind, run.seed),
                SKILLS[kind.skill].name
            ));
        }
        Ok(json!({"text": text, "games": ended, "missing": missing, "rows": data}))
    }
}

/// Values that change nothing: with each of them the same seed gives the same game.
fn no_difference<'a>(kinds: &'a [Start], all: &[(usize, Run)]) -> Vec<&'a str> {
    let paths = kinds.first().map_or(&[][..], |kind| &kind.sets);
    let same =
        |a: &Run, b: &Run| (a.ticks, a.won, a.score, a.trail.last()) == (b.ticks, b.won, b.score, b.trail.last());
    let is_idle = |i: &usize| {
        // Two games that differ in nothing but this value.
        let pairs = all.iter().enumerate().flat_map(|(n, one)| all[n + 1..].iter().map(move |other| (one, other)));
        let mut pairs = pairs.filter(|((a, one), (b, other))| {
            let (a, b) = (&kinds[*a], &kinds[*b]);
            let others = a.sets.iter().zip(&b.sets).enumerate().all(|(n, (a, b))| (n == *i) == (a != b));
            others && (&a.scene, a.skill, one.seed) == (&b.scene, b.skill, other.seed) && !one.cut && !other.cut
        });
        pairs.next().is_some_and(|((_, one), (_, other))| same(one, other))
            && pairs.all(|((_, one), (_, other))| same(one, other))
    };
    (0..paths.len()).filter(is_idle).map(|i| paths[i].0.as_str()).collect()
}

fn quoted(path: &str) -> String {
    if path.contains(' ') { format!("{path:?}") } else { path.into() }
}
