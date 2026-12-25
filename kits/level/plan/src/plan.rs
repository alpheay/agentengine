//! Text with one letter for a cell becomes a level: walls that know their neighbours, doors, windows, floors, ceilings,
//! stairs, things, and places to start and to meet somebody. A set of parts says what it looks like.
//!
//! [`Plan`] is a component that makes parts when a scene is loaded, so a level needs no line of code. [`build`] makes
//! one from code, [`find`] gives the places of a letter, and [`Dig`] draws a map by chance.
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::reflect::{Reader, Shape, Shapes, StateHash, closest};
use agentengine_game::world::{Maker, Parts, Spot};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub fn types(types: &mut Types) {
    types.add_maker::<Plan>();
}

/// A map in which one letter is a cell, and what the letters stand for.
///
/// A scene takes a set of parts and gives it a map: `prefab = "dungeon/set"` and `plan.rows = """..."""`. In every set
/// `#` is a wall, `.` a floor, a space nothing, `-` and `;` the open air of a room that is higher than one storey, `^ v < >`
/// stairs up in that direction, `@` where the player starts, `X` the end, `!` a place for a foe and `?` one for a
/// treasure. The set and the `legend` add more letters.
///
/// The lower left corner of the map is at the entity, the right is +X, and the first row is the one that is furthest
/// away, -Z. So `at = { letter = "@", rows = "$map", step = 3 }` finds the same cells, if both take the map from
/// `values`.
///
/// Without a set the level is made of plain boxes, to try a map.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Plan {
    /// The map of the lowest storey.
    pub rows: String,
    /// The storeys above, from the lowest up. Their first rows lie over the first one below. Draw a space above stairs,
    /// and `-` where a room below is open up to here: it gets walls around it and no ceiling, and floors beside it get a
    /// rail. `;` is the same without a rail, also in the lowest one, where stairs lead down into another level.
    pub upper: Vec<String>,
    /// Instead of `rows`: rooms and corridors by chance.
    pub random: Option<Dig>,
    /// What letters mean in this level, besides those of the set: `legend = { s = "skeleton" }`.
    pub legend: BTreeMap<String, Thing>,
    /// So many storeys high are all rooms of a plan that has only one, as if `upper` had the same walls and a `-` for
    /// each cell between them. A camera behind somebody needs 2, and a hall 3.
    #[reflect(added, min = 1)]
    pub high: u32,
    /// Ceilings too, for a game that is seen from inside.
    pub ceiling: bool,
    /// For a camera from above with `rig.fades`: a ceiling or a storey is gone as a whole while the one that it follows
    /// is below, with all who are there. Its parts then stand below `up1`, `up2` and so on.
    pub opens: bool,
    /// Another number chooses other parts where several can stand for each other.
    pub seed: u64,

    /// The set that `build` takes: the name of a prefab. A scene says `prefab` instead.
    pub set: String,
    /// What letters mean in this set.
    pub letters: BTreeMap<String, Thing>,
    /// For a set of your own that `extends` a finished one: these letters come to its `letters`, and go before them. A
    /// scene takes a list of letters as a whole, so `legend` stays free for what a single level needs.
    pub more_letters: BTreeMap<String, Thing>,
    /// How wide a cell is, in metres.
    #[reflect(min = 0.1)]
    pub cell: f32,
    /// From one floor to the next, in metres.
    #[reflect(min = 0.1)]
    pub storey: f32,
    pub walls: Walls,
    /// Kinds of floor by name.
    pub floors: BTreeMap<String, Floor>,
    /// Kinds of floor that a set of your own adds in the same way.
    pub more_floors: BTreeMap<String, Floor>,
    /// The kind of `.`. Other cells take that of the nearest cell that has one.
    pub floor: String,
    /// Stairs up to the next storey. They begin at their origin and rise to the front.
    pub stairs: Choice,
    /// How many cells in a row the stairs need.
    #[reflect(min = 1)]
    pub flight: u32,
    /// Along the edge of a floor above open air. It runs along X.
    pub rail: Choice,
    /// Where two rails meet in a corner.
    pub post: Choice,
    /// A ceiling over one cell. Its origin is where the next floor begins. Beside walls it is laid half a cell further
    /// too, so beams should repeat after half a cell.
    pub roof: Choice,
    /// New colours for all walls and floors, with their doors and windows: a `look` as beside a `mesh`. Each part takes
    /// the colours that it has.
    pub look: Option<Look>,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            rows: String::new(),
            upper: Vec::new(),
            random: None,
            legend: BTreeMap::new(),
            high: 1,
            ceiling: false,
            opens: false,
            seed: 1,
            set: String::new(),
            letters: BTreeMap::new(),
            more_letters: BTreeMap::new(),
            cell: 3.,
            storey: 3.,
            walls: Walls::default(),
            floors: BTreeMap::new(),
            more_floors: BTreeMap::new(),
            floor: String::new(),
            stairs: Choice::default(),
            flight: 2,
            rail: Choice::default(),
            post: Choice::default(),
            roof: Choice::default(),
            look: None,
        }
    }
}

/// How the walls of a set are made.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Walls {
    pub style: Style,
    /// In metres. With `edges` it is how far they reach into the room.
    #[reflect(min = 0)]
    pub thick: f32,
    /// What it sounds like when something hits it.
    pub surface: String,
    /// Runs along X. With `edges` its origin is on the side of the cell, and the room is in front of it.
    pub straight: Choice,
    /// Reaches to the right and to the front. With `edges` it stands in the corner of a room instead of two straight
    /// ones, at the right side and at the front side of its cell. Its origin is the middle of that.
    pub corner: Choice,
    /// Only for `edges`: how far a corner is rounded off along both sides, in metres.
    #[reflect(min = 0)]
    pub round: f32,
    /// Only for `edges`: where a room goes on around a corner, it fills the gap between two straight ones. It reaches
    /// to the right and to the front.
    pub outer: Choice,
    /// Reaches to the left, to the right and to the front. Only for `middle`, as all that follow.
    pub t: Choice,
    pub cross: Choice,
    /// Reaches to the right, and ends in the middle of its cell.
    pub end: Choice,
    /// A `#` without others beside it, such as a pillar. It has a collider of its own.
    pub single: Choice,
    /// Covers walls where no room is beside them, such as the front of a house. It is half a cell wide with its middle at
    /// the origin, which is in the middle of the wall, and looks to the front. Doors and windows bring their own.
    pub skin: Choice,
}

impl Default for Walls {
    fn default() -> Self {
        Self {
            style: Style::Middle,
            thick: 0.75,
            surface: "stone".into(),
            straight: Choice::default(),
            corner: Choice::default(),
            round: 0.,
            outer: Choice::default(),
            t: Choice::default(),
            cross: Choice::default(),
            end: Choice::default(),
            single: Choice::default(),
            skin: Choice::default(),
        }
    }
}

/// Where a wall stands in the cells that are drawn as `#`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Style {
    /// Through the middle of each `#`, from neighbour to neighbour. The floor reaches up to it.
    #[default]
    Middle,
    /// A `#` is solid. A wall stands inside of each cell with a floor, along each side that touches a `#`.
    Edges,
}

/// One kind of floor.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Floor {
    /// For a whole cell. It is turned by chance. A kind without parts is for things that bring their own floor.
    pub whole: Choice,
    /// For a quarter of a cell.
    pub quarter: Choice,
    /// The part of all cells that is made of quarters, from 0 to 1, so that it looks less even.
    #[reflect(min = 0, max = 1)]
    pub split: f32,
    /// It is never turned, for boards that go on from cell to cell.
    pub still: bool,
    /// What steps sound like: `stone`, `wood` or `metal`, or one of your own.
    pub surface: String,
}

/// A prefab and how it stands in its place. A text alone is its name.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Part {
    /// Or a model, such as `models/dungeon/wall.glb`, for a wall or a floor: the level itself makes their colliders.
    pub prefab: String,
    /// Degrees to the left, for a model that looks another way than its place wants.
    #[reflect(default = 0.0)]
    pub turn: f32,
    /// Metres to the right, up and back, seen from its place.
    #[reflect(default = Vec3::ZERO)]
    pub shift: Vec3,
    /// How often it is taken, compared to the others of a list.
    #[reflect(default = 1.0, min = 0)]
    pub share: f32,
}

/// One part, or a list of those that can stand for each other: `"wall"` or
/// `["wall", { prefab = "cracked", share = 0.1 }]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice(pub Vec<Part>);

/// What a letter stands for. A text alone is a prefab on the floor: `s = "skeleton"`. `s = {}` is a mere place, for
/// `find` and for `at = { letter = "s", .. }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing(pub Letter);

/// What a letter stands for.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Letter {
    /// Stands on the floor, and looks away from the nearest wall.
    pub prefab: Choice,
    /// The letter is a piece of wall that looks like this: a window, or a door. It needs a wall on both sides.
    pub wall: Choice,
    /// One can go through that wall or shoot through it. So it has colliders of its own.
    pub open: bool,
    /// The letter is a wall, and this hangs on each side that looks into a room. Its origin is at the foot of the wall.
    pub hang: Choice,
    /// The kind of floor here.
    pub floor: String,
    pub at: Stand,
    /// Which way it looks, in degrees to the left: 0 is up in the map.
    pub turn: Option<f32>,
}

/// Where in its cell something stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Stand {
    #[default]
    Middle,
    /// With its back to the wall beside the cell.
    Wall,
    /// Anywhere near the middle, turned by chance.
    Loose,
}

/// A map by chance: rooms with corridors between them, which can all be reached, and some of them on two ways.
///
/// It draws `@` in the first room and `X` in the one that is furthest from it, `!` for foes, `?` for treasure where the
/// way ends, `+` where a corridor comes into a room, and letters of the set such as `T` where it has them.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Dig {
    /// Another number, another map.
    pub seed: u64,
    /// Letters in a row, and rows.
    pub size: [u32; 2],
    /// How many lie above each other, each with rooms, foes and treasure of its own. Stairs lead from one to the next,
    /// and `X` is in the uppermost.
    #[reflect(min = 1, max = 8)]
    pub storeys: u32,
    /// How many it tries to find room for.
    #[reflect(min = 1, max = 200)]
    pub rooms: u32,
    /// The least and the greatest side of a room, in cells.
    pub sides: [u32; 2],
    pub foes: u32,
    pub treasure: u32,
    /// Second ways between rooms, for each room.
    #[reflect(min = 0, max = 4)]
    pub loops: f32,
    /// Letters for walls, one for so many cells of wall, such as `{ T = 7 }` for torches.
    pub walls: BTreeMap<String, u32>,
    /// Letters for things in the rooms, one for so many cells of floor, such as `{ b = 12 }` for barrels. They cut nothing
    /// off, however large they are.
    pub things: BTreeMap<String, u32>,
}

impl Default for Dig {
    fn default() -> Self {
        Self {
            seed: 1,
            size: [26, 18],
            storeys: 1,
            rooms: 7,
            sides: [2, 5],
            foes: 5,
            treasure: 3,
            loops: 0.25,
            walls: BTreeMap::new(),
            things: BTreeMap::new(),
        }
    }
}

/// Where a letter stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub letter: char,
    /// On the floor, in the middle of the cell.
    pub at: Vec3,
    pub storey: usize,
    /// From 0, as in the text.
    pub row: usize,
    pub column: usize,
}

