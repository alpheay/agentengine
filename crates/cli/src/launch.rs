//! Starts, restarts and ends games.
use crate::args::{Args, duration};
use crate::compile::{self, Built, many, took};
pub use crate::games::last_words as words;
use crate::games::{self, Game, Record, crashed, folder, last_words, prune};
use crate::out::{Context, PATIENCE};
use crate::problem::{Kind, Problem, Result};
use crate::process;
use crate::step::{self, Step};
use agentengine_remote::{crashes, entries};
use serde_json::{Value, json};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A game that nobody talks to for so long ends by itself.
const KEEP: Duration = Duration::from_secs(15 * 60);
/// A person can play in a window without anybody talking to it.
const KEEP_WINDOW: Duration = Duration::from_secs(2 * 60 * 60);
/// Seconds after which a game for a moment ends when this process could not end it.
/// Several of them can work side by side, and the first waits for the last one, on a busy computer for minutes.
const ASIDE: u64 = 5 * 60;
/// How long a game may take to hear that it has to end.
const HEARING: Duration = Duration::from_secs(3);
/// And how long to do it.
const FAREWELL: Duration = Duration::from_secs(8);

/// How to start a game, as `run` was told.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Start {
    pub build: Vec<String>,
    /// For the game itself.
    pub args: Vec<String>,
    pub window: bool,
    pub keep: u64,
    /// Leave another game of the same name alone.
    pub beside: bool,
}

impl Start {
    pub fn read(args: &mut Args) -> Result<Self> {
        let build = compile::target(args)?;
        let window = args.flag("--window");
        let headless = args.flag("--headless");
        if window && headless {
            return Err(args.wrong("`--window` and `--headless` exclude each other".into()));
        }
        let no_gpu = args.flag("--no-gpu");
        if window && no_gpu {
            return Err(
                args.wrong("a window needs the graphics card, so `--no-gpu` does not go with `--window`".into())
            );
        }
        let keep = match args.text("--keep")?.as_deref() {
            Some("forever" | "0") => 0,
            Some(text) => duration(text)?.as_secs().max(1),
            None => if window { KEEP_WINDOW } else { KEEP }.as_secs(),
        };
        let beside = args.flag("--beside");
        let mut words = vec![if window { "--window" } else { "--headless" }.to_owned()];
        if no_gpu {
            words.push("--no-gpu".into());
        }
        if args.flag("--hold") {
            words.push("--hold".into());
        }
        for option in ["--seed", "--scene", "--state", "--speed", "--player"] {
            words.extend(args.text(option)?.into_iter().flat_map(|value| [option.to_owned(), value]));
        }
        Ok(Self { build, args: words, window, keep, beside })
    }
    /// In a window, as somebody wants it who plays.
    pub fn for_a_person() -> Self {
        Self { args: vec!["--window".into()], window: true, keep: KEEP_WINDOW.as_secs(), ..Self::default() }
    }
}

/// Milliseconds since 1970, for names of files that should not meet.
pub fn stamp() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis())
}

/// Build, start in place of the old game, wait until it answers, and play the script. Returns the game that runs now.
pub fn run(context: &mut Context, start: &Start, script: &[Step]) -> Result<Game> {
    let began = Instant::now();
    let folder = context.folder.clone();
    let stays = |mut problem: Problem| {
        if games::all(&folder).0.iter().any(|game| game.record.is_some()) {
            problem.cause += "\n  the old game goes on";
        }
        problem
    };
    let built = compile::build(context, &start.build).map_err(stays)?;
    context.is_built();
    let time = took(began);
    let old = if start.beside { Vec::new() } else { same(&built) };
    let mut start = start.clone();
    absolute(&mut start.args, &context.folder);
    let mut game = launch(context, &built, &start).map_err(stays)?;
    let (ours, others): (Vec<Game>, Vec<Game>) = old.into_iter().partition(|game| game.record.is_some());
    let mut note = String::new();
    for old in ours {
        // It may have been the game of somebody else who works here.
        let pid = old.entry.pid;
        match end(old) {
            Ok(_) => note += &format!("\nit replaces process {pid}"),
            Err(problem) => note += &format!("\nthe old game stays: {}", problem.cause),
        }
    }
    for other in &others {
        note += &format!(
            "\nanother {} runs too (process {}), which this tool did not start",
            other.title(),
            other.entry.pid
        );
    }
    greet(context, &mut game, &start, &built, "runs", &time, &note)?;
    if !script.is_empty() {
        crate::play::run(&mut game, context, script)?;
    }
    Ok(game)
}

