//! The container of every cooked asset.
//!
//! `ACB1`, then one zstd frame holding the data, a JSON header that describes
//! it, and the length of that header. The header comes last so that the data
//! can be handed over without copying it.
use agentengine_core::{Fault, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;

const MAGIC: &[u8; 4] = b"ACB1";
/// Larger claims come from a damaged file.
const LIMIT: usize = 1 << 31;
/// Measured on the whole game: level 9 takes 2.5 times as long and saves less
/// than 1%, level 3 takes half as long and costs 3%.
const LEVEL: i32 = 5;

pub(crate) fn pack(header: &impl Serialize, mut data: Vec<u8>) -> Result<Vec<u8>> {
    let header = serde_json::to_vec(header).map_err(|e| Fault::new(e.to_string()))?;
    data.extend_from_slice(&header);
    data.extend_from_slice(&(header.len() as u32).to_le_bytes());
    let mut bytes = MAGIC.to_vec();
    bytes.extend(zstd::bulk::compress(&data, LEVEL)?);
    Ok(bytes)
}

pub(crate) fn unpack<H: DeserializeOwned>(bytes: &[u8]) -> Result<(H, Vec<u8>)> {
    let damaged = || Fault::new("damaged cooked file").fix("cook the assets again");
    let frame = bytes.strip_prefix(MAGIC).ok_or_else(damaged)?;
    let size = zstd::bulk::Decompressor::upper_bound(frame).filter(|n| *n <= LIMIT).ok_or_else(damaged)?;
    let mut data = zstd::bulk::decompress(frame, size).map_err(|_| damaged())?;
    let (rest, length) = data.split_last_chunk::<4>().ok_or_else(damaged)?;
    let start = rest.len().checked_sub(u32::from_le_bytes(*length) as usize).ok_or_else(damaged)?;
    let header = serde_json::from_slice(&rest[start..])
        .map_err(|e| Fault::new(format!("cooked by another version: {e}")).fix("cook the assets again"))?;
    data.truncate(start);
    Ok((header, data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_damage() {
        let bytes = pack(&vec![1u32, 2], vec![7; 1000]).unwrap();
        assert_eq!(unpack::<Vec<u32>>(&bytes).unwrap(), (vec![1, 2], vec![7; 1000]));
        assert!(unpack::<String>(&bytes).unwrap_err().cause.contains("another version"));
        assert!(unpack::<Vec<u32>>(&bytes[..bytes.len() - 3]).is_err());
        assert!(unpack::<Vec<u32>>(b"nonsense").is_err());
        assert!(unpack::<Vec<u32>>(b"").is_err());
    }
}