/// Whatever makes prefabs: `start` in `Game::new`, and `step` in `Game::step`.
pub trait Makes {
    fn make(&mut self, world: &mut World, prefab: &str, name: &str, changes: Value) -> Result<Entity>;
}
impl Makes for Start {
    fn make(&mut self, world: &mut World, prefab: &str, name: &str, changes: Value) -> Result<Entity> {
        self.spawn(world, prefab, name, changes)
    }
}
impl<C> Makes for Step<'_, C> {
    fn make(&mut self, world: &mut World, prefab: &str, name: &str, changes: Value) -> Result<Entity> {
        self.spawn(world, prefab, name, changes)
            .ok_or_else(|| Fault::new(format!("`{prefab}` was not made: see the log")))
    }
}

/// Make a level from code: an entity called `level` with everything below it. `plan.set` is the prefab with the parts,
/// such as `dungeon/set`. What the plan leaves as it is by default comes from there. `despawn` takes all of it away.
pub fn build(world: &mut World, by: &mut impl Makes, plan: &Plan) -> Result<Entity> {
    let (own, usual) = (plan.to_save(), Plan::default().to_save());
    let mut changes = own;
    if let (Value::Object(own), Value::Object(usual)) = (&mut changes, &usual) {
        own.retain(|name, value| usual.get(name) != Some(value));
    }
    if plan.set.is_empty() {
        return Err(Fault::new("the plan has no `set`").fix("name the prefab of a set, such as `dungeon/set`"));
    }
    by.make(world, &plan.set, "level", json!({ "plan": changes }))
}

/// Where a letter stands in all plans of the world, in the order of the text: `plan::find(&self.world, '!')`.
pub fn find(world: &World, letter: char) -> Vec<Place> {
    let mut found = Vec::new();
    for (entity, plan) in world.all::<Plan>() {
        let own = world.global(entity);
        found.extend(plan.places(letter).into_iter().map(|place| Place { at: own * place.at, ..place }));
    }
    found
}

impl Plan {
    /// All above a floor as one entity that fades as a whole. What stands or walks there keeps its name.
    fn open(&self, parts: &mut Parts, things: std::ops::Range<usize>) {
        let mut storeys: BTreeMap<usize, Value> = BTreeMap::new();
        for (i, part) in std::mem::take(&mut parts.list).into_iter().enumerate() {
            // The middle of a plain slab is a little below its floor. Colliders have no `at`, and nothing to see.
            let height = part.table["at"][1].as_f64().unwrap_or(0.) + 0.15;
            let storey = (height / f64::from(self.storey)).max(0.) as usize;
            if storey == 0 || things.contains(&i) {
                parts.list.push(part);
                continue;
            }
            let name = part.name.strip_prefix(&format!("up{storey}-")).unwrap_or(&part.name);
            let whole = json!({"transform": {}, "fades": {"to": 0, "above": true}, "parts": {}});
            storeys.entry(storey).or_insert(whole)["parts"][name] = part.table;
        }
        for (storey, whole) in storeys {
            parts.add(format!("up{storey}"), whole, "");
        }
    }

    /// The maps of all storeys, from the lowest up, as they are written or as chance has drawn them.
    pub fn maps(&self) -> Vec<String> {
        self.raised(self.drawn())
    }
    /// Without the storeys that `high` adds.
    fn drawn(&self) -> Vec<String> {
        match &self.random {
            Some(dig) if self.rows.trim().is_empty() => {
                let mut maps = dig.storeys(self.flight as usize);
                maps.extend(self.upper.iter().cloned());
                maps
            }
            _ => std::iter::once(&self.rows).chain(&self.upper).cloned().collect(),
        }
    }
    fn raised(&self, mut maps: Vec<String>) -> Vec<String> {
        if maps.len() == 1 {
            let above = |letter: char| match self.thing(letter) {
                Some(own) if own.wall.0.is_empty() && own.hang.0.is_empty() => '-',
                Some(_) => '#',
                None if ['#', ' ', '\n', '\r'].contains(&letter) => letter,
                None => '-',
            };
            let map: String = maps[0].chars().map(above).collect();
            maps.extend((1..self.high).map(|_| map.clone()));
        }
        maps
    }

    /// Where a letter stands, seen from the entity with the plan.
    pub fn places(&self, letter: char) -> Vec<Place> {
        let (mut found, maps) = (Vec::new(), self.maps());
        let (lead, lowest) = lines(&maps[0], None);
        let deep = lowest.len();
        for (storey, map) in maps.iter().enumerate() {
            let (_, rows) = lines(map, (storey > 0).then_some(lead));
            for (row, line) in rows.iter().enumerate() {
                for (column, _) in line.chars().enumerate().filter(|(_, known)| *known == letter) {
                    let at = self.middle(deep, storey, [column as i32, row as i32]);
                    found.push(Place { letter, at, storey, row, column });
                }
            }
        }
        found
    }

    /// The middle of a cell on its floor.
    fn middle(&self, rows: usize, storey: usize, [column, row]: [i32; 2]) -> Vec3 {
        let (x, z) = (column as f32 + 0.5, row as f32 + 0.5 - rows as f32);
        Vec3::new(x * self.cell, storey as f32 * self.storey, z * self.cell)
    }

    fn thing(&self, letter: char) -> Option<&Letter> {
        let mut text = [0; 4];
        let key: &str = letter.encode_utf8(&mut text);
        [&self.legend, &self.more_letters, &self.letters].into_iter().find_map(|all| all.get(key)).map(|thing| &thing.0)
    }

    /// All kinds of floor, in a fixed order.
    fn kinds(&self) -> BTreeMap<&String, &Floor> {
        self.floors.iter().chain(&self.more_floors).collect()
    }

    fn is_plain(&self) -> bool {
        self.walls.straight.0.is_empty() && self.kinds().is_empty()
    }
}

/// The rows of a drawn text, and how many empty lines were before them. The same as for `at.letter`. In a storey above
/// an empty line is a row without anything, so that it lies over the right one below. Only so many are left out there
/// as were before the lowest map, for whoever begins all of them in the same way.
fn lines(text: &str, lead: Option<usize>) -> (usize, Vec<&str>) {
    let mut inside = text;
    for _ in 0..lead.unwrap_or(usize::MAX) {
        let Some(rest) = inside.strip_prefix('\n').or_else(|| inside.strip_prefix("\r\n")) else { break };
        inside = rest;
    }
    let before = text[..text.len() - inside.len()].matches('\n').count();
    (before, inside.trim_end().lines().collect())
}

/// A direction in the map. A quarter turn to the left leads to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    East,
    North,
    West,
    South,
}
const SIDES: [Side; 4] = [Side::East, Side::North, Side::West, Side::South];

impl Side {
    fn step(self) -> [i32; 2] {
        match self {
            Self::East => [1, 0],
            Self::North => [0, -1],
            Self::West => [-1, 0],
            Self::South => [0, 1],
        }
    }
    fn of(self, [x, y]: Cell) -> Cell {
        let [across, down] = self.step();
        [x + across, y + down]
    }
    fn back(self) -> Self {
        SIDES[(self as usize + 2) % 4]
    }
    fn next(self) -> Self {
        SIDES[(self as usize + 1) % 4]
    }
    fn bit(self) -> u8 {
        1 << self as u8
    }
    /// The turn that lets something look there.
    fn degrees(self) -> f32 {
        [270., 0., 90., 180.][self as usize]
    }
    fn way(self, metres: f32) -> Vec3 {
        let [across, down] = self.step();
        Vec3::new(across as f32 * metres, 0., down as f32 * metres)
    }
    fn arrow(letter: char) -> Option<Self> {
        match letter {
            '>' => Some(Self::East),
            '^' => Some(Self::North),
            '<' => Some(Self::West),
            'v' => Some(Self::South),
            _ => None,
        }
    }
}

/// Column and row.
type Cell = [i32; 2];

#[derive(Clone, Copy, PartialEq)]
enum What<'a> {
    Nothing,
    /// A plain one, or one with a letter of its own.
    Wall(Option<&'a Letter>),
    Floor(Option<&'a Letter>),
    Stairs(Side),
    /// Of a room without a floor in this storey, and whether a floor beside it gets a rail.
    Air(bool),
    /// Above stairs that lead up in this direction. `true` where they end.
    Hole(Side, bool),
}

impl<'a> What<'a> {
    fn is_floor(self) -> bool {
        matches!(self, Self::Floor(_) | Self::Stairs(_))
    }
    fn is_wall(self) -> bool {
        matches!(self, Self::Wall(_))
    }
    /// The inside of the level, which has walls around it.
    fn is_room(self) -> bool {
        self.is_floor() || matches!(self, Self::Air(_) | Self::Hole(..))
    }
    fn letter(self) -> Option<&'a Letter> {
        match self {
            Self::Wall(letter) | Self::Floor(letter) => letter,
            _ => None,
        }
    }
    /// Nothing stands on it.
    fn is_bare(self) -> bool {
        !matches!(self, Self::Stairs(_)) && self.letter().is_none_or(|letter| letter.prefab.0.is_empty())
    }
    /// A door is a piece of wall, and one can go through.
    fn is_open(self) -> bool {
        matches!(self, Self::Wall(Some(letter)) if letter.open)
    }
}

struct Storey<'a> {
    cells: Vec<Vec<What<'a>>>,
    /// The field of the plan with its text, and the empty lines at its beginning.
    source: String,
    first: usize,
    /// The kind of floor of each cell, by its place in `kinds`.
    kinds: Vec<Vec<Option<usize>>>,
}

impl<'a> Storey<'a> {
    fn get(&self, [column, row]: Cell) -> What<'a> {
        let line = usize::try_from(row).ok().and_then(|row| self.cells.get(row));
        line.zip(usize::try_from(column).ok())
            .and_then(|(line, column)| line.get(column))
            .copied()
            .unwrap_or(What::Nothing)
    }
    fn kind(&self, [column, row]: Cell) -> Option<usize> {
        *self.kinds.get(usize::try_from(row).ok()?)?.get(usize::try_from(column).ok()?)?
    }
    fn all(&self) -> impl Iterator<Item = (Cell, What<'a>)> {
        let row = |(y, row): (usize, &Vec<What<'a>>)| {
            row.iter().enumerate().map(|(x, what)| ([x as i32, y as i32], *what)).collect::<Vec<_>>()
        };
        self.cells.iter().enumerate().flat_map(row)
    }
}

/// More letters than this are a mistake, or need several plans.
const MOST: usize = 40_000;
/// How far a wall along the side of a cell goes on behind it, in metres.
const BEHIND: f32 = 0.3;
/// A character can stumble over the inner edges of a floor that is one very large box, in metres.
const WIDEST: f32 = 24.;

impl Maker for Plan {
    fn make(&self, parts: &mut Parts) {
        let drawn = self.drawn();
        let count = drawn.len();
        let maps = self.raised(drawn);
        if maps.iter().all(|map| map.trim().is_empty()) {
            return;
        }
        let mut work = Work { plan: self, parts, storeys: Vec::new(), rows: 0, things: Vec::new(), blocks: Vec::new() };
        if work.read(&maps, count) {
            work.stairs();
            for storey in 0..maps.len() {
                work.kinds(storey);
            }
            for storey in 0..maps.len() {
                work.walls(storey);
                work.floors(storey);
                work.things(storey);
            }
            let from = work.parts.list.len();
            work.name_things();
            let things = from..work.parts.list.len();
            work.blocks();
            if self.opens {
                self.open(parts, things);
            }
        }
    }
}

