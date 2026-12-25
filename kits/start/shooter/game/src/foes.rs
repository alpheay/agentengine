//! What the machines do beyond `system/enemy`: hide behind crates, get out of the way of shots, go to pieces and leave
//! something behind. And the three grades of difficulty.
use crate::kit::enemy::{self, Battle, Enemy, Level, Mind};
use crate::kit::health::{Health, Hit};
use crate::kit::shoot::Gun;
use agentengine_game::math::real;
use agentengine_game::nav::NavMesh;
use agentengine_game::physics::{Character, Filter, Physics};
use agentengine_game::prelude::*;
use agentengine_game::{Toward, Turns};
use std::collections::BTreeMap;

/// Beside an `enemy`: what it is worth, and its tricks.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Foe {
    pub points: u32,
    /// Prefabs that it may leave behind, and how often, from 0 to 1.
    pub drops: BTreeMap<String, f32>,
    /// The effect and the sound when it goes to pieces, and how many seconds after its last blow that is.
    pub effect: String,
    pub sound: String,
    pub lies: f32,
    /// The effect at its feet as long as it is faster than any legs, such as in the charge of the foreman.
    pub rushes: String,
    /// It looks for something to hide behind when it was hit, and shoots from there.
    pub hides: bool,
    /// How often it gets out of the way of a shot, from 0 to 1.
    pub dodges: f32,
    #[reflect(live)]
    pub now: Habits,
}

