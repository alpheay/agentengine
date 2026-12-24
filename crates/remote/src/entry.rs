//! The file that says where a running game listens.
use crate::Crash;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What `.x/run/<name>-<pid>.json` says about a game.
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub pid: u32,
    pub port: u16,
    /// Seconds since 1970.
    pub started: u64,
    /// What the game says about its build, such as a commit.
    pub build: String,
    pub(crate) token: String,
    pub(crate) path: PathBuf,
}

/// Every game that has a file in this worktree, by name and process. Some may
/// be gone; [`Entry::connect`](crate::Entry::connect) finds out.
pub fn entries(root: &Path) -> Vec<Entry> {
    let files = fs::read_dir(folder(root)).into_iter().flatten().flatten().map(|file| file.path());
    let mut found: Vec<_> =
        files.filter(|path| path.extension().is_some_and(|e| e == "json")).filter_map(Entry::read).collect();
    found.sort_by(|a, b| (&a.name, a.pid).cmp(&(&b.name, b.pid)));
    found
}

pub(crate) fn folder(root: &Path) -> PathBuf {
    root.join(".x").join("run")
}

impl Entry {
    /// The panic of this game, if it had one.
    pub fn crash(&self) -> Option<Crash> {
        Crash::read(&self.path.with_extension("crash"))
    }

    pub(crate) fn read(path: PathBuf) -> Option<Self> {
        let value: Value = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
        let text = |key: &str| value[key].as_str().map(str::to_owned);
        // Somebody has copied the folder. The game belongs to the one where the first file is.
        let first = text("file").and_then(|first| fs::canonicalize(first).ok());
        if first.is_some_and(|first| fs::canonicalize(&path).is_ok_and(|path| path != first)) {
            return None;
        }
        Some(Self {
            name: text("name")?,
            pid: value["pid"].as_u64()?.try_into().ok()?,
            port: value["port"].as_u64()?.try_into().ok()?,
            started: value["started"].as_u64()?,
            build: text("build")?,
            token: text("token")?,
            path,
        })
    }

    /// Nobody else can read the file at any moment, and it appears complete.
    #[cfg(feature = "server")]
    pub(crate) fn write(&self) -> std::io::Result<()> {
        use std::io::Write;
        fs::create_dir_all(self.path.parent().unwrap_or(Path::new(".")))?;
        let _lock = self.lock()?;
        // Our listener is already bound. A stale record can name the port we just got.
        if Self::read(self.path.clone()).is_some_and(|old| {
            old.port != self.port && std::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, old.port)).is_ok()
        }) {
            let cause = format!("this process already has a server named {}", self.name);
            return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, cause));
        }
        let unfinished = self.path.with_extension("tmp");
        // Left behind by a process that had the same number.
        let _ = fs::remove_file(&unfinished);
        let mut file = private(&unfinished)?;
        let text = serde_json::json!({
            "name": self.name, "pid": self.pid, "port": self.port, "token": self.token,
            "started": self.started, "build": self.build, "file": std::path::absolute(&self.path)?.to_string_lossy(),
        });
        writeln!(file, "{text:#}")?;
        drop(file);
        fs::rename(&unfinished, &self.path)
    }

    /// Entries appear and disappear only under this lock, so nobody removes one that has just
    /// taken the place of another. The system lifts it when the file is closed, also when the
    /// process dies. The file itself stays, or two processes could lock two different ones.
    fn lock(&self) -> std::io::Result<fs::File> {
        let folder = self.path.parent().unwrap_or(Path::new("."));
        let file =
            fs::OpenOptions::new().write(true).create(true).truncate(false).open(folder.with_extension("lock"))?;
        file.lock().map(|()| file)
    }

    /// Remove the file, unless a newer game has written its own by now.
    pub(crate) fn remove(&self) {
        // Without the lock the file stays.
        let Ok(_lock) = self.lock() else { return };
        if Self::read(self.path.clone()).as_ref() == Some(self) {
            // The other side may have been faster.
            let _ = fs::remove_file(&self.path);
        }
    }

    /// Whether a process with this number exists. It takes some milliseconds,
    /// and only a game that is reached but does not answer needs it.
    pub(crate) fn has_process(&self) -> bool {
        let pid = self.pid.to_string();
        let output = if cfg!(windows) {
            Command::new("tasklist").args(["/NH", "/FI", &format!("PID eq {pid}")]).output()
        } else {
            Command::new("ps").args(["-o", "pid=", "-p", &pid]).output()
        };
        // Without an answer the file stays.
        output.map_or(true, |out| String::from_utf8_lossy(&out.stdout).split_whitespace().any(|word| word == pid))
    }
}

#[cfg(all(unix, feature = "server"))]
fn private(path: &Path) -> std::io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
}

