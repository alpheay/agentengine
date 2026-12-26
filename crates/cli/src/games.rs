//! Finds running games, talks to one, and explains why one does not answer.
use crate::out::{Context, LONG};
use crate::problem::{Kind, Problem, Result};
use crate::process;
use agentengine_remote::{Answer, Client, Crash, Entry, Failure, Lost, crashes, entries};
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A single answer that takes longer means that the game is stuck.
const ANSWER: Duration = Duration::from_secs(12);
/// A picture can have to wait for the first frame, and a scene for its files.
const HEAVY: Duration = Duration::from_secs(40);

/// What this program noted when it started a game, in `.x/tool/<pid>.json`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    pub pid: u32,
    pub exe: PathBuf,
    /// How it was built and started, so that `restart` can do it again.
    pub build: Vec<String>,
    pub start: Vec<String>,
    pub log: PathBuf,
    pub window: bool,
    /// Seconds until a forgotten game ends. 0 is never.
    pub keep: u64,
    /// The process of this program that waits for its first answer.
    pub starter: u32,
}

impl Record {
    pub fn file(root: &Path, pid: u32) -> PathBuf {
        root.join(".x").join("tool").join(format!("{pid}.json"))
    }

    pub fn read(root: &Path, pid: u32) -> Option<Self> {
        let value: Value = serde_json::from_slice(&fs::read(Self::file(root, pid)).ok()?).ok()?;
        let texts = |key: &str| {
            let items = value[key].as_array().into_iter().flatten();
            items.filter_map(|item| item.as_str().map(str::to_owned)).collect()
        };
        let log = PathBuf::from(value["log"].as_str()?);
        // In a copy of the folder it names a game that belongs to the first one.
        let here = root.join(".x").join("log").join(log.file_name()?);
        if log.exists() && fs::canonicalize(&log).ok() != fs::canonicalize(here).ok() {
            return None;
        }
        Some(Self {
            pid,
            exe: value["exe"].as_str()?.into(),
            build: texts("build"),
            start: texts("start"),
            log,
            window: value["window"] == true,
            keep: value["keep"].as_u64()?,
            starter: value["starter"].as_u64().and_then(|pid| u32::try_from(pid).ok()).unwrap_or(0),
        })
    }

    pub fn write(&self, root: &Path) -> Result<()> {
        let file = Self::file(root, self.pid);
        let value = json!({
            "exe": self.exe.to_string_lossy(), "build": self.build, "start": self.start,
            "log": self.log.to_string_lossy(), "window": self.window, "keep": self.keep, "starter": self.starter,
        });
        fs::write(&file, format!("{value:#}\n")).map_err(|e| Problem::file(&file, &e))
    }

    /// The last words of the game.
    pub fn output(&self, lines: usize) -> Vec<String> {
        // Only the end of a file that can be very long.
        let end = || {
            let mut file = fs::File::open(&self.log)?;
            let start = file.metadata()?.len().saturating_sub(64 << 10);
            file.seek(SeekFrom::Start(start))?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).map(|_| String::from_utf8_lossy(&bytes).into_owned())
        };
        let text = end().unwrap_or_default();
        let all: Vec<&str> = text.lines().map(str::trim_end).filter(|line| !line.is_empty()).collect();
        all[all.len().saturating_sub(lines)..].iter().map(|line| (*line).to_owned()).collect()
    }
}

/// A game that has a file and does not let this program in.
pub struct Shut {
    pub entry: Entry,
    pub root: PathBuf,
    /// Whether it may be ended by force: this program started it, and it is still the same process.
    pub ours: bool,
    pub problem: Problem,
}

/// A running game and the way to it.
pub struct Game {
    pub entry: Entry,
    pub client: Client,
    pub root: PathBuf,
    /// `None` when somebody else started it.
    pub record: Option<Record>,
}

/// Folders with a `.x/run`: the nearest one above, or else those below.
pub fn roots(folder: &Path) -> Vec<PathBuf> {
    let has = |folder: &Path| folder.join(".x").join("run").is_dir();
    let mut top = folder;
    for above in folder.ancestors() {
        if has(above) {
            return vec![above.to_owned()];
        }
        top = above;
        // The games of another project are none of our business.
        if above.join(".git").exists() {
            break;
        }
    }
    let top = if top.join(".git").exists() { top } else { folder };
    let mut found = Vec::new();
    below(top, 4, &mut |folder| {
        if has(folder) {
            found.push(folder.to_owned())
        }
    });
    found
}

