//! Where answers go: to the terminal, or into the answer of the MCP server.
use crate::problem::{Kind, Problem, Result};
use crate::show;
use serde_json::Value;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The settings that hold for a whole call.
pub struct Context {
    pub json: bool,
    /// The most lines of one answer.
    pub most: usize,
    /// Which game is meant, by its name or its process.
    pub game: Option<String>,
    /// Where to look for games, and what to build.
    pub folder: PathBuf,
    /// When the call has to come to an end.
    pub until: Instant,
    /// The time that somebody has asked for. Without it a single answer gets less.
    pub timeout: Option<Duration>,
    /// Somebody has lost interest.
    pub cancelled: Arc<AtomicBool>,
    /// The answer as text, when it is not printed at once.
    collected: Option<String>,
    /// The pictures of this call.
    pub pictures: Vec<PathBuf>,
    /// Whoever read the answers has closed the other end, such as `head`.
    unread: bool,
}

/// Agents often stop a command after two minutes. It is better to say before that how far it is.
pub const PATIENCE: Duration = Duration::from_secs(100);
/// Enough for a look at a part of a state, and little enough to pay for.
pub const LINES: usize = 80;

impl Context {
    pub fn new(folder: PathBuf, timeout: Option<Duration>, patience: Duration) -> Self {
        Self {
            json: false,
            most: LINES,
            game: None,
            folder,
            until: Instant::now() + timeout.unwrap_or(patience),
            timeout,
            cancelled: Arc::default(),
            collected: None,
            pictures: Vec::new(),
            unread: false,
        }
    }

    /// The settings for a part of the same call, which has as long as the whole.
    pub fn part(&self, folder: PathBuf, timeout: Option<Duration>) -> Self {
        let mut part = Self::new(folder, timeout, self.left());
        part.cancelled = self.cancelled.clone();
        part.game.clone_from(&self.game);
        part
    }

    pub fn collect(&mut self) {
        self.collected = Some(String::new());
    }
    pub fn take(&mut self) -> String {
        self.collected.replace(String::new()).unwrap_or_default()
    }

    pub fn say(&mut self, text: &str) {
        match &mut self.collected {
            Some(all) => {
                all.push_str(text);
                all.push('\n');
            }
            None if self.unread => {}
            None => {
                let mut out = std::io::stdout().lock();
                // The rest of a script still has to run, and the exit code to tell how it went.
                self.unread = writeln!(out, "{text}").and_then(|()| out.flush()).is_err();
            }
        }
    }

    /// Lines of text, or the value for a program.
    pub fn answer(&mut self, text: Vec<String>, value: &Value, advice: &str) {
        if self.json {
            self.say(&value.to_string());
        } else if !text.is_empty() {
            let most = self.most;
            self.say(&show::cut(text, most, advice).join("\n"));
        }
    }

    pub fn left(&self) -> Duration {
        self.until.saturating_duration_since(Instant::now())
    }

    /// Whether to go on with work that takes long.
    pub fn go_on(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(Problem::new(Kind::Late, "cancelled"));
        }
        Ok(())
    }
}
