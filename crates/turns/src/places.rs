//! One locked file for each processor. The system gives the lock back when its process ends, in whatever way.
use crate::rest::seconds as seconds_of;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// So often it looks how many processors a program uses.
const FOLLOW: Duration = Duration::from_secs(1);

pub struct Places {
    folder: PathBuf,
    /// Open files, by their number.
    files: Vec<File>,
    held: Vec<usize>,
    /// How many there are.
    all: usize,
    /// The first ones are kept for work that has just begun.
    kept: usize,
}

impl Places {
    pub fn new(folder: &Path, all: usize) -> Self {
        Self { folder: folder.to_owned(), files: Vec::new(), held: Vec::new(), all, kept: kept(all) }
    }
    pub fn held(&self) -> usize {
        self.held.len()
    }
    /// Take what is free, up to so many. `more` is the number of those whose owner sleeps.
    pub fn take(&mut self, most: usize, young: bool, more: usize) -> usize {
        let before = self.held.len();
        let first = if young { 0..self.kept } else { 0..0 };
        for place in (self.kept..self.all + more).chain(first) {
            if self.held.len() - before == most {
                break;
            }
            if !self.held.contains(&place) && self.file(place).is_some_and(|file| file.try_lock().is_ok()) {
                self.held.push(place);
            }
        }
        self.held.len() - before
    }
    /// How many nobody has now.
    pub fn free(&mut self) -> usize {
        // Shared, so that nobody who looks at the same time takes this for an owner.
        let is_free = |file: &File| file.try_lock_shared().is_ok_and(|()| file.unlock().is_ok());
        (0..self.all).filter(|place| !self.held.contains(place) && self.file(*place).is_some_and(is_free)).count()
    }
    pub fn give(&mut self, count: usize) {
        for _ in 0..count.min(self.held.len()) {
            // First those that others need most.
            let at = self.held.iter().position(|place| *place < self.kept || *place >= self.all);
            let place = self.held.swap_remove(at.unwrap_or(self.held.len() - 1));
            let _ = self.files[place].unlock();
        }
    }
    /// Keep as many as the threads of a program use, until `end` says something: most of its tests may be done while
    /// one goes on for minutes. It gets back up to what it has now, if that is free. What it starts itself, such as
    /// another cargo, has places of its own.
    pub fn follow(mut self, process: u32, end: &Receiver<()>) {
        let (most, mut before, mut looked) = (self.held(), f64::MAX, Instant::now());
        let mut seconds = 0.;
        while end.recv_timeout(FOLLOW) == Err(RecvTimeoutError::Timeout) {
            let Some(now) = seconds_of(process) else { continue };
            let used = (now - std::mem::replace(&mut seconds, now)) / looked.elapsed().as_secs_f64();
            looked = Instant::now();
            // The larger one of two looks, so that a short breath costs nothing. One place is for who waits.
            let wanted = (before.max(used).ceil() as usize).saturating_sub(1).min(most);
            before = used;
            self.give(self.held().saturating_sub(wanted));
            self.take(wanted.saturating_sub(self.held()), false, 0);
        }
    }
    fn file(&mut self, place: usize) -> Option<&File> {
        while self.files.len() <= place {
            self.files.push(open(&self.folder.join(self.files.len().to_string())).ok()?);
        }
        self.files.get(place)
    }
}

/// So many are free for a short build, however much long work there is.
pub fn kept(all: usize) -> usize {
    all / 6
}

/// Windows locks only a file that is open for reading as well.
pub fn open(path: &Path) -> std::io::Result<File> {
    File::options().read(true).append(true).create(true).open(path)
}