/// Every folder down to this depth where somebody could keep a game.
fn below(folder: &Path, depth: usize, visit: &mut dyn FnMut(&Path)) {
    visit(folder);
    let Some(depth) = depth.checked_sub(1) else { return };
    for item in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = item.file_name();
        let name = name.to_string_lossy();
        let is_folder = item.file_type().is_ok_and(|kind| kind.is_dir());
        if is_folder && !name.starts_with('.') && name != "target" && name != "node_modules" {
            below(&item.path(), depth, visit);
        }
    }
}

/// Every game that runs in this project. The files of dead ones are removed on the way.
pub fn all(folder: &Path) -> (Vec<Game>, Vec<Shut>) {
    let (mut games, mut shut) = (Vec::new(), Vec::new());
    for root in roots(folder) {
        for entry in entries(&root) {
            let record = Record::read(&root, entry.pid);
            match entry.connect() {
                Ok(Some(client)) => games.push(Game { entry, client, root: root.clone(), record }),
                Ok(None) => {}
                Err(failure) => {
                    let ours = record.is_some_and(|record| process::is_program(entry.pid, &record.exe));
                    let fix =
                        if ours { format!("`agentengine quit --game {}` ends it", entry.pid) } else { String::new() };
                    let who = format!("{} (process {})", entry.name, entry.pid);
                    let problem =
                        Problem::new(Kind::Lost, format!("{who} does not let this tool in: {}", failure.cause));
                    shut.push(Shut { entry, root: root.clone(), ours, problem: problem.fix(fix) });
                }
            }
        }
    }
    (games, shut)
}

/// Games that this program has started and that have never answered, such as when Ctrl-C ended the wait
/// for one that hangs. With `waiting` also those that somebody still waits for.
pub fn unanswered(root: &Path, waiting: bool) -> Vec<Record> {
    let known: Vec<u32> = entries(root).iter().map(|entry| entry.pid).collect();
    let files = fs::read_dir(root.join(".x").join("tool")).into_iter().flatten().flatten();
    let pids = files.filter_map(|file| file.path().file_stem()?.to_str()?.parse::<u32>().ok());
    let records = pids.filter(|pid| !known.contains(pid)).filter_map(|pid| Record::read(root, pid));
    let runs = |record: &Record| {
        let runs = process::is_program(record.pid, &record.exe);
        if !runs {
            // Left by a game that crashed or ended by itself.
            let _ = fs::remove_file(Record::file(root, record.pid));
        }
        runs
    };
    records.filter(runs).filter(|record| waiting || !process::is_tool(record.starter)).collect()
}

/// The one game that is meant.
pub fn find(context: &Context) -> Result<Game> {
    let (games, mut shut) = all(&context.folder);
    let count = games.len();
    let names = games.iter().map(|game| format!("{} (process {})", game.entry.name, game.entry.pid));
    let names = names.collect::<Vec<_>>().join(", ");
    let wanted = context.game.as_deref();
    let fits = |entry: &Entry| wanted.is_none_or(|w| entry.name == w || entry.pid.to_string() == w);
    let mut fitting: Vec<Game> = games.into_iter().filter(|game| fits(&game.entry)).collect();
    shut.retain(|shut| fits(&shut.entry));
    match (fitting.len(), wanted) {
        (1, _) => Ok(fitting.remove(0)),
        (0, Some(wanted)) if count > 0 && shut.is_empty() => {
            Err(Problem::new(Kind::NoGame, format!("no game `{wanted}` runs here")).fix(format!("there is: {names}")))
        }
        (0, _) => Err(shut.pop().map_or_else(|| nobody(&context.folder), |shut| shut.problem)),
        _ => {
            let first = &fitting[0].entry;
            let how = if fitting.iter().skip(1).any(|game| game.entry.name == first.name) {
                // Then only the process tells them apart.
                format!("`--game {}`, its process", first.pid)
            } else {
                format!("`--game {}` or its process", first.name)
            };
            Err(Problem::new(Kind::NoGame, format!("{} games run here: {names}", fitting.len()))
                .fix(format!("name one with {how}, or set AGENTENGINE_GAME; `quit --all` ends them")))
        }
    }
}

