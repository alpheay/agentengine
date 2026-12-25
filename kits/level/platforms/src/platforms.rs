//! Islands to jump on, drawn as text, and what a game with jumps needs on them: platforms that move or fall, springs,
//! saws, coins, flags, and a player who comes back to the last flag.
//!
//! [`Island`] makes its parts when a scene is loaded. All the others are moved by [`step`].
use super::health::{self, Blow, Health, Hit};
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::world::{Maker, Parts, Spot};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub fn types(types: &mut Types) {
    types.add_maker::<Island>();
    types.add::<Glides>();
    types.add::<Falls>();
    types.add::<Springs>();
    types.add::<Spins>();
    types.add::<Swings>();
    types.add::<Prize>();
    types.add::<Flag>();
    types.add::<Jumper>();
}

/// How wide a cell of an island is, and how high a step, in metres.
pub const CELL: f32 = 2.;
pub const STEP: f32 = 1.;
/// More letters are a mistake.
const MOST: usize = 4096;

/// Ground with edges, drawn as text: one letter is a cell of 2 x 2 metres.
///
/// A number is ground, so many metres high. `^ v < >` is a slope that rises by one metre in that direction, and several
/// in a row go on rising. A space, `.` or `-` is nothing.
///
/// The lower left corner of the map is at the entity, the right is +X, and the first row is the one that is furthest
/// away, -Z, as for `at = { letter = "@", rows = "$map", step = 2 }`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Island {
    pub rows: String,
    /// What stands on it, as a second map over the first one: a letter in the same row and column. Known are `c` coin,
    /// `g` gem, `*` star, `h` heart, `s` spring, `x` spikes, `o` saw, `b` crate, `f` flag, `F` the goal, `n` cloud.
    /// Over nothing it hangs as high as the nearest ground. `@` and `.` are free.
    pub things: String,
    /// What other letters of `things` mean: `t = "nature/oak-small"`, or all that a scene could say of it, such as
    /// `m = { prefab = "platforms/platform", glides.stops = [[8, 0, 0]] }`. There `at` counts from its cell, and with
    /// `high = 3` it is so many metres above the entity, whatever ground is there or beside it.
    pub legend: BTreeMap<String, Value>,
    /// `grass`, `sand`, `snow` or `candy`, or a picture of your own in `textures/platforms/`.
    pub kind: String,
    /// What steps sound like. Without it the `kind` says it.
    pub surface: String,
    /// How many metres of earth are below 0.
    #[reflect(min = 1, max = 40)]
    pub deep: u32,
    /// Stones hang below it, as below an island that floats. Without them it can stand on something.
    pub hangs: bool,
    /// How much of the ground has some grass, a flower or stones, from 0 to 1.
    #[reflect(min = 0, max = 1)]
    pub deco: f32,
    /// Another number, other flowers.
    pub seed: u64,
}

impl Default for Island {
    fn default() -> Self {
        Self {
            rows: String::new(),
            things: String::new(),
            legend: BTreeMap::new(),
            kind: "grass".into(),
            surface: String::new(),
            deep: 1,
            hangs: true,
            deco: 0.4,
            seed: 1,
        }
    }
}

/// It goes to other places and back, and takes along whoever stands on it. It needs `body.kind = "kinematic"`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Glides {
    /// Where it goes one after another, seen from its place in the scene, along its own axes, in metres.
    pub stops: Vec<Vec3>,
    /// Metres per second between two stops, on average. It starts and stops softly.
    #[reflect(min = 0.01)]
    pub speed: f32,
    /// Seconds at each stop.
    #[reflect(min = 0)]
    pub wait: f32,
    /// From the last stop it goes straight to its first place, in place of the same way back.
    pub round: bool,
    /// It waits at its first place until somebody stands on it.
    pub called: bool,
    /// It begins so many seconds later than others.
    #[reflect(min = 0)]
    pub later: f32,
    /// Ticks on its way.
    #[reflect(memory)]
    pub ticks: u64,
    #[reflect(memory)]
    pub home: Option<Transform>,
}

impl Default for Glides {
    fn default() -> Self {
        Self { stops: Vec::new(), speed: 2.5, wait: 0.6, round: false, called: false, later: 0., ticks: 0, home: None }
    }
}

/// It trembles and falls when somebody stands on it, and is back after a while. It needs `body.kind = "kinematic"`.
/// What trembles is its part `figure`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Falls {
    /// How many seconds it holds.
    #[reflect(min = 0)]
    pub after: f32,
    /// Seconds from the first step on it until it is back. 0 does not come back.
    #[reflect(min = 0)]
    pub back: f32,
    /// Ticks since somebody stood on it.
    #[reflect(memory)]
    pub ticks: u64,
    #[reflect(memory)]
    pub home: Option<Transform>,
}

impl Default for Falls {
    fn default() -> Self {
        Self { after: 0.7, back: 4., ticks: 0, home: None }
    }
}

/// It throws up everybody with a `character` who stands on it. Its part `top` is pressed down and jumps up.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Springs {
    /// How high it throws them, in metres, however heavy they fall.
    #[reflect(min = 0)]
    pub height: f32,
    pub sound: String,
    /// Seconds since it has thrown somebody.
    #[reflect(memory)]
    pub since: f32,
    /// Who flies, and to what height in the world.
    #[reflect(memory)]
    pub thrown: Vec<(Entity, f32)>,
}

impl Default for Springs {
    fn default() -> Self {
        Self { height: 4.5, sound: "jump".into(), since: 9., thrown: Vec::new() }
    }
}

/// It turns without an end.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Spins {
    /// Degrees per second about its own axes. `[0, 0, 360]` is once around in a second.
    pub by: Vec3,
    #[reflect(memory)]
    pub ticks: u64,
    #[reflect(memory)]
    pub home: Option<Quat>,
}

