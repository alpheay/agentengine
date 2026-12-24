//! The tiles of all maps on the graphics card. One quad draws a layer of any size: each pixel looks up
//! its tile. So only chunks that change have to be sent.
use super::atlas::{Atlas, Cut};
use super::slot::Stream;
use crate::cells::{Chunk, ChunkPlace, Code};
use crate::gather::TilesAt;
use crate::tilemap::Tiles;
use crate::{Art, Picture, Tilemap};
use agentengine_core::{Fault, Result, jobs};
use agentengine_gpu::Gpu;
use agentengine_reflect::StateHash;
use agentengine_world::{Entity, World};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Weak};
use wgpu::*;

type Chunks = BTreeMap<ChunkPlace, Arc<Chunk>>;

/// The chunks that are not the same in both.
pub(crate) fn changed(old: &Chunks, new: &Chunks) -> BTreeSet<ChunkPlace> {
    let gone = old.keys().filter(|place| !new.contains_key(place)).copied();
    let other = |place: &ChunkPlace, chunk: &Arc<Chunk>| old.get(place).is_none_or(|old| !Arc::ptr_eq(old, chunk));
    let new = new.iter().filter(|(place, chunk)| other(place, chunk)).map(|(place, _)| *place);
    gone.chain(new).collect()
}
/// And those around them, whose terrains and borders can be others now.
pub(crate) fn with_neighbours(places: &BTreeSet<ChunkPlace>) -> BTreeSet<ChunkPlace> {
    places.iter().flat_map(|(cy, cx)| (0..9).map(move |i| (cy + i / 3 - 1, cx + i % 3 - 1))).collect()
}

struct Kept {
    chunks: Chunks,
    slots: BTreeMap<ChunkPlace, u32>,
    /// The pictures and the names of the terrains that its tiles were made with.
    pictures: Vec<u32>,
    terrains: Vec<String>,
    /// For the shader: the chunks by a hash of their place.
    table: Vec<[i32; 4]>,
    used: u64,
}

pub(crate) struct Maps {
    kept: BTreeMap<(Entity, usize), Kept>,
    pub cells: Stream,
    free: Vec<u32>,
    /// Places in the buffer that are only free when the work that was recorded with them is submitted.
    leaving: Vec<(Weak<()>, u32)>,
    count: u32,
    draws: u64,
    version: u64,
    /// The layers whose tables were put together last.
    last: Vec<(Entity, usize)>,
    tables: Vec<[i32; 4]>,
}

const CHUNK_BYTES: u64 = 4096;

/// What a picture with tiles needs.
#[derive(Default)]
pub(crate) struct Shown {
    /// For the shader: for each layer where its table is, its size, and the first cut of each set.
    pub maps: Vec<u32>,
    /// Where each layer begins in it.
    pub starts: Vec<u32>,
    /// Whether some tile has soft edges.
    pub smooth: Vec<bool>,
}

impl Maps {
    pub fn new(gpu: &Gpu) -> Self {
        Self {
            kept: BTreeMap::new(),
            cells: Stream::new(gpu, BufferUsages::STORAGE | BufferUsages::COPY_SRC, CHUNK_BYTES * 16),
            free: Vec::new(),
            leaving: Vec::new(),
            count: 0,
            draws: 0,
            version: 0,
            last: Vec::new(),
            tables: Vec::new(),
        }
    }

