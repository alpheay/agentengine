//! Textures: single images, arrays and atlases, with all their levels.
//!
//! Levels are averaged from the stored numbers without a conversion to linear
//! light, because the reference game does that and distant surfaces would look
//! different otherwise. Whether a shader reads the colours as sRGB is up to the
//! shader.
use crate::assets::Asset;
use crate::manifest::Kind;
use crate::recipe::{Compress, TextureSettings};
use crate::{blob, blocks, dds, svg};
use agentengine_core::{Fault, Rect2i, Result, Vec2i};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::io::Cursor;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// Four bytes per texel, not multiplied by alpha.
    Rgba8,
    /// Blocks of 4 x 4 texels in 16 bytes, also called DXT5. Only from files that have them.
    Bc3,
    /// Bumps in blocks of 16 bytes: only red and green.
    Bc5,
    /// Colors in blocks of 16 bytes.
    Bc7,
}

impl Format {
    /// Bytes of one row of texels or blocks, and the number of such rows.
    pub fn rows(self, width: u32, height: u32) -> (usize, usize) {
        match self {
            Self::Rgba8 => (width as usize * 4, height as usize),
            Self::Bc3 | Self::Bc5 | Self::Bc7 => (width.div_ceil(4) as usize * 16, height.div_ceil(4) as usize),
        }
    }

    pub(crate) fn size(self, width: u32, height: u32) -> usize {
        let (row, rows) = self.rows(width, height);
        row * rows
    }
}

/// The widest texture and the most layers that every graphics card we support
/// can hold.
pub(crate) const WIDEST: u32 = 16384;
const MOST_LAYERS: u32 = 2048;
/// From how many texels on an image inside a model is worth blocks. Smaller ones take less than 2 MB.
const LARGE: usize = 512 * 512;
/// The mean square by which its blocks may be off, of 255: a signal of 36 dB.
const WORST: u64 = 16;

/// Where an image went in an array or atlas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Region {
    pub layer: u32,
    /// In texels of the largest level.
    pub rect: Rect2i,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Texture {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub levels: u32,
    /// The images of an array or atlas by their asset path, in recipe order.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub regions: IndexMap<String, Region>,
    #[serde(skip)]
    data: Vec<u8>,
}

impl Texture {
    /// From RGBA8 texels, row by row from the upper left, with one level.
    pub fn new(width: u32, height: u32, texels: Vec<u8>) -> Result<Self> {
        Self::single(Format::Rgba8, width, height, 1, texels)
    }