/// It swings to and fro about its own Z, as a pendulum that hangs from its origin.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Swings {
    /// How far to each side, in degrees.
    pub angle: f32,
    /// How long it takes until it is here again.
    #[reflect(min = 0.05)]
    pub seconds: f32,
    /// It is so many seconds behind others.
    pub later: f32,
    #[reflect(memory)]
    pub ticks: u64,
    #[reflect(memory)]
    pub home: Option<Quat>,
}

impl Default for Swings {
    fn default() -> Self {
        Self { angle: 50., seconds: 3., later: 0., ticks: 0, home: None }
    }
}

/// Something that a [`Jumper`] takes by coming near. It turns and floats, flies up and is gone.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Prize {
    /// What the jumper has more of then: `coin`.
    pub kind: String,
    pub worth: u32,
    /// How near somebody has to come, in metres.
    #[reflect(min = 0)]
    pub reach: f32,
    pub sound: String,
    /// Degrees per second.
    pub turns: f32,
    /// How far it floats up and down, in metres.
    #[reflect(min = 0)]
    pub floats: f32,
    /// It is back after so many seconds. 0 does not come back.
    #[reflect(min = 0)]
    pub again: f32,
    /// Ticks since it was taken.
    #[reflect(memory)]
    pub ticks: u64,
    #[reflect(memory)]
    pub home: Option<Transform>,
}

impl Default for Prize {
    fn default() -> Self {
        Self {
            kind: "coin".into(),
            worth: 1,
            reach: 0.75,
            sound: "coin".into(),
            turns: 150.,
            floats: 0.08,
            again: 0.,
            ticks: 0,
            home: None,
        }
    }
}

/// A flag that goes up when a [`Jumper`] comes near. From then on they come back here after a fall. Its part `cloth`
/// moves up by itself.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Flag {
    /// In metres.
    #[reflect(min = 0)]
    pub reach: f32,
    /// This one is the end of the level. Nobody comes back here.
    pub goal: bool,
    pub sound: String,
    /// How far below its place the cloth begins, in metres.
    pub low: f32,
    pub is_up: bool,
    /// How far up it is, from 0 to 1.
    #[reflect(memory)]
    pub up: f32,
}

impl Default for Flag {
    fn default() -> Self {
        Self { reach: 1.6, goal: false, sound: "power".into(), low: 1.6, is_up: false, up: 0. }
    }
}

/// Who plays: takes prizes, reaches flags, and comes back to the last flag after a fall.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Jumper {
    /// Whoever is lower than this, in metres in the world, comes back.
    pub below: f32,
    /// What such a fall takes from their `health`.
    #[reflect(min = 0)]
    pub harm: f32,
    /// So many seconds after the last point of `health` they are back with all of it. 0 is for games that do this
    /// themselves, with [`bring_back`].
    #[reflect(min = 0)]
    pub rest: f32,
    /// What they have taken, by its kind: `has = { coin = 12 }`.
    #[reflect(live)]
    pub has: BTreeMap<String, u32>,
    /// Where they come back: the last flag, and before that where they have begun.
    #[reflect(memory)]
    pub home: Option<Vec3>,
    /// Ticks since they are down.
    #[reflect(memory)]
    pub down: u64,
    /// When they have taken the last prize, and how many shortly one after another: the sound rises.
    #[reflect(memory)]
    pub streak: (u64, u32),
}

impl Default for Jumper {
    fn default() -> Self {
        Self { below: -9., harm: 0., rest: 1.6, has: BTreeMap::new(), home: None, down: 0, streak: (0, 0) }
    }
}

/// What has happened in a tick.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Done {
    pub taken: Vec<Taken>,
    /// Which spring has thrown whom.
    pub thrown: Vec<(Entity, Entity)>,
    /// Platforms that somebody has stepped on and that will fall.
    pub shaken: Vec<Entity>,
    /// A flag that went up, and for whom. The goal is one of them.
    pub reached: Vec<(Entity, Entity)>,
    /// Who has reached the goal, once.
    pub won: Option<Entity>,
    /// Who fell or died, and is back now. A game that counts lives takes one.
    pub returned: Vec<Entity>,
    /// Falls that took some health.
    pub hits: Vec<Hit>,
}

/// Somebody took something.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Taken {
    pub kind: String,
    pub worth: u32,
    /// Where it was.
    pub at: Vec3,
    pub by: Option<Entity>,
}

/// Once in each `step`, after what moves the player and before `step.physics`. It tells what has happened.
pub fn step<C>(world: &mut World, step: &mut Step<C>, physics: &Physics) -> Done {
    let mut done = Done::default();
    if step.is_frozen(world) {
        return done;
    }
    let standing = standing(world);
    glide(world, &standing);
    fall(world, step, &standing, &mut done);
    throw(world, step, physics, &standing, &mut done);
    turn(world);
    swing(world);
    take(world, step, &mut done);
    reach(world, step, &mut done);
    save(world, step, &mut done);
    done
}

/// Put somebody at their last flag, or where they have begun, with full health.
pub fn bring_back<C>(world: &mut World, step: &mut Step<C>, who: Entity) {
    let Some(jumper) = world.get_mut::<Jumper>(who) else { return };
    jumper.down = 0;
    let Some(home) = jumper.home else { return };
    if let Some(place) = world.get_mut::<Transform>(who) {
        place.position = home;
    }
    if let Some(character) = world.get_mut::<Character>(who) {
        (character.velocity, character.walk, character.jump) = (Vec3::ZERO, Vec3::ZERO, 0.);
    }
    if let Some(health) = world.get_mut::<Health>(who)
        && health.is_down()
    {
        health.revive(1.);
    }
    step.cut(who);
}

fn seconds(ticks: u64) -> f32 {
    (ticks as f64 * Tick::DT) as f32
}

/// From 0 to 1, softly at both ends.
fn soft(share: f32) -> f32 {
    let share = share.clamp(0., 1.);
    share * share * (3. - 2. * share)
}

