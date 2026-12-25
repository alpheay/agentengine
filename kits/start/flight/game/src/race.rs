//! One race: who flies, how those of the computer fly, rings and near misses, laps and places.
use super::course::{self, Course, Way};
use crate::kit::engines::Motor;
use crate::kit::flight::{self, Event, Flight, Wish};
use agentengine_game::math::real;
use agentengine_game::physics::Filter;
use agentengine_game::prelude::*;

pub static RULES: Tuning<Rules> = Tuning::new("assets/rules.toml", include_str!("../assets/rules.toml"));

/// `assets/rules.toml` tells what each of them means.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Rules {
    pub top: f32,
    pub tank: f32,
    pub fill: f32,
    pub perfect: f32,
    pub row: f32,
    pub near: f32,
    pub tail: f32,
    pub middle: f32,
    pub missed: f32,
    pub slower: f32,
    pub classes: Vec<Class>,
}
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Class {
    pub name: String,
    pub about: String,
    pub pace: f32,
    pub rivals: f32,
    pub band: f32,
    pub boosts: f32,
    pub sloppy: f32,
    pub help: f32,
}

/// Somebody who flies: `assets/pilots/*.toml`.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Pilot {
    pub name: String,
    pub order: u32,
    pub prefab: String,
    pub color: Color,
    pub skill: f32,
}

/// Somebody in the race, beside `flight`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Flyer {
    pub pilot: Pilot,
    /// Metres since the start, over all laps, and how many rings are behind it, taken or missed.
    pub way: f32,
    pub next: usize,
    /// Seconds in which it is slower, because it has missed a ring, and seconds without getting on.
    pub slow: f32,
    pub stuck: f32,
    /// When it was over the line for the last time.
    pub done: Option<f64>,
    /// Rings in the middle one after the other, and what counts for the result.
    pub row: u32,
    pub perfect: u32,
    pub missed: u32,
    pub near: u32,
    pub crashes: u32,
    /// Seconds until something close counts again.
    pub calm: f64,
}

pub const GOLD: u32 = 0xffc23dff;
pub const BLUE: u32 = 0x6fd6ffff;
const RED: u32 = 0xff6a62ff;
/// Seconds in which all fly to the start in a row.
pub const BEFORE: f64 = 4.;

#[derive(Clone, Debug, Default, Reflect)]
pub struct Race {
    pub way: Way,
    pub laps: u32,
    pub radius: f32,
    /// Seconds since the start, and when the player began this lap.
    pub clock: f64,
    pub lap_at: f64,
    pub class: usize,
    /// Alone, for as long as one likes.
    pub free: bool,
    pub player: Option<Entity>,
    pub rings: Vec<Entity>,
    /// Everybody, the first in front.
    pub order: Vec<Entity>,
    /// The fastest lap ever on this course, in seconds.
    pub best: Option<f64>,
    /// Large words, their colour, and for how many more seconds.
    pub said: (String, Color, f64),
    /// 1 while the player steers, and 0 a second later: the rings help hands, and do not take their place.
    pub hand: f32,
    /// Seconds in the tail of somebody, up to 0.4, and whether it pulls.
    pub tail: f32,
    pub pulls: bool,
}

impl Race {
    /// Everybody in a row before the start. Behind the title nobody is the player.
    pub fn begin(start: &Start, world: &mut World, class: usize, free: bool, plays: bool) -> Result<Self> {
        let Some((course, own)) = world.first::<Course>().map(|(at, own)| (world.label(at), own.clone())) else {
            return Ok(Self::default());
        };
        let mut race = Self { way: Way::new(&own.points), laps: own.laps, radius: own.ring, ..Self::default() };
        (race.clock, race.class, race.free) = (-BEFORE, class, free);
        let mut pilots: Vec<Pilot> = world.files::<Pilot>().values().cloned().collect();
        pilots.sort_by_key(|pilot| pilot.order);
        pilots.truncate(if free { 1 } else { 8 });
        for (i, pilot) in pilots.into_iter().enumerate() {
            // The player comes last, and sees the others.
            let way = -(BEFORE as f32) * RULES.top * 0.5 - if i == 0 { 26. } else { i as f32 * -4. };
            let player = i == 0 && plays;
            let place = race.way.spot(way, if i == 0 { Vec2::ZERO } else { race.line(&pilot) });
            let entity = start.spawn(world, &pilot.prefab, &pilot.name.to_lowercase(), place)?;
            // The others are heard when they come near. The engine of the player, and the wind, are those of `Flight`.
            let sound = (!player).then(String::new);
            let flight = Flight { player, tank: RULES.tank, fill: RULES.fill, rest: 1., sound, ..Flight::default() };
            world.insert(entity, flight);
            if !player {
                world.insert(entity, Motor { volume: 0.6, range: Some(90.), ..Motor::new("jet", RULES.top * 1.6) });
            }
            world.insert(entity, Flyer { pilot, way, ..Flyer::default() });
            flight::put(world, entity, place, RULES.top * 0.5);
            race.player = race.player.or(player.then_some(entity));
            race.order.push(entity);
        }
        race.rings = (0..own.points.len()).filter_map(|i| world.find(&format!("{course}.ring-{i:02}"))).collect();
        Ok(race)
    }

