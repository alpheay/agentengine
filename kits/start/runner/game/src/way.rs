//! The way: pieces out of letters, put together by chance while somebody runs over them. A piece is a file of
//! `assets/pieces`, what it is made of is a file of `assets/lands`.
use super::things::placed;
use agentengine_game::prelude::*;
use agentengine_game::sprite::{Tile, Tilemap};

/// One piece of the way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    /// Its picture, from the upper row to the lower one, all as long as the longest.
    pub rows: Vec<Vec<char>>,
    /// It comes only after so many metres.
    pub from: f32,
    /// 2 comes twice as often as 1.
    pub often: f32,
    /// It does not come when the runner is slower than this, or faster.
    pub slow: f32,
    pub fast: f32,
    /// An action and what it does, for a sign over the picture.
    pub hint: Option<(String, String)>,
    /// In which row from below the ground lies at its two ends.
    pub ends: [i32; 2],
}

pub const ABOUT: &str = "\
A piece of the way. Below the first empty line stands its picture:
  #  ground          =  a ledge, to jump up through      ~  water          ^  spikes
  /  a slope up      \\  a slope down                     x  a crate        .  air
  o  a gem           c  a cherry                         m  a mushroom that throws the runner up
  r  an opossum      q  a frog that hops                 e  an eagle
It begins and ends with ground. The two ends can be of a different height: the next piece goes on from there.
Above the empty line, all of it can be left out:
  from 200           It comes only after so many metres.
  often 2            Twice as often as others.
  slow 8             Not when the runner is slower than this, in metres per second.
  fast 10            Not when the runner is faster than this.
  hint jump Again    Tells the player what an action does.
  # A line that explains.";

/// What stands at a letter, how far above the lower edge of its cell.
const THINGS: [(char, &str, f32); 6] = [
    ('o', "gem", 0.5),
    ('c', "cherry", 0.5),
    ('m', "mushroom", 0.),
    ('r', "opossum", 0.),
    ('q', "frog", 0.),
    ('e', "eagle", 0.5),
];
const TILES: &str = "#/\\=~^x.";

