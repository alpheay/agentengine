//! What is in an image: frames, clips, tiles and their tags, and terrains.
use crate::file::File;
use agentengine_core::{Result, Vec2};
use agentengine_reflect::{Problem, Reader, Reflect, Shape, Shapes, StateHash, Value, closest};
use std::collections::BTreeMap;

/// How an image looks when it is enlarged. When it gets smaller, both are averaged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Filter {
    /// Every pixel stays a sharp square, at any zoom. For pixel art.
    #[default]
    Pixel,
    /// Soft. For painted or photographed images.
    Smooth,
}

/// What is in an image, as in the TOML file beside it: `hero.toml` for `hero.png`.
///
/// ```toml
/// pixels_per_unit = 16
/// pivot = [0.5, 0]                 # From the lower left: here the feet.
/// grid = { size = [16, 24] }       # Frames 0, 1, 2 ... row by row from the upper left.
///
/// [frames]                         # Frames with names: x, y, width, height.
/// sword = [64, 0, 8, 24]
///
/// [clips.run]
/// frames = "0-5"                   # Or [0, 1, 2], or names.
/// fps = 12
/// events = { 2 = "step" }          # At the third frame of the clip.
///
/// [clips.hit]
/// frames = [8, 9]
/// mode = "once"
/// then = "run"
/// ```
///
/// An image of tiles has a grid too, and says what its tiles are:
///
/// ```toml
/// grid = { size = [16, 16] }
/// tags = { solid = "0-15, 20", ladder = [21] }
/// moving = { 30 = "water" }        # Tile 30 shows the clip `water`.
///
/// slopes = { 40 = [0, 1] }         # Tile 40 rises to the right, for whoever walks on it.
///
/// [terrains.grass]
/// kind = "nine"
/// tiles = "0-8"
/// ```
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Sheet {
    /// How many pixels are one unit of the world. 0 takes what [`Art`](crate::Art) has.
    #[reflect(min = 0)]
    pub pixels_per_unit: f32,
    pub filter: Filter,
    /// An image of the same size with the direction that each pixel faces: red is right, green is up.
    pub normals: String,
    /// The JSON of Aseprite for this image, when this file only adds to it, for example events. A clip
    /// here takes the place of the tag with its name.
    pub export: String,
    /// The point of a frame that is at the place of the entity, from the lower left (0) to the upper
    /// right (1). Without it, the centre.
    pub pivot: Option<Vec2>,
    /// Frames of one size, numbered row by row from the upper left. Without it and without
    /// `frames`, the whole image is frame 0.
    pub grid: Option<Grid>,
    /// Frames with names: x, y, width and height from the upper left. Their numbers follow those of
    /// the grid.
    pub frames: BTreeMap<String, [i32; 4]>,
    /// Pivots of single frames, by the name or number of the frame.
    pub pivots: BTreeMap<String, Vec2>,
    pub clips: BTreeMap<String, Clip>,
    /// What tiles are, for the game and its physics: `solid = "0-15"`. See `Tilemap::rects`.
    pub tags: BTreeMap<String, Frames>,
    /// Tiles that move: the number of the tile, and the clip that it shows.
    pub moving: BTreeMap<u32, String>,
    /// Tiles whose ground is no whole block: how high it is at the left and at the right side, from 0 to 1. The collider
    /// of a map that is `solid` gets these slopes. Such a tile does not need the tag `solid`. See `Tilemap::slopes`.
    pub slopes: BTreeMap<u32, [f32; 2]>,
    /// Tiles that choose themselves by their neighbours.
    pub terrains: BTreeMap<String, Terrain>,
}

/// Frames of one size.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Grid {
    /// Width and height of a frame, in pixels.
    pub size: [i32; 2],
    /// Pixels before the first frame, at the left and at the top.
    #[reflect(default)]
    pub margin: [i32; 2],
    /// Pixels between two frames.
    #[reflect(default)]
    pub gap: [i32; 2],
}

