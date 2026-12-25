//! What a hit looks, sounds and feels like: small for a scratch, large for the last blow, and a clang for a shield.
use super::health::{Health, Hit, Outcome, Voice};
use super::moves;
use agentengine_game::particles::Emitter;
use agentengine_game::prelude::*;
use agentengine_game::reflect::Reader;
use agentengine_game::{Eye, Flash, Place, Rig, RigKind, Spot, Surface};
use std::collections::BTreeMap;

/// All numbers of it. `hit_feel = {}` on any entity, such as the camera, changes them for the whole game, and without one
/// they are these. Where there are two, the first is for a scratch and the second for a last blow.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct HitFeel {
    /// Ticks for which both stand frozen, who strikes and who is hit.
    pub pause: [u32; 2],
    /// Off for people who do not like it when the picture shakes.
    pub shakes: bool,
    /// How much.
    pub shake: [f32; 2],
    /// Off for people who do not like flashes.
    pub flashes: bool,
    /// What the body flashes in, and for how many ticks.
    pub flash: Color,
    pub flash_ticks: [u32; 2],
    /// How far the body gives way.
    pub flinch: [f32; 2],
    /// Of the push of the blow. 0 lets everybody stand.
    #[reflect(min = 0)]
    pub push: f32,
    /// For how many ticks a push goes on.
    pub push_ticks: u32,
    /// Of a controller, for blows that hurt or come from whom the camera follows.
    pub rumble: [f32; 2],
    pub volume: f32,
    /// A blow that takes this part of the whole health counts as a hard one.
    #[reflect(min = 0, max = 1)]
    pub hard: f32,
    /// The effect at the place of the hit, by the `surface` of whoever is hit, or by the `kind` of the blow, which comes
    /// first. Without a line for it the one called `other` counts.
    pub effects: BTreeMap<String, String>,
    /// The effect around somebody for as long as an ailment of this kind goes on.
    pub ails: BTreeMap<String, String>,
    /// The sounds in the same way. Those of a shield are called `blocked`, `parried` and `broken`. `hard` comes on top of
    /// hard blows, and `fall` when somebody who died reaches the ground.
    pub sounds: BTreeMap<String, String>,
}

impl Default for HitFeel {
    fn default() -> Self {
        let table = |lines: &[(&str, &str)]| {
            lines.iter().map(|(name, what)| ((*name).to_owned(), (*what).to_owned())).collect()
        };
        Self {
            pause: [3, 10],
            shakes: true,
            shake: [0.12, 0.42],
            flashes: true,
            flash: Color::hex(0xfff0d822),
            flash_ticks: [3, 5],
            flinch: [0.45, 1.1],
            push: 1.,
            push_ticks: 14,
            rumble: [0.25, 0.8],
            volume: 1.,
            hard: 0.3,
            effects: table(&[
                ("other", "hit-star"),
                ("bone", "hit-bone"),
                ("wood", "hit-wood"),
                ("stone", "hit-stone"),
                ("metal", "hit-metal"),
                ("fire", "hit-fire"),
                ("ice", "hit-ice"),
                ("poison", "hit-poison"),
                ("magic", "hit-magic"),
                ("blocked", "hit-metal"),
                ("parried", "hit-parry"),
                ("broken", "hit-parry"),
            ]),
            ails: table(&[("fire", "hit-burning"), ("poison", "hit-poisoned")]),
            sounds: table(&[
                ("other", "hit"),
                ("wood", "block-wood"),
                ("stone", "block"),
                ("metal", "clash"),
                ("hard", "hit-heavy"),
                ("blocked", "block"),
                ("parried", "parry"),
                ("broken", "hit-heavy"),
                ("fall", "body-fall"),
            ]),
        }
    }
}

/// Flies back after a blow. [`show`] adds it and takes it away again.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Shoved {
    /// Metres per second at its beginning.
    pub way: Vec3,
    /// How many ticks it lasts, and how many of them are over.
    pub ticks: u32,
    pub passed: u32,
}

