//! Hands requests from the connections to a thread of the game and the answers
//! back, without ever letting the game wait.
use agentengine_core::{Fault, Result, Tick};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::time::Duration;

/// How many paths one request may have, and how long each may be.
const PATHS: usize = 256;
const PATH_STEPS: usize = 64;
const PATH_BYTES: usize = 4096;

pub fn short(path: &str) -> Result<()> {
    if path.len() > PATH_BYTES || path.split('/').count() > PATH_STEPS {
        return Err(Fault::new(format!("a path has at most {PATH_STEPS} steps and {PATH_BYTES} bytes")));
    }
    Ok(())
}

/// The end of the connections.
pub struct Outbox {
    requests: Sender<Request>,
    waiting: Arc<AtomicUsize>,
}

/// The end of the game.
pub struct Inbox {
    requests: Receiver<Request>,
    waiting: Arc<AtomicUsize>,
}

pub struct Request {
    pub verb: String,
    args: Value,
    reply: SyncSender<Reply>,
    abandoned: Arc<AtomicBool>,
}

pub enum Reply {
    Here(Tick, Result<Value>),
    /// This side does not know the verb.
    Unknown,
    /// There is no such side.
    Absent,
    /// The side went away with the request.
    Never,
    /// Not in this time.
    Later,
}

/// A request on its way. Dropping it takes the request back.
pub struct Waiting {
    reply: Receiver<Reply>,
    abandoned: Arc<AtomicBool>,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.abandoned.store(true, Ordering::Release);
    }
}

impl Waiting {
    pub fn reply(&self, patience: Duration) -> Reply {
        self.reply.recv_timeout(patience).unwrap_or_else(|e| match e {
            RecvTimeoutError::Timeout => Reply::Later,
            RecvTimeoutError::Disconnected => Reply::Never,
        })
    }
}

impl Outbox {
    /// `None` when the game has dropped this port.
    pub fn send(&self, verb: &str, args: Value) -> Option<Waiting> {
        let (sender, reply) = sync_channel(1);
        let abandoned = Arc::new(AtomicBool::new(false));
        let request = Request { verb: verb.to_owned(), args, reply: sender, abandoned: abandoned.clone() };
        // Counted first, so the count is never too small.
        self.waiting.fetch_add(1, Ordering::Release);
        self.requests.send(request).ok()?;
        Some(Waiting { reply, abandoned })
    }

    /// End a [`Inbox::wait`] without a request. For a game with one thread, which waits here
    /// while something for its other port arrives.
    pub fn nudge(&self) {
        drop(self.send("", Value::Null));
    }
}

impl Inbox {
    pub fn new() -> (Outbox, Self) {
        let (sender, requests) = channel();
        let waiting = Arc::new(AtomicUsize::new(0));
        (Outbox { requests: sender, waiting: waiting.clone() }, Self { requests, waiting })
    }

    /// One atomic load.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many requests wait now. Answer no more than this many in one go, or
    /// clients that never stop asking stop the game.
    #[inline]
    pub fn len(&self) -> usize {
        self.waiting.load(Ordering::Acquire)
    }

    /// The next request that somebody still waits for.
    pub fn take(&self) -> Option<Request> {
        while !self.is_empty() {
            if let Some(request) = self.counted(self.requests.try_recv().ok()?) {
                return Some(request);
            }
        }
        None
    }

    /// The same, but wait for one.
    pub fn wait(&self, patience: Duration) -> Option<Request> {
        self.counted(self.requests.recv_timeout(patience).ok()?)
    }

    fn counted(&self, request: Request) -> Option<Request> {
        self.waiting.fetch_sub(1, Ordering::AcqRel);
        (!request.is_abandoned()).then_some(request)
    }
}

impl Request {
    pub fn is_abandoned(&self) -> bool {
        self.abandoned.load(Ordering::Acquire)
    }

    pub fn answer(self, tick: Tick, result: Result<Value>) {
        // There is room for the one answer. Whether anybody still waits does not matter.
        let _ = self.reply.try_send(Reply::Here(tick, result));
    }

    pub fn unknown(self) {
        let _ = self.reply.try_send(Reply::Unknown);
    }

    pub fn args(&self) -> &Value {
        &self.args
    }

    pub fn text(&self, key: &str) -> Result<&str> {
        self.args[key].as_str().ok_or_else(|| self.needs(key, "a text"))
    }

    pub fn whole(&self, key: &str) -> Result<u64> {
        self.args[key].as_u64().ok_or_else(|| self.needs(key, "a whole number"))
    }

    pub fn number(&self, key: &str) -> Result<f64> {
        self.args[key].as_f64().ok_or_else(|| self.needs(key, "a number"))
    }

    pub fn texts(&self, key: &str) -> Result<Vec<String>> {
        let items = self.args[key].as_array();
        let texts = items.and_then(|items| items.iter().map(|item| Some(item.as_str()?.to_owned())).collect());
        texts.ok_or_else(|| self.needs(key, "a list of texts"))
    }

    /// Paths into the state. Looking one up takes longer than in proportion to
    /// its length, and the simulation waits for it.
    pub fn paths(&self, key: &str) -> Result<Vec<String>> {
        let paths = self.texts(key)?;
        if paths.len() > PATHS {
            return Err(Fault::new(format!("{} paths at once, at most {PATHS} are allowed", paths.len())));
        }
        paths.iter().try_for_each(|path| short(path)).map(|()| paths)
    }

    pub fn path(&self, key: &str) -> Result<&str> {
        let path = self.text(key)?;
        short(path).map(|()| path)
    }

    /// A file to write. The game has another working folder than its client.
    pub fn file(&self, key: &str) -> Result<PathBuf> {
        let path = PathBuf::from(self.text(key)?);
        if !path.is_absolute() {
            return Err(Fault::new(format!("`{}` is not a full path", path.display())));
        }
        match path.parent() {
            Some(folder) if folder.is_dir() => Ok(path),
            _ => Err(Fault::new(format!("there is no folder for `{}`", path.display()))),
        }
    }

    fn needs(&self, key: &str, what: &str) -> Fault {
        let found = &self.args[key];
        Fault::new(format!("`{}` needs {what} as `{key}`, found {found}", self.verb))
    }
}
