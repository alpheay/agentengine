//! Tile maps: layers of cells, how terrains choose their tiles, and what the tiles are for the game.
use crate::cells::{ChunkPlace, Code, FLIP_X, FLIP_Y, MISSING_SET, SIDE, TERRAIN, TURN, number_of, place_of, set_of};
use crate::sheet::Ground;
use crate::{Art, Cells, Lighting, Picture, Tile};
use agentengine_core::{Color, Rect2, Result, Vec2, rect2};
use agentengine_reflect::{Component, Reflect, closest};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A map of tiles. The entity is at the lower left corner of cell `[0, 0]`, and Y goes up.
///
/// ```
/// # use agentengine_sprite::*; use agentengine_core::*;
/// # fn main() -> agentengine_core::Result<()> {
/// # let art = Art::default();
/// # art.insert("ground.png", Image::new(64, 16), Sheet::grid(16, 16).tag("solid", 0..2))?;
/// let mut map = Tilemap::from_text("ground.png", "
///     .....
///     ..o..
///     =====", &[('=', "0"), ('o', "3")])?;
/// map.set(0, [1, 1], 1);
/// // For physics: as few rectangles as possible around all tiles with a tag, in units from the entity.
/// assert_eq!(map.rects(&art, "solid"), [rect2(0., 0., 5., 1.), rect2(1., 1., 1., 1.)]);
/// assert!(map.is_tagged(&art, map.cell_at(Vec2::new(1.5, 1.2)), "solid"));
/// # Ok(()) }
/// ```
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Tilemap {
    /// The paths of images with tiles. A tile belongs to one of them, mostly to the first.
    pub sets: Vec<String>,
    /// Width and height of a cell in units of the world. A tile fills its cell.
    #[reflect(min = 0.001)]
    pub tile_size: Vec2,
    /// A later one is in front, if its `layer` and `order` are the same.
    pub layers: Vec<TileLayer>,
    /// Tiles with this tag stop the light of lamps. Empty: none of them.
    pub shadow_tag: String,
}

/// One layer of a [`Tilemap`].
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct TileLayer {
    /// For the game.
    pub name: String,
    pub cells: Cells,
    /// Among everything in the world. A higher layer is in front.
    pub layer: i32,
    /// Within the layer, higher is in front. Of two that are equal, tiles are behind everything else.
    pub order: f32,
    /// Each row of cells is as far in front as a sprite with `by_y` that stands at its lower edge, for walls and trees seen
    /// from above. Walls of two cells: a second layer has the upper halves one cell higher, with `order` 1.
    #[reflect(added)]
    pub by_y: bool,
    pub tint: Color,
    pub lighting: Lighting,
    /// The tags of its tiles count also when it cannot be seen.
    pub visible: bool,
}

impl Default for Tilemap {
    fn default() -> Self {
        Self { sets: Vec::new(), tile_size: Vec2::ONE, layers: Vec::new(), shadow_tag: "solid".into() }
    }
}
impl Default for TileLayer {
    fn default() -> Self {
        Self {
            name: String::new(),
            cells: Cells::default(),
            layer: 0,
            order: 0.,
            by_y: false,
            tint: Color::WHITE,
            lighting: Lighting::Lit,
            visible: true,
        }
    }
}

