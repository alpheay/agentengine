//! The story of a level: who says what, which doors are shut, and who comes from where. All of it stands in the scene as
//! entities with a `cue`, so a new level needs no line of code.
use crate::kit::doors::Opens;
use crate::kit::enemy::Enemy;
use crate::kit::health::Health;
use crate::kit::plan;
use agentengine_game::prelude::*;
use agentengine_game::reflect::Reader;
use std::collections::{BTreeMap, BTreeSet};

/// Something that happens once: when, and what then. All that is said about the time has to be true.
///
/// ```toml
/// [entities.ambush]
/// cue = { on = "A", after = ["card"], says = ["Ada: Behind you!"], seals = "12", foes = [{ prefab = "machines/drone", at = "D", count = 3 }] }
/// ```
///
/// Letters are those of the map, `plan.rows`: a place to step on, a door, a place where somebody comes from.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Cue {
    // --- When.
    /// The player stands on one of these letters of the map.
    pub on: String,
    /// All these cues are over.
    pub after: Vec<String>,
    /// The player has found this: the `what` of a `pickup`.
    pub has: String,
    /// The player uses this entity. It needs a `usable` too.
    pub by_hand: bool,
    /// Then so many seconds later.
    pub waits: f32,

    // --- What.
    /// Lines on the radio, such as `Ada: Behind you!`.
    pub says: Vec<String>,
    /// What the player reads as the next thing to do, and the letter to which a sign leads.
    pub task: String,
    pub goal: String,
    /// Keys that are shown until the player has used them: `{ jump = "Jump", sprint = "Run" }`, by the actions of the game.
    pub teaches: BTreeMap<String, String>,
    /// Doors by their letters that are locked from now on, and what somebody reads who stands before them.
    pub shuts: BTreeMap<String, String>,
    /// Doors by their letters that open again.
    pub opens: String,
    /// Doors that are shut until all `foes` are down.
    pub seals: String,
    pub foes: Vec<Group>,
    /// So many of them at once. The others wait until somebody falls. 0 is all.
    pub most: u32,
    /// Changes of what other entities have, written as in a scene: `sets."level.dead.light".light.energy = 5`. A name
    /// without its numbers means all of them: `level.dead-1.light`, `level.dead-2.light` and so on.
    pub sets: BTreeMap<String, Value>,
    pub sound: String,
    /// It counts at the end of the level: `crew` or `secrets`.
    pub counts: String,
    /// The game is saved when it is over, so that the next try begins here.
    pub saves: bool,
    /// The level is won when it is over. This stands on the page then, with a title before a colon: `Home: All are safe.`
    pub wins: String,

    #[reflect(live)]
    pub now: Stage,
}

/// Machines of one kind that come in a cue.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Group {
    pub prefab: String,
    /// Letters of the map. Several take turns.
    pub at: String,
    pub count: u32,
    /// Seconds until the first one, and from one to the next.
    pub after: f32,
    pub every: f32,
    /// What is different from the prefab, written as in a scene.
    pub changes: Value,
}

impl Default for Group {
    fn default() -> Self {
        Self { prefab: String::new(), at: String::new(), count: 1, after: 0., every: 0.7, changes: Value::Null }
    }
}

/// Beside a figure that only stands there: a machine from a `Group` takes its place, as if it had slept.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Sleeper {}

/// How far a cue has come.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Stage {
    /// Ticks since its time has come.
    pub ticks: Option<u32>,
    pub begun: bool,
    pub over: bool,
    /// How many have come, and who of them is still there.
    pub came: u32,
    pub foes: Vec<Entity>,
}

/// What the game has to do about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    pub says: Vec<String>,
    /// The task and the letter of its goal.
    pub task: Option<(String, String)>,
    pub teaches: BTreeMap<String, String>,
    pub counts: Vec<String>,
    /// The last machine of a cue has fallen.
    pub cleared: bool,
    pub saves: bool,
    /// With what the level is won.
    pub wins: Option<String>,
}