/// No game runs. When the last one crashed not long ago, that is the news.
fn nobody(folder: &Path) -> Problem {
    let recent = roots(folder).iter().flat_map(|root| crashes(root)).find(|crash| age(crash.time) < 3600);
    if let Some((run, how)) = crate::calls::begins_a_game(folder) {
        return Problem::new(Kind::NoGame, format!("the game is not there yet: {how}"))
            .fix(format!("`agentengine wait` brings the answer of `{run}`, and then it runs"));
    }
    let start = "`agentengine run` starts it";
    match recent {
        Some(crash) => {
            let ago = ago(age(crash.time));
            Problem::new(Kind::NoGame, format!("no game runs: {crash}\n  that was {ago} ago")).fix(start)
        }
        None => Problem::new(Kind::NoGame, format!("no game runs in {}", folder.display())).fix(start),
    }
}

/// What the last game printed, after the reason why there is none.
pub fn epilogue(folder: &Path, mut problem: Problem) -> Problem {
    let logs = roots(folder)
        .into_iter()
        .flat_map(|root| fs::read_dir(root.join(".x").join("log")).into_iter().flatten().flatten());
    let newest = logs
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|e| e == "log"))
        .max_by_key(|path| path.metadata().and_then(|data| data.modified()).ok());
    if let Some(log) = newest {
        let output = Record { log: log.clone(), ..Record::default() }.output(30);
        problem.cause += &format!("\n  the last output, from {}:\n  {}", log.display(), output.join("\n  "));
    }
    problem
}

/// Seconds since a time in seconds since 1970.
pub fn age(time: u64) -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |now| now.as_secs()).saturating_sub(time)
}

pub fn ago(seconds: u64) -> String {
    match seconds {
        0..120 => format!("{seconds} s"),
        120..7200 => format!("{} min", seconds / 60),
        _ => format!("{} h", seconds / 3600),
    }
}

impl Game {
    /// Ask one thing. A refusal of the game is a problem of the kind `No`, and everything else has
    /// a reason that can be acted on.
    pub fn call(&mut self, context: &Context, verb: &str, args: Value) -> Result<Answer> {
        let heavy =
            ["shot", "sheet", "passes", "save", "load", "scene", "scenario", "reload", "reload_scenes"].contains(&verb);
        // The critic, `motion`, `trace` and a film compute everything once more, `check` makes every scene, and nobody
        // asks for that by the way.
        let film = verb == "film" && args["file"].is_string();
        let long = film || ["critic", "motion", "trace", "check"].contains(&verb);
        let usual = if long {
            LONG
        } else if heavy {
            HEAVY
        } else {
            ANSWER
        };
        // Somebody who gives a time wants it for a single slow answer too. The least is enough to say no.
        self.client.timeout = context.one(usual);
        let answer = self.client.call(verb, args).or_else(|failure| self.wait_on(context, verb, failure));
        answer.map_err(|failure| self.explain(failure.into()))
    }

    /// A game that works is not stuck, however long an answer takes on a busy computer. Without a time of somebody's own
    /// this waits for as long as the game says that it gets on.
    fn wait_on(&mut self, context: &Context, verb: &str, mut failure: Failure) -> std::result::Result<Answer, Failure> {
        let (began, first) = (Instant::now(), self.client.timeout);
        let (mut before, mut told) = (None, false);
        let waits = context.timeout.is_none() || context.works;
        while self.client.lost == Some(Lost::Silent) && waits && !context.left().is_zero() {
            let Some(state) = self.state().map(|answer| answer.value) else { break };
            let beat = state["beat"].as_u64();
            let moves = state["moves"] == true || before.is_some_and(|before| before != beat);
            // One long step, such as the first picture, says nothing meanwhile. So look twice.
            if !moves && before.is_some() {
                break;
            }
            before = Some(beat);
            if context.waits && !told && began.elapsed() > Duration::from_secs(45) {
                told = true;
                eprintln!("{} still works on `{verb}`. `--timeout S` sets an end to that", self.entry.name);
            }
            self.client.timeout = Duration::from_secs(if moves { 10 } else { 4 }).min(context.left());
            match self.client.again() {
                Ok(answer) => return Ok(answer),
                Err(new) => failure = new,
            }
        }
        // For the words about it.
        self.client.timeout = first + began.elapsed();
        Err(failure)
    }

    fn state(&self) -> Option<Answer> {
        self.entry.connect().ok().flatten().and_then(|mut client| {
            client.timeout = Duration::from_secs(2);
            client.call("alive", Value::Null).ok()
        })
    }

