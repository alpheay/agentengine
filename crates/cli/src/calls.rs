//! Calls that build, and so can take longer than anybody wants to wait for an answer.
//!
//! A process of its own does the work and writes what it says into files. The one that was called prints that as it
//! comes. When its time is over it leaves and says how far the work is, which goes on, and `agentengine wait` brings
//! the end. If it is ended instead, as by Ctrl-C, the work ends too.
use crate::first::{self, Progress};
use crate::games::ago;
use crate::out::Context;
use crate::problem::{Kind, Problem, Result};
use crate::process;
use crate::words::Word;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

/// The word with which this program is started to do the work of a call.
pub const WORK: &str = "--call";
/// The end of a call that nobody waits for any more, such as a script that never comes to its end.
const FAR: Duration = Duration::from_hours(3);
/// What nobody has asked for is forgotten after this time.
const OLD: Duration = Duration::from_hours(24);
/// How often somebody who waits looks whether it is a first build.
const OFTEN: Duration = Duration::from_millis(250);
/// So long the work has to end by itself after it was given up.
const FAREWELL: Duration = Duration::from_secs(10);

/// Whether this command can take long, such as until the game is there.
fn is_long(command: &str, words: &[Word]) -> bool {
    let has = |option: &str| words.iter().any(|word| word.text == option);
    let asks = has("--help") || has("-h");
    match command {
        "run" | "restart" | "check" | "test" | "critic" | "playtest" | "watch" | "replay" => !asks,
        // It waits for a build that runs.
        "worktree" => !(asks || has("--remove")),
        "record" => has("--again"),
        _ => false,
    }
}

/// The files of one call.
///
/// `call.json` says what to do, `out` and `errors` are what the work has printed, `state` is what it does now, and
/// `end.json` how it ended. `front` is locked by who waits, `work` by who works, and `left` is there when the one who
/// waited has gone without giving up.
struct Call {
    folder: PathBuf,
}

fn place() -> PathBuf {
    std::env::temp_dir().join("agentengine").join("calls")
}

