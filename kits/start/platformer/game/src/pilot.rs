//! Somebody who can play: the bots of `agentengine playtest` do what [`wish`] says, later and worse. The game itself does
//! not need it.
use super::boss::{Does, King};
use super::level::Stage;
use super::state::State;
use super::things::{self, Gift, Gust, Lock};
use crate::kit::enemy_flat::{EnemyFlat, EnemyShot};
use crate::kit::platformer::{Lift, Platformer, Wish};
use agentengine_game::prelude::*;
use agentengine_game::sprite::global2;
use std::cell::RefCell;
use std::collections::{BTreeMap, BinaryHeap};

type Cell = [i32; 2];

/// Where he can begin to do something.
#[derive(Clone, Copy, PartialEq)]
enum Spot {
    Ground,
    Spring,
    Ladder,
    Water,
    /// Air that rises.
    Rise,
    /// On this lift, when it is there.
    Ride(usize),
    /// Beside a wall, off which he can jump to the other side.
    Wall(i32),
    /// Only a star is there, in the air.
    Star,
}
/// How he gets from one spot to the next.
#[derive(Clone, Copy, PartialEq)]
struct Hop {
    to: Cell,
    jumps: bool,
    /// Only with a run.
    runs: bool,
    dashes: bool,
}
const WALK: Hop = Hop { to: [0, 0], jumps: false, runs: false, dashes: false };

/// The level as the pilot sees it.
struct Plan {
    cells: BTreeMap<Cell, char>,
    solid: Vec<bool>,
    size: Cell,
    spots: BTreeMap<Cell, Spot>,
    winds: Vec<(Vec2, Vec2, f32)>,
    /// Where the planks of each lift are, ten times a second for a minute.
    rides: Vec<Vec<Vec2>>,
    speed: f32,
    height: f32,
    dash: bool,
}
/// How he flies: his feet, how fast he is, and the ticks that a dash still has.
struct Flight {
    at: Vec2,
    speed: Vec2,
    dash: u32,
}
/// Half of his width, and his height.
const HALF: f32 = 0.38;
const TALL: f32 = 1.4;
/// How fast he is after so many ticks more in the air, as in `kit/platformer.rs`: slower at the top, and faster down.
fn falls(speed: f32) -> f32 {
    let less = match speed {
        6.0.. => 1.06,
        0.0..6.0 => 0.53,
        -7.0..0.0 => 0.78,
        _ => 1.55,
    };
    (speed - less).max(-19.)
}
/// How fast he has to leave the ground to get so high.
fn leap(height: f32) -> f32 {
    (384. + 127. * (height - 3.3)).max(0.).sqrt()
}
/// Where to press for a place that is so far away, so that he stops there.
fn steer(way: f32, speed: f32) -> f32 {
    // After a dash he is as fast as before it.
    let speed = speed.clamp(-7.5, 7.5);
    let rest = way - speed * speed.abs() / 80.;
    if rest.abs() < 0.2 { 0. } else { rest.signum() }
}