    pub fn update(
        &mut self,
        gpu: &Gpu,
        recording: &Weak<()>,
        (world, art): (&World, &Art),
        layers: &[TilesAt],
        atlas: &Atlas,
    ) -> Result<Shown> {
        self.draws += 1;
        let free = &mut self.free;
        self.leaving.retain(|(work, slot)| {
            let needed = work.strong_count() > 0;
            if !needed {
                free.push(*slot);
            }
            needed
        });
        let mut shown = Shown::default();
        let mut changed = false;
        for at in layers {
            let Some(map) = world.get::<Tilemap>(at.entity) else { continue };
            let Some(layer) = map.layers.get(at.layer) else { continue };
            let tiles = Tiles::new(map, layer, art);
            changed |= self.layer(gpu, recording, (at.entity, at.layer), &tiles)?;
        }
        let draws = self.draws;
        let old: Vec<_> = self.kept.iter().filter(|(_, kept)| kept.used + 600 < draws).map(|(key, _)| *key).collect();
        for key in old {
            let kept = self.kept.remove(&key);
            let slots = kept.into_iter().flat_map(|kept| kept.slots.into_values());
            self.leaving.extend(slots.map(|slot| (recording.clone(), slot)));
            changed = true;
        }

        let now: Vec<_> = layers.iter().map(|at| (at.entity, at.layer)).collect();
        if changed || now != self.last {
            self.version += 1;
            self.tables.clear();
            for key in &now {
                self.tables.extend(self.kept.get(key).map_or(&[][..], |kept| &kept.table));
            }
            self.last = now;
        }
        let mut first = 0;
        for (entity, index) in &self.last {
            let kept = &self.kept[&(*entity, *index)];
            shown.starts.push(shown.maps.len() as u32);
            shown.maps.extend([first, kept.table.len() as u32 - 1]);
            shown.maps.extend(kept.pictures.iter().map(|id| atlas.placed.get(id).map_or(0, |placed| placed.first)));
            first += kept.table.len() as u32;
            let map = world.get::<Tilemap>(*entity);
            let smooth = |path: &String| art.get(path).sheet.filter == crate::Filter::Smooth;
            shown.smooth.push(map.is_some_and(|map| map.sets.iter().any(smooth)));
        }
        gpu.check()?;
        Ok(shown)
    }
    /// The chunks of the layers of the last update, and a number that changes with them.
    pub fn tables(&self) -> (&[[i32; 4]], u64) {
        (&self.tables, self.version)
    }

    fn layer(&mut self, gpu: &Gpu, recording: &Weak<()>, key: (Entity, usize), tiles: &Tiles<'_>) -> Result<bool> {
        let pictures: Vec<u32> = tiles.pictures.iter().map(|picture| picture.id).collect();
        let new = tiles.cells.chunks();
        let same_kind = |kept: &Kept| {
            kept.pictures == pictures && kept.terrains.iter().map(String::as_str).eq(tiles.cells.terrain_names())
        };
        let known = self.kept.get(&key).filter(|kept| same_kind(kept));
        let mut dirty = match known {
            Some(kept) => changed(&kept.chunks, new),
            None => new.keys().copied().collect(),
        };
        let is_known = known.is_some();
        if let Some(kept) = self.kept.get_mut(&key) {
            kept.used = self.draws;
            if is_known && dirty.is_empty() {
                return Ok(false);
            }
        }
        if tiles.has_terrains() && is_known {
            dirty = with_neighbours(&dirty);
        }
        let mut slots = self.kept.remove(&key).map(|kept| kept.slots).unwrap_or_default();
        // A chunk that changed gets another place, because a picture that was recorded before, but not
        // submitted yet, shows the old one.
        slots.retain(|place, slot| {
            let stays = new.contains_key(place) && !dirty.contains(place);
            if !stays {
                self.leaving.push((recording.clone(), *slot));
            }
            stays
        });
        for place in new.keys() {
            slots.entry(*place).or_insert_with(|| {
                self.free.pop().unwrap_or_else(|| {
                    self.count += 1;
                    self.count - 1
                })
            });
        }
        self.grow(gpu)?;
        let dirty: Vec<ChunkPlace> = dirty.into_iter().filter(|place| new.contains_key(place)).collect();
        let made = jobs::map(&dirty, |place| tiles.chunk(*place));
        let mut made: Vec<(u32, Vec<Code>)> = dirty.iter().map(|place| slots[place]).zip(made).collect();
        made.sort_unstable_by_key(|(slot, _)| *slot);
        // Neighbours in the buffer go together.
        for run in made.chunk_by(|a, b| a.0 + 1 == b.0) {
            let codes: Vec<Code> = run.iter().flat_map(|(_, codes)| codes.iter().copied()).collect();
            gpu.queue.write_buffer(&self.cells.0, u64::from(run[0].0) * CHUNK_BYTES, bytemuck::cast_slice(&codes));
        }
        let terrains = tiles.cells.terrain_names().map(str::to_owned).collect();
        let table = table(&slots);
        let kept = Kept { chunks: new.clone(), slots, pictures, terrains, table, used: self.draws };
        self.kept.insert(key, kept);
        Ok(true)
    }