fn locked(path: &Path) -> Option<File> {
    let file = File::options().read(true).append(true).create(true).open(path).ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// Do what a command says. If that can take long, in a process of its own.
pub fn execute(context: &mut Context, command: &str, mut words: Vec<Word>) -> Result<()> {
    if command == "wait" && words.is_empty() {
        return wait(context);
    }
    if !is_long(command, &words) {
        return crate::execute(context, command, words);
    }
    if let [.., last] = &mut words[..]
        && last.text == "-"
    {
        let text = std::io::read_to_string(std::io::stdin());
        // With the end of a line nobody takes it for the name of a file.
        last.text = text.map_err(|e| Problem::usage(format!("stdin: {e}")))? + "\n";
    }
    let call = Call::new(context, command, &words)?;
    let front = locked(&call.folder.join("front"));
    let child = call.start()?;
    let done = call.follow(context, Some(child));
    drop(front);
    done
}

/// Begin a command for a game that nobody waits for now, such as the first build.
pub fn begin(context: &Context, folder: &Path, command: &str) -> Result<()> {
    let call = Call::new(&context.part(folder.to_owned(), None), command, &[])?;
    call.leave();
    let mut child = call.start()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// `wait`: for the end of what goes on here.
fn wait(context: &mut Context) -> Result<()> {
    let mut calls = Call::all(&context.folder);
    // The newest of those that still work, or else the newest.
    let at = calls.iter().rposition(Call::works).or(calls.len().checked_sub(1));
    let Some(call) = at.map(|at| calls.swap_remove(at)) else {
        context.answer(vec!["nothing goes on here".into()], &json!({"goes_on": false}), "");
        return Ok(());
    };
    if context.waits && context.timeout.is_none() {
        context.until = Instant::now() + 2 * FAR;
    }
    if !context.json {
        context.say(&format!("{}:", call.title()));
    }
    call.follow(context, None)
}

/// The call that still builds or starts a game in this folder, and how far it is.
pub fn begins_a_game(folder: &Path) -> Option<(String, String)> {
    let starts = |call: &Call| ["run", "restart"].iter().any(|name| call.read()["command"] == *name);
    let call = Call::all(folder).into_iter().rfind(|call| starts(call) && call.works())?;
    Some((call.title(), call.first().unwrap_or_else(|| call.state()).told()))
}

impl Call {
    fn new(context: &Context, command: &str, words: &[Word]) -> Result<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        prune();
        let name =
            format!("{}-{}-{}", crate::launch::stamp(), std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let folder = place().join(name);
        fs::create_dir_all(&folder).map_err(|e| Problem::file(&folder, &e))?;
        let words: Vec<Value> = words.iter().map(|word| json!([word.text, word.quoted])).collect();
        let most = (context.most != usize::MAX).then_some(context.most);
        let value = json!({"command": command, "words": words, "folder": context.folder, "json": context.json,
            "most": most, "game": context.game, "timeout": context.timeout.map(|time| time.as_secs_f64())});
        let file = folder.join("call.json");
        fs::write(&file, value.to_string()).map_err(|e| Problem::file(&file, &e))?;
        Ok(Self { folder })
    }

    /// Those in this folder, above it or below it whose first caller has left, the oldest first.
    fn all(folder: &Path) -> Vec<Self> {
        let entries = fs::read_dir(place()).into_iter().flatten().flatten();
        let calls = entries.map(|entry| Self { folder: entry.path() });
        let near = |call: &Self| {
            let place = PathBuf::from(call.read()["folder"].as_str().unwrap_or("?"));
            call.folder.join("left").exists() && (place.starts_with(folder) || folder.starts_with(&place))
        };
        let mut calls: Vec<Self> = calls.filter(near).collect();
        calls.sort_by(|a, b| a.folder.cmp(&b.folder));
        calls
    }

    fn read(&self) -> Value {
        json(&self.folder.join("call.json"))
    }
    /// `run "step 60; shot"`
    fn title(&self) -> String {
        let call = self.read();
        let words = call["words"].as_array().into_iter().flatten().filter_map(|word| word[0].as_str());
        let mut text = call["command"].as_str().unwrap_or_default().to_owned();
        for word in words {
            let word = word.trim().replace('\n', "; ");
            text += &if word.contains(' ') { format!(" \"{word}\"") } else { format!(" {word}") };
        }
        text
    }
    fn works(&self) -> bool {
        // It takes a moment to begin.
        let begins = || self.age() < Duration::from_secs(5) && !self.folder.join("end.json").exists();
        locked(&self.folder.join("work")).is_none() || begins()
    }
    fn leave(&self) {
        let _ = fs::write(self.folder.join("left"), "");
    }

    fn start(&self) -> Result<Child> {
        let open = |name: &str| {
            let path = self.folder.join(name);
            File::create(&path).map_err(|e| Problem::file(&path, &e))
        };
        let own =
            std::env::current_exe().map_err(|e| Problem::no(format!("this program does not find itself: {e}")))?;
        let mut command = Command::new(own);
        command.arg(WORK).arg(&self.folder);
        command.stdin(Stdio::null()).stdout(open("out")?).stderr(open("errors")?);
        // `turn` and `doctor` tell where somebody builds.
        command.current_dir(self.read()["folder"].as_str().unwrap_or("."));
        process::detach(&mut command);
        command.spawn().map_err(|e| Problem::no(format!("this program does not start again: {e}")))
    }

    /// Print what the work says until it is done, somebody has lost interest or the time is over.
    fn follow(self, context: &mut Context, mut child: Option<Child>) -> Result<()> {
        let (mut out, mut errors) = (Tail::new(&self, "out"), Tail::new(&self, "errors"));
        let mut pause = Duration::from_millis(1);
        // Whoever has said how long, or asks to wait, waits so long.
        let mut look = (child.is_some() && context.timeout.is_none()).then(|| Instant::now() + first::SOON);
        loop {
            let ended = match &mut child {
                Some(child) => child.try_wait().is_ok_and(|status| status.is_some()),
                None => !self.works(),
            };
            let said = out.read(ended);
            if !said.is_empty() {
                context.say(&said);
            }
            let said = errors.read(ended);
            // A client of `mcp` has no place for it.
            if !said.is_empty() && context.waits {
                eprintln!("{said}");
            }
            if ended {
                return self.end(context, &errors);
            }
            if let Err(problem) = context.go_on() {
                take_end(child);
                return Err(problem);
            }
            let mut is_first = false;
            if let Some(at) = look.filter(|at| *at < Instant::now()) {
                look = Some(at + OFTEN);
                is_first = self.first().is_some_and(|build| build.is_long());
            }
            if context.left().is_zero() || is_first {
                self.leave();
                take_end(child);
                return Err(self.goes_on(context));
            }
            std::thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_millis(15));
        }
    }

    fn end(self, context: &mut Context, errors: &Tail) -> Result<()> {
        let end = json(&self.folder.join("end.json"));
        let _ = fs::remove_dir_all(&self.folder);
        context
            .pictures
            .extend(end["pictures"].as_array().into_iter().flatten().filter_map(Value::as_str).map(Into::into));
        // Those that `mcp` can put into one sheet, each with its name.
        let shot = |shot: &Value| Some((shot[0].as_str()?.to_owned(), shot[1].as_str()?.into()));
        context.shots.extend(end["shots"].as_array().into_iter().flatten().filter_map(shot));
        if end.is_null() {
            let last = errors.last.trim().to_owned();
            return Err(
                Problem::new(Kind::Lost, format!("the work ended before its time. {last}")).fix("call the same again")
            );
        }
        if end["problem"].is_null() { Ok(()) } else { Err(Problem::from_value(&end["problem"])) }
    }

    /// What others do here meanwhile, such as the build that `new` has begun, or what somebody has called before.
    fn others(&self) -> Vec<Self> {
        let mut all = Self::all(&self.place());
        all.retain(|other| other.folder != self.folder && other.works());
        all
    }
    /// The first build of this game, if that is what goes on, whoever has begun it.
    fn first(&self) -> Option<Progress> {
        let others = self.others();
        let mut builds = [self].into_iter().chain(&others).map(Self::state);
        builds.find(|build| build.first && build.crates.is_some())
    }

    /// Say how far it is. That is no failure, and still another answer than `it is done`.
    fn goes_on(&self, context: &mut Context) -> Problem {
        let age = ago(self.age().as_secs());
        let first = self.first();
        let how = match &first {
            Some(build) => {
                let what = "the first build of a game compiles the engine, once";
                format!("{what}. {}.\n{}", build.told(), first::meanwhile(&self.place()))
            }
            None => self.others().iter().fold(self.state().told(), |how, other| {
                format!("{how}; before it `{}`: {}", other.title(), other.state().told())
            }),
        };
        let next = if context.waits {
            "`agentengine wait` blocks until it is done and prints the result: let it run in the background"
        } else {
            "`game` with the action `wait` goes on waiting and brings the result"
        };
        let text = format!("not done yet after {age}, and nothing is wrong: {how}.\nIt goes on by itself. {next}");
        let value = json!({"goes_on": true, "call": self.title(), "state": how, "seconds": self.age().as_secs(),
            "first_build": first.map(|build| build.to_value())});
        context.answer(text.lines().map(str::to_owned).collect(), &value, "");
        Problem::told(Kind::Late)
    }
    fn state(&self) -> Progress {
        let state = Progress::from_value(&json(&self.folder.join("state")));
        if state.text.is_empty() { Progress { text: "it begins".into(), ..state } } else { state }
    }
    fn place(&self) -> PathBuf {
        self.read()["folder"].as_str().map(PathBuf::from).unwrap_or_default()
    }
    fn age(&self) -> Duration {
        let began = self.folder.join("call.json").metadata().and_then(|data| data.modified());
        began.ok().and_then(|time| time.elapsed().ok()).unwrap_or_default()
    }

    /// Notice when the one who waits is gone without a word.
    fn watch(folder: PathBuf, cancelled: Arc<std::sync::atomic::AtomicBool>) {
        loop {
            std::thread::sleep(Duration::from_millis(50));
            let alone = locked(&folder.join("front")).is_some();
            if folder.join("left").exists() {
                return;
            }
            if alone {
                cancelled.store(true, Ordering::Release);
                std::thread::sleep(FAREWELL);
                let _ = fs::remove_dir_all(&folder);
                std::process::exit(1);
            }
        }
    }
}

/// Somebody has to take the end of a child while this process lives, as in `mcp`.
fn take_end(child: Option<Child>) {
    child.map(|mut child| std::thread::spawn(move || child.wait()));
}

fn json(path: &Path) -> Value {
    fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn prune() {
    for entry in fs::read_dir(place()).into_iter().flatten().flatten() {
        let time = entry.metadata().and_then(|data| data.modified()).unwrap_or(SystemTime::now());
        let call = Call { folder: entry.path() };
        if time.elapsed().is_ok_and(|age| age > OLD) && !call.works() {
            let _ = fs::remove_dir_all(call.folder);
        }
    }
}

/// A file that somebody still writes.
struct Tail {
    file: Option<File>,
    at: u64,
    /// The last lines, for who asks why it has ended.
    last: String,
}

impl Tail {
    fn new(call: &Call, name: &str) -> Self {
        Self { file: File::open(call.folder.join(name)).ok(), at: 0, last: String::new() }
    }
    /// The lines since the last time, without the end of the last one. A part of a line waits for the rest of it.
    fn read(&mut self, all: bool) -> String {
        let mut bytes = Vec::new();
        if let Some(file) = &mut self.file {
            let _ = file.seek(SeekFrom::Start(self.at)).and_then(|_| file.read_to_end(&mut bytes));
        }
        let end = if all { bytes.len() } else { bytes.iter().rposition(|byte| *byte == b'\n').map_or(0, |at| at + 1) };
        self.at += end as u64;
        let text = String::from_utf8_lossy(&bytes[..end]).into_owned();
        if !text.is_empty() {
            self.last.clone_from(&text);
        }
        text.strip_suffix('\n').map_or(text.clone(), str::to_owned)
    }
}

/// Where the work of this process says what it does.
static STATE: OnceLock<(PathBuf, Mutex<Option<Instant>>)> = OnceLock::new();

/// Say how far the work is. It costs nothing to call this often.
pub fn tell(how: impl FnOnce() -> String) {
    tell_build(|| Progress { text: how(), ..Progress::default() });
}
/// The same of a build.
pub fn tell_build(how: impl FnOnce() -> Progress) {
    let Some((file, last)) = STATE.get() else { return };
    let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_none_or(|last| last.elapsed() > Duration::from_millis(250)) {
        *last = Some(Instant::now());
        let _ = fs::write(file, how().to_value().to_string());
    }
}

/// Do the work of a call, as its own process.
pub fn work(folder: PathBuf) -> ExitCode {
    // Somebody may look at this very moment whether it is locked, so this waits.
    let lock = File::options().read(true).append(true).create(true).open(folder.join("work"));
    let _lock = lock.and_then(|file| file.lock().map(|()| file));
    let _ = STATE.set((folder.join("state"), Mutex::new(None)));
    let call = json(&folder.join("call.json"));
    let place = call["folder"].as_str().unwrap_or_default();
    let mut context = Context::new(place.into(), None, FAR);
    context.timeout = call["timeout"].as_f64().map(Duration::from_secs_f64);
    (context.waits, context.works, context.json) = (true, true, call["json"] == true);
    context.most = call["most"].as_u64().map_or(usize::MAX, |most| most as usize);
    context.game = call["game"].as_str().map(str::to_owned);
    let (watched, cancelled) = (folder.clone(), context.cancelled.clone());
    std::thread::spawn(move || Call::watch(watched, cancelled));
    let words = call["words"].as_array().into_iter().flatten();
    let word = |word: &Value| Word { text: word[0].as_str().unwrap_or_default().into(), quoted: word[1] == true };
    let result = crate::execute(&mut context, call["command"].as_str().unwrap_or_default(), words.map(word).collect());
    let end = json!({"problem": result.err().map(|problem| problem.to_value()), "pictures": context.pictures,
        "shots": context.shots});
    let _ = fs::write(folder.join("end.json"), end.to_string());
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_beside_the_first_build_tells_how_far_that_is() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("Cargo.toml"), "[package]\nname = \"a\"\n").unwrap();
        fs::write(folder.path().join("AGENTS.md"), "").unwrap();
        let mut context = Context::new(folder.path().into(), None, FAR);
        context.waits = true;
        context.collect();
        let begun = |command: &str, state: Progress| {
            let call = Call::new(&context, command, &[]).unwrap();
            fs::write(call.folder.join("state"), state.to_value().to_string()).unwrap();
            call
        };
        let build = |done: u32, first: bool| Progress {
            text: format!("{done} of 300 crates are built"),
            first,
            crates: Some([done, 0, 300]),
            seconds: 30.,
        };
        let new = begun("build", build(250, true));
        new.leave();
        // Its cargo waits for the other one.
        let run = begun("run", Progress { text: "it waits".into(), first: true, ..Progress::default() });
        assert!(run.first().is_some_and(|build| build.is_long()));
        assert!(run.goes_on(&mut context).is_told());
        let said = context.take();
        for part in
            ["not done yet after ", "nothing is wrong: ", "250 of 300 crates", " left", "read AGENTS.md", "wait"]
        {
            assert!(said.contains(part), "{part}: {said}");
        }
        // Whoever asks for the game meanwhile hears of it, once nobody waits for the call any more.
        assert!(begins_a_game(folder.path()).is_none());
        run.leave();
        let (call, how) = begins_a_game(folder.path()).unwrap();
        assert!(call == "run" && how.starts_with("250 of 300 crates"), "{call}: {how}");
        // At its end, and after an edit, the answer itself comes soon.
        let state = |build: Progress| fs::write(new.folder.join("state"), build.to_value().to_string()).unwrap();
        state(build(298, true));
        assert!(run.first().is_some_and(|build| !build.is_long()));
        state(build(150, false));
        assert_eq!(run.first(), None);
        [new, run].iter().for_each(|call| fs::remove_dir_all(&call.folder).unwrap());
    }
}
