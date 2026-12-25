//! What the simulation answers between two ticks.
use super::Status;
use super::port::{Inbox, Request, short};
use crate::{Compare, Meant};
use agentengine_core::{Fault, Result, Tick};
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, VecDeque};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// How long one call of [`SimPort::serve`] may step or wait. The loop that
/// calls it sees its own orders, such as the end of the game, this often.
const SLICE: Duration = Duration::from_millis(20);

/// Parts of the state for somebody who reads them, without what says nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brief {
    pub parts: Vec<(String, Value)>,
    /// How many settings are left out because they have their default.
    pub defaults: usize,
    /// What is left out because only the code itself needs it.
    pub memory: Vec<String>,
}

/// The simulation as a client sees it. The owner of the state implements it.
/// Every call happens between two ticks.
pub trait SimSide {
    /// The last finished tick.
    fn tick(&self) -> Tick;

    /// Compute exactly one tick, and publish it as the loop of the game does.
    fn step(&mut self);

    /// Why no further tick can be computed, for example after a panic that the game has caught.
    /// It is asked after every [`step`](Self::step), and ends `step` and `until` with this fault.
    fn stopped(&self) -> Option<Fault> {
        None
    }

    /// The state changed without a tick. Publish it again, so that a picture
    /// taken now shows it.
    fn publish(&mut self) {}

    /// The state hash that a recording holds.
    fn hash(&self) -> u64;

    /// Every part at a path, with its own path. `*` stands for any characters
    /// within one key and may match nothing; a path without it must exist. The
    /// empty path is the whole state.
    fn state(&self, path: &str) -> Result<Vec<(String, Value)>>;

    /// Like [`state`](Self::state), or [`outline`](Self::outline) with a depth, but short. A path to a single value
    /// always has all of its answer.
    fn brief(&self, path: &str, depth: Option<usize>) -> Result<Brief> {
        let parts = depth.map_or_else(|| self.state(path), |depth| self.outline(path, depth))?;
        Ok(Brief { parts, ..Brief::default() })
    }

    /// Like [`state`](Self::state), but only down to `depth`: `{12}` stands for a part with 12 parts.
    fn outline(&self, path: &str, _depth: usize) -> Result<Vec<(String, Value)>> {
        self.state(path)
    }

    /// What a client has written to compare with the parts at a path, as [`state`](Self::state) writes it, such as `you`
    /// for `You`. A fault if it can never be there. `compare` is one that [asks for the same](Compare::is_for_same).
    fn meant(&self, _path: &str, _compare: Compare, text: &str) -> Result<Meant> {
        Ok(Meant { text: text.to_owned(), variant: false })
    }

    /// The types of commands and state with their comments and limits, for somebody who has not
    /// read the code. `about` is the name of a type or a part of it. Empty is everything.
    fn describe(&self, _about: &str) -> Result<String> {
        Err(Fault::new("this game does not describe its types"))
    }

    /// The whole state, from which [`load`](Self::load) goes on.
    fn save(&self) -> Result<Vec<u8>> {
        Err(Fault::new("this game cannot save its state here"))
    }

    /// Put a saved state in place of the present one.
    fn load(&mut self, _state: &[u8]) -> Result<()> {
        Err(Fault::new("this game cannot load a state here"))
    }

    /// Change a part of the state, written as JSON or as plain text.
    fn set(&mut self, path: &str, text: &str) -> Result<()>;

    /// Queue one command for the next tick, as if the player had given it.
    fn send(&mut self, command: &Value) -> Result<()>;

    /// Start to record commands and hashes from the present state.
    fn record(&mut self) -> Result<()>;

    /// How it stands in the game that is recorded: `{"end": "won", "end_since": 812}`, or `running` or `lost`. Null when
    /// the game says nothing of it.
    fn standing(&self) -> Value {
        Value::Null
    }

    /// End the recording and return the replay file.
    fn finish(&mut self) -> Result<Vec<u8>>;

    /// What has changed the state since [`record`](Self::record) besides commands and the verbs `set`, `scenario` and
    /// `load`, such as a panel in the window. The recording is then marked, because it does not lead there.
    fn astray(&self) -> Option<String> {
        None
    }

    /// What happened after a tick, oldest first, as far as the game remembers. Work that the game does beside its ticks
    /// can be asked first how it went.
    fn log(&mut self, since: Tick) -> Vec<(Tick, Value)>;

