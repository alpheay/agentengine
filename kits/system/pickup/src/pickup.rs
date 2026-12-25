//! Things that lie around and want to be taken, and what everything that somebody can use has in common: doors, chests,
//! people and things on the ground.
use agentengine_game::Hidden;
use agentengine_game::animation::Attached;
use agentengine_game::math::{Transform3D, real};
use agentengine_game::prelude::*;
use agentengine_game::sprite::View2;
use agentengine_game::ui::{Align, Key, Pad};
use agentengine_game::world::{Maker, Parts};
use agentengine_game::{Eye, Spot};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

/// Somebody can use this when they stand before it: `usable = { text = "Open" }`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Usable {
    /// What one does with it: `Open`, `Talk`, `Take`. The player reads it.
    pub text: String,
    /// What it is, behind the text. It can stay empty.
    pub name: String,
    /// How near somebody has to be, in metres on the ground.
    #[reflect(min = 0)]
    pub reach: f32,
    /// Its middle, seen from the entity. The reach counts from there, and the text stands above it.
    pub at: Vec3,
    /// From how many degrees to each side of its front, -Z, it can be used. 180 is from everywhere.
    #[reflect(min = 0, max = 180)]
    pub front: f32,
    /// Of several in reach, the higher one is meant first.
    pub rank: i32,
    /// Switched off, nobody can use it.
    pub on: bool,
    /// Who has just used it. [`touch`] writes it, whoever answers takes it away, and [`step`] forgets it after a tick.
    #[reflect(live)]
    pub by: Option<Entity>,
    /// Ticks since then.
    #[reflect(live)]
    pub since: u32,
}

impl Default for Usable {
    fn default() -> Self {
        Self {
            text: "Use".into(),
            name: String::new(),
            reach: 1.8,
            at: Vec3::new(0., 0.9, 0.),
            front: 180.,
            rank: 0,
            on: true,
            by: None,
            since: 0,
        }
    }
}

/// Lies around, turns and shines until somebody takes it: `prefab = "pickup"` and
/// `pickup = { what = "coin", count = 5, look = "treasure/coin" }`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Pickup {
    /// What the game gets to know. `system/inventory` looks for a file with this name in `assets/items`.
    pub what: String,
    #[reflect(min = 1)]
    pub count: u32,
    /// The prefab that is seen. It becomes the part `thing`. A scene can also say `parts.thing` itself, for a sprite in a
    /// flat world, and without both the entity itself is what turns.
    pub look: String,
    /// How that prefab lies, seen from the place where the thing floats.
    pub lies: Transform,
    pub by: By,
    /// Seconds until it lies there again after somebody took it. 0 is never.
    #[reflect(min = 0)]
    pub again: f32,
    /// How high it floats above its place, in metres.
    pub height: f32,
    /// How far it rises and sinks, in metres.
    #[reflect(min = 0)]
    pub bob: f32,
    /// How fast it turns, in degrees per second.
    pub spin: f32,
    /// How long it flies to whoever takes it, in seconds.
    #[reflect(min = 0)]
    pub flight: f32,
    /// When it is taken. Empty is silent.
    pub sound: String,
    /// Of `assets/effects`, where it arrives. Empty shows nothing.
    pub effect: String,
    /// What else belongs to it, for the game: how worn it is, or who has made it.
    pub own: BTreeMap<String, Value>,
    #[reflect(live)]
    pub state: State,
    /// Ticks since the state began.
    #[reflect(live)]
    pub ticks: u32,
    /// Has dropped it or had no room, and gets it only after going away from it.
    #[reflect(live)]
    pub not: Option<Entity>,
    /// Where the thing is without all movement.
    #[reflect(memory)]
    pub rest: Option<Transform>,
}

impl Maker for Pickup {
    fn make(&self, parts: &mut Parts) {
        if !self.look.is_empty() {
            // What a hand can hold hangs on a bone, and here is none.
            let table = json!({"prefab": self.look, "transform": self.lies.to_value(), "attached": {"bone": ""}});
            parts.add("thing", table, "look");
        }
    }
}

/// How somebody takes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum By {
    /// By walking over it.
    #[default]
    Walk,
    /// By using it: it gets a [`Usable`] by itself.
    Hand,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum State {
    #[default]
    Lies,
    /// Comes from this place in a curve, such as out of a hand or a chest.
    Falls(Vec3),
    /// On its way to somebody who has it already.
    Flies(Entity),
    /// Not there, until it comes again.
    Gone,
}