impl Tilemap {
    /// Without tiles yet, with one layer.
    pub fn new(set: impl Into<String>) -> Self {
        Self { sets: vec![set.into()], layers: vec![TileLayer::default()], ..Self::default() }
    }
    /// One layer from letters. The lowest row has the cells with `y = 0`. A dot and a space are empty, and
    /// what another letter means says the legend, like `Tile::parse`.
    pub fn from_text(set: impl Into<String>, rows: &str, legend: &[(char, &str)]) -> Result<Self> {
        let rows: Vec<&str> = rows.trim_matches('\n').trim_end().lines().collect();
        // Text within code is indented.
        let blank = |row: &&str| row.len() - row.trim_start_matches(' ').len();
        let indent = rows.iter().filter(|row| !row.trim().is_empty()).map(blank).min().unwrap_or(0);
        let rows: Vec<&str> = rows.iter().map(|row| row.get(indent..).unwrap_or_default()).collect();
        let mut faults = Vec::new();
        let mut read = BTreeMap::new();
        for (letter, tile) in legend {
            if Tile::parse(tile).is_none() {
                let fault = agentengine_core::Fault::new(format!("`{tile}` for `{letter}` is not a tile"));
                faults.push(fault.fix("write a number such as `12` or the name of a terrain"));
            }
            read.insert(*letter, Tile::parse(tile));
        }
        let mut map = Self::new(set);
        map.layers[0].cells.read_rows([0, 0], &rows, Some(&read), &mut |row, cause, fix| {
            faults.push(agentengine_core::Fault::new(format!("row {}: {cause}", row + 1)).fix(fix));
        });
        crate::file::together(faults)?;
        Ok(map)
    }
    pub fn tile_size(mut self, width: f32, height: f32) -> Self {
        self.tile_size = Vec2::new(width, height);
        self
    }
    pub fn get(&self, layer: usize, cell: [i32; 2]) -> Option<Tile> {
        self.layers.get(layer)?.cells.get(cell)
    }
    /// Layers up to this one are added if there are fewer.
    pub fn set(&mut self, layer: usize, cell: [i32; 2], tile: impl Into<Tile>) {
        self.need(layer).cells.set(cell, tile);
    }
    pub fn clear(&mut self, layer: usize, cell: [i32; 2]) {
        self.need(layer).cells.clear(cell);
    }
    /// From the lower left cell: x, y, width and height.
    pub fn fill(&mut self, layer: usize, cells: [i32; 4], tile: impl Into<Tile>) {
        self.need(layer).cells.fill(cells, tile);
    }
    fn need(&mut self, layer: usize) -> &mut TileLayer {
        if self.layers.len() <= layer {
            self.layers.resize_with(layer + 1, TileLayer::default);
        }
        &mut self.layers[layer]
    }
    /// The smallest rectangle around the tiles of all layers: x, y, width and height in cells.
    pub fn bounds(&self) -> Option<[i32; 4]> {
        self.layers.iter().filter_map(|layer| layer.cells.bounds()).reduce(|a, b| {
            let low = [a[0].min(b[0]), a[1].min(b[1])];
            let high = [(a[0] + a[2]).max(b[0] + b[2]), (a[1] + a[3]).max(b[1] + b[3])];
            [low[0], low[1], high[0] - low[0], high[1] - low[1]]
        })
    }

    /// The cell at a place that counts from the entity, in units.
    pub fn cell_at(&self, place: Vec2) -> [i32; 2] {
        let cell = |at: f64, size: f64| (at / size).floor() as i32;
        [cell(place.x(), self.tile_size.x()), cell(place.y(), self.tile_size.y())]
    }
    /// Where a cell is, from the entity.
    pub fn cell_rect(&self, [x, y]: [i32; 2]) -> Rect2 {
        self.rect_of([x, y, 1, 1])
    }
    fn rect_of(&self, [x, y, width, height]: [i32; 4]) -> Rect2 {
        let (w, h) = (self.tile_size.x(), self.tile_size.y());
        rect2(f64::from(x) * w, f64::from(y) * h, f64::from(width) * w, f64::from(height) * h)
    }