/// Frames that are shown one after the other.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Clip {
    pub frames: Frames,
    /// Frames per second.
    #[reflect(default = 10.0, min = 0.001, max = 1000)]
    pub fps: f32,
    /// How long each frame lasts, in place of `fps`.
    #[reflect(default)]
    pub seconds: Vec<f32>,
    #[reflect(default)]
    pub mode: Mode,
    /// The clip that follows one that is played `once`. Empty: the last frame stays.
    #[reflect(default)]
    pub then: String,
    /// What happens when a frame begins: its place in the clip, from 0, and a name for the game.
    #[reflect(default)]
    pub events: BTreeMap<u32, String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Mode {
    #[default]
    Loop,
    /// Forwards and backwards.
    PingPong,
    Once,
}

/// Tiles that choose themselves by which of their neighbours are of the same terrain.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Terrain {
    pub kind: TerrainKind,
    pub tiles: Frames,
    /// Other terrains that count as the same.
    #[reflect(default)]
    pub joins: Vec<String>,
    /// Tags of every tile of the terrain, such as `solid`.
    #[reflect(default)]
    pub tags: Vec<String>,
    /// So that not all look the same: where tile 8 belongs, `{ 8 = [8, 8, 40, 41] }` puts one of these. The cell decides
    /// which, so it is always the same one there. A tile with a name goes by it: `{ oak = ["oak", "oak-2"] }`.
    #[reflect(default)]
    pub vary: BTreeMap<String, Frames>,
    /// What lies deeper in it, where ground is all around: `{ 1 = [50, 50, 51], 4 = [60] }` puts 50 or 51 where one to
    /// three more are above it, and 60 from four on. So every level gets roots below its grass, and darker earth further
    /// down. Up to 32.
    #[reflect(default)]
    pub deep: BTreeMap<String, Frames>,
}

/// Which tiles a terrain has, and in which order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum TerrainKind {
    /// 1 tile, the same everywhere.
    #[default]
    One,
    /// 4 tiles for a platform: alone, left end, middle, right end.
    Row,
    /// 9 tiles as they lie in most images: upper left, upper, upper right, left, middle, right,
    /// lower left, lower, lower right.
    Nine,
    /// 16 tiles by the sides that go on: the number is 1 for up + 2 for right + 4 for down + 8 for left.
    Sides,
    /// 47 tiles by sides and corners. The number of a tile is the sum of 1 for up, 2 for upper right,
    /// 4 for right, 8 for lower right, 16 for down, 32 for lower left, 64 for left and 128 for upper
    /// left. A corner only counts between two sides that do. The tiles are in the order of these sums.
    Blob,
}

impl TerrainKind {
    pub fn count(self) -> usize {
        match self {
            Self::One => 1,
            Self::Row => 4,
            Self::Nine => 9,
            Self::Sides => 16,
            Self::Blob => 47,
        }
    }
    /// The place in `tiles` for the neighbours that go on, with the bits of [`Blob`](Self::Blob).
    pub fn choose(self, around: u8) -> usize {
        let has = |bit: u8| around & bit != 0;
        let (up, right, down, left) = (has(1), has(4), has(16), has(64));
        match self {
            Self::One => 0,
            Self::Row => match (left, right) {
                (false, false) => 0,
                (false, true) => 1,
                (true, true) => 2,
                (true, false) => 3,
            },
            Self::Nine => {
                let column = if left == right { 1 } else { usize::from(left) * 2 };
                // One that is alone is a piece of the surface.
                let row = match (up, down) {
                    (false, _) => 0,
                    (true, true) => 1,
                    (true, false) => 2,
                };
                row * 3 + column
            }
            Self::Sides => usize::from(up) | usize::from(right) << 1 | usize::from(down) << 2 | usize::from(left) << 3,
            Self::Blob => BLOB[around as usize].into(),
        }
    }
}

/// The place among the 47 for every sum.
static BLOB: [u8; 256] = {
    /// Without the corners that are not between two sides.
    const fn with_sides(around: usize) -> usize {
        let corners = [(2, 1, 4), (8, 4, 16), (32, 16, 64), (128, 64, 1)];
        let (mut left, mut i) = (around, 0);
        while i < corners.len() {
            let (corner, a, b) = corners[i];
            if around & a == 0 || around & b == 0 {
                left &= !corner;
            }
            i += 1;
        }
        left
    }
    let mut places = [0; 256];
    let (mut around, mut count) = (0, 0);
    while around < 256 {
        // The sum without its lost corners is not larger, so its place is known.
        if with_sides(around) == around {
            places[around] = count;
            count += 1;
        } else {
            places[around] = places[with_sides(around)];
        }
        around += 1;
    }
    places
};

