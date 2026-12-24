//! All images on the pages of one texture, so that any mix of them is one draw call.
//!
//! Each frame has a border of its own last pixels around it, so nothing of a neighbour is ever seen,
//! also in smaller mips. Colours are multiplied by alpha.
use crate::{Filter, Image, Picture, art};
use agentengine_core::{Result, jobs};
use agentengine_gpu::Gpu;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use wgpu::*;

/// Where a frame is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cut {
    /// x, y, width and height.
    pub rect: [u16; 4],
    /// The page and the smallest mip in the bits of the shader, and its filter.
    pub flags: u32,
}
const HAS_NORMALS: u32 = 1 << 20;
/// Cuts that are always there.
pub(crate) const WHITE_CUT: usize = 0;
pub(crate) const MISSING_CUT: usize = 1;

const MIPS: u32 = 6;
/// Everything on a page begins at a multiple of this, so every mip has whole texels.
const GRID: u32 = 32;

pub(crate) struct Placed {
    /// The first of its frames among the cuts.
    pub first: u32,
    pub whole: Option<Cut>,
    /// The image had to be halved this often to fit.
    pub halved: u32,
    picture: Arc<Picture>,
    used: u64,
}

struct Shelf {
    y: u32,
    height: u32,
    x: u32,
}

pub(crate) struct Atlas {
    pub color: Texture,
    pub normals: Option<Texture>,
    pub side: u32,
    most: u32,
    pages: Vec<Vec<Shelf>>,
    pub placed: HashMap<u32, Placed>,
    pub cuts: Vec<Cut>,
    /// Another one when the textures are new.
    pub made: u32,
    /// Another one when the cuts are.
    pub version: u64,
    draws: u64,
}

/// Frames beside each other, with their borders and mips.
struct Block {
    size: [u32; 2],
    cuts: Vec<[u32; 4]>,
    lod: u32,
    color: Vec<Vec<u8>>,
    normals: Option<Vec<Vec<u8>>>,
}

fn texture(gpu: &Gpu, label: &str, side: u32, pages: u32) -> Texture {
    gpu.device.create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d { width: side, height: side, depth_or_array_layers: pages },
        format: TextureFormat::Rgba8Unorm,
        sample_count: 1,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::COPY_SRC,
        mip_level_count: MIPS,
        dimension: TextureDimension::D2,
        view_formats: &[],
        texture_binding_view_dimension: Some(TextureViewDimension::D2Array),
    })
}
pub(crate) fn view(texture: &Texture) -> TextureView {
    texture.create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..Default::default() })
}

impl Atlas {
    pub fn new(gpu: &Gpu) -> Result<Self> {
        let most = gpu.device.limits().max_texture_dimension_2d.min(8192);
        let side = 2048.min(most);
        let mut atlas = Self {
            color: texture(gpu, "sprites", side, 1),
            normals: None,
            side,
            most,
            pages: Vec::new(),
            placed: HashMap::new(),
            cuts: Vec::new(),
            made: 0,
            version: 0,
            draws: 0,
        };
        atlas.first(gpu);
        gpu.check()?;
        Ok(atlas)
    }
    /// White, and the board for what is missing.
    fn first(&mut self, gpu: &Gpu) {
        let white = Image { width: 8, height: 8, rgba: vec![255; 256] };
        let board = art::board();
        for image in [&white, &board.image] {
            let rect = [0, 0, image.width as i32, image.height as i32];
            let block = block(image, None, &[rect], self.side).pop().expect("one frame gives one block");
            let cuts = self.put(gpu, &block, Filter::Pixel, false);
            self.cuts.extend(cuts);
        }
    }