impl Piece {
    pub fn read(path: &str, text: &str) -> Result<Self, Vec<Fault>> {
        let (mut piece, mut faults) = (Self { often: 1., fast: 99., ..Self::default() }, Vec::new());
        let mut wrong = |line: usize, cause: String, fix: &str| {
            faults.push(Fault::new(cause).at(path, line as u32 + 1).fix(fix));
        };
        let empty = text.lines().position(|line| line.trim().is_empty()).unwrap_or(0);
        for (n, line) in text.lines().take(empty).enumerate().filter(|(_, line)| !line.starts_with('#')) {
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            let number = rest.trim().parse::<f32>();
            match (word, number) {
                ("from", Ok(number)) => piece.from = number,
                ("often", Ok(number)) => piece.often = number,
                ("slow", Ok(number)) => piece.slow = number,
                ("fast", Ok(number)) => piece.fast = number,
                ("hint", _) => piece.hint = rest.split_once(' ').map(|(name, does)| (name.into(), does.into())),
                ("from" | "often" | "slow" | "fast", _) => {
                    wrong(n, format!("`{rest}` is no number"), "write one, such as 2")
                }
                _ => wrong(n, format!("nobody knows the word `{word}`"), "write one of from, often, slow, fast, hint"),
            }
        }
        let own: String = THINGS.iter().map(|(letter, ..)| *letter).collect();
        let first = if empty == 0 { 0 } else { empty + 1 };
        let rows: Vec<(usize, &str)> =
            text.lines().enumerate().skip(first).filter(|(_, row)| !row.trim().is_empty()).collect();
        for (n, row) in &rows {
            for (x, letter) in row.chars().enumerate().filter(|(_, l)| !TILES.contains(*l) && !own.contains(*l)) {
                let cause = format!("nobody knows the letter `{letter}` in column {}", x + 1);
                wrong(*n, cause, &format!("write one of {TILES}{own}"));
            }
        }
        let wide = rows.iter().map(|(_, row)| row.chars().count()).max().unwrap_or(0);
        let long = |row: &str| row.chars().chain(std::iter::repeat('.')).take(wide).collect();
        piece.rows = rows.iter().map(|(_, row)| long(row)).collect();
        let last = rows.last().map_or(0, |(n, _)| *n);
        // Whoever comes from the piece before has to land on something.
        for (end, side) in [(0, "begins"), (wide.saturating_sub(1), "ends")] {
            let inner = if end == 0 { 1 } else { end.saturating_sub(1) };
            match (piece.ground(end), piece.ground(inner)) {
                (Some(row), Some(other)) if row == other => piece.ends[usize::from(end > 0)] = row,
                _ => wrong(last, format!("it {side} without two cells of even ground"), "write `##` there"),
            }
        }
        for (x, y) in (0..wide).flat_map(|x| (0..rows.len()).map(move |y| (x, y))) {
            let beside = match piece.rows[y][x] {
                '/' if x > 0 => piece.rows[y][x - 1],
                '\\' => piece.rows[y].get(x + 1).copied().unwrap_or('.'),
                _ => '.',
            };
            if beside == '#' {
                wrong(
                    rows[y].0,
                    format!("the slope in column {} begins below the ground beside it", x + 1),
                    "write it one row higher",
                );
            }
            if "/\\".contains(piece.rows[y][x]) && piece.rows.get(y + 1).is_none_or(|row| row[x] != '#') {
                wrong(rows[y].0, format!("the slope in column {} has no ground below it", x + 1), "write a `#` there");
            }
        }
        if faults.is_empty() { Ok(piece) } else { Err(faults) }
    }
    /// The highest row, from below, with ground in this column.
    fn ground(&self, x: usize) -> Option<i32> {
        let row = self.rows.iter().position(|row| row.get(x) == Some(&'#'))?;
        Some((self.rows.len() - 1 - row) as i32)
    }
    pub fn long(&self) -> i32 {
        self.rows.first().map_or(0, |row| row.len() as i32)
    }
}

/// What the way is made of, and what grows beside it.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Land {
    /// A tile of `sprites/pixel/tiles.toml`: `ground` has grass, `earth` has none, `temple` is worked stone.
    pub ground: String,
    /// The first word of its slopes, `earth-` for `earth-up`. Without slopes it has `-`.
    pub slopes: String,
    /// What its ledges are: `ledge` has grass, `log` is wood.
    pub ledge: String,
    /// Within the ground.
    pub inside: Vec<String>,
    /// On the ground, one cell high, on so much of it.
    pub grows: Vec<String>,
    pub wild: f64,
    /// What feet sound like here: `grass`, `dirt`, `stone` or another folder of `assets/sounds/steps`.
    pub steps: String,
    /// Behind the way: frames of `sprites/pixel/things.webp` or prefabs of `run`, about so many cells apart.
    pub stands: Vec<String>,
    #[reflect(min = 1)]
    pub apart: i32,
    /// The wall behind it, and so many cells above the ground its ceiling. 0 is open sky.
    pub wall: String,
    pub ceiling: i32,
    /// How much of the light of the day comes in.
    #[reflect(min = 0, max = 1)]
    pub light: f32,
    /// How much of the lamps shines also by day.
    #[reflect(min = 0, max = 1)]
    pub lamps: f32,
}

impl Default for Land {
    fn default() -> Self {
        let (slopes, wall) = (String::new(), String::new());
        let (inside, grows, stands) = (Vec::new(), Vec::new(), Vec::new());
        let (ground, steps) = ("ground".into(), "grass".into());
        Self {
            ground,
            slopes,
            ledge: "ledge".into(),
            inside,
            grows,
            wild: 0.,
            steps,
            stands,
            apart: 9,
            wall,
            ceiling: 0,
            light: 1.,
            lamps: 0.,
        }
    }
}