/// A frame of a sheet, by its number or its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Frame {
    Number(u32),
    Name(String),
}
impl Default for Frame {
    fn default() -> Self {
        Self::Number(0)
    }
}
impl Frame {
    /// From the key of a table, which is always a text.
    fn written(key: &str) -> Self {
        key.parse().map_or_else(|_| Self::Name(key.into()), Self::Number)
    }
}
impl From<u32> for Frame {
    fn from(number: u32) -> Self {
        Self::Number(number)
    }
}
impl From<&str> for Frame {
    fn from(name: &str) -> Self {
        Self::Name(name.to_owned())
    }
}

impl Reflect for Frame {
    fn to_value(&self) -> Value {
        match self {
            Self::Number(number) => (*number).into(),
            Self::Name(name) => name.as_str().into(),
        }
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        match self {
            Self::Number(number) => hash.word(u64::from(*number)),
            Self::Name(name) => hash.bytes(name.as_bytes()),
        }
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        if !path.is_empty() {
            return reader.problem("a frame has no parts", "end the path before it");
        }
        if let Some(new) = Self::from_value(value, reader) {
            *self = new;
        }
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        match value {
            Value::String(name) => Some(Self::Name(name.clone())),
            Value::Number(_) => u32::from_value(value, reader).map(Self::Number),
            _ => {
                reader.expected("the number or the name of a frame", value);
                None
            }
        }
    }
    fn copy_state(&self, _: &mut Reader) -> Option<Self> {
        Some(self.clone())
    }
    fn when_absent(_: bool) -> Option<Self> {
        Some(Self::default())
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Any
    }
}

/// A list of frames. A file can also write `"0-5, 8"`, and `"5-0"` counts down.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frames(pub Vec<Frame>);

impl<T: Into<Frame>> FromIterator<T> for Frames {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        Self(items.into_iter().map(Into::into).collect())
    }
}
impl From<u32> for Frames {
    fn from(number: u32) -> Self {
        Self(vec![Frame::Number(number)])
    }
}
impl From<std::ops::Range<u32>> for Frames {
    fn from(range: std::ops::Range<u32>) -> Self {
        range.collect()
    }
}
impl<const N: usize> From<[u32; N]> for Frames {
    fn from(list: [u32; N]) -> Self {
        list.into_iter().collect()
    }
}
impl<const N: usize> From<[&str; N]> for Frames {
    fn from(list: [&str; N]) -> Self {
        list.into_iter().collect()
    }
}
/// Like in a file: `"0-5, 8"`.
impl From<&str> for Frames {
    fn from(text: &str) -> Self {
        let mut list = Vec::new();
        for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let range = part
                .split_once('-')
                .and_then(|(a, b)| Some((a.trim().parse::<u32>().ok()?, b.trim().parse::<u32>().ok()?)));
            match (part.parse::<u32>(), range) {
                (Ok(number), _) => list.push(Frame::Number(number)),
                // Nobody means more, and a typing error should not fill the memory.
                (_, Some((a, b))) if a.abs_diff(b) > 100_000 => list.push(Frame::Name(part.to_owned())),
                (_, Some((a, b))) if a <= b => list.extend((a..=b).map(Frame::Number)),
                (_, Some((a, b))) => list.extend((b..=a).rev().map(Frame::Number)),
                _ => list.push(Frame::Name(part.to_owned())),
            }
        }
        Self(list)
    }
}

impl Reflect for Frames {
    fn to_value(&self) -> Value {
        self.0.iter().map(Reflect::to_value).collect()
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        self.0.hash_state(hash);
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        if !path.is_empty() {
            return self.0.set_at(path, value, reader);
        }
        if let Some(new) = Self::from_value(value, reader) {
            *self = new;
        }
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        match value {
            Value::String(text) => Some(text.as_str().into()),
            Value::Array(_) => Vec::from_value(value, reader).map(Self),
            _ => {
                reader.expected("frames, such as \"0-5\", [0, 1, 2] or [\"left\", \"right\"]", value);
                None
            }
        }
    }
    fn copy_state(&self, _: &mut Reader) -> Option<Self> {
        Some(self.clone())
    }
    fn when_absent(_: bool) -> Option<Self> {
        None
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Any
    }
}

