//! A board of hexagons or squares, made from a plan of letters, with pieces that hop over it and dice that roll.
//!
//! The rules are done at once: [`go`] changes the `cell` of a piece and [`throw`] gives the number of a die. The
//! pictures follow in [`step`].
use agentengine_game::prelude::*;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// Column and row. `[0, 0]` is the lower left one. Of hexagons, each second row lies half a cell further to the right.
pub type Cell = [i32; 2];

/// The board. The first one in the world counts. Its entity is at the lower left corner. [`settle`] lays its tiles.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Board {
    /// One letter for a cell, the uppermost row first. A space and a dot are holes. `g` grass, `f` forest, `h` hills,
    /// `m` mountain, `w` water, `c` corn, `d` desert, `s` snow, `b` bog, `e` earth, `l` lava, `p` paving, `o` plain.
    pub rows: String,
    pub form: Form,
    /// How wide a cell is, in units.
    #[reflect(min = 0.01)]
    pub cell: f32,
    /// Other letters, or another meaning of these.
    pub lands: BTreeMap<String, Land>,
    /// Of the tiles. What marks them is one higher, and pieces are two higher.
    pub layer: i32,
}

impl Default for Board {
    fn default() -> Self {
        Self { rows: String::new(), form: Form::Hexagons, cell: 1., lands: BTreeMap::new(), layer: 0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Form {
    /// With a corner above. Six neighbours.
    #[default]
    Hexagons,
    /// Four neighbours.
    Squares,
}

/// What a letter means.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Land {
    /// A frame of `sprites/board/hexagons.webp` and `squares.webp`, or the path of a picture of your own.
    pub tile: String,
    /// How many points a step into it takes. 0 lets nobody in.
    pub cost: u32,
    pub tint: Color,
}

impl Default for Land {
    fn default() -> Self {
        Self { tile: "plain".into(), cost: 1, tint: Color::WHITE }
    }
}

/// Which cell a tile belongs to. [`settle`] makes the tiles.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "board_tile")]
pub struct Tile {
    pub cell: Cell,
}

/// Somebody or something that stands in a cell.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Piece {
    /// Where it is for the rules. Its picture may still be on the way. Without one it takes the cell at its place.
    pub cell: Option<Cell>,
    /// Its place in the cell, from the middle, such as for two that share it.
    pub spot: Vec2,
    /// Nobody else can go into its cell or through it.
    pub solid: bool,
    /// From one cell to the next.
    #[reflect(min = 0.01)]
    pub seconds: f32,
    /// How high it hops. Its part `body` does, so that its shadow stays below.
    pub hop: f32,
    #[reflect(memory)]
    pub way: Way,
}

impl Default for Piece {
    fn default() -> Self {
        Self { cell: None, spot: Vec2::ZERO, solid: true, seconds: 0.26, hop: 0.34, way: Way::default() }
    }
}

/// How the picture of a piece gets to where the rules have it already.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Way {
    pub cells: Vec<Cell>,
    pub from: Vec2,
    pub time: f32,
    pub placed: bool,
    /// Seconds since it has landed, for a moment in which it is squashed.
    pub landed: Option<f32>,
}

/// A die. Its parts are `shadow`, `body` and `pips`, see the prefab `board/die`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Die {
    /// What is up when it lies, from 1 to 6.
    #[reflect(min = 1, max = 6)]
    pub value: u32,
    /// How long it rolls.
    #[reflect(min = 0.1)]
    pub seconds: f32,
    /// How high it flies at first.
    pub height: f32,
    #[reflect(memory)]
    pub throw: Option<Throw>,
}

impl Default for Die {
    fn default() -> Self {
        Self { value: 1, seconds: 0.95, height: 0.9, throw: None }
    }
}

/// A die in the air.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Throw {
    pub from: Vec2,
    pub to: Vec2,
    pub time: f32,
}

/// What has been seen in this tick, for sounds and for what comes next.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Event {
    /// A piece has landed in a cell. `last` is where it wanted to go.
    Landed { who: Entity, cell: Cell, last: bool },
    /// A die has hit the table, from 1 for hard to 0.
    Knocked { who: Entity, force: f32 },
    /// A die has come to rest.
    Rolled { who: Entity, value: u32 },
}

