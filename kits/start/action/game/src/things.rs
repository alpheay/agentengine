//! What stands around in the keep and does something: chests and what is in them, fires, sleepers, those who wait in the
//! ground, gates that somebody holds, and what one is told. All of them are components for the scenes.
use super::hero;
use crate::kit::boss::Boss;
use crate::kit::doors::{By, Opens};
use crate::kit::enemy::{self, Enemy};
use crate::kit::health::{self, Blow, Guard, Health, Hit};
use crate::kit::hud::Hud;
use crate::kit::pickup::{self, Pickup};
use crate::kit::{legs, moves};
use agentengine_game::prelude::*;
use agentengine_game::{Rig, RigKind};

/// Something that can be found: a file of `assets/loot`.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Loot {
    pub name: String,
    /// The player reads it once he has it. Empty says nothing, for coins.
    pub text: String,
    /// A picture of `flat/icons`.
    pub icon: String,
    /// The prefab that lies there.
    pub look: String,
    pub size: Option<f32>,
    pub sound: String,

    /// What it brings: coins, a part of the health, flasks, the next weapon of the hero, a key for the doors with this
    /// name, and the end of the level.
    pub gold: u32,
    pub heal: f32,
    pub flasks: u32,
    pub better: bool,
    pub key: String,
    pub ends: bool,
}

/// A chest gives it when it opens, a barrel when it breaks, and somebody when he is beaten: `holds.loot = ["coins"]`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Holds {
    /// Names of files in `assets/loot`.
    pub loot: Vec<String>,
    /// How often there is something, from 0 to 1.
    #[reflect(min = 0, max = 1)]
    pub chance: f32,
    /// It counts at the end of the level: how many of those have been found.
    pub counts: bool,
}

impl Default for Holds {
    fn default() -> Self {
        Self { loot: Vec::new(), chance: 1., counts: false }
    }
}

/// Where the hero begins, and to where he looks.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
pub struct Begins {}

/// One rests here: beside a `usable`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
pub struct Fire {}

/// Here the level ends: beside a `usable`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
pub struct Exit {}

/// Says something to whoever comes near.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Tells {
    /// The key of this action stands before the text, for as long as somebody is near and has not tried it. Without one
    /// it is a line that somebody says, once.
    pub action: String,
    pub who: String,
    pub text: String,
    /// How near, in metres. `None` is 5.
    pub reach: Option<f32>,
    /// Not any more, once this one is beaten or broken.
    pub until: String,
    #[reflect(live)]
    pub told: bool,
    /// For how many ticks the key has been shown.
    #[reflect(live)]
    pub seen: u32,
}

/// Sits there until it notices somebody: beside an `enemy`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
pub struct Sleeps {}

/// Somebody is in the ground here, and comes out when the hero is near.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Waits {
    pub prefab: String,
    /// In metres. `None` is 5.
    pub reach: Option<f32>,
}

/// On something that `opens`: it is shut while this one fights, and open before and after.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Bars {
    pub foe: String,
    /// Shut from the beginning, until this one is beaten.
    pub shut: bool,
}

/// A camera that looks for a moment at what a lever has opened far away.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Glance {
    /// How long it still looks, and through which camera one saw before.
    pub ticks: u32,
    pub back: Option<Entity>,
}

pub fn types(types: &mut Types) {
    types.files::<Loot>("loot").add::<Holds>().add::<Begins>().add::<Fire>().add::<Exit>();
    types.add::<Tells>().add::<Sleeps>().add::<Waits>().add::<Bars>().add::<Glance>();
}