    /// Whether a tile in this cell has a tag, in any layer. Its sheet says which tiles have which tags.
    pub fn is_tagged(&self, art: &Art, cell: [i32; 2], tag: &str) -> bool {
        let (chunk, within) = place_of(cell[0], cell[1]);
        let used = self.layers.iter().any(|layer| layer.cells.chunks().contains_key(&chunk));
        used && Tagged::new(self, art, tag).row(chunk, within / SIDE as usize) & 1 << (within as i32 % SIDE) != 0
    }
    /// All cells with a tag in any layer, row by row from the lowest.
    pub fn cells_with(&self, art: &Art, tag: &str) -> Vec<[i32; 2]> {
        let rows = self.runs(art, tag);
        rows.iter().flat_map(|(y, runs)| runs.iter().flat_map(|(from, to)| (*from..*to).map(|x| [x, *y]))).collect()
    }
    /// As few upright rectangles as possible around all tiles with a tag, in units from the entity. For
    /// physics. The same map always gives the same list.
    pub fn rects(&self, art: &Art, tag: &str) -> Vec<Rect2> {
        self.blocks(art, tag).into_iter().map(|block| self.rect_of(block)).collect()
    }
    /// The same in cells: x, y, width and height.
    pub fn blocks(&self, art: &Art, tag: &str) -> Vec<[i32; 4]> {
        let mut done = Vec::new();
        // Those that may still grow upwards, from left to right.
        let mut open: Vec<[i32; 4]> = Vec::new();
        for (y, runs) in self.runs(art, tag) {
            let grows = |b: &[i32; 4]| b[1] + b[3] == y && runs.contains(&(b[0], b[0] + b[2]));
            let next = runs.iter().map(|(from, to)| {
                let below = open.iter().find(|b| grows(b) && b[0] == *from);
                below.map_or([*from, y, to - from, 1], |b| [b[0], b[1], b[2], b[3] + 1])
            });
            let next: Vec<_> = next.collect();
            done.extend(open.iter().filter(|b| !grows(b)));
            open = next;
        }
        done.extend(open);
        done.sort_unstable_by_key(|b| (b[1], b[0]));
        done
    }
    /// The ground of all tiles with a `slopes` in their sheet, in units from the entity: the corners of one convex shape
    /// for each slope, however many tiles it is long. For physics, beside [`rects`](Self::rects).
    pub fn slopes(&self, art: &Art) -> Vec<Vec<Vec2>> {
        let pictures: Vec<_> = self.sets.iter().map(|path| art.get(path)).collect();
        if pictures.iter().all(|picture| picture.sheet.slopes.is_empty()) {
            return Vec::new();
        }
        // The heights at both sides of each cell, column by column.
        let mut cells = BTreeMap::new();
        for layer in &self.layers {
            let tiles = Tiles::with(&layer.cells, pictures.clone());
            for (cy, cx) in layer.cells.chunks().keys().copied() {
                for (i, code) in tiles.chunk((cy, cx)).into_iter().enumerate() {
                    // One that stands on its head or on its side is no ground.
                    if code == 0 || code & (FLIP_Y | TURN) != 0 {
                        continue;
                    }
                    let picture = pictures.get(set_of(code));
                    let slope = picture.and_then(|picture| picture.sheet.slopes.get(&(number_of(code) as u32)));
                    if let Some(&[left, right]) = slope {
                        let heights = if code & FLIP_X != 0 { [right, left] } else { [left, right] };
                        cells.insert((cx * SIDE + i as i32 % SIDE, cy * SIDE + i as i32 / SIDE), heights);
                    }
                }
            }
        }
        let mut found = Vec::new();
        while let Some((first, [left, right])) = cells.pop_first() {
            let rise = right - left;
            let (mut last, mut end) = (first, right);
            // Tiles that go on in one line are one shape, so nobody stumbles where they meet.
            loop {
                let next = [1, 0, -1].into_iter().map(|up| (last.0 + 1, last.1 + up)).find(|cell| {
                    let begins = last.1 as f32 + end - cell.1 as f32;
                    cells.get(cell).is_some_and(|[a, b]| (a - begins).abs() < 1e-3 && (b - a - rise).abs() < 1e-3)
                });
                let Some(cell) = next else { break };
                (last, end) = (cell, cells.remove(&cell).expect("it was found")[1]);
            }
            let at = |x: i32, y: f32| Vec2::new(x as f32, y) * self.tile_size;
            let mut corners = vec![at(first.0, first.1 as f32), at(last.0 + 1, last.1 as f32)];
            corners.extend((end > 0.).then(|| at(last.0 + 1, last.1 as f32 + end)));
            corners.extend((left > 0.).then(|| at(first.0, first.1 as f32 + left)));
            found.push(corners);
        }
        found
    }
    /// From and to in each row, sorted and apart from each other.
    fn runs(&self, art: &Art, tag: &str) -> BTreeMap<i32, Vec<(i32, i32)>> {
        let tagged = Tagged::new(self, art, tag);
        let mut rows: BTreeMap<i32, Vec<(i32, i32)>> = BTreeMap::new();
        let chunks: std::collections::BTreeSet<_> =
            self.layers.iter().flat_map(|layer| layer.cells.chunks().keys().copied()).collect();
        for (cy, cx) in chunks {
            for row in 0..SIDE {
                let mut bits = tagged.row((cy, cx), row as usize);
                while bits != 0 {
                    let from = bits.trailing_zeros();
                    let count = (bits >> from).trailing_ones();
                    bits &= !((((1_u64 << count) - 1) as u32) << from);
                    let (from, count) = (cx * SIDE + from as i32, count as i32);
                    let runs = rows.entry(cy * SIDE + row).or_default();
                    match runs.last_mut() {
                        Some((_, to)) if *to == from => *to += count,
                        _ => runs.push((from, from + count)),
                    }
                }
            }
        }
        rows
    }