pub fn types(types: &mut Types) {
    types.add::<Board>().add::<Tile>().add::<Piece>().add::<Die>();
}

const DT: f32 = Tick::DT as f32;
/// Half the way from corner to corner of a hexagon that is 1 wide: one through the root of 3.
const RADIUS: f32 = 0.577_350_3;
/// What the letters mean, how much a step costs, and how many pictures there are of it.
const LANDS: [(char, &str, u32, u32); 13] = [
    ('g', "grass", 1, 3),
    ('f', "forest", 2, 3),
    ('h', "hills", 2, 2),
    ('m', "mountain", 3, 2),
    ('w', "water", 0, 2),
    ('c', "field", 1, 2),
    ('d', "desert", 1, 2),
    ('s', "snow", 2, 2),
    ('b', "swamp", 2, 1),
    ('e', "dirt", 1, 1),
    ('l', "lava", 0, 1),
    ('p', "stone", 1, 1),
    ('o', "plain", 1, 1),
];

/// The board for one question, with its place.
struct Table<'a> {
    board: &'a Board,
    rows: Vec<Vec<char>>,
    corner: Vec2,
}

impl<'a> Table<'a> {
    fn new(world: &'a World) -> Option<Self> {
        let (entity, board) = world.first::<Board>()?;
        let corner = world.get::<Transform2>(entity).map_or(Vec2::ZERO, |place| place.position);
        let rows = board.rows.lines().map(|row| row.chars().collect()).filter(|row: &Vec<char>| !row.is_empty());
        Some(Self { board, rows: rows.collect(), corner })
    }
    /// `None` for a hole and beside the board.
    fn letter(&self, cell: Cell) -> Option<char> {
        let row = (self.rows.len() as i32).checked_sub(1)?.checked_sub(cell[1])?;
        let letter = self.rows.get(usize::try_from(row).ok()?)?.get(usize::try_from(cell[0]).ok()?).copied()?;
        (!matches!(letter, ' ' | '.')).then_some(letter)
    }
    fn land(&self, cell: Cell) -> Option<Land> {
        let letter = self.letter(cell)?;
        if let Some(land) = self.board.lands.get(letter.encode_utf8(&mut [0; 4]) as &str) {
            return Some(land.clone());
        }
        let known = LANDS.iter().find(|(name, ..)| *name == letter);
        Some(known.map_or_else(Land::default, |(_, tile, cost, _)| Land {
            tile: (*tile).into(),
            cost: *cost,
            ..Land::default()
        }))
    }
    fn cells(&self) -> impl Iterator<Item = Cell> + '_ {
        let size = self.rows.len();
        let all = self.rows.iter().enumerate();
        let all = all.flat_map(move |(row, text)| (0..text.len()).map(move |x| [x as i32, (size - 1 - row) as i32]));
        all.filter(|cell| self.letter(*cell).is_some())
    }
    fn middle(&self, [x, y]: Cell) -> Vec2 {
        let (x_, y_) = (x as f32, y as f32);
        let at = match self.board.form {
            Form::Hexagons => Vec2::new(x_ + 0.5 + 0.5 * (y & 1) as f32, RADIUS * (1. + 1.5 * y_)),
            Form::Squares => Vec2::new(x_ + 0.5, y_ + 0.5),
        };
        self.corner + at * f64::from(self.board.cell)
    }
    fn cell_at(&self, place: Vec2) -> Cell {
        let at = (place - self.corner) / f64::from(self.board.cell);
        if self.board.form == Form::Squares {
            return [at.x.floor() as i32, at.y.floor() as i32];
        }
        // A hexagon is what is nearest to its middle.
        let row = ((at.y / RADIUS - 1.) / 1.5).round() as i32;
        let near = (row - 1..=row + 1).flat_map(|y| {
            let x = (at.x - 0.5 - 0.5 * (y & 1) as f32).round() as i32;
            (x - 1..=x + 1).map(move |x| [x, y])
        });
        let far = |cell: &Cell| self.middle(*cell).distance_squared_to(place);
        near.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or_default()
    }
}