    /// How long the last ticks took to compute, as many as the game remembers.
    fn times(&self) -> Vec<Duration>;

    /// The names that [`scenario`](Self::scenario) knows.
    fn scenarios(&self) -> Vec<String> {
        Vec::new()
    }

    /// Put a prepared state in place of the present one.
    fn scenario(&mut self, name: &str) -> Result<()> {
        Err(Fault::new(format!("there is no scenario `{name}`")))
    }

    /// End the game as the player would, so that it saves. Only start that here.
    fn quit(&mut self) -> Result<()>;

    /// A verb of the game itself. `None` when there is no such verb.
    fn other(&mut self, _verb: &str, _args: &Value) -> Option<Result<Value>> {
        None
    }
}

/// What the loop of the simulation does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "a client may want the world to stand still"]
pub enum Flow {
    Run,
    /// Compute no tick. Look for own orders and call `serve` again at once: it
    /// waits by itself. The time of this call must not be caught up.
    Hold,
}

/// Belongs to the thread of the simulation.
pub struct SimPort {
    inbox: Inbox,
    status: Arc<Status>,
    /// A client holds the world still.
    held: bool,
    /// Work that takes many ticks, one after the other.
    jobs: VecDeque<Job>,
    recording: Option<Recording>,
}

struct Job {
    request: Request,
    done: u64,
    most: u64,
    until: Option<Until>,
    /// What ends it before that. The client hears which of them it was.
    unless: Vec<Until>,
    /// The client wants to hear how far it is after this time.
    patience: Option<Duration>,
    began: Option<Instant>,
    /// The end of the steps is no error, because the client goes on by itself.
    soft: bool,
}

struct Until {
    path: String,
    compare: Compare,
    text: String,
    /// What the text means there. `None` as long as nothing is there that could tell.
    value: Option<Meant>,
}

struct Recording {
    file: Option<PathBuf>,
    /// The first change that did not come from a command.
    edited: Option<String>,
}

impl SimPort {
    pub(super) const VERBS: [&str; 18] = [
        "state",
        "meant",
        "set",
        "hash",
        "pause",
        "resume",
        "step",
        "until",
        "send",
        "scenario",
        "scenarios",
        "record",
        "log",
        "stats",
        "quit",
        "describe",
        "save",
        "load",
    ];

    pub(super) fn new(inbox: Inbox, status: Arc<Status>) -> Self {
        Self { inbox, status, held: false, jobs: VecDeque::new(), recording: None }
    }

    /// Hold the world from now on, as if a client had asked for it. A game without a window begins like
    /// this, so that nothing passes before somebody looks.
    pub fn hold(&mut self) {
        self.held = true;
        self.status.held.store(true, Ordering::Release);
    }

    /// Let it go on, as `resume` does, for a key in the window.
    pub fn release(&mut self) {
        self.held = false;
        self.status.held.store(false, Ordering::Release);
    }

    /// Whether the world is held still.
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// Answer what clients have asked. Call it before every tick. Without a
    /// request this only notes the tick and looks at one atomic number.
    #[inline]
    pub fn serve(&mut self, game: &mut impl SimSide) -> Flow {
        self.status.note(game.tick());
        if !self.held && self.jobs.is_empty() && self.inbox.is_empty() {
            return Flow::Run;
        }
        self.work(game)
    }

    #[cold]
    fn work(&mut self, game: &mut impl SimSide) -> Flow {
        for _ in 0..self.inbox.len() {
            let Some(request) = self.inbox.take() else { break };
            self.handle(request, game);
        }
        if self.held && self.jobs.is_empty() {
            if let Some(request) = self.inbox.wait(SLICE) {
                self.handle(request, game);
            }
        }
        self.advance(game);
        if self.status.closing.load(Ordering::Acquire) {
            // Nobody is left who could let the world go on.
            self.held = false;
            self.jobs.clear();
        }
        self.status.held.store(self.held, Ordering::Release);
        if self.held || !self.jobs.is_empty() { Flow::Hold } else { Flow::Run }
    }

