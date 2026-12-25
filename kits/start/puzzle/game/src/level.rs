//! Levels, rooms and things: the files that say what there is, and what is wrong in them.
use super::rules::{Now, Plan};
use crate::kit::menus;
use agentengine_game::prelude::*;
use agentengine_game::world::read_file;
use std::collections::BTreeMap;

/// For `agentengine describe levels`.
const ABOUT: &str = r##"
# assets/levels/<room>-<number>.toml. The room is a file of assets/rooms, and the number is the place in it.
title = "Cold feet"             # Every level has another one: a player's progress is kept by it.
best = 9                        # The fewest steps. `cargo test levels` finds them, and says what belongs here.
tells = "Try {undo}."           # One line for whoever sees something new. An action in braces becomes its key.
power = 12                      # Steps of a full battery. Leave it out for a level without one.
room = "kitchen"                # Only if the level looks like another room than the one in its name.
rows = """
#######
#2.11.#
#@.c~C#
#.(..=#
#######
"""
below = """

    =
"""                             # What lies below something, at the same place as in `rows`. Often not needed.

# A room is a rectangle with `#` all around.
#  .        floor                          #  within the room: a low wall
#  @        the robot of the player        &  its twin, which does everything as in a mirror
#  a to y   something to push, see assets/things: c chair, p plant, ..
#  A to Y   the place where it belongs
#  0 to 9   heavy furniture, see [heavy] in the file of the room
#  ~        ice: whatever comes here glides until something is in the way
#  =        a loose rug: whoever comes onto it slides with it
#  ( [ {    a button: red, blue or yellow
#  ) ] }    a door, open while all buttons of its colour are down
#  z        the dog. A thing that is pushed to one of the eight cells around it wakes it up
#  +        fills the battery
"##;

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Level {
    pub title: String,
    pub best: u32,
    pub tells: String,
    pub power: u8,
    pub room: String,
    pub rows: String,
    pub below: String,
    /// What the robot does by itself, behind the title: `U`, `R`, `D` and `L`.
    pub demo: String,
    /// Where the camera stands behind the title, from the middle of the room. A level leaves it out, and is seen as a whole.
    pub eye: Option<Vec3>,
    /// Where `rows` begins in the file, for whoever tells a mistake.
    #[reflect(skip)]
    line: u32,
}