impl Plan {
    fn new(game: &State, stars: bool) -> Option<Self> {
        let (_, stage) = game.world.first::<Stage>()?;
        let (hero, _) = things::hero(&game.world)?;
        let me = game.world.get::<Platformer>(hero)?;
        let (cells, [wide, high]) = stage.cells();
        let size = [wide, high + 10];
        let locks: Vec<Cell> =
            game.world.all::<Lock>().map(|(lock, _)| cell(global2(&game.world, lock).origin)).collect();
        let blocks = |at: Cell| match cells.get(&at) {
            Some('L') => game.run.keys == 0 && locks.contains(&at),
            Some('B') => bricks(game, at),
            Some('C') => true,
            Some(letter) => *letter != '=' && stage.is_solid(*letter),
            None => false,
        };
        let solid = (0..size[0] * size[1]).map(|n| blocks([n % size[0], n / size[0]])).collect();
        let winds = game.world.all::<Gust>().filter(|(_, wind)| wind.blow.x != 0.);
        let winds =
            winds.map(|(at, wind)| (global2(&game.world, at).origin, wind.size, wind.blow.x * wind.speed)).collect();
        let (speed, height, dash) = (me.speed, me.height, me.dash);
        let mut plan =
            Self { cells, solid, size, spots: BTreeMap::new(), winds, rides: Vec::new(), speed, height, dash };
        plan.spots = plan.spots(me.walls);
        for (which, (_, lift)) in game.world.all::<Lift>().enumerate() {
            let Some(home) = lift.home else { continue };
            plan.rides.push((0..600).map(|n| rides(lift, home, lift.time + n as f32 / 10.)).collect());
            let steps = lift.by.length().ceil().max(1.) as i32;
            for n in 0..=steps {
                let at = cell(home + lift.by * (f64::from(n) / f64::from(steps)) + Vec2::new(0., 0.6));
                for x in -1..=1 {
                    plan.spots.entry([at[0] + x, at[1]]).or_insert(Spot::Ride(which));
                }
            }
        }
        for (star, _) in game.world.all::<Gift>().filter(|(_, gift)| stars && **gift == Gift::Star) {
            plan.spots.entry(cell(global2(&game.world, star).origin)).or_insert(Spot::Star);
        }
        Some(plan)
    }
    fn at(&self, at: Cell) -> char {
        self.cells.get(&at).copied().unwrap_or('.')
    }
    fn is_solid(&self, [x, y]: Cell) -> bool {
        // Nobody leaves to the sides.
        !(0..self.size[0]).contains(&x) || (0..self.size[1]).contains(&y) && self.solid[(y * self.size[0] + x) as usize]
    }
    fn bears(&self, at: Cell) -> bool {
        self.is_solid(at) || self.at(at) == '='
    }
    fn spots(&self, walls: bool) -> BTreeMap<Cell, Spot> {
        let mut spots = BTreeMap::new();
        for [x, y] in (0..self.size[0]).flat_map(|x| (0..self.size[1]).map(move |y| [x, y])) {
            // The other wall can be a little higher or lower.
            let over = |side: i32| (1..6).any(|n| (-3..4).any(|up| self.is_solid([x + side * n, y + up])));
            let spot = match self.at([x, y]) {
                _ if self.is_solid([x, y]) => continue,
                '~' | ')' | '(' => Spot::Water,
                ':' => Spot::Rise,
                'H' => Spot::Ladder,
                // He is higher than a cell.
                _ if self.bears([x, y - 1]) && self.is_solid([x, y + 1]) => continue,
                'p' => Spot::Spring,
                _ if self.bears([x, y - 1]) || self.at([x, y - 1]) == 'H' => Spot::Ground,
                _ if walls && self.is_solid([x - 1, y]) && over(1) => Spot::Wall(1),
                _ if walls && self.is_solid([x + 1, y]) && over(-1) => Spot::Wall(-1),
                _ => continue,
            };
            spots.insert([x, y], spot);
        }
        spots
    }
    /// A dash goes through bricks.
    fn hits(&self, feet: Vec2, dashes: bool) -> bool {
        let [left, low] = cell(feet - Vec2::new(HALF, -0.02));
        let [right, high] = cell(feet + Vec2::new(HALF, TALL - 0.02));
        (left..=right).any(|x| (low..=high).any(|y| self.is_solid([x, y]) && !(dashes && self.at([x, y]) == 'B')))
    }
    fn wind(&self, feet: Vec2) -> f32 {
        let middle = feet + Vec2::new(0., TALL / 2.);
        let blows = |(at, size, _): &&(Vec2, Vec2, f32)| {
            let off = (middle - *at).abs();
            off.x < size.x / 2. && off.y < size.y / 2.
        };
        self.winds.iter().filter(blows).map(|(.., speed)| speed).sum()
    }

    fn is_hot(&self, feet: Vec2) -> bool {
        let is = |x: f32| "^%".contains(self.at(cell(feet + Vec2::new(x, 0.))));
        feet.y - feet.y.floor() < 0.6 && (is(-0.4) || is(0.4))
    }
    /// Where he puts his feet there, or presses against the wall.
    fn goal(&self, to: Cell) -> Vec2 {
        let aside = if let Some(Spot::Wall(side)) = self.spots.get(&to) { 0.5 - 0.1 * *side as f32 } else { 0.5 };
        Vec2::new(to[0] as f32 + aside, to[1] as f32)
    }
    /// How many ticks he flies until he is there, if he gets there.
    fn flies(&self, mut fly: Flight, to: Cell, dash: bool) -> Option<u32> {
        let kind = *self.spots.get(&to)?;
        let (goal, first) = (self.goal(to), cell(fly.at));
        let mut can_dash = dash;
        for tick in 1..130 {
            let way = goal.x - fly.at.x;
            let wanted = steer(way, fly.speed.x) * self.speed + self.wind(fly.at);
            fly.speed.x += (wanted - fly.speed.x).clamp(-0.67, 0.67);
            if can_dash && fly.speed.y < 3. && way.abs() > 2.5 {
                (can_dash, fly.dash) = (false, 10);
            }
            fly.speed.y = falls(fly.speed.y);
            if fly.dash > 0 {
                fly.dash -= 1;
                fly.speed = Vec2::new(if fly.dash > 0 { 21.6 } else { self.speed } * way.signum(), 0.);
            }
            let next = fly.at + Vec2::new(fly.speed.x / 60., 0.);
            if self.hits(next, dash) {
                fly.speed.x = 0.
            } else {
                fly.at = next
            }
            let next = fly.at + Vec2::new(0., fly.speed.y / 60.);
            let row = next.y.floor() as i32;
            let lands = fly.speed.y <= 0. && fly.at.y >= (row + 1) as f32 - 1e-3;
            let floor = |more: f32| {
                let below = cell(Vec2::new(next.x + more, row as f32 + 0.5));
                self.bears(below) && !(dash && self.at(below) == 'B')
            };
            if lands && row + 1 == to[1] && matches!(kind, Spot::Ride(_)) && (goal.x - next.x).abs() < 0.9 {
                return Some(tick);
            } else if lands && (floor(-0.3) || floor(0.3)) {
                let there = [next.x.floor() as i32, row + 1];
                let is_near = there == to || there[1] == to[1] && (goal.x - next.x).abs() < 0.9;
                return (is_near && matches!(kind, Spot::Ground | Spot::Spring)).then_some(tick);
            } else if fly.speed.y > 0. && self.hits(next, false) {
                fly.speed.y = 0.;
            } else {
                fly.at = next;
            }
            let there = cell(fly.at + Vec2::new(0., TALL / 2.));
            let is_wet = "~)(".contains(self.at(there)) && self.at(first) != self.at(there);
            match kind {
                Spot::Water | Spot::Rise | Spot::Ladder | Spot::Star if there == to => return Some(tick),
                Spot::Wall(_) if there == to && way.abs() < 0.35 => return Some(tick),
                _ if is_wet || self.is_hot(fly.at) && tick > 6 => return None,
                _ if fly.speed.y <= 0. && fly.at.y < goal.y - 1.5 => return None,
                _ => {}
            }
        }
        None
    }

