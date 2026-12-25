//! `cargo run --release -p kits -- --prove FOLDER [OTHER]`: does everything that has to work on a new kind of computer,
//! and leaves a report, the outputs and the pictures in the folder. OTHER is such a folder from a computer on which
//! all is well: hashes, recordings and pictures are compared with it. `docs/Windows.md` says what it cannot prove.
use crate::lay::KITS;
use crate::{hashes, pictures};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

/// A step that takes longer than this hangs.
const HANGS: Duration = Duration::from_secs(3600);
/// A game that players start is well if it still runs after this.
const LIVES: Duration = Duration::from_secs(8);
const GAMES: [&str; 4] = ["ember", "lantern", "skirmish", "valley"];

struct Proof {
    folder: PathBuf,
    other: Option<PathBuf>,
    tool: PathBuf,
    report: Vec<String>,
    bad: usize,
}

pub fn all(words: &[String]) -> ExitCode {
    let path = |at: usize| words.get(at).and_then(|word| std::path::absolute(word).ok());
    let Some(folder) = path(0) else {
        eprintln!(
            "error: this needs a folder for the report\n  fix: `cargo run --release -p kits -- --prove ../proof`"
        );
        return ExitCode::from(2);
    };
    let tool = ["outputs", "pictures", "recordings", "games"]
        .iter()
        .try_for_each(|part| fs::create_dir_all(folder.join(part)))
        .map_err(|e| format!("{}: {e}", folder.display()))
        .and_then(|()| pictures::tool());
    let tool = match tool {
        Ok(tool) => tool,
        Err(cause) => {
            eprintln!("error: {cause}");
            return ExitCode::FAILURE;
        }
    };
    let mut proof = Proof { folder, other: path(1), tool, report: Vec::new(), bad: 0 };
    proof.about();
    proof.hashes();
    GAMES.iter().for_each(|name| proof.game(name));
    for piece in crate::PIECES.iter().filter(|piece| crate::is_start(piece)) {
        proof.start(piece);
    }
    if cfg!(windows) {
        let words = ["test", "-p", "agentengine-gpu", "-p", "agentengine-render", "--no-fail-fast"];
        let mut command = cargo(&words);
        proof.tests("software", command.env("AGENTENGINE_GPU", "software"));
    }
    proof.tests("tests", &mut cargo(&["test", "--workspace", "--no-fail-fast"]));
    println!("{}: {} of {} failed", proof.folder.display(), proof.bad, proof.report.len());
    if proof.bad == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn cargo(words: &[&str]) -> Command {
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command.args(words).current_dir(Path::new(KITS).join(".."));
    command
}

/// Wait for its end, but not for ever.
fn ended(child: &mut Child, most: Duration) -> Option<i32> {
    let start = Instant::now();
    while start.elapsed() < most {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status.code().unwrap_or(-1));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

impl Proof {
    fn tell(&mut self, good: bool, what: &str, how: &str) {
        self.bad += usize::from(!good);
        let line = format!("{} {what}: {how}", if good { "good" } else { "BAD " });
        println!("{line}");
        self.report.push(line);
        // After each step, because the next one may end this program too.
        let _ = fs::write(self.folder.join("report.txt"), self.report.join("\n") + "\n");
    }

    /// Run it, and keep what it says. A game that holds the pipe of its caller shows here: the output has no end then.
    fn run(&self, name: &str, command: &mut Command) -> (bool, String) {
        let place = self.folder.join("outputs").join(format!("{name}.txt"));
        let child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(e) => return (false, format!("it does not start: {e}")),
        };
        let pipes = [
            child.stdout.take().map(|pipe| Box::new(pipe) as Box<dyn std::io::Read + Send>),
            child.stderr.take().map(|pipe| Box::new(pipe) as Box<dyn std::io::Read + Send>),
        ];
        let (send, receive) = std::sync::mpsc::channel();
        for mut pipe in pipes.into_iter().flatten() {
            let send = send.clone();
            std::thread::spawn(move || {
                let mut bytes = Vec::new();
                let _ = pipe.read_to_end(&mut bytes);
                let _ = send.send(String::from_utf8_lossy(&bytes).into_owned());
            });
        }
        let Some(code) = ended(&mut child, HANGS) else {
            let _ = child.kill();
            return (false, format!("it did not end in {} minutes", HANGS.as_secs() / 60));
        };
        let mut text = String::new();
        for _ in 0..2 {
            let Ok(part) = receive.recv_timeout(Duration::from_secs(20)) else {
                return (false, format!("it has ended with {code}, but something still holds its output"));
            };
            text += &part;
        }
        let _ = fs::write(&place, &text);
        (code == 0, text)
    }

    /// Run it, and report how it went with the last line that it said.
    fn step(&mut self, name: &str, command: &mut Command) -> bool {
        let start = Instant::now();
        let (good, text) = self.run(name, command);
        let last = text.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("it says nothing").trim();
        self.tell(good, name, &format!("{last} ({:.1} s)", start.elapsed().as_secs_f64()));
        good
    }

    fn call(&self, folder: &Path, words: &[&str]) -> Command {
        let mut command = Command::new(&self.tool);
        command.args(["--timeout", "1800"]).arg("-C").arg(folder).args(words);
        command
    }

    fn about(&mut self) {
        let system = format!("{} on {}", std::env::consts::OS, std::env::consts::ARCH);
        let commit = self.run("commit", &mut commit()).1;
        self.tell(true, "computer", &format!("{system}, engine {}", commit.trim()));
        self.step("doctor", &mut self.call(Path::new(KITS), &["doctor"]));
    }

    fn hashes(&mut self) {
        let file = |folder: &Path| folder.join("hashes.txt").to_string_lossy().into_owned();
        let files: Vec<String> =
            [Some(&self.folder), self.other.as_ref()].into_iter().flatten().map(|f| file(f)).collect();
        let (good, told) = hashes::compare(&files);
        let _ = fs::write(self.folder.join("outputs").join("hashes.txt"), told.join("\n") + "\n");
        self.tell(good, "hashes", &told.join("; ").chars().take(400).collect::<String>());
    }

    /// Play the first script of a game, keep it as a recording, and play the recording of the other computer.
    fn game(&mut self, name: &str) {
        let folder = Path::new(KITS).join("..").join("games").join(name);
        let scripts = fs::read_dir(folder.join("tests")).into_iter().flatten().flatten().map(|file| file.path());
        let Some(script) = scripts.filter(|file| file.extension().is_some_and(|kind| kind == "play")).min() else {
            return self.tell(false, name, "it has no tests/*.play");
        };
        let script = fs::read_to_string(script).unwrap_or_default();
        let place = |folder: &Path, part: &str, ending: &str| {
            folder.join(part).join(format!("{name}.{ending}")).to_string_lossy().into_owned()
        };
        let (own, picture) = (place(&self.folder, "recordings", "replay"), place(&self.folder, "pictures", "png"));
        let played = self.step(&format!("{name}-run"), &mut self.call(&folder, &["run"]))
            && self.step(&format!("{name}-record"), &mut self.call(&folder, &["record", &own, &script, "--replace"]))
            && self.step(&format!("{name}-shot"), &mut self.call(&folder, &["shot", &picture, "--size", "1280x720"]));
        self.step(&format!("{name}-quit"), &mut self.call(&folder, &["quit"]));
        let Some(other) = self.other.clone().filter(|_| played) else { return };
        let theirs = place(&other, "recordings", "replay");
        self.step(&format!("{name}-replay"), &mut self.call(&folder, &["replay", &theirs]));
        self.like(name, &picture, &place(&other, "pictures", "png"));
    }

    /// Two cards never draw the same to the last bit, so somebody has to look at the differences.
    fn like(&mut self, name: &str, own: &str, other: &str) {
        let red = self.folder.join("pictures").join(format!("{name}-difference.png")).to_string_lossy().into_owned();
        let (_, told) = self
            .run(&format!("{name}-compare"), &mut self.call(Path::new(KITS), &["compare", own, other, "--out", &red]));
        let first = told.lines().next().unwrap_or("nothing was compared");
        self.tell(true, &format!("{name}-picture"), &format!("to look at: {first}"));
    }

    /// A new game from a starting point: made, tested, seen, packed, and started as a player does.
    fn start(&mut self, piece: &str) {
        let name = piece.rsplit('/').next().unwrap_or(piece);
        let games = self.folder.join("games");
        // A game of an earlier proof stays, and has its own name.
        let taken = |number: &u32| games.join(format!("{name}-{number}")).exists();
        let own = format!("{name}-{}", (1..).find(|number| !taken(number)).unwrap_or(1));
        let folder = games.join(&own);
        let engine = Path::new(KITS).join("..").to_string_lossy().into_owned();
        if !self
            .step(&format!("{name}-new"), &mut self.call(&games, &["new", &own, "--start", name, "--engine", &engine]))
        {
            return;
        }
        self.step(&format!("{name}-test"), &mut self.call(&folder, &["test"]));
        let picture = self.folder.join("pictures").join(format!("{name}.png")).to_string_lossy().into_owned();
        let script = format!("step 60; shot {picture:?} --size 1280x720; quit");
        if self.step(&format!("{name}-shot"), &mut self.call(&folder, &["run", &script]))
            && let Some(other) = self.other.clone()
        {
            let theirs = other.join("pictures").join(format!("{name}.png")).to_string_lossy().into_owned();
            self.like(name, &picture, &theirs);
        }
        let mut export = cargo(&["run", "--", "--export", "dist"]);
        if self.step(&format!("{name}-export"), export.current_dir(&folder)) {
            self.lives(name, &folder.join("dist"));
        }
    }

    /// The program for players opens its window and does not end by itself.
    fn lives(&mut self, name: &str, dist: &Path) {
        let Some(program) = program(dist) else { return self.tell(false, name, "there is no program in `dist`") };
        let log = self.folder.join("outputs").join(format!("{name}-player.txt"));
        let started = File::create(&log).and_then(|file| {
            let second = file.try_clone()?;
            // Away from the folder of the game, whose files it must not need.
            Command::new(&program).current_dir(std::env::temp_dir()).stdout(file).stderr(second).spawn()
        });
        let what = format!("{name}-player");
        match started {
            Err(e) => self.tell(false, &what, &format!("{}: {e}", program.display())),
            Ok(mut child) => match ended(&mut child, LIVES) {
                Some(code) => self.tell(false, &what, &format!("it has ended with {code}, see {}", log.display())),
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    self.tell(true, &what, &format!("it still ran after {} s", LIVES.as_secs()));
                }
            },
        }
    }

    fn tests(&mut self, name: &str, command: &mut Command) {
        let start = Instant::now();
        let (good, text) = self.run(name, command);
        let count = |what: &str| -> usize {
            let results = text.lines().filter(|line| line.starts_with("test result: "));
            let before = |line: &str| {
                line.split(what).next()?.rsplit([' ', '.', ';']).find(|w| !w.is_empty())?.parse::<usize>().ok()
            };
            results.filter_map(before).sum()
        };
        let failed: Vec<&str> =
            text.lines().filter_map(|line| line.strip_prefix("test ")?.strip_suffix(" ... FAILED")).collect();
        let how = format!(
            "{} passed, {} failed, {} left out in {:.0} s{}{}",
            count(" passed"),
            count(" failed"),
            count(" ignored"),
            start.elapsed().as_secs_f64(),
            if failed.is_empty() { "" } else { ": " },
            failed.join(", ")
        );
        self.tell(good, name, &how);
    }
}

fn commit() -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(KITS).args(["describe", "--always", "--dirty", "--abbrev=12"]);
    command
}

/// On a Mac it lies in an application.
fn program(dist: &Path) -> Option<PathBuf> {
    let files = |folder: &Path| -> Vec<PathBuf> {
        fs::read_dir(folder).into_iter().flatten().flatten().map(|item| item.path()).collect()
    };
    if cfg!(target_os = "macos") {
        let app = files(dist).into_iter().find(|path| path.extension().is_some_and(|kind| kind == "app"))?;
        return files(&app.join("Contents").join("MacOS")).into_iter().next();
    }
    files(dist).into_iter().find(|path| path.extension().is_some_and(|kind| kind == "exe"))
}