    /// Make sure that pictures are here, each with its frames or its whole image too. Returns whether
    /// something was added.
    pub fn need(
        &mut self,
        gpu: &Gpu,
        wanted: &BTreeMap<u32, (Arc<Picture>, bool)>,
        is_now: &dyn Fn(&Picture) -> bool,
    ) -> bool {
        self.draws += 1;
        let mut new = Vec::new();
        for (id, (picture, whole)) in wanted {
            match self.placed.get_mut(id) {
                Some(placed) => {
                    placed.used = self.draws;
                    if *whole && placed.whole.is_none() {
                        new.push((picture.clone(), false, true));
                    }
                }
                None => new.push((picture.clone(), true, *whole)),
            }
        }
        if new.is_empty() {
            return false;
        }
        // Only when there is no room: what is old goes away. Otherwise a long game would fill the memory.
        let area = |picture: &Picture| u64::from(picture.image.width + 32) * u64::from(picture.image.height + 32) * 2;
        let free = self.room();
        let draws = self.draws;
        let stays = |placed: &Placed| placed.used == draws || is_now(&placed.picture) && placed.used + 1000 > draws;
        if new.iter().map(|(picture, ..)| area(picture)).sum::<u64>() > free && !self.placed.values().all(stays) {
            let kept: Vec<_> = self.placed.drain().map(|(_, placed)| placed).filter(stays).collect();
            for placed in kept {
                if !new.iter().any(|(picture, ..)| picture.id == placed.picture.id) {
                    new.push((placed.picture, true, placed.whole.is_some()));
                } else if let Some(entry) = new.iter_mut().find(|(picture, ..)| picture.id == placed.picture.id) {
                    entry.1 = true;
                }
            }
            new.sort_by_key(|(picture, ..)| picture.id);
            self.start_again(gpu, self.side);
        }
        self.add(gpu, new);
        self.version += 1;
        true
    }

    fn start_again(&mut self, gpu: &Gpu, side: u32) {
        self.side = side;
        self.pages.clear();
        self.cuts.clear();
        self.placed.clear();
        self.color = texture(gpu, "sprites", side, 1);
        self.normals = None;
        self.made += 1;
        self.first(gpu);
    }
    /// About how many texels are free on the pages that exist.
    fn room(&self) -> u64 {
        let used: u64 = self.pages.iter().map(|page| page.last().map_or(0, |s| u64::from(s.y + s.height))).sum();
        let pages = u64::from(self.color.depth_or_array_layers());
        (pages * u64::from(self.side)).saturating_sub(used) * u64::from(self.side)
    }

    fn add(&mut self, gpu: &Gpu, new: Vec<(Arc<Picture>, bool, bool)>) {
        // A page has to be larger than the largest frame.
        let largest = new.iter().flat_map(|(picture, _, whole)| {
            let frames = picture.frames().iter().map(|frame| [frame.rect[2], frame.rect[3]]);
            frames.chain(whole.then_some([picture.image.width as i32, picture.image.height as i32])).flatten()
        });
        let side = (largest.max().unwrap_or(0) as u32 + 2 * GRID).next_multiple_of(1024).min(self.most);
        let mut new = new;
        if side > self.side {
            let old: Vec<_> = self.placed.drain().map(|(_, placed)| placed).collect();
            for placed in old {
                match new.iter_mut().find(|(picture, ..)| picture.id == placed.picture.id) {
                    Some(entry) => entry.1 = true,
                    None => new.push((placed.picture, true, placed.whole.is_some())),
                }
            }
            new.sort_by_key(|(picture, ..)| picture.id);
            self.start_again(gpu, side);
        }
        let (side, most) = (self.side, self.most);
        let made = jobs::map(&new, |(picture, frames, whole)| {
            let (mut image, mut normals) = (picture.image.clone(), picture.normals.clone());
            let mut halved = 0;
            while image.width.max(image.height) + 2 * GRID > most && (*whole || picture.frames().len() == 1) {
                image = half(&image);
                normals = normals.map(|normals| half(&normals));
                halved += 1;
            }
            let all = [0, 0, image.width as i32, image.height as i32];
            let cut = |list: &[[i32; 4]]| block(&image, normals.as_ref(), list, side);
            let rects: Vec<[i32; 4]> = picture.frames().iter().map(|frame| frame.rect.map(|n| n >> halved)).collect();
            // The first frame is mostly the whole image, and that is enough.
            let same = rects.first() == Some(&all);
            let whole = (*whole && !(same && *frames)).then(|| cut(&[all]));
            (halved, if *frames { cut(&rects) } else { Vec::new() }, whole, same)
        });
        for ((picture, frames, whole), (halved, blocks, whole_block, same)) in new.into_iter().zip(made) {
            let filter = picture.sheet.filter;
            let normals = picture.normals.is_some();
            let mut first = self.cuts.len() as u32;
            for block in &blocks {
                let cuts = self.put(gpu, block, filter, normals);
                self.cuts.extend(cuts);
            }
            let whole = match whole_block {
                Some(blocks) => blocks.first().and_then(|block| self.put(gpu, block, filter, normals).first().copied()),
                None if whole && same => self.cuts.get(first as usize).copied(),
                None => None,
            };
            if !frames && let Some(known) = self.placed.get(&picture.id) {
                first = known.first;
            }
            self.placed.insert(picture.id, Placed { first, whole, halved, picture, used: self.draws });
        }
    }

