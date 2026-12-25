//! What the player carries: weapons to change between, ammunition, repair kits and keys, and the stations on the walls.
use crate::kit::first_person::Held;
use crate::kit::health::Health;
use crate::kit::shoot::{self, Gun, Shot};
use crate::kit::{enemy, moves, pickup};
use agentengine_game::physics::Character;
use agentengine_game::prelude::*;

/// Beside the `gun` of a prefab in `assets/prefabs/weapons`: what makes it one of the arsenal.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Weapon {
    pub name: String,
    /// The key that takes it into the hands, 1 to 9.
    pub place: u32,
    /// So many shots are in one box of ammunition, and so many can be carried besides the magazine.
    pub pack: u32,
    pub most: u32,
    /// The effect of what it throws out after a shot, such as an empty case, and where, seen from the weapon.
    pub shell: String,
    pub port: Vec3,
}

/// Beside the player: the weapons of a level from its beginning, and what he has found.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Arms {
    /// Prefabs of `assets/prefabs/weapons`. Who comes from the level before has also what he had there.
    pub weapons: Vec<String>,
    /// Keys, cards and all else that a `pickup` calls neither ammunition nor a weapon.
    pub things: Vec<String>,
    /// The place of the weapon that was in the hands before this one.
    #[reflect(live)]
    pub last: u32,
}

/// A weapon on the way from one level to the next.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Carried {
    pub prefab: String,
    pub shots: u32,
    pub spare: Option<u32>,
}

/// On a wall: gives to whoever uses it, and is empty for a while. It needs a `usable` too.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Station {
    /// `ammo` fills all weapons, `repair` the health.
    pub gives: String,
    /// Seconds until it can be used again.
    pub again: f32,
    #[reflect(live)]
    pub waits: f32,
}

/// Beside a `shot`: draws everybody near who is not of the team of the one who shot, and lets nobody go.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Well {
    /// How far it reaches, in metres, and how fast it draws, in metres per second.
    pub radius: f32,
    pub pull: f32,
    /// How much of its speed the shot loses in a tick, so that it hangs in the air.
    pub drag: f32,
}

impl Default for Well {
    fn default() -> Self {
        Self { radius: 5., pull: 7., drag: 0.05 }
    }
}

/// What the player wants with his weapons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Draw {
    /// The one with this place.
    Place(u32),
    /// The next one, or the one before it.
    Next,
    Before,
    /// The one that was in the hands before.
    Last,
}

/// The player's weapons by their places: whether it is in the hands, the weapon and its gun.
pub fn all(world: &World) -> Vec<(Entity, bool, &Weapon, &Gun)> {
    let mine = world.all::<Weapon>().filter_map(|(one, own)| Some((one, own, world.get::<Gun>(one)?)));
    let mut mine: Vec<_> = mine
        .filter(|(_, _, gun)| gun.player)
        .map(|(one, own, gun)| (one, !world.has::<Hidden>(one), own, gun))
        .collect();
    mine.sort_by_key(|(_, _, own, _)| own.place);
    mine
}

pub fn in_hand(world: &World) -> Option<(Entity, &Weapon, &Gun)> {
    all(world).into_iter().find(|(_, held, ..)| *held).map(|(one, _, own, gun)| (one, own, gun))
}

/// The prefab of a weapon by the name that `shoot::take` gives it: `player.rifle` was `weapons/rifle`.
fn prefab(world: &World, one: Entity) -> String {
    format!("weapons/{}", world.name(one).and_then(|name| name.rsplit('.').next()).unwrap_or_default())
}

/// At the beginning of a level: what the scene gives, and what was carried here.
pub fn begin<C>(world: &mut World, step: &mut Step<C>, player: Entity, carried: Vec<Carried>) {
    let mut first = world.get::<Arms>(player).map(|own| own.weapons.clone()).unwrap_or_default();
    first.reverse();
    for name in carried.iter().map(|one| &one.prefab).chain(&first) {
        take(world, step, player, name);
    }
    for (one, prefab) in all(world).into_iter().map(|(one, ..)| (one, prefab(world, one))).collect::<Vec<_>>() {
        if let (Some(known), Some(gun)) = (carried.iter().find(|own| own.prefab == prefab), world.get_mut::<Gun>(one)) {
            // Never less than what the level gives to somebody who begins with it.
            gun.shots = known.shots.max(gun.shots);
            gun.spare = gun.spare.map(|spare| spare.max(known.spare.unwrap_or(0)));
        }
    }
}

