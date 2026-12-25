//! Somebody who can play: the fox behind the title, the bots of `playtest`, and the test that every piece of the way
//! can be passed. It flies each jump in its head, before it presses the key, and takes the one with the most gems.
//! It remembers nothing: the same moment always has the same answer.
use super::state::{Ending, State};
use super::things::{Foe, Throws, Treat, placed};
use super::way::letter;
use crate::kit::platformer::Platformer;
use agentengine_game::prelude::*;

/// What is around the runner.
struct Map {
    left: i32,
    low: i32,
    letters: Vec<char>,
    foes: Vec<(Foe, Vec2)>,
    gems: Vec<Vec2>,
    throws: Vec<(Vec2, f32)>,
}
const WIDE: i32 = 34;
const HIGH: i32 = 26;

/// How somebody flies: like `kit/platformer.rs`, out of the same numbers.
#[derive(Clone, Copy)]
struct Arc {
    up: f32,
    air: f32,
    rising: f32,
    falling: f32,
    cut: f32,
    light: f32,
    height: f32,
    fastest: f32,
    speed: f32,
}
const SLOW: f32 = 0.3;
const EDGE: f32 = 0.28;
const DT: f32 = Tick::DT as f32;

#[derive(Clone, Copy)]
struct Fly {
    feet: Vec2,
    up: f32,
    stands: bool,
    jumps: u32,
    held: bool,
    /// Whether this is a jump of its own, and whether the key was let go in it.
    jumping: bool,
    cut: bool,
}
/// When to press, and for how many ticks: first, and once more in the air.
type Keys = [[u32; 2]; 2];
const NEVER: [u32; 2] = [0, 0];

/// Whether the key is down in this tick.
pub fn jumps(game: &State) -> bool {
    plan(game).is_some_and(|plan| plan.iter().any(|[at, long]| *at == 0 && *long > 0))
}

fn plan(game: &State) -> Option<Keys> {
    let runner = game.runner().filter(|_| game.run.ends != Some(Ending::Home))?;
    let me = game.world.get::<Platformer>(runner)?;
    let body = game.world.get::<Character2>(runner)?;
    let feet = game.world.get::<Transform2>(runner)?.position;
    let fly = Fly {
        feet,
        up: body.velocity.y,
        stands: body.on_ground,
        jumps: me.notes.air_jumps,
        held: me.notes.jump,
        jumping: me.notes.jumping,
        cut: me.notes.cut,
    };
    let (map, arc) = (Map::new(game, feet), Arc::new(me));
    // With room to everything if that is possible, else as it just goes. And whoever finds nothing lets go of the key.
    let far = (arc.speed * 0.08).max(0.4);
    let ways = [(fly, far), (fly, EDGE), (fly, 0.12), (fly, 0.), (Fly { held: false, cut: true, ..fly }, 0.)];
    ways.iter().take(if fly.held { 5 } else { 4 }).find_map(|(fly, room)| {
        let mut best: Option<(f32, Keys)> = None;
        // Whether anything was left behind on the best way, and an animal is a prize too.
        let mut left = true;
        // It tells how many ticks it went well, because no later key helps after that.
        let mut attempt = |keys: Keys| match map.flies(*fly, &arc, keys, *room) {
            Err(ticks) => (ticks, left),
            Ok((worth, behind)) => {
                if best.is_none_or(|(most, _)| worth > most + 0.01) {
                    (best, left) = (Some((worth, keys)), behind > 0 || !map.foes.is_empty());
                }
                (u32::MAX, left)
            }
        };
        // Even numbers, because it thinks in every second tick.
        const AT: [u32; 13] = [0, 2, 4, 6, 8, 10, 12, 14, 18, 22, 26, 32, 38];
        const LONG: [u32; 4] = [2, 6, 12, 24];
        let (first, mut left) = attempt([NEVER, NEVER]);
        // The key is down already: for how much longer?
        let once: Vec<[u32; 2]> = match fly.held {
            true => [0, 2, 4, 6, 8, 12, 16, 20, 24].map(|more| [0, more]).to_vec(),
            false if left => AT.iter().filter(|at| **at < first).flat_map(|at| LONG.map(|long| [*at, long])).collect(),
            false => Vec::new(),
        };
        let mut until = Vec::new();
        for keys in &once {
            let (ticks, some) = attempt([*keys, NEVER]);
            until.push(ticks);
            left = some;
        }
        // Once more, so many ticks after the first. It takes long to try them all, so only if that can be of use.
        for ([at, long], until) in once.iter().zip(until).filter(|_| left) {
            let from = if fly.held { at + long + 2 } else { at + 16 };
            for second in (0..8).flat_map(|n| [2, 24].map(|long| [from + n * 6, long])) {
                if (at + long + 1..=until).contains(&second[0]) {
                    attempt([[*at, *long], second]);
                }
            }
        }
        best.map(|(_, keys)| keys)
    })
}