/// Who stands on what. A platform of several parts is found by each of them.
fn standing(world: &World) -> Vec<(Entity, Entity)> {
    let mut all = Vec::new();
    for (who, character) in world.all::<Character>() {
        let mut next = character.ground.filter(|_| character.on_ground);
        while let Some(ground) = next {
            all.push((ground, who));
            next = world.parent(ground);
        }
    }
    all
}

fn glide(world: &mut World, standing: &[(Entity, Entity)]) {
    world.each::<(&mut Transform, &mut Glides)>(|entity, (place, own)| {
        let home = *own.home.get_or_insert(*place);
        if own.stops.is_empty() || own.called && own.ticks == 0 && !standing.iter().any(|(it, _)| *it == entity) {
            return;
        }
        own.ticks += 1;
        let (shift, is_round) = own.shift(seconds(own.ticks) - own.later);
        if is_round && own.called {
            own.ticks = 0;
        }
        place.position = home.position + home.rotation * shift;
    });
}

impl Glides {
    /// Where it is after so many seconds, seen from its first place, and whether it has been everywhere.
    pub fn shift(&self, time: f32) -> (Vec3, bool) {
        let mut way = vec![Vec3::ZERO];
        way.extend(&self.stops);
        if self.round {
            way.push(Vec3::ZERO);
        } else {
            way.extend(self.stops.iter().rev().skip(1));
            way.push(Vec3::ZERO);
        }
        let lasts = |a: Vec3, b: Vec3| ((b - a).length() as f32 / self.speed.max(0.01)).max(Tick::DT as f32);
        let all: f32 = way.windows(2).map(|pair| self.wait + lasts(pair[0], pair[1])).sum();
        let mut left = time.max(0.) % all;
        for pair in way.windows(2) {
            let lasts = lasts(pair[0], pair[1]);
            if left < self.wait + lasts {
                return (pair[0].lerp(pair[1], f64::from(soft((left - self.wait) / lasts))), time >= all);
            }
            left -= self.wait + lasts;
        }
        (Vec3::ZERO, true)
    }
}

/// A part of a thing by its name, for what moves in it.
fn part(world: &World, of: Entity, name: &str) -> Option<Entity> {
    let is_it = |part: &Entity| world.name(*part).is_some_and(|own| own == name || own.ends_with(&format!(".{name}")));
    world.children(of).iter().copied().find(is_it)
}

fn fall<C>(world: &mut World, step: &mut Step<C>, standing: &[(Entity, Entity)], done: &mut Done) {
    let all: Vec<Entity> = world.all::<Falls>().map(|(entity, _)| entity).collect();
    for entity in all {
        let is_stood_on = standing.iter().any(|(it, _)| *it == entity);
        let at = world.global(entity).origin;
        let Some(mut own) = world.get::<Falls>(entity).cloned() else { continue };
        if own.ticks == 0 && !is_stood_on {
            continue;
        }
        let Some(place) = world.get_mut::<Transform>(entity) else { continue };
        let home = *own.home.get_or_insert(*place);
        own.ticks += 1;
        if own.ticks == 2 {
            step.sound("rumble", at).volume = -8.;
            done.shaken.push(entity);
        }
        let time = seconds(own.ticks);
        let falls = (time - own.after).max(0.);
        // Slowly at first, so that somebody quick can still jump off.
        let deep = (5. * falls * falls).min(60.);
        let is_back = own.back > 0. && time >= own.back;
        place.position = home.position - Vec3::UP * if is_back { 0. } else { f64::from(deep) };
        // It is back from one moment to the next: it grows, so that this looks as if it was meant.
        let grown = soft((time - own.back) / 0.25);
        let figure = if is_back {
            Transform { scale: Vec3::splat(grown.max(0.01)), ..Transform::default() }
        } else {
            let shake = 0.035 * (time / 0.15).min(1.);
            let wave = |fast: f64| real::sin(f64::from(time) * fast) as f32 * shake;
            Transform::at(Vec3::new(wave(71.), wave(97.) * 0.5, wave(83.)))
        };
        if is_back && grown >= 1. {
            own.ticks = 0;
        }
        let is_first = is_back && time - own.back < 1.5 * Tick::DT as f32;
        world.insert(entity, own);
        if let Some(part) = part(world, entity, "figure") {
            world.insert(part, figure);
        }
        if is_first {
            step.cut(entity);
        }
    }
}

/// With what speed somebody rises that high.
fn speed_to(height: f32, character: &Character, physics: &Physics) -> f32 {
    let pull = physics.gravity.length() * f64::from(character.gravity_scale.abs());
    real::sqrt(2. * pull * f64::from(height.max(0.))) as f32
}

fn throw<C>(world: &mut World, step: &mut Step<C>, physics: &Physics, standing: &[(Entity, Entity)], done: &mut Done) {
    let all: Vec<Entity> = world.all::<Springs>().map(|(entity, _)| entity).collect();
    for entity in all {
        let Some(mut own) = world.get::<Springs>(entity).cloned() else { continue };
        let at = world.global(entity).origin;
        own.since += Tick::DT as f32;
        own.thrown.retain(|(who, target)| {
            // What moves a figure may change its weight on the way. It still comes as high as it should.
            let now = world.get::<Transform>(*who).map_or(f32::MAX, |place| place.position.y);
            let left = *target - now;
            let Some(character) = world.get_mut::<Character>(*who) else { return false };
            if character.on_ground || character.velocity.y <= 0. || left < 0.02 {
                return false;
            }
            character.velocity.y = speed_to(left, character, physics);
            true
        });
        for (_, who) in standing.iter().filter(|(it, _)| *it == entity) {
            let from = world.global(*who).origin.y;
            let Some(character) = world.get_mut::<Character>(*who) else { continue };
            character.jump = speed_to(own.height, character, physics);
            own.thrown.retain(|(it, _)| it != who);
            own.thrown.push((*who, from + own.height));
            own.since = 0.;
            if !own.sound.is_empty() {
                step.sound(&own.sound, at);
            }
            done.thrown.push((entity, *who));
        }
        let since = own.since;
        world.insert(entity, own);
        if since < 1.
            && let Some(top) = part(world, entity, "top")
            && let Some(place) = world.get_mut::<Transform>(top)
        {
            // Down at once, up too far, and still again.
            let wave = real::cos(f64::from(since) * 26.) as f32 * (1. - since).powi(4);
            place.position.y = -0.2 * wave;
        }
    }
}