    /// Everything that he can do from there, and how long it takes.
    fn hops(&self, from: Cell) -> Vec<(Hop, f32)> {
        let spot = self.spots[&from];
        let mut hops = Vec::new();
        let beside = |x: i32, y: i32| [from[0] + x, from[1] + y];
        // On foot, on a ladder, in water, in air that rises, and with a lift.
        for (x, y) in [(-1, 0), (1, 0), (0, 1), (0, -1)] {
            let Some(next) = self.spots.get(&beside(x, y)) else { continue };
            let is_level = y == 0;
            let goes = match (spot, next) {
                (Spot::Ground, Spot::Ground | Spot::Spring | Spot::Ladder) => is_level || self.at(beside(0, y)) == 'H',
                (Spot::Ground | Spot::Ladder, Spot::Rise | Spot::Water) => is_level,
                (Spot::Rise, Spot::Rise) => y >= 0,
                // To the side only at its foot.
                (Spot::Ladder, _) => !is_level || self.bears(beside(0, -1)),
                (Spot::Ride(on), Spot::Ride(next)) => on == *next,
                (Spot::Water, Spot::Water) => {
                    let [x, y] = beside(x, y);
                    !(self.is_solid([x, y - 1]) && self.is_solid([x, y + 1]))
                }
                (Spot::Rise, Spot::Ground) => is_level,
                _ => false,
            };
            if goes && !"^%".contains(self.at(beside(x, y))) {
                hops.push((Hop { to: beside(x, y), ..WALK }, if matches!(spot, Spot::Ride(_)) { 1.6 } else { 1. }));
            }
        }
        let start = foot(from);
        // Down through a thin platform, and through bricks with a dash.
        if spot == Spot::Ground && self.at(beside(0, -1)) == '=' {
            for to in (1..16).map(|y| beside(0, -1 - y)).filter(|to| self.spots.contains_key(to)) {
                let fly = Flight { at: start - Vec2::new(0., 1.05), speed: Vec2::ZERO, dash: 0 };
                hops.extend(self.flies(fly, to, false).map(|ticks| (Hop { to, ..WALK }, ticks as f32 / 8. + 2.)));
            }
        }
        for side in [-1, 1].into_iter().filter(|_| self.dash && spot == Spot::Ground) {
            let wall = (1..6)
                .take_while(|n| self.at(beside(side * n, 0)) == 'B' && self.is_solid(beside(side * n, 0)))
                .count() as i32;
            if wall > 0 && self.spots.contains_key(&beside(side * (wall + 1), 0)) {
                hops.push((Hop { to: beside(side * (wall + 1), 0), dashes: true, ..WALK }, 3. * wall as f32));
            }
        }
        let leaves = match spot {
            Spot::Spring => vec![(leap(6.4), 0.)],
            Spot::Water if self.at(beside(0, 1)) != self.at(from) => vec![(leap(self.height * 0.75), 0.)],
            Spot::Water => vec![],
            Spot::Ladder => vec![(leap(self.height * 0.6), 0.)],
            Spot::Wall(side) => vec![(leap(self.height), self.speed * side as f32)],
            Spot::Ground => vec![(0., 0.), (leap(self.height), 0.)],
            Spot::Rise => vec![(leap(self.height), 0.)],
            Spot::Ride(_) => vec![(0., 0.), (leap(self.height), 0.)],
            Spot::Star => vec![],
        };
        let near = self.spots.range([from[0] - 11, 0]..[from[0] + 12, 0]);
        let high = if spot == Spot::Spring { 6 } else { self.height as i32 };
        for (to, kind) in near.filter(|(to, _)| (-16..=high).contains(&(to[1] - from[1])) && **to != from) {
            let (off, side) = ([to[0] - from[0], to[1] - from[1]], (to[0] - from[0]).signum());
            // So far he never comes.
            if off[0].abs() > 9 - off[1].max(0) / 2 + (-off[1]).max(0) / 3 {
                continue;
            }
            // There he walks.
            let is_foot = off[1] == 0
                && spot == Spot::Ground
                && (0..off[0].abs()).all(|n| {
                    let at = beside(side * n, 0);
                    self.spots.contains_key(&at) && !"^%".contains(self.at(at))
                });
            if is_foot || matches!(spot, Spot::Wall(away) if side != away) || is_ride(spot) && spot == *kind {
                continue;
            }
            if let (Spot::Ride(on), Spot::Ride(next)) = (spot, *kind) {
                // Once in a while both are where he needs them.
                let is = |(on, next): (&Vec2, &Vec2)| {
                    (*on - foot(from)).length() < 0.8 && comes(*next - foot(*to), side as f32)
                };
                if !self.rides[on].iter().zip(&self.rides[next]).any(is) {
                    continue;
                }
            }
            // From below he bumps against the lift.
            if is_ride(*kind) && !is_ride(spot) && (spot == Spot::Water || off[1] > 0 && off[0].abs() < 3) {
                continue;
            }
            let run = matches!(self.spots.get(&beside(-side, 0)), Some(Spot::Ground)) && spot == Spot::Ground;
            for (up, aside) in &leaves {
                for (runs, dashes) in [(false, false), (true, false), (false, true), (true, true)] {
                    if runs && (!run || *up == 0.) || dashes && (!self.dash || off[0].abs() < 4 || *up == 0.) {
                        continue;
                    }
                    // From the edge he falls, and only there.
                    let falls = *up == 0.;
                    if falls
                        && (self.is_solid(beside(side, 0))
                            || self.bears(beside(side, -1))
                            || self.spots.get(&beside(side, 0)) == Some(&spot))
                    {
                        continue;
                    }
                    let ahead = side as f32
                        * if falls {
                            0.9
                        } else if runs {
                            0.3
                        } else {
                            0.
                        };
                    let speed = if falls || runs { self.speed * side as f32 } else { *aside };
                    let feet = if spot == Spot::Water { 0.3 } else { 0. };
                    let fly = |ahead: f32| {
                        let fly = Flight { at: start + Vec2::new(ahead, feet), speed: Vec2::new(speed, *up), dash: 0 };
                        self.flies(fly, *to, dashes)
                    };
                    let jumps = *up > 0. && spot != Spot::Spring;
                    // A lift is not exactly where he wants it.
                    let ticks =
                        fly(ahead).filter(|_| !is_ride(spot) || falls || fly(ahead - side as f32 * 0.6).is_some());
                    let late = if runs && is_ride(*kind) { 60 } else { 0 };
                    if let Some(ticks) = ticks.map(|ticks| ticks + late) {
                        // Better not from the last bit of ground, nor onto the first.
                        let edge = |[x, y]: Cell, more: f32| if self.spots.contains_key(&[x, y]) { 0. } else { more };
                        // Where he waits for a lift he stands well back.
                        let much = if is_ride(*kind) { 4. } else { 1. };
                        let from = if jumps { edge(beside(side, 0), 0.8) + edge(beside(side * 2, 0), 0.6) } else { 0. };
                        let from = from * much;
                        let near = from + edge([to[0] - side, to[1]], 1.2) + edge([to[0] + side, to[1]], 0.6);
                        let more: f32 = [(jumps, 2.), (runs, 1.), (dashes, 2.)]
                            .map(|(has, more)| if has { more } else { 0. })
                            .iter()
                            .sum();
                        hops.push((Hop { to: *to, jumps, runs, dashes }, ticks as f32 / 8. + more + near));
                        break;
                    }
                }
            }
        }
        hops
    }
}

