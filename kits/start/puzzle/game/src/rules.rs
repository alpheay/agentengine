//! The rules, and nothing else: no world, no picture, no clock. The game and the solver call the same [`Now::go`], so
//! what the solver proves is true in the game.
use agentengine_game::prelude::*;

/// A cell, counted from the upper left through the rows of the map. Small, because the solver keeps many of them.
pub type At = u8;
/// More than this the solver cannot tell apart, see [`Now::key`].
const THINGS: usize = 8;
const RUGS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Way {
    Up,
    Right,
    Down,
    Left,
}

impl Way {
    pub const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Down, Self::Left];

    /// To the right and away from the viewer, as `move/grid` counts.
    pub fn cell(self) -> [i32; 2] {
        match self {
            Self::Up => [0, 1],
            Self::Right => [1, 0],
            Self::Down => [0, -1],
            Self::Left => [-1, 0],
        }
    }
    pub fn of(cell: [i32; 2]) -> Self {
        Self::ALL.into_iter().find(|way| way.cell() == cell).unwrap_or(Self::Up)
    }

    /// The second robot does everything as in a mirror: left is right.
    pub fn mirrored(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            other => other,
        }
    }
}

/// What a cell is as long as the level is played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct Ground {
    /// Nothing can ever be here: a wall, furniture that is too heavy, the dog.
    pub solid: bool,
    pub ice: bool,
    /// Beside the dog. A thing that comes here wakes it up.
    pub quiet: bool,
    /// Here a robot fills its battery.
    pub socket: bool,
    /// The kind of thing that belongs here.
    pub mark: Option<char>,
    /// Both are known by the letter of the button.
    pub button: Option<char>,
    pub door: Option<char>,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Plan {
    /// Cells from one row to the next.
    pub wide: At,
    pub cells: Vec<Ground>,
    /// Where these are, so that the solver has not to look for them again and again.
    pub marks: Vec<At>,
    pub buttons: Vec<At>,
    pub doors: Vec<At>,
    /// For each thing its letter. They are sorted.
    pub kinds: Vec<char>,
    /// Steps of a full battery. 0 is without end.
    pub full: u8,
}

/// Where everything is now. This is all that a turn changes, so to undo is to put an older one back.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub struct Now {
    /// First the one of the player, then its mirror image if there is one.
    pub robots: Vec<At>,
    /// In the order of `Plan::kinds`.
    pub things: Vec<At>,
    pub rugs: Vec<At>,
    pub power: u8,
    pub awake: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Who {
    Robot(usize),
    Thing(usize),
    Rug(usize),
}

/// One cell further in a turn, for whoever shows it. What happens at the same time has the same `beat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub struct Moved {
    pub who: Who,
    pub to: At,
    pub beat: u8,
}