/// A new file takes the rights of its folder, so they are replaced while it is
/// still empty.
#[cfg(all(windows, feature = "server"))]
fn private(path: &Path) -> std::io::Result<fs::File> {
    use std::io::Error;
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let file = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let variable = |name: &str| std::env::var(name).map_err(|e| Error::other(format!("{name}: {e}")));
    let user = format!("{}\\{}:F", variable("USERDOMAIN")?, variable("USERNAME")?);
    let mut icacls = Command::new("icacls");
    icacls.arg(path).args(["/inheritance:r", "/grant:r", &user]).creation_flags(CREATE_NO_WINDOW);
    let out = icacls.output()?;
    if !out.status.success() {
        return Err(Error::other(format!("icacls: {}", String::from_utf8_lossy(&out.stderr).trim())));
    }
    Ok(file)
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use std::sync::Barrier;
    use std::thread;
    use std::time::{Duration, Instant};

    fn entry(root: &Path, started: u64) -> Entry {
        let text = || started.to_string();
        let path = folder(root).join("ball-1.json");
        Entry { name: "ball".into(), pid: 1, port: 1, started, build: text(), token: text(), path }
    }

    #[test]
    fn concurrent_starts_publish_just_one_server() {
        use crate::{Options, Server};
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(folder(root.path())).unwrap();
        let lock = entry(root.path(), 0).lock().unwrap();
        let ready = Barrier::new(3);
        let start = || {
            let options = Options { root: root.path().into(), build: String::new() };
            ready.wait();
            Server::start(options, "ball")
        };
        thread::scope(|scope| {
            let a = scope.spawn(start);
            let b = scope.spawn(start);
            ready.wait();
            // Hold both contenders at registration, before either can publish.
            thread::sleep(Duration::from_millis(50));
            let files = fs::read_dir(folder(root.path())).unwrap().count();
            drop(lock);
            let results = [a.join().unwrap(), b.join().unwrap()];
            assert_eq!(files, 0, "even the temporary file needs the lock");
            assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
            let error = results.iter().find_map(|r| r.as_ref().err()).unwrap();
            assert!(error.cause.contains("already has a server"), "{error}");
            let found = entries(root.path());
            assert_eq!(found.len(), 1);
            assert!(found[0].connect().unwrap().is_some());
        });
    }

    const HOLDS: &str = "ENGINE_REMOTE_HOLDS_THE_LOCK";

    /// The process that the next test kills: this program again, with a folder.
    #[test]
    fn lock_holder() {
        let Some(root) = std::env::var_os(HOLDS) else { return };
        let _lock = entry(Path::new(&root), 0).lock().unwrap();
        fs::write(Path::new(&root).join("locked"), "").unwrap();
        // It is killed long before that.
        thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn a_dead_process_holds_no_lock() {
        let root = tempfile::tempdir().unwrap();
        let entry = entry(root.path(), 0);
        entry.write().unwrap();
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args(["entry::tests::lock_holder", "--exact"]).env(HOLDS, root.path());
        let mut holder = command.stdout(std::process::Stdio::null()).spawn().unwrap();
        while !root.path().join("locked").exists() {
            assert!(holder.try_wait().unwrap().is_none(), "the other process ended");
            thread::sleep(Duration::from_millis(5));
        }
        thread::scope(|scope| {
            let removal = scope.spawn(|| entry.remove());
            thread::sleep(Duration::from_millis(50));
            let waited = !removal.is_finished() && entry.path.exists();
            holder.kill().unwrap();
            holder.wait().unwrap();
            removal.join().unwrap();
            assert!(waited, "the lock of another process counts");
        });
        assert!(!entry.path.exists());
    }

    /// Each round removes an old entry at another moment while a new one is written.
    #[test]
    fn a_removal_never_hits_a_newer_entry() {
        const ROUNDS: std::ops::RangeInclusive<u64> = 1..=600;
        let root = tempfile::tempdir().unwrap();
        let start = Barrier::new(2);
        entry(root.path(), 0).write().unwrap();
        let lost = thread::scope(|scope| {
            let remover = scope.spawn(|| {
                for round in ROUNDS {
                    let old = entry(root.path(), round - 1);
                    start.wait();
                    let began = Instant::now();
                    while began.elapsed() < Duration::from_micros(round % 60 * 5) {}
                    old.remove();
                    start.wait();
                }
            });
            let mut lost = 0;
            for round in ROUNDS {
                let new = entry(root.path(), round);
                start.wait();
                // No panic here: the other thread would wait forever.
                let written = new.write();
                start.wait();
                if written.is_err() || Entry::read(new.path.clone()).as_ref() != Some(&new) {
                    lost += 1;
                    let _ = new.write();
                }
            }
            remover.join().unwrap();
            lost
        });
        assert_eq!(lost, 0, "new entries are gone");
    }
}
