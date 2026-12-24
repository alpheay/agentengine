//! Memory on the graphics card: the places of all particles, and what the shaders know about each emitter.
use crate::layout::{BLOCK, Kind, PARTICLE};
use agentengine_core::{Fault, Result};
use agentengine_gpu::{Gpu, wgpu::*};
use bytemuck::Zeroable;
use std::ops::Range;

/// Ranges of a buffer. The first one that fits is taken, so the same requests give the same places.
#[derive(Debug, Default)]
pub(crate) struct Room {
    free: Vec<Range<u32>>,
    /// Nothing was ever taken beyond this.
    pub end: u32,
}
impl Room {
    pub fn take(&mut self, count: u32) -> Range<u32> {
        if let Some(i) = self.free.iter().position(|r| r.end - r.start >= count) {
            let start = self.free[i].start;
            self.free[i].start += count;
            if self.free[i].is_empty() {
                self.free.remove(i);
            }
            return start..start + count;
        }
        // The last free range may touch the end.
        let start = match self.free.last() {
            Some(last) if last.end == self.end => self.free.pop().map_or(self.end, |r| r.start),
            _ => self.end,
        };
        self.end = start + count;
        start..self.end
    }
    pub fn give(&mut self, range: Range<u32>) {
        if range.is_empty() {
            return;
        }
        let at = self.free.partition_point(|r| r.start < range.start);
        self.free.insert(at, range);
        for i in (at.saturating_sub(1)..=at).rev() {
            if i + 1 < self.free.len() && self.free[i].end == self.free[i + 1].start {
                self.free[i].end = self.free[i + 1].end;
                self.free.remove(i + 1);
            }
        }
    }
}

/// Where one emitter of one entity has its particles.
#[derive(Clone, Debug)]
pub(crate) struct Stream {
    /// Its index among the kinds.
    pub kind: u32,
    /// In places of particles.
    pub places: Range<u32>,
    pub points: Range<u32>,
    pub capacity: u32,
    pub laps: u32,
}
impl Stream {
    pub fn blocks(&self) -> u32 {
        (self.places.end - self.places.start) / BLOCK
    }
}

pub(crate) struct Store {
    pub particles: Buffer,
    pub points: Buffer,
    pub kinds: Buffer,
    pub tables: Buffer,
    pub surfaces: Buffer,
    places: Room,
    point_places: Room,
    pub list: Vec<Kind>,
    free_kinds: Vec<u32>,
    changed: bool,
    /// Grows whenever a buffer was replaced, so that bind groups are made again.
    pub revision: u64,
}

