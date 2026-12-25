//! One race: who stands on the grid, the lights, laps and places, the ghost of the best lap, and the points of the cup.
use super::course::{self, Course};
use crate::kit::car::{Car, Wish};
use crate::kit::driver::{Driver, Racer};
use crate::kit::engines::Motor;
use crate::kit::track::Track;
use agentengine_game::math::real;
use agentengine_game::prelude::*;

/// `assets/rules.toml`: classes, tracks and points.
pub static RULES: Tuning<Rules> = Tuning::new("assets/rules.toml", include_str!("../assets/rules.toml"));

#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Rules {
    pub tracks: Vec<Place>,
    pub points: Vec<u32>,
    #[reflect(min = 1)]
    pub grid: u32,
    pub coins: u32,
    #[reflect(min = 0, max = 0.1)]
    pub coin_speed: f32,
    pub coin_loss: u32,
    pub drift: [f32; 3],
    #[reflect(min = 0.1)]
    pub dial: f32,
    pub classes: Vec<Class>,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Place {
    pub scene: String,
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Class {
    pub name: String,
    pub text: String,
    pub color: Color,
    #[reflect(min = 0.3, max = 2)]
    pub speed: f32,
    #[reflect(min = 0.3, max = 1.1)]
    pub skill: f32,
    #[reflect(min = 0, max = 0.3)]
    pub spread: f32,
    #[reflect(min = 0, max = 0.3)]
    pub band: f32,
    #[reflect(min = 0, max = 1)]
    pub help: f32,
    #[reflect(min = 1)]
    pub mistakes: f64,
    #[reflect(min = 0, max = 1)]
    pub start: f64,
    #[reflect(min = 0.5)]
    pub items: f64,
}

/// Somebody who races: `assets/pilots/*.toml`. The first of them there tells what each line means.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Pilot {
    pub name: String,
    pub text: String,
    pub order: u32,
    pub prefab: String,
    pub color: Color,
    pub motor: String,
    #[reflect(min = 0.5, max = 1.5)]
    pub top: f32,
    #[reflect(min = 0.3, max = 2)]
    pub pull: f32,
    #[reflect(min = 0.5, max = 1.5)]
    pub grip: f32,
    #[reflect(min = 0, max = 3)]
    pub drift: f32,
    #[reflect(min = 0.3, max = 2)]
    pub rough: f32,
    #[reflect(min = 50)]
    pub mass: f32,
    #[reflect(min = -0.3, max = 0.3)]
    pub skill: f32,
    #[reflect(min = -1, max = 1)]
    pub lane: f32,
}

impl Default for Pilot {
    fn default() -> Self {
        Self {
            name: "Somebody".into(),
            text: String::new(),
            order: 0,
            prefab: "car/kart".into(),
            color: Color::WHITE,
            motor: "kart".into(),
            top: 1.,
            pull: 1.,
            grip: 1.,
            drift: 1.,
            rough: 1.,
            mass: 500.,
            skill: 0.,
            lane: 0.,
        }
    }
}

/// All who can be chosen in the garage, in their order, and then the others.
pub fn pilots(world: &World) -> Vec<(String, Pilot)> {
    let files = world.files::<Pilot>();
    let mut all: Vec<(String, Pilot)> = files.iter().map(|(key, own)| (key.clone(), own.clone())).collect();
    all.sort_by_key(|(key, own)| (own.order == 0, own.order, key.clone()));
    all
}

/// What is played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Mode {
    #[default]
    Cup,
    /// Alone against the ghost of the best lap.
    Trial,
    /// Alone, for as long as one likes.
    Practice,
}

/// Somebody on the road, beside `car` and `racer`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Entrant {
    /// The name of a file in `assets/pilots`.
    pub pilot: String,
    /// The highest speed without coins and without waiting for anybody.
    pub top: f32,
    pub coins: u32,
    pub item: Option<super::items::Item>,
    /// Seconds: until a driver of the computer uses it, for how long it still spins after a hit, and how long the
    /// bubble lasts.
    pub waits: f64,
    pub spins: f64,
    pub bubble: f64,
    /// Seconds after a hit in which no other one counts.
    pub shaken: f64,
    /// How well somebody of the computer is at it today, added to their skill.
    pub form: f32,
    /// Seconds that a driver of the computer needs to see the green light. 0 is a perfect start.
    pub late: f64,
    /// Seconds until the next mistake, for how long this one lasts, and what it is.
    pub calm: f64,
    pub slips: f64,
    pub slip: super::rivals::Slip,
    /// Seconds that it needs help, see `rescue`.
    pub stuck: f32,
    /// When it has crossed the line for the last time, in seconds since the start.
    pub done: Option<f64>,
}

