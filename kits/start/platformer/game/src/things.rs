//! What lies, blows, breaks and opens in a level. What runs, swims and springs is in `kit/platformer.rs`, and the foes in
//! `kit/enemy_flat.rs`.
use crate::kit::health::{self, Blow};
use crate::kit::platformer::{Doing, Platformer};
use crate::kit::prompts::Prompts;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use agentengine_game::sprite::global2;

const DT: f32 = Tick::DT as f32;

/// Something that the hero takes by touching it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect, Component)]
pub enum Gift {
    #[default]
    Coin,
    /// Hidden, three in a level.
    Star,
    Key,
    Heart,
    /// He holds on to walls and jumps off from them.
    Gloves,
    /// He dashes.
    Booster,
    /// A part of the ship: the end of the level.
    Part,
}

/// Only with a key. All that touch each other open together.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
pub struct Lock {}

/// Gives way under whoever stands on it, and comes back.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Crumbles {
    /// Seconds until it falls, and until it is there again.
    #[reflect(min = 0)]
    pub after: f32,
    #[reflect(min = 0)]
    pub back: f32,
    /// Seconds since somebody has stepped on it.
    #[reflect(live)]
    pub since: Option<f32>,
}
impl Default for Crumbles {
    fn default() -> Self {
        Self { after: 0.7, back: 2.5, since: None }
    }
}

/// Air that carries the hero along.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Gust {
    #[reflect(min = 0)]
    pub size: Vec2,
    pub blow: Vec2,
    /// Units per second.
    #[reflect(min = 0)]
    pub speed: f32,
    /// Seconds for which it blows and rests. Without a rest it blows all the time.
    pub blows: f32,
    #[reflect(min = 0)]
    pub rests: f32,
}
impl Default for Gust {
    fn default() -> Self {
        Self { size: Vec2::ONE, blow: Vec2::ZERO, speed: 6., blows: 2., rests: 0. }
    }
}
impl Gust {
    pub fn is_on(&self, time: f64) -> bool {
        self.rests <= 0. || time % f64::from(self.blows + self.rests) < f64::from(self.blows)
    }
}

/// Hangs in the air and moves a little.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Float {
    /// So far up and down, in units, and so many degrees to the sides.
    pub height: f32,
    pub turn: f32,
    #[reflect(memory)]
    pub home: Option<Vec2>,
}

/// Comes after the hero, from left to right, and is the end of whoever it reaches.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Avalanche {
    /// Units per second, when it is seven behind him. It is faster when it is farther, and slower when it is nearer.
    #[reflect(min = 0)]
    pub speed: f32,
    /// It comes as soon as the hero is so far to its right.
    pub starts: f32,
    /// How far it goes.
    #[reflect(min = 0)]
    pub length: f32,
    /// Where it began.
    #[reflect(memory)]
    pub from: Option<f32>,
    #[reflect(live)]
    pub runs: bool,
}
impl Default for Avalanche {
    fn default() -> Self {
        Self { speed: 6., starts: 9., length: 100., from: None, runs: false }
    }
}

/// A sign. Whoever comes near reads it.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Sign {
    /// Its key is shown.
    pub action: String,
    pub text: String,
}

pub fn types(types: &mut Types) {
    types.add::<Gift>().add::<Lock>().add::<Crumbles>().add::<Gust>().add::<Float>().add::<Avalanche>().add::<Sign>();
}

/// The one that the player moves, and the middle of him.
pub fn hero(world: &World) -> Option<(Entity, Vec2)> {
    let (hero, _) = world.all::<Platformer>().find(|(_, one)| one.player)?;
    Some((hero, world.get::<Transform2>(hero)?.position + Vec2::new(0., 0.65)))
}

pub fn is_in(world: &World, area: Entity, size: Vec2, at: Vec2, more: f64) -> bool {
    let off = (at - global2(world, area).origin).abs();
    off.x() < size.x() / 2. + more && off.y() < size.y() / 2. + more
}