/// How something stands: a place, and the degrees to the left.
#[derive(Clone, Copy)]
struct Stands {
    at: Vec3,
    turn: f32,
}

/// Something solid, from corner to corner.
#[derive(Clone, Debug)]
struct Block {
    low: Vec3,
    high: Vec3,
    surface: String,
    /// `floor` or `wall`, with the storey.
    group: String,
    /// The corners of something that is no box.
    hull: Vec<Vec3>,
}

struct Work<'a, 'b> {
    plan: &'a Plan,
    parts: &'b mut Parts,
    storeys: Vec<Storey<'a>>,
    /// Of the lowest storey.
    rows: usize,
    /// What letters stand for, with the place in the text.
    /// Doors and windows (`true`), and what stands and hangs in the rooms.
    things: Vec<(&'a Part, Stands, Spot, bool)>,
    blocks: Vec<Block>,
}

impl<'a> Work<'a, '_> {
    /// Where a cell stands in the text, for a mistake.
    fn spot(&self, storey: usize, [column, row]: Cell) -> Spot {
        let Storey { source, first, .. } = &self.storeys[storey];
        if source == "random" {
            return Spot::from("random");
        }
        Spot::letter(source.as_str(), first + row as usize, column as usize)
    }
    fn wrong(&mut self, storey: usize, cell: Cell, cause: impl std::fmt::Display, fix: impl Into<String>) {
        let floor = if storey > 0 { format!(" of storey {}", storey + 1) } else { String::new() };
        let cause = format!("{cause} in row {}, column {}{floor}", cell[1] + 1, cell[0] + 1);
        let spot = self.spot(storey, cell);
        self.parts.mistake(spot, cause, fix);
    }

    /// The texts as cells, of which so many are written or drawn by chance. `false` if there are too many letters.
    fn read(&mut self, maps: &[String], drawn: usize) -> bool {
        let plan = self.plan;
        for (field, letters) in
            [("legend", &plan.legend), ("letters", &plan.letters), ("more_letters", &plan.more_letters)]
        {
            for key in letters.keys().filter(|key| key.chars().count() != 1) {
                let fix = "a letter is one character; `/` and `*` cannot be used";
                self.parts.mistake(format!("{field}/{key}"), format!("`{key}` is not one letter"), fix);
            }
        }
        let count: usize = maps.iter().map(|map| map.len()).sum();
        if count > MOST {
            let cause = format!("{count} letters are too many");
            self.parts.mistake("rows", cause, format!("use at most {MOST}, or several entities with a plan"));
            return false;
        }
        if plan.high > 1 && drawn > 1 {
            let fix = "draw them with `-` in `upper`, or leave out `high`";
            self.parts.mistake("high", "only a plan with one storey can have rooms that are higher", fix);
        }
        let dug = if plan.rows.trim().is_empty() { drawn - plan.upper.len() } else { 0 };
        let lead = lines(&maps[0], None).0;
        for (storey, map) in maps.iter().enumerate() {
            let source = match storey {
                own if own < dug => "random".to_owned(),
                0 => "rows".to_owned(),
                above => format!("upper/{}", above - dug.max(1)),
            };
            let (first, rows) = lines(map, (storey > 0).then_some(lead));
            let mut unknown = Vec::new();
            let mut cells = Vec::new();
            for (y, line) in rows.iter().enumerate() {
                let cell = |(x, letter): (usize, char)| {
                    self.what(letter).unwrap_or_else(|| {
                        unknown.push(([x as i32, y as i32], letter));
                        What::Nothing
                    })
                };
                cells.push(line.chars().enumerate().map(cell).collect());
            }
            if storey == 0 {
                self.rows = rows.len();
            } else if rows.len() > self.rows {
                let cause = format!("this storey has {} rows and the lowest one {}", rows.len(), self.rows);
                let fix =
                    "the first row of each storey lies over the first one of the lowest, and an empty line is a row";
                self.parts.mistake(source.as_str(), cause, fix);
            }
            self.storeys.push(Storey { cells, source, first, kinds: Vec::new() });
            let mut told = BTreeSet::new();
            for (cell, letter) in unknown.into_iter().filter(|(_, letter)| told.insert(*letter)) {
                let known: String = "#.-_+^v<>@X!?"
                    .chars()
                    .chain(
                        [&plan.legend, &plan.more_letters, &plan.letters]
                            .iter()
                            .flat_map(|all| all.keys())
                            .flat_map(|k| k.chars()),
                    )
                    .collect();
                let fix = format!(
                    "say what it is: `legend = {{ \"{letter}\" = \"prefab\" }}`. Known are a space and {known}"
                );
                self.wrong(storey, cell, format!("nobody knows the letter `{letter}`"), fix);
            }
        }
        true
    }

