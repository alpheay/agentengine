//! Horizontal text layout and a paged, incremental coverage atlas.
use super::{geometry::corners, *};
use agentengine_core::{Fault, Result};
use freetype::{Library, RenderMode, StrokerLineCap, StrokerLineJoin, face::LoadFlag};
use harfbuzz_rs as hb;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use unicode_linebreak::{BreakClass, BreakOpportunity, break_property, linebreaks};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextOptions {
    /// TextServer line-break bits. Default is mandatory and word boundaries.
    pub breaks: u32,
    /// Zero inherits the viewport's oversampling.
    pub oversampling: f32,
}
impl TextOptions {
    pub const MANDATORY: u32 = 1;
    pub const WORD: u32 = 2;
    pub const GRAPHEME: u32 = 4;
    pub const ADAPTIVE: u32 = 8;
    pub const TRIM_INDENT: u32 = 32;
    pub const TRIM_START: u32 = 64;
    pub const TRIM_END: u32 = 128;
}
impl Default for TextOptions {
    fn default() -> Self {
        Self { breaks: 3, oversampling: 0. }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub font: Font,
    pub id: u32,
    /// Byte offset in the supplied UTF-8 string.
    pub cluster: usize,
    pub advance: f32,
    pub offset: Vec2,
}
#[derive(Clone, Debug)]
pub struct Line {
    pub bytes: Range<usize>,
    pub glyphs: Range<usize>,
    pub width: f32,
}
struct Face {
    ft: freetype::Face<Arc<[u8]>>,
    hb: hb::Owned<hb::Font<'static>>,
    adjustments: HashMap<(u16, u32), i32>,
}
fn ft_error(e: freetype::Error) -> Fault {
    Fault::new(format!("FreeType: {e}")).fix("Check the font file, face index and size")
}
impl Face {
    fn metrics(&self, size: u16) -> Result<Vec2> {
        self.ft.set_pixel_sizes(0, size as u32).map_err(ft_error)?;
        let m = self.ft.size_metrics().ok_or_else(|| Fault::new("missing font metrics"))?;
        Ok(Vec2::new(m.ascender as f32, -(m.descender as f32)) / 64.)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    level: u32,
    font: Font,
    id: u32,
    size64: u32,
    shift: u8,
    outline: u16,
}
#[derive(Clone, Copy)]
struct Slot {
    page: usize,
    offset: Vec2,
    uv: Rect2,
    size: Vec2,
}
/// A single-channel R8 page. Upload the dirty pixel rectangles before drawing,
/// then clear the list. UVs stay valid when a new page is added.
pub struct Atlas {
    pub level: u32,
    pub side: usize,
    pub pixels: Vec<u8>,
    pub dirty: Vec<Rect2>,
    x: usize,
    y: usize,
    row: usize,
}
pub const ATLAS_SIDE: usize = 1024;
impl Atlas {
    fn new(level: u32) -> Self {
        let side = ATLAS_SIDE;
        Self {
            side,
            level,
            pixels: {
                let mut p = vec![0; side * side];
                p[0] = 255;
                p
            },
            dirty: Vec::new(),
            x: 3,
            y: 1,
            row: 0,
        }
    }
    fn put(&mut self, b: &freetype::Bitmap) -> Option<Rect2> {
        let (w, h) = (b.width() as usize, b.rows() as usize);
        if w + 2 > self.side {
            return None;
        }
        if self.x + w + 1 > self.side {
            self.x = 1;
            self.y += self.row;
            self.row = 0;
        }
        if self.y + h + 1 > self.side {
            return None;
        }
        let pitch = b.pitch().unsigned_abs() as usize;
        for i in 0..h {
            let y = if b.pitch() < 0 { h - i - 1 } else { i };
            let dst = (self.y + i) * self.side + self.x;
            self.pixels[dst..dst + w].copy_from_slice(&b.buffer()[pitch * y..pitch * y + w]);
        }
        let pos = Vec2::new(self.x as f32, self.y as f32);
        let size = Vec2::new(w as f32, h as f32);
        self.dirty.push(Rect2 { position: pos - Vec2::ONE, size: size + Vec2::splat(2.) });
        self.x += w + 2;
        self.row = self.row.max(h + 2);
        Some(Rect2 { position: pos / self.side as f64, size: size / self.side as f64 })
    }
}

type System = Arc<dyn Fn(char) -> Option<(PathBuf, u32)> + Send + Sync>;
const SYMBOLS: Font = Font(0);
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Assign IDs once, then clone the book into each worker.
#[derive(Clone, Default)]
pub struct FontBook {
    faces: Vec<(Arc<[u8]>, u32)>,
    system: Option<System>,
}
impl FontBook {
    pub fn system_fallback(&mut self, f: impl Fn(char) -> Option<(PathBuf, u32)> + Send + Sync + 'static) {
        self.system = Some(Arc::new(f))
    }
    pub fn load(&mut self, path: impl AsRef<Path>, index: u32) -> Result<Font> {
        let bytes = std::fs::read(path.as_ref())
            .map_err(Fault::from)
            .map_err(|e| e.at(path.as_ref().display().to_string(), 0))?;
        self.add(bytes.into(), index)
    }
    pub fn add(&mut self, bytes: Arc<[u8]>, index: u32) -> Result<Font> {
        let id = u16::try_from(self.faces.len() + 1).map_err(|_| Fault::new("too many fonts"))?;
        self.faces.push((bytes, index));
        Ok(Font(id))
    }
    pub fn build(&self) -> Result<Fonts> {
        let mut f = Fonts::new()?;
        for (data, index) in &self.faces {
            f.add(data.clone(), *index)?;
        }
        f.system = self.system.clone();
        Ok(f)
    }
}
/// A copy without the atlas gutter. Offset is relative to the baseline.
pub struct GlyphBitmap {
    pub coverage: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub offset: Vec2,
    pub advance: f32,
}
pub struct Fonts {
    library: Library,
    faces: Vec<Face>,
    system: Option<System>,
    resolved: HashMap<char, Font>,
    paths: HashMap<(PathBuf, u32), Font>,
    cache: cache::Shapes,
    generation: u64,
    scale: u32,
    buffer: Option<hb::UnicodeBuffer>,
    glyphs: Vec<Glyph>,
    lines: Vec<Line>,
    rtl_runs: Vec<Range<usize>>,
    slots: HashMap<Key, Option<Slot>>,
    pub atlases: Vec<Atlas>,
}
// SAFETY: FreeType's handles are raw pointers, but a library may be used by any thread as long as
// only one at a time does so. `Fonts` owns its library, all faces made from it and the buffer of
// HarfBuzz, hands out none of them, and every use needs the `Fonts` itself. It is not `Sync`.
#[allow(unsafe_code)]
unsafe impl Send for Fonts {}
/// The other fields must be able to move by themselves.
const _: () = {
    const fn moves<T: Send>() {}
    moves::<Option<System>>();
    moves::<HashMap<char, Font>>();
    moves::<HashMap<(PathBuf, u32), Font>>();
    moves::<cache::Shapes>();
    moves::<(Vec<Glyph>, Vec<Line>, Vec<Range<usize>>)>();
    moves::<(HashMap<Key, Option<Slot>>, Vec<Atlas>)>();
};
impl Fonts {
    pub fn new() -> Result<Self> {
        let mut fonts = Self {
            library: Library::init().map_err(ft_error)?,
            faces: Vec::new(),
            system: None,
            resolved: HashMap::new(),
            paths: HashMap::new(),
            cache: cache::Shapes::default(),
            generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed),
            scale: 0,
            buffer: None,
            glyphs: Vec::new(),
            lines: Vec::new(),
            rtl_runs: Vec::new(),
            slots: HashMap::new(),
            atlases: Vec::new(),
        };
        fonts.add(Arc::from(include_bytes!("../assets/symbols.ttf").as_slice()), 0)?;
        Ok(fonts)
    }
    pub fn load(&mut self, path: impl AsRef<Path>, index: u32) -> Result<Font> {
        let path = path.as_ref();
        std::fs::read(path)
            .map_err(Fault::from)
            .and_then(|data| self.add(data.into(), index))
            .map_err(|e| e.at(path.display().to_string(), 0))
    }
    pub fn add(&mut self, data: Arc<[u8]>, index: u32) -> Result<Font> {
        let font = Font(u16::try_from(self.faces.len()).map_err(|_| Fault::new("too many fonts"))?);
        let ft = self.library.new_memory_face2(data.clone(), index as isize).map_err(ft_error)?;
        let blob = hb::Blob::with_bytes_owned(data, |b| b.as_ref());
        let hb = hb::Font::new(hb::Face::new(blob, index));
        self.faces.push(Face { ft, hb, adjustments: HashMap::new() });
        Ok(font)
    }
    /// A change invalidates every previously uploaded layer and its geometry.
    pub fn generation(&self) -> u64 {
        self.generation
    }
    /// Drop unused scales before a group of canvases is tessellated. Call
    /// explicitly if multiple canvases use different oversampling overrides.
    pub fn begin_frame(&mut self, scale: f32, canvases: &[&Canvas]) {
        let level = quantize(scale);
        let active = |candidate| {
            candidate == level
                || canvases.iter().any(|canvas| {
                    canvas.commands.iter().any(|cmd| match cmd {
                        Draw::Text { options, .. } => {
                            options.oversampling > 0. && quantize(options.oversampling) == candidate
                        }
                        _ => false,
                    })
                })
        };
        if self.atlases.iter().any(|p| !active(p.level)) {
            let mut remap = Vec::with_capacity(self.atlases.len());
            let mut next = 0;
            self.atlases.retain(|page| {
                remap.push(next);
                let keep = active(page.level);
                next += usize::from(keep);
                keep
            });
            self.slots.retain(|key, slot| {
                if !active(key.level) {
                    return false;
                }
                if let Some(glyph) = slot {
                    glyph.page = remap[glyph.page]
                }
                true
            });
            self.generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        } else if self.scale != level {
            self.slots.retain(|key, _| active(key.level));
        }
        self.scale = level;
    }
    pub(super) fn prepare(&mut self, scale: f32, canvases: &[&Canvas]) {
        if self.scale != quantize(scale) {
            self.begin_frame(scale, canvases)
        }
    }
    pub fn shape_cache_stats(&self) -> (usize, u64) {
        (self.cache.len(), self.cache.hits)
    }
    fn face(&self, f: Font) -> Result<&Face> {
        self.faces.get(f.0 as usize).ok_or_else(|| Fault::new("unknown canvas font"))
    }
    pub fn get_ascent(&self, f: Font, size: u16) -> Result<f32> {
        Ok(self.face(f)?.metrics(size)?.x)
    }
    pub fn get_descent(&self, f: Font, size: u16) -> Result<f32> {
        Ok(self.face(f)?.metrics(size)?.y)
    }
    pub fn get_height(&self, f: Font, size: u16) -> Result<f32> {
        let m = self.face(f)?.metrics(size)?;
        Ok(m.x + m.y)
    }
    pub fn has_char(&self, f: Font, ch: char) -> Result<bool> {
        Ok(self.face(f)?.ft.get_char_index(ch as usize).is_some())
    }
    fn system_face(&mut self, ch: char) -> Option<Font> {
        let path = (self.system.as_ref()?)(ch)?;
        let font = if let Some(&f) = self.paths.get(&path) {
            f
        } else {
            let f = self.load(&path.0, path.1).ok()?;
            self.paths.insert(path, f);
            f
        };
        self.has_char(font, ch).ok()?.then_some(font)
    }
    fn resolve(&mut self, f: Font, ch: char) -> Font {
        if ch.is_control() || self.faces[f.0 as usize].ft.get_char_index(ch as usize).is_some() {
            return f;
        }
        if let Some(&font) = self.resolved.get(&ch) {
            return font;
        }
        let font = self.system_face(ch).unwrap_or(SYMBOLS);
        self.resolved.insert(ch, font);
        font
    }
    fn scalar(&mut self, f: Font, ch: char) -> Result<(Font, u32)> {
        self.face(f)?;
        let font = self.resolve(f, ch);
        let face = &self.face(font)?.ft;
        let id = face.get_char_index(ch as usize).or_else(|| face.get_char_index('□' as usize)).unwrap_or(0);
        Ok((font, id))
    }
    pub fn glyph_advance(&mut self, f: Font, ch: char, size: u16) -> Result<f32> {
        let (font, id) = self.scalar(f, ch)?;
        let face = &self.face(font)?.ft;
        face.set_pixel_sizes(0, size as u32).map_err(ft_error)?;
        face.load_glyph(id, LoadFlag::TARGET_LIGHT | LoadFlag::NO_BITMAP).map_err(ft_error)?;
        let adv = (face.glyph().linear_hori_advance() + 512) >> 10;
        let pixels = adv as f32 / 64.;
        Ok(if size > 20 { pixels.round() } else { pixels })
    }
    fn run(&mut self, f: Font, s: &str, start: usize, size: u16, mut remainder: f32) -> Result<f32> {
        let face = &mut self.faces[f.0 as usize];
        let scale = size as i32 * 64;
        face.hb.set_scale(scale, scale);
        let buf = self.buffer.take().unwrap_or_default().add_str(s).guess_segment_properties();
        let shaped = hb::shape(&face.hb, buf, &[]);

        for (info, pos) in shaped.get_glyph_infos().iter().zip(shaped.get_glyph_positions()) {
            let cluster = info.cluster as usize;
            let ch = s[cluster..].chars().next().unwrap_or_default();
            if ch.is_whitespace() {
                remainder = 0.;
            }
            // hb-ft rounds the FreeType 16.16 linear advance to 26.6 before
            // GPOS. Keep HarfBuzz kerning, replacing only its nominal advance.
            let mut advance = pos.x_advance as f32 / 64.;
            let id = if info.codepoint == 0 && f == SYMBOLS {
                let id = face.ft.get_char_index('□' as usize).unwrap_or(0);
                advance = face.hb.get_glyph_h_advance(id) as f32 / 64.;
                id
            } else {
                info.codepoint
            };
            if advance != 0. && id != 0 {
                let correction = match face.adjustments.entry((size, id)) {
                    std::collections::hash_map::Entry::Occupied(v) => *v.get(),
                    std::collections::hash_map::Entry::Vacant(v) => {
                        face.ft.set_pixel_sizes(0, size as u32).map_err(ft_error)?;
                        face.ft.load_glyph(id, LoadFlag::NO_HINTING).map_err(ft_error)?;
                        #[allow(clippy::unnecessary_cast, reason = "FT_Fixed is i32 on Windows, i64 on macOS")]
                        let nominal = ((face.ft.glyph().linear_hori_advance() + 512) >> 10) as i32;
                        *v.insert(nominal - face.hb.get_glyph_h_advance(id))
                    }
                };
                advance += correction as f32 / 64.;
            }
            let mut x = pos.x_offset as f32 / 64.;
            if ch.is_control() {
                advance = 0.;
            }
            if size > 20 {
                x = (x + remainder).round();
                let full = advance + remainder;
                advance = full.round();
                remainder = full - advance;
            }
            self.glyphs.push(Glyph {
                font: f,
                id: if ch.is_control() { 0 } else { id },
                cluster: start + cluster,
                advance,
                offset: Vec2::new(x, (-pos.y_offset as f32 / 64.).round()),
            });
        }
        self.buffer = Some(shaped.clear());
        Ok(remainder)
    }
    pub fn shape(&mut self, f: Font, s: &str, size: u16) -> Result<&[Glyph]> {
        self.face(f)?;
        self.glyphs.clear();
        let hash = cache::Shapes::hash(f, size, s);
        if let Some(glyphs) = self.cache.get(hash, f, size, s) {
            self.glyphs.extend_from_slice(glyphs);
            return Ok(&self.glyphs);
        }
        let mut start = 0;
        let mut font = f;
        let mut script = None;
        let mut remainder = 0.;
        for (i, ch) in s.char_indices() {
            // Script runs restart the rounding accumulator. Common punctuation
            // stays with the preceding script. These faces mix Latin and Greek.
            let strong = if ch.is_alphabetic() { Some(('\u{0370}'..='\u{03ff}').contains(&ch)) } else { None };
            let split = strong.is_some() && script.is_some() && strong != script;
            let next = self.resolve(f, ch);
            if split || font != next {
                if i > start {
                    let rem = self.run(font, &s[start..i], start, size, if font == f { remainder } else { 0. })?;
                    if font == f {
                        remainder = rem
                    }
                }
                if split {
                    remainder = 0.;
                }
                start = i;
                font = next;
            }
            script = strong.or(script);
        }
        if start < s.len() {
            self.run(font, &s[start..], start, size, if font == f { remainder } else { 0. })?;
        }
        self.cache.insert(hash, f, size, s, &self.glyphs);
        Ok(&self.glyphs)
    }
    pub fn get_string_size(&mut self, f: Font, s: &str, _align: Align, width: f32, size: u16) -> Result<Vec2> {
        if s.is_empty() {
            return Ok(Vec2::ZERO);
        }
        self.shape(f, s, size)?;
        let mut metrics = self.face(f)?.metrics(size)?;
        for glyph in &self.glyphs {
            if glyph.font != f {
                let m = self.face(glyph.font)?.metrics(size)?;
                metrics.x = metrics.x.max(m.x);
                metrics.y = metrics.y.max(m.y)
            }
        }
        let (_, w) = fit(&self.glyphs, width);
        Ok(Vec2::new(w, metrics.x + metrics.y))
    }
    pub fn get_multiline_string_size(
        &mut self,
        f: Font,
        s: &str,
        _align: Align,
        width: f32,
        size: u16,
        max_lines: i32,
        flags: u32,
    ) -> Result<Vec2> {
        if s.is_empty() {
            return Ok(Vec2::ZERO);
        }
        self.line_breaks(f, s, width, size, flags)?;
        let mut result = Vec2::ZERO;
        let metrics = self.face(f)?.metrics(size)?;
        for line in self.lines.iter().take(usize::try_from(max_lines).unwrap_or(usize::MAX)) {
            let mut m = metrics;
            for g in &self.glyphs[line.glyphs.clone()] {
                if g.font != f {
                    let other = self.face(g.font)?.metrics(size)?;
                    m.x = m.x.max(other.x);
                    m.y = m.y.max(other.y);
                }
            }
            result.x = result.x.max(line.width);
            result.y += m.x + m.y;
        }
        Ok(result)
    }
    /// Lines retain their original byte ranges, including break spaces.
    pub fn line_breaks(&mut self, f: Font, s: &str, width: f32, size: u16, flags: u32) -> Result<&[Line]> {
        self.shape(f, s, size)?;
        self.wrap(s, width, flags);
        Ok(&self.lines)
    }
    fn wrap(&mut self, s: &str, width: f32, flags: u32) {
        // HarfBuzz emits each RTL run in visual order. Break in logical
        // order, then restore visual order separately inside each line.
        self.rtl_runs.clear();
        let mut i = 1;
        while i < self.glyphs.len() {
            let start = i - 1;
            while i < self.glyphs.len() && self.glyphs[i].cluster < self.glyphs[i - 1].cluster {
                i += 1;
            }
            if i > start + 1 {
                self.glyphs[start..i].reverse();
                self.rtl_runs.push(start..i);
            }
            i += 1;
        }
        self.wrap_logical(s, width, flags);
        for run in &self.rtl_runs {
            for line in &self.lines {
                let start = run.start.max(line.glyphs.start);
                let end = run.end.min(line.glyphs.end);
                if start < end {
                    self.glyphs[start..end].reverse()
                }
            }
        }
    }
    fn wrap_logical(&mut self, s: &str, width: f32, flags: u32) {
        self.lines.clear();
        let glyphs = &self.glyphs;
        let byte = |i: usize| glyphs.get(i).map_or(s.len(), |g| g.cluster);
        let make_line = |range: Range<usize>, w: f32| Line {
            bytes: byte(range.start)..byte(range.end),
            glyphs: range,
            width: w.ceil(),
        };
        let full_width = || glyphs.iter().map(|g| g.advance).sum::<f32>();
        if flags == 0 || glyphs.is_empty() {
            self.lines.push(make_line(0..glyphs.len(), full_width()));
            return;
        }
        let mut breaks = linebreaks(s).peekable();
        let mut start = 0;
        let mut advance = 0.;
        let mut last = None;
        let mut word_seen = false;
        let adaptive = flags & TextOptions::ADAPTIVE != 0 && flags & TextOptions::WORD != 0;
        let mut numeric = false;
        let mut indent = 0.;
        let mut line_width = width;
        if flags & TextOptions::TRIM_INDENT != 0 {
            for g in glyphs.iter().take_while(|g| s[g.cluster..].starts_with([' ', '\t'])) {
                if indent + g.advance > width {
                    indent = 0.;
                }
                indent += g.advance;
            }
            indent = indent.min(width * 0.6);
        }
        let mut i = 0;
        while i < glyphs.len() {
            let g = glyphs[i];
            let mut cluster_width = g.advance;
            i += 1;
            while i < glyphs.len() && byte(i) == g.cluster {
                cluster_width += glyphs[i].advance;
                i += 1;
            }
            if line_width > 0.
                && advance + cluster_width > line_width
                && let Some((end, w, digits)) = last
            {
                // The rest of this line is looked at again as the start of the next one. No break of
                // `breaks` is in it, but ADAPTIVE may need the places between its letters.
                self.lines.push(make_line(start..end, w));
                start = end;
                i = end;
                numeric = digits;
                advance = 0.;
                last = None;
                word_seen = false;
                line_width = width - indent;
                continue;
            }
            advance += cluster_width;
            let mut word = false;
            let mut hard = false;
            while let Some(&(at, kind)) = breaks.peek() {
                if at > byte(i) {
                    break;
                }
                breaks.next();
                word = true;
                hard = kind == BreakOpportunity::Mandatory;
            }
            // ICU's numeric expression rule keeps a prefix or postfix attached
            // after a sequence of digits, numeric infixes and slashes (LB25).
            let class = s[g.cluster..].chars().next().map(|c| break_property(c as u32));
            numeric = match class {
                Some(BreakClass::Numeric) => true,
                Some(BreakClass::InfixSeparator | BreakClass::Symbol) => numeric,
                _ => false,
            };
            let next = s[byte(i)..].chars().next().map(|c| break_property(c as u32));
            if numeric && matches!(next, Some(BreakClass::Postfix | BreakClass::Prefix)) {
                word = false;
            }
            // Outside a number a slash does not hold on to the digits after it: "choir/", "207".
            if !numeric && class == Some(BreakClass::Symbol) && next == Some(BreakClass::Numeric) {
                word = true;
            }
            if hard && flags & TextOptions::MANDATORY != 0 {
                self.lines.push(make_line(start..i, advance));
                start = i;
                last = None;
                advance = 0.;
                // `word_seen` stays: only a line that was too long starts to look for a word anew.
                line_width = width - indent;
            } else if word && !hard && flags & TextOptions::WORD != 0 {
                word_seen = true;
                last = Some((i, advance, numeric))
            } else if flags & TextOptions::GRAPHEME != 0 || adaptive && !word_seen {
                last = Some((i, advance, numeric))
            }
        }
        if start < i {
            self.lines.push(make_line(start..i, advance))
        }
        if flags & (16 | TextOptions::TRIM_START | TextOptions::TRIM_END) != 0 {
            let space = |i: usize| s[byte(i)..].starts_with(char::is_whitespace);
            for (i, line) in self.lines.iter_mut().enumerate() {
                let r = &mut line.glyphs;
                if i > 0 && flags & (16 | TextOptions::TRIM_START) != 0 {
                    while r.start + 1 < r.end && space(r.start) {
                        r.start += 1;
                    }
                }
                if flags & (16 | TextOptions::TRIM_END) != 0 {
                    while r.start + 1 < r.end && space(r.end - 1) {
                        r.end -= 1;
                    }
                }
                *line = make_line(r.clone(), glyphs[r.clone()].iter().map(|g| g.advance).sum());
            }
        }
    }
    fn lookup(&mut self, key: Key) -> Result<Option<Slot>> {
        if let Some(slot) = self.slots.get(&key) {
            return Ok(*slot);
        }
        if key.size64 > 4096 * 64 {
            return Err(Fault::new("glyph exceeds 4096 pixels"));
        }
        let face = &self.face(key.font)?.ft;
        face.set_char_size(key.size64 as isize, key.size64 as isize, 0, 0).map_err(ft_error)?;
        face.load_glyph(key.id, LoadFlag::TARGET_LIGHT | LoadFlag::NO_BITMAP).map_err(ft_error)?;
        let mut glyph = face.glyph().get_glyph().map_err(ft_error)?;
        if key.shift != 0 {
            glyph.transform(None, Some(freetype::Vector { x: key.shift.into(), y: 0 })).map_err(ft_error)?
        }
        if key.outline > 0 {
            let pen = self.library.new_stroker().map_err(ft_error)?;
            pen.set(key.outline as freetype::ffi::FT_Fixed * 16, StrokerLineCap::Butt, StrokerLineJoin::Round, 0);
            glyph = glyph.stroke(&pen).map_err(ft_error)?;
        }
        let ppem = face.size_metrics().map_or(0, |m| m.y_ppem);
        let bitmap = glyph.to_bitmap(RenderMode::Normal, None).map_err(ft_error)?;
        let b = bitmap.bitmap();
        let slot = if b.width() == 0 || b.rows() == 0 {
            None
        } else {
            let (page, uv) = if let Some(slot) = self
                .atlases
                .iter_mut()
                .enumerate()
                .rev()
                .find(|(_, a)| a.level == key.level)
                .and_then(|(i, a)| a.put(&b).map(|uv| (i, uv)))
            {
                slot
            } else {
                let mut atlas = Atlas::new(key.level);
                let uv = atlas.put(&b).ok_or_else(|| Fault::new("glyph too large"))?;
                self.atlases.push(atlas);
                (self.atlases.len() - 1, uv)
            };
            // Include the transparent gutter. Bilinear filtering can see
            // those texels when the baseline is fractional in device pixels.
            let texel = Vec2::ONE / self.atlases[page].side as f64;

            let scale = key.size64 as f64 / (64. * ppem.max(1) as f64);
            Some(Slot {
                page,
                uv: Rect2 { position: uv.position - texel, size: uv.size + texel * 2. },
                offset: (Vec2::new(bitmap.left() as f32, -bitmap.top() as f32) - Vec2::ONE) * scale,
                size: (Vec2::new(b.width() as f32, b.rows() as f32) + Vec2::splat(2.)) * scale,
            })
        };
        self.slots.insert(key, slot);
        Ok(slot)
    }
    /// Return the number of new entries (including whitespace). Repeat
    /// with the same input until this returns less than the budget.
    pub fn warm(&mut self, font: Font, sizes: &[u16], characters: &str, scale: f32, budget: usize) -> Result<usize> {
        self.prepare(scale, &[]);
        let mut added = 0;
        for &size in sizes {
            let size64 = size as u32 * self.scale;
            let steps = subpixels(size64);
            for ch in characters.chars() {
                let (font, id) = self.scalar(font, ch)?;
                for sub in 0..steps {
                    let key = Key { level: self.scale, font, id, size64, shift: sub * (64 / steps), outline: 0 };
                    if !self.slots.contains_key(&key) {
                        if added >= budget {
                            return Ok(added);
                        }
                        self.lookup(key)?;
                        added += 1;
                    }
                }
            }
        }
        Ok(added)
    }
    pub fn glyph_bitmap(&mut self, font: Font, ch: char, size: u16) -> Result<GlyphBitmap> {
        let advance = self.glyph_advance(font, ch, size)?;
        let (font, id) = self.scalar(font, ch)?;
        let mut out = GlyphBitmap { advance, coverage: Vec::new(), width: 0, height: 0, offset: Vec2::ZERO };
        if let Some(slot) = self.lookup(Key { level: 64, font, id, size64: size as u32 * 64, shift: 0, outline: 0 })? {
            let page = &self.atlases[slot.page];
            out.offset = slot.offset + Vec2::ONE;
            out.width = slot.size.x as usize - 2;
            out.height = slot.size.y as usize - 2;
            let pos = slot.uv.position * page.side as f64 + Vec2::ONE;
            for row in 0..out.height {
                let start = (row + pos.y as usize) * page.side + pos.x as usize;
                out.coverage.extend_from_slice(&page.pixels[start..start + out.width]);
            }
        }
        Ok(out)
    }
    pub(super) fn draw(
        &mut self,
        g: &mut Geometry,
        font: Font,
        position: Vec2,
        text: &str,
        align: Align,
        width: f32,
        size: u16,
        color: Color,
        outline: u16,
        mode: TextMode,
        opts: TextOptions,
        scale: f32,
        scissor: Option<Rect2>,
    ) -> Result<()> {
        let max_lines = match mode {
            TextMode::Paragraph { max_lines } => Some(max_lines),
            _ => None,
        };
        if let TextMode::Character(ch) = mode {
            let (font, id) = self.scalar(font, ch)?;
            self.glyphs.clear();
            self.glyphs.push(Glyph { font, id, cluster: 0, advance: 0., offset: Vec2::ZERO });
        } else {
            self.shape(font, text, size)?;
        }
        self.wrap(text, width, if max_lines.is_some() { opts.breaks } else { 0 });
        let height = if self.lines.len() > 1 { self.get_height(font, size)? } else { 0. };
        let os = if opts.oversampling > 0. { opts.oversampling } else { scale };
        let os = (os.clamp(0.1, 100.) * 64.).floor() / 64.;
        let size64 = (size as f32 * os * 64.) as u32;
        let steps = subpixels(size64);
        let bias = if steps > 1 { 0.5 / steps as f32 } else { 0. };
        let limit = max_lines.filter(|&n| n >= 0).map_or(self.lines.len(), |n| self.lines.len().min(n as usize));
        for i in 0..limit {
            let range = self.lines[i].glyphs.clone();
            let (count, w) = fit(&self.glyphs[range.clone()], width);
            let mut pen = position;
            pen.y += i as f32 * height;
            if width > 0. {
                pen.x += match align {
                    Align::Center => ((width - w) * 0.5).floor().max(0.),
                    Align::Right => width - w,
                    _ => 0.,
                }
            }
            for k in range.take(count) {
                let glyph = self.glyphs[k];
                let mut pos = pen + glyph.offset;
                pen.x += glyph.advance;
                if glyph.id == 0 {
                    continue;
                }
                pos.x += bias;
                let shift = ((pos.x - pos.x.floor()) * steps as f32).floor() as u8 * (64 / steps);
                if os == 1. {
                    pos.x = pos.x.floor();
                    pos.y = pos.y.floor()
                }
                if let Some(slot) = self.lookup(Key {
                    level: quantize(os),
                    font: glyph.font,
                    id: glyph.id,
                    size64,
                    shift,
                    outline: (outline as f32 * os) as u16,
                })? {
                    let rect = Rect2 { position: pos + slot.offset / os as f64, size: slot.size / os as f64 };
                    let first = g.indices.len();
                    g.layer = slot.page as u32;
                    g.quad(corners(rect), corners(slot.uv), [color; 4]);
                    g.layer = 0;
                    g.batch(first, Texture::Atlas, scissor, false, None);
                }
            }
        }
        Ok(())
    }
}

fn quantize(scale: f32) -> u32 {
    (scale.clamp(0.1, 100.) * 64.) as u32
}
fn subpixels(size64: u32) -> u8 {
    if size64 <= 16 * 64 {
        4
    } else if size64 <= 20 * 64 {
        2
    } else {
        1
    }
}
fn fit(glyphs: &[Glyph], width: f32) -> (usize, f32) {
    let mut total = 0.;
    for (i, g) in glyphs.iter().enumerate() {
        if width >= 0. && total + g.advance > width {
            return (i, total.ceil());
        }
        total += g.advance;
    }
    (glyphs.len(), total.ceil())
}
