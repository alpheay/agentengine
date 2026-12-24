//! Measuring and breaking text. Texts rarely change from frame to frame, so the results are kept.
use agentengine_canvas::{Align, Canvas, Font, Fonts, TextOptions};
use agentengine_core::{Color, Result, Vec2};
use std::{
    collections::HashMap,
    hash::{BuildHasherDefault, Hasher},
    ops::Range,
    sync::Arc,
};

/// The fonts of an interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Faces {
    pub body: Font,
    pub heading: Font,
}
impl Faces {
    /// Inter and Space Grotesk, which are part of the engine. Both have the SIL Open Font License 1.1.
    pub fn bundled(fonts: &mut Fonts) -> Result<Self> {
        let body = include_bytes!("../../canvas/fonts/inter.ttf").as_slice();
        let heading = include_bytes!("../../canvas/fonts/space-grotesk.ttf").as_slice();
        Ok(Self { body: fonts.add(Arc::from(body), 0)?, heading: fonts.add(Arc::from(heading), 0)? })
    }
}

/// For keys that are hashes already.
#[derive(Default)]
pub(crate) struct Ready(u64);
impl Hasher for Ready {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        self.0 = hash(self.0, bytes);
    }
    fn write_u64(&mut self, key: u64) {
        self.0 = key;
    }
}
pub(crate) type Map<T> = HashMap<u64, T, BuildHasherDefault<Ready>>;

/// The same on every computer and in every run.
pub(crate) fn hash(start: u64, bytes: &[u8]) -> u64 {
    let mut state = start ^ 0x9e37_79b9_7f4a_7c15 ^ (bytes.len() as u64);
    let (words, rest) = bytes.as_chunks::<8>();
    let mut mix = |word: u64| {
        let wide = u128::from(state ^ word) * 0xd6e8_feb8_6659_fd93_u128;
        state = (wide as u64) ^ ((wide >> 64) as u64);
    };
    words.iter().for_each(|word| mix(u64::from_le_bytes(*word)));
    let mut last = [0; 8];
    last[..rest.len()].copy_from_slice(rest);
    mix(u64::from_le_bytes(last) ^ 0xa076_1d64_78bd_642f);
    mix(start);
    state
}

/// Lines as byte ranges, with their widths.
pub(crate) type Lines = Arc<[(Range<u32>, f32)]>;

#[derive(Default)]
pub(crate) struct Measure {
    widths: Map<f32>,
    lines: Map<Lines>,
    /// Ascent and descent.
    metrics: Vec<(Font, u16, [f32; 2])>,
}

fn key(font: Font, size: u16, text: &str) -> u64 {
    hash(u64::from(font.0) << 32 | u64::from(size), text.as_bytes())
}

impl Measure {
    /// Forget everything when much has gathered, for example by a text field.
    pub fn trim(&mut self) {
        if self.widths.len() > 16384 {
            self.widths.clear();
        }
        if self.lines.len() > 2048 {
            self.lines.clear();
        }
    }

    pub fn width(&mut self, fonts: &mut Fonts, font: Font, size: u16, text: &str) -> Result<f32> {
        if text.is_empty() {
            return Ok(0.);
        }
        let key = key(font, size, text);
        if let Some(width) = self.widths.get(&key) {
            return Ok(*width);
        }
        let width = fonts.get_string_size(font, text, Align::Left, -1., size)?.x;
        self.widths.insert(key, width);
        Ok(width)
    }

    pub fn metrics(&mut self, fonts: &Fonts, font: Font, size: u16) -> Result<[f32; 2]> {
        if let Some((_, _, metrics)) = self.metrics.iter().find(|(f, s, _)| (*f, *s) == (font, size)) {
            return Ok(*metrics);
        }
        let metrics = [fonts.get_ascent(font, size)?, fonts.get_descent(font, size)?];
        self.metrics.push((font, size, metrics));
        Ok(metrics)
    }
    pub fn height(&mut self, fonts: &Fonts, font: Font, size: u16) -> Result<f32> {
        self.metrics(fonts, font, size).map(|[up, down]| up + down)
    }

    /// Break text at words. With a width of 1 every word is a line of its own.
    pub fn lines(&mut self, fonts: &mut Fonts, font: Font, size: u16, text: &str, width: f32) -> Result<Lines> {
        let key = hash(key(font, size, text), &width.to_bits().to_le_bytes());
        if let Some(lines) = self.lines.get(&key) {
            return Ok(lines.clone());
        }
        let trim = if width > 1. { TextOptions::TRIM_END } else { 0 };
        let flags = TextOptions::MANDATORY | TextOptions::WORD | TextOptions::ADAPTIVE | trim;
        let lines: Lines = fonts
            .line_breaks(
                font,
                text,
                width.max(1.),
                size,
                if width > 1. { flags } else { flags & !TextOptions::ADAPTIVE },
            )?
            .iter()
            .map(|line| (line.bytes.start as u32..line.bytes.end as u32, line.width))
            .collect();
        self.lines.insert(key, lines.clone());
        Ok(lines)
    }