    fn what(&self, letter: char) -> Option<What<'a>> {
        if let Some(own) = self.plan.thing(letter) {
            let is_wall = !own.wall.0.is_empty() || !own.hang.0.is_empty();
            return Some(if is_wall { What::Wall(Some(own)) } else { What::Floor(Some(own)) });
        }
        Some(match letter {
            ' ' => What::Nothing,
            '-' => What::Air(true),
            ';' => What::Air(false),
            '#' => What::Wall(None),
            // Without a door in the set, a door is a gap.
            '.' | '@' | 'X' | '!' | '?' | '+' => What::Floor(None),
            arrow => What::Stairs(Side::arrow(arrow)?),
        })
    }

    fn middle(&self, storey: usize, cell: Cell) -> Vec3 {
        self.plan.middle(self.rows, storey, cell)
    }

    /// Always the same numbers for a cell, whatever is drawn elsewhere.
    fn dice(&self, storey: usize, [x, y]: Cell, name: &str) -> Random {
        let place = (storey as u64) << 48 | (x as u64) << 24 | y as u64;
        Random::new(self.plan.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ place).fork(name)
    }

    /// Make one of the parts that can stand here.
    fn put(&mut self, name: String, choice: &Choice, stands: Stands, dice: &mut Random, spot: &str) {
        if let Some(part) = choice.pick(dice) {
            self.parts.add(name, table(part, stands, self.plan.look.as_ref()), spot);
        }
    }

    /// `wall-r3-c5`, and `up1-wall-r3-c5` in the storey above.
    fn called(what: &str, storey: usize, [x, y]: Cell) -> String {
        let up = if storey > 0 { format!("up{storey}-") } else { String::new() };
        format!("{up}{what}-r{}-c{}", y + 1, x + 1)
    }

    /// Check all stairs, make them, and cut the holes above them.
    fn stairs(&mut self) {
        let flight = self.plan.flight.max(1) as i32;
        for storey in 0..self.storeys.len() {
            let arrows: Vec<_> = self.storeys[storey].all().collect();
            for (cell, what) in arrows {
                let What::Stairs(up) = what else { continue };
                let same = |cell: &Cell| self.storeys[storey].get(*cell) == what;
                if same(&up.back().of(cell)) {
                    continue;
                }
                let run: Vec<Cell> =
                    std::iter::successors(Some(cell), |cell| Some(up.of(*cell))).take_while(same).collect();
                let (foot, landing) = (up.back().of(cell), up.of(run[run.len() - 1]));
                if run.len() as i32 != flight {
                    let cause = format!("the stairs have {} cells and need {flight} in a row", run.len());
                    self.wrong(storey, cell, cause, format!("draw the arrow {flight} times, one behind the other"));
                    continue;
                }
                if !self.walks(storey, foot) {
                    self.wrong(
                        storey,
                        cell,
                        "nobody can get to the foot of the stairs",
                        "draw a floor before the first arrow",
                    );
                }
                let Some(above) = self.storeys.get(storey + 1) else {
                    self.wrong(storey, cell, "the stairs lead to a storey that is missing", "draw it in `upper`");
                    continue;
                };
                let blocked = run.iter().find(|cell| {
                    let what = above.get(**cell);
                    !matches!(what, What::Nothing | What::Air(_) | What::Hole(..))
                        && !(what.is_floor() && what.is_bare())
                });
                if let Some(cell) = blocked.copied() {
                    self.wrong(storey + 1, cell, "something stands in the hole above stairs", "draw a space there");
                    continue;
                }
                if !self.walks(storey + 1, landing) {
                    let [x, y] = landing.map(|n| n + 1);
                    let fix = format!("draw a floor in row {y}, column {x} of storey {}", storey + 2);
                    self.wrong(storey, cell, "the stairs end at no floor: those", fix);
                }
                for cell in &run {
                    let [x, y] = cell.map(|n| n as usize);
                    let above = &mut self.storeys[storey + 1].cells;
                    if let Some(row) = above.get_mut(y) {
                        if row.len() <= x {
                            row.resize(x + 1, What::Nothing);
                        }
                        row[x] = What::Hole(up, *cell == run[run.len() - 1]);
                    }
                }
                let at = self.middle(storey, cell) - up.way(self.plan.cell / 2.);
                let stands = Stands { at, turn: up.degrees() };
                let (name, mut dice) = (Self::called("stairs", storey, cell), self.dice(storey, cell, "stairs"));
                if self.plan.stairs.0.is_empty() {
                    self.plain_stairs(name, stands);
                } else {
                    self.put(name, &self.plan.stairs, stands, &mut dice, "stairs");
                }
            }
        }
    }
    fn plain_stairs(&mut self, name: String, stands: Stands) {
        let plan = self.plan;
        let size = Vec3::new(plan.cell * 0.9, plan.storey, plan.cell * plan.flight as f32);
        let at = stands.at + turned(Vec3::new(0., size.y / 2., -size.z / 2.), stands.turn);
        let table = json!({"at": [at.x, at.y, at.z], "transform": {"rotation": [0, stands.turn, 0]}, "solid": {},
            "mesh": {"wedge": {"size": [size.x, size.y, size.z]}}, "material": {"color": "#a9a39a"}});
        self.parts.add(name, table, "stairs");
    }

    /// Whether a wall shows itself to this cell.
    fn faces(&self, storey: usize, cell: Cell) -> bool {
        self.storeys[storey].get(cell).is_room() || self.walks(storey, cell)
    }
    fn walks(&self, storey: usize, cell: Cell) -> bool {
        let what = self.storeys[storey].get(cell);
        what.is_floor() || what.is_open()
    }

    /// Give each cell its kind of floor: its own, or that of the nearest one that has its own.
    fn kinds(&mut self, storey: usize) {
        let plan = self.plan;
        let names: Vec<&String> = plan.kinds().into_keys().collect();
        let place = |name: &str| names.iter().position(|known| *known == name);
        let usual = place(&plan.floor).or((!names.is_empty()).then_some(0));
        let mut kinds: Vec<Vec<Option<usize>>> =
            self.storeys[storey].cells.iter().map(|row| vec![None; row.len()]).collect();
        let mut next = VecDeque::new();
        let mut unknown = Vec::new();
        for (cell, what) in self.storeys[storey].all() {
            let own = match what.letter() {
                Some(letter) if !letter.floor.is_empty() => place(&letter.floor).or_else(|| {
                    unknown.push((cell, letter.floor.clone()));
                    usual
                }),
                None if matches!(what, What::Floor(_)) => usual,
                _ => None,
            };
            if own.is_some() {
                kinds[cell[1] as usize][cell[0] as usize] = own;
                next.push_back(cell);
            }
        }
        for (cell, name) in unknown {
            let fix = closest(&name, names.iter().map(|name| name.as_str()));
            self.wrong(storey, cell, format!("the set has no floor `{name}` for the letter"), fix);
        }
        while let Some(cell) = next.pop_front() {
            for side in SIDES {
                let beside = side.of(cell);
                let what = self.storeys[storey].get(beside);
                let [x, y] = beside.map(|n| n as usize);
                if (what.is_floor() || what.is_open()) && kinds[y][x].is_none() {
                    kinds[y][x] = kinds[cell[1] as usize][cell[0] as usize];
                    next.push_back(beside);
                }
            }
        }
        for (cell, what) in self.storeys[storey].all() {
            let kind = &mut kinds[cell[1] as usize][cell[0] as usize];
            if kind.is_none() && (what.is_floor() || what.is_open()) {
                *kind = usual;
            }
        }
        self.storeys[storey].kinds = kinds;
    }

    /// The sides to which a wall in the middle of its cell reaches: to the next wall, if a room is beside both.
    fn arms(&self, storey: usize, cell: Cell) -> u8 {
        let map = &self.storeys[storey];
        let reaches = |side: &&Side| {
            let other = side.of(cell);
            let beside = [side.next(), side.next().back()];
            map.get(other).is_wall()
                && beside.iter().any(|way| map.get(way.of(cell)).is_room() || map.get(way.of(other)).is_room())
        };
        SIDES.iter().filter(reaches).map(|side| side.bit()).sum()
    }

    fn walls(&mut self, storey: usize) {
        let cells: Vec<_> = self.storeys[storey].all().collect();
        for (cell, what) in cells {
            match self.plan.walls.style {
                Style::Middle if what.is_wall() => self.middle_wall(storey, cell, what.letter()),
                Style::Edges => self.edge_walls(storey, cell, what),
                Style::Middle => {}
            }
            if let Some(letter) = what.letter().filter(|letter| !letter.hang.0.is_empty()) {
                self.hang(storey, cell, letter);
            }
        }
        self.rails(storey);
        match self.plan.walls.style {
            Style::Middle => self.middle_blocks(storey),
            Style::Edges => self.edge_blocks(storey),
        }
    }

    fn middle_wall(&mut self, storey: usize, cell: Cell, letter: Option<&'a Letter>) {
        let (arms, walls, mut at) = (self.arms(storey, cell), &self.plan.walls, self.middle(storey, cell));
        // The top of a wall below a floor would lie in the same plane as that, and flicker. Below the same wall there is
        // nothing to see, and nothing should gape.
        let above = self.storeys.get(storey + 1).map_or(What::Nothing, |above| above.get(cell));
        let is_same = above.is_wall() && self.arms(storey + 1, cell) == arms;
        if !is_same && !matches!(above, What::Nothing | What::Air(_) | What::Hole(..)) {
            at.y -= 0.015;
        }
        let [e, n, w, s] = SIDES.map(Side::bit);
        let mut dice = self.dice(storey, cell, "wall");
        let straight = [(e | w, 0.), (n | s, 90.)].into_iter().find(|(both, _)| *both == arms).map(|(_, turn)| turn);
        if let Some(own) = letter.filter(|letter| !letter.wall.0.is_empty()) {
            let Some(turn) = straight else {
                let fix = "put a wall to its left and right, or above and below it, and a floor on the other two sides";
                return self.wrong(storey, cell, "a door or a window has to stand in a straight wall: the one", fix);
            };
            let ways = [SIDES[((turn / 90.) as usize + 1) % 4], SIDES[((turn / 90.) as usize + 3) % 4]];
            let is_shut = |side: &Side| {
                let beside = self.storeys[storey].get(side.of(cell));
                beside.is_wall() && !beside.is_open()
            };
            if own.open && ways.iter().any(is_shut) {
                return self.wrong(storey, cell, "a wall is behind the door", "draw a floor on both sides of it");
            }
            // It looks into the room, if there is only one.
            let front = SIDES[((turn / 90.) as usize + 1) % 4];
            let back = !self.storeys[storey].get(front.of(cell)).is_room();
            let stands = Stands { at, turn: turn + if back { 180. } else { 0. } };
            let spot = self.spot(storey, cell);
            self.things.extend(own.wall.pick(&mut dice).map(|part| (part, stands, spot, true)));
            return;
        }
        let name = Self::called("wall", storey, cell);
        let corner = (0..4).find(|turn| arms == SIDES[*turn].bit() | SIDES[(turn + 1) % 4].bit());
        let end = (0..4).find(|turn| arms == SIDES[*turn].bit());
        let t = (0..4).find(|turn| arms == 15 - SIDES[(turn + 3) % 4].bit());
        let quarter = |turn: usize| turn as f32 * 90.;
        let (choice, turn) = match (straight, corner, end, t) {
            (Some(turn), ..) => (&walls.straight, turn),
            (_, Some(turn), ..) => (&walls.corner, quarter(turn)),
            (_, _, Some(turn), _) => (&walls.end, quarter(turn)),
            (.., Some(turn)) => (&walls.t, quarter(turn)),
            _ if arms == 15 => (&walls.cross, 0.),
            // A room is beside it, but no other wall.
            _ if SIDES.iter().any(|side| self.storeys[storey].get(side.of(cell)).is_room()) => (&walls.single, 0.),
            _ => return,
        };
        if arms == 0 && self.plan.is_plain() {
            let half = Vec3::new(walls.thick, 0., walls.thick) / 2.;
            let (low, high) = (at - half, at + half + Vec3::new(0., self.plan.storey, 0.));
            self.blocks.push(Block {
                low,
                high,
                surface: walls.surface.clone(),
                group: format!("walls-{}", storey + 1),
                hull: Vec::new(),
            });
        }
        if choice.0.is_empty() && arms != 0 {
            // A set can leave out what its ends can make.
            for (i, side) in SIDES.iter().enumerate().filter(|(_, side)| arms & side.bit() != 0) {
                let stands = Stands { at, turn: quarter(i) };
                self.put(format!("{name}-{}", side.bit()), &walls.end, stands, &mut dice, "walls/end");
            }
            return;
        }
        self.put(name.clone(), choice, Stands { at, turn }, &mut dice, "walls");
        self.skin(storey, cell, &name, arms);
    }

    /// Cover each half of a wall on the sides where no room is.
    fn skin(&mut self, storey: usize, cell: Cell, name: &str, arms: u8) {
        if self.plan.walls.skin.0.is_empty() {
            return;
        }
        let mut dice = self.dice(storey, cell, "skin");
        for (i, side) in SIDES.into_iter().enumerate().filter(|(_, side)| arms & side.bit() != 0) {
            let map = &self.storeys[storey];
            let is_room = |way: Side| map.get(way.of(cell)).is_room() || map.get(way.of(side.of(cell))).is_room();
            let at = self.middle(storey, cell) + side.way(self.plan.cell / 4.);
            // To the right and up in the map come first: the front of the first one looks to the next side.
            let ways = [(side.next(), i as f32 * 90.), (side.next().back(), i as f32 * 90. + 180.)];
            for (k, (_, turn)) in
                ways.into_iter().enumerate().filter(|(_, (way, _))| !is_room(*way)).collect::<Vec<_>>()
            {
                let name = format!("{name}-skin-{}", 2 * i + k + 1);
                self.put(name, &self.plan.walls.skin, Stands { at, turn }, &mut dice, "walls/skin");
            }
        }
    }

    /// Which sides of a cell end at a wall, for a cell that is inside of the level.
    fn closed(&self, storey: usize, cell: Cell) -> [bool; 4] {
        let is_solid =
            |cell: Cell| self.storeys[storey].get(cell).is_wall() && !self.storeys[storey].get(cell).is_open();
        SIDES.map(|side| self.faces(storey, cell) && is_solid(side.of(cell)))
    }

    /// The walls inside of a cell with a floor, and the door if it is one.
    fn edge_walls(&mut self, storey: usize, cell: Cell, what: What<'a>) {
        let (walls, at, half) = (&self.plan.walls, self.middle(storey, cell), self.plan.cell / 2.);
        let closed = self.closed(storey, cell);
        let mut dice = self.dice(storey, cell, "wall");
        if let What::Wall(Some(own)) = what
            && own.open
        {
            let turn = match closed {
                [true, false, true, false] => 0.,
                [false, true, false, true] => 90.,
                _ => {
                    let fix =
                        "put a wall to its left and right, or above and below it, and a floor on the other two sides";
                    return self.wrong(storey, cell, "a door has to stand between two walls: the one", fix);
                }
            };
            let spot = self.spot(storey, cell);
            self.things.extend(own.wall.pick(&mut dice).map(|part| (part, Stands { at, turn }, spot, true)));
        }
        // A window or another wall of its own keeps its place in a corner too.
        let own = |work: &Self, side: Side| {
            work.storeys[storey].get(side.of(cell)).letter().filter(|own| !own.wall.0.is_empty())
        };
        let mut done = [false; 4];
        for (i, side) in SIDES.into_iter().enumerate() {
            let next = (i + 1) % 4;
            let is_corner = closed[i] && closed[next] && !walls.corner.0.is_empty();
            // Of four around one cell, two are enough.
            if is_corner && own(self, side).is_none() && own(self, side.next()).is_none() && !(done[i] && done[next]) {
                (done[i], done[next]) = (true, true);
                let name = format!("{}-{}", Self::called("corner", storey, cell), side.bit());
                self.put(name, &walls.corner, Stands { at, turn: i as f32 * 90. }, &mut dice, "walls/corner");
            }
        }
        for (i, side) in SIDES.into_iter().enumerate().filter(|(i, _)| closed[*i]) {
            let stands = Stands { at: at + side.way(half), turn: side.back().degrees() };
            if let Some(own) = own(self, side) {
                let spot = self.spot(storey, side.of(cell));
                self.things.extend(own.wall.pick(&mut dice).map(|part| (part, stands, spot, true)));
            } else if !done[i] {
                let name = format!("{}-{}", Self::called("wall", storey, cell), side.bit());
                self.put(name, &walls.straight, stands, &mut dice, "walls/straight");
            }
        }
        for (i, side) in SIDES.into_iter().enumerate() {
            if !self.goes_around(storey, cell, i) {
                continue;
            }
            let stands = Stands { at: at + side.way(half) + side.next().way(half), turn: i as f32 * 90. + 180. };
            let name = format!("{}-{}", Self::called("outer", storey, cell), side.bit());
            self.put(name, &walls.outer, stands, &mut dice, "walls/outer");
        }
    }

    /// Whether the room goes on around the corner between this side of a cell and the next, with a wall across.
    fn goes_around(&self, storey: usize, cell: Cell, side: usize) -> bool {
        let (one, other) = (SIDES[side], SIDES[side].next());
        let across = self.storeys[storey].get(other.of(one.of(cell)));
        [cell, one.of(cell), other.of(cell)].into_iter().all(|cell| self.faces(storey, cell))
            && across.is_wall()
            && !across.is_open()
    }

    /// From the middle of a wall to its surface.
    fn face(&self) -> f32 {
        match self.plan.walls.style {
            Style::Middle => self.plan.walls.thick / 2.,
            Style::Edges => self.plan.cell / 2. + self.plan.walls.thick,
        }
    }

    fn hang(&mut self, storey: usize, cell: Cell, letter: &'a Letter) {
        let (at, face, spot) = (self.middle(storey, cell), self.face(), self.spot(storey, cell));
        let mut sides: Vec<Side> = SIDES.into_iter().filter(|side| self.faces(storey, side.of(cell))).collect();
        // Not on the side of a door in the same wall, if it can hang in a room.
        let is_room = |side: &Side| self.storeys[storey].get(side.of(cell)).is_room();
        if sides.iter().any(is_room) {
            sides.retain(is_room);
        }
        if sides.is_empty() {
            let fix = "draw it in a piece of wall that has a floor beside it";
            return self.wrong(storey, cell, "no room sees what hangs on the wall", fix);
        }
        let mut dice = self.dice(storey, cell, "hang");
        for side in sides {
            let stands = Stands { at: at + side.way(face), turn: side.degrees() };
            self.things.extend(letter.hang.pick(&mut dice).map(|part| (part, stands, spot.clone(), false)));
        }
    }

    /// Along every edge of a floor above open air, but not where stairs arrive.
    fn rails(&mut self, storey: usize) {
        if self.plan.rail.0.is_empty() {
            return;
        }
        let cells: Vec<_> = self.storeys[storey].all().filter(|(_, what)| what.is_floor()).collect();
        // The corners of cells that a rail along X touches, and one along Z.
        let mut ends: BTreeMap<Cell, [bool; 2]> = BTreeMap::new();
        for (cell, _) in cells {
            for (i, side) in SIDES.into_iter().enumerate() {
                let falls = match self.storeys[storey].get(side.of(cell)) {
                    What::Nothing => storey > 0,
                    What::Air(rail) => rail,
                    What::Hole(up, is_top) => !(is_top && up == side.back()),
                    _ => false,
                };
                if falls {
                    let [x, y] = cell;
                    let corners = [[x + 1, y], [x, y], [x, y + 1], [x + 1, y + 1]];
                    for corner in [corners[i], corners[(i + 3) % 4]] {
                        ends.entry(corner).or_default()[i % 2] = true;
                    }
                    let at = self.middle(storey, cell) + side.way(self.plan.cell / 2.);
                    let name = format!("{}-{}", Self::called("rail", storey, cell), side.bit());
                    let mut dice = self.dice(storey, cell, "rail");
                    self.put(name, &self.plan.rail, Stands { at, turn: side.degrees() }, &mut dice, "rail");
                }
            }
        }
        for (corner, _) in ends.into_iter().filter(|(_, both)| *both == [true; 2]) {
            let half = self.plan.cell / 2.;
            let at = self.middle(storey, corner) - Side::East.way(half) + Side::North.way(half);
            let mut dice = self.dice(storey, corner, "post");
            self.put(Self::called("post", storey, corner), &self.plan.post, Stands { at, turn: 0. }, &mut dice, "post");
        }
    }

    /// The kinds of floor in the four quarters of a cell: right and up, left and up, left and down, right and down.
    fn quarters(&self, storey: usize, cell: Cell) -> [Option<usize>; 4] {
        let map = &self.storeys[storey];
        let what = map.get(cell);
        if what.is_floor() || (what.is_open() && self.plan.walls.style == Style::Edges) {
            return [map.kind(cell); 4];
        }
        if !what.is_wall() || self.plan.walls.style == Style::Edges {
            return [None; 4];
        }
        // A grate or what a trap brings ends with its cell, and the usual floor goes on below the wall.
        let floors: Vec<&Floor> = self.plan.kinds().into_values().collect();
        let is_bare = |kind: &usize| floors[*kind].quarter.0.is_empty();
        let usual = self.plan.kinds().into_keys().position(|name| *name == self.plan.floor).unwrap_or(0);
        [0, 1, 2, 3].map(|quarter| {
            let (one, other) = (SIDES[quarter], SIDES[(quarter + 1) % 4]);
            let near = [other.of(cell), one.of(cell), one.of(other.of(cell))];
            let kind = near.into_iter().find(|cell| map.get(*cell).is_floor()).and_then(|cell| map.kind(cell));
            kind.map(|kind| if is_bare(&kind) { usual } else { kind })
        })
    }

    fn floors(&mut self, storey: usize) {
        let plan = self.plan;
        let kinds: Vec<&Floor> = plan.kinds().into_values().collect();
        let cells: Vec<_> = self.storeys[storey].all().collect();
        let (mut grid, mut above) = (BTreeMap::new(), BTreeMap::new());
        for (cell, what) in cells {
            let quarters = self.quarters(storey, cell);
            if plan.ceiling {
                self.roof(storey, cell, &mut above);
            }
            let is_plain = plan.is_plain() && (what.is_floor() || what.is_open() || self.sees_room(storey, cell));
            let Some(first) = quarters.iter().flatten().next().copied().or(is_plain.then_some(0)) else { continue };
            let surface = kinds.get(first).map_or("stone", |floor| floor.surface.as_str());
            if storey > 0 && !is_plain && quarters.contains(&None) {
                // Below a wall beside open air it ends with the wall, and nobody stands beside that on nothing.
                self.quarter_slabs(storey, cell, quarters.map(|kind| kind.is_some()), surface);
            } else {
                grid.insert(cell, surface.to_owned());
            }
            let (at, mut dice) = (self.middle(storey, cell), self.dice(storey, cell, "floor"));
            if kinds.is_empty() {
                continue;
            }
            let name = Self::called("floor", storey, cell);
            let floor = kinds[first];
            let split = dice.chance(f64::from(floor.split));
            let whole = quarters == [Some(first); 4] && !split;
            if (whole || floor.quarter.0.is_empty()) && !floor.whole.0.is_empty() {
                let turn = dice.whole(0, 3) as f32 * if floor.still { 0. } else { 90. };
                self.put(name, &floor.whole, Stands { at, turn }, &mut dice, "floors");
                continue;
            }
            for (i, kind) in quarters.into_iter().enumerate() {
                let Some(floor) = kind.map(|kind| kinds[kind]) else { continue };
                let turn = dice.whole(0, 3) as f32 * if floor.still { 0. } else { 90. };
                let at = at + SIDES[i].way(plan.cell / 4.) + SIDES[i].next().way(plan.cell / 4.);
                self.put(format!("{name}-{}", i + 1), &floor.quarter, Stands { at, turn }, &mut dice, "floors");
            }
        }
        self.slabs(grid, storey, -0.2, "floor");
        self.slabs(above, storey, self.plan.storey - 0.1, "roof");
    }

    /// The ceiling over a cell. Over a wall it lies half a cell further, over the rooms beside it that have one, so
    /// that nothing of it can be seen from a hall that is open to the next storey.
    fn roof(&mut self, storey: usize, cell: Cell, solid: &mut BTreeMap<Cell, String>) {
        let map = &self.storeys[storey];
        let covers = |cell: Cell| map.get(cell).is_room() && is_covered(&self.storeys, storey, cell);
        let is_whole = self.plan.walls.style == Style::Edges;
        let is_passage = is_whole && map.get(cell).is_open() && is_covered(&self.storeys, storey, cell);
        let mut over = [covers(cell) || is_passage; 4];
        let mut is_beside_air = false;
        if map.get(cell).is_wall() && !is_whole {
            over = [0, 1, 2, 3].map(|quarter| {
                let (one, other) = (SIDES[quarter], SIDES[(quarter + 1) % 4]);
                let beside = [one.of(cell), other.of(cell)].into_iter().filter(|cell| map.get(*cell).is_room());
                let far = [one.of(other.of(cell))].into_iter().filter(|cell| map.get(*cell).is_room());
                let rooms: Vec<Cell> = if beside.clone().next().is_some() { beside.collect() } else { far.collect() };
                is_beside_air |= rooms.iter().any(|room| !covers(*room));
                !rooms.is_empty() && rooms.into_iter().all(covers)
            });
        }
        if over == [false; 4] {
            return;
        }
        let (middle, half) = (self.middle(storey, cell) + Vec3::UP * f64::from(self.plan.storey), self.plan.cell / 2.);
        let mut places = Vec::new();
        if over == [true; 4] {
            places.push(middle);
            over = [false; 4];
        }
        // Two quarters beside each other share the side between them.
        for quarter in 0..4 {
            let next = (quarter + 1) % 4;
            if over[quarter] && over[next] {
                places.push(middle + SIDES[next].way(half));
                (over[quarter], over[next]) = (false, false);
            }
        }
        for quarter in (0..4).filter(|quarter| over[*quarter]) {
            places.push(middle + SIDES[quarter].way(half) + SIDES[(quarter + 1) % 4].way(half));
        }
        let mut dice = self.dice(storey, cell, "roof");
        for (i, at) in places.into_iter().enumerate() {
            let name = Self::called("roof", storey, cell);
            let name = if i == 0 { name } else { format!("{name}-{}", i + 1) };
            self.put(name, &self.plan.roof, Stands { at, turn: 0. }, &mut dice, "roof");
        }
        if !is_beside_air {
            solid.insert(cell, self.plan.walls.surface.clone());
        }
    }

    /// The same for a part of a cell: the quarters right and up, left and up, left and down, right and down.
    fn quarter_slabs(&mut self, storey: usize, cell: Cell, mut has: [bool; 4], surface: &str) {
        let (middle, half) = (self.middle(storey, cell), self.plan.cell / 2.);
        let mut slab = |a: Vec3, b: Vec3| {
            let (low, high) = (middle + a.min(b) - Vec3::UP * 0.2, middle + a.max(b));
            let group = format!("floor-{}", storey + 1);
            self.blocks.push(Block { low, high, surface: surface.to_owned(), group, hull: Vec::new() });
        };
        let corner = |quarter: usize| SIDES[quarter].way(half) + SIDES[quarter].next().way(half);
        for quarter in 0..4 {
            let next = (quarter + 1) % 4;
            if has[quarter] && has[next] {
                // Two of them are one box, on both sides of the side between them.
                let side = SIDES[next];
                slab(side.way(half) + side.next().way(half), side.next().back().way(half));
                (has[quarter], has[next]) = (false, false);
            }
        }
        (0..4).filter(|quarter| has[*quarter]).for_each(|quarter| slab(corner(quarter), Vec3::ZERO));
    }

    /// Boxes 0.2 metres thick under or over all cells of the same kind: as few and as large as a simple search finds.
    fn slabs(&mut self, mut grid: BTreeMap<Cell, String>, storey: usize, lift: f32, what: &str) {
        let most = ((WIDEST / self.plan.cell) as i32).max(1);
        while let Some((start, surface)) = grid.first_key_value().map(|(cell, surface)| (*cell, surface.clone())) {
            let same = |cell: Cell| grid.get(&cell) == Some(&surface);
            let [x, y] = start;
            let deep = (1..most).take_while(|n| same([x, y + n])).count() as i32 + 1;
            let wide = (1..most).take_while(|n| (0..deep).all(|m| same([x + n, y + m]))).count() as i32 + 1;
            for cell in (0..wide).flat_map(|n| (0..deep).map(move |m| [x + n, y + m])) {
                grid.remove(&cell);
            }
            let half = Vec3::new(self.plan.cell, 0., self.plan.cell) / 2.;
            let low = self.middle(storey, start) - half + Vec3::new(0., lift, 0.);
            let high = self.middle(storey, [x + wide - 1, y + deep - 1]) + half + Vec3::new(0., lift + 0.2, 0.);
            self.blocks.push(Block { low, high, surface, group: format!("{what}-{}", storey + 1), hull: Vec::new() });
        }
    }

    fn sees_room(&self, storey: usize, cell: Cell) -> bool {
        let floor = |cell: Cell| self.storeys[storey].get(cell).is_floor();
        let beside = SIDES.iter().any(|side| floor(side.of(cell)) || floor(side.next().of(side.of(cell))));
        self.storeys[storey].get(cell).is_wall() && beside
    }

    fn things(&mut self, storey: usize) {
        let cells: Vec<_> = self.storeys[storey].all().collect();
        for (cell, what) in cells {
            let What::Floor(Some(letter)) = what else { continue };
            if letter.prefab.0.is_empty() {
                continue;
            }
            let (at, mut dice) = (self.middle(storey, cell), self.dice(storey, cell, "thing"));
            let beside = [Side::North, Side::West, Side::East, Side::South]
                .into_iter()
                .find(|side| self.storeys[storey].get(side.of(cell)).is_wall() && !self.walks(storey, side.of(cell)));
            let away = beside.map_or(180., |side| side.back().degrees());
            let mut stands = Stands { at, turn: letter.turn.unwrap_or(away) };
            match (letter.at, beside) {
                (Stand::Middle, _) => {}
                (Stand::Loose, _) => {
                    let by = |dice: &mut Random| dice.range(-0.12, 0.12) as f32 * self.plan.cell;
                    stands.at += Vec3::new(by(&mut dice), 0., by(&mut dice));
                    stands.turn = letter.turn.unwrap_or(dice.whole(0, 359) as f32);
                }
                (Stand::Wall, Some(side)) => stands.at += side.way(self.plan.cell - self.face()),
                (Stand::Wall, None) => {
                    let fix = "draw it beside a `#`, or use a letter that stands in the middle";
                    self.wrong(storey, cell, "there is no wall for what stands", fix);
                    continue;
                }
            }
            let spot = self.spot(storey, cell);
            self.things.extend(letter.prefab.pick(&mut dice).map(|part| (part, stands, spot, false)));
        }
    }

    /// `chest` if there is one, or else `chest-1`, `chest-2` and so on, as with `at` in a scene.
    fn name_things(&mut self) {
        let base = |part: &Part| part.prefab.rsplit('/').next().unwrap_or_default().trim_end_matches(".glb").to_owned();
        let mut counts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for (part, ..) in &self.things {
            counts.entry(base(part)).or_default().0 += 1;
        }
        for (part, stands, spot, is_wall) in std::mem::take(&mut self.things) {
            let name = base(part);
            let (all, used) = counts.entry(name.clone()).or_default();
            *used += 1;
            let name = if *all > 1 { format!("{name}-{used}") } else { name };
            let look = self.plan.look.as_ref().filter(|_| is_wall);
            self.parts.add(name, table(part, stands, look), spot);
        }
    }

    /// Boxes for walls through the middle of their cells, as long as they go straight on.
    fn middle_blocks(&mut self, storey: usize) {
        let map = &self.storeys[storey];
        let (high, wide) = (map.cells.len() as i32, map.cells.iter().map(Vec::len).max().unwrap_or(0) as i32);
        let (cell, thick) = (self.plan.cell, self.plan.walls.thick);
        let mut runs = Vec::new();
        for (along, [first, last], [lines, length]) in
            [(true, [Side::West, Side::East], [high, wide]), (false, [Side::North, Side::South], [wide, high])]
        {
            for line in 0..lines {
                // From where to where it is solid, in halves of cells.
                let mut run: Option<(i32, i32)> = None;
                for i in 0..length {
                    let at = if along { [i, line] } else { [line, i] };
                    let arms = match map.get(at) {
                        what if what.is_wall() && !what.is_open() => self.arms(storey, at),
                        _ => 0,
                    };
                    for (half, side) in [(2 * i, first), (2 * i + 1, last)] {
                        match (&mut run, arms & side.bit() != 0) {
                            (Some((_, end)), true) => *end = half + 1,
                            (run @ None, true) => *run = Some((half, half + 1)),
                            (run, false) => runs.extend(run.take().map(|run| (along, line, run))),
                        }
                    }
                }
                runs.extend(run.map(|run| (along, line, run)));
            }
        }
        for (along, line, (from, to)) in runs {
            // In the middle of a cell it ends with a corner as thick as it is, and at the edge with a door.
            let end =
                |half: i32, sign: f32| half as f32 * cell / 2. + if half % 2 == 1 { sign * thick / 2. } else { 0. };
            let (mut a, b, across) = (end(from, -1.), end(to, 1.), (line as f32 + 0.5) * cell);
            while b - a > 0.01 {
                let c = if b - a > WIDEST { a + WIDEST } else { b };
                self.wall_block(storey, along, [a, c], [across - thick / 2., across + thick / 2.]);
                a = c;
            }
        }
    }

    /// Boxes along the sides of all rooms, as long as they go straight on.
    fn edge_blocks(&mut self, storey: usize) {
        let map = &self.storeys[storey];
        let (high, wide) = (map.cells.len() as i32, map.cells.iter().map(Vec::len).max().unwrap_or(0) as i32);
        let (cell, thick, most) = (self.plan.cell, self.plan.walls.thick, ((WIDEST / self.plan.cell) as i32).max(1));
        let mut found = Vec::new();
        for (n, side) in SIDES.into_iter().enumerate() {
            let along = matches!(side, Side::North | Side::South);
            let is_far = matches!(side, Side::South | Side::East);
            let [lines, length] = if along { [high, wide] } else { [wide, high] };
            for line in 0..lines {
                let is_closed = |i: i32| self.closed(storey, if along { [i, line] } else { [line, i] })[n];
                let edge = (line + i32::from(is_far)) as f32 * cell;
                // It also fills a part of what is behind it, so that nothing slips through.
                let across = if is_far { [edge - thick, edge + BEHIND] } else { [edge - BEHIND, edge + thick] };
                let mut i = 0;
                while i < length {
                    let count = (i..length).take_while(|i| is_closed(*i)).count() as i32;
                    for from in (i..i + count).step_by(most as usize) {
                        let to = (from + most).min(i + count);
                        found.push((along, [from as f32 * cell, to as f32 * cell], across));
                    }
                    i += count + 1;
                }
            }
        }
        for (along, ends, across) in found {
            self.wall_block(storey, along, ends, across);
        }
        let cells: Vec<Cell> = self.storeys[storey].all().map(|(cell, _)| cell).collect();
        for cell in cells {
            let closed = self.closed(storey, cell);
            for i in 0..4 {
                let (one, other) = (SIDES[i], SIDES[i].next());
                let corner = self.middle(storey, cell) + one.way(self.plan.cell / 2.) + other.way(self.plan.cell / 2.);
                let inwards = |a: f32, b: f32| corner - one.way(a) - other.way(b);
                let (round, up) = (self.plan.walls.round, Vec3::new(0., self.plan.storey, 0.));
                let (group, surface) = (format!("walls-{}", storey + 1), self.plan.walls.surface.clone());
                if thick > 0. && self.goes_around(storey, cell, i) {
                    let (low, high) = (corner.min(inwards(thick, thick)), corner.max(inwards(thick, thick)) + up);
                    self.blocks.push(Block { low, high, surface, group, hull: Vec::new() });
                } else if round > thick && closed[i] && closed[(i + 1) % 4] {
                    let foot = [(0., 0.), (round, 0.), (round, thick), (thick, round), (0., round)]
                        .map(|(a, b)| inwards(a, b));
                    let hull = foot.into_iter().chain(foot.map(|at| at + up)).collect();
                    self.blocks.push(Block { low: corner, high: corner, surface, group, hull });
                }
            }
        }
    }

    /// Lengths are measured from the upper left corner of the map.
    fn wall_block(&mut self, storey: usize, along: bool, ends: [f32; 2], across: [f32; 2]) {
        let plan = self.plan;
        let (x, z) = if along { (ends, across) } else { (across, ends) };
        let (depth, floor) = (self.rows as f32 * plan.cell, storey as f32 * plan.storey);
        self.blocks.push(Block {
            low: Vec3::new(x[0], floor, z[0] - depth),
            high: Vec3::new(x[1], floor + plan.storey, z[1] - depth),
            surface: plan.walls.surface.clone(),
            group: format!("walls-{}", storey + 1),
            hull: Vec::new(),
        });
    }

    /// One entity with the colliders of each storey and surface. Without a set the boxes can be seen.
    fn blocks(&mut self) {
        let mut groups: BTreeMap<(String, String), Vec<Block>> = BTreeMap::new();
        for block in std::mem::take(&mut self.blocks) {
            groups.entry((block.group.clone(), block.surface.clone())).or_default().push(block);
        }
        for ((group, surface), blocks) in groups {
            let list = |v: Vec3| json!([round(v.x), round(v.y), round(v.z)]);
            let name = if surface.is_empty() { format!("solid-{group}") } else { format!("solid-{group}-{surface}") };
            if self.plan.is_plain() {
                let color = if group.starts_with("walls") { "#c3bdb2" } else { "#8d8a84" };
                for (i, Block { low, high, .. }) in blocks.iter().enumerate().filter(|(_, block)| block.hull.is_empty())
                {
                    let table = json!({"at": list((*low + *high) * 0.5), "mesh": {"box": {"size": list(*high - *low)}},
                        "material": {"color": color}, "surface": surface, "solid": {}});
                    self.parts.add(format!("{name}-{}", i + 1), table, "");
                }
                continue;
            }
            let part = |Block { low, high, hull, .. }: &Block| {
                if !hull.is_empty() {
                    return json!({"shape": {"hull": {"points": hull.iter().map(|at| list(*at)).collect::<Value>()}}});
                }
                json!({"shape": {"box": {"size": list(*high - *low)}}, "offset": list((*low + *high) * 0.5)})
            };
            let shape: Vec<Value> = blocks.iter().map(part).collect();
            let table =
                json!({"transform": {}, "surface": surface, "collider": {"shape": {"compound": {"parts": shape}}}});
            self.parts.add(name, table, "");
        }
    }
}