impl Arc {
    fn new(me: &Platformer) -> Self {
        let light = me.light.clamp(0.1, 1.);
        let (a, b) = (1. - SLOW + SLOW / light, 1. - SLOW * SLOW + SLOW * SLOW / light);
        let half = |seconds: f32| {
            let speed = 2. * me.height * a / (b * seconds);
            (speed, speed * a / seconds)
        };
        let ((up, rising), (_, falling)) = (half(me.rise), half(me.fall));
        // The key is let go after a tick at the earliest.
        let (gone, left) = ((up - rising * DT / 2.) * DT, up - rising * DT);
        let cut = (left * left / (2. * (me.least - gone).max(0.05))).max(rising);
        let air = up * (me.air_height / me.height).sqrt();
        Self { up, air, rising, falling, cut, light, height: me.height, fastest: me.fastest, speed: me.speed }
    }
}

impl Map {
    fn new(game: &State, feet: Vec2) -> Self {
        let (left, low) = (feet.x.floor() as i32 - 2, feet.y.floor() as i32 - 10);
        let letters = (0..WIDE * HIGH).map(|n| letter(&game.world, [left + n % WIDE, low + n / WIDE])).collect();
        let near = |at: Vec2| (left as f32..(left + WIDE) as f32).contains(&at.x);
        let world = &game.world;
        let mut gems: Vec<Vec2> = placed::<Treat>(world).map(|(.., at)| at).filter(|at| near(*at)).collect();
        gems.sort_by(|a, b| a.x.total_cmp(&b.x));
        Self {
            left,
            low,
            letters,
            foes: placed::<Foe>(world)
                .filter(|(.., at)| near(*at))
                .map(|(_, foe, at)| (foe.clone(), foe.from.unwrap_or(at)))
                .collect(),
            gems,
            throws: placed::<Throws>(world).filter(|(.., at)| near(*at)).map(|(_, own, at)| (at, own.height)).collect(),
        }
    }
    fn at(&self, x: f32, y: f32) -> char {
        let (x, y) = (x.floor() as i32 - self.left, y.floor() as i32 - self.low);
        if (0..WIDE).contains(&x) && (0..HIGH).contains(&y) { self.letters[(y * WIDE + x) as usize] } else { '.' }
    }
    /// How high the ground is here, for feet that are not lower than that.
    fn floor(&self, x: f32, feet: f32, ledges: bool) -> Option<f32> {
        let row = (feet + 0.05).floor();
        (0..2).map(|n| row - n as f32).find_map(|row| {
            let part = x - x.floor();
            let top = match self.at(x, row + 0.5) {
                '#' => row + 1.,
                '=' if ledges => row + 1.,
                '/' => row + part,
                '\\' => row + 1. - part,
                _ => return None,
            };
            (top <= feet + 0.35).then_some(top)
        })
    }