/// The two maps of the way: the ground, and ledges that stop only what comes from above.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
pub enum Map {
    Ground,
    Ledges,
}
/// Something that stands on the way, and is taken away when it is behind the runner.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
pub struct Passes {}

/// How far the way is made, and what comes next.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Way {
    pub dice: Random,
    /// The first and the last column that are there, and the highest row of the ground at the end.
    pub begin: i32,
    pub end: i32,
    pub ground: i32,
    /// The names of the pieces, with the column in which each begins. The last one is the newest.
    pub made: Vec<(i32, String)>,
    /// Which land it is in, and from which column on.
    pub lands: Vec<(i32, String)>,
    /// How high the ground of each stretch is at least, and where it begins.
    pub levels: Vec<(i32, i32)>,
    /// The next column in which something large can stand.
    pub stands: i32,
}

/// The lowest and the highest that the ground goes.
const HEIGHTS: [i32; 2] = [-1, 7];
/// So far below the runner the ground still has to be drawn.
const DEEP: i32 = 10;
const NEVER: u64 = 0x5eed;

impl Default for Way {
    fn default() -> Self {
        Self::new(NEVER)
    }
}

impl Way {
    pub fn new(dice: u64) -> Self {
        let dice = Random::new(dice);
        Self {
            dice,
            begin: -24,
            end: -24,
            ground: 2,
            made: Vec::new(),
            lands: Vec::new(),
            levels: Vec::new(),
            stands: -20,
        }
    }
    /// Which piece is in this column.
    pub fn piece_at(&self, x: f32) -> Option<&str> {
        self.made.iter().rev().find(|(begin, _)| *begin as f32 <= x).map(|(_, name)| name.as_str())
    }
    pub fn land_at(&self, x: f32) -> Option<&str> {
        self.lands.iter().rev().find(|(begin, _)| *begin as f32 <= x).map(|(_, name)| name.as_str())
    }

    /// The next piece by chance, and none of the last ones again if there are others. `metres` is where it will be.
    pub fn choose(&mut self, world: &World, only: &[String], metres: f32, speed: f32) -> Option<String> {
        let all = world.files::<Piece>();
        let last: Vec<&str> = self.made.iter().rev().take(5).map(|(_, name)| name.as_str()).collect();
        let slopes = self.land(world).is_none_or(|land| land.slopes != "-");
        let fits = |name: &str, piece: &Piece| {
            let end = self.ground + piece.ends[1] - piece.ends[0];
            (only.is_empty() || only.iter().any(|one| one == name))
                && piece.often > 0.
                && piece.from <= metres
                && (piece.slow..=piece.fast).contains(&speed)
                && (HEIGHTS[0]..=HEIGHTS[1]).contains(&end)
                && (slopes || !piece.rows.iter().flatten().any(|letter| "/\\".contains(*letter)))
        };
        let mut fitting: Vec<(&String, f64)> = all
            .iter()
            .filter(|(name, piece)| fits(name, piece))
            .map(|(name, piece)| (name, f64::from(piece.often)))
            .collect();
        if fitting.iter().any(|(name, _)| !last.contains(&name.as_str())) {
            fitting.retain(|(name, _)| !last.contains(&name.as_str()));
        }
        let mut left = self.dice.range(0., fitting.iter().map(|(_, often)| often).sum());
        let found = fitting.iter().find(|(_, often)| {
            left -= often;
            left <= 0.
        });
        found.or(fitting.last()).map(|(name, _)| (*name).clone())
    }
    fn land(&self, world: &World) -> Option<Land> {
        world.files::<Land>().get(&self.lands.last()?.1).cloned()
    }
    /// From here on it is another land.
    pub fn enter(&mut self, land: &str) {
        if self.lands.last().is_none_or(|(_, last)| last != land) {
            self.lands.push((self.end, land.into()));
        }
    }

