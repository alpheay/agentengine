//! Files that are read again when they change.
use crate::library::walk;
use agentengine_core::{Fault, Reload};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

struct Watched {
    file: PathBuf,
    changed: Option<SystemTime>,
    table: Option<&'static dyn Reload>,
}

/// The tuning tables, `input.toml`, the scenes, the effects, the music and the graphs of animations. Looking costs a few
/// microseconds for each file, so it needs no thread, and a change is there before the next tick that somebody asks for.
pub struct Files {
    watched: Vec<Watched>,
    looked: Instant,
    /// The end of the last look or tick.
    seen: Instant,
    bindings: bool,
    /// The folder with the scene files, and all of them with their time and length.
    assets: Option<PathBuf>,
    /// Those of the game's own kinds of files, see `Types::files`.
    folders: Vec<(&'static str, &'static str)>,
    scenes: Vec<Stamp>,
    texts: Vec<Stamp>,
    /// Whoever takes them over sets these back.
    pub scenes_changed: bool,
    pub texts_changed: bool,
    /// How long nothing has to happen until every step looks again: longer than between two ticks that are
    /// computed one after the other.
    pub pause: Duration,
    /// Runs before the files are read, see [`run_in`](crate::run_in).
    pub prepare: fn(),
}

type Stamp = (PathBuf, Option<SystemTime>, u64);

const OFTEN: Duration = Duration::from_millis(100);

fn changed(file: &Path) -> Option<SystemTime> {
    std::fs::metadata(file).and_then(|data| data.modified()).ok()
}

/// Folders, each with the ending of the files in it that count.
type Folders = [(&'static str, &'static str)];

fn stamps(assets: &Path, folders: &Folders) -> Vec<Stamp> {
    let mut found = Vec::new();
    for (folder, ending) in folders {
        let mut visit = |path: &Path, data: &std::fs::Metadata| {
            found.push((path.into(), data.modified().ok(), data.len()));
        };
        walk(&assets.join(folder), 8, ending, &mut visit);
    }
    found.sort();
    found
}
/// The scene files as `agentengine_scene` finds them.
fn scenes(assets: &Path) -> Vec<Stamp> {
    let mut found = stamps(assets, &[("scenes", "toml"), ("prefabs", "toml")]);
    if let Ok(data) = std::fs::metadata(assets.join("values.toml")) {
        found.push((assets.join("values.toml"), data.modified().ok(), data.len()));
    }
    found
}
fn texts(assets: &Path, own: &Folders) -> Vec<Stamp> {
    use crate::{effects, figures, ground, materials, sound};
    let all = [effects::FOLDER, figures::FOLDER, sound::MUSIC, ground::FOLDER, materials::FOLDER];
    stamps(assets, &[&all.map(|folder| (folder, "toml")), own].concat())
}

/// Take over the tables alone, and say whether there was one. [`Files::read`] tells of their mistakes.
pub fn read_tables(root: &Path, tables: &[&'static dyn Reload]) -> bool {
    let read = |table: &&dyn Reload| {
        let text = std::fs::read_to_string(root.join(table.path()));
        text.is_ok_and(|text| table.replace(&text).is_ok())
    };
    cfg!(not(feature = "packaged")) && tables.iter().filter(|table| read(table)).count() > 0
}

impl Files {
    pub fn new(root: &Path, tables: &[&'static dyn Reload]) -> Self {
        let watch = cfg!(not(feature = "packaged"));
        let tables = tables.iter().map(|table| (root.join(table.path()), Some(*table)));
        let all = tables.chain([(root.join("input.toml"), None)]).filter(|_| watch);
        let watched = all.map(|(file, table)| Watched { changed: None, file, table }).collect();
        // The first look reads everything: a file can be newer than the program.
        let now = Instant::now();
        let assets = watch.then(|| root.join("assets"));
        Self {
            watched,
            looked: now.checked_sub(OFTEN).unwrap_or(now),
            seen: now,
            bindings: true,
            scenes: assets.as_deref().map(scenes).unwrap_or_default(),
            texts: assets.as_deref().map(|assets| texts(assets, &[])).unwrap_or_default(),
            folders: Vec::new(),
            assets,
            scenes_changed: false,
            texts_changed: false,
            pause: Duration::from_millis(4),
            prepare: || (),
        }
    }
    /// For somebody who must not see changes.
    pub fn none() -> Self {
        let now = Instant::now();
        Self {
            watched: Vec::new(),
            looked: now,
            seen: now,
            bindings: false,
            assets: None,
            folders: Vec::new(),
            scenes: Vec::new(),
            texts: Vec::new(),
            scenes_changed: false,
            texts_changed: false,
            pause: OFTEN,
            prepare: || (),
        }
    }

    /// Watch the files of these folders below `assets` too, with their endings. Somebody has just read them.
    pub fn watch(&mut self, folders: Vec<(&'static str, &'static str)>) {
        self.folders = folders;
        self.texts = self.assets.as_deref().map(|assets| texts(assets, &self.folders)).unwrap_or_default();
    }

    /// Take over what has changed. A file with a mistake is told, and the old values stay.
    pub fn look(&mut self) -> Vec<Fault> {
        let now = Instant::now();
        let paused = now.duration_since(self.seen) > self.pause;
        self.seen = now;
        if !paused && now.duration_since(self.looked) < OFTEN {
            return Vec::new();
        }
        let faults = self.read(false);
        // With a thousand files that takes longer than a tick, and is no pause.
        (self.seen, self.looked) = (Instant::now(), Instant::now());
        faults
    }

    /// Read all or only the changed files.
    pub fn read(&mut self, all: bool) -> Vec<Fault> {
        (self.prepare)();
        let mut faults = Vec::new();
        if let Some(assets) = &self.assets {
            let now = scenes(assets);
            if now != self.scenes {
                (self.scenes, self.scenes_changed) = (now, true);
            }
            let now = texts(assets, &self.folders);
            if now != self.texts {
                (self.texts, self.texts_changed) = (now, true);
            }
        }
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