pub(crate) fn buffer(gpu: &Gpu, label: &str, bytes: u64, usage: BufferUsages) -> Result<Buffer> {
    let limits = gpu.device.limits();
    let bytes = bytes.max(256).next_multiple_of(256);
    if bytes > limits.max_buffer_size.min(limits.max_storage_buffer_binding_size) {
        return Err(Fault::new(format!("{label} need {} MB, more than this graphics card allows", bytes >> 20))
            .fix("Use fewer particles or emitters at the same time, or a `limit`"));
    }
    let buffer = gpu.device.create_buffer(&BufferDescriptor {
        label: Some(label),
        size: bytes,
        usage: usage | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.check()?;
    Ok(buffer)
}
/// Make a buffer larger if it has to be, without its content. True if it was replaced.
pub(crate) fn enlarge(gpu: &Gpu, old: &mut Buffer, label: &str, bytes: u64) -> Result<bool> {
    if old.size() >= bytes {
        return Ok(false);
    }
    *old = buffer(gpu, label, (bytes * 5 / 4).max(old.size() * 2), old.usage())?;
    Ok(true)
}

const KEPT: BufferUsages = BufferUsages::STORAGE.union(BufferUsages::COPY_SRC);
const BOTH: BufferUsages = BufferUsages::STORAGE.union(BufferUsages::UNIFORM);

impl Store {
    pub fn new(gpu: &Gpu) -> Result<Self> {
        Ok(Self {
            particles: buffer(gpu, "particles", 4096 * PARTICLE, KEPT)?,
            points: buffer(gpu, "particle tails", 4096, KEPT)?,
            kinds: buffer(gpu, "particle emitters", 16 * size_of::<Kind>() as u64, BOTH)?,
            tables: buffer(gpu, "particle colours", 256, BOTH)?,
            surfaces: buffer(gpu, "particle surfaces", 256, BufferUsages::STORAGE)?,
            places: Room::default(),
            point_places: Room::default(),
            list: Vec::new(),
            free_kinds: Vec::new(),
            changed: false,
            revision: 0,
        })
    }
    /// Places for an emitter. `tail` is the number of points for each particle.
    pub fn take(&mut self, capacity: u32, laps: u32, tail: u32) -> Stream {
        let kind = self.free_kinds.pop().unwrap_or_else(|| {
            self.list.push(Kind::zeroed());
            self.list.len() as u32 - 1
        });
        let whole = capacity.next_multiple_of(BLOCK);
        Stream {
            kind,
            places: self.places.take(whole),
            points: if tail > 0 { self.point_places.take(whole * tail) } else { 0..0 },
            capacity,
            laps,
        }
    }
    pub fn give(&mut self, stream: Stream) {
        self.list[stream.kind as usize] = Kind::zeroed();
        self.free_kinds.push(stream.kind);
        // The lowest number comes first, whatever was given back first.
        self.free_kinds.sort_unstable_by(|a, b| b.cmp(a));
        self.places.give(stream.places);
        self.point_places.give(stream.points);
        self.changed = true;
    }
    pub fn set(&mut self, stream: &Stream, kind: Kind) {
        let old = &mut self.list[stream.kind as usize];
        if *old != kind {
            *old = kind;
            self.changed = true;
        }
    }
    /// Whether the next [`flush`](Self::flush) writes something.
    pub fn changed(&self) -> bool {
        self.changed
    }
    /// Make room for everything that was taken, and upload what changed. Living particles keep their places. With
    /// `leave` it goes on in copies, because a picture that is not submitted yet shows what is in these buffers.
    pub fn flush(&mut self, gpu: &Gpu, encoder: &mut CommandEncoder, leave: bool) -> Result<()> {
        let grow = |old: &mut Buffer, label: &str, bytes: u64, encoder: &mut CommandEncoder| -> Result<bool> {
            let fits = old.size() >= bytes;
            if fits && !leave {
                return Ok(false);
            }
            let more = if fits { old.size() } else { (bytes * 5 / 4).max(old.size() * 2) };
            let new = buffer(gpu, label, more, old.usage()).or_else(|_| buffer(gpu, label, bytes, old.usage()))?;
            encoder.copy_buffer_to_buffer(old, 0, &new, 0, old.size());
            *old = new;
            Ok(true)
        };
        let mut new = grow(&mut self.particles, "particles", u64::from(self.places.end) * PARTICLE, encoder)?;
        new |= grow(&mut self.points, "particle tails", u64::from(self.point_places.end) * 16, encoder)?;
        let bytes: &[u8] = bytemuck::cast_slice(&self.list);
        if leave {
            self.kinds = buffer(gpu, "particle emitters", self.kinds.size(), self.kinds.usage())?;
            (new, self.changed) = (true, true);
        }
        if enlarge(gpu, &mut self.kinds, "particle emitters", bytes.len() as u64)? {
            (new, self.changed) = (true, true);
        }
        if std::mem::take(&mut self.changed) && !bytes.is_empty() {
            gpu.queue.write_buffer(&self.kinds, 0, bytes);
        }
        self.revision += u64::from(new);
        Ok(())
    }
    /// The colours and motions of all effects. `leave` is that of [`flush`](Self::flush).
    pub fn set_tables(&mut self, gpu: &Gpu, tables: &[[f32; 4]], surfaces: &[[f32; 4]], leave: bool) -> Result<()> {
        let (tables, surfaces) = (bytemuck::cast_slice(tables), bytemuck::cast_slice(surfaces));
        if leave {
            self.tables = buffer(gpu, "particle colours", self.tables.size(), self.tables.usage())?;
            self.revision += 1;
        }
        let mut new = enlarge(gpu, &mut self.tables, "particle colours", tables.len() as u64)?;
        new |= enlarge(gpu, &mut self.surfaces, "particle surfaces", surfaces.len() as u64)?;
        gpu.queue.write_buffer(&self.tables, 0, tables);
        gpu.queue.write_buffer(&self.surfaces, 0, surfaces);
        self.revision += u64::from(new);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places_are_used_again() {
        let mut room = Room::default();
        let [a, b, c] = [100, 50, 70].map(|n| room.take(n));
        assert_eq!((a.clone(), b.clone(), c.clone()), (0..100, 100..150, 150..220));
        room.give(a);
        room.give(c);
        assert_eq!((room.take(60), room.take(60), room.take(100)), (0..60, 150..210, 210..310));
        room.give(b);
        assert_eq!(room.take(90), 60..150);
        assert_eq!(room.end, 310);
    }
}
