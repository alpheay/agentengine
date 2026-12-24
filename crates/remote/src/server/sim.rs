//! What the simulation answers between two ticks.
use super::Status;
use super::port::{Inbox, Request};
use agentengine_core::{Fault, Result, Tick};
use serde_json::{Map, Value, json};
use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// How long one call of [`SimPort::serve`] may step or wait. The loop that
/// calls it sees its own orders, such as the end of the game, this often.
const SLICE: Duration = Duration::from_millis(20);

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

    /// Like [`state`](Self::state), but only down to `depth`: `{12}` stands for a part with 12 parts.
    fn outline(&self, path: &str, _depth: usize) -> Result<Vec<(String, Value)>> {
        self.state(path)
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

    /// End the recording and return the replay file.
    fn finish(&mut self) -> Result<Vec<u8>>;

    /// What happened after a tick, oldest first, as far as the game remembers.
    fn log(&self, since: Tick) -> Vec<(Tick, Value)>;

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
}

struct Until {
    path: String,
    compare: Compare,
    value: String,
}

struct Recording {
    file: Option<PathBuf>,
    /// The first change that did not come from a command.
    edited: Option<String>,
}

impl SimPort {
    pub(super) const VERBS: [&str; 17] = [
        "state",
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

    /// Hold the world still or let it go on, as the verbs `pause` and `resume` do. A game that starts
    /// held has its first tick only when a client asks for it.
    pub fn hold(&mut self, held: bool) {
        self.held = held;
        self.status.held.store(held, Ordering::Release);
    }

    /// Whether the world is held still.
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// Answer what clients have asked. Call it before every tick. Without a
    /// request this is one atomic load.
    #[inline]
    pub fn serve(&mut self, game: &mut impl SimSide) -> Flow {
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
                Ok((most, until)) => {
                    self.held = true;
                    return self.jobs.push_back(Job { request, done: 0, most, until });
                }
                Err(fault) => Err(fault),
            },
            "state" => state(&request, game),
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
        let path = request.path("path")?;
        game.set(path, request.text("text")?)?;
        self.edited(game, &format!("set {path}"));
        // As the state now has it, for example with a rounded number.
        Ok(game.state(path)?.pop().map_or(Value::Null, |(_, value)| value))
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
                // It is over, also when the game has nothing to show for it.
                let edited = self.recording.take().and_then(|recording| recording.edited);
                let replay = game.finish()?;
                save(&file, &replay, edited.as_deref()).map_err(|e| Fault::from(e).at(file.to_string_lossy(), 0))?;
                Ok(json!({"file": file.to_string_lossy(), "bytes": replay.len(), "edited": edited}))
            }
            ("stop", None) => Err(Fault::new("no recording is running")),
            (other, _) => Err(Fault::new(format!("`record` needs start or stop, not `{other}`"))),
        }
    }

    /// Go on with the first job for one slice.
    fn advance(&mut self, game: &mut impl SimSide) {
        let began = Instant::now();
        let mut stepped = false;
        while let Some(job) = self.jobs.front() {
            // The client is gone, for example with Ctrl-C.
            let result = if job.request.is_abandoned() { Some(Ok(Value::Null)) } else { job.result(game) };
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
    fn read(request: &Request, game: &impl SimSide) -> Result<(u64, Option<Until>)> {
        if request.verb == "step" {
            return Ok((request.whole("count")?, None));
        }
        let until = Until {
            path: request.path("path")?.to_owned(),
            compare: Compare::read(request.text("compare")?)?,
            value: request.text("value")?.to_owned(),
        };
        // A wrong path should not cost all the ticks. One with a star may still
        // come into being.
        game.state(&until.path)?;
        Ok((request.whole("max")?, Some(until)))
    }

    /// `None` while there are ticks to compute.
    fn result(&self, game: &impl SimSide) -> Option<Result<Value>> {
        let Some(until) = &self.until else {
            return (self.done >= self.most).then(|| Ok(json!({"steps": self.done})));
        };
        // A part can disappear, and come back.
        let parts = game.state(&until.path).unwrap_or_default();
        for (path, value) in &parts {
            match until.compare.fits(value, &until.value) {
                Ok(true) => return Some(Ok(json!({"steps": self.done, "path": path, "value": value}))),
                Ok(false) => {}
                Err(fault) => return Some(Err(Fault { cause: format!("{path}: {}", fault.cause), ..fault })),
            }
        }
        (self.done >= self.most).then(|| {
            let last = match &parts[..] {
                [] => "nothing is there".to_owned(),
                [(_, value)] => format!("it is {value}"),
                more => format!("none of {} parts is", more.len()),
            };
            Err(Fault::new(format!("`{}` did not get there in {} ticks: {last}", until.path, self.done)))
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Compare {
    Equal,
    NotEqual,
    Less,
    AtMost,
    Greater,
    AtLeast,
}

impl Compare {
    /// The words need no quotes in a shell.
    fn read(text: &str) -> Result<Self> {
        Ok(match text {
            "==" | "=" | "eq" => Self::Equal,
            "!=" | "ne" => Self::NotEqual,
            "<" | "lt" => Self::Less,
            "<=" | "le" => Self::AtMost,
            ">" | "gt" => Self::Greater,
            ">=" | "ge" => Self::AtLeast,
            _ => return Err(Fault::new(format!("`{text}` is no comparison")).fix("use eq, ne, lt, le, gt or ge")),
        })
    }

    /// Whether a value of the state fits the one that the client wrote.
    fn fits(self, value: &Value, wanted: &str) -> Result<bool> {
        // Wide enough for every whole number of the state and the one after it.
        let whole = value.as_i64().map(i128::from).or(value.as_u64().map(i128::from));
        let target = wanted.parse::<i128>().ok();
        let order = match (whole, target) {
            (Some(value), Some(wanted)) => Some(value.cmp(&wanted)),
            _ => match (number(value), wanted.parse::<f64>()) {
                // Rounding is monotone but can turn distinct values into a tie.
                (Some(a), Ok(b)) if (whole.is_some() || target.is_some()) && a == b && a.is_finite() => {
                    let integer = whole.map_or_else(|| format!("{a:.0}"), |v| v.to_string());
                    Some(compare_decimal(&integer, wanted))
                }
                (Some(value), Ok(wanted)) => value.partial_cmp(&wanted),
                _ => {
                    let same = value.as_str() == Some(wanted)
                        || serde_json::from_str::<Value>(wanted).is_ok_and(|wanted| wanted == *value);
                    return match self {
                        Self::Equal => Ok(same),
                        Self::NotEqual => Ok(!same),
                        _ => Err(Fault::new(format!("cannot tell whether {value} is more or less than {wanted}"))),
                    };
                }
            },
        };
        // NaN has no order and equals nothing.
        Ok(match self {
            Self::Equal => order.is_some_and(|order| order.is_eq()),
            Self::NotEqual => order.is_none_or(|order| order.is_ne()),
            Self::Less => order.is_some_and(|order| order.is_lt()),
            Self::AtMost => order.is_some_and(|order| order.is_le()),
            Self::Greater => order.is_some_and(|order| order.is_gt()),
            Self::AtLeast => order.is_some_and(|order| order.is_ge()),
        })
    }
}

/// Break a tie between an integer and a validated decimal without rounding either.
/// Compare the number of digits before the point, then the significant digits.
fn compare_decimal(integer: &str, decimal: &str) -> std::cmp::Ordering {
    let unsigned = decimal.trim_start_matches(['-', '+']);
    let (mantissa, exponent) = unsigned.split_once(['e', 'E']).map_or((unsigned, 0), |(m, e)| {
        // An exponent that overflows can only tie a finite number at zero.
        (m, e.parse::<i64>().unwrap_or(i64::MIN))
    });
    let point = mantissa.find('.').unwrap_or(mantissa.len());
    let digits = mantissa.replace('.', "");
    let significant = digits.trim_start_matches('0');
    if significant.is_empty() {
        return std::cmp::Ordering::Equal; // Includes both signs of zero.
    }
    let magnitude = integer.trim_start_matches('-');
    let order = if magnitude == "0" {
        std::cmp::Ordering::Less
    } else {
        let places = point as i64 - (digits.len() - significant.len()) as i64 + exponent;
        (magnitude.len() as i64)
            .cmp(&places)
            .then_with(|| magnitude.trim_end_matches('0').cmp(significant.trim_end_matches('0')))
    };
    if decimal.starts_with('-') { order.reverse() } else { order }
}

/// JSON has no infinity and no NaN, so they arrive as texts.
fn number(value: &Value) -> Option<f64> {
    match value.as_str() {
        Some(text @ ("inf" | "-inf" | "NaN" | "nan")) => text.parse().ok(),
        _ => value.as_f64(),
    }
}

fn state(request: &Request, game: &impl SimSide) -> Result<Value> {
    let depth = if request.args()["depth"].is_null() { None } else { Some(request.whole("depth")?) };
    let mut found = Map::new();
    for path in request.paths("paths")? {
        found.extend(match depth {
            Some(depth) => game.outline(&path, usize::try_from(depth).unwrap_or(usize::MAX))?,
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

    #[test]
    fn comparisons() {
        let fits = |value: Value, compare: &str, wanted: &str| Compare::read(compare).unwrap().fits(&value, wanted);
        for (value, compare, wanted, expected) in [
            (json!(3), "==", "3", true),
            (json!(3), "eq", "3.0", true),
            (json!(3.5), "gt", "3", true),
            (json!(-2), "<", "-1.5", true),
            (json!(-2), ">=", "-2", true),
            (json!(2), "le", "1", false),
            // Beyond what an f64 can tell apart.
            (json!(9_007_199_254_740_993_i64), "==", "9007199254740992", false),
            (json!(9_007_199_254_740_993_i64), ">", "9007199254740992.0", true),
            (json!(9_007_199_254_740_993_i64), "eq", "9007199254740993.0", true),
            (json!(9_007_199_254_740_992_f64), "<", "9007199254740993", true),
            (json!(1), "<", "+000.1000000000000000001e1", true),
            (json!(100), "eq", "0.00100E+5", true),
            (json!(1e100), "eq", "1e100", true),
            (json!(0), "gt", "-1e-900", true),
            (json!(0), "eq", "-0.0", true),
            (json!(i64::MIN), ">", "-9223372036854775808.5", true),
            (json!(u64::MAX), "lt", "1.8446744073709551616e19", true),
            (json!(i64::MAX), "==", "9223372036854775808", false),
            (json!(i64::MAX), "<", "9223372036854775808", true),
            (json!(u64::MAX), "==", "18446744073709551615", true),
            (json!("inf"), ">", "1e300", true),
            (json!("NaN"), "==", "NaN", false),
            (json!("NaN"), "!=", "1", true),
            (json!("NaN"), "<", "1", false),
            (json!("docked"), "==", "docked", true),
            (json!("docked"), "ne", "flying", true),
            (json!("12"), "eq", "12", true),
            (json!(true), "eq", "true", true),
            (json!(null), "eq", "null", true),
            (json!([1, 2]), "eq", "[1, 2]", true),
        ] {
            assert_eq!(fits(value.clone(), compare, wanted), Ok(expected), "{value} {compare} {wanted}");
        }
        assert!(fits(json!("docked"), "<", "3").is_err());
        assert!(fits(json!(3), "<", "docked").is_err());
        assert!(Compare::read("=>").is_err());
    }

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
        fn log(&self, _since: Tick) -> Vec<(Tick, Value)> {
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
