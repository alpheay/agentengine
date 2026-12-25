//! The cells of a tile map: which tile lies where, in chunks that copies of a world share.
use agentengine_reflect::{FieldShape, Kind, Part, Reader, Reflect, Shape, Shapes, StateHash, TypeKind, Value, json};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

/// What lies in a cell. A file and `set` can write it as text: `12` is tile 12 of the first set, `1:12xy` is
/// one of the second set, mirrored in both directions, and `grass` is the terrain of this name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub kind: TileKind,
    /// Which of the `sets` of the map has it.
    pub set: u8,
    /// Mirrored from left to right. Text: `x`.
    pub flip_x: bool,
    /// Mirrored from top to bottom. Text: `y`.
    pub flip_y: bool,
    /// Mirrored at the line from the upper left to the lower right, before the other two. Together they make
    /// quarter turns: `tx` is one to the right. Text: `t`.
    pub turn: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TileKind {
    /// The number of a frame in the sheet of the set, up to 65534.
    Number(u32),
    /// The neighbours decide which tile it is, see [`Terrain`](crate::Terrain).
    Terrain(String),
}

impl Tile {
    pub fn new(number: u32) -> Self {
        Self { kind: TileKind::Number(number), set: 0, flip_x: false, flip_y: false, turn: false }
    }
    pub fn terrain(name: &str) -> Self {
        Self { kind: TileKind::Terrain(name.to_owned()), ..Self::new(0) }
    }
    pub fn of_set(mut self, set: u8) -> Self {
        self.set = set;
        self
    }
    /// From text, as in a file. `None` when it cannot be a tile.
    pub fn parse(text: &str) -> Option<Self> {
        let (set, tile) = match text.split_once(':') {
            Some((set, tile)) => (set.parse().ok().filter(|set| *set < MISSING_SET)?, tile),
            None => (0, text),
        };
        let digits = tile.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            let fits = is_terrain_name(tile);
            return fits.then(|| Self::terrain(tile).of_set(set));
        }
        let mut read = Self::new(tile[..digits].parse().ok().filter(|n| *n <= LAST)?).of_set(set);
        for flag in tile[digits..].chars() {
            match flag {
                'x' => read.flip_x = true,
                'y' => read.flip_y = true,
                't' => read.turn = true,
                _ => return None,
            }
        }
        Some(read)
    }
}

/// Whether text can stand for a terrain among the tiles of a file.
pub(crate) fn is_terrain_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

impl From<u32> for Tile {
    fn from(number: u32) -> Self {
        Self::new(number)
    }
}
/// As in a file. Text that is no number is the name of a terrain.
impl From<&str> for Tile {
    fn from(text: &str) -> Self {
        Self::parse(text).unwrap_or_else(|| Self::terrain(text))
    }
}
impl fmt::Display for Tile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.set > 0 {
            write!(f, "{}:", self.set)?;
        }
        match &self.kind {
            TileKind::Terrain(name) => f.write_str(name),
            TileKind::Number(number) => {
                write!(f, "{number}")?;
                [(self.flip_x, "x"), (self.flip_y, "y"), (self.turn, "t")]
                    .iter()
                    .try_for_each(|(on, letter)| f.write_str(if *on { letter } else { "" }))
            }
        }
    }
}

/// Cells of a chunk from left to right, and from bottom to top.
pub(crate) const SIDE: i32 = 32;
pub(crate) const FLIP_X: u32 = 1 << 31;
pub(crate) const FLIP_Y: u32 = 1 << 30;
pub(crate) const TURN: u32 = 1 << 29;
pub(crate) const TERRAIN: u32 = 1 << 28;
/// Stands for tiles that do not exist.
pub(crate) const MISSING_SET: u8 = 255;
const LAST: u32 = 65534;

/// A cell as a number: the flags above, 8 bits for the set, and 16 for one more than the number of the
/// tile or of the terrain. 0 is empty.
pub(crate) type Code = u32;
pub(crate) fn set_of(code: Code) -> usize {
    (code >> 16 & 255) as usize
}
pub(crate) fn number_of(code: Code) -> usize {
    (code & 0xffff) as usize - 1
}