    /// All bytes, ready for an upload in layer-major order: every level of the
    /// first layer from large to small, then the next layer.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn level_size(&self, level: u32) -> (u32, u32) {
        ((self.width >> level).max(1), (self.height >> level).max(1))
    }

    pub fn level(&self, layer: u32, level: u32) -> &[u8] {
        let size = |levels| (0..levels).map(|l| self.bytes(l)).sum::<usize>();
        let start = layer as usize * size(self.levels) + size(level);
        &self.data[start..start + self.bytes(level)]
    }

    fn bytes(&self, level: u32) -> usize {
        let (width, height) = self.level_size(level);
        self.format.size(width, height)
    }

    pub(crate) fn single(format: Format, width: u32, height: u32, levels: u32, data: Vec<u8>) -> Result<Self> {
        let texture = Self { format, width, height, layers: 1, levels, regions: IndexMap::new(), data };
        texture.checked()
    }

    fn checked(self) -> Result<Self> {
        let side = 1..=WIDEST;
        let most_levels = 1 + self.width.max(self.height).max(1).ilog2();
        if !side.contains(&self.width)
            || !side.contains(&self.height)
            || !(1..=MOST_LAYERS).contains(&self.layers)
            || !(1..=most_levels).contains(&self.levels)
        {
            return Err(Fault::new(format!(
                "a texture of {} x {} with {} layers and {} levels",
                self.width, self.height, self.layers, self.levels
            ))
            .fix(format!("export it again, with at most {WIDEST} x {WIDEST} texels")));
        }
        let fits = |region: &Region| {
            let (from, size) = (region.rect.position, region.rect.size);
            let inside = |from: i64, size: i64, all: u32| from >= 0 && size > 0 && from + size <= i64::from(all);
            region.layer < self.layers
                && inside(from.x(), size.x(), self.width)
                && inside(from.y(), size.y(), self.height)
        };
        if let Some((name, _)) = self.regions.iter().find(|(_, region)| !fits(region)) {
            return Err(Fault::new(format!("{name} lies outside the texture")).fix("cook the assets again"));
        }
        let size = self.layers as usize * (0..self.levels).map(|l| self.bytes(l)).sum::<usize>();
        if self.data.len() != size {
            return Err(Fault::new(format!("{} bytes of texels instead of {size}", self.data.len()))
                .fix("export the image again"));
        }
        Ok(self)
    }

    /// The same in blocks.
    fn compressed(self, compress: Compress) -> Result<Self> {
        let format = match compress {
            Compress::None => return Ok(self),
            Compress::Sky if self.width != self.height * 2 || self.width < 1024 || !self.height.is_multiple_of(4) => {
                return Ok(self);
            }
            Compress::Color | Compress::Sky => Format::Bc7,
            Compress::Normal => Format::Bc5,
        };
        if !self.width.is_multiple_of(4) || !self.height.is_multiple_of(4) {
            let cause = format!("{} x {} texels cannot be compressed in blocks of 4 x 4", self.width, self.height);
            return Err(Fault::new(cause).fix("give it sides that 4 divides, or leave out `compress` in assets.toml"));
        }
        let level = |level: u32| {
            let (width, height) = self.level_size(level);
            blocks::encode(format, width, height, self.level(0, level))
        };
        let data = (0..self.levels).flat_map(level).collect();
        Self { format, data, ..self }.checked()
    }

    /// The same in blocks, if it is large, its sides allow it, and it does not suffer: small patches of many flat
    /// colors do.
    pub(crate) fn compressed_if_good(self, compress: Compress) -> Result<Self> {
        let texels = self.width as usize * self.height as usize;
        let fits = texels >= LARGE && self.width.is_multiple_of(4) && self.height.is_multiple_of(4);
        if compress == Compress::None || !fits {
            return Ok(self);
        }
        let blocks = self.clone().compressed(compress)?;
        let kept = if compress == Compress::Normal { 2 } else { 4 };
        let shown = blocks.rgba(0, 0);
        let rows = self.level(0, 0).as_chunks::<4>().0.iter().zip(shown.as_chunks::<4>().0);
        let off = |(a, b): (&[u8; 4], &[u8; 4])| (0..kept).map(|i| u64::from(a[i].abs_diff(b[i])).pow(2)).sum::<u64>();
        let sum: u64 = rows.map(off).sum();
        Ok(if sum <= WORST * (texels * kept) as u64 { blocks } else { self })
    }

    /// A level as RGBA8, whatever its format is.
    pub fn rgba(&self, layer: u32, level: u32) -> Vec<u8> {
        let (width, height) = self.level_size(level);
        blocks::decode(self.format, width, height, self.level(layer, level))
    }

    pub(crate) fn encode(mut self) -> Result<Vec<u8>> {
        let data = std::mem::take(&mut self.data);
        blob::pack(&self, data)
    }
}

impl Asset for Texture {
    const KIND: Kind = Kind::Texture;

    fn decode(_path: &str, bytes: &[u8]) -> Result<Self> {
        let (mut texture, data): (Self, _) = blob::unpack(bytes)?;
        texture.data = data;
        texture.checked()
    }
}

/// One image file with its levels.
pub(crate) fn cook(name: &str, bytes: &[u8], settings: &TextureSettings) -> Result<Texture> {
    if name.ends_with(".dds") {
        return dds::read(bytes);
    }
    let (width, height, mut data) = pixels(name, bytes, settings)?;
    if settings.alpha_border {
        spread_colour(width, height, &mut data);
    }
    let levels = if settings.mipmaps { add_levels(width, height, &mut data) } else { 1 };
    let picture = Texture::single(Format::Rgba8, width, height, levels, data)?;
    picture.compressed(settings.compress)
}