/// Dies, and is on the ground after so many ticks.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Drops(pub u32);

/// The flames around somebody who burns. They go out when that is over.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Ailing {
    pub kind: String,
    /// Ticks since it was over.
    pub over: u32,
}

/// Show these hits. Call it in every step, also without any, because it moves those who still fly back:
/// `hit::show(&mut self.world, step, &hits);`
pub fn show<C>(world: &mut World, step: &mut Step<C>, hits: &[Hit]) {
    if step.is_frozen(world) {
        return;
    }
    push_on(world);
    let feel = world.first::<HitFeel>().map(|(_, feel)| feel.clone()).unwrap_or_default();
    drop_on(world, step, &feel);
    go_on(world, step.tick.0, &feel);
    for hit in hits {
        let Some(to) = hit.blow.to.filter(|to| world.contains(*to)) else { continue };
        match hit.outcome {
            Outcome::Nothing => {}
            _ if hit.slow => ail(world, step, &feel, hit, to),
            Outcome::Hurt | Outcome::Died => hurt(world, step, &feel, hit, to),
            Outcome::Blocked | Outcome::Parried | Outcome::Broken => stop(world, step, &feel, hit, to),
        }
    }
}

/// Whether the picture is what this one sees.
fn is_eye(world: &World, who: Entity) -> bool {
    world.all::<Rig>().any(|(_, rig)| rig.kind == RigKind::Eyes && rig.target == Some(who))
}

/// From 0 for a scratch to 1 for the last blow or a very hard one.
pub fn weight(world: &World, hit: &Hit, hard: f32) -> f32 {
    let most = hit.blow.to.and_then(|to| world.get::<Health>(to)).map_or(100., |health| health.most);
    if hit.is_death() { 1. } else { (hit.taken / (most * hard).max(0.01)).clamp(0., 0.85) }
}

fn of(range: [f32; 2], weight: f32) -> f32 {
    range[0] + (range[1] - range[0]) * weight
}
fn ticks(range: [u32; 2], weight: f32) -> u32 {
    of([range[0] as f32, range[1] as f32], weight).round() as u32
}

/// The blow hurts, or was the last one.
fn hurt<C>(world: &mut World, step: &mut Step<C>, feel: &HitFeel, hit: &Hit, to: Entity) {
    let weight = weight(world, hit, feel.hard);
    let blow = &hit.blow;
    if feel.flashes {
        world.insert(to, Flash::new(feel.flash, ticks(feel.flash_ticks, weight)));
    }
    let figure = moves::figure(world, to);
    let poise = world.get::<Health>(to).map_or(0., |health| health.poise);
    let gives_way = hit.taken >= poise || hit.is_death();
    if hit.is_death() {
        fall(world, step, blow.push, to);
    } else if gives_way {
        // Who walks goes on with the legs. Who strikes is stopped. Nobody sees himself flinch, so to a player who looks
        // through his own eyes a stop would feel like a wall.
        if weight > 0.55 && !is_eye(world, to) {
            moves::play(world, step, to, &["hurt_hard", "hurt"], 0.06);
        } else {
            moves::play_over(world, step, to, &["hurt"], 0.06);
        }
    }
    let way = if blow.push == Vec3::ZERO { away(world, blow.by, to) } else { blow.push.normalized() };
    if let Some(animator) = figure.and_then(|figure| world.get_mut::<Animator>(figure)) {
        animator.flinch(way, of(feel.flinch, weight).into());
    }
    if gives_way {
        shove(world, to, blow.push * f64::from(feel.push * if hit.is_death() { 1.4 } else { 1. }), feel.push_ticks);
    }
    pause(world, hit, ticks(feel.pause, weight));
    let place = hit.place(world);
    if feel.shakes {
        step.shake(world, of(feel.shake, weight), place);
    }
    rumble(world, step, hit, of(feel.rumble, weight));
    let surface = surface(world, to);
    effect(world, step, feel, hit, &[&blow.kind, &surface, "other"], 0.8 + weight * 0.6);
    let loud = feel.volume * of([0.6, 1.], weight);
    sound(step, feel, &[&blow.kind, &surface, "other"], place, loud);
    if weight > 0.55 {
        sound(step, feel, &["hard"], place, loud);
    }
    speak(world, step, to, if hit.is_death() { "die" } else { "hurt" }, place, feel.volume);
}

