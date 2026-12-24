//! Files that are read again when they change.
use agentengine_core::{Fault, Reload};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

struct Watched {
    file: PathBuf,
    changed: Option<SystemTime>,
    table: Option<&'static dyn Reload>,
}

/// The tuning tables and `input.toml`. Looking costs a few microseconds for each file, so it needs no thread,
/// and a change is there before the next tick that somebody asks for.
pub struct Files {
    watched: Vec<Watched>,
    looked: Instant,
    /// The end of the last look or tick.
    seen: Instant,
    bindings: bool,
}

const OFTEN: Duration = Duration::from_millis(100);
/// Longer than between two ticks that are computed one after the other.
const PAUSE: Duration = Duration::from_millis(4);

fn changed(file: &Path) -> Option<SystemTime> {
    std::fs::metadata(file).and_then(|data| data.modified()).ok()
}

impl Files {
    pub fn new(root: &Path, tables: &[&'static dyn Reload]) -> Self {
        let watch = cfg!(not(feature = "packaged"));
        let tables = tables.iter().map(|table| (root.join(table.path()), Some(*table)));
        let all = tables.chain([(root.join("input.toml"), None)]).filter(|_| watch);
        let watched = all.map(|(file, table)| Watched { changed: None, file, table }).collect();
        // The first look reads everything: a file can be newer than the program.
        let now = Instant::now();
        Self { watched, looked: now.checked_sub(OFTEN).unwrap_or(now), seen: now, bindings: true }
    }

    /// Take over what has changed. A file with a mistake is told, and the old values stay.
    pub fn look(&mut self) -> Vec<Fault> {
        let now = Instant::now();
        let paused = now.duration_since(self.seen) > PAUSE;
        self.seen = now;
        if !paused && now.duration_since(self.looked) < OFTEN {
            return Vec::new();
        }
        self.looked = now;
        self.read(false)
    }

    /// Read all or only the changed files.
    pub fn read(&mut self, all: bool) -> Vec<Fault> {
        let mut faults = Vec::new();
        for one in &mut self.watched {
            let now = changed(&one.file);
            if now.is_none() || !all && now == one.changed {
                continue;
            }
            one.changed = now;
            match one.table {
                None => self.bindings = true,
                Some(table) => match std::fs::read_to_string(&one.file) {
                    Ok(text) => faults.extend(table.replace(&text).err().unwrap_or_default()),
                    Err(e) => faults.push(Fault::from(e).at(one.file.display().to_string(), 0)),
                },
            }
        }
        faults
    }

    pub fn take_changed_bindings(&mut self) -> bool {
        std::mem::take(&mut self.bindings)
    }
}