    /// Even ground, to land and to look ahead.
    pub fn rest<C>(&mut self, world: &mut World, step: &mut Step<C>, cells: i32) {
        self.lay(world, step, &Piece { rows: vec![vec!['#'; cells.max(1) as usize]], ..Piece::default() }, "");
    }
    pub fn piece<C>(&mut self, world: &mut World, step: &mut Step<C>, name: &str) {
        match world.files::<Piece>().find(name) {
            Ok(piece) => self.lay(world, step, piece, name),
            Err(fault) => step.fault(fault),
        }
    }

    fn lay<C>(&mut self, world: &mut World, step: &mut Step<C>, piece: &Piece, name: &str) {
        let land = self.land(world).unwrap_or_default();
        let (high, low) = (piece.rows.len() as i32, self.ground - piece.ends[0]);
        let letter = |x: i32, y: i32| match high - 1 - y {
            row if row >= high => match piece.rows[high as usize - 1][x as usize] {
                '~' | 'w' => 'w',
                '#' | 'x' | '^' => '#',
                _ => '.',
            },
            row if row < 0 => '.',
            row => piece.rows[row as usize][x as usize],
        };
        // One ledge that nobody sees, because a map without any tile has no form.
        let (mut cells, mut ledges, mut things) = (Vec::new(), vec![[self.end, low - 40]], Vec::new());
        for (x, y) in (0..piece.long()).flat_map(|x| (-DEEP..high.max(1) + 1).map(move |y| (x, y))) {
            let at = [self.end + x, low + y];
            let own = letter(x, y);
            let tile = match own {
                '#' if letter(x, y + 1) == '/' => format!("{}up-foot", land.slopes),
                '#' if letter(x, y + 1) == '\\' => format!("{}down-foot", land.slopes),
                '#' if letter(x, y + 1) == '#' && self.dice.chance(0.09) => {
                    self.dice.pick(&land.inside).cloned().unwrap_or(land.ground.clone())
                }
                '#' => land.ground.clone(),
                '/' => format!("{}up", land.slopes),
                '\\' => format!("{}down", land.slopes),
                '~' if letter(x, y + 1) == '~' => "water".into(),
                '~' => "water-top".into(),
                'w' => "water".into(),
                '^' => "spikes".into(),
                'x' => "crate".into(),
                _ => String::new(),
            };
            if !tile.is_empty() {
                cells.push((1, at, tile));
            }
            if own == '=' {
                ledges.push(at);
            }
            if let Some((_, prefab, up)) = THINGS.iter().find(|(letter, ..)| *letter == own) {
                things.push((*prefab, json!({"at": [f64::from(at[0]) + 0.5, f64::from(at[1]) + f64::from(*up)]})));
            }
            let free = own == '.' && letter(x, y - 1) == '#';
            if free && self.dice.chance(land.wild) {
                cells.extend(self.dice.pick(&land.grows).map(|tile| (2, at, tile.clone())));
            }
            let even = free && (-2..=2).all(|n| x + n < 0 || x + n >= piece.long() || letter(x + n, y - 1) == '#');
            if even && at[0] >= self.stands && !land.stands.is_empty() {
                let what = self.dice.pick(&land.stands).cloned().unwrap_or_default();
                self.stands =
                    at[0] + self.dice.whole(i64::from(land.apart) * 2 / 3, i64::from(land.apart) * 3 / 2) as i32;
                let layer = -3 - (at[0] & 1);
                let sprite = json!({"image": "sprites/pixel/things.webp", "frame": what, "layer": layer});
                things.push(match what.as_str() {
                    "lamp" => ("lamp", json!({"at": [at[0], at[1]]})),
                    _ => ("plant", json!({"at": [at[0], at[1]], "sprite": sprite})),
                });
            }
        }
        if !land.wall.is_empty() {
            let above = self.ground.max(low + piece.ends[1]) + land.ceiling.max(1);
            let columns = self.end..self.end + piece.long();
            for (x, y) in columns.flat_map(|x| (low - 1..above + 8).map(move |y| (x, y))) {
                cells.push((0, [x, y], if self.dice.chance(0.1) { "bricks-ivy".into() } else { land.wall.clone() }));
                if y >= above && land.ceiling > 0 {
                    cells.push((1, [x, y], land.ground.clone()));
                }
            }
        }
        // Where a wall begins and where it ends stands a pillar.
        if let [.., (_, before), (begin, _)] = self.lands.as_slice()
            && *begin == self.end
        {
            let before = world.files::<Land>().get(before).cloned().unwrap_or_default();
            for (x, own) in [(self.end - 1, &before), (self.end, &land)].iter().filter(|(_, own)| !own.wall.is_empty())
            {
                cells.extend((1..own.ceiling + 1).map(|up| (0, [*x, self.ground + up], "post".into())));
            }
        }
        world.each::<(&Map, &mut Tilemap)>(|_, (map, tiles)| match map {
            Map::Ground => cells.iter().for_each(|(layer, at, tile)| tiles.set(*layer, *at, Tile::terrain(tile))),
            Map::Ledges => ledges.iter().for_each(|at| tiles.set(0, *at, Tile::terrain(&land.ledge))),
        });
        for (prefab, mut table) in things {
            table["passes"] = json!({});
            step.spawn(world, &format!("run/{prefab}"), "", table);
        }
        if !name.is_empty() {
            self.made.push((self.end, name.into()));
        }
        self.levels.push((self.end, self.ground.min(self.ground + piece.ends[1] - piece.ends[0])));
        self.end += piece.long();
        self.ground += piece.ends[1] - piece.ends[0];
    }