/// A shield has stopped it: a clang, sparks and a short stop, and nothing that looks like a wound.
fn stop<C>(world: &mut World, step: &mut Step<C>, feel: &HitFeel, hit: &Hit, to: Entity) {
    let (name, weight, larger) = match hit.outcome {
        Outcome::Parried => ("parried", 0.7, 1.3),
        Outcome::Broken => ("broken", 0.8, 1.4),
        _ => ("blocked", 0., 0.9),
    };
    match hit.outcome {
        Outcome::Parried => drop(moves::play(world, step, to, &["parry", "blocked"], 0.04)),
        // Whoever fights is dazed by it. This is for all others.
        Outcome::Broken => drop(moves::play(world, step, to, &["hurt_hard", "hurt"], 0.06)),
        _ => drop(moves::play(world, step, to, &["blocked"], 0.04)),
    }
    shove(world, to, hit.blow.push * f64::from(feel.push * if name == "broken" { 1. } else { 0.45 }), feel.push_ticks);
    pause(world, hit, ticks(feel.pause, weight).max(2));
    let place = hit.place(world);
    if feel.shakes && name != "blocked" {
        step.shake(world, of(feel.shake, 0.4), place);
    }
    rumble(world, step, hit, of(feel.rumble, weight * 0.5));
    effect(world, step, feel, hit, &[name, "other"], larger);
    sound(step, feel, &[name, "blocked"], place, feel.volume);
}

/// It burns, or the poison goes on: only a puff.
fn ail<C>(world: &mut World, step: &mut Step<C>, feel: &HitFeel, hit: &Hit, to: Entity) {
    effect(world, step, feel, hit, &[&hit.blow.kind], 0.7);
    if hit.is_death() {
        fall(world, step, Vec3::ZERO, to);
        speak(world, step, to, "die", hit.place(world), feel.volume);
    }
}

/// To the side to which the blow pushes.
fn fall<C>(world: &mut World, step: &mut Step<C>, push: Vec3, to: Entity) {
    let front = moves::figure(world, to).map_or(Vec3::ZERO, |figure| world.global(figure).basis * Vec3::FORWARD);
    let names = if push.dot(front) > 0. { ["die", "die_back"] } else { ["die_back", "die"] };
    if moves::play(world, step, to, &names, 0.08).is_some() {
        world.insert(to, Drops(32));
    }
}

/// Whoever falls is heard when it is down.
fn drop_on<C>(world: &mut World, step: &mut Step<C>, feel: &HitFeel) {
    for entity in world.having::<&Drops>() {
        let Some(drops) = world.get_mut::<Drops>(entity) else { continue };
        drops.0 = drops.0.saturating_sub(1);
        if drops.0 == 0 {
            world.remove::<Drops>(entity);
            let place = world.global(entity).origin;
            sound(step, feel, &["fall"], place.into(), feel.volume * 0.8);
            step.effect(world, "dust", place);
        }
    }
}