/// The cells beside a cell, on the board or not.
fn beside(form: Form, [x, y]: Cell) -> Vec<Cell> {
    let side = y & 1;
    match form {
        Form::Hexagons => {
            vec![
                [x + 1, y],
                [x + side, y + 1],
                [x + side - 1, y + 1],
                [x - 1, y],
                [x + side - 1, y - 1],
                [x + side, y - 1],
            ]
        }
        Form::Squares => vec![[x + 1, y], [x, y + 1], [x - 1, y], [x, y - 1]],
    }
}

/// How many steps lie between two cells, over holes and water too.
pub fn distance(form: Form, a: Cell, b: Cell) -> u32 {
    let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    if form == Form::Squares {
        return dx.unsigned_abs() + dy.unsigned_abs();
    }
    let slant = |[x, y]: Cell| x - (y - (y & 1)) / 2;
    let q = slant(b) - slant(a);
    (q.unsigned_abs() + dy.unsigned_abs() + (q + dy).unsigned_abs()) / 2
}

/// The middle of a cell.
pub fn middle(world: &World, cell: Cell) -> Vec2 {
    Table::new(world).map_or(Vec2::ZERO, |table| table.middle(cell))
}
/// The cell at a place, such as `input.pointer2()`. `None` beside the board and in a hole.
pub fn cell_at(world: &World, place: Vec2) -> Option<Cell> {
    let table = Table::new(world)?;
    Some(table.cell_at(place)).filter(|cell| table.letter(*cell).is_some())
}
/// All cells of the board.
pub fn cells(world: &World) -> Vec<Cell> {
    Table::new(world).map_or(Vec::new(), |table| table.cells().collect())
}
/// The cells beside a cell that are on the board.
pub fn around(world: &World, cell: Cell) -> Vec<Cell> {
    let Some(table) = Table::new(world) else { return Vec::new() };
    beside(table.board.form, cell).into_iter().filter(|cell| table.letter(*cell).is_some()).collect()
}
/// The letter of a cell.
pub fn letter(world: &World, cell: Cell) -> Option<char> {
    Table::new(world)?.letter(cell)
}
/// The entity of the tile, to tint it or to lift it.
pub fn tile(world: &World, cell: Cell) -> Option<Entity> {
    world.find(&name_of(cell))
}
/// Who stands in a cell.
pub fn at(world: &World, cell: Cell) -> Vec<Entity> {
    world.all::<Piece>().filter(|(_, piece)| piece.cell == Some(cell)).map(|(who, _)| who).collect()
}

fn name_of([x, y]: Cell) -> String {
    format!("tile-{x}-{y}")
}

/// Another land for a cell, or `' '` for a hole.
pub fn change(world: &mut World, cell: Cell, letter: char) {
    let Some(entity) = world.first::<Board>().map(|(entity, _)| entity) else { return };
    let Some(board) = world.get_mut::<Board>(entity) else { return };
    let mut rows: Vec<Vec<char>> =
        board.rows.lines().map(|row| row.chars().collect()).filter(|row: &Vec<char>| !row.is_empty()).collect();
    let row = rows.len() as i32 - 1 - cell[1];
    let place = usize::try_from(row).ok().and_then(|row| rows.get_mut(row));
    if let Some(place) = place.and_then(|row| row.get_mut(usize::try_from(cell[0]).ok()?)) {
        *place = letter;
    }
    board.rows = rows.iter().map(|row| row.iter().collect::<String>()).collect::<Vec<_>>().join("\n");
    if let Some(old) = tile(world, cell) {
        world.despawn(old);
    }
    settle(world);
}