    fn explain(&self, problem: Problem) -> Problem {
        if let Some(crash) = &self.client.crash {
            return crashed(crash);
        }
        match self.client.lost {
            None => problem,
            Some(Lost::Ended) => {
                let mut cause = format!("{} (process {}) has ended", self.entry.name, self.entry.pid);
                if let Some(record) = &self.record {
                    cause += &last_words(&record.output(8));
                }
                Problem::new(Kind::Lost, cause).fix("`agentengine run` starts it again")
            }
            Some(Lost::Silent) => self.stuck(),
        }
    }

    fn stuck(&self) -> Problem {
        let state = self.state();
        let seconds = self.client.timeout.as_secs();
        let name = &self.entry.name;
        let Some(answer) = state else {
            let cause = format!("{name} did not answer within {seconds} s and does not react at all");
            return Problem::new(Kind::Lost, cause).fix("`agentengine quit` ends it");
        };
        if answer.value["moves"] == true {
            let cause = format!("{name} did not answer within {seconds} s, but it still works (tick {})", answer.tick);
            return Problem::new(Kind::Late, cause).fix(format!("give it more time with `--timeout {}`", seconds * 5));
        }
        let mut cause = format!("{name} is stuck after tick {}: nothing has moved for {seconds} s", answer.tick);
        let requests = answer.value["requests"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let requests = requests.collect::<Vec<_>>().join("; ");
        if !requests.is_empty() {
            cause += &format!("\n  last requests: {requests}");
        }
        for place in process::busy(self.entry.pid) {
            cause += &format!("\n  busy in {place}");
        }
        Problem::new(Kind::Lost, cause)
            .fix("`agentengine quit` ends it; then look for a loop without an end in what the last request does")
    }

    /// The end of its name, for files.
    pub fn title(&self) -> &str {
        &self.entry.name
    }
}

pub fn crashed(crash: &Crash) -> Problem {
    Problem::new(Kind::Lost, crash.to_string()).fix("correct it, then `agentengine run`")
}

pub fn last_words(lines: &[String]) -> String {
    if lines.is_empty() {
        return " and has printed nothing".into();
    }
    format!(". Its last output:\n  {}", lines.join("\n  "))
}

/// A folder in `.x` of this game. What is in `.x` belongs to no repository.
pub fn folder(root: &Path, name: &str) -> Result<PathBuf> {
    let folder = root.join(".x").join(name);
    fs::create_dir_all(&folder).map_err(|e| Problem::file(&folder, &e))?;
    let ignore = root.join(".x").join(".gitignore");
    if !ignore.exists() {
        fs::write(&ignore, "*\n").map_err(|e| Problem::file(&ignore, &e))?;
    }
    Ok(folder)
}

/// The files with this ending, and when they were written.
fn written(folder: &Path, ending: &str) -> Vec<(SystemTime, PathBuf)> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    files
        .filter(|file| file.path().extension().is_some_and(|e| e == ending))
        .filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file.path())))
        .collect()
}

/// Take away what nobody has written to for a while. For a folder in which others still work: how many files they have
/// says nothing about who is done.
pub fn prune_older(folder: &Path, ending: &str, age: Duration) {
    for (time, path) in written(folder, ending) {
        if time.elapsed().is_ok_and(|elapsed| elapsed > age) {
            let _ = fs::remove_file(path);
        }
    }
}

/// Keep only the newest files with this ending in a folder that this program fills.
pub fn prune(folder: &Path, ending: &str, most: usize) {
    prune_those(folder, ending, most, |_| true);
}
/// The same, and never one that is none of `those`.
pub fn prune_those(folder: &Path, ending: &str, most: usize, those: impl Fn(&Path) -> bool) {
    let mut files = written(folder, ending);
    files.retain(|(_, path)| those(path));
    files.sort_by(|a, b| b.cmp(a));
    for (_, path) in files.iter().skip(most) {
        // It is only about space.
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_others_still_write_to_stays_however_much_there_is() {
        let folder = tempfile::tempdir().unwrap();
        let file = |name: String, hours: u64| {
            let file = fs::File::create(folder.path().join(name)).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(hours * 3600)).unwrap();
        };
        (0..60).for_each(|i| file(format!("{i}.cargo"), 2));
        (60..70).for_each(|i| file(format!("{i}.cargo"), 30));
        file("other.txt".into(), 30);
        prune_older(folder.path(), "cargo", Duration::from_secs(24 * 3600));
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 61);
        prune(folder.path(), "cargo", 40);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 41);
    }
}