#[derive(Clone)]
pub(crate) struct Chunk {
    pub cells: [Code; (SIDE * SIDE) as usize],
    /// Of all cells, kept up to date with every change, so that the hash of a large map costs nothing.
    sum: u64,
    used: u32,
}

/// The place of a chunk: its row first, so that a map of them goes from bottom to top.
pub(crate) type ChunkPlace = (i32, i32);

pub(crate) fn place_of(x: i32, y: i32) -> (ChunkPlace, usize) {
    let within = y.rem_euclid(SIDE) * SIDE + x.rem_euclid(SIDE);
    ((y.div_euclid(SIDE), x.div_euclid(SIDE)), within as usize)
}

/// Which tile lies in which cell. Cell `[0, 0]` is at the place of the entity, and Y goes up. There is no
/// border: a map grows where a tile is set.
///
/// In a file the highest row comes first, like in a picture. With a `legend` a letter is a cell:
///
/// ```toml
/// rows = ["....", "..##", "####"]
/// legend = { "#" = "grass", "o" = 12 }      # A dot and a space are empty.
/// ```
///
/// A letter can stand for an entity instead: write `o = "."` here and `at = { letter = "o", rows = "$plan" }` there,
/// with the rows as one of the `values` of the scene.
///
/// Without one, tiles have spaces between them, and `5*3` is five times tile 3:
///
/// ```toml
/// at = [-2, 0]                              # The cell at the lower left, [0, 0] if it is not given.
/// rows = ["2*. 12 12x", "4*grass"]
/// ```
///
/// A path such as `cells/3,-1` reads and changes one cell.
#[derive(Clone, Default)]
pub struct Cells {
    chunks: BTreeMap<ChunkPlace, Arc<Chunk>>,
    /// Names, and what they add to the sum. The order depends on the past, so nobody may see it.
    terrains: Vec<(String, u64)>,
}