/// Lays the tiles of the board, and gives each piece without a cell the one at its place. Call it when the world is new.
/// [`step`] does it too.
pub fn settle(world: &mut World) {
    let new: Vec<Entity> = world.all::<Piece>().filter(|(_, one)| one.cell.is_none()).map(|(who, _)| who).collect();
    for who in new {
        let place = world.get::<Transform2>(who).map_or(Vec2::ZERO, |place| place.position);
        let spot = world.get::<Piece>(who).map_or(Vec2::ZERO, |piece| piece.spot);
        let cell = Table::new(world).map(|table| table.cell_at(place - spot));
        if let Some(piece) = world.get_mut::<Piece>(who) {
            piece.cell = cell;
        }
    }
    let Some(table) = Table::new(world) else { return };
    let missing: Vec<Cell> = table.cells().filter(|cell| tile(world, *cell).is_none()).collect();
    let (cell, layer, form) = (table.board.cell, table.board.layer, table.board.form);
    let laid: Vec<(Cell, Vec2, Land)> =
        missing.into_iter().filter_map(|cell| Some((cell, table.middle(cell), table.land(cell)?))).collect();
    let image = match form {
        Form::Hexagons => "sprites/board/hexagons.webp",
        Form::Squares => "sprites/board/squares.webp",
    };
    for (at, place, land) in laid {
        let mut sprite = Sprite::new(image);
        if land.tile.contains('/') {
            sprite = Sprite::new(land.tile);
        } else {
            sprite.frame = variant(&land.tile, at).as_str().into();
        }
        sprite.stretch = Vec2::splat(cell);
        // A lower row covers the side of the one above it.
        (sprite.layer, sprite.by_y, sprite.tint) = (layer, true, land.tint);
        let entity = world.spawn(&name_of(at));
        world.with(entity, Transform2::at(place)).with(entity, sprite).with(entity, Tile { cell: at });
        let below = world.spawn("shadow");
        let mut shadow = Sprite::new(image);
        (shadow.frame, shadow.layer) = ("shadow".into(), layer - 1);
        shadow.stretch = Vec2::splat(cell);
        world.with(below, Transform2::default()).with(below, shadow);
        let _ = world.attach(below, Some(entity));
    }
}

/// Of a land with several pictures always the same one for a cell.
fn variant(tile: &str, [x, y]: Cell) -> String {
    let count = LANDS.iter().find(|(_, name, ..)| *name == tile).map_or(1, |(.., count)| *count);
    // All bits of the place change all bits of the number, so that no pattern can be seen.
    let mut n = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77).rotate_left(16);
    for factor in [0x7feb_352d, 0x846c_a68b] {
        n = (n ^ n >> 15).wrapping_mul(factor);
    }
    let n = (n ^ n >> 16) >> 8;
    // There is only one rock for many waves.
    match if tile == "water" && !n.is_multiple_of(5) { 0 } else { n / 5 % count } {
        0 => tile.into(),
        more => format!("{tile}-{}", more + 1),
    }
}

/// The cells that a piece can get to, with what each costs, from [`reach`]. Make it anew when something has moved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reach {
    from: Cell,
    /// What it costs to be there, and the cell before it.
    cells: BTreeMap<Cell, (u32, Cell)>,
}

impl Reach {
    /// All of them in a fixed order, without its own.
    pub fn cells(&self) -> impl Iterator<Item = Cell> + '_ {
        self.cells.keys().copied().filter(|cell| *cell != self.from)
    }
    pub fn cost(&self, cell: Cell) -> Option<u32> {
        self.cells.get(&cell).map(|(cost, _)| *cost)
    }
    /// The cells on the cheapest way there, for [`go`]. `None` if it is too far.
    pub fn path(&self, to: Cell) -> Option<Vec<Cell>> {
        let mut path = Vec::new();
        let mut cell = to;
        while cell != self.from {
            path.push(cell);
            cell = self.cells.get(&cell)?.1;
        }
        path.reverse();
        Some(path)
    }
}

/// Where a piece can get to with so many points, or with `u32::MAX` anywhere. Solid ones are in the way.
pub fn reach(world: &World, who: Entity, points: u32) -> Reach {
    let from = world.get::<Piece>(who).and_then(|piece| piece.cell);
    let (Some(table), Some(from)) = (Table::new(world), from) else { return Reach::default() };
    let taken: Vec<Cell> = world
        .all::<Piece>()
        .filter(|(one, piece)| piece.solid && *one != who)
        .filter_map(|(_, piece)| piece.cell)
        .collect();
    let mut cells = BTreeMap::from([(from, (0, from))]);
    let mut open = BinaryHeap::from([Reverse((0u32, from))]);
    while let Some(Reverse((cost, cell))) = open.pop() {
        if cells.get(&cell).is_some_and(|(known, _)| *known < cost) {
            continue;
        }
        for next in beside(table.board.form, cell) {
            let Some(land) = table.land(next).filter(|land| land.cost > 0 && !taken.contains(&next)) else { continue };
            let cost = cost.saturating_add(land.cost);
            if cost <= points && cells.get(&next).is_none_or(|(known, _)| *known > cost) {
                cells.insert(next, (cost, cell));
                open.push(Reverse((cost, next)));
            }
        }
    }
    Reach { from, cells }
}

