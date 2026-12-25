//! A line for heavy work on one computer.
//!
//! Ten builds with as many jobs each as there are processors finish later than ten that share them, and whatever is
//! short waits longest. Everybody who builds or tests through this crate takes part, from every folder and program:
//!
//! - All jobs together are about as many as there are processors. Cargo gets its jobs as tokens, and this process adds
//!   some while others leave room, and takes back what cargo does not need.
//! - A short job never waits. A few processors are kept for those that have just begun.
//! - Long jobs run two at a time, in the order in which they came. The next one also begins when those before it leave
//!   half of the processors free.
//! - What nobody waits for, such as a build ahead of its time, only gets what all of these leave.
//!
//! There is no process in the background. The state is a folder of locked files, and the system unlocks those of a
//! process that ends, in whatever way.
mod jobs;
mod places;
mod rest;
mod tokens;

use jobs::{BEAT, Ticket};
pub use jobs::{Job, Kind, State};
pub use places::Places;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokens::Tokens;

/// `off`, or the folder of another line.
pub const SETTING: &str = "AGENTENGINE_TURNS";
/// Set for whatever runs in a turn, so that nothing waits for itself.
const INSIDE: &str = "AGENTENGINE_TURN";
/// So often a job looks at its tokens. A build wants more of them from one moment to the next.
const LOOK: Duration = Duration::from_millis(20);
/// And so often one that nobody waits for looks at the processors of all others.
const GLANCE: Duration = Duration::from_millis(100);
/// A job is young for so long, and may use the places that are kept.
const YOUNG: Duration = Duration::from_secs(10);
/// So many tokens lie ready for a young job, and one for others.
const READY: usize = 2;
/// After so many looks at a token that nobody takes it goes back, and after as many it is tried again.
const PATIENCE: u32 = 10;
/// Processors that are free for so long are free for another long job.
const CALM: Duration = Duration::from_secs(2);

/// The line of this computer.
#[derive(Clone)]
pub struct Line {
    folder: PathBuf,
    all: usize,
    /// This process has its turn there already, so it never waits.
    has_turn: bool,
}

/// Whether this process runs in the turn of another one, which has its share already.
pub fn inside() -> bool {
    std::env::var_os(INSIDE).is_some()
}

impl Line {
    /// `None` when it is switched off, or when its folder cannot be used: that must not keep anybody from working.
    pub fn here() -> Option<Self> {
        let folder = match std::env::var_os(SETTING).filter(|value| !value.is_empty()) {
            Some(own) if own == "off" => return None,
            Some(own) => own.into(),
            None => usual()?,
        };
        let line = Self::at(&folder, std::thread::available_parallelism().map_or(4, usize::from)).ok()?;
        Some(Self { has_turn: inside(), ..line })
    }
    /// A line in this folder, for so many processors. A turn in the line of this computer is none in this one.
    pub fn at(folder: &Path, all: usize) -> io::Result<Self> {
        fs::create_dir_all(folder.join("jobs"))?;
        fs::create_dir_all(folder.join("places"))?;
        // Some disks in a network have no locks.
        let probe = places::open(&folder.join("probe"))?;
        probe.lock_shared()?;
        Ok(Self { folder: folder.to_owned(), all, has_turn: false })
    }
    pub fn folder(&self) -> &Path {
        &self.folder
    }
    /// How many processors there are to share.
    pub fn len(&self) -> usize {
        self.all
    }
    pub fn is_empty(&self) -> bool {
        self.all == 0
    }
    /// Who works and who waits, in the order in which they came.
    pub fn jobs(&self) -> Vec<Job> {
        jobs::all(&self.folder.join("jobs"))
    }
    /// For somebody who does several things at once by himself, and takes a place for each.
    pub fn places(&self) -> Places {
        Places::new(&self.folder.join("places"), self.all)
    }