impl Default for Pickup {
    fn default() -> Self {
        Self {
            what: String::new(),
            count: 1,
            look: String::new(),
            lies: Transform::default(),
            by: By::Walk,
            again: 0.,
            height: 0.6,
            bob: 0.06,
            spin: 80.,
            flight: 0.32,
            sound: "pick-up".into(),
            effect: "pickup-taken".into(),
            own: BTreeMap::new(),
            state: State::Lies,
            ticks: 0,
            not: None,
            rest: None,
        }
    }
}

/// Takes what lies around by walking over it: `taker = {}` beside the player.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Taker {
    /// How near a thing has to be, in metres on the ground.
    #[reflect(min = 0)]
    pub reach: f32,
    /// Only these, by `what`. Empty takes everything.
    pub only: Vec<String>,
    /// Where things fly to, seen from the entity.
    pub at: Vec3,
}

impl Default for Taker {
    fn default() -> Self {
        Self { reach: 1.1, only: Vec::new(), at: Vec3::new(0., 1., 0.) }
    }
}

/// Somebody took something in this tick.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Taken {
    pub who: Entity,
    /// The entity that lay there. It still flies for a moment.
    pub thing: Entity,
    pub what: String,
    pub count: u32,
    pub own: BTreeMap<String, Value>,
}

pub fn types(types: &mut Types) {
    types.add::<Usable>();
    types.add_maker::<Pickup>();
    types.add::<Taker>();
}

/// Adds the key `use`, except if the game has it already. Then, in `controls`:
/// `if input.pressed("use") { send.push(Command::Use); }`.
pub fn keys(bindings: &mut Bindings) {
    if !bindings.actions().contains_key("use") {
        bindings.action("use", ["e", "pad west"]).label("use", "Use, open, talk, take");
    }
}

/// Where somebody is, in space or in a flat world.
fn place(world: &World, entity: Entity) -> Vec3 {
    match world.get::<Transform2>(entity) {
        Some(own) => Vec3::new(own.position.x, own.position.y, 0.),
        None => world.global(entity).origin,
    }
}
fn is_flat(world: &World, entity: Entity) -> bool {
    world.has::<Transform2>(entity)
}

/// How far two places are from each other along the ground. In space somebody in another storey is out of reach.
fn far(one: Vec3, other: Vec3, flat: bool) -> f64 {
    let way = one - other;
    match flat {
        true => way.length(),
        false if way.y.abs() > 1.9 => f64::INFINITY,
        false => Vec3::new(way.x, 0., way.z).length(),
    }
}

/// The middle of what somebody can use.
pub fn middle(world: &World, entity: Entity) -> Vec3 {
    let at = world.get::<Usable>(entity).map_or(Vec3::ZERO, |own| own.at);
    if is_flat(world, entity) { place(world, entity) + Vec3::new(at.x, at.y, 0.) } else { world.global(entity) * at }
}

/// What somebody would use now: of all in reach, the one before them and near. Show it with [`prompt`], and use it with
/// [`touch`].
pub fn nearest(world: &World, who: Entity) -> Option<Entity> {
    let (from, flat) = (place(world, who), is_flat(world, who));
    let ahead = -world.global(who).basis.z();
    let cost = |entity: Entity, own: &Usable| {
        let lies = world.get::<Pickup>(entity).is_none_or(|thing| thing.state == State::Lies);
        if !own.on || !lies || entity == who || flat != is_flat(world, entity) || world.has::<Hidden>(entity) {
            return None;
        }
        let at = middle(world, entity);
        // The feet of somebody and the middle of a thing are never at the same height.
        let foot = if flat { at } else { Vec3::new(at.x, place(world, entity).y, at.z) };
        let distance = far(foot, from, flat);
        if distance > f64::from(own.reach) {
            return None;
        }
        // Whoever stands in the middle of it is on no side.
        if own.front < 180. && !flat && distance > 0.3 {
            let (front, way) = (-world.global(entity).basis.z(), from - at);
            if angle(front, way) > f64::from(own.front) {
                return None;
            }
        }
        // What lies behind the back counts as farther away than what one looks at.
        let turned = if flat || distance < 0.2 { 0. } else { angle(ahead, at - from) / 180. };
        Some((-own.rank, distance * (1. + turned * 2.) + turned))
    };
    let all = world.all::<Usable>().filter_map(|(entity, own)| Some((cost(entity, own)?, entity)));
    all.min_by(|((rank, one), _), ((other_rank, other), _)| rank.cmp(other_rank).then(one.total_cmp(other)))
        .map(|(_, entity)| entity)
}

