//! What opens and closes in a level: doors, gates, lids, levers, lifts and spikes. Also crates that go to pieces, and
//! places that hurt.
use super::health::{self, Blow, Health, Hit};
use super::pickup::{self, Usable};
use agentengine_game::physics::{Filter, Shape};
use agentengine_game::prelude::*;
use std::collections::BTreeMap;

pub fn types(types: &mut Types) {
    types.add::<Opens>();
    types.add::<Breaks>();
    types.add::<Hurts>();
}

/// Something that goes to another place and back: a door turns around its origin, a gate sinks, a lift rises. Where it
/// is in the scene, it is closed. With a collider it also needs `body.kind = "kinematic"`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Opens {
    /// Whether it should be open. A script, a test and a player set this.
    pub wish: bool,
    pub by: By,
    /// How near somebody has to be for `near` and `hand`, in metres from the middle of its collider.
    #[reflect(min = 0)]
    pub reach: f32,
    /// How it is turned when it is open, in degrees around its own axes: `[0, 105, 0]`.
    pub turn: Vec3,
    /// How far it moves until it is open, in metres along its own axes.
    pub shift: Vec3,
    /// How long it takes.
    #[reflect(min = 0)]
    pub seconds: f32,
    /// It turns away from whoever opens it, to one side or to the other.
    pub away: bool,
    /// It is locked, and wants this key. An empty name is not locked.
    pub key: String,
    /// Those with the same name open together: a lever with `by = "hand"`, and a gate that waits for it.
    pub group: String,
    /// Once open, it does not close again.
    pub stays: bool,
    /// When it opens, and shortly before it is shut. Empty names are silent.
    pub sounds: [String; 2],
    /// How far it is open, from 0 to 1.
    #[reflect(min = 0, max = 1, live)]
    pub open: f32,
    /// To which side it turns now: 1, or -1 against `turn`.
    #[reflect(memory)]
    pub side: f32,
    /// Its place when it is closed.
    #[reflect(memory)]
    pub shut: Option<Transform>,
    /// The leaf of a door that turns to the side lets people through while it is open, or it would catch somebody
    /// between it and the wall. With this it stands in the way.
    #[reflect(added)]
    pub firm: bool,
    /// Its collider is a sensor for this reason.
    #[reflect(added, memory)]
    pub passes: bool,
}

/// Who opens and closes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum By {
    /// Whoever sets `wish`: your code, or another one of its `group`.
    #[default]
    Wish,
    /// It opens for everybody with a `character` or a `walker` who is within `reach`.
    Near,
    /// Somebody who stands within `reach`. It is `usable` then, as all that `system/pickup` knows, and [`step`] answers.
    Hand,
    /// It is open for so many seconds, then shut for so many, again and again. The third number lets it begin later.
    Beat([f32; 3]),
}

impl Default for Opens {
    fn default() -> Self {
        Self {
            wish: false,
            by: By::Wish,
            reach: 1.8,
            turn: Vec3::ZERO,
            shift: Vec3::ZERO,
            seconds: 0.4,
            away: false,
            key: String::new(),
            group: String::new(),
            stays: false,
            sounds: Default::default(),
            open: 0.,
            side: 1.,
            shut: None,
            firm: false,
            passes: false,
        }
    }
}

/// It goes to pieces when its `health` is down, and may leave something behind.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Breaks {
    /// Of `assets/effects`.
    pub effect: String,
    pub sound: String,
    /// A prefab that is left where it stood, or one of several. The entity has its name: `key`, `key-2`.
    pub loot: Vec<String>,
    /// How often it leaves something, from 0 to 1.
    #[reflect(min = 0, max = 1)]
    pub chance: f32,
}

impl Default for Breaks {
    fn default() -> Self {
        Self { effect: "splinters".into(), sound: "crate-break".into(), loot: Vec::new(), chance: 1. }
    }
}

/// A box that hurts everybody with `health` who is in it: spikes, lava, a fire. It moves with its entity.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Hurts {
    /// Points for each blow.
    #[reflect(min = 0)]
    pub harm: f32,
    /// Such as `fire`, for `takes` of a `health`.
    pub kind: String,
    pub size: Vec3,
    /// The middle of the box, seen from the entity.
    pub offset: Vec3,
    /// Seconds until it hurts the same one again.
    #[reflect(min = 0)]
    pub every: f32,
    /// How fast it throws them up, in metres per second.
    pub push: f32,
    /// Who was hurt, and in which tick.
    #[reflect(memory)]
    pub last: Vec<(Entity, u64)>,
}

