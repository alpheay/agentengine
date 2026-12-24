//! What a game leaves behind when it panics, so that its end has a reason.
use crate::entry::folder;
use serde_json::Value;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// A panic of a game, from `.x/run/<name>-<pid>.crash`. It is also there when the game went on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Crash {
    pub name: String,
    pub pid: u32,
    /// The last finished tick.
    pub tick: u64,
    pub message: String,
    /// Where it happened, as `src/ball.rs:12:5`.
    pub place: String,
    pub thread: String,
    /// The functions of the game that led there, innermost first.
    pub frames: Vec<String>,
    /// The last requests of clients before it, oldest first.
    pub requests: Vec<String>,
    /// Seconds since 1970.
    pub time: u64,
}

/// Every crash that has left a file in this worktree, the newest first.
pub fn crashes(root: &Path) -> Vec<Crash> {
    let files = fs::read_dir(folder(root)).into_iter().flatten().flatten().map(|file| file.path());
    let mut found: Vec<_> =
        files.filter(|path| path.extension().is_some_and(|e| e == "crash")).filter_map(|p| Crash::read(&p)).collect();
    found.sort_by_key(|crash| std::cmp::Reverse((crash.time, crash.pid)));
    found
}

impl Crash {
    /// Remove its file.
    pub fn forget(&self, root: &Path) {
        // Somebody else may have been faster.
        let _ = fs::remove_file(self.file(root));
    }

    pub(crate) fn file(&self, root: &Path) -> PathBuf {
        folder(root).join(format!("{}-{}.crash", self.name, self.pid))
    }

    pub(crate) fn read(path: &Path) -> Option<Self> {
        Self::parse(&serde_json::from_slice(&fs::read(path).ok()?).ok()?)
    }

    pub(crate) fn parse(value: &Value) -> Option<Self> {
        let text = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
        let list = |key: &str| {
            let items = value[key].as_array().into_iter().flatten();
            items.filter_map(|item| item.as_str().map(str::to_owned)).collect()
        };
        Some(Self {
            name: value["name"].as_str()?.to_owned(),
            pid: value["pid"].as_u64()?.try_into().ok()?,
            tick: value["tick"].as_u64()?,
            message: text("message"),
            place: text("place"),
            thread: text("thread"),
            frames: list("frames"),
            requests: list("requests"),
            time: value["time"].as_u64().unwrap_or(0),
        })
    }

    #[cfg(feature = "server")]
    pub(crate) fn to_value(&self) -> Value {
        serde_json::json!({
            "name": self.name, "pid": self.pid, "tick": self.tick, "message": self.message, "place": self.place,
            "thread": self.thread, "frames": self.frames, "requests": self.requests, "time": self.time,
        })
    }
}

impl fmt::Display for Crash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} panicked after tick {}: {}", self.name, self.tick, self.message)?;
        // The innermost function usually is where it happened. Either path can start further out.
        let innermost = self.frames.first().and_then(|frame| frame.split(" in ").next());
        if !innermost.is_some_and(|at| at.ends_with(&self.place) || self.place.ends_with(at)) {
            write!(f, "\n  at {}", self.place)?;
        }
        for frame in &self.frames {
            write!(f, "\n  at {frame}")?;
        }
        if !self.requests.is_empty() {
            write!(f, "\n  last requests: {}", self.requests.join("; "))?;
        }
        Ok(())
    }
}
