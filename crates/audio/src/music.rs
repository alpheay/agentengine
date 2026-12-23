use crate::source::{Decoder, PageIndex};
use agentengine_core::{Fault, Result};
use lewton::inside_ogg::OggStreamReader;
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

/// A Vorbis file, on disk or in memory. Clones share the bytes and what was
/// found out about them, so keep one for each piece of music.
#[derive(Clone)]
pub struct Music(Place);

#[derive(Clone)]
enum Place {
    File(PathBuf),
    Memory(Shared, Arc<OnceLock<Result<Arc<PageIndex>>>>),
}

#[derive(Clone)]
pub(crate) struct Shared(Arc<dyn AsRef<[u8]> + Send + Sync>);
impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        (*self.0).as_ref()
    }
}

impl From<&str> for Music {
    fn from(path: &str) -> Self {
        Self(Place::File(path.into()))
    }
}
impl From<&Path> for Music {
    fn from(path: &Path) -> Self {
        Self(Place::File(path.into()))
    }
}
impl From<PathBuf> for Music {
    fn from(path: PathBuf) -> Self {
        Self(Place::File(path))
    }
}
/// Anything that owns the bytes of a file, such as a loaded asset.
impl<T: AsRef<[u8]> + Send + Sync + 'static> From<Arc<T>> for Music {
    fn from(bytes: Arc<T>) -> Self {
        Self(Place::Memory(Shared(bytes), Arc::default()))
    }
}
impl From<Arc<[u8]>> for Music {
    fn from(bytes: Arc<[u8]>) -> Self {
        Arc::new(bytes).into()
    }
}

impl Music {
    pub(crate) fn open(&self) -> Result<Decoder> {
        let bytes = match &self.0 {
            Place::File(path) => Bytes::File(BufReader::new(File::open(path)?)),
            Place::Memory(bytes, _) => Bytes::Memory(io::Cursor::new(bytes.clone())),
        };
        OggStreamReader::new(bytes).map_err(|e| Fault::new(e.to_string()))
    }

    pub(crate) fn index(&self, decoder: &Decoder) -> Result<Arc<PageIndex>> {
        match &self.0 {
            Place::File(path) => PageIndex::of_file(path, || PageIndex::scan(self, decoder)),
            Place::Memory(_, index) => index.get_or_init(|| PageIndex::scan(self, decoder).map(Arc::new)).clone(),
        }
    }

    /// Say which file a fault is about.
    pub(crate) fn blame(&self, fault: Fault) -> Fault {
        match &self.0 {
            Place::File(path) => fault.at(path.display().to_string(), 0),
            Place::Memory(..) => fault,
        }
    }
}

/// Reads either kind.
pub(crate) enum Bytes {
    File(BufReader<File>),
    Memory(io::Cursor<Shared>),
}
impl Read for Bytes {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::File(file) => file.read(out),
            Self::Memory(bytes) => bytes.read(out),
        }
    }
}
impl Seek for Bytes {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        match self {
            Self::File(file) => file.seek(to),
            Self::Memory(bytes) => bytes.seek(to),
        }
    }
}