fn turn(world: &mut World) {
    world.each::<(&mut Transform, &mut Spins)>(|_, (place, own)| {
        let home = *own.home.get_or_insert(place.rotation);
        own.ticks += 1;
        let angle = (own.by.length() * own.ticks as f64 * Tick::DT) % 360.;
        if own.by != Vec3::ZERO {
            place.rotation = home * Quat::from_axis_angle(own.by.normalized(), angle.to_radians());
        }
    });
}

fn swing(world: &mut World) {
    world.each::<(&mut Transform, &mut Swings)>(|_, (place, own)| {
        let home = *own.home.get_or_insert(place.rotation);
        own.ticks += 1;
        let share = f64::from((seconds(own.ticks) - own.later) / own.seconds.max(0.05));
        let angle = f64::from(own.angle) * real::sin(share * std::f64::consts::TAU);
        place.rotation = home * Quat::from_axis_angle(Vec3::new(0., 0., 1.), angle.to_radians());
    });
}

/// How far something is from somebody who stands there, from head to foot.
fn away(feet: Vec3, at: Vec3) -> f64 {
    let up = (at.y - feet.y).clamp(0., 1.7);
    (at - feet - Vec3::UP * f64::from(up)).length()
}

fn jumpers(world: &World) -> Vec<(Entity, Vec3)> {
    let all = world.all::<Jumper>().map(|(entity, _)| entity);
    let is_up = |entity: &Entity| world.get::<Health>(*entity).is_none_or(|health| !health.is_down());
    all.filter(is_up).map(|entity| (entity, world.global(entity).origin)).collect()
}

fn take<C>(world: &mut World, step: &mut Step<C>, done: &mut Done) {
    /// How long it flies up.
    const FLIGHT: f32 = 0.28;
    let jumpers = jumpers(world);
    let time = step.time;
    let mut gone = Vec::new();
    let mut taken = Vec::new();
    let all: Vec<(Entity, Vec3)> = world.all::<Prize>().map(|(it, _)| (it, world.global(it).origin)).collect();
    for (entity, at) in all {
        let Some((place, own)) = world.get_mut::<Transform>(entity).copied().zip(world.get_mut::<Prize>(entity)) else {
            continue;
        };
        let home = *own.home.get_or_insert(place);
        let mut place = home;
        // Those beside each other float one after another.
        let own_time = f64::from(home.position.x + home.position.z);
        place.position.y += own.floats * real::sin(time * 2.6 + own_time * 0.5) as f32;
        let angle = time * f64::from(own.turns) + own_time * 12.;
        place.rotation = home.rotation * Quat::from_axis_angle(Vec3::UP, (angle % 360.).to_radians());
        if own.ticks == 0 {
            let near = jumpers.iter().find(|(_, feet)| away(*feet, at) <= f64::from(own.reach));
            if let Some((who, _)) = near {
                own.ticks = 1;
                taken.push((Taken { kind: own.kind.clone(), worth: own.worth, at, by: Some(*who) }, own.sound.clone()));
            }
        } else {
            own.ticks += 1;
            let since = seconds(own.ticks);
            let share = since / FLIGHT;
            place.position.y += 1.1 * soft(share);
            place.scale = home.scale * f64::from((1. - soft(share * 1.6 - 0.6)).max(0.001));
            if own.again > 0. && since >= own.again {
                own.ticks = 0;
                place = home;
            } else if own.again <= 0. && share >= 1. {
                gone.push(entity);
            }
        }
        world.insert(entity, place);
    }
    for entity in gone {
        world.despawn(entity);
    }
    for (what, sound) in taken {
        let now = step.tick.0;
        if let Some(jumper) = what.by.and_then(|who| world.get_mut::<Jumper>(who)) {
            *jumper.has.entry(what.kind.clone()).or_default() += what.worth;
            let (last, many) = jumper.streak;
            // A loaded game can come from a later tick than this one.
            let goes_on = now.checked_sub(last).is_some_and(|since| since < 50);
            jumper.streak = (now, if goes_on { (many + 1).min(12) } else { 0 });
            if !sound.is_empty() {
                step.sound(&sound, what.at).pitch = 1. + 0.045 * jumper.streak.1 as f32;
            }
        }
        done.taken.push(what);
    }
}

fn reach<C>(world: &mut World, step: &mut Step<C>, done: &mut Done) {
    let jumpers = jumpers(world);
    let all: Vec<Entity> = world.all::<Flag>().map(|(entity, _)| entity).collect();
    for entity in all {
        let own = world.global(entity);
        let Some(flag) = world.get_mut::<Flag>(entity) else { continue };
        let near = jumpers.iter().find(|(_, feet)| (*feet - own.origin).length() <= f64::from(flag.reach));
        if let Some((who, feet)) = near
            && !flag.is_up
        {
            flag.is_up = true;
            let (is_goal, sound) = (flag.goal, flag.sound.clone());
            done.reached.push((entity, *who));
            if is_goal {
                done.won = Some(*who);
            } else if let Some(jumper) = world.get_mut::<Jumper>(*who) {
                // Where they stand now, which is ground.
                jumper.home = Some(Vec3::new(feet.x, feet.y.max(own.origin.y) + 0.05, feet.z));
            }
            if !sound.is_empty() {
                step.sound(&sound, own.origin);
            }
        }
        let Some(flag) = world.get_mut::<Flag>(entity) else { continue };
        let before = flag.up;
        flag.up = if flag.is_up { (before + 1.6 * Tick::DT as f32).min(1.) } else { 0. };
        let (up, low) = (flag.up, flag.low);
        if (up != before || step.tick.0 < 2)
            && let Some(cloth) = part(world, entity, "cloth")
            && let Some(place) = world.get_mut::<Transform>(cloth)
        {
            place.position.y = -low * (1. - soft(up));
        }
    }
}

