//! Puts pictures side by side, each with its name.
use crate::problem::{Problem, Result};
use agentengine_core::sheet::{Grid, tokens};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

/// The letters from space to `~`, each in the middle of a cell, drawn once from the font of the engine.
const LETTERS: &[u8] = include_bytes!("letters.png");
const LETTER: usize = 20;
const LABEL: u32 = 26;
const GAP: u32 = 8;
const BACK: [u8; 3] = [24, 26, 32];

pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// Red, green and blue.
    pub pixels: Vec<u8>,
}

impl Picture {
    pub fn read(file: &Path) -> Result<Self> {
        let bytes = fs::read(file).map_err(|e| Problem::file(file, &e))?;
        let wrong = |cause: String| {
            let mut problem = Problem::no(cause);
            problem.place = file.display().to_string();
            problem
        };
        if bytes.starts_with(b"\x89PNG") {
            return Self::from_png(&bytes).map_err(|e| wrong(e.to_string()));
        }
        let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
        let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
        let pixels = decoder.decode().map_err(|e| wrong(format!("{e:?}")))?;
        let (width, height) = decoder.dimensions().ok_or_else(|| wrong("it has no size".into()))?;
        Ok(Self { width, height, pixels })
    }

    fn from_png(bytes: &[u8]) -> std::result::Result<Self, png::DecodingError> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info()?;
        let mut data = vec![0; reader.output_buffer_size().unwrap_or(0)];
        let info = reader.next_frame(&mut data)?;
        let samples = info.color_type.samples();
        // A grey one has one value for all three.
        let color = |pixel: &[u8]| if samples < 3 { [pixel[0]; 3] } else { [pixel[0], pixel[1], pixel[2]] };
        let pixels = data[..info.buffer_size()].chunks_exact(samples).flat_map(color).collect();
        Ok(Self { width: info.width as usize, height: info.height as usize, pixels })
    }

    /// The picture as large as it fits into a place of this size, with nothing cut off.
    fn whole(&self, width: usize, height: usize) -> Vec<u8> {
        let scale = (width as f64 / self.width as f64).min(height as f64 / self.height as f64);
        let side = |all: usize, most: usize| ((all as f64 * scale).round() as usize).clamp(1, most);
        let (wide, high) = (side(self.width, width), side(self.height, height));
        let (left, top) = ((width - wide) / 2, (height - high) / 2);
        let mut out = BACK.repeat(width * height);
        for (row, line) in self.scaled(wide, high).chunks_exact(wide * 3).enumerate() {
            let at = ((top + row) * width + left) * 3;
            out[at..at + line.len()].copy_from_slice(line);
        }
        out
    }

    /// Fill a place of this size with the middle of the picture. Every pixel is the mean of what it covers.
    fn scaled(&self, width: usize, height: usize) -> Vec<u8> {
        let scale = (self.width as f64 / width as f64).min(self.height as f64 / height as f64);
        let start = |all: usize, part: usize| (all as f64 - part as f64 * scale) * 0.5;
        let (left, top) = (start(self.width, width), start(self.height, height));
        let span = |from: f64, at: usize, all: usize| {
            let first = (from + at as f64 * scale) as usize;
            let last = (from + (at + 1) as f64 * scale).ceil() as usize;
            first.min(all - 1)..last.clamp(first.min(all - 1) + 1, all)
        };
        let mut out = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0_u32; 4];
                for row in span(top, y, self.height) {
                    for column in span(left, x, self.width) {
                        let at = (row * self.width + column) * 3;
                        for (sum, value) in sum.iter_mut().zip(&self.pixels[at..at + 3]) {
                            *sum += u32::from(*value);
                        }
                        sum[3] += 1;
                    }
                }
                out.extend(sum[..3].iter().map(|value| (value / sum[3].max(1)) as u8));
            }
        }
        out
    }

    pub fn write(&self, file: &Path) -> Result<()> {
        fs::write(file, self.png()?).map_err(|e| Problem::file(file, &e))
    }

    fn png(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let written = encoder.write_header().and_then(|mut writer| writer.write_image_data(&self.pixels));
        written.map_err(|e| Problem::no(e.to_string()))?;
        Ok(bytes)
    }

    /// As a PNG of no more than so many bytes, for which it gets smaller if that is needed.
    pub fn bytes(&self, most: usize) -> Result<Vec<u8>> {
        let mut bytes = self.png()?;
        let mut size = [self.width, self.height];
        while bytes.len() > most && size[0].min(size[1]) > 16 {
            size = size.map(|side| side * 4 / 5);
            let [width, height] = size;
            bytes = Self { width, height, pixels: self.whole(width, height) }.png()?;
        }
        Ok(bytes)
    }
}