    /// How good it is to press these keys, and how many gems are left behind. Or after how many ticks it goes wrong.
    fn flies(&self, mut fly: Fly, arc: &Arc, keys: Keys, room: f32) -> Result<(f32, usize), u32> {
        // How much beside an edge still holds it. And with more room than that, a jump that comes too late still does it.
        let (edge, late) = ((EDGE - room).max(0.), (room - EDGE).max(0.));
        let (mut worth, mut taken, mut stomped, mut passed) = (0., 0u64, 0u64, 0);
        let mut row = 0.;
        let after = keys.iter().map(|[at, long]| at + long).max().unwrap_or(0);
        let (mut safe_for, start) = (0, fly.feet.x);
        for tick in 0..150 {
            let held = keys.iter().any(|[at, long]| (*at..at + long).contains(&tick));
            if held && !fly.held {
                if fly.stands {
                    if late > 0. && self.floor(fly.feet.x + late, fly.feet.y, true).is_none() {
                        return Err(tick);
                    }
                    (fly.up, fly.stands, fly.jumping, fly.cut) = (arc.up, false, true, false);
                } else if fly.jumps > 0 {
                    (fly.up, fly.jumps, fly.jumping, fly.cut) = (arc.air, fly.jumps - 1, true, false);
                }
                worth -= 0.3;
            }
            fly.cut |= !held;
            fly.held = held;
            let before = fly.feet;
            fly.feet.x += arc.speed * DT;
            if fly.stands {
                match self
                    .floor(fly.feet.x, fly.feet.y, true)
                    .or_else(|| self.floor(fly.feet.x - edge, fly.feet.y, true))
                {
                    Some(top) => fly.feet.y = top,
                    None => (fly.stands, fly.up) = (false, 0.),
                }
            } else {
                for _ in 0..4 {
                    let slow = if fly.up.abs() < arc.up * SLOW { arc.light } else { 1. };
                    let pull = match fly.up {
                        0.0.. if fly.jumping && fly.cut => arc.cut,
                        0.0.. => arc.rising * slow,
                        _ => arc.falling * slow,
                    };
                    fly.up = (fly.up - pull * DT / 4.).max(-arc.fastest);
                }
                fly.feet.y += fly.up * DT;
                if fly.up <= 0. {
                    let lands = |x: f32| self.floor(fly.feet.x + x, before.y, true).filter(|top| *top >= fly.feet.y);
                    if let Some(top) = lands(0.).or_else(|| lands(-edge)).or_else(|| lands(edge)) {
                        if late > 0. && lands(-late).is_none() {
                            return Err(tick);
                        }
                        (fly.feet.y, fly.up, fly.stands, fly.jumps) = (top, 0., true, 1);
                        fly.jumping = false;
                    }
                }
            }
            // A wall before it, or something over its head.
            let is_solid = |x: f32, y: f32| self.at(fly.feet.x + x, fly.feet.y + y) == '#';
            if is_solid(0.42 + room, 0.42) || is_solid(0.42 + room, 1.2) {
                return Err(tick);
            }
            if fly.up > 0. && is_solid(0., 1.35) {
                fly.up = 0.;
            }
            let (from, to) = (fly.feet.x - 0.3 - room, fly.feet.x + 0.3 + room);
            let is = |letter: char, y: f32| {
                (from.floor() as i32..=to.floor() as i32).any(|x| self.at(x as f32 + 0.5, fly.feet.y + y) == letter)
            };
            let burns = is('~', 0.4 - room) || is('^', 0.12) && fly.feet.y - fly.feet.y.floor() < 0.72;
            if burns || fly.feet.y < self.low as f32 + 2. {
                return Err(tick);
            }
            let (seconds, mut thrown) = ((tick + 1) as f32 * DT, None);
            for (n, (foe, from)) in self.foes.iter().enumerate() {
                if stomped & 1 << n != 0 {
                    continue;
                }
                let wakes = ((from.x - foe.wakes - start) / arc.speed.max(0.1)).max(0.);
                let at = foe.at(*from, foe.since + (seconds - wakes).max(0.));
                let wide = Foe { size: foe.size + Vec2::new(0.05 + room, 0.05 + room / 2.), ..foe.clone() };
                if !wide.touches(at, fly.feet) {
                    continue;
                }
                if fly.up >= 0. || fly.feet.y < at.y + foe.size.y * 0.5 {
                    return Err(tick);
                }
                if foe.touches(at, fly.feet) {
                    stomped |= 1 << n;
                    row = if fly.stands { 1. } else { row + 1. };
                    worth += 3. * row;
                    thrown = Some(2.8);
                }
            }
            let mushroom = self.throws.iter().find(|(at, _)| {
                fly.up < 0.5 && (at.x - fly.feet.x).abs() < 0.75 && (-0.2..0.75).contains(&(fly.feet.y - at.y))
            });
            if let Some(height) = mushroom.map(|(_, height)| *height).or(thrown) {
                (fly.up, fly.stands, fly.jumping, fly.jumps) = (arc.up * (height / arc.height).sqrt(), false, false, 1);
            }
            passed += self.gems[passed..].iter().take_while(|gem| gem.x < fly.feet.x - 0.7).count();
            let around = self.gems.iter().enumerate().skip(passed).take_while(|(_, gem)| gem.x < fly.feet.x + 0.7);
            for (n, gem) in around.take_while(|(n, _)| *n < 64) {
                if taken & 1 << n == 0 && (gem.y - fly.feet.y - 0.7).abs() < 0.95 {
                    taken |= 1 << n;
                    // Those that come first count a little more.
                    worth += 1. - tick as f32 * 0.003;
                }
            }
            safe_for = if fly.stands { safe_for + 1 } else { 0 };
            // It stands again, and there is time to think.
            if tick > after && safe_for > 13 && tick > 40 {
                break;
            }
        }
        Ok((if safe_for == 0 { worth - 2. } else { worth }, passed.saturating_sub(taken.count_ones() as usize)))
    }
}