impl Plan {
    /// Cells from left to right, and from the back to the front.
    pub fn size(&self) -> (usize, usize) {
        (self.wide.into(), self.cells.len() / usize::from(self.wide))
    }
    /// Not one of the walls around the room.
    pub fn is_inside(&self, x: usize, y: usize) -> bool {
        let (wide, high) = self.size();
        x > 0 && y > 0 && x + 1 < wide && y + 1 < high
    }
    /// Read the maps of a level. What lies below something stands in the second one at the same place. A fault has the
    /// name of the map and the row.
    pub fn read(rows: &str, below: &str, full: u8) -> Result<(Self, Now), Fault> {
        let map = |text: &str| -> Vec<Vec<char>> { text.lines().map(|row| row.trim_end().chars().collect()).collect() };
        let (rows, below) = (map(rows), map(below));
        let wrong = |map: &str, y: usize, cause: String| Err(Fault::new(cause).at(map, y as u32 + 1));
        let (wide, high) = (rows.first().map_or(0, Vec::len), rows.len());
        if wide < 3 || high < 3 || wide * high > At::MAX.into() {
            return wrong("rows", 0, format!("a map has at least 3 x 3 cells and not more than {}", At::MAX));
        }
        let cells = vec![Ground::default(); wide * high];
        let mut plan = Self { wide: wide as At, cells, full, ..Self::default() };
        let (mut now, mut things, mut mirror) = (Now { power: full, ..Now::default() }, Vec::new(), None);
        for (y, row) in rows.iter().enumerate() {
            let is_edge = |x: usize| !plan.is_inside(x, y);
            if row.len() != wide || (0..wide).any(|x| is_edge(x) && row[x] != '#') {
                return wrong("rows", y, "a room is a rectangle with `#` all around, and this row does not fit".into());
            }
        }
        let cells = |name: &'static str, map: Vec<Vec<char>>| {
            let row = move |(y, row): (usize, Vec<char>)| {
                row.into_iter().enumerate().map(move |(x, letter)| (name, x, y, letter))
            };
            map.into_iter().enumerate().flat_map(row)
        };
        for (map, x, y, letter) in cells("rows", rows).chain(cells("below", below)) {
            if x >= wide || y >= high {
                return wrong(map, y, format!("`{letter}` lies outside of `rows`"));
            }
            let at = (y * wide + x) as At;
            let cell = &mut plan.cells[y * wide + x];
            cell.solid |= matches!(letter, '#' | '0'..='9' | 'z');
            match letter {
                '#' | '.' | ' ' | '0'..='9' => {}
                '@' => now.robots.insert(0, at),
                '&' => mirror = Some(at),
                '~' => cell.ice = true,
                '=' => now.rugs.push(at),
                '+' => cell.socket = true,
                '(' | '[' | '{' => cell.button = Some(letter),
                ')' => cell.door = Some('('),
                ']' => cell.door = Some('['),
                '}' => cell.door = Some('{'),
                'z' => cell.quiet = true,
                'a'..='y' => things.push((letter, at)),
                'A'..='Y' => cell.mark = Some(letter.to_ascii_lowercase()),
                _ => {
                    let fault = wrong(map, y, format!("nobody knows `{letter}`"));
                    return fault.map_err(|fault| fault.fix("`agentengine describe levels` lists all letters"));
                }
            }
        }
        if now.robots.len() != 1 {
            return wrong("rows", 0, format!("the map has {} robots `@` and needs one", now.robots.len()));
        }
        now.robots.extend(mirror);
        for dog in (0..plan.cells.len()).filter(|at| plan.cells[*at].quiet).collect::<Vec<_>>() {
            for around in [dog - wide, dog, dog + wide] {
                (around - 1..=around + 1).for_each(|at| plan.cells[at].quiet = true);
            }
        }
        things.sort_unstable();
        (plan.kinds, now.things) = things.into_iter().unzip();
        if now.things.len() > THINGS || now.rugs.len() > RUGS {
            return wrong("rows", 0, format!("there can be {THINGS} things and {RUGS} rugs, and not more"));
        }
        for kind in 'a'..='y' {
            let marks = plan.cells.iter().filter(|cell| cell.mark == Some(kind)).count();
            let things = plan.kinds.iter().filter(|one| **one == kind).count();
            if marks > things {
                let place = kind.to_ascii_uppercase();
                return wrong(
                    "rows",
                    0,
                    format!("there are {marks} places `{place}` and only {things} things `{kind}`"),
                );
            }
        }
        let all =
            |is_one: fn(&Ground) -> bool| (0..plan.cells.len() as At).filter(|at| is_one(plan.ground(*at))).collect();
        (plan.marks, plan.buttons, plan.doors) =
            (all(|cell| cell.mark.is_some()), all(|cell| cell.button.is_some()), all(|cell| cell.door.is_some()));
        if plan.marks.is_empty() {
            return wrong("rows", 0, "nothing has a place where it belongs: a capital letter".into());
        }
        Ok((plan, now))
    }

    pub fn next(&self, at: At, way: Way) -> At {
        match way {
            Way::Up => at - self.wide,
            Way::Right => at + 1,
            Way::Down => at + self.wide,
            Way::Left => at - 1,
        }
    }
    pub fn ground(&self, at: At) -> &Ground {
        &self.cells[usize::from(at)]
    }
}

impl Now {
    /// Everything has its place.
    pub fn is_won(&self, plan: &Plan) -> bool {
        self.at_home(plan) == plan.marks.len() && !self.awake
    }
    /// How many things are where they belong.
    pub fn at_home(&self, plan: &Plan) -> usize {
        (0..self.things.len()).filter(|thing| self.is_home(plan, *thing)).count()
    }
    pub fn is_home(&self, plan: &Plan, thing: usize) -> bool {
        plan.ground(self.things[thing]).mark == Some(plan.kinds[thing])
    }
    /// Only an undo helps.
    pub fn is_lost(&self, plan: &Plan) -> bool {
        self.awake || (plan.full > 0 && self.power == 0 && !self.is_won(plan))
    }
    /// A door is open while something stands on every button of its colour.
    pub fn is_open(&self, plan: &Plan, colour: char) -> bool {
        let mut buttons = plan.buttons.iter().filter(|at| plan.ground(**at).button == Some(colour));
        buttons.all(|at| self.robots.contains(at) || self.things.contains(at))
    }

