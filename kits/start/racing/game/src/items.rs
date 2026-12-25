//! What lies on the road and what one does with it: coins, boxes, a turbo, a tyre that rolls ahead, and a bubble.
use super::race::{Entrant, RULES, on_road};
use crate::kit::car::{Car, Wish};
use crate::kit::driver::Racer;
use agentengine_game::math::real;
use agentengine_game::prelude::*;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Item {
    /// A long boost.
    Turbo,
    /// Rolls ahead along the road, and whoever it touches spins around.
    Tyre,
    /// For a while no tyre touches the car, and grass does not slow it down.
    Bubble,
}

impl Item {
    /// A picture of `flat/icons`, and its colour.
    pub fn icon(self) -> (&'static str, u32) {
        match self {
            Self::Turbo => ("fire", 0xffa13cff),
            Self::Tyre => ("target", 0xff6a62ff),
            Self::Bubble => ("shield", 0x6fd0ffff),
        }
    }
}

/// Lies on the road. Whoever drives over it has it, and after a while it is there again.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Coin {
    /// Ticks until it is back.
    pub away: u32,
    pub home: Option<Vec3>,
}

/// A tyre on its way.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Rolling {
    pub by: Option<Entity>,
    pub way: f32,
    pub beside: f32,
    pub age: f32,
}
const FAST: f32 = 46.;

/// What has happened, for the ears and eyes of the player.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Coin(Entity),
    Hit { who: Entity, by: Option<Entity> },
    Safe(Entity),
}

/// Who is next in front of somebody, and how many metres away.
pub fn next_ahead(world: &World, me: Entity, way: f32) -> Option<(Entity, f32)> {
    let others = world.all::<Racer>().filter(|(entity, other)| *entity != me && other.way > way);
    others.map(|(entity, other)| (entity, other.way - way)).min_by(|a, b| a.1.total_cmp(&b.1))
}

/// The nearest tyre that comes from behind: how many metres away it is, and how far to the right.
pub fn next_behind(world: &World, me: Entity) -> Option<(f32, f32)> {
    let racer = world.get::<Racer>(me)?;
    let tyres = world.all::<Rolling>().filter(|(_, tyre)| tyre.by != Some(me));
    let all = tyres.map(|(_, tyre)| (racer.way - tyre.way, tyre.beside - racer.beside));
    all.filter(|(far, _)| (0. ..45.).contains(far)).min_by(|a, b| a.0.total_cmp(&b.0))
}

/// What is in a box for somebody at this place: speed for those behind, safety for those in front.
pub fn draw(random: &mut Random, place: usize, of: usize) -> Item {
    let behind = place as f64 / (of.max(2) - 1) as f64;
    match random.unit() {
        luck if luck < 0.18 + 0.42 * behind => Item::Turbo,
        luck if luck < 0.62 + 0.25 * behind => Item::Tyre,
        _ => Item::Bubble,
    }
}

/// Somebody uses what they have.
pub fn fire<C>(world: &mut World, step: &mut Step<C>, who: Entity) {
    let Some(item) = world.get_mut::<Entrant>(who).and_then(|own| own.item.take()) else { return };
    let at = world.global(who).origin;
    match item {
        Item::Turbo => {
            if let Some(car) = world.get_mut::<Car>(who) {
                car.boost(1.7);
            }
            step.sound("boost", at);
        }
        Item::Bubble => {
            if let Some(own) = world.get_mut::<Entrant>(who) {
                own.bubble = 7.;
            }
            step.sound("power", at);
        }
        Item::Tyre => {
            let Some((way, beside)) = world.get::<Racer>(who).map(|racer| (racer.way, racer.beside)) else { return };
            if let Some(tyre) = step.spawn(world, "race/tyre", "", at) {
                world.insert(tyre, Rolling { by: Some(who), way: way + 3., beside, age: 0. });
                step.sound("thud", at);
            }
        }
    }
}