    fn put(&mut self, gpu: &Gpu, block: &Block, filter: Filter, normals: bool) -> Vec<Cut> {
        let [x, y, page] = self.place(gpu, block.size);
        let write = |texture: &Texture, mips: &[Vec<u8>]| {
            for (mip, bytes) in mips.iter().enumerate() {
                let size = block.size.map(|n| n >> mip);
                gpu.queue.write_texture(
                    TexelCopyTextureInfo {
                        mip_level: mip as u32,
                        origin: Origin3d { x: x >> mip, y: y >> mip, z: page },
                        ..texture.as_image_copy()
                    },
                    bytes,
                    TexelCopyBufferLayout { bytes_per_row: Some(size[0] * 4), ..Default::default() },
                    Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                );
            }
        };
        write(&self.color, &block.color);
        if let Some(mips) = &block.normals {
            if self.normals.is_none() {
                self.normals = Some(texture(gpu, "normals of sprites", self.side, self.color.depth_or_array_layers()));
                self.made += 1;
            }
            if let Some(normals) = &self.normals {
                write(normals, mips);
            }
        }
        let smooth = if filter == Filter::Smooth { crate::gather::flag::SMOOTH } else { 0 };
        let flags = page | block.lod << 8 | smooth | if normals { HAS_NORMALS } else { 0 };
        let cut = |rect: &[u32; 4]| Cut { rect: [rect[0] + x, rect[1] + y, rect[2], rect[3]].map(|n| n as u16), flags };
        block.cuts.iter().map(cut).collect()
    }

    /// A free place: x, y and the page.
    fn place(&mut self, gpu: &Gpu, [width, height]: [u32; 2]) -> [u32; 3] {
        let side = self.side;
        for (page, shelves) in self.pages.iter_mut().enumerate() {
            let fits = |shelf: &&mut Shelf| {
                shelf.height >= height && shelf.height <= height.max(64) * 2 && shelf.x + width <= side
            };
            if let Some(shelf) = shelves.iter_mut().filter(fits).min_by_key(|shelf| shelf.height) {
                shelf.x += width;
                return [shelf.x - width, shelf.y, page as u32];
            }
            let y = shelves.last().map_or(0, |shelf| shelf.y + shelf.height);
            if y + height <= side {
                shelves.push(Shelf { y, height, x: width });
                return [0, y, page as u32];
            }
        }
        self.pages.push(vec![Shelf { y: 0, height, x: width }]);
        let page = self.pages.len() as u32 - 1;
        if page >= self.color.depth_or_array_layers() {
            self.grow(gpu, (page + 1).next_power_of_two());
        }
        [0, 0, page]
    }

