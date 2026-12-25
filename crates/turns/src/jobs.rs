//! Who works or waits. Each has a file that it keeps locked, whose name begins with the time when it came, and a text
//! beside it. So nobody has to clean up after a process that was killed.
use crate::places::open;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// So many long jobs run at the same time. While one links or runs a single test, the other has the processors.
const LONG: usize = 2;
/// And so many when those before leave half of the processors free.
const MOST: usize = 4;
/// Every job says so often that it is awake.
pub const BEAT: Duration = Duration::from_secs(5);
/// One that has said nothing for so long is stopped, and its places are for the others.
const ASLEEP: Duration = Duration::from_secs(40);

/// What right a job has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Somebody waits for it now, so it waits for nobody.
    Short,
    /// It takes minutes, and waits until it is its turn.
    Long,
    /// Nobody waits for it. It gets what all others leave, and nobody notices it.
    Spare,
}

impl Kind {
    const ALL: [(Self, &str); 3] = [(Self::Short, "short"), (Self::Long, "long"), (Self::Spare, "spare")];

    pub fn name(self) -> &'static str {
        Self::ALL.into_iter().find(|(kind, _)| *kind == self).map_or("", |(_, name)| name)
    }
    pub(crate) fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|(_, own)| *own == name).map(|(kind, _)| kind)
    }
}

/// What a job does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Waits,
    Runs,
    /// Nothing of it has used a processor for a while: it is stuck, or waits for something else.
    Rests,
}

/// Somebody in the line.
#[derive(Clone, Debug)]
pub struct Job {
    pub process: u32,
    pub what: String,
    pub folder: PathBuf,
    pub kind: Kind,
    pub state: State,
    pub since: SystemTime,
    /// How many processors are kept for it. A spare job has none of its own.
    pub places: usize,
    pub(crate) name: String,
}

impl Job {
    /// Whether others have to respect it.
    fn counts(&self) -> bool {
        self.state != State::Rests
    }
}

/// `cargo test --workspace in engine (process 812, since 3 min)`
impl std::fmt::Display for Job {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let folder = self.folder.file_name().unwrap_or_default().to_string_lossy();
        let seconds = self.since.elapsed().unwrap_or_default().as_secs();
        let since = if seconds < 120 { format!("{seconds} s") } else { format!("{} min", seconds / 60) };
        write!(f, "`{}` in {folder} (process {}, since {since})", self.what, self.process)
    }
}

/// The place of this process in the line, until it is dropped.
pub struct Ticket {
    /// Only for its lock.
    _file: File,
    folder: PathBuf,
    pub job: Job,
}

impl Ticket {
    pub fn new(folder: &Path, what: &str, kind: Kind) -> std::io::Result<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let (since, process) = (SystemTime::now(), std::process::id());
        let stamp = since.duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let name = format!("{stamp:020}-{process}-{}", COUNT.fetch_add(1, Ordering::Relaxed));
        let here = std::env::current_dir().unwrap_or_default();
        let what = what.replace('\n', " ");
        let job = Job { process, what, folder: here, kind, state: State::Runs, since, places: 0, name: name.clone() };
        // It is locked before it has its name, or others would take it for one that was left behind.
        let hidden = folder.join(format!(".{name}"));
        let file = open(&hidden)?;
        file.lock()?;
        let ticket = Self { _file: file, folder: folder.to_owned(), job };
        ticket.tell();
        fs::rename(hidden, folder.join(name))?;
        Ok(ticket)
    }
    pub fn path(&self, ending: &str) -> PathBuf {
        self.folder.join(format!("{}.{ending}", self.job.name))
    }
    /// Say what it does, and that it is awake.
    pub fn tell(&self) {
        let Job { process, what, folder, kind, state, places, .. } = &self.job;
        let kind = kind.name();
        let text = format!("{process}\n{kind}\n{state:?}\n{places}\n{}\n{what}\n", folder.display());
        let _ = fs::write(self.path("txt"), text);
    }
    /// The long jobs that came before this one and still count, if they are so many that it has to wait.
    pub fn before(&self, is_calm: bool) -> Option<Vec<Job>> {
        let earlier = |job: &Job| job.kind == Kind::Long && job.counts() && job.name < self.job.name;
        let all: Vec<Job> = all(&self.folder).into_iter().filter(earlier).collect();
        let next = is_calm && all.iter().all(|job| job.state == State::Runs);
        (all.len() >= if next { MOST } else { LONG }).then_some(all)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        forget(&self.folder, &self.job.name);
    }
}