/// Once in each tick, before `step.physics`.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Vec<News> {
    let mut news = Vec::new();
    let seconds = step.seconds;
    let cars: Vec<(Entity, Vec3)> =
        world.having::<&Entrant>().into_iter().map(|e| (e, world.global(e).origin)).collect();

    for coin in world.having::<&Coin>() {
        let place = world.global(coin).origin;
        let Some(own) = world.get_mut::<Coin>(coin) else { continue };
        let home = *own.home.get_or_insert(place);
        let was = own.away;
        own.away = own.away.saturating_sub(1);
        let taken = own.away == 0 && cars.iter().any(|(_, at)| (*at - home).length() < 1.9);
        if taken {
            own.away = 150;
        }
        let there = own.away == 0;
        if there != (was == 0) {
            step.cut(coin);
        }
        let turn = step.time * 3. + f64::from(home.x + home.z) * 0.2;
        if let Some(own) = world.get_mut::<Transform>(coin) {
            own.rotation = Quat::from_axis_angle(Vec3::UP, turn % TAU);
            own.scale = Vec3::ONE * if there { 1. } else { 0.001 };
        }
        let near = |a: &&(Entity, Vec3), b: &&(Entity, Vec3)| (a.1 - home).length().total_cmp(&(b.1 - home).length());
        if let Some((car, _)) = cars.iter().min_by(near).filter(|_| taken) {
            if let Some(own) = world.get_mut::<Entrant>(*car) {
                own.coins = (own.coins + 1).min(RULES.coins);
            }
            step.effect(world, "race/coin", home);
            news.push(News::Coin(*car));
        }
    }

    for tyre in world.having::<&Rolling>() {
        let Some(mut own) = world.get::<Rolling>(tyre).cloned() else { continue };
        own.age += seconds as f32;
        own.way += FAST * seconds as f32;
        // It leans to whoever drives in front of it.
        let ahead = next_ahead(world, own.by.unwrap_or(tyre), own.way - 1.).filter(|(_, far)| *far < 22.);
        if let Some(beside) = ahead.and_then(|(who, _)| world.get::<Racer>(who)).map(|racer| racer.beside) {
            own.beside += (beside - own.beside).clamp(-4.5 * seconds as f32, 4.5 * seconds as f32);
        }
        let Some(mut place) = on_road(world, own.way, own.beside.clamp(-4.3, 4.3)) else { continue };
        place.position.y += 0.5 + 0.25 * real::sin(f64::from(own.age) * 9.).abs() as f32;
        place.rotation *= Quat::from_axis_angle(Vec3::RIGHT, f64::from(-own.age * 60.) % TAU);
        let at = place.position;
        world.insert(tyre, place);
        let hit = cars.iter().find(|(car, place)| {
            (own.by != Some(*car) || own.age > 0.8) && (*place + Vec3::UP * 0.5 - at).length() < 1.7
        });
        if let Some((who, _)) = hit {
            let safe = world.get::<Entrant>(*who).is_some_and(|own| own.bubble > 0. || own.shaken > 0.);
            if safe {
                step.sound("glass-break", at);
                news.push(News::Safe(*who));
            } else {
                spin(world, *who);
                step.sound("crash", at);
                news.push(News::Hit { who: *who, by: own.by });
            }
            step.effect(world, "car/sparks", at);
            world.despawn(tyre);
        } else if own.age > 4. {
            step.effect_for(world, "car/smoke", at, 0.4);
            world.despawn(tyre);
        } else {
            world.insert(tyre, own);
        }
    }

    for (car, _) in &cars {
        let Some(own) = world.get_mut::<Entrant>(*car) else { continue };
        (own.spins, own.bubble) = ((own.spins - seconds).max(0.), (own.bubble - seconds).max(0.));
        (own.waits, own.shaken) = ((own.waits - seconds).max(0.), (own.shaken - seconds).max(0.));
        let (spins, bubble) = (own.spins > 0., own.bubble);
        if let Some(car) = world.get_mut::<Car>(*car).filter(|_| spins) {
            car.wish = Wish { gas: 0., ..Wish::default() };
        }
        // The bubble is a part of the car as long as it lasts, and trembles before it bursts.
        let shell = world
            .children(*car)
            .iter()
            .copied()
            .find(|part| world.name(*part).is_some_and(|name| name.starts_with("bubble")));
        match shell {
            None if bubble > 0. => {
                let shell = step.start(0, None).spawn(world, "race/bubble", "bubble", Vec3::UP * 0.7);
                if let Ok(shell) = shell {
                    let _ = world.attach(shell, Some(*car));
                }
            }
            Some(shell) if bubble <= 0. => {
                world.despawn(shell);
            }
            Some(shell) => {
                let beat = if bubble < 1.5 { real::sin(bubble * 30.) as f32 * 0.12 } else { 0. };
                if let Some(own) = world.get_mut::<Transform>(shell) {
                    own.scale = Vec3::ONE * f64::from(1. + beat);
                }
            }
            None => {}
        }
    }
    news
}

/// Lose the grip, the speed and some coins.
fn spin(world: &mut World, who: Entity) {
    if let Some(own) = world.get_mut::<Entrant>(who) {
        (own.spins, own.shaken) = (SPIN, 4.);
        own.coins = own.coins.saturating_sub(RULES.coin_loss);
    }
    if let Some(body) = world.get_mut::<Body>(who) {
        body.velocity *= 0.35;
    }
    if let Some(car) = world.get_mut::<Car>(who) {
        (car.now.boost, car.now.drift, car.now.charge) = (0., 0., 0.);
    }
}
const SPIN: f64 = 1.1;

/// After `car::step`: the body of whoever spins turns twice around.
pub fn show(world: &mut World) {
    for car in world.having::<&Entrant>() {
        let Some(spins) = world.get::<Entrant>(car).map(|own| own.spins).filter(|spins| *spins > 0.) else { continue };
        let body = world
            .children(car)
            .iter()
            .copied()
            .find(|part| world.name(*part).is_some_and(|name| name.ends_with(".body")));
        let part = 1. - spins / SPIN;
        let turn = (1. - (1. - part) * (1. - part)) * TAU * 2.;
        if let Some(body) = body.and_then(|body| world.get_mut::<Transform>(body)) {
            body.rotation = Quat::from_axis_angle(Vec3::UP, turn) * body.rotation;
        }
    }
}

pub fn types(types: &mut Types) {
    types.add::<Coin>().add::<Rolling>();
}