/// Whoever has fallen, or has been down for long enough, comes back.
fn save<C>(world: &mut World, step: &mut Step<C>, done: &mut Done) {
    let all: Vec<Entity> = world.all::<Jumper>().map(|(entity, _)| entity).collect();
    for who in all {
        let at = world.global(who).origin;
        let is_down = world.get::<Health>(who).is_some_and(Health::is_down);
        let Some(jumper) = world.get_mut::<Jumper>(who) else { continue };
        jumper.home.get_or_insert(at);
        jumper.down = if is_down { jumper.down + 1 } else { 0 };
        let has_fallen = at.y < jumper.below;
        let rested = jumper.rest > 0. && seconds(jumper.down) >= jumper.rest;
        let harm = jumper.harm;
        if has_fallen && !is_down && harm > 0. {
            done.hits
                .push(health::hurt(world, Blow { to: Some(who), harm, kind: "fall".into(), at, ..Blow::default() }));
        }
        if has_fallen || rested {
            bring_back(world, step, who);
            done.returned.push(who);
        }
    }
}

// --- Islands -------------------------------------------------------------------------------------------------------

type At = [i32; 2];

/// What a letter of `rows` is. Heights are the tops, in steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ground {
    Nothing,
    Flat(i32),
    /// It rises from the height to the next one, in the direction.
    Slope(usize, i32),
}

/// East, north, west and south: a quarter turn to the left leads to the next.
const WAYS: [At; 4] = [[1, 0], [0, -1], [-1, 0], [0, 1]];

fn beside([x, y]: At, way: usize) -> At {
    [x + WAYS[way % 4][0], y + WAYS[way % 4][1]]
}

/// The rows of a drawn text, and how many empty lines were before them. The same as for `at.letter`.
fn lines(text: &str) -> (usize, Vec<&str>) {
    let inside = text.trim_start_matches(['\n', '\r']);
    let before = text[..text.len() - inside.len()].matches('\n').count();
    (before, inside.trim_end().lines().collect())
}

fn round(value: f32) -> f64 {
    let value = (f64::from(value) * 1000.).round() / 1000.;
    if value == 0. { 0. } else { value }
}
fn list(v: Vec3) -> Value {
    json!([round(v.x), round(v.y), round(v.z)])
}

struct Land<'a> {
    island: &'a Island,
    cells: BTreeMap<At, Ground>,
    rows: i32,
    first: usize,
}

impl Maker for Island {
    fn make(&self, parts: &mut Parts) {
        if self.rows.trim().is_empty() {
            return;
        }
        if self.rows.len() > MOST {
            let cause = format!("{} letters are too many", self.rows.len());
            return parts.mistake("rows", cause, format!("use at most {MOST}, or several islands"));
        }
        let mut land = Land { island: self, cells: BTreeMap::new(), rows: 0, first: 0 };
        land.read(parts);
        land.slopes(parts);
        if !parts.mistakes.is_empty() {
            return;
        }
        land.ground(parts);
        land.solid(parts);
        land.things(parts);
    }
}