/// Whether a ceiling is wanted here: not below a hole.
fn is_covered(storeys: &[Storey], storey: usize, cell: Cell) -> bool {
    storeys.get(storey + 1).is_none_or(|above| !matches!(above.get(cell), What::Air(_) | What::Hole(..)))
}

fn round(n: f32) -> f64 {
    (f64::from(n) * 1e4).round() / 1e4 + 0.
}

/// What a scene file would say of a part in its place.
fn table(part: &Part, stands: Stands, look: Option<&Look>) -> Value {
    let at = stands.at + turned(part.shift, stands.turn);
    let turn = round(stands.turn + part.turn).rem_euclid(360.);
    let mut table = json!({"at": [round(at.x), round(at.y), round(at.z)]});
    if part.prefab.ends_with(".glb") {
        table["mesh"] = json!({"model": {"file": part.prefab}});
    } else {
        table["prefab"] = part.prefab.as_str().into();
    }
    if turn != 0. {
        table["transform"] = json!({"rotation": [0, turn, 0]});
    }
    if let Some(look) = look {
        table["look"] = Look { shared: true, ..look.clone() }.to_value();
    }
    table
}

fn turned(v: Vec3, degrees: f32) -> Vec3 {
    let angle = f64::from(degrees).to_radians();
    let (sin, cos) = (real::sin(angle) as f32, real::cos(angle) as f32);
    Vec3::new(v.x * cos + v.z * sin, v.y, v.z * cos - v.x * sin)
}