/// Let all that something holds jump out of it. It lies around then, and whoever walks over it has it.
pub fn spill<C>(world: &mut World, step: &mut Step<C>, from: Entity, at: Vec3) {
    let Some(holds) = world.remove::<Holds>(from) else { return };
    let mut random = Random::new(step.tick.0).fork(&world.label(from));
    if !random.chance(f64::from(holds.chance)) {
        return;
    }
    let all: Vec<(String, u32)> = holds.loot.into_iter().map(|name| (name, 1)).collect();
    let made = pickup::scatter(world, step, &all, at.into(), random.bits());
    let files = world.files::<Loot>();
    for (thing, (name, _)) in made.into_iter().zip(all) {
        let loot = match files.find(&name) {
            Ok(loot) => loot,
            Err(fault) => {
                step.fault(fault);
                continue;
            }
        };
        if let Some(own) = world.get_mut::<Pickup>(thing) {
            (own.look, own.sound) = (loot.look.clone(), loot.sound.clone());
            own.lies.scale = Vec3::splat(loot.size.unwrap_or(1.));
            (own.height, own.bob) = if loot.gold > 0 { (0.12, 0.) } else { (0.6, 0.06) };
        }
    }
}

/// Who is beaten and what is broken gives what it held. Before `doors::step`, which takes away what is broken.
pub fn drop_loot<C>(world: &mut World, step: &mut Step<C>) {
    for it in world.having::<(&Holds, &Health)>() {
        if !hero::is_up(world, it) {
            let mut at = legs::feet(world, it);
            // Nobody finds a crown below a king. Where he stood at first there is room, and else beside him.
            let home = world.get::<Enemy>(it).and_then(|own| own.now.home).filter(|_| world.has::<Boss>(it));
            if let Some(home) = home {
                let way = home - at;
                at += if way.length() > 2. { way.normalized() } else { world.global(it).basis.x().normalized() } * 2.8;
            }
            spill(world, step, it, at);
        }
    }
}

/// Whom a boss has called falls with him, so that nobody disturbs the end.
pub fn fall_with_him(world: &mut World, hits: &mut Vec<Hit>) {
    let fallen: Vec<Entity> = hits.iter().filter(|hit| hit.is_death()).filter_map(|hit| hit.blow.to).collect();
    for boss in fallen {
        for friend in world.get::<Boss>(boss).map_or(Vec::new(), |own| own.now.friends.clone()) {
            let Some(harm) = world.get::<Health>(friend).map(|own| own.left() + own.armour) else { continue };
            hits.push(health::hurt(world, Blow { to: Some(friend), harm, ..Blow::default() }));
        }
    }
}

/// If this is a lever and its gate is not near, look there.
pub fn glance<C>(world: &mut World, step: &mut Step<C>, hero: Entity, lever: Entity) {
    let Some(own) = world.get::<Opens>(lever).filter(|own| own.by == By::Hand && !own.group.is_empty()) else { return };
    let gate = world.all::<Opens>().find(|(it, other)| *it != lever && other.group == own.group);
    let Some((gate, _)) = gate else { return };
    let (place, here) = (world.global(gate), legs::feet(world, hero));
    if (place.origin - here).length() < 9. {
        return;
    }
    // From the side where he is.
    let ahead = place.basis * Vec3::FORWARD;
    let ahead = ahead * (here - place.origin).dot(ahead).signum();
    let from = Transform::at(place.origin + ahead * 6. + place.basis.x() * 1.6 + Vec3::UP * 2.4);
    let eye = world.spawn_unnamed();
    let back = world.first::<Rig>().map(|(it, _)| it);
    world.insert(eye, from);
    world.insert(eye, Camera::default());
    world.insert(eye, Rig::new(RigKind::Still, gate));
    world.insert(eye, Glance { ticks: 110, back });
    step.camera(world, eye, 0.);
}

/// He looks somewhere else, so he does nothing in the meantime, and nobody hurts him.
pub fn glances(world: &World) -> bool {
    world.first::<Glance>().is_some()
}

