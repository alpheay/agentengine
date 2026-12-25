//! A level out of letters. Where a scene has a [`Stage`], its plan becomes ground, water, ladders, lifts and wind, and
//! whatever stands at a letter. Which letter is which prefab is in `assets/prefabs/land/any.toml`.
use agentengine_game::prelude::*;
use agentengine_game::world::{Maker, Parts, Spot};
use std::collections::{BTreeMap, BTreeSet};

/// A level, drawn with letters. One of them is a cell, one unit wide and high.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Stage {
    /// Pictures that stand side by side, from left to right, on the same lower edge. In their rows, `#` is ground, `/` and `\` slopes, `=` a ledge to jump up through, `H` a ladder, `~` water,
    /// `)` and `(` water that flows to the right and left, `%` lava, `^` spikes, `[` a lift and `]` where it goes, `:` air
    /// that rises, `}` and `{` wind to the right and left, `@` the hero. A dot or a space is air.
    pub plan: Vec<String>,
    /// The prefab of the hero.
    #[reflect(default = "player")]
    pub hero: String,
    /// What the ground is made of: grass, dirt, sand, snow, stone or purple.
    pub ground: String,
    /// Letters that are tiles, such as `B = "things:bricks"` for a tile of `sprites/platformer/things.toml`.
    pub tiles: BTreeMap<String, String>,
    /// Letters that are prefabs. They stand on the lower edge of their cell.
    pub stands: BTreeMap<String, String>,
    /// The same for those whose place is the middle of the cell.
    pub floats: BTreeMap<String, String>,
    /// What grows on free ground by itself. A name twice comes twice as often.
    pub plants: Vec<String>,
    /// On how much of the ground, from 0 to 1.
    #[reflect(min = 0, max = 1)]
    pub wild: f64,
    /// For the letters `!`, from left to right: an action and what it does, such as `jump Jump`, or `- Wait` without a key.
    pub signs: Vec<String>,
    /// What colours the layers far behind, and by how much in the last two digits: `near`, `middle`, `far`, `clouds` and
    /// `clouds-far`, in a cave `near`, `far` and `roof`. So one picture is a morning, an evening or a night.
    pub haze: BTreeMap<String, String>,
    /// The colour of air that blows.
    #[reflect(default = "#ffffff38")]
    pub air: String,
    /// How fast lifts go, in units per second.
    #[reflect(default = 2.6, min = 0.1)]
    pub lifts: f64,
}

type Cell = [i32; 2];

const SETS: &str = "sprites/platformer/";
/// The cells below slopes, which no plan has to name.
const FEET: [(char, &str); 2] = [('\u{25e2}', "up-foot"), ('\u{25e3}', "down-foot")];

struct Plan<'a> {
    stage: &'a Stage,
    /// Every letter by its cell. The lowest row is 0.
    cells: BTreeMap<Cell, char>,
    size: Cell,
    /// Where there is water, and how it flows, also behind what swims in it.
    water: BTreeMap<Cell, char>,
    /// Where each picture begins, and how many rows it has.
    pictures: Vec<Cell>,
}

impl Stage {
    /// Every letter by its cell, the lowest row being 0, and how wide and high it is. Whatever is in water counts as that.
    pub fn cells(&self) -> (BTreeMap<Cell, char>, Cell) {
        let Plan { mut cells, water, size, .. } = self.read();
        cells.extend(water);
        (cells, size)
    }
    /// Whether somebody stands on this letter.
    pub fn is_solid(&self, letter: char) -> bool {
        // Tiles that stop nobody have no letter of their own in the maps of `land`, but arrows.
        "#/\\".contains(letter)
            || self.tiles.get(letter.encode_utf8(&mut [0; 4]) as &str).is_some_and(|tile| !tile.starts_with("sign"))
    }