    /// What is wrong with the tiles, for a list of problems. Each cause is told once.
    pub(crate) fn problems(&self, art: &Art) -> Vec<String> {
        let mut found = std::collections::BTreeSet::new();
        for layer in &self.layers {
            let tiles = Tiles::new(self, layer, art);
            for (cell, code) in layer.cells.codes() {
                let set = set_of(code);
                let Some(path) = self.sets.get(set) else {
                    found.insert(format!("tiles of set {set}, but there are only {} `sets`", self.sets.len()));
                    continue;
                };
                let picture = &tiles.pictures[set];
                if code & TERRAIN != 0 && tiles.ground(code).is_none() {
                    let name = layer.cells.terrain_names().nth(number_of(code)).unwrap_or_default();
                    let known = closest(name, picture.contents.terrains.keys().map(String::as_str));
                    found.insert(format!("there is no terrain `{name}` in the sheet of {path}; {known}"));
                } else if code & TERRAIN == 0 && number_of(code) >= picture.frames().len() {
                    let (count, [x, y]) = (picture.frames().len(), cell);
                    found.insert(format!("tile {} at {x},{y}, but {path} has only {count}", number_of(code)));
                }
                if found.len() > 20 {
                    break;
                }
            }
        }
        found.into_iter().collect()
    }
}

/// The tiles of a layer together with their sheets.
pub(crate) struct Tiles<'a> {
    pub cells: &'a Cells,
    pub pictures: Vec<Arc<Picture>>,
    /// Which sets have a terrain with this number.
    sets: usize,
    /// For each terrain and each set: whether another terrain counts as the same.
    joins: Vec<Vec<bool>>,
    names: Vec<&'a str>,
}

