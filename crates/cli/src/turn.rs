//! `turn`: any command in the line of this computer, such as `cargo test --workspace`. The line itself is the crate
//! `agentengine-turns`.
use crate::ahead;
use crate::out::Context;
use crate::problem::{Problem, Result};
use crate::words::Word;
use agentengine_turns::{Job, Kind, Line, Places, State, Turn, inside};
use std::process::{Child, Command, ExitStatus};
use std::sync::mpsc::channel;
use std::thread::JoinHandle;

/// Cargo starts each program with tests through this one, which gives it as many threads as there is room for now.
const TESTS: &str = "--tests";

/// `turn [--long | --spare] -- COMMAND ..`. Returns its exit code.
pub fn run(context: &Context, mut words: Vec<Word>) -> Result<i32> {
    let first = |words: &[Word]| words.first().map(|word| word.text.clone()).unwrap_or_default();
    if first(&words) == TESTS {
        let program = words.split_off(1);
        return tests(&program);
    }
    let kind = match first(&words).as_str() {
        "--long" => Kind::Long,
        "--spare" => Kind::Spare,
        _ => Kind::Short,
    };
    words.drain(..usize::from(kind != Kind::Short));
    let dashes = first(&words) == "--";
    words.drain(..usize::from(dashes));
    let Some(program) = words.first() else {
        jobs().iter().for_each(|line| println!("{line}"));
        return Ok(0);
    };
    if program.text.starts_with('-') {
        return Err(Problem::usage(format!("`turn` has no option `{}`", program.text))
            .fix("such as `agentengine turn --long -- cargo test --workspace`"));
    }
    if !dashes && !on_path(&program.text) {
        return Err(Problem::usage(format!("`turn` runs a program, and there is no `{}`", program.text))
            .fix("such as `agentengine turn -- cargo test`; the view of a game turns with `input motion 40 0`"));
    }
    // Others are told where it works.
    std::env::set_current_dir(&context.folder).map_err(|e| Problem::file(&context.folder, &e))?;
    let mut command = command(&words);
    let line = words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" ");
    if kind != Kind::Spare {
        ahead::end(&context.folder);
    }
    let turn = take(&line, kind);
    if let Some(turn) = &turn {
        equip(turn, &mut command);
    }
    let code = started(&mut command, &program.text).and_then(|child| ended(child, &program.text));
    drop(turn);
    code
}

fn on_path(name: &str) -> bool {
    crate::compile::program_of(name).is_file()
}

fn command(words: &[Word]) -> Command {
    let mut command = Command::new(crate::compile::program_of(&words[0].text));
    command.args(words[1..].iter().map(|word| &word.text));
    command
}

fn started(command: &mut Command, name: &str) -> Result<Child> {
    let fault = |e| Problem::usage(format!("`{name}` does not start: {e}")).fix("write the program and its words");
    command.spawn().map_err(fault)
}

fn ended(mut child: Child, name: &str) -> Result<i32> {
    let status = child.wait().map_err(|e| Problem::usage(format!("`{name}` is lost: {e}")))?;
    Ok(code(status).unwrap_or_else(|| {
        eprintln!("{name} has ended: {status}");
        128 + signal(status)
    }))
}

fn code(status: ExitStatus) -> Option<i32> {
    status.code()
}
#[cfg(unix)]
fn signal(status: ExitStatus) -> i32 {
    std::os::unix::process::ExitStatusExt::signal(&status).unwrap_or(0)
}
#[cfg(not(unix))]
fn signal(_: ExitStatus) -> i32 {
    0
}

/// A turn in the line, or `None` when there is no line, or this process runs in a turn already.
pub fn take(what: &str, kind: Kind) -> Option<Turn> {
    // One that nobody waits for lives longer than the turn in which it was started.
    let line = Line::here().filter(|_| kind == Kind::Spare || !inside())?;
    match kind {
        Kind::Short => return line.short(what).ok(),
        Kind::Spare => return line.spare(what).ok(),
        Kind::Long => {}
    }
    let mut told = false;
    let wait = |before: &[Job]| {
        if !std::mem::replace(&mut told, true) {
            eprintln!("waits for its turn. Long jobs before this one:");
            before.iter().for_each(|job| eprintln!("  {job}"));
        }
        true
    };
    line.long(what, wait).ok().flatten()
}

/// For who does several things at once and takes a place for each. `None` when nothing is shared.
pub fn places() -> Option<Places> {
    Line::here().map(|line| line.places())
}

/// Its jobs come from the turn, and so do the threads of tests that cargo starts.
pub fn equip(turn: &Turn, command: &mut Command) {
    turn.equip(command);
    let target = env!("AGENTENGINE_TARGET").to_uppercase().replace(['-', '.'], "_");
    let name = format!("CARGO_TARGET_{target}_RUNNER");
    let own = std::env::current_exe().map(|own| own.display().to_string()).unwrap_or_default();
    // Cargo takes the setting apart at its spaces.
    if std::env::var_os(&name).is_none() && !own.is_empty() && !own.contains(char::is_whitespace) {
        command.env(name, format!("{own} turn {TESTS}"));
    }
}

fn tests(words: &[Word]) -> Result<i32> {
    let set = std::env::var("RUST_TEST_THREADS").ok().and_then(|text| text.parse::<usize>().ok());
    let mut command = command(words);
    let line = Line::here();
    let mut places = line.as_ref().map(Line::places);
    if let (Some(line), Some(places)) = (&line, &mut places) {
        let long = std::env::var_os("AGENTENGINE_TURN").is_some_and(|kind| kind == Kind::Long.name());
        let (most, least) = (set.unwrap_or(line.len()), line.len() / if long { 3 } else { 4 });
        // The process that waits for this one has a place too, and does not use it.
        let threads = 1 + places.take(most.saturating_sub(1), !long, 0);
        command.env("RUST_TEST_THREADS", threads.max(least.min(most)).max(1).to_string());
    }
    let name = words.first().map(|word| word.text.clone()).unwrap_or_default();
    let child = started(&mut command, &name)?;
    let ((end, ends), process) = (channel(), child.id());
    let follower = places.map(|places| std::thread::spawn(move || places.follow(process, &ends)));
    let code = ended(child, &name);
    drop(end);
    follower.map(JoinHandle::join);
    code
}

/// Who works and who waits, one line for each.
pub fn jobs() -> Vec<String> {
    let Some(line) = Line::here() else { return vec!["builds and tests of this computer take no turns".into()] };
    let jobs = line.jobs();
    let row = |job: &Job| {
        let kind = if job.kind == Kind::Long { "long, " } else { "" };
        let state = match job.state {
            _ if job.kind == Kind::Spare => "only what others leave".into(),
            State::Waits => "waits".into(),
            State::Runs => format!("{} of {} processors", job.places, line.len()),
            State::Rests => "does nothing any more, and nobody waits for it".into(),
        };
        format!("{job}: {kind}{state}")
    };
    if jobs.is_empty() { vec!["nobody builds or tests in turns".into()] } else { jobs.iter().map(row).collect() }
}