/// `assets/rooms/<name>.toml`: how its levels look.
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Room {
    pub title: String,
    pub order: u32,
    pub light: String,
    pub walls: String,
    pub floor: Material,
    /// Around the dog.
    pub rug: Material,
    /// Of the floor on the small picture of a level.
    pub color: Color,
    /// What is around the house, and what grows there: `high` only behind it.
    pub ground: Material,
    pub season: String,
    pub low: Vec<String>,
    pub high: Vec<String>,
    /// For each two cells of the wall behind, again and again: `home/window`, something that hangs there, or nothing.
    pub hang: Vec<String>,
    pub heavy: BTreeMap<String, Heavy>,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Heavy {
    pub prefab: String,
    /// Cells from left to right, and from the back to the front.
    pub wide: usize,
    pub deep: usize,
    pub size: f64,
    pub turn: f64,
    /// Nothing hangs behind it.
    pub tall: bool,
}
impl Default for Heavy {
    fn default() -> Self {
        Self { prefab: String::new(), wide: 1, deep: 1, size: 1., turn: 180., tall: false }
    }
}

/// `assets/things/<name>.toml`: something that can be pushed.
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Thing {
    pub letter: String,
    pub prefab: String,
    pub size: f64,
    pub turn: f64,
    pub color: Color,
}

pub fn types(types: &mut Types) {
    types.texts::<Level>("levels", "toml", ABOUT, read).check_files("levels", check).scenes_in("levels");
    types.files::<Room>("rooms").files::<Thing>("things");
}

/// One file, with the line of what is wrong in its maps.
fn read(path: &str, text: &str) -> Result<Level, Vec<Fault>> {
    let mut level: Level = read_file(path, text)?;
    let line = |key: &str| text.lines().position(|line| line.starts_with(key)).map_or(0, |line| line as u32 + 1);
    level.line = line("rows");
    match Plan::read(&level.rows, &level.below, level.power) {
        Ok(_) => Ok(level),
        Err(fault) => {
            let line = line(&fault.file) + fault.line;
            Err(vec![fault.at(path, line)])
        }
    }
}

/// What only several files together show.
fn check(world: &World) -> Vec<Fault> {
    let (levels, rooms, things) = (world.files::<Level>(), world.files::<Room>(), world.files::<Thing>());
    let mut faults = Vec::new();
    let mut titles = BTreeMap::new();
    for (name, level) in levels.iter() {
        let path = format!("assets/levels/{name}.toml");
        if let Some(other) = titles.insert(&level.title, name) {
            faults.push(Fault::new(format!("`{other}` has the title \"{}\" too", level.title)).at(&*path, 1));
        }
        let room = match rooms.find(level.room_of(name)) {
            Ok(room) => room,
            Err(fault) => {
                faults.push(fault.at(&*path, 1));
                continue;
            }
        };
        for (y, row) in level.rows.lines().enumerate() {
            let mut tell = |cause: String, fix: String| {
                faults.push(Fault::new(cause).fix(fix).at(&*path, level.line + 1 + y as u32))
            };
            for letter in row.chars() {
                let small = letter.to_ascii_lowercase();
                if letter.is_ascii_digit() && !room.heavy.contains_key(&letter.to_string()) {
                    let known: Vec<_> =
                        room.heavy.iter().map(|(digit, one)| format!("{digit} {}", one.prefab)).collect();
                    tell(
                        format!("{} has no furniture `{letter}`", room.title),
                        format!("use one of: {}", known.join(", ")),
                    );
                } else if matches!(small, 'a'..='y') && !things.values().any(|one| one.letter.starts_with(small)) {
                    let known: Vec<_> = things.iter().map(|(name, one)| format!("{} {name}", one.letter)).collect();
                    tell(format!("there is no thing `{small}`"), format!("use one of: {}", known.join(", ")));
                }
            }
        }
    }
    faults
}

impl Level {
    /// The name of the file of its room.
    pub fn room_of<'a>(&'a self, name: &'a str) -> &'a str {
        if self.room.is_empty() { name.split('-').next().unwrap_or(name) } else { &self.room }
    }
    /// The rules of this level. `more` is how much more a battery holds, in percent.
    pub fn plan(&self, more: u32) -> Result<(Plan, Now), Fault> {
        Plan::read(&self.rows, &self.below, (u32::from(self.power) * (100 + more) / 100).min(255) as u8)
    }
    /// The letter of a cell.
    pub fn letter(&self, x: usize, y: usize) -> char {
        self.rows.lines().nth(y).and_then(|row| row.chars().nth(x)).unwrap_or('#')
    }
}

pub fn level(world: &World, name: &str) -> Result<Level> {
    world.files::<Level>().find(name).cloned()
}
/// How a level looks.
pub fn room(world: &World, name: &str) -> Room {
    let level = level(world, name).unwrap_or_default();
    world.files::<Room>().get(level.room_of(name)).cloned().unwrap_or_default()
}
/// The thing with this letter.
pub fn thing(world: &World, letter: char) -> Option<Thing> {
    world.files::<Thing>().values().find(|thing| thing.letter.starts_with(letter)).cloned()
}
/// All levels in their order, with the names of their files. The one behind the title has no number.
pub fn all(world: &World) -> Vec<(String, Level)> {
    let place = |name: &str| Some((room(world, name).order, name.rsplit_once('-')?.1.parse::<u32>().ok()?));
    let levels = world.files::<Level>();
    let mut all: Vec<_> = levels.iter().filter_map(|(name, level)| Some((place(name)?, name, level))).collect();
    all.sort_by_key(|(place, ..)| *place);
    all.into_iter().map(|(_, name, level)| (name.clone(), level.clone())).collect()
}
/// The same for `system/menus`, which knows them by their titles.
pub fn list(world: &World) -> Vec<menus::Level> {
    let named = |(name, level): (String, Level)| menus::Level {
        tip: self::room(world, &name).title,
        name: level.title,
        ..Default::default()
    };
    all(world).into_iter().map(named).collect()
}