    fn handle(&mut self, request: Request, game: &mut impl SimSide) {
        let result = match request.verb.as_str() {
            "step" | "until" => match Job::read(&request, game) {
                Ok((most, until, unless)) => {
                    self.held = true;
                    let patience = request.args()["ms"].as_u64().map(Duration::from_millis);
                    let soft = request.args()["soft"] == true;
                    return self.jobs.push_back(Job {
                        request,
                        done: 0,
                        most,
                        until,
                        unless,
                        patience,
                        began: None,
                        soft,
                    });
                }
                Err(fault) => Err(fault),
            },
            "state" => state(&request, game),
            "meant" => meant(&request, game).map(|(_, meant)| json!({"text": meant.text, "variant": meant.variant})),
            "hash" => Ok(format!("{:016x}", game.hash()).into()),
            "set" => self.set(&request, game),
            "pause" | "resume" => {
                self.held = request.verb == "pause";
                Ok(Value::Null)
            }
            "send" => game.send(&request.args()["command"]).map(|()| Value::Null),
            "scenarios" => Ok(game.scenarios().into()),
            "scenario" => self.scenario(&request, game),
            "record" => self.record(&request, game),
            "log" => request.whole("since").map(|since| {
                let entry = |(tick, event): (Tick, Value)| json!({"tick": tick.0, "event": event});
                game.log(Tick(since)).into_iter().map(entry).collect()
            }),
            "stats" => Ok(stats(game.times())),
            "describe" => {
                let about = &request.args()["about"];
                game.describe(about.as_str().unwrap_or_default()).map(Value::from)
            }
            "save" => write(&request, game),
            "load" => self.load(&request, game),
            "quit" => game.quit().map(|()| {
                self.held = false;
                self.jobs.clear();
                Value::Null
            }),
            verb => match game.other(verb, request.args()) {
                Some(result) => result,
                None => return request.unknown(),
            },
        };
        self.status.held.store(self.held, Ordering::Release);
        request.answer(game.tick(), result);
    }

    fn set(&mut self, request: &Request, game: &mut impl SimSide) -> Result<Value> {
        let (path, text) = (request.path("path")?, request.text("text")?);
        game.set(path, text)?;
        self.edited(game, &format!("set {path}"));
        match game.state(path) {
            // As the state now has it, for example with a rounded number.
            Ok(mut found) => Ok(found.pop().map_or(Value::Null, |(_, value)| value)),
            // It was taken out, and that nothing is there any more is as wanted.
            Err(_) if text.trim() == "null" => Ok(Value::Null),
            Err(fault) => Err(fault),
        }
    }

    fn scenario(&mut self, request: &Request, game: &mut impl SimSide) -> Result<Value> {
        let name = request.text("name")?;
        game.scenario(name)?;
        self.edited(game, &format!("scenario {name}"));
        Ok(Value::Null)
    }

    fn load(&mut self, request: &Request, game: &mut impl SimSide) -> Result<Value> {
        let file = request.file("file")?;
        let state = std::fs::read(&file).map_err(|e| Fault::from(e).at(file.to_string_lossy(), 0))?;
        game.load(&state)?;
        self.edited(game, "load");
        Ok(Value::Null)
    }

    /// The state changed without a command.
    fn edited(&mut self, game: &mut impl SimSide, how: &str) {
        game.publish();
        if let Some(recording) = &mut self.recording {
            recording.edited.get_or_insert_with(|| format!("{how} at tick {}", game.tick().0));
        }
    }

    fn record(&mut self, request: &Request, game: &mut impl SimSide) -> Result<Value> {
        let given = if request.args()["file"].is_null() { None } else { Some(request.file("file")?) };
        given.as_deref().map_or(Ok(()), unused)?;
        match (request.text("action")?, &self.recording) {
            ("start", None) => {
                game.record()?;
                self.recording = Some(Recording { file: given, edited: None });
                Ok(Value::Null)
            }
            ("start", Some(_)) => Err(Fault::new("a recording is already running").fix("stop it first")),
            ("stop", Some(recording)) => {
                let file = given.or_else(|| recording.file.clone());
                let file = file.ok_or_else(|| Fault::new("the recording needs a file").fix("name one with `stop`"))?;
                unused(&file)?;
                let standing = game.standing();
                if request.args()["won"] == true && standing["end"] != "won" {
                    self.recording = None;
                    game.finish()?;
                    return Err(not_won(&standing, game.tick()));
                }
                // It is over, also when the game has nothing to show for it.
                let edited = self.recording.take().and_then(|recording| recording.edited).or_else(|| game.astray());
                let replay = game.finish()?;
                save(&file, &replay, edited.as_deref()).map_err(|e| Fault::from(e).at(file.to_string_lossy(), 0))?;
                let mut answer = json!({"file": file.to_string_lossy(), "bytes": replay.len(), "edited": edited});
                if let (Some(answer), Some(standing)) = (answer.as_object_mut(), standing.as_object()) {
                    answer.extend(standing.clone());
                }
                Ok(answer)
            }
            ("stop", None) => Err(Fault::new("no recording is running")),
            ("ask", running) => Ok(json!({"running": running.is_some()})),
            (other, _) => Err(Fault::new(format!("`record` needs start, stop or ask, not `{other}`"))),
        }
    }