/// Along a path of [`Reach::path`]. For the rules it is there at once, and its picture hops from cell to cell.
pub fn go(world: &mut World, who: Entity, path: &[Cell]) {
    if let Some(piece) = world.get_mut::<Piece>(who)
        && let Some(last) = path.last()
    {
        piece.cell = Some(*last);
        piece.way.cells.extend(path);
    }
}

/// Lay marks on these cells and take them from all others: `mark(world, "near", "ring", Color::WHITE, cells)`. `name`
/// tells marks of several kinds apart, and `frame` is `mark` or `ring`.
pub fn mark(world: &mut World, name: &str, frame: &str, tint: Color, cells: impl IntoIterator<Item = Cell>) {
    let Some(table) = Table::new(world) else { return };
    let (cell, layer) = (table.board.cell, table.board.layer);
    let image = match table.board.form {
        Form::Hexagons => "sprites/board/hexagons.webp",
        Form::Squares => "sprites/board/squares.webp",
    };
    let places: Vec<Vec2> = cells.into_iter().map(|cell| table.middle(cell)).collect();
    for number in 0.. {
        let label = format!("{name}-{number}");
        let place = places.get(number);
        let entity = match (world.find(&label), place) {
            (Some(entity), _) => entity,
            (None, Some(_)) => {
                let entity = world.spawn(&label);
                world.with(entity, Transform2::default()).with(entity, Sprite::new(image));
                entity
            }
            (None, None) => break,
        };
        if let Some(sprite) = world.get_mut::<Sprite>(entity) {
            (sprite.frame, sprite.tint, sprite.visible) = (frame.into(), tint, place.is_some());
            (sprite.layer, sprite.stretch) = (layer + 1, Vec2::splat(cell));
        }
        if let (Some(at), Some(place)) = (world.get_mut::<Transform2>(entity), place) {
            at.position = *place;
        }
    }
}

/// Throw a die from a place to another, where it comes to rest. Returns what it will show.
pub fn throw(world: &mut World, random: &mut Random, die: Entity, from: Vec2, to: Vec2) -> u32 {
    let value = random.whole(1, 6) as u32;
    if let Some(die) = world.get_mut::<Die>(die) {
        die.value = value;
        die.throw = Some(Throw { from, to, time: 0. });
    }
    value
}

/// Whether anything is still on its way. Then the next move may have to wait.
pub fn is_moving(world: &World) -> bool {
    world.all::<Piece>().any(|(_, piece)| !piece.way.cells.is_empty())
        || world.all::<Die>().any(|(_, die)| die.throw.is_some())
}

/// One tick of all pictures.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Vec<Event> {
    let mut told = Vec::new();
    if !step.is_frozen(world) {
        settle(world);
        pieces(world, &mut told);
        dice(world, &mut told);
    }
    told
}

/// A part of a prefab: `die.pips`.
fn part(world: &World, who: Entity, name: &str) -> Option<Entity> {
    let label = |one: &Entity| world.label(*one).rsplit('.').next().is_some_and(|last| last == name);
    world.children(who).iter().copied().find(label)
}

/// The place of an entity, also of one whose scene gives none.
fn place(world: &mut World, who: Entity) -> Option<&mut Transform2> {
    if !world.has::<Transform2>(who) {
        world.insert(who, Transform2::default());
    }
    world.get_mut(who)
}

fn pieces(world: &mut World, told: &mut Vec<Event>) {
    for who in world.having::<&Piece>() {
        let Some(mut piece) = world.get::<Piece>(who).cloned() else { continue };
        let Some(table) = Table::new(world) else { return };
        let shown = piece.follow(&table, who, told);
        let Some((at, hop, squash)) = shown else { continue };
        let body = part(world, who, "body");
        if let Some(place) = place(world, who) {
            place.position = at + if body.is_none() { Vec2::new(0., hop) } else { Vec2::ZERO };
        }
        if let Some(place) = body.and_then(|body| place(world, body)) {
            place.position.y = hop;
            place.scale = Vec2::new(1. + squash * 0.7, 1. - squash);
        }
        world.insert(who, piece);
    }
}