/// Where the upper side of a lift is at that time, as `kit/platformer.rs` moves it.
fn rides(lift: &Lift, home: Vec2, time: f32) -> Vec2 {
    let round = time % (2. * (lift.seconds + lift.wait));
    let back = 2. * lift.seconds + lift.wait - round;
    let share = (round.min(back) / lift.seconds).clamp(0., 1.);
    home + lift.by * f64::from(share * share * (3. - 2. * share)) + Vec2::new(0., 0.28)
}
/// Whether a lift is so near, or comes so near, that he can jump onto it.
fn comes(off: Vec2, side: f32) -> bool {
    (-2.6..1.2).contains(&(off.x * side)) && off.y.abs() < 1.4
}
/// Where his feet are in the middle of a cell.
fn foot(at: Cell) -> Vec2 {
    Vec2::new(at[0] as f32 + 0.5, at[1] as f32)
}
fn is_ride(spot: Spot) -> bool {
    matches!(spot, Spot::Ride(_))
}
fn cell(at: Vec2) -> Cell {
    [at.x.floor() as i32, at.y.floor() as i32]
}
/// Whether bricks are still there.
fn bricks(game: &State, [x, y]: Cell) -> bool {
    let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
    let is = |map: &Tilemap| map.get(1, map.cell_at(at)).is_some_and(|tile| tile.to_string().ends_with("bricks"));
    game.world.all::<Tilemap>().any(|(_, map)| is(map))
}

