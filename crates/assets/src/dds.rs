//! DirectDraw Surface files, for images whose smaller levels cannot be made
//! again: block-compressed ones, and those with levels of their own.
use crate::texture::{Format, Texture};
use agentengine_core::{Fault, Result};

pub(crate) fn read(bytes: &[u8]) -> Result<Texture> {
    let word = |i: usize| bytes.get(i * 4..i * 4 + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if word(0) != u32::from_le_bytes(*b"DDS ") || word(1) != 124 || bytes.len() < 128 {
        return Err(Fault::new("not a DDS file"));
    }
    let masks = [word(23), word(24), word(25), word(26)];
    let format = if word(20) & 4 != 0 && word(21) == u32::from_le_bytes(*b"DXT5") {
        Format::Bc3
    } else if word(20) == 0x41 && word(22) == 32 && masks == [0xff, 0xff00, 0xff_0000, 0xff00_0000] {
        Format::Rgba8
    } else {
        return Err(Fault::new("unsupported DDS format").fix("save it as DXT5 or as 32-bit RGBA"));
    };
    Texture::single(format, word(4), word(3), word(7).max(1), bytes[128..].to_vec())
}