fn forget(folder: &Path, name: &str) {
    for ending in ["", ".txt", ".jobs"] {
        let _ = fs::remove_file(folder.join(format!("{name}{ending}")));
    }
}

/// Whether nobody holds this file any more.
fn is_left(path: &Path) -> bool {
    // Shared, so that two who look at once do not take each other for the owner.
    File::options().read(true).open(path).is_ok_and(|file| file.try_lock_shared().is_ok())
}

/// All who work or wait, in the order in which they came. What the dead have left is removed.
pub fn all(folder: &Path) -> Vec<Job> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let (path, age) = (entry.path(), |path: &Path| path.metadata().ok()?.modified().ok()?.elapsed().ok());
        if name.contains('.') {
            // Somebody was killed before it was there at all, or between two files.
            let owner = name.trim_start_matches('.').split('.').next().unwrap_or_default();
            let old = age(&path).is_some_and(|age| age > Duration::from_secs(3600));
            if old && !folder.join(owner).exists() {
                let _ = fs::remove_file(path);
            }
            continue;
        }
        if is_left(&path) {
            forget(folder, &name);
            continue;
        }
        let file = folder.join(format!("{name}.txt"));
        let asleep = age(&file).is_some_and(|age| age > ASLEEP);
        let text = fs::read_to_string(file).unwrap_or_default();
        found.extend(read(&name, &text).map(|job| Job { state: if asleep { State::Rests } else { job.state }, ..job }));
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn read(name: &str, text: &str) -> Option<Job> {
    let nanos = name.split('-').next()?.parse::<u64>().ok()?;
    let mut lines = text.lines();
    Some(Job {
        process: lines.next()?.parse().ok()?,
        kind: Kind::of(lines.next()?)?,
        state: match lines.next()? {
            "Waits" => State::Waits,
            "Rests" => State::Rests,
            _ => State::Runs,
        },
        places: lines.next()?.parse().ok()?,
        folder: lines.next()?.into(),
        what: lines.next()?.into(),
        since: UNIX_EPOCH + Duration::from_nanos(nanos),
        name: name.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_waits_for_one_that_rests_or_is_gone() {
        let folder = std::env::temp_dir().join(format!("agentengine-turns-rests-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let _ahead = Ticket::new(&folder, "nobody waits for this one", Kind::Spare).unwrap();
        let ticket = |what: &str| Ticket::new(&folder, what, Kind::Long).unwrap();
        let (_first, mut second, last) = (ticket("a"), ticket("b\nc"), ticket("d"));
        assert_eq!(last.before(false).unwrap()[1].what, "b c");
        // It would begin beside them while nobody uses the processors.
        assert!(last.before(true).is_none());
        second.job.state = State::Rests;
        second.tell();
        assert!(last.before(false).is_none());
        second.job.state = State::Runs;
        second.tell();
        assert!(last.before(false).is_some());
        // One that is stopped says nothing any more.
        let file = File::options().append(true).open(second.path("txt")).unwrap();
        file.set_modified(SystemTime::now() - 2 * ASLEEP).unwrap();
        assert!(last.before(false).is_none());
        // What a killed process leaves has no lock, and goes away.
        fs::write(folder.join("00000000000000000001-1-0"), "").unwrap();
        assert_eq!(all(&folder).len(), 4);
        assert!(!folder.join("00000000000000000001-1-0").exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