impl Default for Hurts {
    fn default() -> Self {
        Self {
            harm: 20.,
            kind: String::new(),
            size: Vec3::splat(1.),
            offset: Vec3::ZERO,
            every: 1.,
            push: 0.,
            last: Vec::new(),
        }
    }
}

/// What has happened in a tick.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Done {
    /// Those that begin to open, for a chest that gives something.
    pub opened: Vec<Entity>,
    /// Those that are shut again.
    pub closed: Vec<Entity>,
    /// Where something went to pieces, and what it left.
    pub broken: Vec<(Vec3, Option<Entity>)>,
    pub hits: Vec<Hit>,
    /// Who has used what, although it is locked. Open it with [`touch`] and the keys that they have.
    pub locked: Vec<(Entity, Entity)>,
}

/// What [`touch`] did.
#[derive(Clone, Debug, PartialEq)]
pub enum Touch {
    /// It cannot be opened by hand.
    Nothing,
    Opens,
    Closes,
    /// It wants a key with this name.
    Locked(String),
}

/// Everybody who can open a door by coming near.
fn people(world: &World) -> Vec<Vec3> {
    let walkers = world.all::<Walker>().map(|(entity, _)| entity).filter(|entity| !world.has::<Character>(*entity));
    let all = world.all::<Character>().map(|(entity, _)| entity).chain(walkers);
    all.map(|entity| world.global(entity).origin).collect()
}

/// The middle of what is closed.
fn middle(world: &World, entity: Entity, opens: &Opens) -> Vec3 {
    let offset = world.get::<Collider>(entity).map_or(Vec3::ZERO, |collider| collider.offset);
    let own = opens.shut.or_else(|| world.get(entity).copied()).unwrap_or_default();
    let place = own.matrix() * offset;
    world.parent(entity).map_or(place, |parent| world.global(parent) * place)
}

/// Not somebody in the storey above or below.
fn is_near(one: Vec3, other: Vec3, reach: f32) -> bool {
    let way = one - other;
    way.y.abs() < 1.9 && Vec3::new(way.x, 0., way.z).length() <= f64::from(reach)
}

/// What somebody can open or close by hand from where they stand: the nearest one. A game shows the key to press there.
pub fn nearest(world: &World, who: Entity) -> Option<Entity> {
    let from = world.global(who).origin;
    let usable = |opens: &Opens| opens.by == By::Hand && !(opens.stays && opens.wish);
    let all = world.all::<Opens>().filter(|(_, opens)| usable(opens));
    let all = all.map(|(entity, opens)| (entity, middle(world, entity, opens), opens.reach));
    let near = all.filter(|(_, at, reach)| is_near(*at, from, *reach));
    near.min_by(|(_, one, _), (_, other, _)| (*one - from).length().total_cmp(&(*other - from).length()))
        .map(|(it, ..)| it)
}

/// Open or close something by hand. `keys` are those that somebody has. A lock that was opened stays open.
pub fn touch<C>(world: &mut World, step: &mut Step<C>, what: Entity, keys: &[&str]) -> Touch {
    // This is the answer if somebody has just used it, and there shall be no second one.
    pickup::answer(world, what);
    let Some(at) = world.get::<Opens>(what).map(|opens| middle(world, what, opens)) else { return Touch::Nothing };
    let Some(opens) = world.get_mut::<Opens>(what) else { return Touch::Nothing };
    if !opens.key.is_empty() {
        if !keys.contains(&opens.key.as_str()) {
            step.sound("door-locked", at);
            return Touch::Locked(opens.key.clone());
        }
        opens.key.clear();
        step.sound("door-unlock", at);
    }
    if opens.by != By::Hand || opens.stays && opens.wish {
        return Touch::Nothing;
    }
    opens.wish = !opens.wish;
    if opens.wish { Touch::Opens } else { Touch::Closes }
}

