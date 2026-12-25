//! Copies in memory.
use crate::{Reader, Reflect};
use agentengine_core::{Fault, Result};

/// The same state once more: what [`load_with`](crate::load_with) makes of a [`save`](crate::save), but without the text
/// and in a small part of the time. See [`Reflect::copy_state`].
pub fn copy_with<T: Reflect>(state: &T, mut reader: Reader) -> Result<(T, Vec<String>)> {
    let copy = state.copy_state(&mut reader);
    let notes = reader.notes().to_vec();
    reader.finish()?;
    copy.map(|copy| (copy, notes)).ok_or_else(|| Fault::new("the state cannot be copied"))
}