/// How far it is to the goal from every spot, and how he begins.
type Way = BTreeMap<Cell, (f32, Hop)>;

fn way(plan: &Plan, goal: Vec2) -> Option<Way> {
    let off = |at: &Cell| (Vec2::new(at[0] as f32 + 0.5, at[1] as f32 + 0.5) - goal).abs();
    let ends = plan.spots.keys().filter(|at| off(at).x < 1.6 && off(at).y < 3.);
    let end = *ends.min_by(|a, b| off(a).length().total_cmp(&off(b).length()))?;
    let mut back: BTreeMap<Cell, Vec<(Cell, Hop, f32)>> = BTreeMap::new();
    for from in plan.spots.keys() {
        for (hop, long) in plan.hops(*from) {
            back.entry(hop.to).or_default().push((*from, hop, long));
        }
    }
    let mut way = Way::from([(end, (0., Hop { to: end, ..WALK }))]);
    let mut open = BinaryHeap::from([(std::cmp::Reverse(0), end)]);
    while let Some((rank, to)) = open.pop() {
        let far = way[&to].0;
        if (far * 16.) as u32 != rank.0 {
            continue;
        }
        for (from, hop, long) in back.remove(&to).unwrap_or_default() {
            let long = far + long;
            if way.get(&from).is_none_or(|(known, _)| long < *known) {
                way.insert(from, (long, hop));
                open.push((std::cmp::Reverse((long * 16.) as u32), from));
            }
        }
    }
    Some(way)
}

/// What the pilot remembers from tick to tick.
#[derive(Default)]
struct Mind {
    /// Of which the way is: the level, what can be found and opened in it, and what the hero can do.
    of: (String, [usize; 5], bool, bool),
    map: Option<(Plan, Way)>,
    /// Where he flies to.
    aim: Option<Hop>,
    /// He goes back for a run at this spot.
    back: Option<Cell>,
    /// For so many ticks he has waited for somebody who flies in his way.
    waits: u32,
    /// Where he was.
    seen: Vec2,
}
thread_local! {
    static MIND: RefCell<Mind> = RefCell::default();
}

/// The bots of `playtest` press what the pilot wants. How late and how badly they do it is up to them.
pub fn advise(game: &State, bot: &mut Bot) {
    let Some(wish) = wish(game, false).filter(|wish| *wish != Wish::default()) else { return bot.wait() };
    bot.push("right", wish.walk.x);
    bot.push("up", wish.walk.y);
    for name in [wish.jump.then_some("jump"), wish.dash.then_some("dash")].into_iter().flatten() {
        bot.press(name);
    }
}

/// Somebody who knows the way to the part of the ship, and to all `stars` before it.
pub fn wish(game: &State, stars: bool) -> Option<Wish> {
    let (hero, middle) = things::hero(&game.world)?;
    let (me, body) = game.world.get::<Platformer>(hero).zip(game.world.get::<Character2>(hero))?;
    let king = game.world.first::<King>().filter(|(_, king)| king.does != Does::Waits);
    if let Some((entity, king)) = king {
        return fight(game, entity, king);
    }
    MIND.with_borrow_mut(|mind| {
        let count = |wanted: &[Gift]| game.world.all::<Gift>().filter(|(_, gift)| wanted.contains(gift)).count();
        let whole =
            |plan: &Plan| plan.cells.iter().filter(|(at, letter)| **letter == 'B' && bricks(game, **at)).count();
        let left = mind.map.as_ref().map_or(0, |(plan, _)| whole(plan));
        // Another game, or another try.
        if (mind.seen - middle).length() > 3. {
            (mind.aim, mind.back, mind.waits) = (None, None, 0);
        }
        mind.seen = middle;
        const TOOLS: [Gift; 2] = [Gift::Gloves, Gift::Booster];
        let locks = game.world.all::<Lock>().count();
        let gifts =
            [count(&TOOLS), count(&[Gift::Key, Gift::Part]), if stars { count(&[Gift::Star]) } else { 0 }, locks, left];
        let of = (game.menus.playing.clone(), gifts, me.walls, me.dash);
        // Lifts know in the first step where they are, and in the air he keeps to what he wanted.
        let is_free = is_free(me, body);
        let is_ready = game.world.all::<Lift>().all(|(_, lift)| lift.home.is_some());
        if mind.of != of && is_ready && (mind.map.is_none() || is_free || mind.of.0 != of.0) {
            *mind = Mind { of, seen: middle, ..Mind::default() };
            let plan = Plan::new(game, stars)?;
            mind.of.1[4] = whole(&plan);
            // To the part, or to whatever opens the way there, or to the king.
            let goal = |wanted: &[Gift]| {
                let goals = game.world.all::<Gift>().filter(|(_, gift)| wanted.contains(gift));
                let ways = goals.filter_map(|(gift, _)| way(&plan, global2(&game.world, gift).origin));
                let far = |way: &Way| near(&plan, way, middle, |_, _| true).map_or(f32::INFINITY, |spot| way[&spot].0);
                ways.filter(|way| far(way).is_finite()).min_by(|a, b| far(a).total_cmp(&far(b)))
            };
            let king = || way(&plan, global2(&game.world, game.world.first::<King>()?.0).origin - Vec2::new(6., 0.));
            let way = goal(&TOOLS).or_else(|| goal(&[Gift::Star]).filter(|_| stars));
            let way = way.or_else(|| goal(&[Gift::Part])).or_else(|| goal(&[Gift::Key])).or_else(king)?;
            mind.map = Some((plan, way));
        }
        mind.goes(game, hero, middle)
    })
}