    fn read(&self) -> Plan<'_> {
        let (mut cells, mut pictures, mut wide, mut high) = (BTreeMap::new(), Vec::new(), 0, 0);
        for picture in &self.plan {
            let rows: Vec<&str> = picture.trim_end().lines().collect();
            for (line, row) in rows.iter().enumerate() {
                for (x, letter) in row.chars().enumerate().filter(|(_, letter)| !". ".contains(*letter)) {
                    cells.insert([wide + x as i32, (rows.len() - 1 - line) as i32], letter);
                }
            }
            pictures.push([wide, rows.len() as i32]);
            wide += rows.iter().map(|row| row.chars().count()).max().unwrap_or(0) as i32;
            high = high.max(rows.len() as i32);
        }
        let mut water: BTreeMap<Cell, char> = BTreeMap::new();
        let mut left: Vec<(Cell, char)> = cells.iter().map(|(cell, letter)| (*cell, *letter)).collect();
        // What stands beside water is in it.
        while let Some(i) = left.iter().position(|([x, y], letter)| {
            let beside = || water.contains_key(&[x - 1, *y]) || water.contains_key(&[x + 1, *y]);
            "~)(".contains(*letter) || !self.is_solid(*letter) && !"=[]:".contains(*letter) && beside()
        }) {
            let ([x, y], letter) = left.swap_remove(i);
            let beside = [[x - 1, y], [x + 1, y]].iter().find_map(|cell| water.get(cell).copied());
            water.insert([x, y], if "~)(".contains(letter) { letter } else { beside.unwrap_or('~') });
        }
        Plan { stage: self, cells, size: [wide, high], water, pictures }
    }
}

impl Maker for Stage {
    fn make(&self, parts: &mut Parts) {
        let plan = self.read();
        if plan.size[0] == 0 {
            return;
        }
        plan.check(parts);
        plan.around(parts);
        plan.ground(parts);
        plan.areas(parts);
        plan.lifts(parts);
        plan.things(parts);
    }
}