/// How large a picture is, without reading all of it.
pub fn size(file: &Path) -> Option<[u32; 2]> {
    let mut start = [0; 24];
    fs::File::open(file).and_then(|mut file| file.read_exact(&mut start)).ok()?;
    let side = |at: usize| start[at..].first_chunk::<4>().map(|side| u32::from_be_bytes(*side));
    start.starts_with(b"\x89PNG").then(|| Some([side(16)?, side(20)?])).flatten()
}
/// The path of a picture with what stands behind it.
pub fn named(file: &Path) -> String {
    format!("{}{}", file.display(), size(file).map(cost).unwrap_or_default())
}
/// What stands behind the path of a picture: how large it is, and what a model pays to look at it.
pub fn cost([width, height]: [u32; 2]) -> String {
    format!(" ({width}x{height}, ~{} tokens)", tokens([width, height]))
}

/// The colour of a picture that shows nothing else, such as `#000000`.
pub fn plain(file: &Path) -> Option<String> {
    let bytes = fs::read(file).ok()?;
    let side = |at: usize| Some(u32::from_be_bytes(*bytes.get(at..)?.first_chunk::<4>()?) as usize);
    // One with anything in it is a hundred times larger, and does not have to be read.
    if bytes.len() > 4096 + side(16)? * side(20)? / 25 {
        return None;
    }
    let picture = Picture::from_png(&bytes).ok()?;
    let first = picture.pixels.first_chunk::<3>()?;
    let same = picture.pixels.chunks_exact(3).all(|pixel| pixel == first);
    same.then(|| format!("#{:02x}{:02x}{:02x}", first[0], first[1], first[2]))
}

/// The pictures in rows, as large as a model can see so many of them. They fill their places, or are there as a `whole`.
pub fn sheet(pictures: &[(&str, PathBuf)], whole: bool) -> Result<Picture> {
    let all: Vec<Picture> = pictures.iter().map(|(_, file)| Picture::read(file)).collect::<Result<_>>()?;
    // The shape that most have.
    let mut shapes: Vec<[usize; 2]> = all.iter().map(|one| [one.width, one.height]).collect();
    shapes.sort_by_key(|[width, height]| width * 1000 / height.max(&1));
    let shape = shapes.get(shapes.len() / 2).copied().unwrap_or([1280, 720]).map(|side| side as f64);
    let grid = Grid::new(all.len(), shape, 1., GAP, LABEL);
    let [wide, high] = grid.size(all.len(), GAP, LABEL).map(|side| side as usize);
    let ([width, height], columns) = (grid.cell.map(|side| side as usize), grid.columns);
    let (gap, label) = (GAP as usize, LABEL as usize);
    let mut sheet = Picture { width: wide, height: high, pixels: BACK.repeat(wide * high) };
    let letters = Letters::read()?;
    for (i, ((name, _), picture)) in pictures.iter().zip(&all).enumerate() {
        let (left, top) = (gap + i % columns * (width + gap), gap + i / columns * (height + label + gap));
        let picture = if whole { picture.whole(width, height) } else { picture.scaled(width, height) };
        for (row, line) in picture.chunks_exact(width * 3).enumerate() {
            let at = ((top + row) * wide + left) * 3;
            sheet.pixels[at..at + line.len()].copy_from_slice(line);
        }
        letters.write(&mut sheet, name, left + 2, top + height + 2, width);
    }
    Ok(sheet)
}