impl Default for Foe {
    fn default() -> Self {
        Self {
            points: 100,
            drops: BTreeMap::new(),
            effect: "explosion".into(),
            sound: "explosion-small".into(),
            lies: 1.2,
            rushes: String::new(),
            hides: false,
            dodges: 0.,
            now: Habits::default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Habits {
    /// The grade has been counted into its health.
    pub ready: bool,
    /// Ticks until it goes to pieces, once it is down.
    pub ends: Option<u32>,
    /// Where it hides, for how many ticks, and how many until it does so again.
    pub cover: Option<Vec3>,
    pub hidden: u32,
    pub waits: u32,
}

/// One grade of difficulty: a file of `assets/grades`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Grade {
    pub name: String,
    pub about: String,
    /// Where it stands among the others, from left to right.
    pub place: u32,
    /// How many times as much the player is hurt, and how much the machines can take.
    pub harm: f32,
    pub tough: f32,
    /// Points that the suit mends in a second, once nothing has hit it for `rest` seconds: `prefabs/hero.toml`.
    pub heals: f32,
    /// How much of a box of ammunition one gets, and how often machines leave something behind.
    pub ammo: f32,
    pub drops: f32,
    /// How clever the machines are, how many of them shoot or strike at the same time, and the seconds between them.
    pub level: Level,
    pub shooters: u32,
    pub attackers: u32,
    pub gap: f32,
}

impl Default for Grade {
    fn default() -> Self {
        Self {
            name: String::new(),
            about: String::new(),
            place: 0,
            harm: 1.,
            tough: 1.,
            heals: 0.,
            ammo: 1.,
            drops: 1.,
            level: Level::Normal,
            shooters: 2,
            attackers: 2,
            gap: 0.7,
        }
    }
}

/// All kinds of harm that there are in the game, for `health.takes` of the player.
const KINDS: [&str; 4] = ["", "fire", "laser", "magic"];

/// Let the grade count for this player and all fights.
pub fn grade(world: &mut World, player: Entity, grade: &Grade) {
    if let Some(health) = world.get_mut::<Health>(player) {
        health.takes = KINDS.iter().map(|kind| ((*kind).to_owned(), grade.harm)).collect();
        health.heals = grade.heals;
    }
    let battle = Battle {
        level: grade.level,
        attackers: Some(grade.attackers),
        shooters: Some(grade.shooters),
        gap: Some(grade.gap),
        ..world.first::<Battle>().map(|(_, own)| own.clone()).unwrap_or_default()
    };
    let one = world.first::<Battle>().map_or(player, |(one, _)| one);
    world.insert(one, battle);
}

/// Before `step.navigate`, after `enemy::step`.
pub fn step<C>(
    world: &mut World,
    step: &mut Step<C>,
    physics: &Physics,
    mesh: &NavMesh,
    player: Entity,
    grade: &Grade,
    random: &mut Random,
) {
    let eye = world.global(player).origin + Vec3::UP * 1.5;
    let aim = Eye::of(world).map_or(Vec3::FORWARD, |eye| eye.place.basis * Vec3::FORWARD);
    let shoots = world.all::<Gun>().any(|(_, gun)| gun.player && gun.now.calm == 0 && gun.now.heat > 0.);
    let all: Vec<(Entity, Foe)> = world.all::<Foe>().map(|(one, own)| (one, own.clone())).collect();
    for (one, mut own) in all {
        if !own.now.ready {
            own.now.ready = true;
            if let Some(health) = world.get_mut::<Health>(one) {
                health.most *= grade.tough;
            }
        }
        let at = world.global(one).origin;
        let speed = world.get::<Character>(one).map_or(0., |own| own.velocity.length());
        if !own.rushes.is_empty() && speed > 10. && step.tick.0.is_multiple_of(3) {
            step.effect(world, &own.rushes, at + Vec3::UP * 0.1);
        }
        if let Some(left) = own.now.ends {
            if left == 0 {
                burst(world, step, (physics, mesh, eye), random, one, &own);
                continue;
            }
            own.now.ends = Some(left - 1);
        } else {
            own.now.waits = own.now.waits.saturating_sub(1);
            if own.hides {
                hide(world, physics, mesh, one, &mut own.now, eye);
            }
            let to = at + Vec3::UP * 0.6 - eye;
            let aimed = to.normalized().dot(aim) > 0.99;
            if shoots && aimed && own.now.waits == 0 && own.dodges > 0. {
                own.now.waits = 50;
                let goes = random.chance(f64::from(own.dodges));
                let side = Vec3::UP.cross(aim).normalized() * if random.chance(0.5) { 1. } else { -1. };
                if let Some(character) = world.get_mut::<Character>(one).filter(|_| goes) {
                    character.velocity = side * 8. + Vec3::UP * 1.5;
                }
            }
        }
        if let Some(foe) = world.get_mut::<Foe>(one) {
            foe.now = own.now;
        }
    }
}

/// It walks to a place that the player does not see, waits there for a moment, and comes out again.
fn hide(world: &mut World, physics: &Physics, mesh: &NavMesh, one: Entity, now: &mut Habits, eye: Vec3) {
    let at = world.global(one).origin;
    let walls = Filter::all().still();
    let is_seen = |from: Vec3| {
        let way = from + Vec3::UP * 0.9 - eye;
        physics.ray(eye, way, way.length() as f32, &walls).is_none()
    };
    if let Some(cover) = now.cover {
        now.hidden = now.hidden.saturating_sub(1);
        // It was found, or has waited for long enough.
        let near = cover.distance_to(at) < 0.5;
        if now.hidden == 0 || near && now.hidden > 25 && is_seen(at) {
            (now.cover, now.waits) = (None, 150);
            return;
        }
        enemy::hold(world, one, 2);
        // It runs there as one runs, not sideways, and turns around behind the cover.
        if let Some(turns) = world.get_mut::<Turns>(one) {
            turns.at = if near { Toward::Point(eye) } else { Toward::Walk };
        }
        if let Some(walker) = world.get_mut::<Walker>(one) {
            walker.speed = 4.6;
            walker.go(cover);
        }
        return;
    }
    let fights = world.get::<Enemy>(one).is_some_and(|enemy| enemy.mind == Mind::Fights && enemy.now.turn == 0);
    let hurt = world.get::<Health>(one).is_some_and(|health| health.calm < 30);
    if !fights || !hurt || now.waits > 0 {
        return;
    }
    now.waits = 40;
    let places = (0..16).filter_map(|i| {
        let (turn, far) = ((f64::from(i) * 45.).to_radians(), if i < 8 { 3. } else { 5.5 });
        let way = Vec3::new(real::cos(turn) as f32, 0., real::sin(turn) as f32);
        mesh.nearest(at + way * far)
    });
    let hidden = places.filter(|place| place.distance_to(eye) > 4. && !is_seen(*place));
    if let Some(place) = hidden.min_by(|a, b| a.distance_to(at).total_cmp(&b.distance_to(at))) {
        (now.cover, now.hidden) = (Some(place), 130);
    }
}

fn burst<C>(
    world: &mut World,
    step: &mut Step<C>,
    (physics, mesh, eye): (&Physics, &NavMesh, Vec3),
    random: &mut Random,
    one: Entity,
    own: &Foe,
) {
    let middle = world.global(one).origin + Vec3::UP * 0.5;
    step.effect(world, &own.effect, middle);
    step.sound(&own.sound, middle);
    step.shake(world, 0.18, middle);
    let mut side = 0.;
    for (prefab, chance) in &own.drops {
        if random.chance(f64::from(*chance)) {
            // On the floor of the hall over which it flew, and beside a tub or a crate: where the player can walk to.
            let places = [(0., 0.), (1.5, 0.), (-1.5, 0.), (0., 1.5), (0., -1.5)].map(|(x, z)| {
                let from = middle + Vec3::new(side + x, 0., z);
                let below = physics.ray(from, Vec3::DOWN, 20., &Filter::all().still()).map_or(from, |hit| hit.point);
                mesh.nearest(below).unwrap_or(below)
            });
            let place = places.into_iter().find(|place| mesh.path(eye - Vec3::UP * 1.5, *place).is_ok());
            step.spawn(world, prefab, "", Transform::at(place.unwrap_or(places[0])));
            side += 0.6;
        }
    }
    world.despawn(one);
}

/// The last blows of this tick: how many points they are worth, and how many machines fell.
pub fn fallen(world: &mut World, hits: &[Hit], drops: f32) -> (u32, u32) {
    let (mut points, mut count) = (0, 0);
    for hit in hits.iter().filter(|hit| hit.is_death()) {
        let Some(one) = hit.blow.to else { continue };
        let Some(foe) = world.get_mut::<Foe>(one) else { continue };
        foe.now.ends = Some((foe.lies / Tick::DT as f32) as u32);
        for chance in foe.drops.values_mut() {
            *chance *= drops;
        }
        points += foe.points;
        count += 1;
    }
    (points, count)
}

pub fn types(types: &mut Types) {
    types.add::<Foe>().files::<Grade>("grades");
}
