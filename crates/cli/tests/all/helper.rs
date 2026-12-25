//! A copy of the game for each test, and calls that cannot hang.
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// Far beyond what a slow and busy computer needs.
const LIMIT: Duration = Duration::from_secs(120);
/// For a call with `--timeout`, such as the first build of the whole engine.
const LONG: Duration = Duration::from_secs(900);
pub const CRATES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

/// The real path, without the `\\?\` that Windows puts before it and that no manifest can say.
pub fn real(path: impl AsRef<Path>) -> PathBuf {
    let path = fs::canonicalize(path).unwrap();
    path.to_str().and_then(|path| path.strip_prefix(r"\\?\")).map_or(path.clone(), PathBuf::from)
}

pub struct Project {
    _folder: TempDir,
    pub root: PathBuf,
    /// Where cargo builds its game. Whoever builds there keeps the others waiting.
    pub builds: &'static str,
    /// For the environment of all its calls.
    pub more: Vec<(&'static str, String)>,
}

impl Project {
    /// A copy of the game, whose dependencies all tests share.
    pub fn new() -> Self {
        let project = Self::empty();
        copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ball"), &project.root);
        project.edit("Cargo.toml", "../../..", &real(CRATES).to_string_lossy().replace('\\', "/"));
        // Cargo tells the programs of all copies apart only by the name of their package.
        let test = std::thread::current().name().unwrap_or_default().replace("::", "-");
        project.edit("Cargo.toml", "name = \"ball\"\nversion", &format!("name = \"ball-{test}\"\nversion"));
        project.lock();
        project
    }

    pub fn empty() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let root = real(folder.path()).join("ball");
        fs::create_dir(&root).unwrap();
        // The end of the project, so that nobody looks for games above it.
        fs::create_dir(root.join(".git")).unwrap();
        Self { _folder: folder, root, builds: "games", more: Vec::new() }
    }

    /// The versions of the engine are on this computer already.
    pub fn lock(&self) {
        fs::copy(Path::new(CRATES).join("../Cargo.lock"), self.root.join("Cargo.lock")).unwrap();
    }

    pub fn edit(&self, file: &str, from: &str, to: &str) {
        let text = fs::read_to_string(self.root.join(file)).unwrap();
        assert!(text.contains(from), "{from}");
        fs::write(self.root.join(file), text.replace(from, to)).unwrap();
    }

    pub fn write(&self, file: &str, text: &str) {
        fs::write(self.root.join(file), text).unwrap();
    }

    pub fn command(&self, words: &[&str]) -> Command {
        // By its name, as somebody types it who has installed it.
        let program = Path::new(env!("CARGO_BIN_EXE_agentengine"));
        let paths = std::env::var_os("PATH").unwrap_or_default();
        let paths = [program.parent().unwrap().to_owned()].into_iter().chain(std::env::split_paths(&paths));
        let mut command = Command::new(program.file_name().unwrap());
        command.env("PATH", std::env::join_paths(paths).unwrap());
        command.args(words).current_dir(&self.root).stdin(Stdio::null());
        // Nobody would wait for its end, and its folder goes away.
        command.args((words.first() == Some(&"new")).then_some("--no-build"));
        // Each game has its own program, and what it is built from lies in one place.
        command.env_remove("CARGO_TARGET_DIR").env("CARGO_NET_OFFLINE", "true").env_remove("AGENTENGINE_GAME");
        // Nothing of these tests belongs into the builds that the games on this computer share.
        command.env("AGENTENGINE_CACHE", self.root.with_file_name("kept"));
        command.env("CARGO_BUILD_BUILD_DIR", Path::new(env!("CARGO_TARGET_TMPDIR")).join(self.builds));
        command.envs(self.more.iter().cloned());
        command
    }

    /// The exit code and what it said, on both ways.
    pub fn call(&self, words: &[&str], input: &str) -> (i32, String) {
        let mut command = self.command(words);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = finish(child, words);
        let text = [out.stdout, out.stderr].map(|bytes| String::from_utf8(bytes).unwrap()).concat();
        (out.status.code().unwrap_or(-1), text)
    }

    /// A call and its end. Others build on this computer too, and a build that goes on is no fault.
    fn done(&self, words: &[&str]) -> (i32, String) {
        let began = Instant::now();
        let (mut code, mut text) = self.call(words, "");
        while code == 6 && text.contains("not done yet") && began.elapsed() < LONG {
            (code, text) = self.call(&["wait", "--timeout", "100"], "");
        }
        (code, text)
    }

    #[track_caller]
    pub fn good(&self, words: &[&str]) -> String {
        let (code, text) = self.done(words);
        assert_eq!(code, 0, "{words:?}\n{text}");
        text
    }

    #[track_caller]
    pub fn bad(&self, code: i32, words: &[&str]) -> String {
        let (found, text) = if code == 6 { self.call(words, "") } else { self.done(words) };
        assert_eq!(found, code, "{words:?}\n{text}");
        text
    }

    /// The numbers of the processes whose games have a file here.
    pub fn games(&self) -> Vec<u32> {
        agentengine_remote::entries(&self.root).iter().map(|entry| entry.pid).collect()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        // The folder goes away, so no game may be left in it.
        let _ = self.call(&["quit", "--all"], "");
    }
}

pub fn finish(mut child: Child, what: &[&str]) -> Output {
    // Answers here are shorter than what a pipe holds, except pictures, which `mcp` reads by itself.
    let began = Instant::now();
    let limit = if what.contains(&"--timeout") { LONG } else { LIMIT };
    while child.try_wait().unwrap().is_none() {
        if began.elapsed() > limit {
            child.kill().unwrap();
            panic!("{what:?} hangs: {:?}", child.wait_with_output());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    child.wait_with_output().unwrap()
}

pub fn wait_until(what: &str, mut so: impl FnMut() -> bool) {
    let began = Instant::now();
    while !so() {
        assert!(began.elapsed() < LIMIT, "waited in vain: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for item in fs::read_dir(from).unwrap().flatten() {
        let (path, name) = (item.path(), item.file_name());
        if path.is_dir() {
            if name != "target" && name != ".x" {
                copy(&path, &to.join(name));
            }
        } else {
            // Not `fs::copy`: the file has to be newer than what the last run of this test has built.
            fs::write(to.join(name), fs::read(path).unwrap()).unwrap();
        }
    }
}

/// Every one of these parts is in the text, in this order.
#[track_caller]
pub fn says(text: &str, parts: &[&str]) {
    let mut rest = text;
    for part in parts {
        let Some(at) = rest.find(part) else { panic!("`{part}` is missing in\n{text}") };
        rest = &rest[at + part.len()..];
    }
}