/// Games of the same program in the same folder.
fn same(built: &Built) -> Vec<Game> {
    let (games, _) = games::all(&built.root);
    let ours = |game: &Game| match &game.record {
        Some(record) => record.exe.file_stem() == built.exe.file_stem() || copied(&record.exe, built),
        None => game.entry.name == built.name,
    };
    games.into_iter().filter(|game| game.root == built.root && ours(game)).collect()
}

fn copied(exe: &Path, built: &Built) -> bool {
    exe.file_stem().is_some_and(|stem| stem.to_string_lossy().starts_with(&format!("{}-", built.name)))
}

/// The game has another working folder than whoever typed the path.
fn absolute(args: &mut [String], folder: &Path) {
    for option in ["--state", "--player"] {
        if let Some(at) = args.iter().position(|arg| arg == option)
            && let Some(file) = args.get_mut(at + 1)
        {
            *file = folder.join(&*file).to_string_lossy().into_owned();
        }
    }
}

fn greet(
    context: &mut Context,
    game: &mut Game,
    start: &Start,
    built: &Built,
    verb: &str,
    time: &str,
    note: &str,
) -> Result<()> {
    let tick = game.call(context, "hash", Value::Null)?.tick;
    let held = game.client.held;
    let how = match start.window {
        true => "in a window",
        false if start.args.iter().any(|arg| arg == "--no-gpu") => "without a window and a graphics card",
        false => "without a window",
    };
    let state = if held { "held at" } else { "running from" };
    let warnings = if built.warnings > 0 { format!(", {}", many(built.warnings, "warning")) } else { String::new() };
    let end = match start.keep {
        0 => "ends only with `quit`".into(),
        keep => format!("ends {} after the last call", games::ago(keep)),
    };
    let pid = game.entry.pid;
    let text = format!(
        "{} {verb} {how}, {state} tick {tick} (built in {time}{warnings}; process {pid}; {end}){note}",
        game.title()
    );
    let value = json!({
        "name": game.title(), "pid": pid, "tick": tick, "held": held, "window": start.window,
        "warnings": built.warnings, "keep": start.keep, "root": game.root,
    });
    context.answer(text.lines().map(str::to_owned).collect(), &value, "");
    Ok(())
}

/// Start the program and wait until it answers.
pub fn launch(context: &Context, built: &Built, start: &Start) -> Result<Game> {
    let root = &built.root;
    for name in ["tool", "run"] {
        folder(root, name)?;
    }
    for left in games::unanswered(root, false) {
        end_unanswered(root, &left);
    }
    let logs = folder(root, "log")?;
    prune(&logs, "log", 20);
    let log = logs.join(format!("{}-{}.log", built.name, stamp()));
    let exe = own_copy(built)?;
    let mut command = Command::new(&exe);
    command.args(&start.args).arg("--root").arg(root).current_dir(root);
    process::detach(&mut command);
    let mut child = spawn(&mut command, &log, start.keep)?;
    let record = Record {
        pid: child.id(),
        exe,
        build: start.build.clone(),
        start: start.args.clone(),
        log,
        window: start.window,
        keep: start.keep,
        starter: std::process::id(),
    };
    let game = record.write(root).and_then(|()| wait(context, &mut child, root, &record));
    if game.is_err() {
        // It is a child of this process, so its number belongs to nobody else.
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_file(Record::file(root, record.pid));
    }
    if game.is_ok() {
        // How an earlier one ended is no news any more.
        crashes(root).iter().filter(|crash| crash.pid != record.pid).for_each(|crash| crash.forget(root));
    }
    // Somebody has to take its end, or it stays in the list of processes while this one lives.
    std::thread::spawn(move || child.wait());
    game
}

/// A game for a moment, in a folder of its own, so that nobody takes it for the one that is played.
/// It ends with this value.
pub struct Aside {
    pub game: Game,
    child: Child,
    folder: PathBuf,
}

