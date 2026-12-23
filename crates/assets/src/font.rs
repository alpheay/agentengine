//! Font files, kept as they are. Text layout belongs to `agentengine-canvas`.
use crate::assets::Asset;
use crate::blob;
use crate::manifest::Kind;
use agentengine_core::{Fault, Result};

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    /// The TrueType or OpenType file.
    pub data: Vec<u8>,
}

pub(crate) fn cook(bytes: Vec<u8>) -> Result<Vec<u8>> {
    check(&bytes)?;
    blob::pack(&(), bytes)
}

/// Every table must be there, whole, and have the checksum the file gives it.
fn check(file: &[u8]) -> Result<()> {
    let bad = |what: String| Fault::new(what).fix("copy the font file again");
    let outlines: &[&[u8; 4]] = match file.get(..4) {
        Some(b"\0\x01\0\0") => &[b"glyf", b"loca"],
        Some(b"OTTO") => &[b"CFF "],
        _ => return Err(bad("not a TrueType or OpenType font".into())),
    };
    let cut = || bad("the font file is cut off".into());
    let count = file.get(4..6).map(|b| u16::from_be_bytes([b[0], b[1]])).ok_or_else(cut)?;
    let records = file.get(12..12 + 16 * usize::from(count)).ok_or_else(cut)?.as_chunks::<16>().0;
    for name in [b"cmap", b"head", b"hhea", b"hmtx", b"maxp"].iter().chain(outlines) {
        if !records.iter().any(|record| record.starts_with(*name)) {
            return Err(bad(format!("the font has no `{}` table", String::from_utf8_lossy(*name))));
        }
    }
    for record in records {
        let word = |i: usize| u32::from_be_bytes([record[i], record[i + 1], record[i + 2], record[i + 3]]);
        let (start, length) = (word(8) as usize, word(12) as usize);
        let table = start.checked_add(length).and_then(|end| file.get(start..end)).ok_or_else(cut)?;
        if checksum(table, record.starts_with(b"head")) != word(4) {
            return Err(bad(format!("the font's `{}` table is damaged", String::from_utf8_lossy(&record[..4]))));
        }
    }
    Ok(())
}

/// The sum of a table's 32-bit numbers. The third one of `head` depends on the
/// checksum of the whole file and is left out.
fn checksum(table: &[u8], head: bool) -> u32 {
    let words = table.chunks(4).map(|part| {
        let mut word = [0; 4];
        word[..part.len()].copy_from_slice(part);
        u32::from_be_bytes(word)
    });
    words.enumerate().filter(|(i, _)| !(head && *i == 2)).fold(0, |sum, (_, word)| sum.wrapping_add(word))
}

impl Asset for Font {
    const KIND: Kind = Kind::Font;

    fn decode(_path: &str, bytes: &[u8]) -> Result<Self> {
        let ((), data) = blob::unpack(bytes)?;
        check(&data)?;
        Ok(Self { data })
    }
}