impl Cells {
    pub fn get(&self, [x, y]: [i32; 2]) -> Option<Tile> {
        self.decode(self.code(x, y))
    }
    pub fn set(&mut self, cell: [i32; 2], tile: impl Into<Tile>) {
        let code = self.encode(&tile.into());
        self.put(cell, code);
    }
    pub fn clear(&mut self, cell: [i32; 2]) {
        self.put(cell, 0);
    }
    /// From the lower left cell: x, y, width and height.
    pub fn fill(&mut self, [x, y, width, height]: [i32; 4], tile: impl Into<Tile>) {
        let code = self.encode(&tile.into());
        for y in y..y + height {
            for x in x..x + width {
                self.put([x, y], code);
            }
        }
    }
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
    /// How many cells have a tile.
    pub fn count(&self) -> usize {
        self.chunks.values().map(|chunk| chunk.used as usize).sum()
    }
    /// The smallest rectangle around all tiles: x, y, width and height.
    pub fn bounds(&self) -> Option<[i32; 4]> {
        let (mut low, mut high) = ([i32::MAX; 2], [i32::MIN; 2]);
        for ([x, y], _) in self.codes() {
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x), high[1].max(y)];
        }
        let long = |axis: usize| high[axis].saturating_sub(low[axis]).saturating_add(1);
        (low[0] <= high[0]).then(|| [low[0], low[1], long(0), long(1)])
    }
    /// All tiles, chunk by chunk and always in the same order.
    pub fn iter(&self) -> impl Iterator<Item = ([i32; 2], Tile)> {
        self.codes().filter_map(|(cell, code)| Some((cell, self.decode(code)?)))
    }

    pub(crate) fn chunks(&self) -> &BTreeMap<ChunkPlace, Arc<Chunk>> {
        &self.chunks
    }
    pub(crate) fn terrain_names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.terrains.iter().map(|(name, _)| name.as_str())
    }
    pub(crate) fn code(&self, x: i32, y: i32) -> Code {
        let (chunk, within) = place_of(x, y);
        self.chunks.get(&chunk).map_or(0, |chunk| chunk.cells[within])
    }
    pub(crate) fn codes(&self) -> impl Iterator<Item = ([i32; 2], Code)> {
        self.chunks.iter().flat_map(|((cy, cx), chunk)| {
            let used = chunk.cells.iter().enumerate().filter(|(_, code)| **code != 0);
            used.map(move |(i, code)| ([cx * SIDE + i as i32 % SIDE, cy * SIDE + i as i32 / SIDE], *code))
        })
    }

    fn encode(&mut self, tile: &Tile) -> Code {
        let number = match &tile.kind {
            TileKind::Number(number) => (*number).min(LAST) + 1,
            TileKind::Terrain(name) => {
                let known = self.terrains.iter().position(|(known, _)| known == name);
                let number = known.unwrap_or_else(|| {
                    let mut hash = StateHash::new();
                    hash.bytes(name.as_bytes());
                    self.terrains.push((name.clone(), hash.finish()));
                    self.terrains.len() - 1
                });
                TERRAIN | (number as u32 + 1)
            }
        };
        let flag = |on: bool, bit: u32| if on { bit } else { 0 };
        let flags = flag(tile.flip_x, FLIP_X) | flag(tile.flip_y, FLIP_Y) | flag(tile.turn, TURN);
        flags | u32::from(tile.set) << 16 | number
    }
    fn decode(&self, code: Code) -> Option<Tile> {
        if code == 0 {
            return None;
        }
        let kind = match code & TERRAIN {
            0 => TileKind::Number(number_of(code) as u32),
            _ => TileKind::Terrain(self.terrains[number_of(code)].0.clone()),
        };
        let has = |bit: u32| code & bit != 0;
        Some(Tile { kind, set: set_of(code) as u8, flip_x: has(FLIP_X), flip_y: has(FLIP_Y), turn: has(TURN) })
    }

    fn put(&mut self, [x, y]: [i32; 2], code: Code) {
        let (place, within) = place_of(x, y);
        let old = self.chunks.get(&place).map_or(0, |chunk| chunk.cells[within]);
        if old == code {
            return;
        }
        let part = |code: Code| self.part_of_sum(within, code);
        let change = part(old) ^ part(code);
        let empty = || Arc::new(Chunk { cells: [0; (SIDE * SIDE) as usize], sum: 0, used: 0 });
        let chunk = Arc::make_mut(self.chunks.entry(place).or_insert_with(empty));
        chunk.cells[within] = code;
        chunk.sum ^= change;
        chunk.used = chunk.used + u32::from(old == 0) - u32::from(code == 0);
        if chunk.used == 0 {
            self.chunks.remove(&place);
        }
    }
    /// The same for two maps with the same tiles, also when their terrains have other numbers.
    fn part_of_sum(&self, within: usize, code: Code) -> u64 {
        if code == 0 {
            return 0;
        }
        let mut hash = StateHash::new();
        hash.word(within as u64);
        match code & TERRAIN {
            0 => hash.word(code.into()),
            _ => {
                hash.word(u64::from(code & !0xffff));
                hash.word(self.terrains[number_of(code)].1);
            }
        }
        hash.finish()
    }

    /// The lower left cell, and the rows from the highest to the lowest.
    fn rows(&self) -> ([i32; 2], Vec<String>) {
        let Some([left, low, width, height]) = self.bounds() else { return ([0, 0], Vec::new()) };
        let row = |y: i32| {
            let mut runs: Vec<(usize, Code)> = Vec::new();
            for x in left..left + width {
                let code = self.code(x, y);
                match runs.last_mut() {
                    Some((count, last)) if *last == code => *count += 1,
                    _ => runs.push((1, code)),
                }
            }
            let text = |(count, code): &(usize, Code)| {
                let tile = self.decode(*code).map_or(".".to_owned(), |tile| tile.to_string());
                if *count == 1 { tile } else { format!("{count}*{tile}") }
            };
            // What is empty at the end needs no words, but the row does.
            let end = runs.len() - usize::from(runs.len() > 1 && runs.last().is_some_and(|(_, code)| *code == 0));
            runs[..end].iter().map(text).collect::<Vec<_>>().join(" ")
        };
        ([left, low], (low..low + height).rev().map(row).collect())
    }

    /// The same as `rows` with a `legend` in a file.
    pub(crate) fn read_rows(
        &mut self,
        [left, low]: [i32; 2],
        rows: &[&str],
        legend: Option<&BTreeMap<char, Option<Tile>>>,
        problem: &mut dyn FnMut(usize, String, String),
    ) {
        for (i, row) in rows.iter().enumerate() {
            let y = low + (rows.len() - 1 - i) as i32;
            let mut x = left;
            if let Some(legend) = legend {
                for letter in row.chars() {
                    let named = legend.get(&letter);
                    match named.or_else(|| legend.get(&'*').filter(|_| !matches!(letter, '.' | ' '))) {
                        Some(Some(tile)) => self.set([x, y], tile.clone()),
                        None if !matches!(letter, '.' | ' ') => {
                            problem(
                                i,
                                format!("the legend has no `{letter}`"),
                                "add it, with \".\" as its tile if it only marks a place, or `\"*\" = \".\"` for all others".into(),
                            );
                        }
                        _ => {}
                    }
                    x += 1;
                }
                continue;
            }
            for token in row.split_whitespace() {
                let (count, tile) = match token.split_once('*') {
                    Some((count, tile)) => (count.parse::<i32>().ok().filter(|n| (1..=1_000_000).contains(n)), tile),
                    None => (Some(1), token),
                };
                let tile = if tile == "." { Some(None) } else { Tile::parse(tile).map(Some) };
                let (Some(count), Some(tile)) = (count, tile) else {
                    let fix = "write a number such as `12`, `1:12x`, `5*12`, the name of a terrain, or a dot; \
                               when every letter is a cell, add a `legend`";
                    problem(i, format!("`{token}` is not a tile"), fix.into());
                    continue;
                };
                if let Some(tile) = tile {
                    self.fill([x, y, count, 1], tile);
                }
                x += count;
            }
        }
    }
}