impl Drop for Aside {
    fn drop(&mut self) {
        // It has nothing to save, and is a child of this process.
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// `script` is what it will play. A game that draws nothing in it starts without the graphics card. `None` is for one
/// that draws in any case.
pub fn aside(context: &Context, built: &Built, args: &[String], script: Option<&[Step]>) -> Result<Aside> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let own =
        folder(&built.root, "aside")?.join(format!("{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&own).map_err(|e| Problem::file(&own, &e))?;
    let log = own.join("output.log");
    let mut command = Command::new(&built.exe);
    command.args(args).arg("--root").arg(&own).current_dir(&built.root);
    if script.is_some_and(|steps| !step::draw(steps)) {
        // Also a name of the server. When a picture is wanted all the same, the game opens the card then.
        command.env("AGENTENGINE_LATE_CARD", "1");
    }
    // It stays in the group of this process, so Ctrl-C ends it too. If all else fails, it ends by itself.
    let started = spawn(&mut command, &log, ASIDE);
    let mut child = started.inspect_err(|_| drop(std::fs::remove_dir_all(&own)))?;
    let record = Record { pid: child.id(), exe: built.exe.clone(), log, ..Record::default() };
    match wait(context, &mut child, &own, &record) {
        Ok(game) => Ok(Aside { game, child, folder: own }),
        Err(problem) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_dir_all(&own);
            Err(problem)
        }
    }
}

/// Windows does not let cargo replace a program that runs.
fn own_copy(built: &Built) -> Result<PathBuf> {
    if !cfg!(windows) {
        return Ok(built.exe.clone());
    }
    let folder = folder(&built.root, "bin")?;
    // Those that still run cannot be removed, and stay.
    prune(&folder, "exe", 3);
    let copy = folder.join(format!("{}-{}.exe", built.name, stamp()));
    std::fs::copy(&built.exe, &copy).map_err(|e| Problem::file(&copy, &e))?;
    Ok(copy)
}

pub fn spawn(command: &mut Command, log: &Path, keep: u64) -> Result<Child> {
    let file = File::create(log).map_err(|e| Problem::file(log, &e))?;
    let second = file.try_clone().map_err(|e| Problem::file(log, &e))?;
    command.stdin(Stdio::null()).stdout(file).stderr(second);
    // The same name as in the server, whose half of the crate is not part of this program.
    command.env("AGENTENGINE_KEEP", keep.to_string());
    let program = command.get_program().to_string_lossy().into_owned();
    command.spawn().map_err(|e| Problem::new(Kind::Lost, format!("{program} does not start: {e}")))
}

/// Wait until the game answers a question, not only until it listens.
pub fn wait(context: &Context, child: &mut Child, root: &Path, record: &Record) -> Result<Game> {
    let mut pause = Duration::from_millis(1);
    let until = Instant::now() + context.one(PATIENCE);
    loop {
        let entry = entries(root).into_iter().find(|entry| entry.pid == record.pid);
        if let Some(entry) = entry
            && let Ok(Some(client)) = entry.connect()
        {
            let mut game = Game { entry, client, root: root.to_owned(), record: Some(record.clone()) };
            let asking = context.part(root.to_owned(), Some(until.saturating_duration_since(Instant::now())));
            game.call(&asking, "stats", Value::Null)?;
            return Ok(game);
        }
        let ended = child.try_wait().ok().flatten();
        if let Some(status) = ended {
            if let Some(crash) = crashes(root).into_iter().find(|crash| crash.pid == record.pid) {
                return Err(crashed(&crash));
            }
            let words = last_words(&record.output(12));
            let cause = format!("the game ended before it answered ({status}){words}");
            return Err(Problem::new(Kind::Lost, cause).fix(advice(&record.output(12))));
        }
        context.go_on()?;
        if Instant::now() > until {
            let words = last_words(&record.output(6));
            let mut cause = format!("the game does not answer in time{words}");
            for place in process::busy(record.pid) {
                cause += &format!("\n  busy in {place}");
            }
            return Err(Problem::new(Kind::Lost, cause).fix("`--timeout 600` gives it more time"));
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(20));
    }
}

/// What to do about a game that did not come up. Its own words often say it.
fn advice(output: &[String]) -> &'static str {
    if output.iter().any(|line| line.contains("fix:")) {
        ""
    } else {
        "a game has to serve the socket of `agentengine-remote` until `quit` when it is started with `--headless`"
    }
}

/// Build again and go on from the present state. The old game goes on when anything fails.
/// With `window` it goes on in one, for a person, and is not held.
pub fn restart(context: &mut Context, script: &[Step], window: bool) -> Result<Game> {
    let began = Instant::now();
    let mut old = crate::play::find(context)?;
    let Some(record) = old.record.clone() else {
        let cause = format!("this tool did not start {} (process {})", old.title(), old.entry.pid);
        return Err(Problem::no(cause).fix("end it yourself, then `agentengine run`"));
    };
    let goes_on = |mut problem: Problem| {
        problem.cause += "\n  the old game goes on";
        problem
    };
    context.folder = old.root.clone();
    let built = compile::build(context, &record.build).map_err(goes_on)?;
    context.is_built();
    let time = took(began);
    let file = folder(&old.root, "saves")?.join(format!("restart-{}.state", record.pid));
    let was_held = old.client.held;
    old.call(context, "pause", Value::Null)?;
    let saved = old.call(context, "save", json!({"file": file}));
    let mut start =
        Start { build: record.build, args: record.start, window: record.window, keep: record.keep, beside: false };
    if window && !start.window {
        start.args.retain(|arg| arg != "--headless" && arg != "--hold" && arg != "--no-gpu");
        start.args.insert(0, "--window".into());
        (start.window, start.keep) = (true, KEEP_WINDOW.as_secs());
    }
    // The state brings its own scene and its own random numbers.
    for option in ["--state", "--scene", "--seed"] {
        if let Some(at) = start.args.iter().position(|arg| arg == option) {
            start.args.drain(at..(at + 2).min(start.args.len()));
        }
    }
    let args = start.args.clone();
    start.args.extend(["--state".into(), file.to_string_lossy().into_owned()]);
    // Without a window it is always held at first.
    if was_held && !window && start.window && !start.args.iter().any(|arg| arg == "--hold") {
        start.args.push("--hold".into());
    }
    let new = saved.and_then(|_| launch(context, &built, &start));
    let mut game = match new {
        Ok(game) => game,
        Err(problem) => {
            if !was_held {
                old.call(context, "resume", Value::Null)?;
            }
            // A mistake in a file ends a game from the beginning too.
            let is_file = |line: &str| line.contains(".toml:") && !line.contains(": warning: ");
            let next = match problem.cause.lines().any(is_file) {
                true => "correct the file, and call the same again",
                false => "`agentengine run` starts from the beginning",
            };
            let fresh = format!("{} {next}", problem.fix);
            return Err(goes_on(problem.fix(fresh.trim_start())));
        }
    };
    // The next restart starts with what `run` was told, not with this file.
    if let Some(record) = &mut game.record {
        record.start = args;
        record.write(&game.root)?;
    }
    end(old)?;
    let _ = std::fs::remove_file(&file);
    let note = notes(&game);
    greet(context, &mut game, &start, &built, "goes on", &time, &note)?;
    if !script.is_empty() {
        crate::play::run(&mut game, context, script)?;
    }
    Ok(game)
}

/// What a game says about an old state that it had to adapt.
fn notes(game: &Game) -> String {
    let lines = game.record.as_ref().map(|record| record.output(40)).unwrap_or_default();
    let notable = |line: &&String| {
        let line = line.to_lowercase();
        ["warn", "error", "note", "fault", "unknown", "missing"].iter().any(|word| line.contains(word))
    };
    lines.iter().filter(notable).take(6).map(|line| format!("\n  {line}")).collect()
}

/// End a game: ask it, and when it does not hear, end its process. Only one that this tool has started
/// is ended by force. Returns how it went.
pub fn end(mut game: Game) -> Result<&'static str> {
    game.client.timeout = HEARING;
    let asked = game.client.call("quit", Value::Null);
    game.client.timeout = FAREWELL;
    let gone = asked.is_ok() && game.client.wait_for_end() || game.client.lost == Some(agentengine_remote::Lost::Ended);
    let how = if gone {
        "ended"
    } else {
        let ours = game.record.as_ref().filter(|record| process::is_program(game.entry.pid, &record.exe));
        let Some(record) = ours else {
            let cause =
                format!("{} (process {}) does not end, and this tool did not start it", game.title(), game.entry.pid);
            return Err(Problem::new(Kind::Lost, cause).fix("end the process yourself"));
        };
        // The connection answers also when the simulation is stuck, and knows that it is the right process.
        if let Ok(Some(mut client)) = game.entry.connect() {
            client.timeout = Duration::from_secs(2);
            let _ = client.call("kill", Value::Null);
        }
        let until = Instant::now() + Duration::from_secs(1);
        while process::is_program(game.entry.pid, &record.exe) {
            if Instant::now() > until {
                process::kill(game.entry.pid);
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        "was stuck and ended by force"
    };
    // The files that only made sense while it ran.
    let _ = std::fs::remove_file(Record::file(&game.root, game.entry.pid));
    for crash in crashes(&game.root).iter().filter(|crash| crash.pid == game.entry.pid) {
        crash.forget(&game.root);
    }
    Ok(how)
}

fn end_unanswered(root: &Path, record: &Record) {
    process::kill(record.pid);
    // Without it nobody looks for this process again.
    let _ = std::fs::remove_file(Record::file(root, record.pid));
}

fn told(context: &mut Context, name: &str, pid: u32, how: &str) {
    let value = json!({"name": name, "pid": pid, "how": how});
    context.answer(vec![format!("{name} (process {pid}) {how}")], &value, "");
}

/// End this one game and no other, and say so.
pub fn finish(context: &mut Context, game: Game) -> Result<()> {
    let (name, pid) = (game.title().to_owned(), game.entry.pid);
    end(game).map(|how| told(context, &name, pid, how))
}

/// `quit`, for one game or for all.
pub fn quit(context: &mut Context, all: bool) -> Result<()> {
    let (mut problems, mut forced) = (Vec::new(), false);
    let wanted = context.game.clone();
    let meant = |name: &str, pid: u32| wanted.as_ref().is_none_or(|game| name == game || pid.to_string() == *game);
    for root in games::roots(&context.folder) {
        for left in games::unanswered(&root, true) {
            let name = left.exe.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            if !meant(&name, left.pid) {
                continue;
            }
            end_unanswered(&root, &left);
            told(context, &name, left.pid, "had never answered, and was ended by force");
            forced = true;
        }
    }
    let (_, shut) = games::all(&context.folder);
    for shut in shut.into_iter().filter(|shut| shut.ours && meant(&shut.entry.name, shut.entry.pid)) {
        process::kill(shut.entry.pid);
        // Once the process is gone, looking at it removes its file.
        let _ = std::fs::remove_file(Record::file(&shut.root, shut.entry.pid));
        told(context, &shut.entry.name, shut.entry.pid, "did not let this tool in, and was ended by force");
        forced = true;
    }
    let games = match games::find(context) {
        _ if all => games::all(&context.folder).0,
        Ok(game) => vec![game],
        Err(_) if forced => return Ok(()),
        // It is as wanted, also when the game has ended before by itself.
        Err(problem) if games::all(&context.folder).0.is_empty() && problem.kind == Kind::NoGame => {
            context.answer(problem.cause.lines().map(str::to_owned).collect(), &json!([]), "");
            return Ok(());
        }
        Err(problem) => return Err(problem),
    };
    if games.is_empty() && !forced {
        context.answer(vec!["no game runs".into()], &json!([]), "");
        return Ok(());
    }
    for game in games {
        let (name, pid) = (game.title().to_owned(), game.entry.pid);
        // Somebody else's game may be in use, so `--all` leaves it alone.
        if all && game.record.is_none() {
            context.answer(
                vec![format!("{name} (process {pid}) stays: this tool did not start it")],
                &json!({"pid": pid, "stays": true}),
                "",
            );
            continue;
        }
        problems.extend(finish(context, game).err());
    }
    problems.into_iter().next().map_or(Ok(()), Err)
}