impl<'a> Tiles<'a> {
    pub fn new(map: &'a Tilemap, layer: &'a TileLayer, art: &Art) -> Self {
        Self::with(&layer.cells, map.sets.iter().map(|path| art.get(path)).collect())
    }
    pub fn with(cells: &'a Cells, pictures: Vec<Arc<Picture>>) -> Self {
        let names: Vec<&str> = cells.terrain_names().collect();
        let mut joins = Vec::new();
        for name in &names {
            for picture in &pictures {
                let ground = picture.contents.terrains.get(*name);
                let joined = |other: &&str| other == name || ground.is_some_and(|g| g.joins.iter().any(|j| j == other));
                joins.push(names.iter().map(joined).collect());
            }
        }
        Self { cells, sets: pictures.len(), pictures, joins, names }
    }
    pub fn has_terrains(&self) -> bool {
        !self.names.is_empty()
    }
    pub fn ground(&self, code: Code) -> Option<&Ground> {
        self.pictures.get(set_of(code))?.contents.terrains.get(self.names[number_of(code)])
    }
    /// Which tile it is, once the neighbours are asked. One that does not exist gets a set of its own.
    fn resolve(&self, code: Code, place: [i32; 2], near: impl Fn(i32, i32) -> Code) -> Code {
        const MISSING: Code = (MISSING_SET as u32) << 16 | 1;
        if code == 0 {
            return 0;
        }
        let set = set_of(code);
        let exists = |number: usize| self.pictures.get(set).is_some_and(|p| number < p.frames().len());
        if code & TERRAIN == 0 {
            return if exists(number_of(code)) { code } else { MISSING };
        }
        let Some(ground) = self.ground(code) else { return MISSING };
        let joins = &self.joins[number_of(code) * self.sets + set];
        let joined = |other: Code| other & TERRAIN != 0 && joins[number_of(other)];
        const AROUND: [(i32, i32); 8] = [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)];
        let mut around = 0;
        for (bit, (x, y)) in AROUND.into_iter().enumerate() {
            if joined(near(x, y)) {
                around |= 1 << bit;
            }
        }
        match ground.tile(around, place[0], place[1], |up| joined(near(0, up))) {
            Some(tile) => (set as u32) << 16 | (tile + 1),
            None => MISSING,
        }
    }
    pub fn at(&self, x: i32, y: i32) -> Code {
        self.resolve(self.cells.code(x, y), [x, y], |dx, dy| self.cells.code(x + dx, y + dy))
    }
    /// All cells of a chunk.
    pub fn chunk(&self, (cy, cx): ChunkPlace) -> Vec<Code> {
        let Some(own) = self.cells.chunks().get(&(cy, cx)) else { return vec![0; (SIDE * SIDE) as usize] };
        if !self.has_terrains() {
            return own.cells.iter().map(|code| self.resolve(*code, [0; 2], |_, _| 0)).collect();
        }
        let around: [_; 9] =
            std::array::from_fn(|i| self.cells.chunks().get(&(cy + i as i32 / 3 - 1, cx + i as i32 % 3 - 1)));
        let code = |x: i32, y: i32| {
            let chunk = (y.div_euclid(SIDE) + 1) * 3 + x.div_euclid(SIDE) + 1;
            around[chunk as usize].map_or(0, |chunk| chunk.cells[place_of(x, y).1])
        };
        let resolved = own.cells.iter().enumerate().map(|(i, own)| {
            let (x, y) = (i as i32 % SIDE, i as i32 / SIDE);
            self.resolve(*own, [cx * SIDE + x, cy * SIDE + y], |dx, dy| code(x + dx, y + dy))
        });
        resolved.collect()
    }
}

/// Which cells have a tag.
pub(crate) struct Tagged<'a> {
    layers: Vec<Tiles<'a>>,
    tag: &'a str,
    /// Of each set: which tiles have it.
    tiles: Vec<Option<Vec<bool>>>,
}

impl<'a> Tagged<'a> {
    pub fn new(map: &'a Tilemap, art: &Art, tag: &'a str) -> Self {
        let pictures: Vec<_> = map.sets.iter().map(|path| art.get(path)).collect();
        let tiles = pictures.iter().map(|p| p.contents.tags.get(tag).cloned()).collect();
        let layers = map.layers.iter().map(|layer| Tiles::with(&layer.cells, pictures.clone())).collect();
        Self { layers, tag, tiles }
    }
    fn has(&self, tiles: &Tiles<'_>, x: i32, y: i32, code: Code) -> bool {
        if code == 0 {
            return false;
        }
        let tagged = |code: Code| {
            let of_set = self.tiles.get(set_of(code)).and_then(Option::as_ref);
            of_set.is_some_and(|bits| bits.get(number_of(code)) == Some(&true))
        };
        if code & TERRAIN == 0 {
            return tagged(code);
        }
        tiles.ground(code).is_some_and(|ground| ground.tags.iter().any(|tag| tag == self.tag))
            || self.tiles.get(set_of(code)).is_some_and(Option::is_some) && tagged(tiles.at(x, y))
    }
    /// A row of a chunk, with a bit for each cell. The lowest bit is at the left.
    pub fn row(&self, (cy, cx): ChunkPlace, row: usize) -> u32 {
        let mut bits = 0;
        for tiles in &self.layers {
            let Some(chunk) = tiles.cells.chunks().get(&(cy, cx)) else { continue };
            let start = row * SIDE as usize;
            for (x, code) in chunk.cells[start..start + SIDE as usize].iter().enumerate() {
                if bits & 1 << x == 0 && self.has(tiles, cx * SIDE + x as i32, cy * SIDE + row as i32, *code) {
                    bits |= 1 << x;
                }
            }
        }
        bits
    }

