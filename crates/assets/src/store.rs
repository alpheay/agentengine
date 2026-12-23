//! Reading blobs from a cooked folder or from one pack file.
//!
//! While developing, a folder: one changed image writes one small file. For
//! players, a pack: the manifest and all blobs in one file, so the start is one
//! open instead of hundreds, which virus scanners slow down.
//!
//! The name of a blob is the hash of its bytes. Checking it costs a fifth of the
//! time to load everything. A folder is checked on every read, because tools and
//! interrupted copies change it. A pack is checked as a whole when it is new.
use crate::manifest::{Entry, Manifest};
use crate::sources::{self, hash};
use agentengine_core::{Fault, Result, jobs};
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const MAGIC: &[u8; 4] = b"ACP1";
const PART: &str = ".part";

pub(crate) struct Store {
    pub manifest: Manifest,
    source: Place,
    /// Compare every blob with its hash when it is read.
    check: bool,
}

enum Place {
    Folder(PathBuf),
    /// The file, its path, and where each blob starts in it.
    Pack(File, PathBuf, BTreeMap<String, u64>),
}

fn damaged_pack(path: &Path) -> Fault {
    Fault::new("damaged asset pack").fix("install the game again").at(path.display().to_string(), 0)
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if path.is_dir() {
            return Ok(Self { manifest: read_manifest(path)?, source: Place::Folder(path.to_owned()), check: true });
        }
        Ok(Self::open_pack(path)?.0)
    }

    /// A pack that is only checked if it differs from the one that `memory`
    /// remembers.
    pub fn open_known(path: &Path, memory: &Path) -> Result<Self> {
        let (mut store, identity) = Self::open_pack(path)?;
        if std::fs::read_to_string(memory).is_ok_and(|known| known == identity) {
            store.check = false;
            return Ok(store);
        }
        let entries: Vec<&Entry> = distinct(&store.manifest).into_values().collect();
        jobs::map(&entries, |entry| store.read(entry).map(|_| ())).into_iter().collect::<Result<()>>()?;
        // If it cannot be remembered, it is checked again next time.
        let _ = replace(memory, identity.as_bytes());
        store.check = false;
        Ok(store)
    }

    /// The pack, and a text that another version of it does not have.
    fn open_pack(path: &Path) -> Result<(Self, String)> {
        let named = |e: std::io::Error| Fault::from(e).at(path.display().to_string(), 0);
        let damaged = || damaged_pack(path);
        let mut file = File::open(path).map_err(|e| named(e).fix("cook the assets again"))?;
        let meta = file.metadata().map_err(named)?;
        let mut head = [0; 12];
        file.read_exact(&mut head).map_err(|_| damaged())?;
        let (magic, length) = head.split_at(4);
        let length = u64::from_le_bytes(length.try_into().map_err(|_| damaged())?);
        if magic != MAGIC || length > meta.len() {
            return Err(damaged());
        }
        let mut text = vec![0; length as usize];
        file.read_exact(&mut text).map_err(|_| damaged())?;
        let manifest: Manifest = serde_json::from_slice(&text).map_err(|_| damaged())?;
        let mut starts = BTreeMap::new();
        let mut at = 12 + length;
        for (blob, entry) in distinct(&manifest) {
            starts.insert(blob.to_owned(), at);
            at = at.checked_add(entry.bytes).ok_or_else(damaged)?;
        }
        if at != meta.len() {
            return Err(damaged());
        }
        let identity = format!("{} {at} {}", hash(&text), sources::nanoseconds(meta.modified().map_err(named)?));
        let source = Place::Pack(file, path.to_owned(), starts);
        Ok((Self { manifest, source, check: true }, identity))
    }

    pub fn read(&self, entry: &Entry) -> Result<Vec<u8>> {
        let (bytes, damaged) = match &self.source {
            Place::Folder(folder) => {
                let path = folder.join("blobs").join(&entry.blob);
                let named = |fault: Fault| fault.at(path.display().to_string(), 0).fix("cook the assets again");
                (std::fs::read(&path).map_err(|e| named(e.into()))?, named(Fault::new("damaged cooked file")))
            }
            Place::Pack(file, path, starts) => {
                let mut bytes = vec![0; entry.bytes as usize];
                let start = starts.get(&entry.blob).copied().unwrap_or(u64::MAX);
                read_at(file, &mut bytes, start).map_err(|e| Fault::from(e).at(path.display().to_string(), 0))?;
                (bytes, damaged_pack(path))
            }
        };
        if self.check && hash(&bytes) != entry.blob { Err(damaged) } else { Ok(bytes) }
    }
}