/// Once in each `step`, before `step.physics`: move what opens and closes, hurt who stands in spikes, and take away
/// what is broken. It tells what has happened.
pub fn step<C>(world: &mut World, step: &mut Step<C>, physics: &Physics) -> Done {
    let mut done = Done::default();
    if step.is_frozen(world) {
        return done;
    }
    offer(world, step, &mut done);
    open(world, step, &mut done);
    hurt(world, step, physics, &mut done);
    take_broken(world, step, &mut done);
    done
}

/// What opens by hand is one of all things that somebody can use, with one key and one hint for all of them.
fn offer<C>(world: &mut World, step: &mut Step<C>, done: &mut Done) {
    for entity in world.having::<&Opens>() {
        let Some(opens) = world.get::<Opens>(entity).filter(|own| own.by == By::Hand) else { continue };
        let on = !(opens.stays && opens.wish);
        let (open, close) = if opens.group.is_empty() { ("Open", "Close") } else { ("Use", "Use") };
        let (text, is_locked) = (if opens.wish { close } else { open }, !opens.key.is_empty());
        let reach = opens.reach;
        let at = world.get::<Collider>(entity).map_or(Vec3::ZERO, |own| own.offset);
        match world.get_mut::<Usable>(entity) {
            Some(own) => {
                own.on = on;
                // The scene can have words of its own for it.
                if [open, close].contains(&own.text.as_str()) && own.text != text {
                    own.text = text.into();
                }
            }
            None => drop(world.insert(entity, Usable { text: text.into(), at, reach, on, ..Usable::default() })),
        }
        let Some(who) = pickup::answer(world, entity) else { continue };
        if is_locked {
            done.locked.push((who, entity));
        } else {
            touch(world, step, entity, &[]);
        }
    }
}

fn open<C>(world: &mut World, step: &mut Step<C>, done: &mut Done) {
    let people = people(world);
    let all: Vec<(Entity, Vec3)> = world.all::<Opens>().map(|(it, opens)| (it, middle(world, it, opens))).collect();
    // What each group wants: whether one of those that somebody can open is open.
    let mut groups: BTreeMap<String, bool> = BTreeMap::new();
    for (entity, at) in &all {
        let Some(opens) = world.get_mut::<Opens>(*entity) else { continue };
        match opens.by {
            By::Wish => continue,
            By::Hand => {}
            By::Near => {
                opens.wish = opens.key.is_empty()
                    && (people.iter().any(|who| is_near(*who, *at, opens.reach)) || opens.stays && opens.wish);
            }
            By::Beat([open, shut, later]) => {
                let round = f64::from(open + shut).max(Tick::DT);
                opens.wish = (step.time - f64::from(later)).rem_euclid(round) >= f64::from(shut);
            }
        }
        if !opens.group.is_empty() {
            *groups.entry(opens.group.clone()).or_default() |= opens.wish;
        }
    }
    for (entity, at) in all {
        let is_solid = world.has::<Collider>(entity);
        // A part at the place of what it belongs to may have none.
        let place = world.get::<Transform>(entity).copied().unwrap_or_default();
        let Some(opens) = world.get_mut::<Opens>(entity) else { continue };
        if opens.by == By::Wish
            && let Some(wish) = groups.get(&opens.group)
        {
            opens.wish = *wish || opens.stays && opens.wish;
        }
        let shut = *opens.shut.get_or_insert(place);
        let before = opens.open;
        // It does not close on somebody.
        let is_held = is_solid && !matches!(opens.by, By::Beat(_)) && people.iter().any(|who| is_near(*who, at, 0.8));
        let by = (Tick::DT / f64::from(opens.seconds).max(Tick::DT)) as f32;
        opens.open = match opens.wish {
            true => (before + by).min(1.),
            false if is_held => before,
            false => (before - by).max(0.),
        };
        if opens.open == before {
            continue;
        }
        let from_middle = world.get::<Collider>(entity).map_or(Vec3::ZERO, |collider| collider.offset);
        let above = world.parent(entity).map_or(Quat::IDENTITY, |it| world.global(it).basis.get_rotation_quaternion());
        let around = above * shut.rotation;
        let Some(opens) = world.get_mut::<Opens>(entity) else { continue };
        let sound = if before == 0. {
            let first = people.iter().min_by(|a, b| (**a - at).length().total_cmp(&(**b - at).length()));
            opens.side = match first {
                Some(who) if opens.away => side(opens.turn, around.inverse() * (*who - at), from_middle),
                _ => 1.,
            };
            done.opened.push(entity);
            &opens.sounds[0]
        } else if before >= 0.3 && opens.open < 0.3 {
            &opens.sounds[1]
        } else {
            ""
        };
        if !sound.is_empty() {
            step.sound(sound, at);
        }
        if opens.open == 0. {
            done.closed.push(entity);
        }
        let share = opens.open * opens.open * (3. - 2. * opens.open);
        let turn = opens.turn * f64::from(share * opens.side);
        let axis = turn.normalized();
        let mut place = shut;
        place.position += shut.rotation * (opens.shift * f64::from(share));
        place = place.turned(axis, turn.length() as f32);
        let is_leaf =
            opens.turn.y != 0. && opens.turn.x == 0. && opens.turn.z == 0. && !matches!(opens.by, By::Beat(_));
        let (passes, passed) = (is_leaf && !opens.firm && opens.open > 0.3, opens.passes);
        world.insert(entity, place);
        if passes != passed
            && let Some(collider) = world.get_mut::<Collider>(entity).filter(|own| own.sensor == passed)
        {
            collider.sensor = passes;
            world.get_mut::<Opens>(entity).into_iter().for_each(|own| own.passes = passes);
        }
    }
}