    /// Go on with the first job for one slice.
    fn advance(&mut self, game: &mut impl SimSide) {
        let began = Instant::now();
        let mut stepped = false;
        while let Some(job) = self.jobs.front_mut() {
            let late = began.duration_since(*job.began.get_or_insert(began));
            let result = if job.request.is_abandoned() {
                // The client is gone, for example with Ctrl-C.
                Some(Ok(Value::Null))
            } else {
                let unfinished = || job.patience.is_some_and(|patience| late >= patience);
                job.result(game).or_else(|| unfinished().then(|| Ok(json!({"steps": job.done, "unfinished": true}))))
            };
            if let Some(result) = result {
                if let Some(job) = self.jobs.pop_front() {
                    job.request.answer(game.tick(), result);
                }
                continue;
            }
            // Only after the look that follows a step, since the state can change until the next
            // call. And not before a step, or a slow look would use up every slice.
            if stepped && began.elapsed() >= SLICE {
                return;
            }
            game.step();
            self.status.note(game.tick());
            stepped = true;
            if let Some(fault) = game.stopped() {
                for job in std::mem::take(&mut self.jobs) {
                    job.request.answer(game.tick(), Err(fault.clone()));
                }
                return;
            }
            if let Some(job) = self.jobs.front_mut() {
                job.done += 1;
            }
        }
    }
}

impl Job {
    /// The most ticks that the work may take, and what ends it before.
    fn read(request: &Request, game: &impl SimSide) -> Result<(u64, Option<Until>, Vec<Until>)> {
        if request.verb == "step" {
            return Ok((request.whole("count")?, None, Vec::new()));
        }
        let until = Until::read(request.args(), game)?;
        let unless = request.args()["unless"].as_array().into_iter().flatten();
        Ok((request.whole("max")?, Some(until), unless.map(|one| Until::read(one, game)).collect::<Result<_>>()?))
    }

    /// `None` while there are ticks to compute.
    fn result(&self, game: &impl SimSide) -> Option<Result<Value>> {
        let Some(until) = &self.until else {
            return (self.done >= self.most).then(|| Ok(json!({"steps": self.done})));
        };
        for (i, one) in std::iter::once(until).chain(&self.unless).enumerate() {
            match one.found(game) {
                Ok(Some((path, value))) => {
                    let mut answer = json!({"steps": self.done, "path": path, "value": value});
                    if i > 0 {
                        answer["unless"] = (i - 1).into();
                    }
                    return Some(Ok(answer));
                }
                Ok(None) => {}
                Err(fault) => return Some(Err(fault)),
            }
        }
        (self.done >= self.most).then(|| {
            if self.soft {
                return Ok(json!({"steps": self.done, "unfinished": true}));
            }
            let parts = game.state(&until.path).unwrap_or_default();
            let last = match &parts[..] {
                [] => "nothing is there".to_owned(),
                [(_, value)] => format!("it is {value}"),
                more => format!("none of {} parts is", more.len()),
            };
            Err(Fault::new(format!("`{}` did not get there in {} ticks: {last}", until.path, self.done)))
        })
    }
}

impl Until {
    /// A wrong path or value should not cost all the ticks. A path with a star may still come into being, and so may what
    /// the client waits for, and what is in a part that is empty now.
    fn read(args: &Value, game: &impl SimSide) -> Result<Self> {
        let word = |name: &str| args[name].as_str().ok_or_else(|| Fault::new(format!("`until` needs a text `{name}`")));
        let (path, compare) = (word("path")?, compare(word("compare")?)?);
        short(path)?;
        let text = if compare.is_alone() { "" } else { word("value")? };
        let mut until = Self { path: path.to_owned(), compare, text: text.to_owned(), value: None };
        let there = if compare == Compare::There { Ok(()) } else { game.state(path).map(|_| ()) };
        match there.and_then(|()| until.meaning(game)) {
            Ok(value) => until.value = Some(value),
            Err(fault) if !is_in_nothing(game, path) => return Err(fault),
            Err(_) => {}
        }
        Ok(until)
    }