/// The wind blows, and what crumbles falls. Between `platformer::step` and the physics. `time` is that of the level, and
/// `wind` how strong the wind is.
pub fn step<C>(world: &mut World, step: &mut Step<C>, time: f64, wind: f32) {
    world.each::<(&mut Transform2, &mut Float)>(|_, (place, float)| {
        let home = *float.home.get_or_insert(place.position);
        let phase = time * 2.6 + home.x() * 0.9;
        place.position = home + Vec2::new(0., (real::sin(phase) * f64::from(float.height)) as f32);
        place.degrees = (real::sin(phase * 0.7) * f64::from(float.turn)) as f32;
    });
    let Some((hero, middle)) = hero(world) else { return };
    let winds: Vec<(Entity, Gust)> = world.all::<Gust>().map(|(entity, one)| (entity, one.clone())).collect();
    for (entity, one) in winds {
        let on = one.is_on(time);
        if on && !one.is_on(time - f64::from(DT)) && (global2(world, entity).origin - middle).length() < 14. {
            step.sound("gust", global2(world, entity).origin);
        }
        for part in world.children(entity).to_vec() {
            if let Some(emitter) = world.get_mut::<Emitter>(part) {
                emitter.on = on;
            }
        }
        let wind = Gust { speed: one.speed * if one.blow.y > 0. { 1. } else { wind }, ..one };
        if !on || !is_in(world, entity, wind.size, middle, 0.) {
            continue;
        }
        let Some(body) = world.get_mut::<Character2>(hero) else { continue };
        body.walk.x += wind.blow.x * wind.speed * if body.on_ground { 0.6 } else { 1. };
        if wind.blow.y > 0. {
            // It carries him, whatever pulls him down, and nobody is thrown out at its upper end.
            let goal = wind.speed * wind.blow.y;
            body.velocity.y += (goal - body.velocity.y).clamp(-20. * DT, 85. * DT);
            body.gravity = Some(0.);
            // He can jump off it as if he had just left the ground.
            if let Some(me) = world.get_mut::<Platformer>(hero) {
                me.notes.coyote = 4;
            }
        }
    }

    avalanche(world, step, hero, middle, wind);
    let ground = world.get::<Character2>(hero).and_then(|body| body.ground);
    for entity in world.having::<(&Crumbles, &Transform2)>() {
        let at = global2(world, entity).origin;
        let Some(own) = world.get_mut::<Crumbles>(entity) else { continue };
        if own.since.is_none() && ground == Some(entity) {
            own.since = Some(0.);
            step.sound("creak", at).pitch = 1.4;
        }
        let Some(since) = &mut own.since else { continue };
        let before = *since;
        *since += DT;
        let (now, after, back) = (*since, own.after, own.back);
        let falls = before < after && now >= after;
        // Not into the hero.
        let returns = now >= after + back && (middle - at).length() > 1.4;
        if returns {
            own.since = None;
        }
        if falls {
            step.sound("crate-break", at).volume = 0.7;
            step.effect(world, "planks", at);
        }
        if let Some(solid) = world.get_mut::<Collider2>(entity).filter(|_| falls || returns) {
            solid.sensor = falls;
        }
        if let Some(sprite) = world.get_mut::<Sprite>(entity) {
            sprite.visible = now < after || returns;
            let shake = if now < after { 0.05 * f32::from(step.tick.0 % 4 < 2) } else { 0. };
            sprite.pivot = Some(Vec2::new(0.5 + shake, 0.5));
        }
    }
}

fn avalanche<C>(world: &mut World, step: &mut Step<C>, hero: Entity, middle: Vec2, fast: f32) {
    let me = world.get::<Platformer>(hero).map(|me| (me.doing == Doing::Down, me.back));
    let Some((is_down, back)) = me else { return };
    for entity in world.having::<(&Avalanche, &Transform2)>() {
        let Some(at) = world.get::<Transform2>(entity).map(|place| place.position) else { continue };
        let Some(own) = world.get_mut::<Avalanche>(entity) else { continue };
        let from = *own.from.get_or_insert(at.x);
        let (behind, end) = (middle.x - at.x, from + own.length);
        let was = own.runs;
        let mut x = at.x;
        if is_down {
            // It waits a little way behind the flag.
            own.runs = false;
            x = x.min(back.map_or(from, |back| (back.x - own.starts - 3.).max(from)));
        } else if own.runs {
            // Whoever runs well has it at the edge of the picture. The nearer it is the slower it gets, so that one who
            // stumbles still has two seconds.
            x = (x + (own.speed * fast + (behind - 7.2).clamp(-4., 7.) * 0.8) * DT).min(end);
            own.runs = x < end;
        } else if x < end {
            // Just out of sight, wherever he is.
            x = x.max(from).min(middle.x - own.starts - 5.);
            own.runs = middle.x - from > own.starts;
        }
        let runs = own.runs;
        if let Some(place) = world.get_mut::<Transform2>(entity) {
            place.position.x = x;
        }
        if runs != was {
            for part in world.children(entity).to_vec() {
                if let Some(emitter) = world.get_mut::<Emitter>(part) {
                    emitter.on = runs;
                }
            }
        }
        if runs {
            step.shake(world, 0.012, Vec2::new(x, middle.y));
            if step.tick.0.is_multiple_of(24) {
                step.sound("rumble", Vec2::new(x, middle.y)).volume = 0.7;
            }
            if behind < 0.2 {
                let blow = Blow { to: Some(hero), harm: 1e6, ..Blow::default() };
                health::hurt(world, blow);
            }
        }
    }
}