/// Whether he stands, swims or climbs.
fn is_free(me: &Platformer, body: &Character2) -> bool {
    body.on_ground || me.notes.swims || me.notes.climbs
}
/// The spot that he is at, or beside.
fn near(plan: &Plan, way: &Way, middle: Vec2, fits: impl Fn(Cell, Spot) -> bool) -> Option<Cell> {
    let feet = middle - Vec2::new(0., TALL / 2. - 0.15);
    let around = [[0., 0.], [-0.38, 0.], [0.38, 0.], [0., 0.6], [-0.38, 0.6], [0.38, 0.6], [0., -0.4]];
    let around = around.map(|[x, y]| (cell(feet + Vec2::new(x, y)), false));
    let is_here = |(at, floats): &(Cell, bool)| {
        let spot = plan.spots.get(at).filter(|_| way.contains_key(at));
        spot.is_some_and(|spot| *floats == matches!(spot, Spot::Water | Spot::Rise | Spot::Wall(_)) && fits(*at, *spot))
    };
    [(cell(middle), true)].into_iter().chain(around).find(is_here).map(|(at, _)| at)
}

impl Mind {
    fn goes(&mut self, game: &State, hero: Entity, middle: Vec2) -> Option<Wish> {
        let body = game.world.get::<Character2>(hero)?;
        let me = game.world.get::<Platformer>(hero)?;
        let (plan, way) = self.map.as_ref()?;
        let (notes, speed) = (&me.notes, body.velocity);
        let feet = middle - Vec2::new(0., TALL / 2.);
        let steers = |x: f32| steer(x - middle.x, speed.x);
        let mut wish = Wish::default();
        let is_free = is_free(me, body);
        let here = near(plan, way, middle, |at, spot| match spot {
            // Not every wall that he touches is on his way.
            Spot::Wall(_) if self.aim.is_some_and(|aim| !matches!(plan.spots.get(&aim.to), Some(Spot::Wall(_)))) => {
                false
            }
            Spot::Wall(_) if speed.y > 0. && self.aim.is_some_and(|aim| at[1] < aim.to[1]) => false,
            Spot::Wall(side) => !is_free && me.walls && body.wall.is_some_and(|away| away.x * side as f32 > 0.),
            Spot::Rise => true,
            Spot::Ride(_) => body.ground.is_some_and(|ground| game.world.has::<Lift>(ground)),
            _ => is_free,
        });
        // Where the lift stands now that goes to that spot.
        let lift = |to: Cell| {
            let Some(Spot::Ride(which)) = plan.spots.get(&to) else { return None };
            game.world
                .all::<Lift>()
                .nth(*which)
                .map(|(lift, _)| global2(&game.world, lift).origin + Vec2::new(0., 0.28))
        };
        let there = |to: Cell, far: f32| {
            let off = lift(to).map(|lift| (lift - foot(to)).abs());
            off.is_none_or(|off| off.x < far && off.y < far)
        };
        let flies = |up: f32, to: Cell, dashes: bool| {
            let up = if up > 0. { up } else { speed.y };
            let fly = Flight { at: feet + Vec2::new(0., 0.06), speed: Vec2::new(speed.x, up), dash: notes.dashing };
            plan.flies(fly, to, dashes && notes.can_dash && me.dash)
        };
        // Where he can come down from here, and what is the shortest way from there.
        let best = |up: f32| {
            let at = cell(feet);
            let high = at[1] + (up.max(speed.y).max(0.).powi(2) / 127.) as i32 + 1;
            let spots = way.range([at[0] - 8, 0]..[at[0] + 9, 0]).filter(|(to, _)| to[1] <= high && there(**to, 1.6));
            let hops = spots.flat_map(|(to, (far, _))| {
                [false, me.dash].map(|dashes| {
                    let ticks = flies(up, *to, dashes)?;
                    let edge = |x: i32| if plan.spots.contains_key(&[to[0] + x, to[1]]) { 0. } else { 1.5 };
                    let far = far + ticks as f32 / 8. + if dashes { 3. } else { 0. } + edge(-1) + edge(1);
                    // Not onto the same spring again.
                    let far = if plan.spots[to] == Spot::Spring { far + 5. } else { far };
                    Some((far, Hop { to: *to, jumps: true, runs: false, dashes }))
                })
            });
            hops.flatten().min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, hop)| hop)
        };

        let Some(here) = here else {
            if self.aim.is_none() && plan.at(cell(feet - Vec2::new(0., 0.2))) == 'H' {
                // At the upper end of a ladder, and not yet on it.
                wish.walk.y = 1.;
                return Some(wish);
            }
            if body.on_ground {
                // In lava, or on spikes: out of there.
                self.aim = best(leap(plan.height));
                (wish.walk.x, wish.jump) = (self.aim.map_or(0., |aim| steers(plan.goal(aim.to).x)), !notes.jump);
                return Some(wish);
            }
            // In the air he keeps to where he wanted to go, as long as he can get there. Off a spring he looks anew.
            let is_done = |aim: Hop| {
                plan.spots.get(&aim.to) == Some(&Spot::Spring)
                    && speed.y > 15.
                    && (plan.goal(aim.to).x - middle.x).abs() < 1.
            };
            let fails = |aim: Hop| {
                (speed.y < 0. || notes.dazed > 0) && notes.dashing == 0 && flies(0., aim.to, aim.dashes).is_none()
            };
            if self.aim.is_none_or(|aim| fails(aim) || is_done(aim)) {
                self.aim = best(0.).or(self.aim);
            }
            let aim = self.aim?;
            let x = lift(aim.to).map_or(plan.goal(aim.to).x, |lift| lift.x);
            wish.walk.x = steers(x);
            if let Some(Spot::Wall(side)) = plan.spots.get(&aim.to)
                && (x - middle.x) * (-side as f32) > -0.3
            {
                wish.walk.x = -side as f32;
            }
            wish.jump = speed.y > 0.;
            wish.dash = aim.dashes && notes.can_dash && speed.y < 3. && (x - middle.x).abs() > 2.5;
            return Some(wish);
        };
        let hop = way[&here].1;
        let (x, side) = (here[0] as f32 + 0.5, (hop.to[0] - here[0]) as f32);
        let to = foot(hop.to);
        let press = !notes.jump;
        let spot = plan.spots[&here];
        let next = plan.spots.get(&hop.to).copied();

        // Whoever comes towards him, he jumps over or onto.
        let ahead = if side == 0. { 0. } else { side.signum() };
        let meets = |(foe, _): (Entity, &EnemyFlat)| {
            let off = global2(&game.world, foe).origin - middle;
            off.x * ahead > 0. && off.x * ahead < 2.4 && off.y.abs() < 1.2
        };
        let is_met =
            body.on_ground && press && !is_ride(spot) && !hop.jumps && game.world.all::<EnemyFlat>().any(meets);
        if let Some(aim) = is_met.then(|| best(leap(plan.height))).flatten() {
            self.aim = Some(aim);
            (wish.walk.x, wish.jump) = (steers(plan.goal(aim.to).x), true);
            return Some(wish);
        }
        // He waits for the lift, and on it for where he leaves it.
        let rides = is_ride(spot) && next == Some(spot);
        // It can also be nearer than there.
        if rides || !there(here, 1.1) || !lift(hop.to).is_none_or(|lift| comes(lift - to, side.signum())) {
            let on = lift(here).filter(|_| !rides || !there(hop.to, 1.1)).map(|lift| lift.x);
            // Without haste: a lift is small.
            let off = on.unwrap_or(if rides { to.x } else { x }) - middle.x;
            wish.walk.x = if off.abs() < 0.5 { 0. } else { (off * 0.4).clamp(-0.6, 0.6) };
            return Some(wish);
        }
        if spot == Spot::Ground && !body.on_ground && hop.to[1] >= here[1] {
            // Up the last bit of a ladder.
            wish.walk.y = 1.;
            return Some(wish);
        }
        if hop.jumps {
            let flier = |(foe, _): (Entity, &EnemyFlat)| {
                let off = global2(&game.world, foe).origin - middle;
                (0.8..4.5).contains(&off.y) && off.x * ahead > -1.5 && off.x.abs() < (side.abs() + 1.).max(2.)
            };
            if spot == Spot::Ground && self.waits < 100 && game.world.all::<EnemyFlat>().any(flier) {
                self.waits += 1;
                wish.walk.x = steers(x);
                return Some(wish);
            }
            self.aim = Some(hop);
            let gone = (middle.x - x) * ahead;
            let other = || best(leap(plan.height)).filter(|aim| way[&aim.to].0 < way[&here].0 - 3.);
            if spot != Spot::Ground {
                // Off a wall, a ladder, a lift, out of water, and out of air that rises.
                let is_there = match spot {
                    Spot::Ride(_) => gone.abs() < 0.6,
                    Spot::Water => gone.abs() < 0.4 && middle.y > here[1] as f32 + 0.5,
                    _ => true,
                };
                // Until the key is up again he stays at the wall.
                let waits = if matches!(spot, Spot::Wall(_)) { -ahead } else { steers(x) };
                wish.walk.x = if is_there && press { ahead } else { waits };
                wish.jump = press && is_there;
                wish.walk.y = f32::from(u8::from(spot == Spot::Water));
            } else if let Some(aim) =
                Some(hop).filter(|hop| flies(leap(plan.height), hop.to, hop.dashes).is_some()).or_else(other)
            {
                // From here and as fast as he is he gets there, or somewhere else that is as good.
                self.aim = Some(aim);
                (wish.walk.x, wish.jump) = (if press { steers(plan.goal(aim.to).x) } else { 0. }, press);
            } else if hop.runs && (self.back == Some(here) || speed.x * ahead < 5.5 && gone > -0.2) {
                self.back = (gone > -1.5).then_some(here);
                wish.walk.x = -ahead;
            } else {
                wish.walk.x = if hop.runs { ahead } else { ((x - middle.x) * 5.).clamp(-1., 1.) };
                wish.jump = press && !hop.runs && gone.abs() < 0.12;
            }
            return Some(wish);
        }
        self.waits = 0;
        // Over an edge, with a dash if need be.
        self.aim = (side.abs() > 1.).then_some(hop);
        if let Some(from) = self.back {
            // Far enough for a run.
            if (middle.x - from[0] as f32 - 0.5).abs() < 1.5 && here != from {
                wish.walk.x = -ahead;
                return Some(wish);
            }
            self.back = None;
        }
        match (spot, next) {
            (Spot::Water, _) => {
                // Under a ceiling and over the ground he is higher than a cell.
                let wall = |y: i32| if plan.is_solid([hop.to[0], hop.to[1] + y]) { 0.35 } else { 0. };
                let deep = to.y + 0.5 + wall(-1) - wall(1) - middle.y;
                wish.walk.x = if side == 0. { steers(to.x) } else { ahead };
                // To the side only a little up or down, or a current would hold him.
                let much = if side == 0. { 1. } else { 0.3 };
                wish.walk.y = if deep.abs() > 0.1 { deep.signum() * much } else { 0. };
            }
            // Slowly, so that he stays in it.
            (Spot::Rise, _) => wish.walk.x = ((to.x - middle.x) * 0.7).clamp(-0.7, 0.7),
            _ if hop.to[0] == here[0] => {
                // On a ladder, onto it, and down through a thin platform.
                wish.walk = Vec2::new(
                    ((to.x - middle.x) * 5.).clamp(-1., 1.),
                    if (to.x - middle.x).abs() < 0.3 { (to.y - here[1] as f32).signum() } else { 0. },
                );
                wish.jump = press && wish.walk.y < 0. && plan.at([here[0], here[1] - 1]) == '=';
            }
            // At the foot of a ladder he lets go to the side.
            (Spot::Ladder, _) if feet.y > here[1] as f32 + 0.3 => wish.walk.y = -1.,
            _ => {
                wish.walk.x = ahead;
                wish.dash = hop.dashes && notes.can_dash && plan.at([here[0] + ahead as i32, here[1]]) == 'B';
            }
        }
        Some(wish)
    }
}