    fn meaning(&self, game: &impl SimSide) -> Result<Meant> {
        if self.compare.is_for_same() {
            game.meant(&self.path, self.compare, &self.text)
        } else {
            Ok(Meant { text: self.text.clone(), variant: false })
        }
    }

    /// The part that fits, if there is one now.
    fn found(&self, game: &impl SimSide) -> Result<Option<(String, Value)>> {
        // A part can disappear, and come back.
        let parts = game.state(&self.path).unwrap_or_default();
        if parts.is_empty() {
            return Ok((self.compare == Compare::Gone).then(|| (self.path.clone(), Value::Null)));
        }
        let late = if self.value.is_none() { Some(self.meaning(game)?) } else { None };
        let Some(meant) = late.as_ref().or(self.value.as_ref()) else { return Ok(None) };
        for (path, value) in parts {
            if meant.fits(self.compare, &value).map_err(|cause| Fault::new(format!("{path}: {cause}")))? {
                return Ok(Some((path, value)));
            }
        }
        Ok(None)
    }
}

/// Whether a part before the end of a path is empty now, such as the page that nobody has opened yet, or a list that is
/// still shorter.
fn is_in_nothing(game: &impl SimSide, path: &str) -> bool {
    path.match_indices('/').any(|(end, _)| {
        let is_number = path[end + 1..].split('/').next().is_some_and(|key| key.parse::<usize>().is_ok());
        let parts = game.state(&path[..end]).unwrap_or_default();
        !parts.is_empty() && parts.iter().all(|(_, value)| value.is_null() || is_number && value.is_array())
    })
}

fn compare(text: &str) -> Result<Compare> {
    Compare::read(text)
        .ok_or_else(|| Fault::new(format!("`{text}` is no comparison")).fix(format!("use {}", Compare::WORDS)))
}

/// The comparison of a request, and what it compares with.
fn meant(request: &Request, game: &impl SimSide) -> Result<(Compare, Meant)> {
    let (path, compare) = (request.path("path")?, compare(request.text("compare")?)?);
    if compare.is_alone() {
        return Ok((compare, Meant::default()));
    }
    let text = request.text("value")?;
    let meant = if compare.is_for_same() {
        game.meant(path, compare, text)?
    } else {
        Meant { text: text.to_owned(), variant: false }
    };
    Ok((compare, meant))
}

fn state(request: &Request, game: &impl SimSide) -> Result<Value> {
    let depth = if request.args()["depth"].is_null() { None } else { Some(request.whole("depth")?) };
    let depth = depth.map(|depth| usize::try_from(depth).unwrap_or(usize::MAX));
    let mut found = Map::new();
    if request.args()["brief"] == true {
        let (mut defaults, mut memory) = (0, BTreeSet::new());
        for path in request.paths("paths")? {
            let brief = game.brief(&path, depth)?;
            found.extend(brief.parts);
            defaults += brief.defaults;
            memory.extend(brief.memory);
        }
        return Ok(json!({"values": found, "left_out": {"defaults": defaults, "memory": memory}}));
    }
    for path in request.paths("paths")? {
        found.extend(match depth {
            Some(depth) => game.outline(&path, depth)?,
            None => game.state(&path)?,
        });
    }
    Ok(found.into())
}

/// The state in a file of its own. It replaces an older one only when it is complete.
fn write(request: &Request, game: &impl SimSide) -> Result<Value> {
    let file = request.file("file")?;
    let state = game.save()?;
    let new = file.with_extension(format!("{}.new", std::process::id()));
    let fault = |e: std::io::Error| Fault::from(e).at(file.to_string_lossy(), 0);
    let done = std::fs::write(&new, &state).and_then(|()| std::fs::rename(&new, &file));
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done.map_err(fault)?;
    Ok(json!({"file": file.to_string_lossy(), "bytes": state.len()}))
}