    /// Begin at once.
    pub fn short(&self, what: &str) -> io::Result<Turn> {
        Turn::new(self, Ticket::new(&self.folder.join("jobs"), what, Kind::Short)?)
    }
    /// Begin at once, and only use what nobody else wants. No place is taken for it, so nobody has to wait until it
    /// gives one back, and a long job begins beside it.
    pub fn spare(&self, what: &str) -> io::Result<Turn> {
        Turn::new(self, Ticket::new(&self.folder.join("jobs"), what, Kind::Spare)?)
    }
    /// Begin when it is the turn of this one. Until then `wait` is called several times a second with those who
    /// came before, and can give up with `false`.
    pub fn long(&self, what: &str, mut wait: impl FnMut(&[Job]) -> bool) -> io::Result<Option<Turn>> {
        let mut ticket = Ticket::new(&self.folder.join("jobs"), what, Kind::Long)?;
        let (mut beat, mut waited) = (Instant::now(), false);
        // Since when half of the processors have nothing to do.
        let (mut places, mut calm) = (self.places(), Instant::now());
        while let Some(before) = ticket.before(calm.elapsed() > CALM).filter(|_| !self.has_turn) {
            if places.free() < self.all.div_ceil(2) {
                calm = Instant::now();
            }
            if !wait(&before) {
                return Ok(None);
            }
            if !waited || beat.elapsed() > BEAT {
                (beat, waited, ticket.job.state) = (Instant::now(), true, State::Waits);
                ticket.tell();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        ticket.job.state = State::Runs;
        Turn::new(self, ticket).map(Some)
    }
}

/// Not in the folder for temporary files, which is another one for some programs.
fn usual() -> Option<PathBuf> {
    let folder = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        std::env::home_dir()?.join("Library/Caches")
    } else if cfg!(windows) {
        folder("LOCALAPPDATA")?
    } else {
        folder("XDG_CACHE_HOME").or_else(|| Some(std::env::home_dir()?.join(".cache")))?
    };
    Some(base.join("agentengine-turns"))
}

/// The share of one job, until it is dropped. A thread changes it while the job runs.
pub struct Turn {
    /// For `CARGO_MAKEFLAGS`, if cargo gets its jobs one by one.
    flags: Option<String>,
    /// How many jobs it may have at the start.
    jobs: usize,
    kind: Kind,
    end: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Turn {
    fn new(line: &Line, ticket: Ticket) -> io::Result<Self> {
        let limit = std::env::var("CARGO_BUILD_JOBS").ok().and_then(|text| text.parse::<usize>().ok());
        let limit = limit.filter(|limit| *limit > 0).unwrap_or(line.all).min(line.all);
        let tokens = Tokens::new(ticket.path("jobs"));
        let (flags, kind) = (tokens.as_ref().map(Tokens::flags), ticket.job.kind);
        let mut share =
            Share { line: line.clone(), ticket, places: line.places(), tokens, limit, given: 0, more: 0, spare: 1 };
        // Without tokens it keeps what it has at the start, and the least is what it would get beside others.
        let jobs = match (&share.tokens, kind) {
            (Some(_), _) => limit,
            (None, Kind::Spare) => share.places.free().min(limit) / 2,
            (None, _) => share.places.take(limit, kind == Kind::Short, 0).max(line.all / 4),
        };
        if kind != Kind::Spare {
            share.begin();
        }
        let (end, ends) = channel();
        let thread = std::thread::Builder::new().name("turn".into()).spawn(move || share.tend(&ends))?;
        Ok(Self { flags, jobs: jobs.max(1), kind, end: Some(end), thread: Some(thread) })
    }

    /// Tell a program, such as cargo, how much it may do at once.
    pub fn equip(&self, command: &mut Command) {
        command.env(INSIDE, self.kind.name()).env("CARGO_BUILD_JOBS", self.jobs.to_string());
        if let Some(flags) = &self.flags {
            command.env("CARGO_MAKEFLAGS", flags);
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        drop(self.end.take());
        self.thread.take().map(JoinHandle::join);
    }
}

/// What the thread of a turn knows.
struct Share {
    line: Line,
    ticket: Ticket,
    places: Places,
    tokens: Option<Tokens>,
    /// The most jobs that it may have.
    limit: usize,
    /// So many tokens are in the pipe or used.
    given: usize,
    /// Places of others who sleep.
    more: usize,
    /// How many share what is left, for one that nobody waits for.
    spare: usize,
}

impl Share {
    fn is_young(&self) -> bool {
        self.ticket.job.kind == Kind::Short && self.ticket.job.since.elapsed().is_ok_and(|age| age < YOUNG)
    }
    /// One place is for the first job, which cargo runs without a token.
    fn begin(&mut self) {
        let wanted = if self.tokens.is_some() { READY + 1 } else { 0 };
        self.places.take(wanted.min(self.limit), self.is_young(), 0);
        self.put(self.places.held().saturating_sub(1));
    }
    fn put(&mut self, count: usize) {
        if let Some(tokens) = &self.tokens {
            tokens.put(count);
            self.given += count;
        }
    }

    /// As many tokens as there are processors that nobody has now. What it holds is not locked, so others never find
    /// less than they would without it.
    fn tend_spare(&mut self) {
        let free = self.places.free() / self.spare.max(1);
        let Some(tokens) = &self.tokens else { return };
        let (idle, most) = (tokens.take(), free.min(self.limit).saturating_sub(1));
        self.given -= idle;
        self.put(most.saturating_sub(self.given));
    }

    fn tend(mut self, ends: &std::sync::mpsc::Receiver<()>) {
        let is_spare = self.ticket.job.kind == Kind::Spare;
        let look = if is_spare { GLANCE } else { LOOK };
        let (mut idle_for, mut pause) = (0, 0);
        let (mut beat, mut second, mut told) = (Instant::now(), Instant::now(), usize::MAX);
        let mut rest = rest::Rest::new();
        while ends.recv_timeout(look) == Err(RecvTimeoutError::Timeout) {
            if second.elapsed() > Duration::from_secs(1) {
                second = Instant::now();
                let sleeps = |job: &Job| job.state == State::Rests && job.process != self.ticket.job.process;
                let jobs = self.line.jobs();
                self.more = jobs.iter().filter(|job| sleeps(job)).map(|job| job.places).sum();
                self.spare = jobs.iter().filter(|job| job.kind == Kind::Spare).count();
                let state = if !is_spare && rest.is_long() { State::Rests } else { State::Runs };
                if told != self.places.held() || state != self.ticket.job.state || beat.elapsed() > BEAT {
                    (beat, told) = (Instant::now(), self.places.held());
                    (self.ticket.job.places, self.ticket.job.state) = (told, state);
                    self.ticket.tell();
                }
            }
            if is_spare {
                self.tend_spare();
                continue;
            }
            let Some(tokens) = &self.tokens else { continue };
            let idle = tokens.take();
            // The place of its first job, unless none was free.
            let own = self.places.held() - self.given;
            if self.ticket.job.state == State::Rests {
                self.given -= idle;
                self.places.give(idle + own);
                continue;
            }
            let ready = if self.is_young() { READY } else { 1 };
            if idle == 0 {
                (idle_for, pause) = (0, u32::saturating_sub(pause, 1));
                // All are used, so it could want more. Twice as many each time, or two who begin would take all.
                if pause == 0 {
                    let wanted = self.given.max(1).min((self.limit - 1).saturating_sub(self.given));
                    let got = self.places.take(wanted + 1 - own, self.is_young(), self.more);
                    self.put((got + own).saturating_sub(1));
                }
                continue;
            }
            idle_for += 1;
            let mut back = idle.saturating_sub(ready);
            if ready == 1 && idle_for > PATIENCE {
                (back, pause) = (idle, PATIENCE);
            }
            tokens.put(idle - back);
            self.given -= back;
            self.places.give(back);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn one_that_nobody_waits_for_gets_what_others_leave() {
        let folder = std::env::temp_dir().join(format!("agentengine-turns-spare-{}", std::process::id()));
        let line = Line::at(&folder, 6).unwrap();
        let ticket = Ticket::new(&folder.join("jobs"), "ahead", Kind::Spare).unwrap();
        let tokens = Tokens::new(ticket.path("jobs"));
        let mut share =
            Share { line: line.clone(), ticket, places: line.places(), tokens, limit: 6, given: 0, more: 0, spare: 1 };
        let mut given = || {
            share.tend_spare();
            share.given
        };
        // One processor is for its first job. All of them are still free for others.
        assert_eq!(given(), 5);
        let mut others = line.places();
        assert_eq!(others.take(4, true, 0), 4);
        assert_eq!(given(), 1);
        assert_eq!((others.take(9, true, 0), given()), (2, 0));
        others.give(6);
        assert_eq!(given(), 5);
        // What its jobs use now goes away when they give it back.
        let cargo = |share: &Share| share.tokens.as_ref().map_or(0, Tokens::take);
        assert_eq!(cargo(&share), 5);
        others.take(6, true, 0);
        share.tend_spare();
        assert_eq!(share.given, 5);
        share.tokens.as_ref().unwrap().put(5);
        share.tend_spare();
        assert_eq!((share.given, cargo(&share)), (0, 0));
        drop(share);
        fs::remove_dir_all(folder).unwrap();
    }
}
