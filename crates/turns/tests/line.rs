//! Several jobs in one line, in a folder of its own.
use agentengine_turns::{Kind, Line, State, Turn};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
#[cfg(unix)]
use std::{
    fs::File,
    io::{Read, Write},
};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("agentengine-turns-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Self(folder)
    }
    fn line(&self, all: usize) -> Line {
        Line::at(&self.0, all).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[track_caller]
fn wait_until(what: &str, mut so: impl FnMut() -> bool) {
    let began = Instant::now();
    while !so() {
        assert!(began.elapsed() < Duration::from_secs(30), "waited in vain: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn long(line: &Line, what: &str) -> Turn {
    line.long(what, |_| true).unwrap().unwrap()
}

#[test]
fn long_jobs_run_two_at_a_time_and_nobody_is_overtaken() {
    let folder = Folder::new("order");
    let line = folder.line(4);
    let mut held = vec![long(&line, "a"), long(&line, "b")];
    // With free processors the next one would begin.
    let mut busy = line.places();
    busy.take(9, true, 0);
    // Somebody who gives up is not in the way later.
    assert!(line.long("c", |before| before.len() < 2).unwrap().is_none());
    let (came, comes) = channel();
    std::thread::scope(|scope| {
        for (i, name) in ["d", "e"].into_iter().enumerate() {
            let (came, line) = (came.clone(), &line);
            scope.spawn(move || {
                let turn = long(line, name);
                came.send(name).unwrap();
                drop(turn);
            });
            wait_until("it is in the line", || {
                line.jobs().iter().filter(|job| job.state == State::Waits).count() == i + 1
            });
        }
        // A short one does not care.
        drop(line.short("s").unwrap());
        assert!(comes.try_recv().is_err());
        held.pop();
        assert_eq!([comes.recv().unwrap(), comes.recv().unwrap()], ["d", "e"]);
    });
    assert_eq!(line.jobs().iter().map(|job| job.what.as_str()).collect::<Vec<_>>(), ["a"]);
}

/// What cargo does with its tokens: take one for each job, and write it back.
#[cfg(unix)]
struct Cargo(File);

#[cfg(unix)]
impl Cargo {
    fn new(turn: &Turn) -> Self {
        let mut command = Command::new("cargo");
        turn.equip(&mut command);
        let flags = command.get_envs().find(|(name, _)| *name == "CARGO_MAKEFLAGS").unwrap().1.unwrap();
        let path = flags.to_str().unwrap().rsplit_once("fifo:").unwrap().1.to_owned();
        Self(File::options().read(true).write(true).open(path).unwrap())
    }
    /// Waits for as many tokens.
    fn take(&mut self, count: usize) {
        self.0.read_exact(&mut vec![0; count]).unwrap();
    }
    fn give(&mut self, count: usize) {
        self.0.write_all(&vec![b'+'; count]).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn a_build_gets_what_others_leave_and_gives_it_back() {
    let folder = Folder::new("share");
    let line = folder.line(6);
    let (first, second) = (long(&line, "a"), long(&line, "b"));
    let (mut a, mut b) = (Cargo::new(&first), Cargo::new(&second));
    // Of six processors one is kept, and each of the two has one for its first job. So three are left.
    a.take(3);
    let free = || {
        let mut places = line.places();
        places.take(9, true, 0)
    };
    assert!(free() <= 1);
    // A job that has just begun finds the one that is kept.
    let short = line.short("s").unwrap();
    assert_eq!(free(), 0);
    drop(short);
    a.give(3);
    b.take(3);
    b.give(3);
    // What nobody uses is there for all others.
    wait_until("the tokens are back", || free() >= 3);
    drop((first, second));
    assert_eq!(free(), 6);
    assert!(std::fs::read_dir(folder.0.join("jobs")).unwrap().next().is_none());
}

/// Not a test: the process that the next one kills.
#[test]
fn a_holder() {
    let Some(folder) = std::env::var_os("TURNS_TEST") else { return };
    let line = Line::at(folder.as_ref(), 6).unwrap();
    let mut places = line.places();
    let _turns = [long(&line, "a"), long(&line, "b")];
    println!("\nholds {}", places.take(9, true, 0));
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn a_process_that_is_killed_gives_its_places_back() {
    let folder = Folder::new("killed");
    let line = folder.line(6);
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", "a_holder", "--nocapture"]).env("TURNS_TEST", &folder.0).env_remove("AGENTENGINE_TURN");
    let mut holder = command.stdout(Stdio::piped()).spawn().unwrap();
    let said = BufReader::new(holder.stdout.take().unwrap()).lines().map(Result::unwrap);
    said.take_while(|line| !line.starts_with("holds ")).for_each(drop);
    let jobs = line.jobs();
    assert!(jobs.len() == 2 && jobs.iter().all(|job| job.process == holder.id() && job.kind == Kind::Long), "{jobs:?}");
    assert_eq!(line.places().take(9, true, 0), 0);
    // On Unix that is `kill -9`.
    holder.kill().unwrap();
    holder.wait().unwrap();
    assert_eq!(line.places().take(9, true, 0), 6);
    let began = Instant::now();
    drop(long(&line, "c"));
    assert!(began.elapsed() < Duration::from_secs(5) && line.jobs().is_empty());
}

/// As a program with tests whose last one only waits.
#[test]
#[cfg(unix)]
fn a_program_that_only_waits_gives_its_places_back() {
    let folder = Folder::new("idle");
    let line = folder.line(6);
    let mut places = line.places();
    assert_eq!((places.take(4, true, 0), line.places().free()), (4, 2));
    let mut program = Command::new("sleep").arg("60").spawn().unwrap();
    let ((end, ends), process) = (std::sync::mpsc::channel(), program.id());
    let follower = std::thread::spawn(move || places.follow(process, &ends));
    wait_until("all are free", || line.places().free() == 6);
    drop(end);
    follower.join().unwrap();
    program.kill().unwrap();
    program.wait().unwrap();
}

#[test]
fn a_folder_that_cannot_be_used_is_no_line() {
    let folder = Folder::new("file");
    std::fs::write(&folder.0, "").unwrap();
    assert!(Line::at(&folder.0, 4).is_err());
    std::fs::remove_file(&folder.0).unwrap();
}

#[test]
fn the_next_long_job_begins_when_there_is_nothing_to_do() {
    let folder = Folder::new("calm");
    let line = folder.line(8);
    let _held = [long(&line, "a"), long(&line, "b")];
    let mut told = 0;
    let third = line.long("c", |before| {
        told = before.len();
        true
    });
    assert!(third.unwrap().is_some() && told == 2);
}