/// What goes on to the next level.
pub fn carry(world: &World) -> Vec<Carried> {
    all(world)
        .into_iter()
        .map(|(one, _, _, gun)| Carried { prefab: prefab(world, one), shots: gun.shots, spare: gun.spare })
        .collect()
}

/// Into the hands with it, whether it is new or not.
fn take<C>(world: &mut World, step: &mut Step<C>, player: Entity, prefab: &str) {
    let last = in_hand(world).map(|(_, own, _)| own.place);
    shoot::take(world, step, player, prefab);
    if let (Some(last), Some(own)) = (last, world.get_mut::<Arms>(player)) {
        own.last = last;
    }
    // It comes up from below.
    world.each::<&mut Held>(|_, held| held.kick(0.1, -28.));
}

pub fn draw<C>(world: &mut World, step: &mut Step<C>, player: Entity, wish: Draw) {
    let mine: Vec<(u32, bool, String)> =
        all(world).iter().map(|(one, held, own, _)| (own.place, *held, prefab(world, *one))).collect();
    let Some(now) = mine.iter().position(|(_, held, _)| *held) else { return };
    let last = world.get::<Arms>(player).map_or(0, |own| own.last);
    let at = |place: u32| mine.iter().position(|(own, ..)| *own == place);
    let to = match wish {
        Draw::Place(place) => at(place),
        Draw::Next => Some((now + 1) % mine.len()),
        Draw::Before => Some((now + mine.len() - 1) % mine.len()),
        Draw::Last => at(last),
    };
    if let Some(to) = to.filter(|to| *to != now) {
        step.sound("gun-cock", ()).volume = 0.5;
        take(world, step, player, &mine[to].2);
    }
}

/// Whether there is room for more shots.
pub fn has_room(world: &World) -> bool {
    all(world).iter().any(|(_, _, own, gun)| gun.spare.is_some_and(|spare| spare < own.most))
}

/// Whether the good weapons have less than this part of all that one can carry.
pub fn is_low(world: &World, part: f32) -> bool {
    let mut good = all(world).into_iter().filter(|(_, _, own, _)| own.most >= 30).peekable();
    good.peek().is_some()
        && good.all(|(_, _, own, gun)| ((gun.shots + gun.spare.unwrap_or(0)) as f32) < own.most as f32 * part)
}

/// So many boxes of ammunition for every weapon. `false`: there was no room for it.
fn fill(world: &mut World, boxes: f32) -> bool {
    let mut some = false;
    let mine: Vec<(Entity, Weapon)> = all(world).into_iter().map(|(one, _, own, _)| (one, own.clone())).collect();
    for (one, own) in mine {
        let Some(gun) = world.get_mut::<Gun>(one) else { continue };
        let Some(spare) = gun.spare.as_mut().filter(|spare| **spare < own.most) else { continue };
        *spare = (*spare + (own.pack as f32 * boxes).round().max(1.) as u32).min(own.most);
        some = true;
    }
    some
}

/// What was taken in this tick, with the words for the player. `boxes` is how much one box of ammunition is worth.
pub fn collect<C>(world: &mut World, step: &mut Step<C>, player: Entity, boxes: f32) -> Vec<(String, String)> {
    let mut news = Vec::new();
    for taken in pickup::step(world, step) {
        let what = taken.what.clone();
        let words = match what.as_str() {
            "ammo" if fill(world, boxes) => ("ammo", "Ammunition".to_owned()),
            "repair" => match world.get_mut::<Health>(player).map(|health| health.heal(25.)) {
                Some(points) if points > 0. => ("heart", format!("+{points:.0}")),
                _ => {
                    pickup::refuse(world, &taken, 1);
                    continue;
                }
            },
            "ammo" => {
                pickup::refuse(world, &taken, 1);
                continue;
            }
            weapon if weapon.starts_with("weapons/") => {
                let had = all(world).iter().any(|(one, ..)| prefab(world, *one) == weapon);
                if had {
                    fill(world, 1.);
                    continue;
                }
                take(world, step, player, weapon);
                let new = in_hand(world).map(|(_, own, _)| (own.name.clone(), own.place)).unwrap_or_default();
                ("bolt", format!("{}  [{}]", new.0, new.1))
            }
            // Its name for the player stands in the prefab: `pickup.own.name`.
            thing => {
                if let Some(own) = world.get_mut::<Arms>(player) {
                    own.things.push(thing.to_owned());
                }
                let name = taken.own.get("name").and_then(Value::as_str).unwrap_or(thing);
                ("key", name.to_owned())
            }
        };
        news.push((words.0.to_owned(), words.1));
    }
    news
}