/// Away from where he comes down, over him when he runs, and onto his head when he is dizzy.
fn fight(game: &State, entity: Entity, king: &King) -> Option<Wish> {
    let (hero, middle) = things::hero(&game.world)?;
    let (body, me) = game.world.get::<Character2>(hero).zip(game.world.get::<Platformer>(hero))?;
    let at = global2(&game.world, entity).origin;
    let off = at.x - middle.x;
    let wave = |(shot, _)| {
        let off = global2(&game.world, shot).origin - middle;
        off.x.abs() < 2.4 && off.y < 0.5
    };
    let (x, jumps) = match king.does {
        Does::Dizzy => (at.x, off.abs() < 3.),
        Does::Runs => (at.x, off.abs() < 4.8),
        does => {
            let lands = if does == Does::Hops { king.to } else { at.x };
            let side = if middle.x < lands { -1. } else { 1. };
            let is_free = |side: f32| (lands + side * 5. - king.home.unwrap_or(at).x).abs() < king.room + 1.;
            // Out of a corner, below him while he is in the air.
            let side = if is_free(side) || does != Does::Hops { side } else { -side };
            let x = if (middle.x - lands) * side > 5. { middle.x } else { lands + side * 5.5 };
            (x, game.world.all::<EnemyShot>().any(wave))
        }
    };
    let jump = jumps && (!me.notes.jump || body.velocity.y > 0.);
    Some(Wish { walk: Vec2::new(steer(x - middle.x, body.velocity.x), 0.), jump, ..Wish::default() })
}