/// Read without moving the position of the file, which other threads share.
fn read_at(file: &File, bytes: &mut [u8], start: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::FileExt::read_exact_at(file, bytes, start);
    #[cfg(windows)]
    {
        let mut done = 0;
        while done < bytes.len() {
            match std::os::windows::fs::FileExt::seek_read(file, &mut bytes[done..], start + done as u64)? {
                0 => return Err(ErrorKind::UnexpectedEof.into()),
                read => done += read,
            }
        }
        Ok(())
    }
}

/// Every blob once, in the order of the pack.
fn distinct(manifest: &Manifest) -> BTreeMap<&str, &Entry> {
    manifest.assets.values().map(|entry| (entry.blob.as_str(), entry)).collect()
}

/// Join a cooked folder into one file. The same folder gives the same file.
pub fn write_pack(folder: &Path, pack: &Path) -> Result<()> {
    // No cook may change the folder meanwhile.
    let _lock = lock(folder)?;
    let store = Store::open(folder)?;
    let text = manifest_text(&store.manifest)?;
    publish(pack, |file| {
        let mut out = std::io::BufWriter::new(file);
        out.write_all(MAGIC)?;
        out.write_all(&(text.len() as u64).to_le_bytes())?;
        out.write_all(&text)?;
        for entry in distinct(&store.manifest).into_values() {
            out.write_all(&store.read(entry)?)?;
        }
        out.flush()?;
        out.get_ref().sync_all()?;
        Ok(())
    })
}

pub(crate) fn read_manifest(folder: &Path) -> Result<Manifest> {
    let path = folder.join("manifest.json");
    let named = |fault: Fault| fault.at(path.display().to_string(), 0).fix("cook the assets again");
    let text = std::fs::read(&path).map_err(|e| named(e.into()))?;
    serde_json::from_slice(&text).map_err(|e| named(Fault::new(e.to_string())))
}

pub(crate) fn write_manifest(folder: &Path, manifest: &Manifest) -> Result<()> {
    replace(&folder.join("manifest.json"), &manifest_text(manifest)?)
}

fn manifest_text(manifest: &Manifest) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(manifest).map_err(|e| Fault::new(e.to_string()))
}

/// Wait until no other thread or process writes to a cooked folder, and keep
/// others from it until the result is dropped or this process ends.
pub(crate) fn lock(folder: &Path) -> Result<File> {
    let path = folder.join("lock");
    let file = OpenOptions::new().create(true).truncate(false).write(true).open(&path);
    file.and_then(|file| file.lock().map(|()| file)).map_err(|e| Fault::from(e).at(path.display().to_string(), 0))
}

pub(crate) fn is_intact(blobs: &Path, blob: &str) -> bool {
    std::fs::read(blobs.join(blob)).is_ok_and(|bytes| hash(&bytes) == blob)
}

/// Write a file so that a reader sees the old or the new one, never a part.
pub(crate) fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    publish(path, |file| Ok(file.write_all(bytes)?))
}

fn publish(path: &Path, write: impl FnOnce(&mut File) -> Result<()>) -> Result<()> {
    let named = |fault: Fault| if fault.file.is_empty() { fault.at(path.display().to_string(), 0) } else { fault };
    let (part, mut file) = new_part(path).map_err(|e| named(e.into()))?;
    let written = write(&mut file).and_then(|()| {
        drop(file);
        Ok(std::fs::rename(&part, path)?)
    });
    if written.is_err() {
        // The first problem is the one to report.
        let _ = std::fs::remove_file(&part);
    }
    written.map_err(named)
}

/// A new file beside `path` that no other thread or process has.
fn new_part(path: &Path) -> std::io::Result<(PathBuf, File)> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    loop {
        let mut name = path.file_name().unwrap_or_default().to_owned();
        name.push(format!(".{}-{}{PART}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let part = path.with_file_name(name);
        match OpenOptions::new().write(true).create_new(true).open(&part) {
            // Left behind by a process with the same number.
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            file => return file.map(|file| (part, file)),
        }
    }
}

/// Is this the name of a blob?
pub(crate) fn is_blob(name: &str) -> bool {
    name.len() == 32 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Is this a file that [`replace`] was writing when its process ended? Returns
/// the name it would have had.
pub(crate) fn left_over(name: &str) -> Option<&str> {
    let (whole, number) = name.strip_suffix(PART)?.rsplit_once('.')?;
    let (process, count) = number.split_once('-')?;
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    (digits(process) && digits(count)).then_some(whole)
}