    fn grow(&mut self, gpu: &Gpu, pages: u32) {
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let mut larger = |old: &Texture, label: &str| {
            let new = texture(gpu, label, self.side, pages);
            for mip in 0..MIPS {
                let side = self.side >> mip;
                encoder.copy_texture_to_texture(
                    TexelCopyTextureInfo { mip_level: mip, ..old.as_image_copy() },
                    TexelCopyTextureInfo { mip_level: mip, ..new.as_image_copy() },
                    Extent3d { width: side, height: side, depth_or_array_layers: old.depth_or_array_layers() },
                );
            }
            new
        };
        self.color = larger(&self.color, "sprites");
        self.normals = self.normals.as_ref().map(|normals| larger(normals, "normals of sprites"));
        gpu.queue.submit([encoder.finish()]);
        self.made += 1;
    }

    pub fn cut(&self, index: usize) -> Cut {
        self.cuts.get(index).copied().unwrap_or(self.cuts[MISSING_CUT])
    }
}

/// Half as large, each pixel from four.
fn half(image: &Image) -> Image {
    let (width, height) = (image.width.div_ceil(2), image.height.div_ceil(2));
    let mut small = Image::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0_u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let pixel =
                    image.pixel((x * 2 + dx).min(image.width - 1) as i32, (y * 2 + dy).min(image.height - 1) as i32);
                let a = u32::from(pixel[3]);
                sum = [
                    sum[0] + pixel[0] as u32 * a,
                    sum[1] + pixel[1] as u32 * a,
                    sum[2] + pixel[2] as u32 * a,
                    sum[3] + a,
                ];
            }
            let at = ((y * width + x) * 4) as usize;
            let color = |sum_of: u32| (sum_of / sum[3].max(1)) as u8;
            small.rgba[at..at + 4].copy_from_slice(&[color(sum[0]), color(sum[1]), color(sum[2]), (sum[3] / 4) as u8]);
        }
    }
    small
}

/// Put frames of an image beside each other. Mostly this is one block. It is several if they do not fit
/// on one page.
fn block(image: &Image, normals: Option<&Image>, frames: &[[i32; 4]], side: u32) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut rest = frames;
    let size = |rect: &[i32; 4]| [rect[2].max(1) as u32, rect[3].max(1) as u32];
    while !rest.is_empty() {
        let small = rest.iter().map(size).map(|[w, h]| w.min(h)).min().unwrap_or(1);
        // A larger border gives smaller mips, and only large images need them.
        let lod = match small {
            0..64 => 3,
            64..256 => 4,
            _ => 5,
        };
        let border = 1 << lod;
        let cell = |rect: &[i32; 4]| size(rect).map(|n| (n + 2 * border).next_multiple_of(border));
        let area: u64 = rest.iter().map(cell).map(|[w, h]| u64::from(w) * u64::from(h)).sum();
        let widest = rest.iter().map(|rect| cell(rect)[0]).max().unwrap_or(1);
        let width = ((area as f64).sqrt() as u32).max(widest).next_multiple_of(GRID).min(side);
        let (mut cuts, mut x, mut y, mut row) = (Vec::new(), 0, 0, 0);
        for rect in rest {
            let [w, h] = cell(rect);
            if x + w > width {
                (x, y, row) = (0, y + row, 0);
            }
            if y + h.max(row) > side && !cuts.is_empty() {
                break;
            }
            let [own_w, own_h] = size(rect);
            cuts.push([x + border, y + border, own_w, own_h]);
            x += w;
            row = row.max(h);
        }
        let height = (y + row).next_multiple_of(GRID).min(side);
        let own = &rest[..cuts.len()];
        let color = mips(&draw(image, None, own, &cuts, [width, height], border), [width, height], lod);
        let normals = normals.map(|normals| {
            mips(&draw(normals, Some(image), own, &cuts, [width, height], border), [width, height], lod)
        });
        rest = &rest[cuts.len()..];
        blocks.push(Block { size: [width, height], cuts, lod, color, normals });
    }
    blocks
}