impl Land<'_> {
    fn read(&mut self, parts: &mut Parts) {
        let (first, rows) = lines(&self.island.rows);
        (self.first, self.rows) = (first, rows.len() as i32);
        for (y, line) in rows.iter().enumerate() {
            for (x, letter) in line.chars().enumerate() {
                let ground = match letter {
                    ' ' | '.' | '-' => continue,
                    '0'..='9' => Ground::Flat(letter as i32 - '0' as i32),
                    '>' => Ground::Slope(0, i32::MIN),
                    '^' => Ground::Slope(1, i32::MIN),
                    '<' => Ground::Slope(2, i32::MIN),
                    'v' => Ground::Slope(3, i32::MIN),
                    other => {
                        let cause = format!("`{other}` is no ground, in row {}, column {}", y + 1, x + 1);
                        let fix =
                            "write its height, `0` to `9`, or a slope, `^ v < >`. What stands there is for `things`";
                        parts.mistake(Spot::letter("rows", first + y, x), cause, fix);
                        continue;
                    }
                };
                self.cells.insert([x as i32, y as i32], ground);
            }
        }
    }

    /// How high the slopes begin, from the ground before them.
    fn slopes(&mut self, parts: &mut Parts) {
        let slopes: Vec<(At, usize)> = self
            .cells
            .iter()
            .filter_map(|(at, ground)| if let Ground::Slope(way, _) = ground { Some((*at, *way)) } else { None })
            .collect();
        for (at, way) in slopes {
            let is_same = |cell: &At| matches!(self.cells.get(cell), Some(Ground::Slope(other, _)) if *other == way);
            let (mut foot, mut before) = (at, 0);
            while is_same(&beside(foot, way + 2)) {
                (foot, before) = (beside(foot, way + 2), before + 1);
            }
            let (mut head, mut after) = (at, 0);
            while is_same(&beside(head, way)) {
                (head, after) = (beside(head, way), after + 1);
            }
            let flat = |cell: At| match self.cells.get(&cell) {
                Some(Ground::Flat(high)) => Some(*high),
                _ => None,
            };
            let (low, high) = (flat(beside(foot, way + 2)), flat(beside(head, way)));
            let count = before + after + 1;
            if let (Some(low), Some(high)) = (low, high)
                && high - low != count
            {
                if before == 0 {
                    let cause = format!(
                        "this slope goes from {low} to {high}, and {count} cell{} of slope rise by {count}, in row {}, \
                         column {}",
                        if count == 1 { "" } else { "s" },
                        at[1] + 1,
                        at[0] + 1
                    );
                    let fix = match high - low {
                        more @ 1.. => format!("write {more} of them in a row, or change a height"),
                        _ => "let it rise to higher ground: the arrow points up".to_owned(),
                    };
                    parts.mistake(self.spot("rows", at), cause, fix);
                }
                continue;
            }
            let Some(start) = low.or(high.map(|high| high - count)) else {
                if before == 0 {
                    let cause =
                        format!("this slope begins and ends at nothing, in row {}, column {}", at[1] + 1, at[0] + 1);
                    parts.mistake(self.spot("rows", at), cause, "put ground with a number before or behind it");
                }
                continue;
            };
            self.cells.insert(at, Ground::Slope(way, start + before));
        }
    }

    fn spot(&self, field: &str, [x, y]: At) -> Spot {
        Spot::letter(field, self.first + y as usize, x as usize)
    }

    /// How high it is, seen from a cell beside it. `None` is a hole.
    fn high(&self, cell: At, from: At) -> Option<i32> {
        match self.cells.get(&cell)? {
            Ground::Nothing => None,
            Ground::Flat(high) => Some(*high),
            Ground::Slope(way, low) => Some(if beside(cell, *way) == from { low + 1 } else { *low }),
        }
    }

    /// The middle of a cell, at a height in steps.
    fn middle(&self, [x, y]: At, high: f32) -> Vec3 {
        Vec3::new((x as f32 + 0.5) * CELL, high * STEP, (y as f32 + 0.5 - self.rows as f32) * CELL)
    }

    fn add(&self, parts: &mut Parts, count: &mut usize, model: &str, at: Vec3, turn: f32, more: Value) {
        *count += 1;
        let mut table = json!({"at": list(at), "mesh": {"model": {"file": format!("models/platforms/{model}.glb")}}});
        // For a camera that lets fade what is in the way: a hole in the ground shows the sky, and no hero.
        table["fades"] = json!({"to": 1});
        if turn != 0. {
            table["transform"] = json!({"rotation": [0, turn.rem_euclid(360.), 0]});
        }
        if self.island.kind != "grass" {
            table["look"] = json!({"texture": format!("textures/platforms/{}.webp", self.island.kind)});
        }
        if let (Value::Object(table), Value::Object(more)) = (&mut table, more) {
            table.extend(more);
        }
        parts.add(format!("ground-{count}"), table, "");
    }

    /// The turf, its edges and the earth below, from quarters of cells.
    fn ground(&self, parts: &mut Parts) {
        let island = self.island;
        let mut random = Random::new(island.seed);
        let (mut count, bottom) = (0, 1 - island.deep as i32);
        let inside = self.inside();
        for (cell, ground) in &self.cells {
            let (top, is_slope) = match *ground {
                Ground::Nothing => continue,
                Ground::Flat(high) => (high, false),
                Ground::Slope(way, low) => {
                    self.slope(parts, &mut count, *cell, way, low);
                    (low, true)
                }
            };
            for layer in (bottom..=top).rev() {
                let is_cap = layer == top && !is_slope;
                let is_open = |x: At| self.high(x, *cell).is_none_or(|high| high < layer);
                let at = self.middle(*cell, layer as f32);
                let open: Vec<bool> = (0..4).map(|way| is_open(beside(*cell, way))).collect();
                // A quarter lies between the side of its number and the one before.
                let corner = |k: usize| is_open(beside(beside(*cell, k), k + 3));
                if is_cap && !open.contains(&true) && !(0..4).any(corner) {
                    self.add(parts, &mut count, "top", at, 0., json!({}));
                    continue;
                }
                for k in 0..4 {
                    let turn = 90. * k as f32;
                    let what = if is_cap { "cap" } else { "wall" };
                    let wall = if !is_cap && random.chance(0.22) { "wall-edge-b" } else { "wall-edge" };
                    let edge = if is_cap { "cap-edge" } else { wall };
                    match (open[k], open[(k + 3) % 4]) {
                        (true, true) => {
                            self.add(parts, &mut count, &format!("{what}-corner"), at, turn, json!({}));
                            // Its round leaves something of the ground open on which it stands.
                            let stands = |way: usize| self.high(beside(*cell, way), *cell) == Some(layer - 1);
                            let (one, other) = (stands(k), stands(k + 3));
                            if one || other {
                                // Where only one side has ground, it does not look out at the other one.
                                let side = if one { k + 3 } else { k };
                                let [x, z] = WAYS[side % 4].map(|v| if one && other { 0. } else { v as f32 * -0.06 });
                                let at = self.middle(*cell, layer as f32 - 1.) + Vec3::new(x, 0., z);
                                self.add(parts, &mut count, "cap-full", at, turn, json!({}));
                            }
                        }
                        // Along one side. The piece of the other quarter there is the same, moved along the side.
                        (true, false) | (false, true) => {
                            let side = if open[k] { k } else { k + 3 };
                            let [x, z] = if open[k] { [0, 0] } else { WAYS[k] };
                            let along = at + Vec3::new(x as f32, 0., z as f32);
                            self.add(parts, &mut count, edge, along, 90. * side as f32, json!({}));
                            // The wall stands a little behind the side of its cell: ground below it, or the sky is seen there.
                            if self.high(beside(*cell, side), *cell) == Some(layer - 1) {
                                let at = self.middle(*cell, layer as f32 - 1.);
                                self.add(parts, &mut count, "cap-full", at, turn, json!({}));
                            }
                        }
                        _ if corner(k) => self.add(parts, &mut count, &format!("{what}-inner"), at, turn, json!({})),
                        _ if is_cap => self.add(parts, &mut count, "cap-full", at, turn, json!({})),
                        _ => {}
                    }
                }
            }
            let far = inside.get(cell).copied().unwrap_or(0) as f32;
            let long = if island.hangs { 0.9 + far * 1.25 + random.range(-0.2, 0.7) as f32 } else { 0.02 };
            let model = if random.chance(0.5) { "hang" } else { "hang-b" };
            let turn = 90. * random.whole(0, 3) as f32;
            let scale = json!([1, round(long), 1]);
            let table = json!({"transform": {"scale": scale, "rotation": [0, turn, 0]}});
            self.add(parts, &mut count, model, self.middle(*cell, bottom as f32 - 1.), 0., table);
        }
    }

    /// How many cells it is to the edge of the island.
    fn inside(&self) -> BTreeMap<At, i32> {
        let mut far = BTreeMap::new();
        let mut next: VecDeque<(At, i32)> = VecDeque::new();
        for cell in self.cells.keys() {
            if (0..4).any(|way| !self.cells.contains_key(&beside(*cell, way))) {
                far.insert(*cell, 0);
                next.push_back((*cell, 0));
            }
        }
        while let Some((cell, now)) = next.pop_front() {
            for way in 0..4 {
                let to = beside(cell, way);
                if self.cells.contains_key(&to) && !far.contains_key(&to) {
                    far.insert(to, now + 1);
                    next.push_back((to, now + 1));
                }
            }
        }
        far
    }

    fn slope(&self, parts: &mut Parts, count: &mut usize, cell: At, way: usize, low: i32) {
        let at = self.middle(cell, low as f32);
        // The models rise to the north.
        let turn = 90. * (way as f32 - 1.);
        for (side, model) in [(way + 1, "ramp-left"), (way + 3, "ramp-right")] {
            let other = beside(cell, side);
            if self.cells.get(&other) != Some(&Ground::Slope(way, low)) {
                self.add(parts, count, model, at, turn, json!({}));
            } else {
                let [x, z] = if model == "ramp-left" { WAYS[side % 4] } else { [0, 0] };
                self.add(parts, count, "ramp-mid", at + Vec3::new(x as f32, 0., z as f32), turn, json!({}));
            }
        }
    }

    /// One collider for all of it, with as few boxes as it can have, so that nobody stumbles from cell to cell.
    fn solid(&self, parts: &mut Parts) {
        let island = self.island;
        let bottom = -(island.deep as f32) * STEP;
        let mut shapes = Vec::new();
        let mut left: BTreeMap<At, i32> = BTreeMap::new();
        for (cell, ground) in &self.cells {
            match *ground {
                Ground::Nothing => {}
                Ground::Flat(high) | Ground::Slope(_, high) => {
                    left.insert(*cell, high);
                }
            }
        }
        let mut cells: Vec<At> = left.keys().copied().collect();
        // Row by row, so that the first boxes are long.
        cells.sort_by_key(|[x, y]| (*y, *x));
        for cell in cells {
            let Some(high) = left.get(&cell).copied() else { continue };
            let is_free = |x: i32, y: i32| left.get(&[x, y]) == Some(&high);
            let wide = (cell[0]..).take_while(|x| is_free(*x, cell[1])).count() as i32;
            let across = cell[0]..cell[0] + wide;
            let deep = (cell[1]..).take_while(|y| across.clone().all(|x| is_free(x, *y))).count() as i32;
            for y in cell[1]..cell[1] + deep {
                for x in across.clone() {
                    left.remove(&[x, y]);
                }
            }
            let high = high as f32 * STEP;
            if high > bottom {
                let size = Vec3::new(wide as f32 * CELL, high - bottom, deep as f32 * CELL);
                let from = self.middle(cell, 0.) - Vec3::new(CELL / 2., 0., CELL / 2.);
                let offset = Vec3::new(from.x + size.x / 2., (high + bottom) / 2., from.z + size.z / 2.);
                shapes.push(json!({"shape": {"box": {"size": list(size)}}, "offset": list(offset)}));
            }
        }
        let mut done = BTreeSet::new();
        for (cell, ground) in &self.cells {
            let Ground::Slope(way, low) = *ground else { continue };
            if !done.insert(*cell) {
                continue;
            }
            // Slopes side by side are one.
            let mut last = *cell;
            for side in [way + 1, way + 3] {
                while self.cells.get(&beside(last, side)) == Some(ground) {
                    last = beside(last, side);
                    done.insert(last);
                }
                if last != *cell {
                    break;
                }
            }
            let (one, other) = (self.middle(*cell, low as f32), self.middle(last, low as f32));
            let [ax, az] = WAYS[way];
            let ahead = Vec3::new(ax as f32, 0., az as f32) * f64::from(CELL / 2.);
            let across = Vec3::new(-ahead.z, 0., ahead.x);
            let (one, other) = if (other - one).dot(across) >= 0. {
                (one - across, other + across)
            } else {
                (one + across, other - across)
            };
            let down = Vec3::UP * -0.5;
            let up = Vec3::UP * f64::from(STEP);
            let points: Vec<Value> = [one, other]
                .into_iter()
                .flat_map(|side| [side - ahead, side + ahead + up, side - ahead + down, side + ahead + down])
                .map(list)
                .collect();
            shapes.push(json!({"shape": {"hull": {"points": points}}}));
        }
        let surface = match (island.surface.as_str(), island.kind.as_str()) {
            ("", kind @ ("sand" | "snow")) => kind,
            ("", _) => "grass",
            (own, _) => own,
        };
        let collider = json!({"shape": {"compound": {"parts": shapes}}, "friction": 0.8});
        parts.add("solid", json!({"transform": {}, "surface": surface, "collider": collider}), "");
    }

    fn things(&self, parts: &mut Parts) {
        let island = self.island;
        for key in island.legend.keys().filter(|key| key.chars().count() != 1) {
            let fix = "a letter is one character; `/` cannot be used";
            parts.mistake(format!("legend/{key}"), format!("`{key}` is not one letter"), fix);
        }
        let (first, rows) = lines(&island.things);
        if !island.things.trim().is_empty() && rows.len() as i32 != self.rows {
            let cause = format!("`things` has {} rows and `rows` has {}", rows.len(), self.rows);
            let fix = "draw both in the same size, with a `.` in rows without things, so that they lie over each other";
            return parts.mistake("things", cause, fix);
        }
        let mut found: Vec<(String, Value, Spot)> = Vec::new();
        let mut taken = BTreeSet::new();
        let mut told = BTreeSet::new();
        for (y, line) in rows.iter().enumerate() {
            for (x, letter) in line.chars().enumerate() {
                let cell = [x as i32, y as i32];
                let own = island.legend.get(letter.encode_utf8(&mut [0; 4]) as &str);
                let spot = Spot::letter("things", first + y, x);
                let mut table = match (own, usual(letter)) {
                    (Some(Value::String(prefab)), _) => json!({ "prefab": prefab }),
                    (Some(Value::Object(table)), _) => Value::Object(table.clone()),
                    (Some(_), _) => {
                        if told.insert(letter) {
                            let fix = format!("write `{letter} = \"platforms/coin\"`, or a table as in a scene");
                            parts.mistake(format!("legend/{letter}"), "this is no prefab and no table", fix);
                        }
                        continue;
                    }
                    (None, Some("")) => continue,
                    (None, Some(prefab)) => json!({ "prefab": format!("platforms/{prefab}") }),
                    (None, None) => {
                        if told.insert(letter) {
                            let cause =
                                format!("nobody knows the letter `{letter}` in row {}, column {}", y + 1, x + 1);
                            let fix = format!("say what it is: `legend = {{ {letter} = \"platforms/coin\" }}`");
                            parts.mistake(spot, cause, fix);
                        }
                        continue;
                    }
                };
                taken.insert(cell);
                let shift: Vec<f32> = table
                    .get("at")
                    .and_then(Value::as_array)
                    .map(|at| at.iter().filter_map(Value::as_f64).map(|v| v as f32).collect())
                    .unwrap_or_default();
                let shift = if let [x, y, z] = shift[..] { Vec3::new(x, y, z) } else { Vec3::ZERO };
                let high = table.as_object_mut().and_then(|table| table.remove("high"));
                let middle = match high.map(|high| high.as_f64()) {
                    None => self.middle(cell, self.level(cell)),
                    Some(Some(high)) => Vec3 { y: high as f32, ..self.middle(cell, 0.) },
                    Some(None) => {
                        if told.insert(letter) {
                            let fix = "write metres above the entity: `high = 3`";
                            parts.mistake(format!("legend/{letter}/high"), "this is no number", fix);
                        }
                        continue;
                    }
                };
                table["at"] = list(middle + shift);
                let prefab = table.get("prefab").and_then(Value::as_str).unwrap_or("thing");
                found.push((prefab.rsplit('/').next().unwrap_or(prefab).to_owned(), table, spot));
            }
        }
        let mut counts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for (name, ..) in &found {
            counts.entry(name.clone()).or_default().0 += 1;
        }
        for (name, table, spot) in found {
            let (all, used) = counts.entry(name.clone()).or_default();
            *used += 1;
            parts.add(if *all > 1 { format!("{name}-{used}") } else { name }, table, spot);
        }
        self.deco(parts, &taken);
    }

    /// How high somebody stands in a cell, in steps. Over a hole it is the nearest ground.
    fn level(&self, cell: At) -> f32 {
        let high = |ground: &Ground| match *ground {
            Ground::Nothing => 0.,
            Ground::Flat(high) => high as f32,
            Ground::Slope(_, low) => low as f32 + 0.5,
        };
        if let Some(ground) = self.cells.get(&cell) {
            return high(ground);
        }
        let far = |[x, y]: At| (x - cell[0]).pow(2) + (y - cell[1]).pow(2);
        self.cells.iter().min_by_key(|(at, _)| (far(**at), **at)).map_or(0., |(_, ground)| high(ground))
    }

    fn deco(&self, parts: &mut Parts, taken: &BTreeSet<At>) {
        let mut random = Random::new(self.island.seed).fork("deco");
        let mut count = 0;
        for (cell, ground) in &self.cells {
            let Ground::Flat(high) = *ground else { continue };
            // The same numbers are drawn for each cell, so that one letter more changes nothing elsewhere.
            let mut own = random.fork("cell");
            if taken.contains(cell) || !own.chance(f64::from(self.island.deco)) {
                continue;
            }
            for _ in 0..own.whole(1, 3) {
                count += 1;
                let model = *own
                    .pick(&["patch", "patch", "tuft", "tuft", "tuft", "flower", "flower", "pebbles"])
                    .unwrap_or(&"tuft");
                let shift = Vec3::new(own.range(-0.7, 0.7) as f32, 0., own.range(-0.7, 0.7) as f32);
                let (turn, size) = (round(own.range(0., 360.) as f32), round(own.range(0.8, 1.25) as f32));
                let mut table = json!({"at": list(self.middle(*cell, high as f32) + shift),
                    "transform": {"rotation": [0, turn, 0], "scale": [size, size, size]},
                    "mesh": {"model": {"file": format!("models/platforms/{model}.glb")}}});
                if self.island.kind != "grass" {
                    table["look"] = json!({"texture": format!("textures/platforms/{}.webp", self.island.kind)});
                }
                parts.add(format!("deco-{count}"), table, "");
            }
        }
    }
}

/// What letters of `things` mean, if the legend does not say it.
fn usual(letter: char) -> Option<&'static str> {
    Some(match letter {
        ' ' | '.' | '-' | '@' => "",
        'c' => "coin",
        'g' => "gem",
        '*' => "star",
        'h' => "heart",
        's' => "spring",
        'x' => "spikes",
        'o' => "saw",
        'b' => "crate",
        'f' => "flag",
        'F' => "goal",
        'n' => "cloud",
        _ => return None,
    })
}