/// What the hero touches now, with its place and what `mark` says of it. It is gone after this.
pub fn take<R>(world: &mut World, mark: impl Fn(&World, Entity) -> R) -> Vec<(Gift, Vec2, R)> {
    let Some((_, middle)) = hero(world) else { return Vec::new() };
    let near = |(entity, gift): (Entity, &Gift)| {
        let off = (global2(world, entity).origin - middle).abs();
        let reach = if *gift == Gift::Part { 1.3 } else { 0.8 };
        (off.x() < reach && off.y() < reach + 0.25).then_some((entity, *gift))
    };
    let all: Vec<(Entity, Gift)> = world.all::<Gift>().filter_map(near).collect();
    let mut taken = Vec::new();
    for (entity, gift) in all {
        taken.push((gift, global2(world, entity).origin, mark(world, entity)));
        world.despawn(entity);
    }
    taken
}

/// Open the locks that the hero touches. Tells whether there were any.
pub fn unlock<C>(world: &mut World, step: &mut Step<C>, has_key: bool) -> bool {
    let Some((_, middle)) = hero(world) else { return false };
    let mut shut: Vec<(Entity, Vec2)> =
        world.all::<Lock>().map(|(entity, _)| (entity, global2(world, entity).origin)).collect();
    let mut open = vec![];
    let beside = |at: Vec2| (at - middle).abs().x() < 1.05 && (at - middle).abs().y() < 1.3;
    while let Some(i) = shut.iter().position(|(_, at)| {
        if open.is_empty() {
            beside(*at)
        } else {
            open.iter().any(|(_, other): &(Entity, Vec2)| (*other - *at).length() < 1.1)
        }
    }) {
        open.push(shut.swap_remove(i));
    }
    if open.is_empty() || !has_key {
        return false;
    }
    for (lock, at) in open {
        world.despawn(lock);
        step.effect(world, "opens", at);
        step.sound("door-unlock", at);
    }
    true
}

/// The tiles above his head, or before him when he dashes: bricks break, and boxes give what is in them.
pub fn bump<C>(world: &mut World, step: &mut Step<C>, bumps: bool) -> Vec<(Gift, Vec2)> {
    let mut gave = Vec::new();
    let Some((hero, middle)) = hero(world) else { return gave };
    let Some(me) = world.get::<Platformer>(hero) else { return gave };
    let mut places = Vec::new();
    if bumps {
        places.extend([0., -0.3, 0.3].map(|x| middle + Vec2::new(x, 0.85)));
    }
    if me.doing == Doing::Dash {
        // So far that they are gone before he touches them.
        let ahead = me.notes.dash_way.normalized() * 1.;
        places.extend([0., -0.4, 0.4].map(|y| middle + ahead + Vec2::new(0., y)));
    }
    let dashes = me.doing == Doing::Dash;
    for map in world.having::<&Tilemap>() {
        for at in places.iter().copied() {
            let Some(tiles) = world.get_mut::<Tilemap>(map) else { continue };
            let cell = tiles.cell_at(at);
            let named = tiles.get(1, cell).map(|tile| tile.to_string()).unwrap_or_default();
            let (set, name) = named.split_once(':').unwrap_or(("0", &named));
            let above = Vec2::new(f64::from(cell[0]) as f32 + 0.5, cell[1] as f32 + 0.5);
            match name {
                "bricks" | "bricks-grey" => {
                    tiles.clear(1, cell);
                    step.effect(world, "bricks", above);
                    step.sound("crate-break", above);
                    step.shake(world, 0.18, above);
                }
                "box-coin-on" | "box-alert-on" if !dashes => {
                    tiles.set(1, cell, format!("{set}:{}", name.trim_end_matches("-on")).as_str());
                    let gift = if name == "box-coin-on" { Gift::Coin } else { Gift::Heart };
                    gave.push((gift, above + Vec2::new(0., 1.)));
                    step.sound("thud-wood", above);
                }
                _ => continue,
            }
            // One at a time from below, and all that are in the way of a dash.
            if !dashes {
                return gave;
            }
        }
    }
    gave
}

/// The signs near the hero, with the keys that the player has.
pub fn draw(world: &World, frame: &mut Frame) {
    const HINTS: Prompts = Prompts::new(40.);
    let Some((_, middle)) = hero(world) else { return };
    for (entity, sign) in world.all::<Sign>() {
        let at = global2(world, entity).origin;
        if (at - middle).length() < 3.6 && !sign.text.is_empty() {
            HINTS.sign(frame, at + Vec2::new(0., 1.9), &sign.action, &sign.text);
        }
    }
}