impl Choice {
    /// One of them, by their shares.
    fn pick(&self, dice: &mut Random) -> Option<&Part> {
        let all: f64 = self.0.iter().map(|part| f64::from(part.share)).sum();
        let mut left = dice.range(0., all);
        for part in &self.0 {
            left -= f64::from(part.share);
            if left < 0. {
                return Some(part);
            }
        }
        self.0.first()
    }
}

/// A single name is a part, and a single part is a list of it.
impl Reflect for Choice {
    fn to_value(&self) -> Value {
        let short = |part: &Part| match part {
            Part { prefab, turn: 0., shift: Vec3::ZERO, share: 1. } => prefab.as_str().into(),
            part => part.to_save(),
        };
        match &self.0[..] {
            [one] => short(one),
            list => list.iter().map(short).collect(),
        }
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        self.0.hash_state(hash);
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let one = |value: &Value, reader: &mut Reader| match value {
            Value::String(name) => Some(Part { prefab: name.clone(), turn: 0., shift: Vec3::ZERO, share: 1. }),
            Value::Object(_) => Part::from_value(value, reader),
            other => {
                reader.expected("the name of a prefab, or `{ prefab = \"wall\", turn = 90 }`", other);
                None
            }
        };
        match value {
            Value::Array(list) => {
                let each = list
                    .iter()
                    .enumerate()
                    .map(|(i, value)| reader.within(&i.to_string(), |reader| one(value, reader)));
                each.collect::<Vec<_>>().into_iter().collect::<Option<Vec<_>>>().map(Self)
            }
            other => one(other, reader).map(|part| Self(vec![part])),
        }
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        if let Some(key) = path.first() {
            return reader.problem(format!("`{key}` cannot be changed alone"), "write the whole list");
        }
        self.clone_from(&Self::from_value(value, reader).unwrap_or_else(|| self.clone()));
    }
    fn copy_state(&self, _: &mut Reader) -> Option<Self> {
        Some(self.clone())
    }
    fn when_absent(_: bool) -> Option<Self> {
        Some(Self::default())
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        Part::describe(shapes)
    }
}