impl Plan<'_> {
    fn at(&self, [x, y]: Cell) -> char {
        self.cells.get(&[x, y]).copied().unwrap_or('.')
    }
    /// The picture that a cell is in, and its row and column there, all counted from 0.
    fn place(&self, [x, y]: Cell) -> [usize; 3] {
        let picture = self.pictures.partition_point(|[left, _]| *left <= x).max(1) - 1;
        let [left, rows] = self.pictures[picture];
        [picture as i32, rows - 1 - y, x - left].map(|n| n.max(0) as usize)
    }
    fn spot(&self, cell: Cell) -> Spot {
        let [picture, row, column] = self.place(cell);
        Spot::letter(format!("plan/{picture}"), row, column)
    }
    fn wrong(&self, parts: &mut Parts, cell: Cell, cause: impl std::fmt::Display, fix: impl Into<String>) {
        let [picture, row, column] = self.place(cell).map(|n| n + 1);
        parts.mistake(self.spot(cell), format!("{cause}: picture {picture}, row {row}, column {column}"), fix);
    }
    /// All cells with one of these letters, from left to right.
    fn all(&self, letters: &str) -> Vec<Cell> {
        self.cells.iter().filter(|(_, letter)| letters.contains(**letter)).map(|(cell, _)| *cell).collect()
    }
    fn is_solid(&self, cell: Cell) -> bool {
        self.stage.is_solid(self.at(cell))
    }

    /// What makes no sense is told with its row and column.
    fn check(&self, parts: &mut Parts) {
        let Stage { tiles, stands, floats, signs, .. } = self.stage;
        let own: String = tiles.keys().chain(stands.keys()).chain(floats.keys()).map(String::as_str).collect();
        const KNOWN: &str = "#/\\=H~)(%^[]:}{@!";
        let mut told = BTreeSet::new();
        for (cell, letter) in &self.cells {
            if !KNOWN.contains(*letter) && !own.contains(*letter) && told.insert(*letter) {
                let fix = format!("write one of {KNOWN}{own}, or name its prefab in `stands` or `floats`");
                self.wrong(parts, *cell, format!("nobody knows the letter `{letter}`"), fix);
            }
        }
        match self.all("@")[..] {
            [_] => {}
            [] => parts.mistake("plan", "nobody plays here", "write one `@` where the hero begins"),
            [_, second, ..] => self.wrong(parts, second, "there is a second `@`", "keep one of them"),
        }
        for cell in self.all("/\\") {
            if self.at([cell[0], cell[1] - 1]) != '#' {
                self.wrong(parts, cell, "a slope has no ground below it", "write a `#` there");
            }
        }
        let stars =
            |(letter, prefab): (&String, &String)| if prefab.ends_with("/star") { self.all(letter).len() } else { 0 };
        let stars: usize = stands.iter().chain(floats).map(stars).sum();
        if ![0, 3].contains(&stars) {
            parts.mistake("plan", format!("a level has three stars, and this one has {stars}"), "write a `*` for each");
        }
        let marks = self.all("!");
        for cell in &marks {
            let below = [cell[0], cell[1] - 1];
            if !self.is_solid(below) && self.at(below) != '=' {
                self.wrong(parts, *cell, "a sign stands on nothing", "write it on the ground");
            }
        }
        if marks.len() != signs.len() {
            let cause = format!("there are {} `!` and {} `signs`", marks.len(), signs.len());
            parts.mistake("signs", cause, "write one line for each `!`, from left to right");
        }
    }

    /// The camera, the hero, and two walls at the ends.
    fn around(&self, parts: &mut Parts) {
        let [wide, high] = self.size;
        let hero = self.all("@").first().copied().unwrap_or([1, 1]);
        let at = json!([f64::from(hero[0]) + 0.5, hero[1]]);
        let limits = json!({"position": [0, 0], "size": [wide, high]});
        let camera = json!({"at": at.clone(), "camera2": {"follow": "hero", "limits": limits}});
        parts.add("camera", camera, "");
        // It gets darker towards the bottom, so that the eye stays above.
        for (n, top) in [1.9, 1.1, 0.4].into_iter().enumerate() {
            let form = json!({"rect": {"size": [wide + 40, top + 3.]}});
            let shade = json!({"form": form, "fill": "#2a1b4a1c", "layer": 1, "lighting": "unlit"});
            let at = [f64::from(wide) / 2., (top - 3.) / 2.];
            parts.add(format!("shade-{}", n + 1), json!({"at": at, "shape2": shade}), "");
        }
        // Each layer has a second one below it, that goes on where its picture ends.
        let layers = self.stage.haze.iter().flat_map(|(layer, color)| {
            let names = [layer.clone(), format!("{layer}-below")];
            names.into_iter().filter(|name| name != "roof-below").map(move |name| (name, color))
        });
        let layers: BTreeMap<String, Value> =
            layers.map(|(name, color)| (name, json!({"sprite": {"flash": color}}))).collect();
        if !layers.is_empty() {
            parts.add("behind", json!({"parts": layers}), "haze");
        }
        parts.add("hero", json!({"prefab": self.stage.hero, "at": at}), self.spot(hero));
        for (name, x) in [("wall-left", -0.5), ("wall-right", f64::from(wide) + 0.5)] {
            let form = json!({"shape": {"box": {"size": [1, high + 40]}}, "friction": 0});
            parts.add(name, json!({"at": [x, f64::from(high) / 2.], "collider2": form}), "");
        }
    }

    fn ground(&self, parts: &mut Parts) {
        let [wide, high] = self.size;
        let mut sets = vec![format!("{SETS}{}.webp", self.stage.ground)];
        let mut legend = BTreeMap::new();
        for (letter, tile) in [('#', "ground"), ('/', "up"), ('\\', "down")].into_iter().chain(FEET) {
            legend.insert(letter.to_string(), tile.to_owned());
        }
        let mut named = |tile: &str| {
            let (set, tile) = tile.split_once(':').unwrap_or(("things", tile));
            let set = format!("{SETS}{set}.webp");
            let place = sets.iter().position(|own| *own == set).unwrap_or_else(|| {
                sets.push(set);
                sets.len() - 1
            });
            if place == 0 { tile.to_owned() } else { format!("{place}:{tile}") }
        };
        for (letter, tile) in &self.stage.tiles {
            legend.insert(letter.clone(), named(tile));
        }
        // Letters of the plan that are drawn as more than one tile get one of their own.
        let own = ["water-top", "water", "lava-top", "lava", "ladder", "ladder-top", "spikes"];
        let own: BTreeMap<&str, char> = own.into_iter().zip('\u{2460}'..).collect();
        for (tile, letter) in &own {
            legend.insert(letter.to_string(), named(&format!("things:{tile}")));
        }
        let plants: BTreeMap<&str, char> = self.stage.plants.iter().map(String::as_str).zip('\u{2550}'..).collect();
        for (tile, letter) in &plants {
            legend.insert(letter.to_string(), named(tile));
        }
        legend.insert("*".into(), ".".into());

        // Two cells more to each side but the upper one, so that nobody sees where the ground ends.
        let draw = |choose: &dyn Fn(Cell) -> char| -> Vec<String> {
            let row = |y| (-2..wide + 2).map(|x: i32| choose([x.clamp(0, wide - 1), y])).collect();
            (-2..high).rev().map(|y: i32| row(y.max(0))).collect()
        };
        let wet = |cell: Cell| self.water.contains_key(&cell);
        let above = |[x, y]: Cell| [x, y + 1];
        let first = |cell: Cell| match self.at(cell) {
            '#' if self.at(above(cell)) == '/' => FEET[0].0,
            '#' if self.at(above(cell)) == '\\' => FEET[1].0,
            'H' => own["ladder"],
            '^' => own["spikes"],
            _ if wet(cell) && (wet(above(cell)) || self.is_solid(above(cell))) => own["water"],
            _ if wet(cell) => own["water-top"],
            '%' if self.at(above(cell)) == '%' || self.is_solid(above(cell)) => own["lava"],
            '%' => own["lava-top"],
            letter if self.is_solid(cell) || self.stage.tiles.contains_key(&letter.to_string()) => letter,
            _ if self.at([cell[0], cell[1] - 1]) == 'H' => own["ladder-top"],
            _ => '.',
        };
        let grows = |cell: Cell| {
            let below = [cell[0], cell[1] - 1];
            let free = self.at(cell) == '.' && self.at(below) == '#' && self.stage.wild > 0.;
            let mut dice = Random::new((cell[0] as u64) << 20 | cell[1] as u64);
            if !free || plants.is_empty() || !dice.chance(self.stage.wild) {
                return '.';
            }
            let which = dice.whole(0, self.stage.plants.len() as i64 - 1) as usize;
            plants[self.stage.plants[which].as_str()]
        };
        // The water once more, thin and before whoever swims in it, and all of it behind spikes.
        let water = |cell: Cell| match (wet(cell), wet(above(cell)) || self.is_solid(above(cell))) {
            (true, true) => own["water"],
            (true, false) => own["water-top"],
            _ => '.',
        };
        let layer = |rows: Vec<String>| json!({"at": [-2, -2], "rows": rows, "legend": legend});
        let layers = json!([
            {"cells": layer(draw(&grows)), "layer": -1},
            {"cells": layer(draw(&first))},
            {"cells": layer(draw(&water)), "layer": 6, "tint": "#ffffff3c"},
            {"cells": layer(draw(&|cell| if "H^".contains(self.at(cell)) { water(cell) } else { '.' })), "layer": -1},
        ]);
        let tilemap = json!({"sets": sets, "layers": layers});
        // So steps sound like it.
        let surface = if self.stage.ground == "purple" { "dirt" } else { &self.stage.ground };
        let ground = json!({"at": [0, 0], "solid": {}, "tilemap": tilemap, "surface": surface});
        parts.add("ground", ground, "ground");

        // They stop only what comes from above, so they are a map of their own.
        if !self.all("=").is_empty() {
            let cells =
                json!({"at": [-2, -2], "rows": draw(&|cell| self.at(cell)), "legend": {"=": "ledge", "*": "."}});
            let tilemap = json!({"sets": [format!("{SETS}{}.webp", self.stage.ground)], "layers": [{"cells": cells}]});
            let ledges = json!({"at": [0, 0], "solid": {}, "collider2": {"one_way": true}, "tilemap": tilemap});
            parts.add("ledges", ledges, "ground");
        }
    }

    /// Cells of these letters that lie beside each other, as rectangles: the lower left cell, and how wide and high.
    fn runs(&self, cells: &BTreeMap<Cell, char>, letters: &str, upright: bool) -> Vec<(Cell, Cell)> {
        let next = |[x, y]: Cell| if upright { [x, y + 1] } else { [x + 1, y] };
        let before = |[x, y]: Cell| if upright { [x, y - 1] } else { [x - 1, y] };
        let is = |cell: Cell| cells.get(&cell).is_some_and(|letter| letters.contains(*letter));
        let run = |cell: Cell| {
            let long = std::iter::successors(Some(cell), |cell| Some(next(*cell))).take_while(|cell| is(*cell)).count();
            (cell, if upright { [1, long as i32] } else { [long as i32, 1] })
        };
        cells.keys().copied().filter(|cell| is(*cell) && !is(before(*cell))).map(run).collect()
    }

    /// Where one climbs, swims, burns or is blown away.
    fn areas(&self, parts: &mut Parts) {
        let middle = |([x, y], [wide, high]): (Cell, Cell)| {
            json!([f64::from(x) + f64::from(wide) / 2., f64::from(y) + f64::from(high) / 2.])
        };
        for (i, run) in self.runs(&self.cells, "H", true).into_iter().enumerate() {
            let ladder = json!({"at": middle(run), "ladder": {"size": run.1}});
            parts.add(format!("ladder-{}", i + 1), ladder, self.spot(run.0));
        }
        let mut pools = 0;
        for (letter, flow) in [("~", 0.), (")", 3.4), ("(", -3.4)] {
            for run in self.runs(&self.water, letter, false) {
                pools += 1;
                let pool =
                    json!({"at": middle(run), "pool": {"size": run.1, "flow": [flow, 0]}, "shunned": {"size": run.1}});
                parts.add(format!("pool-{pools}"), pool, self.spot(run.0));
            }
        }
        for (i, run) in self.runs(&self.cells, "^", false).into_iter().enumerate() {
            let size = json!([f64::from(run.1[0]) - 0.24, 0.45]);
            let spikes = json!({"at": middle(run), "spikes": {"size": size, "harm": 20}});
            parts.add(format!("spikes-{}", i + 1), spikes, self.spot(run.0));
        }
        let open: Vec<_> = self
            .runs(&self.cells, "%", false)
            .into_iter()
            .filter(|(cell, _)| self.at([cell[0], cell[1] + 1]) != '%')
            .collect();
        for (i, run) in open.into_iter().enumerate() {
            let spikes = json!({"size": run.1, "offset": [0, -0.3], "harm": 20, "push": 28});
            let glow = json!({"at": [0, 0.4], "light2": {"color": "#ff8a3c", "radius": 3.2 + f64::from(run.1[0]) * 0.5, "energy": 1.1, "shadows": false}});
            let lava =
                json!({"at": middle(run), "spikes": spikes, "shunned": {"size": run.1}, "parts": {"glow": glow}});
            parts.add(format!("lava-{}", i + 1), lava, self.spot(run.0));
        }
        // A draught is everything between its outermost letters, so that coins can hang in it.
        let mut winds = 0;
        for (letter, blow) in [(':', [0., 1.]), ('}', [1., 0.]), ('{', [-1., 0.])] {
            let mut left: BTreeSet<Cell> = self.all(&letter.to_string()).into_iter().collect();
            while let Some(first) = left.pop_first() {
                let (mut low, mut high, mut open) = (first, first, vec![first]);
                while let Some(cell) = open.pop() {
                    low = [low[0].min(cell[0]), low[1].min(cell[1])];
                    high = [high[0].max(cell[0]), high[1].max(cell[1])];
                    // Up to two cells can be something else.
                    let near = |other: &Cell| (other[0] - cell[0]).abs() <= 3 && (other[1] - cell[1]).abs() <= 3;
                    let more: Vec<Cell> = left.iter().copied().filter(near).collect();
                    left.retain(|cell| !more.contains(cell));
                    open.extend(more);
                }
                winds += 1;
                let size = [high[0] - low[0] + 1, high[1] - low[1] + 1];
                let prefab = if letter == ':' { "thing/draught" } else { "thing/gust" };
                // What shows it covers three cells each way.
                let effect = if letter == ':' { "draught" } else { "gust" };
                let many = size.map(|n| (n + 2) / 3);
                let mut lines = BTreeMap::new();
                for [x, y] in (0..many[0]).flat_map(|x| (0..many[1]).map(move |y| [x, y])) {
                    let place = |i: usize, n: i32| {
                        (f64::from(n) + 0.5) * f64::from(size[i]) / f64::from(many[i]) - f64::from(size[i]) / 2.
                    };
                    let emitter = json!({"effect": effect, "layer": 7, "seed": lines.len()});
                    let degrees = if blow[0] < 0. { 180 } else { 0 };
                    let at = json!({"position": [place(0, x), place(1, y)], "degrees": degrees});
                    lines.insert(format!("lines-{}", lines.len() + 1), json!({"transform2": at, "emitter": emitter}));
                }
                let haze =
                    json!({"form": {"rect": {"size": size, "corner": 0.6}}, "fill": self.stage.air, "layer": -2});
                let gust = json!({"size": size, "blow": blow});
                let wind =
                    json!({"prefab": prefab, "at": middle((low, size)), "gust": gust, "shape2": haze, "parts": lines});
                parts.add(format!("wind-{winds}"), wind, self.spot(first));
            }
        }
    }

    /// `[[[` goes to the nearest `]]]` that is as wide.
    fn lifts(&self, parts: &mut Parts) {
        let mut ends = self.runs(&self.cells, "]", false);
        for (i, (from, size)) in self.runs(&self.cells, "[", false).into_iter().enumerate() {
            let far = |to: &Cell| {
                let (x, y) = ((to[0] - from[0]).abs(), (to[1] - from[1]).abs());
                // Straight ways first.
                x + y + if x > 0 && y > 0 { 100 } else { 0 }
            };
            let fits = (0..ends.len()).filter(|i| ends[*i].1 == size).min_by_key(|i| far(&ends[*i].0));
            let Some(to) = fits.map(|i| ends.remove(i).0) else {
                let fix = "draw where it goes with as many `]`, beside it or above";
                self.wrong(parts, from, "this lift goes nowhere", fix);
                continue;
            };
            let by = [to[0] - from[0], to[1] - from[1]];
            let seconds = f64::from(by[0].pow(2) + by[1].pow(2)).sqrt() / self.stage.lifts.max(0.1);
            let wide = f64::from(size[0]);
            let at = json!([f64::from(from[0]) + wide / 2., f64::from(from[1]) + 0.72]);
            let planks: Vec<f64> = (0..size[0]).map(|x| f64::from(x) + 0.5 - wide / 2.).collect();
            let mut pictures = BTreeMap::new();
            for (n, x) in planks.iter().enumerate() {
                pictures.insert(format!("plank-{}", n + 1), json!({"prefab": "thing/plank", "at": [x, 0]}));
            }
            let form = json!({"shape": {"box": {"size": [wide, 0.5]}}, "friction": 0});
            let lift = json!({"by": by, "seconds": seconds.max(0.6)});
            let lift = json!({"at": at, "collider2": form, "lift": lift, "parts": pictures});
            parts.add(format!("lift-{}", i + 1), lift, self.spot(from));
        }
        for (to, _) in ends {
            self.wrong(parts, to, "no lift comes here", "draw where it begins with as many `[`");
        }
    }

    fn things(&self, parts: &mut Parts) {
        let Stage { stands, floats, signs, .. } = self.stage;
        let mut count: BTreeMap<&str, u32> = BTreeMap::new();
        let mut signs = signs.iter();
        for (cell, letter) in &self.cells {
            let letter = letter.to_string();
            let (prefab, up) = match (stands.get(&letter), floats.get(&letter)) {
                (Some(prefab), _) => (prefab.as_str(), 0.),
                (_, Some(prefab)) => (prefab.as_str(), 0.5),
                _ if letter == "!" => ("thing/sign", 0.),
                _ => continue,
            };
            let mut table = json!({"prefab": prefab, "at": [f64::from(cell[0]) + 0.5, f64::from(cell[1]) + up]});
            if letter == "!" {
                let (action, text) = signs.next().and_then(|line| line.split_once(' ')).unwrap_or_default();
                table["sign"] = json!({"action": action.trim_matches('-'), "text": text});
            }
            // `slime-2` is the second one from the left.
            let name = prefab.rsplit('/').next().unwrap_or(prefab);
            let number = count.entry(name).or_default();
            *number += 1;
            parts.add(format!("{name}-{number}"), table, self.spot(*cell));
        }
    }
}