impl Sheet {
    /// Read the TOML file at `path`, whose text this is.
    pub fn read(path: &str, text: &str) -> Result<Self> {
        File { path, text }.read()
    }
    /// Frames of this many pixels.
    pub fn grid(width: i32, height: i32) -> Self {
        let grid = Grid { size: [width, height], margin: [0; 2], gap: [0; 2] };
        Self { grid: Some(grid), ..Self::default() }
    }
    pub fn per_unit(mut self, pixels: f32) -> Self {
        self.pixels_per_unit = pixels;
        self
    }
    pub fn pivot(mut self, x: f32, y: f32) -> Self {
        self.pivot = Some(Vec2::new(x, y));
        self
    }
    pub fn smooth(mut self) -> Self {
        self.filter = Filter::Smooth;
        self
    }
    pub fn normals(mut self, image: &str) -> Self {
        self.normals = image.to_owned();
        self
    }
    /// A clip that starts again at its end.
    pub fn clip(self, name: &str, frames: impl Into<Frames>, fps: f32) -> Self {
        self.with_clip(name, Clip { frames: frames.into(), fps, ..Clip::default() })
    }
    pub fn with_clip(mut self, name: &str, clip: Clip) -> Self {
        self.clips.insert(name.to_owned(), clip);
        self
    }
    pub fn tag(mut self, name: &str, tiles: impl Into<Frames>) -> Self {
        self.tags.insert(name.to_owned(), tiles.into());
        self
    }
    pub fn terrain(mut self, name: &str, kind: TerrainKind, tiles: impl Into<Frames>, tags: &[&str]) -> Self {
        let tags = tags.iter().map(|&tag| tag.to_owned()).collect();
        self.terrains.insert(name.to_owned(), Terrain { kind, tiles: tiles.into(), tags, ..Terrain::default() });
        self
    }
    /// With everything of another sheet that this one does not say itself.
    pub(crate) fn on(mut self, base: Self) -> Self {
        fn add<K: Ord, V>(to: &mut BTreeMap<K, V>, from: BTreeMap<K, V>) {
            for (key, value) in from {
                to.entry(key).or_insert(value);
            }
        }
        if self.pixels_per_unit == 0. {
            self.pixels_per_unit = base.pixels_per_unit;
        }
        if self.grid.is_none() && self.frames.is_empty() {
            self.grid = base.grid;
        }
        add(&mut self.clips, base.clips);
        add(&mut self.tags, base.tags);
        add(&mut self.moving, base.moving);
        add(&mut self.slopes, base.slopes);
        self
    }
}

/// A part of an image that is shown as one picture.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameInfo {
    /// Empty for one of a grid.
    pub name: String,
    /// x, y, width and height in pixels from the upper left.
    pub rect: [i32; 4],
    /// The size before an exporter cut off what is transparent, and where the rest was in it.
    pub whole: [i32; 2],
    pub offset: [i32; 2],
    pub pivot: Vec2,
}

/// A [`Clip`] whose frames are numbers and whose times are known.
#[derive(Clone, Debug, PartialEq)]
pub struct Timeline {
    pub frames: Vec<u32>,
    /// When each frame ends, in seconds from the start of the clip.
    pub ends: Vec<f64>,
    pub mode: Mode,
    pub then: String,
    pub events: BTreeMap<u32, String>,
}

impl Timeline {
    /// Of one way through the clip.
    pub fn seconds(&self) -> f64 {
        self.ends.last().copied().unwrap_or(0.)
    }
    /// The place in the clip at a time within one way.
    pub fn place(&self, time: f64) -> usize {
        self.ends.partition_point(|end| *end <= time).min(self.frames.len().saturating_sub(1))
    }
}

fn depth_of(text: &str) -> Option<u32> {
    text.parse().ok().filter(|depth| (1..=DEEPEST).contains(depth))
}

/// The part of a [`Sheet`] that has been checked against its image.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Contents {
    pub frames: Vec<FrameInfo>,
    pub names: BTreeMap<String, u32>,
    pub clips: BTreeMap<String, Timeline>,
    pub tags: BTreeMap<String, Vec<bool>>,
    pub terrains: BTreeMap<String, Ground>,
    /// The clip of each tile that moves.
    pub moving: BTreeMap<u32, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ground {
    pub kind: TerrainKind,
    pub tiles: Vec<u32>,
    pub joins: Vec<String>,
    pub tags: Vec<String>,
    pub vary: BTreeMap<u32, Vec<u32>>,
    pub deep: BTreeMap<u32, Vec<u32>>,
}

