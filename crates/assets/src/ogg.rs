//! The pages of an Ogg file, to see whether one is whole. The Vorbis decoder
//! reads what there is, and a file cut between two pages looks like a short one.
use agentengine_core::{Fault, Result};

/// How many frames of sound a file holds. A fault if a page is missing.
pub(crate) fn length(file: &[u8]) -> Result<u64> {
    let bad = |what: &str| Fault::new(format!("the Ogg file {what}")).fix("export the sound again");
    let mut rest = file;
    let mut stream = None;
    let mut last = None;
    for number in 0u32.. {
        if rest.is_empty() {
            break;
        }
        let head = rest.first_chunk::<27>().filter(|h| h.starts_with(b"OggS\0")).ok_or_else(|| bad("is damaged"))?;
        let word = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
        let (serial, begins, ends) = (word(14), head[5] & 2 != 0, head[5] & 4 != 0);
        if last.is_some_and(|(ended, _)| ended) || begins != (number == 0) || *stream.get_or_insert(serial) != serial {
            return Err(bad("holds more than one stream"));
        }
        if word(18) != number {
            return Err(bad(&format!("lacks page {number}")));
        }
        let sizes = rest.get(27..27 + usize::from(head[26])).ok_or_else(|| bad("is cut off"))?;
        let size = 27 + sizes.len() + sizes.iter().map(|n| usize::from(*n)).sum::<usize>();
        rest = rest.get(size..).ok_or_else(|| bad("is cut off"))?;
        last = Some((ends, u64::from(word(6)) | u64::from(word(10)) << 32));
    }
    match last {
        Some((true, frames)) => Ok(frames),
        _ => Err(bad("is cut off")),
    }
}
