//! Fixed-count LRU. Compare the full key on lookup, so even a hash collision
//! is just a cache miss. Reuse both allocations in the evicted entry.
use super::{Font, Glyph};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

const CAPACITY: usize = 2048;
struct Entry {
    hash: u64,
    font: Font,
    size: u16,
    text: String,
    glyphs: Vec<Glyph>,
    newer: Option<usize>,
    older: Option<usize>,
}
#[derive(Default)]
pub(super) struct Shapes {
    index: HashMap<u64, usize>,
    entries: Vec<Entry>,
    oldest: Option<usize>,
    newest: Option<usize>,
    pub hits: u64,
}
impl Shapes {
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn hash(font: Font, size: u16, s: &str) -> u64 {
        let mut hash = DefaultHasher::new();
        (font, size, s).hash(&mut hash);
        hash.finish()
    }
    fn touch(&mut self, i: usize) {
        if self.newest == Some(i) {
            return;
        }
        let e = &self.entries[i];
        let (older, newer) = (e.older, e.newer);
        if let Some(j) = older {
            self.entries[j].newer = newer
        }
        if let Some(j) = newer {
            self.entries[j].older = older
        }
        if self.oldest == Some(i) {
            self.oldest = newer;
        }
        if let Some(j) = self.newest {
            self.entries[j].newer = Some(i)
        }
        self.entries[i].older = self.newest;
        self.entries[i].newer = None;
        self.newest = Some(i);
        self.oldest.get_or_insert(i);
    }
    pub fn get(&mut self, hash: u64, font: Font, size: u16, s: &str) -> Option<&[Glyph]> {
        let i = *self.index.get(&hash)?;
        let e = &self.entries[i];
        if e.font != font || e.size != size || e.text != s {
            return None;
        }
        self.touch(i);
        self.hits += 1;
        Some(&self.entries[i].glyphs)
    }
    pub fn insert(&mut self, hash: u64, font: Font, size: u16, s: &str, glyphs: &[Glyph]) {
        if s.len() > 4096 {
            return;
        }
        let i = if let Some(&i) = self.index.get(&hash) {
            i
        } else if self.entries.len() < CAPACITY {
            self.entries.push(Entry {
                hash,
                font,
                size,
                text: String::new(),
                glyphs: Vec::new(),
                newer: None,
                older: None,
            });
            self.entries.len() - 1
        } else {
            let Some(i) = self.oldest else { return };
            self.index.remove(&self.entries[i].hash);
            i
        };
        self.touch(i);
        self.index.insert(hash, i);
        let e = &mut self.entries[i];
        e.hash = hash;
        e.font = font;
        e.size = size;
        e.text.clear();
        e.text.push_str(s);
        e.glyphs.clear();
        e.glyphs.extend_from_slice(glyphs);
    }
}