/// Seconds of the flight over the grid, and of the lights.
pub const FLIGHT: f64 = 4.2;
pub const LIGHTS: f64 = 3.;

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Race {
    /// There is a track, and somebody on it.
    pub on: bool,
    /// Seconds since the lights went out, below 0 before that.
    pub clock: f64,
    pub laps: u32,
    /// Of a lap, in metres.
    pub long: f32,
    /// At which moment of the clock the player gave gas for the first time.
    pub gas: Option<f64>,
    /// Everybody in the order of the finish, once the player is there.
    pub results: Vec<Placed>,
    /// What the player has driven in this lap, for the ghost, and the best lap ever.
    pub trace: Vec<[f32; 4]>,
    pub ghost: Option<Ghost>,
    /// The last lap, and whether it was the best of all.
    pub lap: Option<(f32, bool)>,
    /// Seconds that the wheels still spin after a start that came too soon.
    pub stall: f64,
    /// How good the drift of the player was in the last tick, to hear when it gets better.
    pub level: u32,
    /// How often somebody had to be put back on the road.
    pub backs: u32,
    /// What the player is told in this tick.
    pub told: String,
}
/// The third light, in seconds before the start, and what it costs to be sooner.
const PERFECT: f64 = 1.05;
const STALL: f64 = 0.8;

/// One line of the result.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Placed {
    pub pilot: String,
    pub seconds: f64,
    pub points: u32,
    pub player: bool,
}

/// The best lap of a player on a track in a class.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Ghost {
    pub pilot: String,
    pub seconds: f32,
    /// Place and direction in degrees, ten times a second.
    pub way: Vec<[f32; 4]>,
}
/// Ticks from one place of a ghost to the next.
const EVERY: u64 = 6;
/// Three minutes. Whoever takes longer has stopped to look at the view.
const MOST: usize = 1800;

impl Race {
    /// Put everybody on the grid. `order` are their names from the first place to the last.
    pub fn begin(
        start: &Start,
        world: &mut World,
        order: &[String],
        me: Option<&str>,
        class: usize,
        random: &mut Random,
    ) -> Result<Self> {
        let Some(course) = world.first::<Course>().map(|(_, course)| course.clone()) else {
            return Ok(Self::default());
        };
        let class = &RULES.classes[class.min(RULES.classes.len() - 1)];
        // Today's form: from the best to the worst, and nobody knows before who that is.
        let mut forms: Vec<f32> = (0..order.len()).map(|i| i as f32 / (order.len().max(2) - 1) as f32 - 0.5).collect();
        for i in (1..forms.len()).rev() {
            forms.swap(i, random.whole(0, i as i64) as usize);
        }
        for (i, pilot) in order.iter().enumerate() {
            // Along the road, which may turn before the line.
            let spot = Track::grid(i);
            let mut at = on_road(world, -spot.z, spot.x).unwrap_or_default();
            at.position.y += spot.y;
            let player = me == Some(pilot.as_str());
            let late = if random.chance(class.start) { 0. } else { random.range(0.05, 0.45) };
            let calm = random.range(0.8, 1.6) * class.mistakes;
            let form = forms[i] * class.spread;
            let entrant = Entrant { pilot: pilot.clone(), form, late, calm, ..Entrant::default() };
            enter(start, world, entrant, at, player, class, course.grip)?;
        }
        let mut long = 0.;
        let points = course.points();
        for i in 0..points.len() {
            long += (points[(i + 1) % points.len()] - points[i]).length() as f32;
        }
        Ok(Self { on: true, clock: -(FLIGHT + LIGHTS), laps: course.laps, long, ..Self::default() })
    }

    pub fn is_running(&self) -> bool {
        self.on && self.clock >= 0.
    }
    pub fn is_over(&self) -> bool {
        !self.results.is_empty()
    }

    /// Go straight to the lights.
    pub fn skip(&mut self) {
        if self.on && self.clock < -LIGHTS - 0.8 {
            self.clock = -LIGHTS - 0.8;
        }
    }