/// What locks a door while there is a fight.
const FIGHT: &str = "Machines are near";

/// Once in each tick. `things` is what the player has, and `used` what he has just used.
pub fn step<C>(world: &mut World, step: &mut Step<C>, player: Entity, things: &[String], used: Option<Entity>) -> News {
    let mut news = News::default();
    let all: Vec<(Entity, Cue)> = world.all::<Cue>().map(|(one, cue)| (one, cue.clone())).collect();
    let over: BTreeSet<String> = all.iter().filter(|(_, cue)| cue.now.over).map(|(one, _)| world.label(*one)).collect();
    for (one, mut cue) in all.into_iter().filter(|(_, cue)| !cue.now.over) {
        if cue.now.ticks.is_none() {
            let comes = cue.after.iter().all(|name| over.contains(name))
                && (cue.has.is_empty() || things.contains(&cue.has))
                && (!cue.by_hand || used == Some(one))
                && (cue.on.is_empty() || stands_on(world, player, &cue.on));
            if !comes {
                continue;
            }
            cue.now.ticks = Some(0);
        }
        let ticks = cue.now.ticks.map_or(0, |ticks| ticks + 1);
        cue.now.ticks = Some(ticks);
        let mut seconds = ticks as f32 * Tick::DT as f32 - cue.waits;
        // No door falls into its lock while the player stands in it.
        let at = world.global(player).origin;
        let is_clear = |letters: &str| leaves(world, letters).iter().all(|(_, door)| door.distance_to(at) > 2.);
        let seals = is_clear(&cue.seals);
        if seconds >= 0. && !cue.now.begun && cue.shuts.keys().all(|letters| is_clear(letters)) {
            cue.now.begun = true;
            seconds = 0.;
            begin(world, step, &cue, &mut news);
        }
        if cue.now.begun {
            if seals {
                lock(world, step, &cue.seals, Some(FIGHT));
            }
            come(world, step, player, &mut cue, seconds);
            let all: u32 = cue.foes.iter().map(|group| group.count).sum();
            if cue.now.came >= all && cue.now.foes.is_empty() {
                end(world, step, &mut cue, &mut news);
            }
        }
        if let Some(own) = world.get_mut::<Cue>(one) {
            own.now = cue.now;
        }
    }
    news
}

fn begin<C>(world: &mut World, step: &mut Step<C>, cue: &Cue, news: &mut News) {
    news.says.extend(cue.says.iter().cloned());
    news.teaches.extend(cue.teaches.clone());
    if !cue.task.is_empty() {
        news.task = Some((cue.task.clone(), cue.goal.clone()));
    }
    for (letters, why) in &cue.shuts {
        lock(world, step, letters, Some(why));
    }
    lock(world, step, &cue.opens, None);
    if !cue.sound.is_empty() {
        step.sound(&cue.sound, ());
    }
    let names: Vec<(Entity, String)> = world.names().0.iter().map(|(name, one)| (*one, name.clone())).collect();
    for (name, value) in &cue.sets {
        let all: Vec<Entity> =
            names.iter().filter(|(_, own)| own == name || bare(own) == *name).map(|(one, _)| *one).collect();
        if all.is_empty() {
            step.fault(Fault::new(format!("a cue changes `{name}`, and nothing in the level is called so")));
        }
        all.into_iter().for_each(|one| set(world, one, value));
    }
}

/// `level.lamp.light` for `level.lamp-12.light`.
fn bare(name: &str) -> String {
    let parts = name.split('.').map(|part| match part.rsplit_once('-') {
        Some((own, number)) if number.bytes().all(|one| one.is_ascii_digit()) => own,
        _ => part,
    });
    parts.collect::<Vec<_>>().join(".")
}