/// So far up a terrain looks to know how deep a cell is. No more than a chunk has rows, because a chunk only sees its
/// neighbours.
pub(crate) const DEEPEST: u32 = crate::cells::SIDE as u32;

impl Ground {
    /// The tile for a cell, by its neighbours, by how deep it is, and then by its place. `is_above` says whether the
    /// terrain is there too, so many cells further up.
    pub fn tile(&self, around: u8, x: i32, y: i32, is_above: impl Fn(i32) -> bool) -> Option<u32> {
        let tile = *self.tiles.get(self.kind.choose(around))?;
        let mut others = self.vary.get(&tile);
        if let Some((deepest, _)) = self.deep.last_key_value().filter(|_| around == u8::MAX) {
            let depth = (1..=*deepest).take_while(|up| is_above(*up as i32)).count() as u32;
            others = self.deep.range(..=depth).next_back().map(|(_, tiles)| tiles).or(others);
        }
        let Some(others) = others.filter(|others| !others.is_empty()) else { return Some(tile) };
        // All bits of the place change all bits of the number, so neither rows nor diagonals can be seen.
        let mut n = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77).rotate_left(16);
        for factor in [0x7feb_352d, 0x846c_a68b] {
            n = (n ^ n >> 15).wrapping_mul(factor);
        }
        Some(others[(n ^ n >> 16) as usize % others.len()])
    }
}

impl Contents {
    pub fn is_tagged(&self, tile: u32, tag: &str) -> bool {
        self.tags.get(tag).is_some_and(|tiles| tiles.get(tile as usize) == Some(&true))
    }
    pub fn number(&self, frame: &Frame) -> Option<u32> {
        match frame {
            Frame::Number(number) => (*number < self.frames.len() as u32).then_some(*number),
            Frame::Name(name) => self.names.get(name).copied(),
        }
    }