    /// The border of all tagged cells within a chunk, for shadows: from and to in cells, with what is
    /// tagged on the left.
    pub fn border(&self, (cy, cx): ChunkPlace) -> Vec<[[i32; 2]; 2]> {
        const COUNT: usize = SIDE as usize;
        let own: [u32; COUNT] = std::array::from_fn(|row| self.row((cy, cx), row));
        let (above, below) = (self.row((cy + 1, cx), 0), self.row((cy - 1, cx), COUNT - 1));
        let column = |chunk: i32, bit: usize| {
            (0..COUNT).fold(0_u32, |bits, row| bits | (self.row((cy, chunk), row) >> bit & 1) << row)
        };
        let across = |bit: usize| (0..COUNT).fold(0_u32, |bits, row| bits | (own[row] >> bit & 1) << row);
        let (left, right) = (column(cx - 1, COUNT - 1), column(cx + 1, 0));
        let (x0, y0) = (cx * SIDE, cy * SIDE);
        let mut edges = Vec::new();
        let mut runs = |mut bits: u32, edge: &dyn Fn(i32, i32) -> [[i32; 2]; 2]| {
            while bits != 0 {
                let from = bits.trailing_zeros();
                let count = (bits >> from).trailing_ones();
                bits &= !((((1_u64 << count) - 1) as u32) << from);
                edges.push(edge(from as i32, (from + count) as i32));
            }
        };
        for i in 0..COUNT {
            let at = i as i32;
            let up = if i + 1 < COUNT { own[i + 1] } else { above };
            let down = if i > 0 { own[i - 1] } else { below };
            runs(own[i] & !up, &|a, b| [[x0 + b, y0 + at + 1], [x0 + a, y0 + at + 1]]);
            runs(own[i] & !down, &|a, b| [[x0 + a, y0 + at], [x0 + b, y0 + at]]);
            let here = across(i);
            let before = if i > 0 { across(i - 1) } else { left };
            let after = if i + 1 < COUNT { across(i + 1) } else { right };
            runs(here & !before, &|a, b| [[x0 + at, y0 + b], [x0 + at, y0 + a]]);
            runs(here & !after, &|a, b| [[x0 + at + 1, y0 + a], [x0 + at + 1, y0 + b]]);
        }
        edges
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Image, Sheet, TerrainKind};

    fn art() -> Art {
        let art = Art::default();
        let mut sheet = Sheet::grid(8, 8)
            .tag("solid", [30])
            .tag("ladder", [31])
            .terrain("grass", TerrainKind::Nine, 0..9, &["solid"])
            .terrain("sand", TerrainKind::Sides, 9..25, &[]);
        // Only between the borders of nine tiles.
        let grass = sheet.terrains.get_mut("grass").unwrap();
        grass.vary.insert("4".into(), crate::Frames::from([4, 40, 41]));
        grass.deep.insert("32".into(), crate::Frames::from([42]));
        art.insert("ground.png", Image::new(64, 64), sheet).unwrap();
        art
    }
    fn map(rows: &str) -> Tilemap {
        let legend = [('#', "grass"), ('s', "sand"), ('H', "31"), ('o', "30")];
        Tilemap::from_text("ground.png", rows, &legend).unwrap()
    }