fn end<C>(world: &mut World, step: &mut Step<C>, cue: &mut Cue, news: &mut News) {
    cue.now.over = true;
    news.cleared |= !cue.foes.is_empty();
    if !cue.counts.is_empty() {
        news.counts.push(cue.counts.clone());
    }
    lock(world, step, &cue.seals, None);
    news.saves |= cue.saves;
    if !cue.wins.is_empty() {
        news.wins = Some(cue.wins.clone());
    }
}

/// Lets those come whose time it is, and forgets those who are down.
fn come<C>(world: &mut World, step: &mut Step<C>, player: Entity, cue: &mut Cue, seconds: f32) {
    cue.now.foes.retain(|foe| world.get::<Health>(*foe).is_some_and(|health| !health.is_down()));
    let mut due: Vec<(f32, &Group, u32)> = Vec::new();
    for group in &cue.foes {
        due.extend((0..group.count).map(|i| (group.after + group.every * i as f32, group, i)));
    }
    due.sort_by(|one, other| one.0.total_cmp(&other.0));
    for (when, group, i) in due.into_iter().skip(cue.now.came as usize) {
        if when > seconds || cue.most > 0 && cue.now.foes.len() >= cue.most as usize {
            return;
        }
        cue.now.came += 1;
        let mut places: Vec<Vec3> =
            group.at.chars().flat_map(|letter| plan::find(world, letter)).map(|own| own.at).collect();
        // Nobody comes right beside the player, if there is another place.
        let me = world.global(player).origin;
        if places.iter().any(|at| at.distance_to(me) > 5.) {
            places.retain(|at| at.distance_to(me) > 5.);
        }
        let Some(&at) = places.get(i as usize % places.len().max(1)) else {
            let fix = "write the letter into the map, and into `plan.legend` with `{}`";
            step.fault(Fault::new(format!("no place `{}` for `{}` in the map", group.at, group.prefab)).fix(fix));
            continue;
        };
        // Who has slept there wakes up. All others look at the player at once.
        let asleep =
            world.all::<Sleeper>().map(|(one, _)| one).find(|one| world.global(*one).origin.distance_to(at) < 1.);
        let to = me - at;
        let turn = match asleep {
            Some(one) => world.get::<Transform>(one).cloned().unwrap_or_default(),
            None => Transform::at(at).look_at(at + Vec3::new(to.x, 0., to.z)),
        };
        let changes = if group.changes.is_null() { json!({}) } else { group.changes.clone() };
        let name = group.prefab.rsplit('/').next().unwrap_or("foe");
        let Some(foe) = step.spawn(world, &group.prefab, name, changes) else { continue };
        // Who flies begins above the ground.
        let up = world.get::<Transform>(foe).map_or(0., |own| f64::from(own.position.y));
        world.insert(foe, Transform { position: at + Vec3::UP * up, ..turn });
        if let Some(one) = asleep {
            world.despawn(one);
        } else {
            step.effect(world, "machine-comes", at + Vec3::UP);
        }
        // It is after the player from now on, and never gives up.
        if let (Some(name), Some(own)) = (world.name(player).map(str::to_owned), world.get_mut::<Enemy>(foe)) {
            own.hunts = name;
        }
        cue.now.foes.push(foe);
    }
}

/// Write some fields of an entity, as a scene does.
fn set(world: &mut World, one: Entity, value: &Value) {
    fn write(world: &mut World, one: Entity, path: &mut Vec<String>, value: &Value) {
        match value {
            Value::Object(fields) if path.is_empty() || !fields.is_empty() => {
                for (name, value) in fields {
                    path.push(name.clone());
                    write(world, one, path, value);
                    path.pop();
                }
            }
            value => {
                let rest: Vec<&str> = path[1..].iter().map(String::as_str).collect();
                world.set_component(one, &path[0], &rest, value, &mut Reader::tolerant());
            }
        }
    }
    write(world, one, &mut Vec::new(), value);
}