    fn grow(&mut self, gpu: &Gpu) -> Result<()> {
        let limits = gpu.device.limits();
        let most = limits.max_storage_buffer_binding_size.min(limits.max_buffer_size) / CHUNK_BYTES;
        if u64::from(self.count) > most {
            let cause = format!("the tile maps have {} chunks of 32 x 32 tiles, and {most} fit", self.count);
            // Begin again with the next picture, which may show less.
            *self = Self { version: self.version + 1, ..Self::new(gpu) };
            return Err(Fault::new(cause).fix("show fewer or smaller maps, or make a larger map out of several"));
        }
        let old = self.cells.0.clone();
        if self.cells.reserve(gpu, u64::from(self.count) * CHUNK_BYTES) {
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(&old, 0, &self.cells.0, 0, old.size());
            gpu.queue.submit([encoder.finish()]);
        }
        Ok(())
    }
}

/// At most half full, so that the way to a chunk is short. The shader looks in the same order.
fn table(slots: &BTreeMap<ChunkPlace, u32>) -> Vec<[i32; 4]> {
    let mut size = (slots.len() * 2).max(1).next_power_of_two();
    'size: loop {
        let mut table = vec![[0, 0, -1, 0]; size];
        for ((cy, cx), slot) in slots {
            let mut h = (*cx as u32).wrapping_mul(0x9e37_79b1) ^ (*cy as u32).wrapping_mul(0x85eb_ca77);
            h ^= h >> 15;
            let place = (0..60).map(|i| (h as usize + i) & (size - 1)).find(|place| table[*place][2] < 0);
            let Some(place) = place else {
                size *= 2;
                continue 'size;
            };
            table[place] = [*cx, *cy, *slot as i32, 0];
        }
        return table;
    }
}

/// The cuts as the shader reads them. Tiles that move show the frame of this time.
pub(crate) fn cuts(atlas: &Atlas, pictures: &BTreeMap<u32, Arc<Picture>>, seconds: f64) -> (Vec<[u32; 4]>, u64) {
    let pack = |cut: &Cut| {
        let [x, y, w, h] = cut.rect.map(u32::from);
        [x | y << 16, w | h << 16, cut.flags, 0]
    };
    let mut all: Vec<[u32; 4]> = atlas.cuts.iter().map(pack).collect();
    let mut version = StateHash::new();
    version.word(atlas.version);
    version.word(atlas.made.into());
    for (id, picture) in pictures {
        let Some(placed) = atlas.placed.get(id) else { continue };
        for (tile, clip) in &picture.contents.moving {
            let Some(clip) = picture.clip(clip).filter(|clip| clip.seconds() > 0.) else { continue };
            let place = clip.place(seconds.rem_euclid(clip.seconds()));
            version.word(place as u64);
            all[(placed.first + tile) as usize] = pack(&atlas.cut((placed.first + clip.frames[place]) as usize));
        }
    }
    (all, version.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_chunk_is_found_soon() {
        let slots: BTreeMap<_, _> = (0..5000).map(|i| ((i * 7919 % 211 - 100, i % 97 * 1000), i as u32)).collect();
        let table = table(&slots);
        assert_eq!(table.iter().filter(|entry| entry[2] >= 0).count(), slots.len());
        assert!(table.len() <= slots.len() * 8);
    }
}