/// Once in each tick, before the enemies think: what waits for somebody, and what is told. `tried` are the actions of
/// this tick.
pub fn step<C>(world: &mut World, step: &mut Step<C>, hero: Entity, hud: &mut Hud, tried: &[&str]) {
    if let Some((eye, own)) = world.first::<Glance>().map(|(eye, own)| (eye, own.clone())) {
        if let Some(health) = world.get_mut::<Health>(hero) {
            health.safe = health.safe.max(2);
        }
        if own.ticks > 0 {
            world.insert(eye, Glance { ticks: own.ticks - 1, ..own });
        } else {
            world.despawn(eye);
            own.back.into_iter().for_each(|back| step.camera(world, back, 0.));
        }
    }
    let here = legs::feet(world, hero);
    let near = |world: &World, it: Entity, reach: Option<f32>| {
        let way = world.global(it).origin - here;
        way.y.abs() < 2.2 && way.length() < f64::from(reach.unwrap_or(5.))
    };
    sleep(world, step);
    for it in world.having::<&Waits>() {
        let Some(own) = world.get::<Waits>(it).filter(|own| near(world, it, own.reach)).cloned() else { continue };
        let place = world.get::<Transform>(it).copied().unwrap_or_default();
        world.remove::<Waits>(it);
        let holds = world.remove::<Holds>(it);
        let Some(foe) = step.spawn(world, &own.prefab, "", Transform::at(place.position)) else { continue };
        if let Some(holds) = holds {
            world.insert(foe, holds);
        }
        turn_to(world, foe, here);
        moves::play(world, step, foe, &["spawn", "rise"], 0.);
        enemy::hunt(world, foe, hero);
        enemy::hold(world, foe, 80);
        step.effect(world, "boss-call", place.position);
        step.sound("bones-hurt", place.position);
    }
    for it in world.having::<&Tells>() {
        let Some(own) = world.get::<Tells>(it).filter(|own| near(world, it, own.reach)).cloned() else { continue };
        let is_over = !own.until.is_empty() && world.find(&own.until).is_none_or(|it| !hero::is_up(world, it));
        // Not everybody has a shield.
        let cannot = own.action == "block" && !world.has::<Guard>(hero);
        if own.told || is_over || cannot {
            continue;
        }
        if !own.action.is_empty() {
            hud.hint(&own.action, &own.text);
            // Who has read it and tried it knows it everywhere.
            if own.seen > 120 && tried.contains(&own.action.as_str()) {
                world.each::<&mut Tells>(|_, other| other.told |= other.action == own.action);
            }
            world.get_mut::<Tells>(it).unwrap().seen += 1;
            continue;
        }
        hud.speaks(&own.who, &own.text, 2. + own.text.len() as f64 * 0.06);
        world.get_mut::<Tells>(it).unwrap().told = true;
    }
    for it in world.having::<(&Bars, &Opens)>() {
        let own = world.get::<Bars>(it).cloned().unwrap_or_default();
        let foe = world.find(&own.foe).filter(|foe| hero::is_up(world, *foe));
        // They fall behind the hero, and never before his nose.
        let place = world.global(it);
        let side = |at: Vec3| (at - place.origin).dot(place.basis * Vec3::FORWARD);
        let is_in = |foe: &Enemy| foe.now.home.is_some_and(|home| side(here) * side(home).signum() > 1.8);
        let foe = foe.and_then(|foe| world.get::<Enemy>(foe));
        let (fights, falls) = foe.map_or((false, false), |foe| (own.shut || foe.is_after(), own.shut || is_in(foe)));
        if let Some(opens) = world.get_mut::<Opens>(it) {
            opens.wish = !fights || opens.wish && !falls;
        }
    }
}

/// Those who sit do nothing until they have noticed somebody.
fn sleep<C>(world: &mut World, step: &mut Step<C>) {
    for it in world.having::<(&Sleeps, &Enemy)>() {
        let is_up = hero::is_up(world, it);
        if is_up && !world.get::<Enemy>(it).is_some_and(Enemy::is_after) {
            moves::hold(world, step, it, "sitting", 0.);
            enemy::hold(world, it, 2);
            continue;
        }
        world.remove::<Sleeps>(it);
        if is_up {
            moves::stop(world, it, "sitting", 0.1);
            moves::play(world, step, it, &["sit_up"], 0.1);
            enemy::hold(world, it, 70);
            step.sound("bones-hurt", world.global(it).origin).volume = 0.6;
        }
    }
}

fn turn_to(world: &mut World, who: Entity, at: Vec3) {
    let way = at - world.global(who).origin;
    let turn = Vec3::FORWARD.signed_angle_to(Vec3::new(way.x, 0., way.z), Vec3::UP);
    if let Some(place) = world.get_mut::<Transform>(who) {
        place.rotation = Quat::from_axis_angle(Vec3::UP, turn);
    }
}