/// A picture file as it is, for tools that measure it or show it: width, height and RGBA with 8 bits, row by row from the
/// top.
pub fn picture(name: &str, bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    pixels(name, bytes, &TextureSettings::default())
}

fn pixels(name: &str, bytes: &[u8], settings: &TextureSettings) -> Result<(u32, u32, Vec<u8>)> {
    if name.ends_with(".svg") {
        return svg::draw(bytes, settings.scale);
    }
    let bad = |e: String| Fault::new(e).fix("export the image again");
    let mut reader =
        image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|e| bad(e.to_string()))?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(WIDEST), Some(WIDEST));
    limits.max_alloc = Some(4 * u64::from(WIDEST) * u64::from(WIDEST));
    reader.limits(limits);
    let image = reader.decode().map_err(|e| bad(e.to_string()))?;
    if image.color().bytes_per_pixel() / image.color().channel_count() != 1 {
        return Err(Fault::new(format!("{:?} has more than 8 bits per channel", image.color()))
            .fix("save it with 8 bits per channel"));
    }
    let image = image.into_rgba8();
    Ok((image.width(), image.height(), image.into_raw()))
}

/// Give each nearly transparent texel the colour of the closest visible one
/// within four texels. The first in reading order wins a tie.
fn spread_colour(width: u32, height: u32, data: &mut [u8]) {
    const RADIUS: usize = 4;
    const VISIBLE: u8 = 20;
    if data.as_chunks::<4>().0.iter().all(|p| p[3] >= VISIBLE) {
        return;
    }
    let source = data.to_vec();
    let (width, height) = (width as usize, height as usize);
    for y in 0..height {
        for x in 0..width {
            let at = (y * width + x) * 4;
            if source[at + 3] >= VISIBLE {
                continue;
            }
            let mut best = usize::MAX;
            for v in y.saturating_sub(RADIUS)..=(y + RADIUS).min(height - 1) {
                for u in x.saturating_sub(RADIUS)..=(x + RADIUS).min(width - 1) {
                    let distance = x.abs_diff(u).pow(2) + y.abs_diff(v).pow(2);
                    let from = (v * width + u) * 4;
                    if distance < best && source[from + 3] >= VISIBLE {
                        best = distance;
                        data[at..at + 3].copy_from_slice(&source[from..from + 3]);
                    }
                }
            }
        }
    }
}

/// Append levels of an RGBA8 picture down to a single texel. Returns how many there are now.
pub fn add_levels(width: u32, height: u32, data: &mut Vec<u8>) -> u32 {
    let (mut w, mut h, mut start, mut levels) = (width as usize, height as usize, 0, 1);
    while w > 1 || h > 1 {
        let level = halve(w, h, &data[start..]);
        start = data.len();
        data.extend(level);
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
        levels += 1;
    }
    levels
}

/// Average 2 x 2 texels, rounding halves up. The last row or column of an odd
/// size is left out.
fn halve(w: usize, h: usize, source: &[u8]) -> Vec<u8> {
    let right = if w == 1 { 0 } else { 4 };
    let down = if h == 1 { 0 } else { w * 4 };
    let mut out = Vec::with_capacity((w / 2).max(1) * (h / 2).max(1) * 4);
    for y in 0..(h / 2).max(1) {
        for x in 0..(w / 2).max(1) {
            let at = y * 2 * w * 4 + x * 8;
            for c in at..at + 4 {
                let sum = u16::from(source[c])
                    + u16::from(source[c + right])
                    + u16::from(source[c + down])
                    + u16::from(source[c + right + down]);
                out.push(((sum + 2) / 4) as u8);
            }
        }
    }
    out
}