    /// Until the lights go out nobody drives. Who gives gas at the third light starts with a boost, and whoever does it
    /// sooner has wheels that spin.
    pub fn start<C>(&mut self, world: &mut World, step: &mut Step<C>, player: Entity) {
        let Some(car) = world.get_mut::<Car>(player) else { return };
        if self.clock < 0. {
            if car.wish.gas <= 0. {
                self.gas = None;
            } else if self.gas.is_none() && self.clock > -LIGHTS {
                self.gas = Some(self.clock);
            }
            // The engine is heard, but the brake holds.
            car.wish = Wish { gas: 0.01, drift: true, ..Wish::default() };
        } else if let Some(gas) = self.gas.take().filter(|_| self.clock < 0.1) {
            if gas >= -PERFECT {
                car.boost(1.3);
                step.sound("boost", ());
                step.punch(world, 0.12);
                self.told = "Perfect start!".into();
            } else {
                self.stall = STALL;
                let at = world.global(player).origin;
                step.effect_for(world, "car/smoke", at, 0.8);
                self.told = "Too soon!".into();
            }
        } else if self.stall > 0. {
            self.stall -= step.seconds;
            car.wish.gas = 0.12;
        }
    }

    /// The player has done a lap. The best one becomes the ghost.
    pub fn lapped<C>(&mut self, step: &mut Step<C>, seconds: f32, pilot: &str, name: &str) {
        let best = self.ghost.as_ref().is_none_or(|ghost| seconds < ghost.seconds);
        self.lap = Some((seconds, best));
        let way = std::mem::take(&mut self.trace);
        if best && !way.is_empty() {
            let ghost = Ghost { pilot: pilot.into(), seconds, way };
            step.keep(name, ghost.clone());
            self.ghost = Some(ghost);
        }
    }

    /// Where the player is among all, from 1.
    pub fn place(&self) -> usize {
        self.results.iter().position(|line| line.player).map_or(self.results.len().max(1), |at| at + 1)
    }

    /// Seconds since the player is over the line.
    pub fn after(&self) -> f64 {
        self.results.iter().find(|line| line.player).map_or(0., |line| self.clock - line.seconds)
    }
    /// The best lap of this race.
    pub fn best(&self, racer: Option<&Racer>) -> Option<f32> {
        racer?.times.iter().take(self.laps as usize).copied().min_by(f32::total_cmp)
    }

    /// Everybody in their order, the first in front: those who are done by their time, the others by their way.
    pub fn order(world: &World) -> Vec<Entity> {
        let mut all: Vec<(Entity, f64)> = world
            .all::<Racer>()
            .map(|(entity, racer)| {
                let done = world.get::<Entrant>(entity).and_then(|own| own.done);
                (entity, done.map_or(f64::from(racer.way), |done| 1e9 - done))
            })
            .collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        all.into_iter().map(|(entity, _)| entity).collect()
    }

    /// The lines of the result. Who is still on the way gets the time that they would need.
    pub fn finish(&mut self, world: &World) {
        let whole = f64::from(self.laps as f32 * self.long);
        let mut all: Vec<Placed> = Self::order(world)
            .into_iter()
            .filter_map(|entity| {
                let (own, racer) = (world.get::<Entrant>(entity)?, world.get::<Racer>(entity)?);
                let share = (f64::from(racer.way) / whole).clamp(0.2, 1.);
                let seconds = own.done.unwrap_or(self.clock.max(1.) / share);
                let player = world.get::<Car>(entity).is_some_and(|car| car.player);
                Some(Placed { pilot: own.pilot.clone(), seconds, points: 0, player })
            })
            .collect();
        all.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
        for (i, line) in all.iter_mut().enumerate() {
            line.points = RULES.points.get(i).copied().unwrap_or(0);
        }
        self.results = all;
    }

    /// The best lap of an earlier race comes onto the road.
    pub fn haunted<C>(&self, world: &mut World, step: &mut Step<C>, mode: Mode) {
        let Some(ghost) = self.ghost.as_ref().filter(|_| self.on && mode != Mode::Cup) else { return };
        let prefab = world.files::<Pilot>().get(&ghost.pilot).map_or("car/kart".into(), |own| own.prefab.clone());
        if let Some(entity) = step.spawn(world, &prefab, "ghost", Vec3::new(0., -50., 0.)) {
            world.remove::<Body>(entity);
            world.remove::<Collider>(entity);
            world.remove::<Car>(entity);
            fade(world, entity);
        }
    }