impl PartialEq for Cells {
    fn eq(&self, other: &Self) -> bool {
        let same = |((a, one), (b, two)): ((&ChunkPlace, &Arc<Chunk>), (&ChunkPlace, &Arc<Chunk>))| {
            a == b && (Arc::ptr_eq(one, two) || one.sum == two.sum && one.used == two.used)
        };
        self.chunks.len() == other.chunks.len()
            && self.chunks.iter().zip(&other.chunks).all(same)
            // The sums are good for a quick no. A yes has to be sure.
            && self.iter().eq(other.iter())
    }
}

impl fmt::Debug for Cells {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (at, rows) = self.rows();
        f.debug_struct("Cells").field("at", &at).field("rows", &rows).finish()
    }
}

const PARTS: [&str; 3] = ["at", "rows", "legend"];

impl Reflect for Cells {
    fn part_kind(&self) -> Kind {
        Kind::Leaf
    }
    fn to_value(&self) -> Value {
        let (at, rows) = self.rows();
        json!({ "at": at, "rows": rows })
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.word(self.chunks.len() as u64);
        for ((cy, cx), chunk) in &self.chunks {
            hash.int((*cy).into());
            hash.int((*cx).into());
            hash.word(chunk.sum);
        }
    }
    fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
        let (at, rows) = self.rows();
        visit(Part { key: "at", item: &at, saved: true });
        visit(Part { key: "rows", item: &rows, saved: true });
    }
    fn with_part(&self, key: &str, visit: &mut dyn FnMut(&dyn Reflect)) -> bool {
        if let Some(cell) = cell(key) {
            visit(&self.get(cell).map_or(".".to_owned(), |tile| tile.to_string()));
            return true;
        }
        let mut found = false;
        self.each_part(&mut |part| {
            if part.key == key {
                found = true;
                visit(part.item);
            }
        });
        found
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        match path {
            [] => {
                if let Some(new) = Self::from_value(value, reader) {
                    *self = new;
                }
            }
            [key] if cell(key).is_some() => {
                let place = cell(key).expect("it was just one");
                match tile_from(value) {
                    Some(Some(tile)) => self.set(place, tile),
                    Some(None) => self.clear(place),
                    None => reader.expected("a tile such as 12, \"1:12x\" or \"grass\", or \".\"", value),
                }
            }
            _ => reader.problem(
                format!("`{}` cannot be changed alone", path.join("/")),
                "set one cell, such as `cells/3,-1`, or all `cells` with `at` and `rows`",
            ),
        }
    }
    fn copy_state(&self, _: &mut Reader) -> Option<Self> {
        Some(self.clone())
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let only_rows = value.is_array() || value.is_string();
        let map = match value {
            Value::Object(map) => map.clone(),
            _ if only_rows => [("rows".to_owned(), value.clone())].into_iter().collect(),
            _ => {
                reader.expected("tiles, such as { rows = [\"..#\"], legend = { \"#\" = \"grass\" } }", value);
                return None;
            }
        };
        for key in map.keys().filter(|key| !PARTS.contains(&key.as_str())) {
            reader.unknown("Cells", key, &PARTS);
        }
        let at = map.get("at").map_or(Some([0, 0]), |at| reader.within("at", |r| <[i32; 2]>::from_value(at, r)))?;
        let rows = match map.get("rows") {
            None => Vec::new(),
            // Text with several lines. Those in a file rarely end where the text does.
            Some(Value::String(text)) => text.trim_matches('\n').trim_end().lines().map(str::to_owned).collect(),
            Some(rows) => reader.within("rows", |r| Vec::<String>::from_value(rows, r))?,
        };
        let legend = map.get("legend").map(|legend| reader.within("legend", |r| read_legend(legend, r)));
        let mut cells = Self::default();
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        cells.read_rows(at, &rows, legend.as_ref(), &mut |row, cause, fix| {
            reader.within("rows", |r| r.within(&row.to_string(), |r| r.problem(cause, fix)));
        });
        Some(cells)
    }
    fn when_absent(_: bool) -> Option<Self> {
        Some(Self::default())
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        let field = |name, doc, shape| FieldShape {
            name,
            doc,
            shape,
            default: Some(Value::Null),
            min: None,
            max: None,
            transient: false,
            added: false,
        };
        let doc = "Which tile lies in which cell. Set one with a path such as `cells/3,-1`.";
        shapes.named(std::any::type_name::<Self>(), "Cells", doc, |_| {
            let text = || Box::new(Shape::Text);
            let rows = "From the highest to the lowest. Tiles with spaces between: `12`, `1:12x`, `5*12`, a terrain \
                        such as `grass`, or a dot. With a legend every letter is a cell.";
            TypeKind::Struct {
                list: false,
                fields: vec![
                    field("at", "The cell at the lower left.", Shape::Array(Box::new(Shape::Whole("i32")), 2)),
                    field("rows", rows, Shape::List(text())),
                    field(
                        "legend",
                        "The tile that a letter stands for. `\".\"` is none: the letter marks a place for an entity. The letter \
                         `*` stands for all that are not named, but a dot stays empty: name it as `\".\"` for a tile there.",
                        Shape::Map(text()),
                    ),
                ],
            }
        })
    }
}