/// Degrees between two directions on the ground.
fn angle(one: Vec3, other: Vec3) -> f64 {
    let turn = |way: Vec3| real::atan2(way.x(), way.z());
    let between = (turn(one) - turn(other)).abs();
    between.min(TAU - between).to_degrees()
}

/// Use what is [`nearest`]. It gets [`Usable::by`], and in the same tick each part of the game that knows such a thing
/// answers: a thing on the ground is taken, `system/inventory` opens a chest, `level/doors` a door, `level/home` lets
/// them sit down, and `system/dialogue` begins the talk. What nobody knows is for the game: compare what this returns.
pub fn touch(world: &mut World, who: Entity) -> Option<Entity> {
    let it = nearest(world, who)?;
    let own = world.get_mut::<Usable>(it)?;
    (own.by, own.since) = (Some(who), 0);
    Some(it)
}

/// The answer to a [`touch`]: who has used this, if somebody has, and only once.
pub fn answer(world: &mut World, it: Entity) -> Option<Entity> {
    world.get::<Usable>(it)?.by?;
    world.get_mut::<Usable>(it)?.by.take()
}

/// The part that is seen, or the thing itself.
pub fn shown(world: &World, thing: Entity) -> Entity {
    part(world, thing, "thing").unwrap_or(thing)
}
fn part(world: &World, thing: Entity, name: &str) -> Option<Entity> {
    let is = |child: &&Entity| world.name(**child).and_then(|own| own.rsplit('.').next()) == Some(name);
    world.children(thing).iter().find(is).copied()
}

/// Once in each step, after `step.physics`. Tells who has taken what. What there is no room for goes back with
/// [`refuse`].
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Vec<Taken> {
    if step.is_frozen(world) {
        return Vec::new();
    }
    let mut all = Vec::new();
    world.each::<&mut Pickup>(|entity, own| {
        own.ticks = own.ticks.saturating_add(1);
        all.push(entity);
    });
    let mut taken = Vec::new();
    for &thing in &all {
        go_on(world, step, thing);
        taken.extend(take(world, thing));
    }
    for &thing in &all {
        // Some of them have arrived.
        if world.contains(thing) {
            pose(world, step.tick, thing);
        }
    }
    // A wish that nobody has answered in a whole tick is over.
    let old = world.all::<Usable>().filter(|(_, own)| own.by.is_some()).map(|(entity, _)| entity).collect::<Vec<_>>();
    for entity in old {
        let own = world.get_mut::<Usable>(entity).unwrap();
        own.since += 1;
        if own.since > 1 {
            own.by = None;
        }
    }
    taken
}

/// Falling ends, a flight ends, and what is gone comes again.
fn go_on<C>(world: &mut World, step: &mut Step<C>, thing: Entity) {
    let own = world.get::<Pickup>(thing).unwrap();
    if !own.look.is_empty() && own.rest.is_none() && part(world, thing, "thing").is_none() {
        // A scene has made this part already. Here a program has made the thing.
        let (look, lies) = (own.look.clone(), own.lies);
        let name = world.name(thing).map_or("thing".into(), |name| format!("{name}.thing"));
        if let Some(seen) = step.spawn(world, &look, &name, lies) {
            let _ = world.attach(seen, Some(thing));
        }
    }
    let own = world.get::<Pickup>(thing).unwrap();
    let seconds = f64::from(own.ticks) * step.seconds;
    match own.state {
        State::Lies if own.by == By::Hand && !world.has::<Usable>(thing) => {
            let at = Vec3::new(0., own.height, 0.);
            world.insert(thing, Usable { text: "Take".into(), reach: 1.5, at, ..Usable::default() });
        }
        State::Lies => {}
        State::Falls(_) if seconds >= FALL => change(world, thing, State::Lies),
        State::Falls(_) => {}
        State::Flies(who) if seconds < f64::from(own.flight) && world.contains(who) => {
            if own.ticks == 1 && !own.sound.is_empty() {
                let sound = own.sound.clone();
                sound_at(world, step, thing, &sound);
            }
        }
        State::Flies(who) => {
            let (again, effect) = (own.again, own.effect.clone());
            if !effect.is_empty() && world.contains(who) {
                let at = place(world, who) + world.get::<Taker>(who).map_or(Vec3::ZERO, |own| own.at);
                if is_flat(world, who) {
                    step.effect(world, &effect, Vec2::new(at.x, at.y));
                } else {
                    step.effect(world, &effect, at);
                }
            }
            if again > 0. {
                change(world, thing, State::Gone);
                world.insert(thing, Hidden);
            } else {
                world.despawn(thing);
            }
        }
        State::Gone if seconds >= f64::from(own.again) => {
            change(world, thing, State::Lies);
            world.remove::<Hidden>(thing);
            shine(world, thing, true);
        }
        State::Gone => {}
    }
}