fn stats(mut times: Vec<Duration>) -> Value {
    times.sort_unstable();
    // The smallest time that covers this share of the ticks.
    let at = |share: f64| {
        let index = (times.len() as f64 * share).ceil() as usize;
        times.get(index.saturating_sub(1)).map(|time| time.as_secs_f64() * 1000.0)
    };
    json!({"ticks": times.len(), "median": at(0.5), "p99": at(0.99), "worst": at(1.0)})
}

/// Says that a replay file cannot be played back, and why.
fn mark(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".edited");
    name.into()
}

fn unused(file: &Path) -> Result<()> {
    for path in [file, &mark(file)] {
        // Also a link that leads nowhere is in the way.
        if path.symlink_metadata().is_ok() {
            let fault = Fault::new("this file already exists").at(path.to_string_lossy(), 0);
            return Err(fault.fix("remove it or choose another name"));
        }
    }
    Ok(())
}

/// Why this is no recording of a game that is won.
fn not_won(standing: &Value, now: Tick) -> Fault {
    let since = standing["end_since"].as_u64().unwrap_or_default();
    match standing["end"].as_str() {
        None => Fault::new("the game does not say when it is won, so nothing was recorded")
            .fix("say it in `Game::playtest`: `bot.won(self.won)`, and `bot.lost(..)`"),
        Some("running") => Fault::new(format!("the game is not won at tick {}, so nothing was recorded", now.0))
            .fix("play on until it is: the last step can be an `until`"),
        Some(end) => Fault::new(format!("the game is {end} at tick {since}, so nothing was recorded"))
            .fix(format!("look at the way there: `shot` before tick {since}, or `--watch` a value")),
    }
}

fn save(file: &Path, replay: &[u8], edited: Option<&str>) -> std::io::Result<()> {
    let create =
        |path: &Path, bytes: &[u8]| OpenOptions::new().write(true).create_new(true).open(path)?.write_all(bytes);
    // The mark comes first, so there is never an edited replay without one.
    if let Some(edited) = edited {
        create(&mark(file), format!("{edited}\n").as_bytes())?;
    }
    create(file, replay)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Its only verb asks the same again, as a client does that never stops.
    struct Asked {
        outbox: super::super::port::Outbox,
        waiting: Vec<super::super::port::Waiting>,
    }

    impl SimSide for Asked {
        fn tick(&self) -> Tick {
            Tick(0)
        }
        fn step(&mut self) {}
        fn hash(&self) -> u64 {
            0
        }
        fn state(&self, _path: &str) -> Result<Vec<(String, Value)>> {
            Ok(Vec::new())
        }
        fn set(&mut self, _path: &str, _text: &str) -> Result<()> {
            Ok(())
        }
        fn send(&mut self, _command: &Value) -> Result<()> {
            Ok(())
        }
        fn record(&mut self) -> Result<()> {
            Ok(())
        }
        fn finish(&mut self) -> Result<Vec<u8>> {
            Ok(Vec::new())
        }
        fn log(&mut self, _since: Tick) -> Vec<(Tick, Value)> {
            Vec::new()
        }
        fn times(&self) -> Vec<Duration> {
            Vec::new()
        }
        fn quit(&mut self) -> Result<()> {
            Ok(())
        }
        fn other(&mut self, verb: &str, args: &Value) -> Option<Result<Value>> {
            assert!(self.waiting.len() < 100, "the game never gets on");
            self.waiting.extend(self.outbox.send(verb, args.clone()));
            Some(Ok(Value::Null))
        }
    }

    #[test]
    fn a_client_that_never_stops_asking_does_not_stop_the_game() {
        let (outbox, inbox) = Inbox::new();
        let mut port = SimPort::new(inbox, Arc::default());
        let waiting = ["again", "again"].iter().filter_map(|verb| outbox.send(verb, Value::Null)).collect();
        let mut game = Asked { outbox, waiting };
        for round in 1..=3 {
            assert_eq!(port.serve(&mut game), Flow::Run);
            assert_eq!(game.waiting.len(), 2 + 2 * round);
        }
    }

    #[test]
    fn times() {
        let times = (1..=200).rev().map(Duration::from_millis).collect();
        assert_eq!(stats(times), json!({"ticks": 200, "median": 100.0, "p99": 198.0, "worst": 200.0}));
        assert_eq!(stats(Vec::new()), json!({"ticks": 0, "median": null, "p99": null, "worst": null}));
    }
}