impl Piece {
    /// Where it is seen, how high it is, and how squashed.
    fn follow(&mut self, table: &Table, who: Entity, told: &mut Vec<Event>) -> Option<(Vec2, f32, f32)> {
        const LANDS: f32 = 0.16;
        let cell = self.cell?;
        let middle = |cell: Cell| table.middle(cell) + self.spot;
        let way = &mut self.way;
        if !way.placed {
            (way.placed, way.from) = (true, middle(cell));
            way.cells.clear();
        }
        // Whatever has changed the cell in another way.
        if way.cells.last().map_or(way.from != middle(cell), |last| *last != cell) {
            way.cells = vec![cell];
        }
        way.landed = way.landed.map(|time| time + DT).filter(|time| *time < LANDS);
        if let Some(next) = way.cells.first().copied() {
            way.time += DT;
            let share = way.time / self.seconds;
            if share < 1. {
                let smooth = share * share * (3. - 2. * share);
                let at = way.from + (middle(next) - way.from) * f64::from(smooth);
                // Long and thin while it is fast.
                return Some((at, 4. * share * (1. - share) * self.hop, -0.10 * (1. - 2. * share).abs()));
            }
            way.cells.remove(0);
            (way.from, way.time, way.landed) = (middle(next), 0., Some(0.));
            told.push(Event::Landed { who, cell: next, last: way.cells.is_empty() });
        }
        let squash = way.landed.map_or(0., |time| 0.20 * (1. - time / LANDS));
        Some((way.from, 0., squash))
    }
}

/// The frames of a die that rolls. The last one lies.
const FRAMES: f32 = 20.;
/// When it hits the table, as a share of its time.
const KNOCKS: [f32; 4] = [0.22, 0.52, 0.72, 0.86];

fn dice(world: &mut World, told: &mut Vec<Event>) {
    for who in world.having::<&Die>() {
        let Some(mut die) = world.get::<Die>(who).cloned() else { continue };
        let value = die.value.clamp(1, 6);
        let (mut frame, mut up, mut degrees) = (FRAMES - 1., 0., None);
        if let Some(throw) = &mut die.throw {
            let before = throw.time / die.seconds;
            throw.time += DT;
            let share = (throw.time / die.seconds).min(1.);
            frame = (share * (FRAMES - 1.)).floor();
            // It is slower and slower, and lower with each bounce.
            let left = 1. - share;
            let at = throw.to + (throw.from - throw.to) * f64::from(left * left.sqrt());
            let next = KNOCKS.iter().position(|knock| share < *knock).unwrap_or(KNOCKS.len());
            let start = if next == 0 { -KNOCKS[0] } else { KNOCKS[next - 1] };
            let end = KNOCKS.get(next).copied().unwrap_or(1.);
            let hop = ((share - start) / (end - start)).clamp(0., 1.);
            up = die.height * (1. - start.max(0.)) * (end - start) * 2.2 * 4. * hop * (1. - hop);
            for (number, knock) in KNOCKS.iter().enumerate().filter(|(_, knock)| before < **knock && share >= **knock) {
                told.push(Event::Knocked { who, force: (1. - knock) * if number == 0 { 1.25 } else { 1. } });
            }
            degrees = Some((throw.to - throw.from).angle().to_degrees() as f32);
            if let Some(place) = place(world, who) {
                place.position = at;
            }
            if share >= 1. {
                die.throw = None;
                told.push(Event::Rolled { who, value });
            }
        }
        for (name, picture) in [("body", format!("roll-{frame:02}")), ("pips", format!("{value}-{frame:02}"))] {
            let Some(part) = part(world, who, name) else { continue };
            if let Some(sprite) = world.get_mut::<Sprite>(part) {
                sprite.frame = picture.as_str().into();
                sprite.stretch = Vec2::splat(1. + up * 0.22);
            }
            if let Some(place) = place(world, part) {
                place.position = Vec2::new(0., up);
                place.degrees = degrees.unwrap_or(place.degrees);
            }
        }
        if let Some(sprite) = part(world, who, "shadow").and_then(|part| world.get_mut::<Sprite>(part)) {
            sprite.tint.a = 1. / (1. + up * 1.6);
            sprite.stretch = Vec2::splat(1. + up * 0.35);
        }
        world.insert(who, die);
    }
}