fn change(world: &mut World, thing: Entity, state: State) {
    let own = world.get_mut::<Pickup>(thing).unwrap();
    (own.state, own.ticks) = (state, 0);
}

fn sound_at<C>(world: &World, step: &mut Step<C>, at: Entity, name: &str) {
    match world.get::<Transform2>(at) {
        Some(own) => step.sound(name, own.position),
        None => step.sound(name, world.global(at).origin),
    };
}

/// The light and the stars of a thing go out when somebody has it.
fn shine(world: &mut World, thing: Entity, on: bool) {
    for child in world.children(thing).to_vec() {
        if let Some(own) = world.get_mut::<Emitter>(child) {
            own.on = on;
        }
        if part(world, thing, "thing") != Some(child) && world.has::<Light>(child) {
            if on {
                world.remove::<Hidden>(child).map(drop)
            } else {
                world.insert(child, Hidden).map(drop)
            };
        }
    }
}

/// Whether somebody takes it now, by walking or by hand.
fn take(world: &mut World, thing: Entity) -> Option<Taken> {
    let own = world.get::<Pickup>(thing)?;
    if own.state != State::Lies || own.ticks < 2 {
        return None;
    }
    let (at, flat) = (place(world, thing), is_flat(world, thing));
    if let Some(who) = own.not {
        let reach = world.get::<Taker>(who).map_or(1., |own| own.reach);
        if !world.contains(who) || far(at, place(world, who), flat) > f64::from(reach) + 0.35 {
            world.get_mut::<Pickup>(thing)?.not = None;
        }
    }
    let own = world.get::<Pickup>(thing)?;
    let who = match own.by {
        By::Hand => answer(world, thing)?,
        By::Walk => {
            let near = |who: Entity, taker: &Taker| {
                let wants = taker.only.is_empty() || taker.only.contains(&own.what);
                let distance = far(at, place(world, who), flat);
                let is = wants && own.not != Some(who) && flat == is_flat(world, who);
                (is && distance <= f64::from(taker.reach)).then_some((distance, who))
            };
            let all = world.all::<Taker>().filter_map(|(who, taker)| near(who, taker));
            all.min_by(|(one, _), (other, _)| one.total_cmp(other))?.1
        }
    };
    give(world, thing, who)
}

/// Somebody gets a thing, however far away it is: for a magnet, or for a test.
pub fn give(world: &mut World, thing: Entity, who: Entity) -> Option<Taken> {
    let own = world.get::<Pickup>(thing)?;
    if matches!(own.state, State::Flies(_) | State::Gone) {
        return None;
    }
    let taken = Taken { who, thing, what: own.what.clone(), count: own.count, own: own.own.clone() };
    change(world, thing, State::Flies(who));
    shine(world, thing, false);
    Some(taken)
}

/// There was no room for so many of what was taken. They lie there again, and wait until whoever wanted them has gone
/// away once. Call it in the same tick.
pub fn refuse(world: &mut World, taken: &Taken, rest: u32) {
    if rest == 0 || !world.has::<Pickup>(taken.thing) {
        return;
    }
    change(world, taken.thing, State::Lies);
    let own = world.get_mut::<Pickup>(taken.thing).unwrap();
    (own.count, own.not) = (rest, Some(taken.who));
    shine(world, taken.thing, true);
}