    /// Keep where the player is, and let the ghost drive beside them.
    pub fn haunt<C>(&mut self, world: &mut World, step: &Step<C>, player: Entity) {
        let Some(time) = world.get::<Racer>(player).filter(|racer| racer.way >= 0.).map(|racer| racer.time) else {
            return;
        };
        let place = world.global(player);
        if step.tick.0.is_multiple_of(EVERY) && self.trace.len() < MOST {
            let ahead = -place.basis.z();
            let turn = real::atan2(-ahead.x(), -ahead.z()).to_degrees() as f32;
            self.trace.push([place.origin.x, place.origin.y, place.origin.z, turn]);
        }
        let (Some(ghost), Some(entity)) = (&self.ghost, world.find("ghost")) else { return };
        let part = f64::from(time) / (EVERY as f64 * step.seconds);
        let (i, part) = (part.floor() as usize, part.fract());
        let (Some(a), Some(b)) = (ghost.way.get(i), ghost.way.get(i + 1)) else { return };
        let [from, to] = [a, b].map(|at| Vec3::new(at[0], at[1], at[2]));
        let turn = f64::from(agentengine_game::math::scalar::single::wrapf(b[3] - a[3], -180., 180.));
        if let Some(own) = world.get_mut::<Transform>(entity) {
            own.position = from.lerp(to, part);
            own.rotation = Quat::from_axis_angle(Vec3::UP, (f64::from(a[3]) + turn * part).to_radians());
        }
    }
}

/// Who stands where. In the first race of a cup the player has the place of `assets/rules.toml`, and later the one who
/// leads starts last.
pub fn grid(world: &World, me: Option<&str>, cup: &[super::state::Score]) -> Vec<String> {
    if !cup.is_empty() {
        return cup.iter().rev().map(|score| score.pilot.clone()).collect();
    }
    let mut all: Vec<String> = pilots(world).into_iter().map(|(key, _)| key).collect();
    if let Some(me) = me {
        all.retain(|key| key != me);
        all.insert((RULES.grid as usize - 1).min(all.len()), me.into());
    }
    all
}

/// One more on the road.
fn enter(
    start: &Start,
    world: &mut World,
    entrant: Entrant,
    at: Transform,
    player: bool,
    class: &Class,
    grip: f32,
) -> Result<Entity> {
    let own = world.files::<Pilot>().get(&entrant.pilot).cloned().unwrap_or_default();
    let usual = Car::default();
    let speed = class.speed;
    let car = Car {
        player,
        top: usual.top * speed * own.top,
        // A faster class is the same race in less time. So whatever is in metres per second squared grows with the square.
        pull: usual.pull * speed * speed * own.pull,
        brake: usual.brake * speed * speed,
        grip: usual.grip * speed * speed * own.grip * grip,
        gravity: usual.gravity * speed * speed,
        drift_levels: RULES.drift.map(|seconds| seconds / speed),
        boosts: usual.boosts.map(|seconds| seconds * own.drift),
        slow: usual.slow.iter().map(|(name, share)| (name.clone(), (share * own.rough).min(1.))).collect(),
        // `sound/engines` is heard in place of it.
        engine: String::new(),
        ..usual
    };
    let entity = start.spawn(world, &own.prefab, &entrant.pilot, at)?;
    let entrant = Entrant { top: car.top, ..entrant };
    let gears = if own.motor == "kart" { 3 } else { 5 };
    let volume = if player { 0.55 } else { 0.7 };
    world.insert(entity, Motor { gears, volume, range: Some(55.), ..Motor::new(&own.motor, car.top) });
    world.insert(entity, car);
    world.insert(entity, entrant);
    world.insert(entity, Racer::default());
    if let Some(body) = world.get_mut::<Body>(entity) {
        body.mass = own.mass;
    }
    if !player {
        // `rivals::step` tells it how well to drive, in each tick.
        world.insert(entity, Driver::default());
    }
    Ok(entity)
}

/// The car of the player.
pub fn player(world: &World) -> Option<Entity> {
    world.all::<Car>().find(|(_, car)| car.player).map(|(entity, _)| entity)
}

/// By how much a place on the road, so many metres ahead, is beside the way that a car goes: radians, to the right.
pub fn ahead(world: &World, car: Entity, metres: f32) -> f32 {
    let Some(way) = world.get::<Racer>(car).map(|racer| racer.way) else { return 0. };
    let (Some(to), own) = (on_road(world, way + metres, 0.), world.global(car)) else { return 0. };
    let to = to.position - own.origin;
    let goes = world.get::<Body>(car).map_or(Vec3::ZERO, |body| body.velocity.slide(Vec3::UP));
    let nose = if goes.length() > 3. { goes } else { -own.basis.z() };
    real::atan2(to.dot(nose.cross(Vec3::UP)), to.dot(nose)) as f32
}

/// How narrow the road turns there: 1 / the radius in metres, and above 0 to the right.
pub fn bend(world: &World, way: f32) -> f32 {
    let (Some(from), Some(to)) = (on_road(world, way - 6., 0.), on_road(world, way + 6., 0.)) else { return 0. };
    let [from, to] = [from, to].map(|place| place.forward().slide(Vec3::UP));
    real::atan2(-from.cross(to).y(), from.dot(to)) as f32 / 12.
}

