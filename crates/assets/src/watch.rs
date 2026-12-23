//! Cooking and reloading changed files while the game runs.
use crate::assets::Assets;
use crate::cook::{Root, cook};
use agentengine_core::{Fault, Reload, Result};
use notify::{EventKind, RecursiveMode, Watcher as _};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

/// News about one asset or table in use, or about the source files.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// The asset or the table's file, or empty for what [`cook()`] found.
    pub path: String,
    /// Why the new version is not used. The old one stays. If there are none, a
    /// new version is in place or an earlier problem is gone.
    pub faults: Vec<Fault>,
}

/// Watches source folders until it is dropped.
pub struct Watcher {
    _notify: notify::RecommendedWatcher,
    changes: Receiver<Change>,
}

/// Editors write a file in several steps. Wait until it is quiet.
const QUIET: Duration = Duration::from_millis(40);

impl Watcher {
    /// After every change, cook `roots` into `out` and refresh `assets`, which
    /// were opened from `out`. The files of `tables` are below `repository`.
    pub fn start(
        assets: Assets,
        roots: Vec<Root>,
        out: PathBuf,
        repository: &Path,
        tables: Vec<&'static dyn Reload>,
    ) -> Result<Self> {
        let problem = |e: notify::Error| Fault::new(format!("cannot watch the source folders: {e}"));
        let (touched, events) = channel();
        let mut notify = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            // Reading a file is an event too on some systems.
            if !event.is_ok_and(|e| matches!(e.kind, EventKind::Access(_))) {
                let _ = touched.send(());
            }
        })
        .map_err(problem)?;
        for root in &roots {
            notify.watch(&root.folder, RecursiveMode::Recursive).map_err(problem)?;
        }
        let tables: Vec<Tuning> = tables.into_iter().map(|table| Tuning::new(table, repository)).collect();
        // Folders and not files, because many editors replace a file.
        let folders: BTreeSet<&Path> = tables.iter().filter_map(|table| table.file.parent()).collect();
        for folder in folders {
            notify.watch(folder, RecursiveMode::NonRecursive).map_err(problem)?;
        }
        let (sender, changes) = channel();
        let mut studio = Studio { assets, roots, out, tables, faults: Vec::new() };
        std::thread::Builder::new()
            .name("asset watcher".into())
            .spawn(move || follow(&events, &sender, || studio.update()))?;
        Ok(Self { _notify: notify, changes })
    }

    /// What happened since the last call. Call it once per frame.
    pub fn poll(&self) -> Vec<Change> {
        self.changes.try_iter().collect()
    }
}

/// Ends when the watcher or the receiver is gone.
fn follow(events: &Receiver<()>, sender: &Sender<Change>, mut update: impl FnMut() -> Vec<Change>) {
    while events.recv().is_ok() {
        loop {
            match events.recv_timeout(QUIET) {
                Ok(()) => {}
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        if update().into_iter().any(|change| sender.send(change).is_err()) {
            return;
        }
    }
}

struct Studio {
    assets: Assets,
    roots: Vec<Root>,
    out: PathBuf,
    tables: Vec<Tuning>,
    /// What the last cook found.
    faults: Vec<Fault>,
}

impl Studio {
    /// Bring everything up to date. Each problem is news only once.
    fn update(&mut self) -> Vec<Change> {
        let mut changes: Vec<Change> = self.tables.iter_mut().filter_map(Tuning::update).collect();
        let refreshed = cook(&self.roots, &self.out).and_then(|report| Ok((report.faults, self.assets.refresh()?)));
        let (faults, reloaded) = refreshed.unwrap_or_else(|fault| (vec![fault], Vec::new()));
        if faults != self.faults {
            self.faults.clone_from(&faults);
            changes.push(Change { path: String::new(), faults });
        }
        changes.extend(reloaded);
        changes
    }
}

/// A table and its file.
struct Tuning {
    table: &'static dyn Reload,
    file: PathBuf,
    /// The text in use, or nothing if it could not be read at the start.
    text: Option<String>,
    faults: Vec<Fault>,
}

impl Tuning {
    fn new(table: &'static dyn Reload, repository: &Path) -> Self {
        let file = repository.join(table.path());
        let text = std::fs::read_to_string(&file).ok();
        Self { table, file, text, faults: Vec::new() }
    }

    fn update(&mut self) -> Option<Change> {
        let read = std::fs::read_to_string(&self.file);
        let read = read.map_err(|e| vec![Fault::from(e).at(self.table.path(), 0).fix("restore the file")]);
        let result = match read {
            Ok(text) if self.text.as_ref() == Some(&text) => {
                if self.faults.is_empty() {
                    return None;
                }
                Ok(())
            }
            Ok(text) => self.table.replace(&text).map(|()| self.text = Some(text)),
            Err(faults) => Err(faults),
        };
        let faults = result.err().unwrap_or_default();
        if !faults.is_empty() && faults == self.faults {
            return None;
        }
        self.faults.clone_from(&faults);
        Some(Change { path: self.table.path().to_owned(), faults })
    }
}