/// Lights the flames around whoever began to burn, and puts them out.
fn go_on(world: &mut World, tick: u64, feel: &HitFeel) {
    let mut wanted: Vec<(Entity, String)> = Vec::new();
    for (who, health) in world.all::<Health>() {
        wanted.extend(health.ailments.iter().map(|ailment| (who, ailment.kind.clone())));
    }
    for flames in world.having::<&Ailing>() {
        let who = world.parent(flames);
        let Some(own) = world.get_mut::<Ailing>(flames) else { continue };
        let known = wanted.iter().position(|(one, kind)| Some(*one) == who && *kind == own.kind);
        own.over = if known.is_some() { 0 } else { own.over + 1 };
        let over = own.over;
        known.map(|at| wanted.swap_remove(at));
        // What is in the air burns down before all of it goes.
        if over > 120 {
            world.despawn(flames);
        } else if let Some(emitter) = world.get_mut::<Emitter>(flames) {
            emitter.on = over == 0;
        }
    }
    for (who, kind) in wanted {
        let Some(effect) = feel.ails.get(&kind).filter(|effect| !effect.is_empty()) else { continue };
        let flames = world.spawn_unnamed();
        world.with(flames, Emitter { effect: effect.clone(), since: tick, ..Emitter::default() });
        world.insert(flames, Ailing { kind, over: 0 });
        if world.has::<Transform2>(who) {
            world.insert(flames, Transform2::default());
        } else {
            world.insert(flames, Transform::default());
        }
        let _ = world.attach(flames, Some(who));
    }
}

fn away(world: &World, by: Option<Entity>, to: Entity) -> Vec3 {
    let Some(by) = by.filter(|by| world.contains(*by)) else { return Vec3::ZERO };
    let way = world.global(to).origin - world.global(by).origin;
    Vec3::new(way.x, 0., way.z).normalized()
}

/// Both stand still for a moment, and everybody else goes on.
fn pause(world: &mut World, hit: &Hit, ticks: u32) {
    // An arrow comes from far away. Whoever shot it does not feel it.
    let near = |by: &Entity| {
        world.contains(*by)
            && hit.blow.to.is_some_and(|to| world.global(*by).origin.distance_to(world.global(to).origin) < 3.5)
    };
    for one in [hit.blow.to, hit.blow.by.filter(near)].into_iter().flatten() {
        if let Some(animator) = moves::figure(world, one).and_then(|figure| world.get_mut::<Animator>(figure)) {
            animator.pause(ticks);
        }
    }
}

/// Only if it is about whom the camera follows. If it follows nobody it has to be in the picture, in a flat world: nobody
/// feels what is far away.
fn rumble<C>(world: &World, step: &mut Step<C>, hit: &Hit, strength: f32) {
    let flat = world.all::<Camera2>().find(|(_, camera)| camera.active);
    let followed = flat.map_or_else(|| world.all::<Rig>().find_map(|(_, rig)| rig.target), |(_, camera)| camera.follow);
    let is_seen = || {
        let Some((entity, camera)) = flat else { return true };
        let middle = world.get::<Transform2>(entity).map_or(Vec2::ZERO, |place| place.position);
        match hit.place(world) {
            Place::Flat(at) => ((at - middle).length() as f32) < camera.height,
            _ => true,
        }
    };
    let is_his = followed.is_some() && (followed == hit.blow.to || followed == hit.blow.by);
    if is_his || followed.is_none() && is_seen() {
        step.rumble(strength, 0.12 + f64::from(strength) * 0.2);
    }
}

fn surface(world: &World, entity: Entity) -> String {
    world.get::<Surface>(entity).map(|surface| surface.0.clone()).unwrap_or_default()
}

/// Whose name comes first in the list and has a line in the table.
fn choose<'a>(table: &'a BTreeMap<String, String>, names: &[&str]) -> Option<&'a str> {
    names.iter().find_map(|name| table.get(*name)).map(String::as_str).filter(|name| !name.is_empty())
}