    /// `frames` are those of an exporter. Without any, the sheet tells them.
    pub fn new(sheet: &Sheet, size: [u32; 2], frames: Vec<FrameInfo>) -> Result<Self, Vec<Problem>> {
        let mut problems = Vec::new();
        let mut problem =
            |path: String, cause: String, fix: String| problems.push(Problem { path, key: None, cause, fix });
        let [width, height] = size.map(|n| n as i32);
        let centre = sheet.pivot.unwrap_or(Vec2::new(0.5, 0.5));
        let mut found = Self { frames, ..Self::default() };
        let plain = |name: &str, rect: [i32; 4]| FrameInfo {
            name: name.to_owned(),
            rect,
            whole: [rect[2], rect[3]],
            offset: [0; 2],
            pivot: centre,
        };
        if found.frames.is_empty() {
            if let Some(Grid { size: [w, h], margin, gap }) = sheet.grid {
                if w <= 0 || h <= 0 || margin.iter().chain(&gap).any(|n| *n < 0) {
                    problem(
                        "grid".into(),
                        format!("frames of {w} x {h} pixels cannot be"),
                        "use positive sizes".into(),
                    );
                } else {
                    let fits = |all: i32, margin: i32, one: i32, gap: i32| ((all - margin + gap) / (one + gap)).max(0);
                    let columns = fits(width, margin[0], w, gap[0]);
                    let rows = fits(height, margin[1], h, gap[1]);
                    if columns * rows == 0 {
                        let cause = format!("no frame of {w} x {h} fits into the image of {width} x {height}");
                        problem("grid/size".into(), cause, "use the size of one frame in pixels".into());
                    }
                    for i in 0..columns * rows {
                        let (x, y) = (i % columns, i / columns);
                        found
                            .frames
                            .push(plain("", [margin[0] + x * (w + gap[0]), margin[1] + y * (h + gap[1]), w, h]));
                    }
                }
            }
            for (name, &rect) in &sheet.frames {
                let [x, y, w, h] = rect;
                let inside = |at: i32, size: i32, all: i32| at >= 0 && size > 0 && size <= all && at <= all - size;
                if !inside(x, w, width) || !inside(y, h, height) {
                    let cause = format!("the frame is not inside the image of {width} x {height}");
                    problem(format!("frames/{name}"), cause, "give x, y, width and height from the upper left".into());
                }
                found.frames.push(plain(name, rect));
            }
            if sheet.grid.is_none() && sheet.frames.is_empty() {
                found.frames.push(plain("", [0, 0, width, height]));
            }
        }
        for (i, frame) in found.frames.iter().enumerate() {
            if !frame.name.is_empty() {
                found.names.insert(frame.name.clone(), i as u32);
            }
        }

        let count = found.frames.len();
        let names = found.names.clone();
        let advice = |frame: &Frame| match frame {
            Frame::Number(_) if count == 1 => "there is only frame 0; does the sheet need a `grid`?".into(),
            Frame::Number(_) => format!("use 0 to {}", count - 1),
            Frame::Name(name) => closest(name, names.keys().map(String::as_str)),
        };
        let mut numbers = |path: String, list: &Frames, contents: &Self| -> Vec<u32> {
            let mut read = Vec::new();
            for frame in &list.0 {
                match contents.number(frame) {
                    Some(number) => read.push(number),
                    None => {
                        let name = match frame {
                            Frame::Number(n) => n.to_string(),
                            Frame::Name(name) => format!("`{name}`"),
                        };
                        problem(path.clone(), format!("there is no frame {name}"), advice(frame));
                    }
                }
            }
            read
        };
        let mut clips = BTreeMap::new();
        for (name, clip) in &sheet.clips {
            clips.insert(name.clone(), numbers(format!("clips/{name}/frames"), &clip.frames, &found));
        }
        for (name, tiles) in &sheet.tags {
            let mut bits = vec![false; count];
            for tile in numbers(format!("tags/{name}"), tiles, &found) {
                bits[tile as usize] = true;
            }
            found.tags.insert(name.clone(), bits);
        }
        for (name, terrain) in &sheet.terrains {
            let tiles = numbers(format!("terrains/{name}/tiles"), &terrain.tiles, &found);
            let mut vary = BTreeMap::new();
            for (tile, others) in &terrain.vary {
                let others = numbers(format!("terrains/{name}/vary/{tile}"), others, &found);
                vary.extend(found.number(&Frame::written(tile)).map(|tile| (tile, others)));
            }
            let mut deep = BTreeMap::new();
            for (depth, others) in &terrain.deep {
                let others = numbers(format!("terrains/{name}/deep/{depth}"), others, &found);
                deep.extend(depth_of(depth).map(|depth| (depth, others)));
            }
            let (joins, tags) = (terrain.joins.clone(), terrain.tags.clone());
            found.terrains.insert(name.clone(), Ground { kind: terrain.kind, tiles, joins, tags, vary, deep });
        }
        for (name, terrain) in &sheet.terrains {
            if !crate::cells::is_terrain_name(name) {
                let fix = "use letters, digits, `_` and `-`, and begin with a letter".into();
                problem(format!("terrains/{name}"), "a map cannot write this name".into(), fix);
            }
            let (need, has) = (terrain.kind.count(), terrain.tiles.0.len());
            if need != has {
                let kind = terrain.kind.to_value();
                let kind = kind.as_str().unwrap_or_default();
                let cause = format!("a terrain of the kind `{kind}` needs {need} tiles, not {has}");
                problem(format!("terrains/{name}/tiles"), cause, "list a tile twice where two are the same".into());
            }
            let has = |tile: &str| {
                let number = found.number(&Frame::written(tile));
                number.is_some_and(|number| found.terrains[name].tiles.contains(&number))
            };
            for tile in terrain.vary.keys().filter(|tile| !has(tile)) {
                let fix = "write one of its `tiles` before the `=`".into();
                problem(format!("terrains/{name}/vary/{tile}"), format!("the terrain has no tile {tile}"), fix);
            }
            for depth in terrain.deep.keys().filter(|depth| depth_of(depth).is_none()) {
                let fix = format!("write how many cells are above it, from 1 to {DEEPEST}");
                problem(format!("terrains/{name}/deep/{depth}"), format!("`{depth}` is no depth"), fix);
            }
            for other in terrain.joins.iter().filter(|other| !sheet.terrains.contains_key(*other)) {
                let fix = closest(other, sheet.terrains.keys().map(String::as_str));
                problem(format!("terrains/{name}/joins"), format!("there is no terrain `{other}`"), fix);
            }
        }
        for (name, frames) in clips {
            let clip = &sheet.clips[&name];
            let path = |field: &str| format!("clips/{name}/{field}");
            if clip.frames.0.is_empty() {
                problem(path("frames"), "the clip is empty".into(), "give it at least one frame".into());
            }
            if !clip.seconds.is_empty() && clip.seconds.len() != clip.frames.0.len() {
                let cause = format!("{} times for {} frames", clip.seconds.len(), clip.frames.0.len());
                problem(path("seconds"), cause, "give one for each frame, or use `fps`".into());
            }
            if clip.seconds.iter().any(|s| !(*s > 0. && s.is_finite())) {
                problem(path("seconds"), "a frame needs some time".into(), "use more than 0 seconds".into());
            }
            if !clip.then.is_empty() && !sheet.clips.contains_key(&clip.then) {
                let fix = closest(&clip.then, sheet.clips.keys().map(String::as_str));
                problem(path("then"), format!("there is no clip `{}`", clip.then), fix);
            }
            for at in clip.events.keys().filter(|at| **at as usize >= clip.frames.0.len()) {
                let fix = "count the frames of the clip from 0, not those of the image".into();
                problem(path(&format!("events/{at}")), format!("the clip has {} frames", clip.frames.0.len()), fix);
            }
            let mut time = 0.;
            let ends = (0..frames.len()).map(|i| {
                time += clip.seconds.get(i).map_or(1. / f64::from(clip.fps.max(0.001)), |s| f64::from(*s));
                time
            });
            let ends = ends.collect();
            let (then, events) = (clip.then.clone(), clip.events.clone());
            found.clips.insert(name, Timeline { frames, ends, mode: clip.mode, then, events });
        }
        for (tile, clip) in &sheet.moving {
            if *tile as usize >= count {
                problem(format!("moving/{tile}"), format!("there is no tile {tile}"), advice(&Frame::Number(*tile)));
            }
            if !sheet.clips.contains_key(clip) {
                let fix = closest(clip, sheet.clips.keys().map(String::as_str));
                problem(format!("moving/{tile}"), format!("there is no clip `{clip}`"), fix);
            }
        }
        for (tile, heights) in &sheet.slopes {
            if *tile as usize >= count {
                problem(format!("slopes/{tile}"), format!("there is no tile {tile}"), advice(&Frame::Number(*tile)));
            }
            if heights.iter().any(|height| !(0. ..=1.).contains(height)) || *heights == [0.; 2] {
                let cause = format!("the ground cannot be at {} and {} of a tile", heights[0], heights[1]);
                problem(format!("slopes/{tile}"), cause, "give the height at the left and at the right, 0 to 1".into());
            }
        }
        for (frame, pivot) in &sheet.pivots {
            let key = frame.parse().map_or_else(|_| Frame::Name(frame.clone()), Frame::Number);
            match found.number(&key) {
                Some(number) => found.frames[number as usize].pivot = *pivot,
                None => problem(format!("pivots/{frame}"), format!("there is no frame `{frame}`"), advice(&key)),
            }
        }
        found.moving = sheet.moving.clone();
        if problems.is_empty() { Ok(found) } else { Err(problems) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_tells_all_its_problems_with_lines() {
        let read = |text: &str| Sheet::read("hero.toml", text).unwrap_err();
        let fault = read("grid = { size = [16, 16] }\n[clips.run]\nframes = \"0-3\"\nfsp = 12\n[clips.jump]\nfps = 3");
        assert_eq!((fault.file.as_str(), fault.line), ("hero.toml", 4));
        assert!(fault.fix.contains("fps") && fault.cause.contains("hero.toml:5"), "{fault}");
        assert_eq!(read("a = \n").line, 1);

        let text = "grid = { size = [8, 8] }\n[clips.run]\nframes = \"0-9\"\nthen = \"idel\"\n[clips.idle]\nframes = [0]\n\
                    [terrains.grass]\nkind = \"nine\"\ntiles = \"0-3\"\n";
        let sheet = Sheet::read("hero.toml", text).unwrap();
        let problems = Contents::new(&sheet, [32, 8], Vec::new()).unwrap_err();
        let fault = File { path: "hero.toml", text }.all(problems).unwrap_err();
        assert_eq!(fault.line, 3);
        assert!(fault.to_string().contains("did you mean `idle`") && fault.cause.contains("needs 9 tiles, not 4"));
    }

    #[test]
    fn a_grid_counts_row_by_row_with_margin_and_gap() {
        let grid = Grid { size: [16, 16], margin: [2, 3], gap: [1, 1] };
        let sheet = Sheet { grid: Some(grid), ..Sheet::default() };
        let contents = Contents::new(&sheet, [2 + 3 * 17 - 1, 3 + 2 * 17 - 1], Vec::new()).unwrap();
        assert_eq!(contents.frames.len(), 6);
        assert_eq!(contents.frames[4].rect, [19, 20, 16, 16]);
    }

    #[test]
    fn terrains_choose_by_their_neighbours() {
        assert_eq!((0..=255).map(|n| TerrainKind::Blob.choose(n)).max(), Some(46));
        assert_eq!(TerrainKind::Blob.choose(255), 46);
        assert_eq!(TerrainKind::Blob.choose(2), 0, "a corner without sides does not count");
        // Up, right and the corner between them come after both sides without it.
        assert_eq!(TerrainKind::Blob.choose(7), TerrainKind::Blob.choose(5) + 1);
        assert_eq!(TerrainKind::Nine.choose(4 | 16), 0);
        assert_eq!(TerrainKind::Nine.choose(255), 4);
        assert_eq!(TerrainKind::Nine.choose(1 | 64), 8);
        assert_eq!(TerrainKind::Sides.choose(1 | 4 | 16 | 64), 15);
        assert_eq!([0, 4, 68, 64].map(|n| TerrainKind::Row.choose(n)), [0, 1, 2, 3]);
    }

    #[test]
    fn a_tile_varies_by_its_cell() {
        let mut sheet = Sheet::grid(8, 8).terrain("floor", TerrainKind::One, [2], &[]);
        sheet.terrains.get_mut("floor").unwrap().vary.insert("2".into(), Frames::from("2, 2, 5"));
        let contents = Contents::new(&sheet, [64, 8], Vec::new()).unwrap();
        let floor = &contents.terrains["floor"];
        let mut others = 0;
        for (x, y) in (-50..50).flat_map(|x| (-50..50).map(move |y| (x, y))) {
            let tile = floor.tile(0, x, y, |_| true).unwrap();
            assert!(tile == 2 || tile == 5);
            others += u32::from(tile == 5);
        }
        assert!((3100..3570).contains(&others), "a third of them: {others}");
        sheet.terrains.get_mut("floor").unwrap().vary.insert("3".into(), Frames::from("9"));
        let problems = Contents::new(&sheet, [64, 8], Vec::new()).unwrap_err();
        assert_eq!(problems.len(), 2, "no tile 9 in the sheet, and no tile 3 in the terrain");
    }

    #[test]
    fn deeper_in_a_terrain_other_tiles_lie() {
        let mut sheet = Sheet::grid(8, 8).terrain("floor", TerrainKind::One, [2], &[]);
        let deep = &mut sheet.terrains.get_mut("floor").unwrap().deep;
        deep.extend([("2".into(), Frames::from("5")), ("4".into(), Frames::from("6"))]);
        let contents = Contents::new(&sheet, [64, 8], Vec::new()).unwrap();
        let tile = |around: u8, above: i32| contents.terrains["floor"].tile(around, 0, 0, |up| up <= above);
        assert_eq!([1, 2, 3, 4, 40].map(|above| tile(255, above)), [2, 5, 5, 6, 6].map(Some));
        assert_eq!(tile(254, 40), Some(2), "not at a side");
        sheet.terrains.get_mut("floor").unwrap().deep.insert("40".into(), Frames::from("1"));
        assert_eq!(Contents::new(&sheet, [64, 8], Vec::new()).unwrap_err().len(), 1);
    }

    #[test]
    fn frames_as_text() {
        assert_eq!(Frames::from("0-2, 7, left"), Frames(vec![0.into(), 1.into(), 2.into(), 7.into(), "left".into()]));
        assert_eq!(Frames::from("2-0"), Frames::from([2, 1, 0]));
    }
}