/// A single name is what stands on the floor.
impl Reflect for Thing {
    fn to_value(&self) -> Value {
        let only = Letter { prefab: self.0.prefab.clone(), ..Letter::default() };
        match self.0.prefab.to_value() {
            name @ Value::String(_) if self.0 == only => name,
            _ => self.0.to_save(),
        }
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        self.0.hash_state(hash);
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        match value {
            Value::Object(_) => Letter::from_value(value, reader),
            other => Choice::from_value(other, reader).map(|prefab| Letter { prefab, ..Letter::default() }),
        }
        .map(Self)
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        if path.is_empty() {
            self.clone_from(&Self::from_value(value, reader).unwrap_or_else(|| self.clone()));
        } else {
            self.0.set_at(path, value, reader);
        }
    }
    fn copy_state(&self, _: &mut Reader) -> Option<Self> {
        Some(self.clone())
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        Letter::describe(shapes)
    }
}

/// A room, from its first to its last cell.
#[derive(Clone, Copy)]
struct Room {
    low: Cell,
    high: Cell,
}

impl Room {
    fn middle(&self) -> Cell {
        [(self.low[0] + self.high[0]) / 2, (self.low[1] + self.high[1]) / 2]
    }
    /// How many cells it is away: 0 inside, 1 for the walls around it, counted also across corners.
    fn away(&self, [x, y]: Cell) -> i32 {
        let out = |n: i32, low: i32, high: i32| (low - n).max(n - high).max(0);
        out(x, self.low[0], self.high[0]).max(out(y, self.low[1], self.high[1]))
    }
    fn is_corner(&self, [x, y]: Cell) -> bool {
        self.away([x, y]) == 1 && (x < self.low[0] || x > self.high[0]) && (y < self.low[1] || y > self.high[1])
    }
    fn cells(self) -> impl Iterator<Item = Cell> {
        (self.low[1]..=self.high[1]).flat_map(move |y| (self.low[0]..=self.high[0]).map(move |x| [x, y]))
    }
}

/// The map while it is drawn.
struct Sheet {
    size: [i32; 2],
    letters: Vec<char>,
    rooms: Vec<Room>,
    /// How many ways lead out of each.
    ways: Vec<usize>,
    /// The stairs that come from below, and those to the next storey.
    down: Option<Flight>,
    up: Option<Flight>,
}

impl Dig {
    /// The map as text, of the lowest storey. Print it to go on by hand: `rows = """..."""` says the same as this.
    pub fn draw(&self) -> String {
        self.storeys(2).swap_remove(0)
    }

    /// All storeys, from the lowest up, with stairs of so many cells.
    pub fn storeys(&self, flight: usize) -> Vec<String> {
        let mut random = Random::new(self.seed).fork("dig");
        let mut done: Vec<Sheet> = Vec::new();
        // What does not fit is dug again. If nothing does, as in a very small map, there are fewer storeys.
        let mut tries = 0;
        while done.len() < self.storeys.max(1) as usize && tries < 60 {
            tries += 1;
            let is_last = done.len() + 1 == self.storeys.max(1) as usize;
            let mut sheet = Sheet::new(self);
            if let Some(way) = done.last().and_then(|below| below.up) {
                sheet.arrive(way, self, &mut random);
            }
            sheet.place_rooms(self, &mut random);
            sheet.connect(self, &mut random);
            let fits = sheet.cut_hole() && (is_last || sheet.stairs(flight, &mut random));
            if fits {
                done.push(sheet);
            }
        }
        if done.is_empty() {
            let mut sheet = Sheet::new(self);
            sheet.place_rooms(self, &mut random);
            sheet.connect(self, &mut random);
            done.push(sheet);
        }
        let last = done.len() - 1;
        if let Some(way) = done[last].up.take() {
            way.run().for_each(|cell| done[last].set(cell, '.'));
        }
        for sheet in &mut done {
            sheet.doors(&mut random);
            sheet.fill(self, &mut random);
        }
        done.iter().map(Sheet::text).collect()
    }
}

/// Stairs from one storey to the next.
#[derive(Clone, Copy)]
struct Flight {
    /// The first cell with an arrow, and where they go up.
    from: Cell,
    up: Side,
    long: usize,
}

impl Flight {
    fn run(self) -> impl Iterator<Item = Cell> {
        std::iter::successors(Some(self.from), move |cell| Some(self.up.of(*cell))).take(self.long)
    }
    fn foot(self) -> Cell {
        self.up.back().of(self.from)
    }
    fn landing(self) -> Cell {
        self.run().last().map_or(self.from, |cell| self.up.of(cell))
    }
    fn letter(self) -> char {
        ['>', '^', '<', 'v'][self.up as usize]
    }
}

/// Before and after stairs nothing may stand. It becomes a floor in the text.
const KEPT: char = '\u{1}';

impl Sheet {
    fn new(dig: &Dig) -> Self {
        let size = dig.size.map(|n| n.clamp(7, 160) as i32);
        let letters = vec!['#'; (size[0] * size[1]) as usize];
        Self { size, letters, rooms: Vec::new(), ways: Vec::new(), down: None, up: None }
    }
    fn text(&self) -> String {
        let row =
            |row: &[char]| row.iter().map(|letter| if *letter == KEPT { '.' } else { *letter }).collect::<String>();
        self.letters.chunks(self.size[0] as usize).map(row).collect::<Vec<_>>().join("\n")
    }

    /// The first room of a storey above is around the end of the stairs.
    fn arrive(&mut self, way: Flight, dig: &Dig, random: &mut Random) {
        let (a, b) = (way.from, way.landing());
        let more = i64::from(dig.sides[0].max(dig.sides[1]).max(3) - 2);
        let mut room = Room { low: [a[0].min(b[0]), a[1].min(b[1])], high: [a[0].max(b[0]), a[1].max(b[1])] };
        for axis in 0..2 {
            // Beside the stairs there is always a way.
            let least = i64::from(room.low[axis] == room.high[axis]);
            room.low[axis] = (room.low[axis] - random.whole(least, more.max(1)) as i32).max(1);
            room.high[axis] = (room.high[axis] + random.whole(least, more.max(1)) as i32).min(self.size[axis] - 2);
        }
        self.rooms.push(room);
        room.cells().for_each(|cell| self.set(cell, '.'));
        self.down = Some(way);
    }

    /// Open the floor above the stairs that come from below. `false` if something cannot be reached then.
    fn cut_hole(&mut self) -> bool {
        let Some(way) = self.down else { return true };
        if !self.stands_free(way) {
            return false;
        }
        way.run().for_each(|cell| self.set(cell, ' '));
        self.set(way.landing(), KEPT);
        self.is_whole(way.landing())
    }

    /// Put stairs up into a room, as far from the start as there is a place for them. `false` if there is none.
    fn stairs(&mut self, long: usize, random: &mut Random) -> bool {
        let start = self.start();
        let steps = self.steps(start);
        let mut places = Vec::new();
        for room in &self.rooms {
            for (from, up) in room.cells().flat_map(|cell| SIDES.map(|side| (cell, side))) {
                let way = Flight { from, up, long };
                let is_free = |cell: Cell| room.away(cell) == 0 && self.at(cell) == '.' && cell != start;
                let ends = way.landing();
                if is_free(way.foot()) && way.run().all(is_free) && self.is_inside(ends) && self.stands_free(way) {
                    places.push((-steps.get(&way.foot()).copied().unwrap_or(0), random.whole(0, 999), way));
                }
            }
        }
        places.sort_by_key(|(far, by_chance, way)| (*far, *by_chance, way.from, way.up as usize));
        for (.., way) in places.into_iter().take(12) {
            let before = self.letters.clone();
            way.run().for_each(|cell| self.set(cell, way.letter()));
            self.set(way.foot(), KEPT);
            if self.is_whole(start) {
                self.up = Some(way);
                return true;
            }
            self.letters = before;
        }
        false
    }

    /// No corridor ends beside the stairs or the hole above them.
    fn stands_free(&self, way: Flight) -> bool {
        let is_corridor = |cell: Cell| self.at(cell) != '#' && self.rooms.iter().all(|room| room.away(cell) > 0);
        way.run().all(|cell| SIDES.iter().all(|side| !is_corridor(side.of(cell))))
    }

    /// Whether every floor can be reached from here.
    fn is_whole(&self, from: Cell) -> bool {
        let cells = (0..self.size[1]).flat_map(|y| (0..self.size[0]).map(move |x| [x, y]));
        self.steps(from).len() == cells.filter(|cell| self.walks(*cell)).count()
    }
    fn walks(&self, cell: Cell) -> bool {
        !matches!(self.at(cell), '#' | ' ' | '>' | '^' | '<' | 'v')
    }

    /// Where somebody comes into this storey.
    fn start(&self) -> Cell {
        self.down.map(Flight::landing).or(self.rooms.first().map(Room::middle)).unwrap_or([1, 1])
    }

    fn at(&self, [x, y]: Cell) -> char {
        let inside = (0..self.size[0]).contains(&x) && (0..self.size[1]).contains(&y);
        if inside { self.letters[(y * self.size[0] + x) as usize] } else { '#' }
    }
    fn set(&mut self, [x, y]: Cell, letter: char) {
        self.letters[(y * self.size[0] + x) as usize] = letter;
    }
    /// The outermost cells stay walls.
    fn is_inside(&self, [x, y]: Cell) -> bool {
        (1..self.size[0] - 1).contains(&x) && (1..self.size[1] - 1).contains(&y)
    }