/// Whether somebody is in a cell with one of these letters.
fn stands_on(world: &World, who: Entity, letters: &str) -> bool {
    let at = world.global(who).origin;
    letters.chars().flat_map(|letter| plan::find(world, letter)).any(|place| {
        let way = at - place.at;
        way.x.abs() < 1.55 && way.z.abs() < 1.55 && way.y > -0.6 && way.y < 2.4
    })
}

/// The leaves of the doors at a letter, and where they are.
pub fn leaves(world: &World, letters: &str) -> Vec<(Entity, Vec3)> {
    let places: Vec<Vec3> = letters.chars().flat_map(|letter| plan::find(world, letter)).map(|own| own.at).collect();
    let near = |at: Vec3| places.iter().copied().find(|place| place.distance_to(at) < 1.6);
    let doors = world.all::<Opens>().filter_map(|(one, _)| Some((one, world.parent(one)?)));
    doors.filter_map(|(one, door)| Some((one, near(world.global(door).origin)?))).collect()
}

/// Lock doors, or open them again without a `why`. Their sign turns red or blue.
fn lock<C>(world: &mut World, step: &mut Step<C>, letters: &str, why: Option<&str>) {
    let mut heard = false;
    for (one, at) in leaves(world, letters) {
        let Some(opens) = world.get_mut::<Opens>(one) else { continue };
        if opens.key.is_empty() == why.is_none() {
            continue;
        }
        opens.key = why.unwrap_or_default().to_owned();
        if !heard && step.seconds > 1. {
            step.sound(if why.is_some() { "door-locked" } else { "door-unlock" }, at);
            heard = true;
        }
        let door = world.parent(one).unwrap_or(one);
        let color = Color::hex(if why.is_some() { 0xff4030ff } else { 0x59e0ffff });
        for part in world.children(door).to_vec() {
            if world.name(part).is_some_and(|name| name.ends_with("sign")) {
                if let Some(material) = world.get_mut::<Material>(part) {
                    material.emission = color;
                }
                if let Some(light) = world.get_mut::<Light>(part) {
                    light.color = color;
                }
            }
        }
    }
}

/// The locked door before which somebody stands, and why it is locked.
pub fn locked(world: &World, who: Entity) -> Option<(Vec3, String)> {
    let at = world.global(who).origin;
    let doors = world.all::<Opens>().filter(|(_, opens)| !opens.key.is_empty() && opens.key != FIGHT);
    let near = doors.filter_map(|(one, opens)| Some((world.global(world.parent(one)?).origin, opens.key.clone())));
    near.filter(|(door, _)| door.distance_to(at) < 3.2)
        .min_by(|a, b| a.0.distance_to(at).total_cmp(&b.0.distance_to(at)))
}

/// Of all that counts in this level, such as `crew`: how many there are.
pub fn count(world: &World, what: &str) -> usize {
    world.all::<Cue>().filter(|(_, cue)| cue.counts == what).count()
}

/// Where the player has to go next, for the bots and for the sign: the first cue that waits only for a place, a thing or a
/// hand.
pub fn next(world: &World, things: &[String]) -> Option<Vec3> {
    let over: BTreeSet<String> =
        world.all::<Cue>().filter(|(_, cue)| cue.now.over).map(|(one, _)| world.label(one)).collect();
    let open = world.all::<Cue>().filter(|(_, cue)| {
        cue.now.ticks.is_none() && cue.counts.is_empty() && cue.after.iter().all(|name| over.contains(name))
    });
    for (one, cue) in open {
        if !cue.has.is_empty() && !things.contains(&cue.has) {
            let lies = world.all::<crate::kit::pickup::Pickup>().find(|(_, own)| own.what == cue.has);
            if let Some((thing, _)) = lies {
                return Some(world.global(thing).origin);
            }
        }
        if cue.by_hand {
            return Some(world.global(one).origin);
        }
        let place = cue.on.chars().flat_map(|letter| plan::find(world, letter)).next();
        if let Some(place) = place {
            return Some(place.at);
        }
    }
    None
}

pub fn types(types: &mut Types) {
    types.add::<Cue>().add::<Sleeper>();
}