/// Stack images of one size into the layers of one texture.
pub(crate) fn stack(images: Vec<(String, Texture)>) -> Result<Texture> {
    let Some((_, first)) = images.first() else {
        return Err(Fault::new("an array without layers"));
    };
    let shape = |t: &Texture| (t.format, t.width, t.height, t.levels);
    if let Some((name, odd)) = images.iter().find(|(_, t)| shape(t) != shape(first)) {
        return Err(Fault::new(format!(
            "{name} is {} x {} with {} levels, the first layer {} x {} with {}",
            odd.width, odd.height, odd.levels, first.width, first.height, first.levels
        ))
        .fix("give all layers one size and the same settings"));
    }
    let mut array =
        Texture { layers: images.len() as u32, regions: IndexMap::new(), data: Vec::new(), ..first.clone() };
    let rect = Rect2i { position: Vec2i::ZERO, size: Vec2i::new(first.width as i32, first.height as i32) };
    for (layer, (name, image)) in images.into_iter().enumerate() {
        array.regions.insert(name, Region { layer: layer as u32, rect });
        array.data.extend(image.data);
    }
    array.checked()
}

/// Place images of any size on one sheet.
///
/// Every level of the sheet holds the same texels as that level of the image
/// alone, with its edge texels repeated around it, so neighbours never bleed
/// into each other. That limits the levels to those at which every image still
/// starts and ends on a whole texel.
pub(crate) fn atlas(images: Vec<(String, Texture)>) -> Result<Texture> {
    const WIDEST_SHEET: u32 = 4096;
    let levels =
        images.iter().map(|(_, t)| t.levels.min(1 + t.width.trailing_zeros()).min(1 + t.height.trailing_zeros())).min();
    let Some(levels) = levels else {
        return Err(Fault::new("an atlas without images"));
    };
    if let Some((name, _)) = images.iter().find(|(_, t)| t.format != Format::Rgba8) {
        return Err(Fault::new(format!("{name} is block compressed")).fix("leave it out of the atlas"));
    }
    // One texel of border in the smallest level.
    let border = 1 << (levels - 1);
    let cell = |t: &Texture| (t.width + 2 * border, t.height + 2 * border);
    let area: u64 = images.iter().map(|(_, t)| u64::from(cell(t).0) * u64::from(cell(t).1)).sum();
    let widest = images.iter().map(|(_, t)| cell(t).0).max().unwrap_or(0);
    let width = ((area as f64).sqrt() as u32).max(widest).next_power_of_two();

    // Shelves of falling height. Names break ties, for the same result everywhere.
    let mut order: Vec<usize> = (0..images.len()).collect();
    order.sort_by_key(|i| (std::cmp::Reverse(images[*i].1.height), &images[*i].0));
    let mut corners = vec![(0, 0); images.len()];
    let (mut x, mut y, mut shelf) = (0, 0, 0);
    for i in order {
        let (w, h) = cell(&images[i].1);
        if x + w > width {
            (x, y, shelf) = (0, y + shelf, 0);
        }
        corners[i] = (x + border, y + border);
        x += w;
        shelf = shelf.max(h);
    }
    let height = (y + shelf).next_multiple_of(border);
    if width > WIDEST_SHEET || height > WIDEST_SHEET {
        return Err(Fault::new(format!("the atlas would be {width} x {height}, more than {WIDEST_SHEET}"))
            .fix("split it, or use an array"));
    }

    let mut sheet =
        Texture { format: Format::Rgba8, width, height, layers: 1, levels, regions: IndexMap::new(), data: Vec::new() };
    for level in 0..levels {
        let (sheet_width, sheet_height) = sheet.level_size(level);
        let mut texels = vec![0; Format::Rgba8.size(sheet_width, sheet_height)];
        for ((_, image), (left, top)) in images.iter().zip(&corners) {
            let source = image.level(0, level);
            let (w, h) = image.level_size(level);
            let edge = border >> level;
            for v in 0..h + 2 * edge {
                let row = (v.saturating_sub(edge).min(h - 1) * w) as usize * 4;
                let mut to = (((top >> level) - edge + v) * sheet_width + (left >> level) - edge) as usize * 4;
                for u in 0..w + 2 * edge {
                    let from = row + u.saturating_sub(edge).min(w - 1) as usize * 4;
                    texels[to..to + 4].copy_from_slice(&source[from..from + 4]);
                    to += 4;
                }
            }
        }
        sheet.data.extend(texels);
    }
    for ((name, image), (left, top)) in images.into_iter().zip(corners) {
        let rect = Rect2i {
            position: Vec2i::new(left as i32, top as i32),
            size: Vec2i::new(image.width as i32, image.height as i32),
        };
        sheet.regions.insert(name, Region { layer: 0, rect });
    }
    sheet.checked()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(width: u32, height: u32, shade: u8) -> Texture {
        let mut data: Vec<u8> = (0..width * height).flat_map(|i| [shade, i as u8, (i / width) as u8, 255]).collect();
        let levels = add_levels(width, height, &mut data);
        Texture::single(Format::Rgba8, width, height, levels, data).unwrap()
    }

    #[test]
    fn odd_sizes_drop_the_last_row() {
        let texture = flat(5, 3, 9);
        assert_eq!((0..texture.levels).map(|l| texture.level_size(l)).collect::<Vec<_>>(), [(5, 3), (2, 1), (1, 1)]);
        // Green counts texels: (0 + 1 + 5 + 6 + 2) / 4, then (2 + 3 + 7 + 8 + 2) / 4.
        assert_eq!(texture.level(0, 1), [9, 3, 1, 255, 9, 5, 1, 255]);
    }

    #[test]
    fn colour_spreads_from_the_closest_visible_texel() {
        let mut data = vec![0; 7 * 4];
        data[..4].copy_from_slice(&[10, 20, 30, 255]);
        data[24..].copy_from_slice(&[40, 50, 60, 20]);
        spread_colour(7, 1, &mut data);
        let reds: Vec<u8> = data.chunks_exact(4).map(|p| p[0]).collect();
        assert_eq!(reds, [10, 10, 10, 10, 40, 40, 40]);
        assert_eq!(data[7], 0, "alpha stays");
    }

    #[test]
    fn arrays_need_one_size() {
        let array = stack(vec![("a".into(), flat(8, 8, 1)), ("b".into(), flat(8, 8, 2))]).unwrap();
        assert_eq!((array.layers, array.level(1, 2)), (2, flat(8, 8, 2).level(0, 2)));
        let fault = stack(vec![("a".into(), flat(8, 8, 1)), ("b".into(), flat(8, 4, 2))]).unwrap_err();
        assert!(fault.cause.starts_with("b is 8 x 4"), "{fault}");
    }

    #[test]
    fn atlas_levels_equal_those_of_each_image() {
        let images: Vec<(String, Texture)> = [(16, 16), (32, 8), (8, 24), (16, 16)]
            .iter()
            .enumerate()
            .map(|(i, (w, h))| (format!("{i}.png"), flat(*w, *h, 10 + i as u8)))
            .collect();
        let sheet = atlas(images.clone()).unwrap();
        assert_eq!(sheet.levels, 4);
        for (name, image) in &images {
            let rect = sheet.regions[name].rect;
            for level in 0..sheet.levels {
                let (w, h) = image.level_size(level);
                let sheet_width = sheet.level_size(level).0 as i64;
                // One texel beyond every edge repeats the edge.
                for v in -1..=h as i64 {
                    for u in -1..=w as i64 {
                        let at = (((rect.position.y() >> level) + v) * sheet_width + (rect.position.x() >> level) + u)
                            as usize
                            * 4;
                        let from = (v.clamp(0, h as i64 - 1) * w as i64 + u.clamp(0, w as i64 - 1)) as usize * 4;
                        assert_eq!(
                            sheet.level(0, level)[at..at + 4],
                            image.level(0, level)[from..from + 4],
                            "{name} level {level} at {u}, {v}"
                        );
                    }
                }
            }
        }
    }
}
