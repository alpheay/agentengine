//! Finding source files and remembering their hashes.
use agentengine_core::{Fault, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub(crate) struct Source {
    /// Path below its root, with forward slashes.
    pub name: String,
    pub path: PathBuf,
    size: u64,
    /// Nanoseconds since 1970.
    modified: u64,
}

impl Source {
    pub fn read(&self) -> Result<Vec<u8>> {
        std::fs::read(&self.path).map_err(|e| Fault::from(e).at(self.path.display().to_string(), 0))
    }
}

/// Every file below `folder`, sorted by name. Hidden files are left out.
pub(crate) fn scan(folder: &Path) -> Result<Vec<Source>> {
    let mut found = Vec::new();
    walk(folder, "", &mut found).map_err(|e| Fault::from(e).at(folder.display().to_string(), 0))?;
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

fn walk(folder: &Path, prefix: &str, found: &mut Vec<Source>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|n| std::io::Error::other(format!("file name {n:?} is not UTF-8")))?;
        if name.starts_with('.') {
            continue;
        }
        let name = format!("{prefix}{name}");
        // Follows links, unlike the entry's own metadata.
        let meta = std::fs::metadata(entry.path())?;
        if meta.is_dir() {
            walk(&entry.path(), &format!("{name}/"), found)?;
        } else {
            found.push(Source { name, path: entry.path(), size: meta.len(), modified: nanoseconds(meta.modified()?) });
        }
    }
    Ok(())
}

pub(crate) fn nanoseconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64)
}

/// The hash of a file and what the file looked like at that moment.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Stamp {
    size: u64,
    modified: u64,
    hashed: u64,
    pub hash: String,
}

impl Stamp {
    /// Trust a stamp only if the file was already old when it was hashed: a
    /// second write within one tick of the file system's clock looks the same.
    fn describes(&self, file: &Source) -> bool {
        const TICK: u64 = 20_000_000;
        self.size == file.size && self.modified == file.modified && self.modified + TICK < self.hashed
    }
}

pub(crate) type Stamps = BTreeMap<String, Stamp>;

pub(crate) fn stamp(file: &Source, known: &Stamps) -> Result<Stamp> {
    if let Some(stamp) = known.get(&*file.path.to_string_lossy()).filter(|s| s.describes(file)) {
        return Ok(stamp.clone());
    }
    let hashed = nanoseconds(SystemTime::now());
    Ok(Stamp { size: file.size, modified: file.modified, hashed, hash: hash(&file.read()?) })
}

/// 128 bits of BLAKE3, as 32 hexadecimal digits.
pub(crate) fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex()[..32].to_owned()
}