    #[test]
    fn terrains_choose_by_their_neighbours() {
        let map = map("
            .###.
            .###s
            .###.");
        let art = art();
        let tiles = Tiles::new(&map, &map.layers[0], &art);
        let numbers = |y: i32| (1..4).map(|x| number_of(tiles.at(x, y))).collect::<Vec<_>>();
        assert_eq!([numbers(2), numbers(1), numbers(0)], [[0, 1, 2], [3, numbers(1)[1], 5], [6, 7, 8]]);
        assert!([4, 40, 41].contains(&numbers(1)[1]));
        // Another terrain does not count, and the sand is alone.
        assert_eq!(number_of(tiles.at(4, 1)), 9);
        // The same for a whole chunk, also across its border.
        let mut wide = Tilemap::new("ground.png");
        wide.fill(0, [-3, -3, 40, 40], "grass");
        let tiles = Tiles::new(&wide, &wide.layers[0], &art);
        for place in [(0, 0), (-1, 0), (1, 1), (0, -1)] {
            for (i, code) in tiles.chunk(place).into_iter().enumerate() {
                let (x, y) = (place.1 * SIDE + i as i32 % SIDE, place.0 * SIDE + i as i32 / SIDE);
                assert_eq!(code, tiles.at(x, y), "{x},{y}");
                // 32 more of them are above this one, and that is in the next chunk.
                let is_deep = (-2..36).contains(&x) && (-2..=4).contains(&y);
                assert_eq!(code != 0 && number_of(code) == 42, is_deep, "{x},{y}");
            }
        }
    }

    #[test]
    fn few_rectangles_cover_what_is_solid() {
        let mut map = map("
            o.....
            o..##H
            ######");
        let art = art();
        assert_eq!(map.blocks(&art, "solid"), [[0, 0, 6, 1], [0, 1, 1, 2], [3, 1, 2, 1]]);
        assert_eq!(map.cells_with(&art, "ladder"), [[5, 1]]);
        assert!(map.is_tagged(&art, [3, 1], "solid") && !map.is_tagged(&art, [5, 1], "solid"));
        // Another layer counts too, and a chunk border does not show.
        map.fill(2, [0, 0, 100, 3], 30);
        assert_eq!(map.rects(&art, "solid"), [rect2(0., 0., 100., 3.)]);
        assert_eq!(map.tile_size(2., 0.5).rects(&art, "solid"), [rect2(0., 0., 200., 1.5)]);
    }

    #[test]
    fn a_slope_of_many_tiles_is_one_shape() {
        let mut sheet = Sheet::grid(8, 8);
        sheet.slopes = BTreeMap::from([(1, [0., 1.]), (2, [0., 0.5]), (3, [0.5, 1.])]);
        let art = Art::default();
        art.insert("ground.png", Image::new(64, 64), sheet).unwrap();
        let legend = [('/', "1"), ('\\', "1x"), ('a', "2"), ('b', "3")];
        let slopes = |rows: &str| Tilemap::from_text("ground.png", rows, &legend).unwrap().slopes(&art);
        let point = |x: f32, y: f32| Vec2::new(x, y);
        // Up over two tiles, and down again.
        let hill = slopes("./\\.\n/..\\");
        assert_eq!(hill[0], [point(0., 0.), point(2., 1.), point(2., 2.)]);
        assert_eq!(hill[1], [point(2., 1.), point(4., 0.), point(2., 2.)]);
        // Half as steep, and what does not go on is another one.
        let long = slopes("ab\nba");
        assert_eq!(long.len(), 3);
        assert!(long.contains(&vec![point(0., 1.), point(2., 1.), point(2., 2.)]), "{long:?}");
    }

    #[test]
    fn the_border_goes_around() {
        let mut map = Tilemap::new("ground.png");
        map.fill(0, [30, 1, 4, 2], 30);
        let art = art();
        let tagged = Tagged::new(&map, &art, "solid");
        let edges = [tagged.border((0, 0)), tagged.border((0, 1))].concat();
        // Two chunks: twice above and below, and one at each end.
        assert_eq!(edges.len(), 6);
        // What is solid lies on the left of every edge, so the area is positive.
        let area: i32 = edges.iter().map(|[a, b]| a[0] * b[1] - a[1] * b[0]).sum();
        assert_eq!(area / 2, 8);
    }

    #[test]
    fn tiles_that_do_not_exist() {
        let mut map = map("#");
        map.set(0, [1, 0], 99);
        map.set(0, [2, 0], "gras");
        map.set(0, [3, 0], Tile::new(1).of_set(4));
        let problems = map.problems(&art()).join("\n");
        for part in ["tile 99 at 1,0", "no terrain `gras`", "did you mean `grass`", "tiles of set 4"] {
            assert!(problems.contains(part), "{part} in {problems}");
        }
    }
}