/// How much of each pixel a letter covers.
struct Letters {
    width: usize,
    height: usize,
    cover: Vec<u8>,
}

impl Letters {
    fn read() -> Result<Self> {
        let wrong = |e: png::DecodingError| Problem::no(format!("letters.png: {e}"));
        let mut reader = png::Decoder::new(std::io::Cursor::new(LETTERS)).read_info().map_err(wrong)?;
        let mut cover = vec![0; reader.output_buffer_size().unwrap_or(0)];
        let info = reader.next_frame(&mut cover).map_err(wrong)?;
        Ok(Self { width: info.width as usize, height: info.height as usize, cover })
    }

    /// The columns of a letter that are not empty.
    fn columns(&self, letter: char) -> (usize, usize) {
        let index = (letter as usize).checked_sub(32).filter(|index| *index < 95).unwrap_or(31);
        let start = index * LETTER;
        let inked = |x: &usize| (0..self.height).any(|y| self.cover[y * self.width + x] > 24);
        let columns = || start..start + LETTER;
        match (columns().find(inked), columns().rev().find(inked)) {
            (Some(first), Some(last)) => (first, last + 1),
            _ => (start, start + 5),
        }
    }

    fn write(&self, sheet: &mut Picture, text: &str, mut left: usize, top: usize, most: usize) {
        let end = left + most;
        for letter in text.chars() {
            let (first, last) = self.columns(letter);
            if left + last - first > end {
                return;
            }
            for y in 0..self.height {
                for x in first..last {
                    let cover = u32::from(self.cover[y * self.width + x]);
                    let at = ((top + y) * sheet.width + left + x - first) * 3;
                    for value in &mut sheet.pixels[at..at + 3] {
                        *value = ((u32::from(*value) * (255 - cover) + 235 * cover) / 255) as u8;
                    }
                }
            }
            left += last - first + 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fills_its_place() {
        // Two columns, black and white, twice as high as the place is.
        let picture = Picture { width: 2, height: 4, pixels: [[0; 3], [255; 3]].concat().repeat(4) };
        assert_eq!(picture.scaled(2, 2), [[0; 3], [255; 3]].concat().repeat(2));
        assert_eq!(picture.scaled(1, 1), [127; 3]);
        // Larger than it is.
        assert_eq!(picture.scaled(4, 4)[..12], [[0; 6], [255; 6]].concat());
    }

    #[test]
    fn a_wide_picture_is_there_as_a_whole() {
        let picture = Picture { width: 4, height: 1, pixels: vec![200; 12] };
        let line = |value: u8| vec![value; 12];
        assert_eq!(picture.whole(4, 3), [BACK.repeat(4), line(200), BACK.repeat(4)].concat());
    }

    #[test]
    fn a_picture_of_one_colour_is_noticed() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.png");
        let mut picture = Picture { width: 640, height: 360, pixels: [11, 14, 20].repeat(640 * 360) };
        picture.write(&file).unwrap();
        assert_eq!(plain(&file).as_deref(), Some("#0b0e14"));
        picture.pixels[3000] = 255;
        picture.write(&file).unwrap();
        assert_eq!(plain(&file), None);
        let read = Picture::read(&file).unwrap();
        assert!((read.width, read.height) == (640, 360) && read.pixels == picture.pixels);
    }

    #[test]
    fn names_can_be_read() {
        let letters = Letters::read().unwrap();
        const LABEL: usize = super::LABEL as usize;
        let mut sheet = Picture { width: 200, height: LABEL, pixels: BACK.repeat(200 * LABEL) };
        letters.write(&mut sheet, "feel/i", 0, 0, 200);
        let light = |x: usize| (0..LABEL).any(|y| sheet.pixels[(y * 200 + x) * 3] > 150);
        // The strokes of six letters, and nothing behind them.
        assert!((0..60).filter(|x| light(*x)).count() > 15 && !(60..200).any(light));
        assert!(letters.columns('l').1 - letters.columns('l').0 < letters.columns('w').1 - letters.columns('w').0);
    }
}