    /// Nobody comes back to what lies before this column.
    pub fn forget(&mut self, world: &mut World, to: i32) {
        if to < self.begin + 8 {
            return;
        }
        let (from, to) = (self.begin, to.min(self.end));
        world.each::<(&Map, &mut Tilemap)>(|_, (_, tiles)| {
            for layer in 0..tiles.layers.len() {
                let old = |at: &[i32; 2]| (from..to).contains(&at[0]);
                let old: Vec<[i32; 2]> = tiles.layers[layer].cells.iter().map(|(at, _)| at).filter(old).collect();
                old.into_iter().for_each(|at| tiles.clear(layer, at));
            }
        });
        let gone: Vec<Entity> =
            placed::<Passes>(world).filter(|(.., at)| at.x < to as f32).map(|(one, ..)| one).collect();
        for one in gone {
            world.despawn(one);
        }
        self.begin = to;
        self.levels.retain(|(begin, _)| *begin > to - 40);
        // The one that goes on until here stays.
        for list in [&mut self.made, &mut self.lands] {
            let first = list.iter().rposition(|(begin, _)| *begin <= to).unwrap_or(0);
            list.drain(..first);
        }
    }
}

/// How high the ground is in this column, or the next one that has some.
pub fn ground(world: &World, x: i32) -> Option<Vec2> {
    let top = |x: i32| (HEIGHTS[0]..HEIGHTS[1] + 8).rev().find(|y| letter(world, [x, *y]) == '#').map(|y| (x, y + 1));
    let even = |x: &i32| top(*x).is_some() && top(*x).map(|(_, y)| y) == top(x + 1).map(|(_, y)| y);
    (x..x + 24).find(even).and_then(top).map(|(x, y)| Vec2::new(x as f32 + 0.5, y as f32))
}

/// What lies in the cells of the way, for whoever has to find his way over it.
pub fn letter(world: &World, at: [i32; 2]) -> char {
    let mut found = '.';
    for (one, map) in world.all::<Map>() {
        let Some(tiles) = world.get::<Tilemap>(one) else { continue };
        let tile = tiles.get(if *map == Map::Ground { 1 } else { 0 }, at);
        let Some(agentengine_game::sprite::TileKind::Terrain(name)) = tile.map(|tile| tile.kind) else { continue };
        found = match name.as_str() {
            "water" | "water-top" => '~',
            "spikes" => '^',
            "ledge" | "log" => '=',
            up if up.ends_with("up") => '/',
            down if down.ends_with("down") => '\\',
            _ => '#',
        };
    }
    found
}