    pub fn flyer<'a>(&self, world: &'a World) -> Option<&'a Flyer> {
        world.get::<Flyer>(self.player?)
    }
    pub fn is_over(&self, world: &World) -> bool {
        self.flyer(world).is_some_and(|flyer| flyer.done.is_some())
    }
    /// The place of the player, from 1.
    pub fn place(&self) -> usize {
        self.order.iter().position(|who| Some(*who) == self.player).map_or(1, |at| at + 1)
    }
    /// How far it is to the ring that comes after so many.
    pub fn metres(&self, next: usize) -> f32 {
        let n = self.way.rings.len();
        self.way.rings[next % n] + self.way.long * (next / n) as f32
    }

    fn say(&mut self, text: impl Into<String>, color: u32) {
        self.said = (text.into(), Color::hex(color), 1.1);
    }

    /// One tick.
    pub fn step<C>(&mut self, world: &mut World, step: &mut Step<C>, physics: &mut Physics) {
        if step.is_frozen(world) || self.order.is_empty() {
            return;
        }
        self.clock += step.seconds;
        self.said.2 = (self.said.2 - step.seconds).max(0.);
        let flight = self.player.and_then(|who| world.get::<Flight>(who));
        let steers = flight.is_some_and(|flight| flight.wish.turn.length() > 0.2);
        self.hand = if steers { 1. } else { (self.hand - step.seconds as f32).max(0.) };
        for who in self.order.clone() {
            self.fly(world, who, step.seconds);
        }
        course::step(world, self.clock, step.seconds);
        for event in flight::step(world, step, physics) {
            self.feel(world, step, &event);
        }
        step.physics(world, physics);
        for who in self.order.clone() {
            self.count(world, step, who);
        }
        self.look_around(world, step, physics);
        self.follow(world, step);
        let score = |who: &Entity| {
            let flyer = world.get::<Flyer>(*who).expect("a flyer");
            flyer.done.map_or(f64::from(flyer.way), |done| 1e9 - done)
        };
        self.order.sort_by(|a, b| score(b).total_cmp(&score(a)));
    }

    /// How the computer flies, and a bot in place of the player: to the next ring, so far beside its middle. It boosts
    /// where the way is straight.
    pub fn wish(&self, world: &World, who: Entity, line: Vec2, boosts: bool) -> Option<Wish> {
        let (flight, place) = (world.get::<Flight>(who)?, world.get::<Transform>(who)?);
        let flyer = world.get::<Flyer>(who)?;
        let goal = self.way.spot(flyer.way + 18. + flight.now.speed * 0.45, line).position;
        let [near, then] = [15., 90.].map(|ahead| self.way.at(flyer.way + ahead).1);
        let full = flight.now.tank > if flight.now.boosting { 0.1 } else { RULES.tank * 0.45 };
        Some(Wish { boost: boosts && full && near.angle_to(then) < 0.5, ..flight.toward(place, goal) })
    }

    /// How far beside the middle somebody of the computer flies: round and round, and through it at times.
    fn line(&self, pilot: &Pilot) -> Vec2 {
        let turn = self.clock * 0.4 + f64::from(pilot.order) * 2.1;
        let far = f64::from(self.radius * RULES.classes[self.class].sloppy);
        Vec2::new(real::cos(turn) as f32, real::sin(turn * 1.7) as f32) * far
    }

    /// How fast somebody is, and what those of the computer want. The player is flown to the start and home, too.
    fn fly(&self, world: &mut World, who: Entity, seconds: f64) {
        let (class, starts) = (&RULES.classes[self.class], self.clock < 0.);
        let me = self.flyer(world).map(|flyer| flyer.way);
        let Some(flyer) = world.get_mut::<Flyer>(who) else { return };
        flyer.slow = (flyer.slow - seconds as f32).max(0.);
        flyer.calm = (flyer.calm - seconds).max(0.);
        let (own, is_player) = (flyer.clone(), Some(who) == self.player);
        // Home, the player flies on slowly, so that one sees the ship beside the result.
        let slower = match own {
            _ if is_player && own.done.is_some() => 0.4,
            _ if own.slow > 0. => RULES.slower,
            _ => 1.,
        };
        let mut top = RULES.top * class.pace * if starts { 0.5 } else { slower };
        if !is_player && !starts {
            // Whoever is far ahead of the player waits, and whoever is behind hurries.
            let band = me.map_or(0., |me| ((me - own.way) / 90.).clamp(-1., 1.)) * class.band;
            top *= class.rivals + own.pilot.skill + band;
        }
        let boosts = (self.clock * 0.13 + f64::from(own.pilot.order) * 0.3).fract() < class.boosts.into();
        let line = if is_player { Vec2::ZERO } else { self.line(&own.pilot) };
        let wish = self.wish(world, who, line, boosts && !is_player && !starts && own.done.is_none());
        let Some((wish, place)) = wish.zip(world.get::<Transform>(who).copied()) else { return };
        let Some(flight) = world.get_mut::<Flight>(who) else { return };
        flight.top = Some(top);
        if !is_player || starts || own.done.is_some() {
            flight.wish = wish;
            return;
        }
        // The rings pull whoever steers a little, more in the class for beginners. Without a hand it flies straight on.
        let next = self.way.at(self.metres(own.next)).0;
        let far = (next - place.position).length();
        if far > 14. && place.forward().angle_to(next - place.position) < 0.6 {
            let turn = flight.toward(&place, next).turn;
            let pull = f64::from(class.help * self.hand) * 26. * seconds * (1.4 - far / 160.).clamp(0.25, 1.);
            // Never against the hand.
            let along = |pull: f32, hand: f32| if pull * hand < 0. { 0. } else { pull };
            let hand = flight.wish.turn;
            flight.wish.look += Vec2::new(along(turn.x, hand.x), along(turn.y, hand.y)) * pull;
        }
    }

    /// Rings, blows and boosts.
    fn feel<C>(&mut self, world: &mut World, step: &mut Step<C>, event: &Event) {
        match *event {
            Event::Passed { flyer: who, ring } => {
                let (at, place) = (world.global(who).origin, world.global(ring));
                let Some(flyer) = world.get_mut::<Flyer>(who) else { return };
                if self.rings.get(flyer.next % self.rings.len()) != Some(&ring) || self.clock < -0.5 {
                    return;
                }
                flyer.next += 1;
                let beside = (at - place.origin).slide(place.basis.z()).length() as f32;
                let good = beside < self.radius * RULES.middle;
                flyer.row = if good { flyer.row + 1 } else { 0 };
                flyer.perfect += u32::from(good);
                let row = flyer.row;
                if let Some(flight) = world.get_mut::<Flight>(who).filter(|_| good) {
                    flight.refill(RULES.perfect + RULES.row * row.min(6) as f32);
                    flight.push(0.25);
                }
                if Some(who) != self.player {
                } else if good {
                    let sound = step.sound("gem", ());
                    (sound.volume, sound.pitch) = (0.9, 0.9 + 0.07 * row.min(9) as f32);
                    step.effect(world, "sky/perfect", at);
                    step.rumble(0.3, 0.1);
                    self.say(if row > 1 { format!("Perfect x{row}") } else { "Perfect".into() }, GOLD);
                } else {
                    step.sound("coin", ()).volume = 0.7;
                    step.effect(world, "sky/ring", at);
                }
            }
            Event::Bumped { flyer: who, speed, at, .. } => {
                let Some(flyer) = world.get_mut::<Flyer>(who) else { return };
                flyer.calm = 1.2;
                if speed > 14. {
                    (flyer.row, flyer.crashes) = (0, flyer.crashes + 1);
                    step.sound("crash", at);
                    if Some(who) == self.player {
                        step.freeze(world, 4);
                    }
                }
            }
            Event::Boosted { flyer: who } if Some(who) == self.player => {
                step.sound("boost", ()).volume = 0.6;
                step.punch(world, -0.04);
                step.rumble(0.5, 0.25);
            }
            _ => {}
        }
    }

    /// How far somebody is, which rings they have missed, their laps, and whether they need help.
    fn count<C>(&mut self, world: &mut World, step: &mut Step<C>, who: Entity) {
        let (at, me) = (world.global(who).origin, Some(who) == self.player);
        let speed = world.get::<Flight>(who).map_or(0., |flight| flight.now.speed);
        let Some(flyer) = world.get_mut::<Flyer>(who) else { return };
        let was = flyer.way;
        flyer.way = self.way.follow(at, was);
        let missed = flyer.way > self.metres(flyer.next) + 9. && flyer.done.is_none();
        if missed {
            (flyer.next, flyer.missed) = (flyer.next + 1, flyer.missed + 1);
            (flyer.row, flyer.slow) = (0, RULES.missed);
        }
        let [before, laps] = [was, flyer.way].map(|way| (way / self.way.long).floor());
        let around = before >= 0. && laps > before && flyer.done.is_none();
        flyer.done = flyer.done.or((around && !self.free && laps >= self.laps as f32).then_some(self.clock));
        // Whoever hangs on a rock, or has lost the way, is put back onto it.
        let far = (at - self.way.at(flyer.way).0).length();
        let lost = self.clock > 1. && (speed < 11. || far > 110. || flyer.way < was - 0.05);
        flyer.stuck = if lost { flyer.stuck + step.seconds as f32 } else { 0. };
        if flyer.stuck > if speed < 11. { 0.7 } else { 1.6 } {
            (flyer.stuck, flyer.row, flyer.calm) = (0., 0, 1.5);
            let place = self.way.spot(flyer.way, Vec2::ZERO);
            flight::put(world, who, place, RULES.top * 0.6);
            step.cut(who);
            if me {
                step.sound("mystery", ());
                self.say("Back on course", BLUE);
            }
        }
        if me && missed {
            step.sound("refuse", ());
            self.say("Missed", RED);
        }
        if me && around {
            self.lapped(step, laps as u32 + 1);
        }
    }

    /// Rocks and others that were close and did not touch are worth something, and are heard.
    fn look_around<C>(&mut self, world: &mut World, step: &mut Step<C>, physics: &Physics) {
        let Some(player) = self.player.filter(|_| self.clock > 4. && !self.is_over(world)) else { return };
        let Some(place) = world.get::<Transform>(player).copied() else { return };
        let Some(near) = physics.closest(place.position, 6.2, &Filter::all().without(player)) else { return };
        let Some(flyer) = world.get_mut::<Flyer>(player) else { return };
        // It has to be beside and not ahead, or nobody knows yet how it ends.
        if flyer.calm > 0. || (near.point - place.position).dot(place.forward()) > 1.5 {
            return;
        }
        (flyer.calm, flyer.near) = (1.1, flyer.near + 1);
        if let Some(flight) = world.get_mut::<Flight>(player) {
            flight.refill(RULES.near);
        }
        let sound = step.sound("whoosh", near.point);
        (sound.volume, sound.pitch) = (0.9, 0.8);
        self.say("Close!", BLUE);
    }

    /// In the tail of somebody the air pulls along, and fills the boost.
    fn follow<C>(&mut self, world: &mut World, step: &mut Step<C>) {
        let Some(player) = self.player.filter(|_| self.clock > 0. && !self.is_over(world)) else { return };
        let Some(place) = world.get::<Transform>(player).copied() else { return };
        let seconds = step.seconds as f32;
        let is_behind = self.order.iter().filter(|who| **who != player).any(|who| {
            let way = world.global(*who).origin - place.position;
            (6. ..80.).contains(&way.length()) && place.forward().angle_to(way) < 0.35
        });
        self.tail = (self.tail + if is_behind { seconds } else { seconds * -0.5 }).clamp(0., 0.4);
        if self.tail == 0. {
            self.pulls = false;
        } else if self.tail == 0.4 && !self.pulls {
            self.pulls = true;
            let sound = step.sound("whoosh", ());
            (sound.volume, sound.pitch) = (0.5, 1.4);
        }
        if let Some(flight) = world.get_mut::<Flight>(player).filter(|_| self.pulls && is_behind) {
            flight.refill(RULES.tail * seconds);
        }
    }

    /// How far behind the player the others are at the end, in seconds. Those who still fly are guessed.
    pub fn gaps(&self, world: &World) -> String {
        let goal = self.way.long * self.laps as f32;
        let end = |flyer: &Flyer| flyer.done.unwrap_or(self.clock * f64::from(goal / flyer.way.max(1.)));
        let mine = self.flyer(world).map_or(0., end);
        let others = self.order.iter().filter(|who| Some(**who) != self.player);
        let told = others.filter_map(|who| world.get::<Flyer>(*who));
        told.map(|flyer| format!("{} {:+.1} s", flyer.pilot.name, end(flyer) - mine)).collect::<Vec<_>>().join("   ")
    }

    /// The player is around. The best lap is kept, for each course on its own.
    fn lapped<C>(&mut self, step: &mut Step<C>, lap: u32) {
        let seconds = self.clock - std::mem::replace(&mut self.lap_at, self.clock);
        let best = self.best.is_none_or(|best| seconds < best);
        if best {
            self.best = Some(seconds);
            step.keep(&self.key(), self.best);
        }
        step.sound(if best { "level-up" } else { "confirm" }, ());
        let words = if best { "Best lap" } else { "Lap" };
        let last = !self.free && lap == self.laps;
        self.say(if last { "Last lap!".into() } else { format!("{words} {seconds:.2}") }, GOLD);
    }
    pub fn key(&self) -> String {
        format!("lap-{:.0}", self.way.long)
    }
}