/// To which side something turns away from somebody who is seen from it.
fn side(turn: Vec3, who: Vec3, offset: Vec3) -> f32 {
    if turn.cross(offset).dot(who) > 0. { -1. } else { 1. }
}

fn hurt<C>(world: &mut World, step: &mut Step<C>, physics: &Physics, done: &mut Done) {
    let all: Vec<(Entity, Hurts)> = world.all::<Hurts>().map(|(entity, hurts)| (entity, hurts.clone())).collect();
    for (entity, hurts) in all {
        let own = world.global(entity);
        let place =
            Transform { position: own * hurts.offset, rotation: own.basis.get_rotation_quaternion(), scale: Vec3::ONE };
        let inside = physics.overlap(&Shape::Box { size: hurts.size }, &place, &Filter::all().without(entity));
        let mut who: Vec<Entity> = inside.into_iter().filter_map(|part| health::owner(world, part)).collect();
        who.dedup();
        let now = step.tick.0;
        let wait = (f64::from(hurts.every) / Tick::DT) as u64;
        let mut last = hurts.last;
        last.retain(|(_, tick)| tick + wait > now);
        for to in who {
            if last.iter().any(|(known, _)| *known == to) {
                continue;
            }
            let at = world.global(to).origin;
            let (to, by, harm, kind) = (Some(to), Some(entity), hurts.harm, hurts.kind.clone());
            let mut blow = Blow { to, by, harm, kind, at, ..Blow::default() };
            blow.push = Vec3::UP * f64::from(hurts.push);
            let hit = health::hurt(world, blow);
            if hit.is_hurt() {
                last.extend(to.map(|to| (to, now)));
                done.hits.push(hit);
            }
        }
        if let Some(hurts) = world.get_mut::<Hurts>(entity) {
            hurts.last = last;
        }
    }
}

fn take_broken<C>(world: &mut World, step: &mut Step<C>, done: &mut Done) {
    let is_down = |entity: &Entity| world.get::<Health>(*entity).is_some_and(Health::is_down);
    let all: Vec<Entity> = world.all::<Breaks>().map(|(entity, _)| entity).filter(is_down).collect();
    for entity in all {
        let Some(breaks) = world.get::<Breaks>(entity).cloned() else { continue };
        let place = world.global(entity);
        let at = place * world.get::<Collider>(entity).map_or(Vec3::ZERO, |collider| collider.offset);
        world.despawn(entity);
        if !breaks.effect.is_empty() {
            step.effect(world, &breaks.effect, at);
        }
        if !breaks.sound.is_empty() {
            step.sound(&breaks.sound, at);
        }
        let mut random = Random::new(step.tick.0).fork(&world.label(entity));
        let loot = random.pick(&breaks.loot).cloned().filter(|_| random.chance(f64::from(breaks.chance)));
        let left = loot.and_then(|prefab| {
            let name = prefab.rsplit('/').next().unwrap_or(&prefab);
            step.spawn(world, &prefab, name, place.origin)
        });
        done.broken.push((at, left));
    }
}