    /// One step of the player. `false` if nobody could move, or if all is over: then nothing has changed. `seen` gets
    /// all that there is to see.
    pub fn go(&mut self, plan: &Plan, way: Way, seen: &mut Vec<Moved>) -> bool {
        if self.is_lost(plan) || self.is_won(plan) {
            return false;
        }
        let is_shut = |at: &At| plan.ground(*at).door.is_some_and(|colour| !self.is_open(plan, colour));
        let shut: Vec<At> = plan.doors.iter().copied().filter(is_shut).collect();
        let ways = [way, way.mirrored()];
        let mut order = [0, 1];
        // Whoever walks ahead goes first, or it would be in the way of the other.
        if self.robots.len() == 2 && ways[0] == ways[1] && (self.robots[1] < self.robots[0]) == (way == Way::Up) {
            order.reverse();
        }
        let mut moved = false;
        for robot in order {
            moved |= robot < self.robots.len() && self.walk(plan, &shut, robot, ways[robot], seen);
        }
        if moved && plan.full > 0 {
            let fills = self.robots.iter().any(|at| plan.ground(*at).socket);
            self.power = if fills { plan.full } else { self.power - 1 };
        }
        moved
    }

    fn walk(&mut self, plan: &Plan, shut: &[At], robot: usize, way: Way, seen: &mut Vec<Moved>) -> bool {
        let to = plan.next(self.robots[robot], way);
        if let Some(thing) = self.things.iter().position(|at| *at == to) {
            if !self.is_free(plan, shut, plan.next(to, way)) {
                return false;
            }
            self.slide(plan, shut, Who::Thing(thing), way, seen);
        } else if !self.is_free(plan, shut, to) {
            return false;
        }
        self.slide(plan, shut, Who::Robot(robot), way, seen);
        true
    }

    /// One cell further, and on over ice and with a loose rug until something is in the way.
    fn slide(&mut self, plan: &Plan, shut: &[At], who: Who, way: Way, seen: &mut Vec<Moved>) {
        let mut rides = None;
        for beat in 0.. {
            let to = plan.next(self.place(who), way);
            self.put(who, to, beat, seen);
            if let Some(rug) = rides {
                self.put(Who::Rug(rug), to, beat, seen);
            }
            // Something heavy bumps down beside the dog. Robots walk on their toes.
            self.awake |= matches!(who, Who::Thing(_)) && plan.ground(to).quiet;
            rides = rides.or_else(|| self.rugs.iter().position(|at| *at == to));
            let on = plan.next(to, way);
            let glides = match rides {
                Some(_) => !self.rugs.contains(&on),
                None => plan.ground(to).ice,
            };
            if !glides || !self.is_free(plan, shut, on) {
                break;
            }
        }
    }

    fn is_free(&self, plan: &Plan, shut: &[At], at: At) -> bool {
        !plan.ground(at).solid && !shut.contains(&at) && !self.robots.contains(&at) && !self.things.contains(&at)
    }
    pub fn place(&self, who: Who) -> At {
        match who {
            Who::Robot(one) => self.robots[one],
            Who::Thing(one) => self.things[one],
            Who::Rug(one) => self.rugs[one],
        }
    }
    fn put(&mut self, who: Who, to: At, beat: u8, seen: &mut Vec<Moved>) {
        match who {
            Who::Robot(one) => self.robots[one] = to,
            Who::Thing(one) => self.things[one] = to,
            Who::Rug(one) => self.rugs[one] = to,
        }
        seen.push(Moved { who, to, beat });
    }

    /// One number for all that counts, without the battery. Two chairs that have changed places are the same.
    pub fn key(&self, plan: &Plan) -> u128 {
        let mut all = [0; 2 + THINGS + RUGS];
        all[..self.robots.len()].copy_from_slice(&self.robots);
        let things = &mut all[2..2 + self.things.len()];
        things.copy_from_slice(&self.things);
        let mut first = 0;
        for same in plan.kinds.chunk_by(|a, b| a == b) {
            things[first..first + same.len()].sort_unstable();
            first += same.len();
        }
        let rugs = &mut all[2 + THINGS..2 + THINGS + self.rugs.len()];
        rugs.copy_from_slice(&self.rugs);
        rugs.sort_unstable();
        all.iter().rev().fold(0, |key, at| key << 8 | u128::from(*at))
    }
    /// The situation of such a number, from another one of the same level.
    pub fn set(&mut self, key: u128, power: u8) {
        let take = |all: &mut Vec<At>, first: usize| {
            all.iter_mut().enumerate().for_each(|(i, at)| *at = (key >> (8 * (first + i))) as At);
        };
        take(&mut self.robots, 0);
        take(&mut self.things, 2);
        take(&mut self.rugs, 2 + THINGS);
        (self.power, self.awake) = (power, false);
    }
}