/// The road for the player: in slow classes the wheel turns by itself a little where the road ends, by the share `help`
/// of `assets/rules.toml`.
pub fn help(world: &mut World, player: Entity, share: f32) {
    let (Some(racer), Some(car)) = (world.get::<Racer>(player), world.get::<Car>(player)) else { return };
    let lost = racer.beside.abs() > 6. || racer.wrong > 0.4;
    let edge = ((racer.beside.abs() - 1.6) / 2.4).clamp(0., 1.) * share;
    let speed = car.now.speed;
    let steer = if edge > 0. && speed > 4. && !car.wish.drift {
        (ahead(world, player, 5. + speed * 0.5) * 2.4).clamp(-1., 1.)
    } else {
        car.wish.steer
    };
    if let Some(car) = world.get_mut::<Car>(player) {
        car.wish.steer += (steer - car.wish.steer) * edge;
        // Nobody wants that at full speed on the road.
        car.wish.back &= speed < 8. || lost;
    }
}

/// Whoever cannot help themselves comes back onto the road: soon after a fall from it or into the water, the player also
/// from a wall and from the land behind the barriers. The water is the entity `sea` of a scene.
pub fn rescue<C>(world: &mut World, step: &mut Step<C>) {
    const STUCK: f32 = 1.6;
    let water = world.find("sea").map(|sea| world.global(sea).origin.y);
    for entity in world.having::<&Entrant>() {
        let (Some(racer), Some(car)) = (world.get::<Racer>(entity), world.get::<Car>(entity)) else { continue };
        let (beside, speed, at) = (racer.beside.abs(), car.now.speed.abs(), world.global(entity).origin);
        let wet = water.filter(|water| beside > 5. && at.y < *water - 0.3);
        let fallen = beside > 5. && on_road(world, racer.way, 0.).is_some_and(|road| at.y < road.position.y - 3.5);
        let waits = if wet.is_some() || fallen {
            2.
        } else if !car.player || speed > 5. && beside < 10. {
            0.
        } else if speed < 1.5 && car.wish.gas > 0.5 && car.now.wheels > 0 {
            1.
        } else if beside > 6. && speed < 5. {
            0.7
        } else if beside > 10. {
            0.16
        } else {
            0.
        };
        let Some(own) = world.get_mut::<Entrant>(entity) else { continue };
        let first = own.stuck == 0.;
        own.stuck = if waits > 0. { own.stuck + step.seconds as f32 * waits } else { 0. };
        let back = own.stuck > STUCK;
        if back {
            own.stuck = 0.;
            if let Some(car) = world.get_mut::<Car>(entity) {
                car.wish.back = true;
            }
        } else if let Some(high) = wet.filter(|_| first) {
            let at = Vec3::new(at.x, high, at.z);
            step.effect(world, "splash", at);
            step.sound("splash", at);
        }
    }
}

/// Where somebody is on the road, for things that roll along it: metres from the start and to the right.
pub fn on_road(world: &World, way: f32, beside: f32) -> Option<Transform> {
    let (entity, course) = world.first::<Course>()?;
    let (at, ahead) = course::at(&course.points(), way);
    let place = world.global(entity).origin + at + ahead.cross(Vec3::UP).normalized() * f64::from(beside);
    Some(Transform::at(place).look_at(place + ahead))
}

/// `move/car` puts a car back where it was a moment ago, which may be under a bridge. Here it is always the road, a little
/// before the place where it was lost, and where nobody else is.
pub fn put_back(world: &mut World, car: Entity) {
    let Some(way) = world.get::<Racer>(car).map(|racer| racer.way) else { return };
    let others: Vec<Vec3> =
        world.all::<Racer>().filter(|(other, _)| *other != car).map(|(other, _)| world.global(other).origin).collect();
    let mut spots = (1..8).filter_map(|i| on_road(world, way - 7. * i as f32, 0.));
    let free = |spot: &Transform| others.iter().all(|other| (*other - spot.position).length() > 5.);
    if let Some(mut spot) = spots.find(free) {
        spot.position.y += 0.5;
        world.insert(car, spot);
    }
}

pub fn types(types: &mut Types) {
    types.files::<Pilot>("pilots").add::<Entrant>().add_maker::<Course>();
}

/// It is made of blue light, and throws no shadow.
fn fade(world: &mut World, entity: Entity) {
    for part in world.children(entity).to_vec() {
        fade(world, part);
    }
    if world.has::<Mesh>(entity) {
        let (color, emission) = (Color::hex(0x7fd0ff50), Color::hex(0x2f7fc8ff));
        let light = Material { color, emission, finish: Finish::Glass, shadow: false, ..Material::default() };
        world.insert(entity, light);
    }
}