/// `3,-1`.
fn cell(key: &str) -> Option<[i32; 2]> {
    let (x, y) = key.split_once(',')?;
    Some([x.trim().parse().ok()?, y.trim().parse().ok()?])
}
/// `Some(None)` is empty.
fn tile_from(value: &Value) -> Option<Option<Tile>> {
    match value {
        Value::Null => Some(None),
        Value::String(text) if text == "." || text.is_empty() => Some(None),
        Value::String(text) => Tile::parse(text).map(Some),
        other => other.as_u64().filter(|n| *n <= LAST.into()).map(|n| Some(Tile::new(n as u32))),
    }
}
fn read_legend(value: &Value, reader: &mut Reader) -> BTreeMap<char, Option<Tile>> {
    let mut legend = BTreeMap::new();
    let Some(map) = value.as_object() else {
        reader.expected("letters with their tiles, such as { \"#\" = \"grass\" }", value);
        return legend;
    };
    for (key, value) in map {
        reader.within(key, |reader| {
            let mut letters = key.chars();
            match (letters.next(), letters.next(), tile_from(value)) {
                (Some(letter), None, Some(tile)) => drop(legend.insert(letter, tile)),
                (_, _, None) => reader.expected("a tile such as 12, \"1:12x\" or \"grass\"", value),
                _ => reader.problem("a letter of the legend is one letter", "name each kind of tile with one letter"),
            }
        });
    }
    legend
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_reflect::{parse, state_hash, write};

    #[test]
    fn tiles_are_text_and_back() {
        for text in ["0", "12", "1:12xy", "7t", "grass", "2:cave_wall"] {
            assert_eq!(Tile::parse(text).unwrap().to_string(), text);
        }
        for text in ["", ".", "12q", "x:3", "255:1", "70000", "*", "3 4"] {
            assert_eq!(Tile::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_map_in_a_file() {
        let drawn: Cells = parse(&json!({
            "at": [-1, 2], "rows": ["..o", "####"], "legend": { "#": "grass", "o": 12 }
        }))
        .unwrap();
        assert_eq!(drawn.get([1, 3]), Some(Tile::new(12)));
        assert_eq!(drawn.get([-1, 2]), Some(Tile::terrain("grass")));
        assert_eq!(drawn.bounds(), Some([-1, 2, 4, 2]));
        assert_eq!(drawn.to_value(), json!({ "at": [-1, 2], "rows": ["2*. 12", "4*grass"] }));
        let again: Cells = parse(&drawn.to_save()).unwrap();
        assert_eq!((state_hash(&again), &again), (state_hash(&drawn), &drawn));

        let wrong = parse::<Cells>(&json!({ "rows": ["12 1q", "..##"] })).unwrap_err().to_string();
        assert!(wrong.contains("rows/0: `1q` is not a tile") && wrong.contains("add a `legend`"), "{wrong}");
        let others: Cells = parse(&json!({ "rows": ["#?.x"], "legend": { "#": 1, "*": "." } })).unwrap();
        assert_eq!(others.bounds(), Some([0, 0, 1, 1]), "all other letters are for something else");
        let wrong = parse::<Cells>(&json!({ "rows": ["#?"], "legend": { "#": 1 } })).unwrap_err().to_string();
        assert!(wrong.contains("rows/0: the legend has no `?`"), "{wrong}");
    }

    #[test]
    fn one_cell_by_its_path() {
        let mut cells = Cells::default();
        write(&mut cells, "-40,70", "\"3x\"").unwrap();
        assert_eq!(cells.get([-40, 70]).unwrap().to_string(), "3x");
        assert_eq!(agentengine_reflect::find(&cells, "-40,70").unwrap()[0].1, json!("3x"));
        write(&mut cells, "-40,70", "\".\"").unwrap();
        assert!(cells.is_empty());
        assert_eq!(cells, Cells::default());
    }

    #[test]
    fn the_hash_only_knows_the_tiles() {
        // The way to a map must not matter, and terrains get their numbers by the way.
        let (mut one, mut two) = (Cells::default(), Cells::default());
        one.fill([-3, -3, 6, 6], "grass");
        one.set([0, 0], "stone");
        two.set([0, 0], "stone");
        two.set([50, 50], 3);
        for y in (-3..3).rev() {
            for x in -3..3 {
                if [x, y] != [0, 0] {
                    two.set([x, y], "grass");
                }
            }
        }
        assert!(one != two && state_hash(&one) != state_hash(&two));
        two.clear([50, 50]);
        assert_eq!((state_hash(&one), &one), (state_hash(&two), &two));
        let before = one.clone();
        one.set([1, 1], "stone");
        assert!(before != one && before == two);
    }
}