    /// The start of `text` that fits with an ellipsis behind it. `None` if all of it fits.
    pub fn cut(&mut self, fonts: &mut Fonts, font: Font, size: u16, text: &str, width: f32) -> Result<Option<usize>> {
        // Rounding to device pixels can take half a pixel away.
        if self.width(fonts, font, size, text)? <= width + 1. {
            return Ok(None);
        }
        let room = width - self.width(fonts, font, size, "…")?;
        let mut used = 0.;
        for glyph in fonts.shape(font, text, size)? {
            used += glyph.advance;
            if used > room {
                return Ok(Some(text[..glyph.cluster].trim_end().len()));
            }
        }
        Ok(Some(text.len()))
    }

    /// Where the cursor can stand in one line: byte offsets with their distance from the start.
    pub fn stops(&mut self, fonts: &mut Fonts, font: Font, size: u16, text: &str) -> Result<Vec<(u32, f32)>> {
        let mut stops = Vec::with_capacity(text.len() + 1);
        let mut x = 0.;
        for glyph in fonts.shape(font, text, size)? {
            if stops.last().is_none_or(|(at, _)| *at < glyph.cluster as u32) {
                stops.push((glyph.cluster as u32, x));
            }
            x += glyph.advance;
        }
        if stops.is_empty() {
            stops.push((0, 0.));
        }
        if !text.is_empty() {
            stops.push((text.len() as u32, x));
        }
        // A ligature covers several letters: give each a part of it.
        let mut whole = Vec::with_capacity(stops.len());
        for pair in stops.windows(2) {
            let [(from, left), (to, right)] = [pair[0], pair[1]];
            let inner: Vec<u32> = boundaries(&text[from as usize..to as usize]).map(|at| from + at as u32).collect();
            let share = (right - left) / inner.len().max(1) as f32;
            whole.extend(inner.iter().enumerate().map(|(i, at)| (*at, left + share * i as f32)));
        }
        whole.extend(stops.last().copied());
        Ok(whole)
    }
}

/// Where letters start, as a reader sees them: marks, joined emoji and flags stay together.
pub(crate) fn boundaries(text: &str) -> impl Iterator<Item = usize> + '_ {
    let mut before = None;
    let mut flags = 0;
    text.char_indices().filter_map(move |(at, c)| {
        let joined = before.is_some_and(|b| b == '\u{200d}' || (b == '\r' && c == '\n'));
        let flag = ('\u{1f1e6}'..='\u{1f1ff}').contains(&c);
        let mark = matches!(c as u32, 0x300..=0x36f | 0x483..=0x489 | 0x591..=0x5bd | 0x610..=0x61a | 0x64b..=0x65f
            | 0x93c | 0x941..=0x94d | 0xe31 | 0xe34..=0xe3a | 0xe47..=0xe4e | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff
            | 0x200d | 0x20d0..=0x20ff | 0x3099 | 0x309a | 0xfe00..=0xfe0f | 0xfe20..=0xfe2f | 0x1f3fb..=0x1f3ff
            | 0xe0020..=0xe007f | 0xe0100..=0xe01ef);
        let second = flag && flags % 2 == 1;
        flags = if flag { flags + 1 } else { 0 };
        before = Some(c);
        (at == 0 || !(joined || mark || second)).then_some(at)
    })
}

/// Text with an optional thickening and a dark edge. `at` is the start of the baseline.
pub(crate) fn draw(
    canvas: &mut Canvas,
    font: Font,
    size: u16,
    at: Vec2,
    text: &str,
    color: Color,
    strong: bool,
    edge: bool,
) {
    if edge {
        let dark = Color { r: 0., g: 0., b: 0., a: 0.5 * color.a };
        canvas.draw_string_outline(font, at + Vec2::new(0., 1.), text, Align::Left, -1., size, 8, dark);
    }
    if strong {
        // An outline of a sixteenth of the size is about the next heavier weight.
        canvas.draw_string_outline(font, at, text, Align::Left, -1., size, (size / 16).max(1), color);
    }
    canvas.draw_string(font, at, text, Align::Left, -1., size, color);
}

/// A part of a path from a label: `New Game!` becomes `new-game`.
pub(crate) fn slug(out: &mut String, label: &str) {
    let start = out.len();
    let mut gap = false;
    for c in label.chars() {
        if c.is_alphanumeric() || matches!(c, '_' | '.') {
            if gap && out.len() > start {
                out.push('-');
            }
            gap = false;
            out.extend(c.to_lowercase());
        } else if c != '\'' && c != '’' {
            gap = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_become_names_that_can_be_typed() {
        for (label, name) in [("New Game!", "new-game"), ("  Don't ", "dont"), ("Größe (cm)", "größe-cm"), ("…", "")]
        {
            let mut out = String::new();
            slug(&mut out, label);
            assert_eq!(out, name);
        }
    }

    #[test]
    fn marks_and_joined_signs_are_one_letter() {
        assert_eq!(boundaries("e\u{301}a").collect::<Vec<_>>(), [0, 3]);
        assert_eq!(boundaries("👩‍🚀x").collect::<Vec<_>>(), [0, 11]);
        assert_eq!(boundaries("🇩🇪🇫🇷").collect::<Vec<_>>(), [0, 8]);
    }

    #[test]
    fn hashes_differ_by_length_and_start() {
        assert_ne!(hash(1, b"ab"), hash(1, b"ab\0"));
        assert_ne!(hash(1, b"ab"), hash(2, b"ab"));
        assert_ne!(hash(0, b""), hash(1, b""));
    }
}
