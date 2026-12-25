//! The rules of a battle, without any picture: whoever plays, thinks or shows does it with a copy of [`Battle`].
//! Nothing is left to chance. What happens is written into `told`, in its order.
use super::files::{Body, Field, Kind, Level};
use crate::kit::grid::{Cell, Reach};
use agentengine_game::prelude::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Side {
    Us,
    Them,
    #[default]
    Nobody,
}

/// What somebody can do to others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Strike {
    pub aim: Aim,
    /// From how many cells away to how many.
    pub far: [i32; 2],
    pub area: Area,
    pub harm: i32,
    /// Cells.
    pub push: i32,
    /// More harm from behind.
    pub behind: i32,
    /// The cells burn afterwards.
    pub fire: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Aim {
    #[default]
    Nothing,
    /// One of the four cells beside it, at most one step higher or lower.
    Beside,
    /// Straight ahead, the first who is in the way.
    Line,
    /// Any cell, over everything.
    Over,
    /// All around itself.
    Around,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Area {
    #[default]
    One,
    /// The one behind it too.
    Two,
    /// And one to each side.
    Wide,
    /// And the four around it.
    Cross,
    /// All eight around.
    Ring,
}

/// How a battle is won.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub enum Goal {
    /// Nobody of them is left, also none of those who still come.
    #[default]
    Defeat,
    /// This kind is beaten.
    Fell(String),
    /// Until the last round is over.
    Hold,
    /// The same, and this kind of thing still stands.
    Protect(String),
    /// So many of the heroes are on the marked cells.
    Reach(i32),
    /// This one is.
    Escort(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Ground {
    #[default]
    Grass,
    /// Burns at once when it burns beside it.
    Tall,
    Earth,
    Stone,
    Sand,
    Snow,
    /// Whoever is pushed slides on.
    Ice,
    /// Above water or nothing. It is gone after a fire.
    Planks,
    /// Has burnt, and cannot burn again.
    Ash,
    /// Nobody walks there, and whoever is pushed in is gone.
    Water,
    Lava,
    Nothing,
}

impl Ground {
    /// The letters of `ground` in a battle.
    pub fn of(letter: char) -> Option<Self> {
        Some(match letter {
            '.' => Self::Grass,
            '/' => Self::Tall,
            ',' => Self::Earth,
            ':' => Self::Stone,
            's' => Self::Sand,
            '*' => Self::Snow,
            '=' => Self::Ice,
            '_' => Self::Planks,
            ';' => Self::Ash,
            '~' => Self::Water,
            '^' => Self::Lava,
            ' ' | '-' => Self::Nothing,
            _ => return None,
        })
    }
    pub fn is_deadly(self) -> bool {
        matches!(self, Self::Water | Self::Lava | Self::Nothing)
    }
    /// For how many rounds it burns.
    fn fuel(self) -> i32 {
        match self {
            Self::Water | Self::Ice | Self::Lava | Self::Nothing => 0,
            Self::Grass | Self::Tall | Self::Planks => 2,
            _ => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(default)]
pub struct Spot {
    pub ground: Ground,
    pub height: i32,
    /// Rounds for which it still burns.
    pub fire: i32,
    /// One of the marked cells of a goal.
    pub exit: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Piece {
    pub kind: String,
    pub side: Side,
    pub body: Body,
    pub strike: Strike,
    pub cell: Cell,
    /// Where it looks: one cell further.
    pub looks: Cell,
    /// What is left. Whoever has none is gone, but stays in the list.
    pub health: i32,
    pub walked: bool,
    pub struck: bool,
    /// Where it will strike, seen from its cell. It goes along when somebody pushes it.
    pub plan: Option<Cell>,
}

impl Piece {
    pub fn new(name: &str, kind: &Kind, cell: Cell, level: &Level) -> Self {
        let mut body = kind.body;
        if body.health > 0 {
            body.health += match kind.side {
                Side::Us => level.ours,
                Side::Them if !body.bursts => level.theirs,
                Side::Them => 0,
                Side::Nobody if name == LANTERN => level.lanterns,
                Side::Nobody => 0,
            };
        }
        let looks = if kind.side == Side::Us { [0, 1] } else { [0, -1] };
        let health = if body.health > 0 { body.health } else { 99 };
        Self { kind: name.into(), side: kind.side, body, strike: kind.strike, cell, looks, health, ..Self::default() }
    }
    pub fn is_here(&self) -> bool {
        self.health > 0
    }
    /// Something without health, such as a rock.
    pub fn is_solid(&self) -> bool {
        self.body.health == 0
    }
}

/// The light that the dead want to put out.
pub const LANTERN: &str = "lantern";

/// Why something was hurt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Why {
    #[default]
    Blow,
    Fire,
    /// Pushed against something, or down a step.
    Bump,
    Burst,
}

/// What has happened. Numbers are places in `pieces`.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Event {
    Walked {
        who: usize,
        path: Vec<Cell>,
    },
    Struck {
        who: usize,
        to: Cell,
        cells: Vec<Cell>,
    },
    /// With what is left. 0 is the end of it.
    Hurt {
        who: usize,
        harm: i32,
        left: i32,
        why: Why,
        by: Option<usize>,
    },
    /// Shield or armour has kept off all of it.
    Stopped {
        who: usize,
        by: usize,
    },
    Pushed {
        who: usize,
        to: Cell,
    },
    /// Against something in this cell.
    Bumped {
        who: usize,
        at: Cell,
    },
    /// Into water or nothing: gone.
    Fell {
        who: usize,
        to: Cell,
    },
    Burst {
        who: usize,
        cells: Vec<Cell>,
    },
    Burns {
        cell: Cell,
    },
    /// The fire is out, and this is left.
    Burnt {
        cell: Cell,
        ground: Ground,
    },
    Rose {
        who: usize,
        piece: Piece,
    },
    /// It was beaten, and gets up again with so much.
    Again {
        who: usize,
        left: i32,
    },
    /// It will strike there, seen from its cell, and looks there.
    Plans {
        who: usize,
        plan: Option<Cell>,
        looks: Cell,
    },
    Round {
        number: i32,
    },
    Over {
        won: bool,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Battle {
    pub wide: i32,
    /// Row by row, the lowest first, which is the nearest one.
    pub spots: Vec<Spot>,
    pub pieces: Vec<Piece>,
    pub goal: Goal,
    /// From 1 to `rounds`.
    pub round: i32,
    pub rounds: i32,
    /// Who still comes, and in which round.
    pub later: Vec<(i32, Piece)>,
    pub won: Option<bool>,
    pub told: Vec<Event>,
}

pub const AROUND: [Cell; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];

pub fn add(a: Cell, b: Cell) -> Cell {
    [a[0] + b[0], a[1] + b[1]]
}
pub fn way(from: Cell, to: Cell) -> Cell {
    [to[0] - from[0], to[1] - from[1]]
}
fn far(way: Cell) -> i32 {
    way[0].abs() + way[1].abs()
}
/// The nearest of the four directions.
pub fn straight([x, y]: Cell) -> Cell {
    if x.abs() >= y.abs() { [x.signum(), 0] } else { [0, y.signum()] }
}

impl Battle {
    /// The board of a file. `team` are the heroes, with what they have been given.
    pub fn new(field: &Field, team: &[(String, Kind)], kinds: &BTreeMap<String, Kind>, level: &Level) -> Result<Self> {
        let maps = [("ground", &field.ground), ("heights", &field.heights), ("things", &field.things)];
        let rows = maps.map(|(_, map)| map.lines().filter(|line| !line.is_empty()).collect::<Vec<_>>());
        let (deep, wide) = (rows[0].len(), rows[0].first().map_or(0, |row| row.chars().count()));
        for ((name, _), rows) in maps.iter().zip(&rows) {
            if let Some(row) =
                rows.iter().position(|row| row.chars().count() != wide).or((rows.len() != deep).then_some(0))
            {
                let cause = format!(
                    "`{name}` is not as large as `ground`, which has {deep} rows of {wide} letters: row {}",
                    row + 1
                );
                return Err(Fault::new(cause).fix("write the three maps with the same size. A `-` is nothing"));
            }
        }
        let mut own =
            Self { wide: wide as i32, goal: field.goal.clone(), rounds: field.rounds, round: 1, ..Self::default() };
        let mut gates = BTreeMap::new();
        for y in (0..deep).rev() {
            let row = [0, 1, 2].map(|map| rows[map][y].chars().collect::<Vec<_>>());
            for x in 0..wide {
                let [ground, height, thing] = [row[0][x], row[1][x], row[2][x]];
                let cell = [x as i32, (deep - 1 - y) as i32];
                let place = format!("row {}, column {}", y + 1, x + 1);
                let known = Ground::of(ground).ok_or_else(|| {
                    Fault::new(format!("`{ground}` in {place} of `ground` is nothing that is known"))
                        .fix("one of . grass, / tall grass, , earth, : stone, s sand, * snow, = ice, _ planks, ; ash, ~ water, ^ lava, - nothing")
                })?;
                let height = height.to_digit(10).unwrap_or(0) as i32;
                own.spots.push(Spot { ground: known, height, fire: 0, exit: thing == 'x' });
                let name = match thing {
                    '.' | ' ' | 'x' | '-' => continue,
                    '1'..='6' => {
                        if let Some((name, kind)) = team.get(thing as usize - '1' as usize) {
                            own.pieces.push(Piece::new(name, kind, cell, level));
                        }
                        continue;
                    }
                    'A'..='H' => {
                        gates.insert(thing.to_string(), cell);
                        continue;
                    }
                    letter => letter.to_string(),
                };
                let Some((name, kind)) = kinds.iter().find(|(_, kind)| kind.letter == name) else {
                    let all: Vec<String> = kinds
                        .iter()
                        .filter(|(_, kind)| !kind.letter.is_empty())
                        .map(|(name, kind)| format!("{} {name}", kind.letter))
                        .collect();
                    return Err(Fault::new(format!("no kind has the letter `{thing}` in {place} of `things`")).fix(
                        format!(
                            "one of {}. Heroes begin at 1 to 6, more of them come at A to H, x is a marked cell",
                            all.join(", ")
                        ),
                    ));
                };
                own.pieces.push(Piece::new(name, kind, cell, level));
            }
        }
        // Ours first, in the order of the team, and theirs in the order in which they strike.
        let rank = |piece: &Piece| match piece.side {
            Side::Us => team.iter().position(|(name, _)| *name == piece.kind).unwrap_or(team.len()),
            Side::Them => 100,
            Side::Nobody => 200,
        };
        own.pieces.sort_by_key(rank);
        for next in &field.arrive {
            let cell = *gates.get(&next.at).ok_or_else(|| {
                Fault::new(format!("`{}` of `arrive` is not in the map of the `things`", next.at))
                    .fix("a letter from A to H")
            })?;
            let kind = kinds.get(&next.who).ok_or_else(|| {
                let closest = agentengine_game::reflect::closest(&next.who, kinds.keys().map(String::as_str));
                Fault::new(format!("there is no kind `{}`", next.who)).fix(closest)
            })?;
            own.later.push((next.round, Piece::new(&next.who, kind, cell, level)));
        }
        Ok(own)
    }

    // --- Questions

    pub fn deep(&self) -> i32 {
        self.spots.len() as i32 / self.wide.max(1)
    }
    fn index(&self, [x, y]: Cell) -> Option<usize> {
        let inside = x >= 0 && y >= 0 && x < self.wide && y < self.deep();
        inside.then(|| (y * self.wide + x) as usize)
    }
    /// Outside of the board there is nothing.
    pub fn spot(&self, cell: Cell) -> Spot {
        self.index(cell).map_or(Spot { ground: Ground::Nothing, ..Spot::default() }, |at| self.spots[at])
    }
    pub fn cells(&self) -> impl Iterator<Item = Cell> + use<> {
        let wide = self.wide;
        (0..self.spots.len() as i32).map(move |at| [at % wide, at / wide])
    }
    /// Who is there.
    pub fn at(&self, cell: Cell) -> Option<usize> {
        self.pieces.iter().position(|piece| piece.is_here() && piece.cell == cell)
    }
    pub fn side(&self, side: Side) -> impl Iterator<Item = (usize, &Piece)> {
        self.pieces.iter().enumerate().filter(move |(_, piece)| piece.side == side && piece.is_here())
    }
    pub fn lanterns(&self) -> usize {
        self.pieces.iter().filter(|piece| piece.kind == LANTERN && piece.is_here()).count()
    }
    /// Those who come up at the end of this round.
    pub fn next(&self) -> impl Iterator<Item = &Piece> {
        self.later.iter().filter(|(round, _)| *round == self.round + 1).map(|(_, piece)| piece)
    }

    /// The ways on which somebody can go, also through friends.
    fn reach(&self, who: usize) -> Reach {
        self.reach_with(who, self.pieces[who].body.steps, false)
    }
    /// With so many steps, and through everybody.
    fn reach_with(&self, who: usize, steps: i32, all: bool) -> Reach {
        let one = &self.pieces[who];
        let passes = |other: usize| all || one.body.slips || self.pieces[other].side == one.side;
        Reach::over(one.cell, steps as u32, false, |from, to| {
            let (here, there) = (self.spot(from), self.spot(to));
            let free = !there.ground.is_deadly() && (there.height - here.height).abs() <= 1;
            (free && self.at(to).is_none_or(passes)).then_some(1)
        })
    }
    /// The cells to which it can walk.
    pub fn walks(&self, who: usize) -> Vec<Cell> {
        self.reach(who).cells().map(|(cell, _)| cell).filter(|cell| self.at(*cell).is_none()).collect()
    }
    /// The way there, if it can stand there.
    pub fn path(&self, who: usize, to: Cell) -> Option<Vec<Cell>> {
        self.reach(who).path(to).filter(|path| !path.is_empty() && self.at(to).is_none())
    }

    /// How far that is for somebody who had all the time, also through everybody. `None`: no way leads there.
    pub fn steps_to(&self, who: usize, to: Cell, all: bool) -> Option<usize> {
        self.reach_with(who, 99, all).path(to).map(|path| path.len())
    }

    /// The cells that it can aim at from where it stands.
    pub fn targets(&self, who: usize) -> Vec<Cell> {
        let one = &self.pieces[who];
        let [near, wide] = one.strike.far;
        match one.strike.aim {
            Aim::Nothing => Vec::new(),
            Aim::Around => vec![one.cell],
            Aim::Beside => {
                let level = |cell: &Cell| (self.spot(*cell).height - self.spot(one.cell).height).abs() <= 1;
                AROUND
                    .map(|way| add(one.cell, way))
                    .into_iter()
                    .filter(|cell| self.index(*cell).is_some())
                    .filter(level)
                    .collect()
            }
            Aim::Line => AROUND.iter().filter_map(|way| self.first(one.cell, *way, wide)).collect(),
            Aim::Over => self.cells().filter(|cell| (near..=wide).contains(&far(way(one.cell, *cell)))).collect(),
        }
    }
    /// The first who is in the way of a shot, or the last cell that it reaches.
    fn first(&self, from: Cell, way: Cell, far: i32) -> Option<Cell> {
        let (height, mut last) = (self.spot(from).height, None);
        let mut cell = add(from, way);
        for _ in 0..far {
            if self.index(cell).is_none() || self.spot(cell).height > height {
                break;
            }
            last = Some(cell);
            if self.at(cell).is_some() {
                break;
            }
            cell = add(cell, way);
        }
        last
    }
    /// The cells that a strike hits, each with the direction in which it pushes.
    pub fn hits(&self, who: usize, to: Cell) -> Vec<(Cell, Cell)> {
        let one = &self.pieces[who];
        let ahead = straight(way(one.cell, to));
        let middle = match one.strike.aim {
            Aim::Line => self.first(one.cell, ahead, one.strike.far[1]),
            _ => Some(to),
        };
        let Some(middle) = middle else { return Vec::new() };
        let around = |way: Cell| (add(middle, way), way);
        let across = [ahead[1], ahead[0]];
        let mut hits = match one.strike.area {
            Area::One => vec![(middle, ahead)],
            Area::Two => vec![(middle, ahead), (add(middle, ahead), ahead)],
            Area::Wide => vec![(middle, ahead), (add(middle, across), ahead), (way(across, middle), ahead)],
            Area::Cross => std::iter::once((middle, [0, 0])).chain(AROUND.map(around)).collect(),
            Area::Ring => AROUND.into_iter().chain([[1, 1], [-1, 1], [-1, -1], [1, -1]]).map(around).collect(),
        };
        // Whoever strikes around itself is not hit.
        hits.retain(|(cell, _)| self.index(*cell).is_some() && *cell != one.cell);
        hits
    }
    /// What a blow takes from somebody, before it is dealt.
    pub fn harm(&self, who: usize, whom: usize, push: Cell) -> i32 {
        (self.pieces[who].strike.harm + self.reasons(who, whom, push).map(|(more, _)| more).iter().sum::<i32>()).max(0)
    }
    /// Why it takes more or less than the blow by itself, for the player: how much, and where that comes from.
    pub fn reasons(&self, who: usize, whom: usize, push: Cell) -> [(i32, &'static str); 4] {
        let (one, other) = (&self.pieces[who], &self.pieces[whom]);
        // Seen from whom is hit: along with its look is from behind.
        let from = if push == [0, 0] { straight(way(one.cell, other.cell)) } else { push };
        let shield = other.body.shield && from == [-other.looks[0], -other.looks[1]];
        let behind = other.side != Side::Nobody && from == other.looks;
        let above =
            !one.body.bursts && one.strike.harm > 0 && self.spot(one.cell).height > self.spot(other.cell).height;
        [
            (i32::from(above), "from above"),
            (if behind { one.strike.behind } else { 0 }, "from behind"),
            (-other.body.armour, "armour"),
            (if shield { -99 } else { 0 }, "shield"),
        ]
    }

    // --- What somebody does

    pub fn walk(&mut self, who: usize, to: Cell) -> bool {
        if self.pieces[who].walked {
            return false;
        }
        let Some(path) = self.path(who, to) else { return false };
        let before = if path.len() > 1 { path[path.len() - 2] } else { self.pieces[who].cell };
        let one = &mut self.pieces[who];
        (one.cell, one.looks, one.walked) = (to, way(before, to), true);
        self.told.push(Event::Walked { who, path });
        self.judge();
        true
    }

    pub fn strike(&mut self, who: usize, to: Cell) {
        let hits = self.hits(who, to);
        let one = &mut self.pieces[who];
        if to != one.cell {
            one.looks = straight(way(one.cell, to));
        }
        (one.walked, one.struck, one.plan) = (true, true, None);
        if one.body.bursts {
            // The strike comes with its end.
            let left = one.health;
            self.hurt(who, left, Why::Burst, None);
            return self.judge();
        }
        self.told.push(Event::Struck { who, to, cells: hits.iter().map(|(cell, _)| *cell).collect() });
        self.land(who, &hits, Why::Blow);
        self.judge();
    }

    fn land(&mut self, who: usize, hits: &[(Cell, Cell)], why: Why) {
        let strike = self.pieces[who].strike;
        let whom: Vec<(usize, Cell)> = hits.iter().filter_map(|(cell, way)| Some((self.at(*cell)?, *way))).collect();
        for (cell, _) in hits.iter().filter(|_| strike.fire) {
            self.light(*cell);
        }
        for (other, way) in &whom {
            let harm = self.harm(who, *other, *way);
            if harm > 0 {
                self.hurt(*other, harm, why, Some(who));
            } else if strike.harm > 0 && !self.pieces[*other].is_solid() {
                self.told.push(Event::Stopped { who: *other, by: who });
            }
        }
        for (other, way) in whom {
            self.push(other, way, strike.push);
        }
    }

    fn hurt(&mut self, who: usize, harm: i32, why: Why, by: Option<usize>) {
        let one = &mut self.pieces[who];
        if !one.is_here() || one.is_solid() {
            return;
        }
        one.health = (one.health - harm).max(0);
        self.told.push(Event::Hurt { who, harm, left: one.health, why, by });
        if one.health == 0 && one.body.again > 0 {
            (one.body.again, one.health, one.plan) = (one.body.again - 1, (one.body.health + 1) / 2, None);
            self.told.push(Event::Again { who, left: one.health });
        } else if one.health == 0 && one.body.bursts {
            let cell = one.cell;
            let hits = self.hits(who, cell);
            self.told.push(Event::Burst { who, cells: hits.iter().map(|(cell, _)| *cell).collect() });
            self.land(who, &hits, Why::Burst);
        }
    }

    fn push(&mut self, who: usize, way: Cell, mut cells: i32) {
        while cells > 0
            && way != [0, 0]
            && self.pieces[who].is_here()
            && !self.pieces[who].body.heavy
            && !self.pieces[who].is_solid()
        {
            let from = self.pieces[who].cell;
            let to = add(from, way);
            let (here, there) = (self.spot(from), self.spot(to));
            if there.ground.is_deadly() {
                self.pieces[who].health = 0;
                self.told.push(Event::Fell { who, to });
                return;
            }
            let other = self.at(to);
            if other.is_some() || there.height > here.height {
                self.told.push(Event::Bumped { who, at: to });
                self.hurt(who, 1, Why::Bump, None);
                other.into_iter().for_each(|other| self.hurt(other, 1, Why::Bump, None));
                return;
            }
            self.pieces[who].cell = to;
            self.told.push(Event::Pushed { who, to });
            if there.height < here.height {
                self.hurt(who, here.height - there.height, Why::Bump, None);
            }
            if there.ground != Ground::Ice {
                cells -= 1;
            }
        }
    }

    fn light(&mut self, cell: Cell) {
        if let Some(at) = self.index(cell).filter(|at| self.spots[*at].fire == 0 && self.spots[*at].ground.fuel() > 0) {
            self.spots[at].fire = self.spots[at].ground.fuel();
            self.told.push(Event::Burns { cell });
        }
    }

    /// Whoever stands in a fire is hurt, it goes over to what burns well, and after a while it is out.
    fn burn(&mut self) {
        let burning: Vec<Cell> = self.cells().filter(|cell| self.spot(*cell).fire > 0).collect();
        for cell in &burning {
            if let Some(who) = self.at(*cell) {
                self.hurt(who, 1, Why::Fire, None);
            }
        }
        for cell in &burning {
            for next in AROUND.map(|way| add(*cell, way)) {
                let burns = self.at(next).is_some_and(|who| self.pieces[who].body.burns);
                if burns || self.spot(next).ground == Ground::Tall {
                    self.light(next);
                }
            }
            let Some(at) = self.index(*cell) else { continue };
            self.spots[at].fire -= 1;
            if self.spots[at].fire == 0 {
                let ground = match self.spots[at].ground {
                    Ground::Planks => Ground::Nothing,
                    Ground::Grass | Ground::Tall => Ground::Ash,
                    other => other,
                };
                self.spots[at].ground = ground;
                self.told.push(Event::Burnt { cell: *cell, ground });
                if let Some(who) = self.at(*cell).filter(|_| ground.is_deadly()) {
                    self.pieces[who].health = 0;
                    self.told.push(Event::Fell { who, to: *cell });
                }
            }
        }
    }

    /// Ours are done: the fire burns, theirs strike as they have said, and new ones come. Then they have to
    /// [`think`](super::mind::think) about their next strikes.
    pub fn end_round(&mut self) {
        self.burn();
        self.judge();
        for who in 0..self.pieces.len() {
            let Some(plan) = self.pieces[who].plan.take().filter(|_| self.pieces[who].is_here() && self.won.is_none())
            else {
                continue;
            };
            let to = add(self.pieces[who].cell, plan);
            self.strike(who, to);
        }
        if self.won.is_none() && self.round == self.rounds {
            let holds = matches!(self.goal, Goal::Hold | Goal::Protect(_));
            self.end(holds);
        }
        if self.won.is_some() {
            return;
        }
        self.round += 1;
        self.told.push(Event::Round { number: self.round });
        let (now, later) = std::mem::take(&mut self.later).into_iter().partition(|(round, _)| *round <= self.round);
        self.later = later;
        for (_, piece) in now {
            // Whoever stands on the place keeps them below for good, and is hurt for it.
            if let Some(other) = self.at(piece.cell) {
                self.hurt(other, 1, Why::Bump, None);
                continue;
            }
            self.told.push(Event::Rose { who: self.pieces.len(), piece: piece.clone() });
            self.pieces.push(piece);
        }
        for one in &mut self.pieces {
            (one.walked, one.struck) = (false, false);
        }
        self.judge();
    }

    pub fn is_gone(&self, kind: &str) -> bool {
        !self.pieces.iter().any(|piece| piece.kind == kind && piece.is_here())
    }
    /// Whether it is over. On a board without rounds nobody fights.
    fn judge(&mut self) {
        if self.rounds == 0 {
            return;
        }
        let on_exit = |piece: &&Piece| piece.is_here() && self.spot(piece.cell).exit;
        let nobody = |side| self.side(side).next().is_none();
        let won = match &self.goal {
            Goal::Defeat => nobody(Side::Them) && self.later.is_empty(),
            Goal::Fell(kind) => self.is_gone(kind),
            Goal::Hold | Goal::Protect(_) => false,
            Goal::Reach(count) => {
                self.pieces.iter().filter(|piece| piece.side == Side::Us).filter(on_exit).count() as i32 >= *count
            }
            Goal::Escort(kind) => self.pieces.iter().filter(|piece| piece.kind == *kind).any(|piece| on_exit(&piece)),
        };
        let lost = match &self.goal {
            Goal::Protect(kind) | Goal::Escort(kind) => self.is_gone(kind),
            Goal::Reach(count) => (self.side(Side::Us).count() as i32) < *count,
            _ => false,
        };
        // Without any light there is nothing left to stand for.
        let dark = self.lanterns() == 0 && self.pieces.iter().any(|piece| piece.kind == LANTERN);
        if won || lost || dark || nobody(Side::Us) {
            self.end(won && !lost && !dark);
        }
    }
    fn end(&mut self, won: bool) {
        if self.won.is_none() {
            self.won = Some(won);
            self.told.push(Event::Over { won });
        }
    }
}