/// Something falls out of a hand, a chest or somebody who is beaten, from one place to another, and lies there. `by`
/// does not take it up again before going away. In space it is the prefab `pickup`, in a flat world `pickup-flat`. Say
/// what it looks like with [`Pickup::look`], if `system/inventory` does not know it.
pub fn throw<C>(
    world: &mut World,
    step: &mut Step<C>,
    what: &str,
    count: u32,
    ways: [Spot; 2],
    by: Option<Entity>,
) -> Option<Entity> {
    let (name, from) = (format!("{what}-lies"), ways[0]);
    let thing = match ways[1] {
        Spot::Space(at) => step.spawn(world, "pickup", &name, at)?,
        Spot::Flat(at) => step.spawn(world, "pickup-flat", &name, at)?,
    };
    let from = match from {
        Spot::Space(at) => at,
        Spot::Flat(at) => Vec3::new(at.x, at.y, 0.),
    };
    let own = world.get_mut::<Pickup>(thing)?;
    (own.what, own.count, own.not, own.state) = (what.into(), count.max(1), by, State::Falls(from));
    Some(thing)
}

/// Several things jump out of a place and lie around it, for a chest that breaks or a wolf that had a ring. The same
/// `seed` gives the same places.
pub fn scatter<C>(world: &mut World, step: &mut Step<C>, all: &[(String, u32)], from: Spot, seed: u64) -> Vec<Entity> {
    let mut made = Vec::new();
    for (index, (what, count)) in all.iter().enumerate() {
        let turn = (index as f64 + (seed % 97) as f64 * 0.31) * TAU * 0.382;
        let away = 0.75 + 0.22 * (index % 3) as f64;
        let (x, z) = ((real::sin(turn) * away) as f32, (real::cos(turn) * away) as f32);
        let to = match from {
            Spot::Space(at) => Spot::Space(at + Vec3::new(x, 0., z)),
            Spot::Flat(at) => Spot::Flat(at + Vec2::new(x, z)),
        };
        let high = match from {
            Spot::Space(at) => Spot::Space(at + Vec3::new(0., 0.5, 0.)),
            flat => flat,
        };
        made.extend(throw(world, step, what, *count, [high, to], None));
    }
    made
}

/// Seconds from a hand to the ground, with one small jump.
const FALL: f64 = 0.62;

/// Move what is seen of a thing.
fn pose(world: &mut World, tick: Tick, thing: Entity) {
    let it = shown(world, thing);
    if is_flat(world, thing) {
        return pose_flat(world, tick, thing, it);
    }
    let Some(now) = world.get::<Transform>(it).copied() else { return };
    if world.get::<Pickup>(thing).unwrap().rest.is_none() {
        // What a hand can hold hangs on a bone, and here is none.
        world.remove::<Attached>(it);
    }
    let own = world.get_mut::<Pickup>(thing).unwrap();
    let rest = *own.rest.get_or_insert(now);
    let own = own.clone();
    let time = clock(world, tick, thing);
    let turn = Quat::from_axis_angle(Vec3::UP, (f64::from(own.spin) * time).to_radians() % TAU);
    let alone = it == thing;
    let mut pose = rest;
    pose.rotation = turn * rest.rotation;
    pose.position = if alone { rest.position } else { turn * rest.position };
    pose.position.y += own.height + own.bob * real::sin(time * 2.4) as f32;
    let parent = if alone { world.parent(thing) } else { Some(thing) };
    let parent = parent.map_or(Transform3D::IDENTITY, |parent| world.global(parent));
    match own.state {
        State::Lies | State::Gone => {
            // It grows into its place when it comes again.
            let k = if own.again > 0. { (f64::from(own.ticks) / 14.).min(1.) } else { 1. };
            pose.scale *= if own.state == State::Gone { 0.01 } else { back(k).max(0.01) };
        }
        State::Falls(from) => {
            let from = parent.affine_inverse() * from;
            let (k, jump) = fall(f64::from(own.ticks) / 60. / FALL);
            pose.position = from.lerp(pose.position, k) + Vec3::UP * (jump * 0.7);
        }
        State::Flies(who) => {
            let target = world.get::<Taker>(who).map_or(Vec3::new(0., 1., 0.), |own| own.at);
            let target = parent.affine_inverse() * (place(world, who) + target);
            let k = (f64::from(own.ticks) / 60. / f64::from(own.flight).max(0.01)).clamp(0., 1.);
            let along = k * k * (3. - 2. * k) * 0.35 + k * k * k * 0.65;
            pose.position = pose.position.lerp(target, along) + Vec3::UP * (0.35 * real::sin(k * PI));
            pose.scale *= 1. - 0.72 * along;
        }
    }
    if let Some(place) = world.get_mut::<Transform>(it) {
        *place = pose;
    }
}

