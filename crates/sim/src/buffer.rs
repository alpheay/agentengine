//! Hands the newest snapshot from the simulation to the renderer.
//!
//! There are three snapshots: one being written, one being read and one
//! waiting. Both sides only ever exchange their own for the waiting one, so
//! neither waits for the other to finish and neither sees a half-written
//! snapshot. The lock is held for the exchange of two pointers.
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

struct Waiting<T> {
    value: Box<T>,
    /// Not read yet.
    fresh: bool,
}

/// The simulation's end.
pub struct Writer<T> {
    waiting: Arc<Mutex<Waiting<T>>>,
    back: Box<T>,
}

/// The renderer's end.
pub struct Reader<T> {
    waiting: Arc<Mutex<Waiting<T>>>,
    front: Box<T>,
}

/// A connected pair. `make` is called three times.
pub fn triple<T>(mut make: impl FnMut() -> T) -> (Writer<T>, Reader<T>) {
    let waiting = Arc::new(Mutex::new(Waiting { value: Box::new(make()), fresh: false }));
    let writer = Writer { waiting: waiting.clone(), back: Box::new(make()) };
    (writer, Reader { waiting, front: Box::new(make()) })
}

fn lock<T>(waiting: &Mutex<Waiting<T>>) -> MutexGuard<'_, Waiting<T>> {
    // Nothing inside the lock can leave the exchange half done.
    waiting.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T> Writer<T> {
    /// The snapshot to fill in. It holds some older snapshot, not the previous
    /// one: overwrite everything and reuse the memory.
    pub fn back(&mut self) -> &mut T {
        &mut self.back
    }

    /// Make the filled snapshot the newest. One that was never read is replaced.
    pub fn publish(&mut self) {
        let mut waiting = lock(&self.waiting);
        std::mem::swap(&mut waiting.value, &mut self.back);
        waiting.fresh = true;
    }
}

impl<T> Reader<T> {
    /// Take the newest snapshot. False when nothing was published since.
    pub fn update(&mut self) -> bool {
        let mut waiting = lock(&self.waiting);
        if !waiting.fresh {
            return false;
        }
        std::mem::swap(&mut waiting.value, &mut self.front);
        waiting.fresh = false;
        true
    }

    /// The snapshot taken last. It stays the same until the next `update`.
    pub fn current(&self) -> &T {
        &self.front
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_wins() {
        let (mut writer, mut reader) = triple(|| 0);
        assert!(!reader.update());
        for i in 1..=3 {
            *writer.back() = i;
            writer.publish();
        }
        assert!(reader.update());
        assert_eq!(*reader.current(), 3);
        assert!(!reader.update());
        assert_eq!(*reader.current(), 3);
    }

    /// Every snapshot is whole and none is older than the one before.
    #[test]
    fn across_threads() {
        let (mut writer, mut reader) = triple(|| vec![0_u64; 512]);
        let last = 20_000;
        std::thread::scope(|scope| {
            scope.spawn(move || {
                for i in 1..=last {
                    writer.back().fill(i);
                    writer.publish();
                }
            });
            let mut seen = 0;
            while seen < last {
                if reader.update() {
                    let now = reader.current()[0];
                    assert!(reader.current().iter().all(|v| *v == now));
                    assert!(now > seen);
                    seen = now;
                }
            }
        });
    }
}