/// It looks along -Z to where the blow pushes.
fn effect<C>(world: &mut World, step: &mut Step<C>, feel: &HitFeel, hit: &Hit, names: &[&str], size: f32) {
    let Some(name) = choose(&feel.effects, names) else { return };
    // A shield is before the body.
    let before = if hit.is_stopped() { hit.blow.push.normalized() * -0.3 } else { Vec3::ZERO };
    let spot = match hit.spot(world) {
        // A little towards whoever looks, or the body would hide most of it.
        Spot::Space(at) => {
            let eye = Eye::of(world).map_or(at, |eye| eye.place.origin);
            (at + before + (eye - at).limit_length(0.3)).into()
        }
        flat => flat,
    };
    let effect = step.effect(world, name, spot);
    let push = hit.blow.push;
    if let (Spot::Space(at), Some(place)) = (spot, world.get_mut::<Transform>(effect)) {
        place.scale = Vec3::splat(size);
        if push.length() > 0.01 {
            *place = place.look_at(at + push);
        }
    }
}

fn sound<C>(step: &mut Step<C>, feel: &HitFeel, names: &[&str], place: Place, volume: f32) {
    if let Some(name) = choose(&feel.sounds, names) {
        let name = name.to_owned();
        step.sound(&name, place).volume = volume;
    }
}

fn speak<C>(world: &World, step: &mut Step<C>, who: Entity, what: &str, place: Place, volume: f32) {
    if let Some(name) = world.get::<Voice>(who).and_then(|voice| voice.of(what)) {
        step.sound(&name, place).volume = volume;
    }
}

// --- The push. It writes the velocity by its name, so that this piece needs no physics, in space or in the plane.

const MOVERS: [&str; 4] = ["character", "body", "character2", "body2"];

fn velocity(world: &World, entity: Entity, part: &str) -> Option<Vec3> {
    let mut velocity = None;
    world.component(entity, part)?.with_part("velocity", &mut |value| {
        let value = value.to_value();
        let number = |axis: usize| value.get(axis).and_then(Value::as_f64).unwrap_or(0.);
        velocity = Some(Vec3::new(number(0) as f32, number(1) as f32, number(2) as f32));
    });
    velocity
}

fn shove(world: &mut World, entity: Entity, way: Vec3, ticks: u32) {
    if way.length() > 0.05 && ticks > 0 && MOVERS.iter().any(|part| velocity(world, entity, part).is_some()) {
        world.insert(entity, Shoved { way, ticks, passed: 0 });
    }
}

/// Everybody who was hit flies on, slower and slower. Whoever stands frozen waits with it.
fn push_on(world: &mut World) {
    for entity in world.having::<&Shoved>() {
        let figure = moves::figure(world, entity);
        if figure.and_then(|figure| world.get::<Animator>(figure)).is_some_and(|own| own.paused > 0) {
            continue;
        }
        let Some(own) = world.get_mut::<Shoved>(entity) else { continue };
        own.passed += 1;
        let left = 1. - f64::from(own.passed) / f64::from(own.ticks.max(1));
        let way = own.way * left.max(0.) * left.max(0.);
        if own.passed >= own.ticks {
            world.remove::<Shoved>(entity);
        }
        let Some(part) = MOVERS.into_iter().find(|part| velocity(world, entity, part).is_some()) else { continue };
        let before = velocity(world, entity, part).unwrap_or_default();
        // A body flies by itself: it gets the push once.
        let next = match part {
            "body" | "body2" if own_first(world, entity) => before + way,
            "body" | "body2" => continue,
            "character2" => Vec3::new(way.x, before.y, 0.),
            _ => Vec3::new(way.x, before.y, way.z),
        };
        let value = match part {
            "character2" | "body2" => json!([next.x, next.y]),
            _ => json!([next.x, next.y, next.z]),
        };
        world.set_component(entity, part, &["velocity"], &value, &mut Reader::tolerant());
    }
}

/// Whether the push has just begun.
fn own_first(world: &World, entity: Entity) -> bool {
    world.get::<Shoved>(entity).is_some_and(|own| own.passed == 1)
}

pub fn types(types: &mut Types) {
    types.add::<HitFeel>().add::<Shoved>().add::<Drops>().add::<Ailing>();
}