/// The same for a sprite: it rises and sinks, and does not turn.
fn pose_flat(world: &mut World, tick: Tick, thing: Entity, it: Entity) {
    let Some(now) = world.get::<Transform2>(it).copied() else { return };
    let own = world.get_mut::<Pickup>(thing).unwrap();
    let rest = own.rest.get_or_insert(Transform::at(Vec3::new(now.position.x, now.position.y, 0.))).position;
    let (own, rest) = (own.clone(), Vec2::new(rest.x, rest.y));
    let time = clock(world, tick, thing);
    let around = if it == thing { Vec2::ZERO } else { world.get::<Transform2>(thing).unwrap().position };
    let mut at = rest + Vec2::new(0., own.bob * real::sin(time * 2.4) as f32);
    let mut scale = 1.;
    match own.state {
        State::Lies => scale = if own.again > 0. { back((f64::from(own.ticks) / 14.).min(1.)).max(0.01) } else { 1. },
        State::Gone => {}
        State::Falls(from) => {
            let from = Vec2::new(from.x, from.y) - around;
            let (k, jump) = fall(f64::from(own.ticks) / 60. / FALL);
            at = from.lerp(at, k) + Vec2::new(0., jump as f32 * 0.7);
        }
        State::Flies(who) => {
            let target = place(world, who) + world.get::<Taker>(who).map_or(Vec3::ZERO, |own| own.at * 0.5);
            let k = (f64::from(own.ticks) / 60. / f64::from(own.flight).max(0.01)).clamp(0., 1.);
            at = at.lerp(Vec2::new(target.x, target.y) - around, k * k * k);
            scale = 1. - 0.6 * k * k;
        }
    }
    if let Some(place) = world.get_mut::<Transform2>(it) {
        place.position = at;
        place.scale = Vec2::splat(scale as f32);
    }
}

/// Seconds, a little different for each place, so that things beside each other do not move together.
fn clock(world: &World, tick: Tick, thing: Entity) -> f64 {
    let at = place(world, thing);
    tick.0 as f64 / 60. + (at.x() * 0.7 + at.y() * 0.9 + at.z() * 1.3).abs() % 7.
}
/// How far along a fall is, and how high its curve and its jump are.
fn fall(part: f64) -> (f64, f64) {
    let part = part.clamp(0., 1.);
    let (first, second) = ((part / 0.68).min(1.), ((part - 0.68) / 0.32).max(0.));
    (first, real::sin(first * PI) + if second > 0. { 0.18 * real::sin(second * PI) } else { 0. })
}
/// From 0 to 1, a little too far, and back.
fn back(part: f64) -> f64 {
    let rest = part - 1.;
    1. + 2.7 * rest * rest * rest + 1.7 * rest * rest
}

/// Shows what [`nearest`] is, with its key, above the thing itself. Call it in `ui` while the game runs:
/// `pickup::prompt(&self.world, hero, ui)`. Without a camera it is at the lower edge.
pub fn prompt(world: &World, who: Entity, ui: &mut Ui) {
    let Some((it, own)) = nearest(world, who).and_then(|it| Some((it, world.get::<Usable>(it)?))) else { return };
    let size = ui.size();
    let above = middle(world, it) + Vec3::new(0., 0.45, 0.);
    let at = if is_flat(world, it) {
        let seen = world.all::<Camera2>().any(|(_, camera)| camera.active);
        let look = seen.then(|| View2::of(world, None, [size.x as u32, size.y as u32]));
        look.map(|look| look.to_screen(Vec2::new(above.x, above.y)))
    } else {
        Eye::of(world).and_then(|eye| eye.project(above, size))
    };
    // It stays in the picture, also when the thing is at its edge.
    let (wide, high) = (300., 40.);
    let at = at.unwrap_or(Vec2::new(size.x / 2., size.y - 120.));
    let x = (at.x - wide / 2.).clamp(8., (size.x - wide - 8.).max(8.));
    let y = (at.y - high).clamp(8., (size.y - 150.).max(8.));
    ui.hud(|ui| {
        ui.anchor(Anchor::TopLeft).offset(x, y).width(wide).height(high).id("use").stack(|ui| {
            ui.anchor(Anchor::Center).padding_xy(14, 6).background(Color::hex(0x120e0ab8)).radius(20).row(|ui| {
                ui.gap(10).align(Align::Center).row(|ui| {
                    ui.color(Color::WHITE).prompt(Key::Char('e'), Pad::X, &own.text);
                    if !own.name.is_empty() {
                        ui.strong().color(Color::WHITE).label(&own.name);
                    }
                });
            });
        });
    });
}