    fn place_rooms(&mut self, dig: &Dig, random: &mut Random) {
        let most = self.size.map(|n| i64::from(n - 2));
        let [least, greatest] =
            [dig.sides[0].min(dig.sides[1]), dig.sides[0].max(dig.sides[1])].map(|n| i64::from(n.max(1)));
        for _ in 0..dig.rooms * 40 {
            if self.rooms.len() >= dig.rooms as usize {
                break;
            }
            let side = |random: &mut Random, most: i64| random.whole(least.min(most), greatest.min(most));
            let wide = [side(random, most[0]), side(random, most[1])];
            let low = [0, 1].map(|i| random.whole(1, most[i] - wide[i] + 1) as i32);
            let room = Room { low, high: [low[0] + wide[0] as i32 - 1, low[1] + wide[1] as i32 - 1] };
            // One wall between two rooms is enough.
            if self.rooms.iter().all(|other| other.cells().all(|cell| room.away(cell) > 1)) {
                self.rooms.push(room);
                room.cells().for_each(|cell| self.set(cell, '.'));
            }
        }
    }

    /// Corridors from room to room.
    fn connect(&mut self, dig: &Dig, random: &mut Random) {
        let mut ways = vec![0; self.rooms.len()];
        let far = |a: &Room, b: &Room| (a.middle()[0] - b.middle()[0]).abs() + (a.middle()[1] - b.middle()[1]).abs();
        let mut linked = Vec::new();
        // The nearest one that is not reached yet, again and again.
        let mut reached = BTreeSet::from([0]);
        while reached.len() < self.rooms.len() {
            let pairs = reached.iter().flat_map(|a| (0..self.rooms.len()).map(|b| (*a, b)));
            let open = pairs.filter(|(_, b)| !reached.contains(b));
            let Some((a, b)) = open.min_by_key(|(a, b)| (far(&self.rooms[*a], &self.rooms[*b]), *a, *b)) else { break };
            reached.insert(b);
            linked.push((a, b));
        }
        let mut others: Vec<(usize, usize)> = (0..self.rooms.len()).flat_map(|a| (0..a).map(move |b| (b, a))).collect();
        others.retain(|(a, b)| !linked.contains(&(*a, *b)) && !linked.contains(&(*b, *a)));
        others.sort_by_key(|(a, b)| (far(&self.rooms[*a], &self.rooms[*b]), *a, *b));
        others.truncate(self.rooms.len());
        random.shuffle(&mut others);
        others.truncate((dig.loops * self.rooms.len() as f32).round() as usize);
        for (a, b) in linked.into_iter().chain(others) {
            ways[a] += 1;
            ways[b] += 1;
            self.dig(self.rooms[a].middle(), self.rooms[b].middle());
        }
        self.ways = ways;
    }

    /// The cheapest way between two cells: through walls at a right angle, and along corridors that are there.
    fn dig(&mut self, from: Cell, to: Cell) {
        let cost = |cell: Cell| -> Option<i32> {
            if !self.is_inside(cell) {
                return None;
            }
            if self.at(cell) != '#' {
                return Some(2);
            }
            if self.rooms.iter().any(|room| room.is_corner(cell)) {
                return None;
            }
            let near = SIDES.iter().filter(|side| self.at(side.of(cell)) != '#').count() as i32;
            let through = self.rooms.iter().filter(|room| room.away(cell) == 1).count() as i32;
            Some(3 + 12 * through + 4 * (near - through).max(0))
        };
        let mut best: BTreeMap<Cell, (i32, Cell)> = BTreeMap::from([(from, (0, from))]);
        let mut open = BTreeSet::from([(0, from)]);
        while let Some((so_far, cell)) = open.pop_first() {
            if cell == to {
                break;
            }
            for next in SIDES.map(|side| side.of(cell)) {
                let Some(cost) = cost(next) else { continue };
                let sum = so_far + cost;
                if best.get(&next).is_none_or(|(known, _)| sum < *known) {
                    if let Some((known, _)) = best.insert(next, (sum, cell)) {
                        open.remove(&(known, next));
                    }
                    open.insert((sum, next));
                }
            }
        }
        let mut cell = to;
        if best.contains_key(&to) {
            while cell != from {
                self.open(cell);
                cell = best[&cell].1;
            }
            return;
        }
        // Everything else is in the way, so go straight through it.
        while cell != from {
            let axis = usize::from(cell[0] == from[0]);
            cell[axis] += (from[axis] - cell[axis]).signum();
            self.open(cell);
        }
    }
    fn open(&mut self, cell: Cell) {
        if self.at(cell) == '#' {
            self.set(cell, '.');
        }
    }

    /// Where a corridor goes through the wall of a room.
    fn doors(&mut self, random: &mut Random) {
        for y in 1..self.size[1] - 1 {
            for x in 1..self.size[0] - 1 {
                let cell = [x, y];
                let solid = SIDES.map(|side| self.at(side.of(cell)) == '#');
                let straight = solid == [true, false, true, false] || solid == [false, true, false, true];
                let to_room = self.rooms.iter().any(|room| room.away(cell) == 1);
                let first = SIDES.iter().all(|side| self.at(side.of(cell)) != '+');
                if self.at(cell) == '.' && straight && to_room && first && random.chance(0.8) {
                    self.set(cell, '+');
                }
            }
        }
    }

    /// How many steps each cell is away from one of them.
    fn steps(&self, from: Cell) -> BTreeMap<Cell, i32> {
        self.steps_over(from, |cell| self.walks(cell))
    }
    fn steps_over(&self, from: Cell, is_free: impl Fn(Cell) -> bool) -> BTreeMap<Cell, i32> {
        let mut steps = BTreeMap::from([(from, 0)]);
        let mut next = VecDeque::from([from]);
        while let Some(cell) = next.pop_front() {
            for beside in SIDES.map(|side| side.of(cell)) {
                if is_free(beside) && !steps.contains_key(&beside) {
                    steps.insert(beside, steps[&cell] + 1);
                    next.push_back(beside);
                }
            }
        }
        steps
    }

    fn fill(&mut self, dig: &Dig, random: &mut Random) {
        if self.rooms.is_empty() {
            return;
        }
        let (start, ways) = (self.start(), self.ways.clone());
        let steps = self.steps(start);
        let far = |room: &Room| room.cells().filter_map(|cell| steps.get(&cell)).max().copied().unwrap_or(0);
        let far = |room: &Room| steps.get(&room.middle()).copied().unwrap_or_else(|| far(room));
        let last = (1..self.rooms.len()).max_by_key(|room| (far(&self.rooms[*room]), *room)).unwrap_or(0);
        if self.down.is_none() {
            self.set(start, '@');
        }
        if last > 0 && self.up.is_none() {
            self.set(self.rooms[last].middle(), 'X');
        } else if self.up.is_none() && self.down.is_some() {
            let free = self.rooms[0].cells().filter(|cell| self.at(*cell) == '.');
            if let Some(cell) = free.max_by_key(|cell| (steps.get(cell).copied(), *cell)) {
                self.set(cell, 'X');
            }
        }
        // Treasure is where the way ends, or else far away. Foes are everywhere but at the start.
        let mut ends: Vec<usize> = (1..self.rooms.len()).filter(|room| *room != last).collect();
        ends.sort_by_key(|room| (ways[*room], -far(&self.rooms[*room]), *room));
        ends.push(last);
        for i in 0..dig.treasure as usize {
            let room = self.rooms[ends[i % ends.len()]];
            self.drop_in(room, '?', &[], random);
        }
        let mut others: Vec<usize> = (1..self.rooms.len()).collect();
        random.shuffle(&mut others);
        for i in 0..dig.foes as usize {
            let Some(room) = others.get(i % others.len().max(1)).copied() else { break };
            self.drop_in(self.rooms[room], '!', &[], random);
        }
        let things: Vec<char> = dig.things.keys().filter_map(|key| key.chars().next()).collect();
        let floor: Vec<Cell> = self.rooms.iter().flat_map(|room| room.cells()).collect();
        for (letter, every) in dig.things.iter().filter_map(|(key, every)| Some((key.chars().next()?, *every))) {
            for _ in 0..floor.len() as u32 / every.max(1) {
                if let Some(room) = random.pick(&self.rooms).copied() {
                    self.drop_in(room, letter, &things, random);
                }
            }
        }
        // A piece of wall between two others that one room or corridor sees.
        let is_solid = |letter: char| letter == '#' || dig.walls.keys().any(|key| key.starts_with(letter));
        for (letter, every) in dig.walls.iter().filter_map(|(key, every)| Some((key.chars().next()?, *every))) {
            let mut free = Vec::new();
            for cell in (0..self.size[1]).flat_map(|y| (0..self.size[0]).map(move |x| [x, y])) {
                let solid = SIDES.map(|side| is_solid(self.at(side.of(cell))));
                let beside = |a: usize, b: usize| solid[a] && solid[b];
                let seen = |a: usize, b: usize| solid[a] != solid[b];
                if self.at(cell) == '#' && (beside(0, 2) && seen(1, 3) || beside(1, 3) && seen(0, 2)) {
                    free.push(cell);
                }
            }
            let count = free.len() / every.max(1) as usize;
            random.shuffle(&mut free);
            let mut taken: Vec<Cell> = Vec::new();
            for cell in free {
                let apart = |other: &Cell| (other[0] - cell[0]).abs() + (other[1] - cell[1]).abs() > 2;
                if taken.len() < count && taken.iter().all(apart) {
                    self.set(cell, letter);
                    taken.push(cell);
                }
            }
        }
    }

    /// On a free cell of a room, not in the way of a door. Nobody walks through `things`.
    fn drop_in(&mut self, room: Room, letter: char, things: &[char], random: &mut Random) {
        let is_way = |cell: Cell| {
            let door = |side: &Side| room.away(side.of(cell)) == 1 && self.at(side.of(cell)) != '#';
            SIDES.iter().any(door)
        };
        let free: Vec<Cell> = room.cells().filter(|cell| self.at(*cell) == '.').collect();
        let (ways, mut quiet): (Vec<Cell>, Vec<Cell>) = free.into_iter().partition(|cell| is_way(*cell));
        while let Some(cell) = random.pick(&quiet).or(random.pick(&ways).filter(|_| letter == '!')).copied() {
            if !things.contains(&letter) || !self.cuts_off(cell, things) {
                self.set(cell, letter);
                return;
            }
            quiet.retain(|other| *other != cell);
        }
    }

    /// Whether something in this cell would leave a floor that cannot be reached.
    fn cuts_off(&self, cell: Cell, things: &[char]) -> bool {
        let is_free = |other: Cell| other != cell && self.walks(other) && !things.contains(&self.at(other));
        // Those around it, one after the other. If they are joined there, nothing is cut off.
        let around = SIDES.map(|side| [side.of(cell), side.next().of(side.of(cell))]).concat();
        let free: Vec<bool> = around.iter().map(|other| is_free(*other)).collect();
        let runs = (0..8).filter(|i| free[*i] && !free[(i + 7) % 8] && (i % 2 == 0 || free[(i + 1) % 8])).count();
        if runs <= 1 {
            return false;
        }
        let cells = (0..self.size[1]).flat_map(|y| (0..self.size[0]).map(move |x| [x, y]));
        self.steps_over(self.start(), is_free).len() != cells.filter(|other| is_free(*other)).count()
    }
}