/// The pixels of a block, multiplied by the alpha of the image or of `alpha_of`.
fn draw(
    image: &Image,
    alpha_of: Option<&Image>,
    frames: &[[i32; 4]],
    cuts: &[[u32; 4]],
    [width, height]: [u32; 2],
    border: u32,
) -> Vec<u8> {
    let mut out = vec![0; (width * height * 4) as usize];
    for (from, to) in frames.iter().zip(cuts) {
        let ends = [0, 1].map(|i| to[i] - border + (to[i + 2] + 2 * border).next_multiple_of(border));
        for y in to[1] - border..ends[1].min(height) {
            // The nearest pixel of the frame, for the border.
            let source_y = from[1] + (y as i32 - to[1] as i32).clamp(0, to[3] as i32 - 1);
            for x in to[0] - border..ends[0].min(width) {
                let source_x = from[0] + (x as i32 - to[0] as i32).clamp(0, to[2] as i32 - 1);
                let [r, g, b, mut a] = image.pixel(source_x, source_y);
                if let Some(colors) = alpha_of {
                    a = colors.pixel(source_x, source_y)[3];
                }
                let times = |c: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
                let at = ((y * width + x) * 4) as usize;
                out[at..at + 4].copy_from_slice(&[times(r), times(g), times(b), a]);
            }
        }
    }
    out
}

/// The picture and its smaller ones, each pixel from four.
fn mips(first: &[u8], [mut width, mut height]: [u32; 2], lod: u32) -> Vec<Vec<u8>> {
    let mut all = vec![first.to_vec()];
    for _ in 0..lod {
        let large = &all[all.len() - 1];
        let row = width as usize * 4;
        (width, height) = (width / 2, height / 2);
        let mut small = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height as usize {
            let rows = &large[y * 2 * row..(y * 2 + 2) * row];
            for x in 0..width as usize {
                for c in 0..4 {
                    let at = x * 8 + c;
                    let sum = [at, at + 4, at + row, at + row + 4].iter().map(|i| u32::from(rows[*i])).sum::<u32>();
                    small.push(((sum + 2) / 4) as u8);
                }
            }
        }
        all.push(small);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_core::Color;

    #[test]
    fn frames_have_a_border_of_their_own() {
        // Two frames of one colour each, beside each other in the image.
        let colors = [Color::RED, Color::BLUE];
        let image = Image::from_fn(20, 10, |x, _| colors[(x / 10) as usize]);
        let blocks = block(&image, None, &[[0, 0, 10, 10], [10, 0, 10, 10]], 2048);
        assert_eq!(blocks.len(), 1);
        let block = &blocks[0];
        for (mip, bytes) in block.color.iter().enumerate() {
            let width = (block.size[0] >> mip) as i32;
            for (cut, right) in block.cuts.iter().zip([[255, 0, 0, 255], [0, 0, 255, 255]]) {
                let [x, y, w, h] = cut.map(|n| n as i32 >> mip);
                // Up to one texel of the smallest mip around the frame.
                for (x, y) in [(x - 1, y), (x, y - 1), (x + w, y + h), (x + w / 2, y + h / 2)] {
                    let at = ((y * width + x) * 4) as usize;
                    assert_eq!(bytes[at..at + 4], right, "mip {mip} at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn many_frames_need_several_blocks() {
        let image = Image::new(64, 64);
        let frames: Vec<_> = (0..64).map(|i| [i % 8 * 8, i / 8 * 8, 8, 8]).collect();
        let blocks = block(&image, None, &frames, 128);
        assert_eq!(blocks.iter().map(|b| b.cuts.len()).sum::<usize>(), 64);
        assert!(blocks.len() > 1 && blocks.iter().all(|b| b.size[0] <= 128 && b.size[1] <= 128));
    }
}