/// The player uses a station. `None`: it is no station.
pub fn serve<C>(world: &mut World, step: &mut Step<C>, player: Entity, it: Entity) -> Option<&'static str> {
    let own = world.get::<Station>(it)?.clone();
    let at = world.global(it).origin;
    let gave = own.waits <= 0.
        && match own.gives.as_str() {
            "repair" => world.get_mut::<Health>(player).is_some_and(|health| health.heal(health.most) > 0.),
            _ => fill(world, 100.),
        };
    if !gave {
        step.sound("refuse", at);
        return Some(if own.waits > 0. { "It is still empty" } else { "Nothing to fill" });
    }
    if let Some(station) = world.get_mut::<Station>(it) {
        station.waits = own.again;
    }
    step.sound(if own.gives == "repair" { "heal" } else { "reload" }, at);
    step.effect(world, "station", at);
    Some(if own.gives == "repair" { "Repaired" } else { "All weapons are full" })
}

/// Once in each tick, after `shoot::step`: empty cases fly, stations fill up again, and wells draw.
pub fn step<C>(world: &mut World, step: &mut Step<C>, player: Entity) {
    // Whoever pulls the trigger of an empty weapon has the best of the plain ones in his hands a moment later.
    let has = |gun: &Gun| gun.shots + gun.spare.unwrap_or(1) > 0;
    if in_hand(world).is_some_and(|(.., gun)| !has(gun) && gun.now.held && gun.now.calm > 20) {
        let full = all(world).into_iter().filter(|(.., gun)| has(gun)).map(|(_, _, own, _)| own.place);
        if let Some(place) = full.filter(|place| *place <= 3).max() {
            draw(world, step, player, Draw::Place(place));
        }
    }
    let lamp = |full: bool| Color::hex(if full { 0x5dffa0ff } else { 0xff5a3cff });
    let mut lamps = Vec::new();
    world.each::<&mut Station>(|one, own| {
        own.waits = (own.waits - Tick::DT as f32).max(0.);
        lamps.push((one, own.waits <= 0.));
    });
    for (one, full) in lamps {
        for part in world.children(one).to_vec() {
            if world.name(part).is_some_and(|name| name.ends_with(".lamp"))
                && let Some(material) = world.get_mut::<Material>(part)
            {
                material.emission = lamp(full);
            }
        }
    }
    let shot = in_hand(world).filter(|(_, own, gun)| gun.now.calm == 0 && gun.now.heat > 0. && !own.shell.is_empty());
    if let Some((one, shell, port)) = shot.map(|(one, own, _)| (one, own.shell.clone(), own.port)) {
        let place = world.global(moves::seen(world, one));
        let effect = step.effect(world, &shell, place * port);
        if let Some(own) = world.get_mut::<Transform>(effect) {
            own.rotation = place.basis.get_rotation_quaternion();
        }
    }
    let wells: Vec<(Entity, Well)> = world.all::<Well>().map(|(one, own)| (one, own.clone())).collect();
    for (one, own) in wells {
        let at = world.global(one).origin;
        if let Some(shot) = world.get_mut::<Shot>(one) {
            shot.velocity *= f64::from(1. - own.drag);
        }
        let near = world.all::<enemy::Enemy>().map(|(foe, _)| (foe, world.global(foe).origin + Vec3::UP * 0.8));
        let near: Vec<(Entity, Vec3)> = near.filter(|(_, foe)| foe.distance_to(at) < f64::from(own.radius)).collect();
        for (foe, from) in near {
            // Whoever is too heavy for it is only slowed.
            let heavy = world.get::<Health>(foe).is_none_or(|health| health.is_down() || health.most > 400.);
            let Some(character) = world.get_mut::<Character>(foe).filter(|_| !heavy) else { continue };
            let way = at - from;
            character.velocity = way.limit_length(1.) * f64::from(own.pull);
            enemy::hold(world, foe, 6);
        }
    }
}

pub fn types(types: &mut Types) {
    types.add::<Weapon>().add::<Arms>().add::<Station>().add::<Well>();
}
