//! Those who go down into the keep: their files, what one of them carries from floor to floor, and what he does.
use crate::kit::fight::Blade;
use crate::kit::health::{self, Blow, Guard, Health, Hit};
use crate::kit::shoot::Gun;
use crate::kit::third_person::ThirdPerson;
use crate::kit::{enemy, moves, numbers};
use agentengine_game::animation::Attached;
use agentengine_game::physics::{Filter, Physics, Shape as Solid};
use agentengine_game::prelude::*;
use agentengine_game::{Rig, Toward, Trail, View};
use std::collections::BTreeMap;

/// Somebody who can be chosen: a file of `assets/heroes`.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Hero {
    /// Its place on the title page, from the left.
    pub order: i32,
    pub name: String,
    pub text: String,
    pub prefab: String,
    /// The first one is in the hand at the beginning, and each `better` of the loot brings the next.
    pub weapons: Vec<Weapon>,
    /// What the key for a heavy strike does for somebody whose weapon cannot do that.
    pub burst: Option<Burst>,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Weapon {
    pub name: String,
    pub prefab: String,
    /// Points of one strike or shot.
    pub harm: f32,
}

/// A ring of force around somebody.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Burst {
    pub harm: f32,
    pub radius: f32,
    pub push: f32,
    /// Seconds from one to the next.
    pub every: f32,
}

/// How hard it is: `[easy]`, `[normal]` and `[hard]` of `assets/rules.toml`.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Ease {
    pub name: String,
    pub text: String,
    /// How much a hero can take, and how much his blows take from others, as parts of the usual.
    #[reflect(min = 0.1)]
    pub health: f32,
    #[reflect(min = 0.1)]
    pub harm: f32,
    /// So many foes strike at the same time.
    #[reflect(min = 1)]
    pub attackers: u32,
}

/// What a fire sells for gold.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Upgrade {
    pub name: String,
    pub label: String,
    pub text: String,
    pub icon: String,
    /// Of the first one, and how much more each further one costs.
    pub price: u32,
    pub more: u32,
    /// So often it can be bought.
    pub most: u32,
    /// What one brings: points of health, a part more harm, points of the shield, one more flask.
    pub health: f32,
    pub harm: f32,
    pub guard: f32,
    pub flasks: u32,
}

/// All numbers of the game that belong to nobody in particular: `assets/rules.toml`.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Rules {
    pub flasks: u32,
    /// The part of the health that one flask brings back.
    #[reflect(min = 0, max = 1)]
    pub flask: f32,
    /// From so far a foe can be locked on, in metres.
    pub lock: f32,
    pub easy: Ease,
    pub normal: Ease,
    pub hard: Ease,
    pub upgrades: Vec<Upgrade>,
}

pub static RULES: Tuning<Rules> = Tuning::new("assets/rules.toml", include_str!("../assets/rules.toml"));

/// Who goes, and how hard it is. The player chooses it on the title page.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Choice {
    pub hero: String,
    pub level: enemy::Level,
}

impl Default for Choice {
    fn default() -> Self {
        Self { hero: "knight".into(), level: enemy::Level::Normal }
    }
}

impl Choice {
    pub fn ease(&self) -> &'static Ease {
        match self.level {
            enemy::Level::Easy => &RULES.get().easy,
            enemy::Level::Normal => &RULES.get().normal,
            enemy::Level::Hard => &RULES.get().hard,
        }
    }
}

/// What a hero carries from one floor to the next.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Run {
    pub choice: Choice,
    pub gold: u32,
    pub flasks: u32,
    /// Which of his weapons he has.
    pub weapon: u32,
    pub bought: BTreeMap<String, u32>,
    /// Those of this floor.
    pub keys: Vec<String>,
}

impl Run {
    /// All that was bought of something, such as health.
    fn sum(&self, of: impl Fn(&Upgrade) -> f32) -> f32 {
        RULES.get().upgrades.iter().map(|one| of(one) * self.bought.get(&one.name).copied().unwrap_or(0) as f32).sum()
    }
    pub fn most_flasks(&self) -> u32 {
        RULES.flasks + self.sum(|one| one.flasks as f32) as u32
    }
    /// What the next one costs, or `None` if he has them all.
    pub fn price(&self, of: &Upgrade) -> Option<u32> {
        let has = self.bought.get(&of.name).copied().unwrap_or(0);
        (has < of.most).then_some(of.price + of.more * has)
    }
    /// The first thing that he can pay.
    pub fn affords(&self) -> Option<&'static str> {
        let can_pay = |one: &&Upgrade| self.price(one).is_some_and(|price| price <= self.gold);
        RULES.get().upgrades.iter().find(can_pay).map(|one| one.name.as_str())
    }
    pub fn buy(&mut self, name: &str) -> bool {
        let Some(price) = RULES.get().upgrades.iter().find(|one| one.name == name).and_then(|one| self.price(one))
        else {
            return false;
        };
        if price > self.gold {
            return false;
        }
        self.gold -= price;
        *self.bought.entry(name.to_owned()).or_default() += 1;
        true
    }
}

/// What the hero does besides walking and fighting.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Player {
    /// As it is in the prefab.
    pub health: f32,
    pub guard: f32,
    /// Ticks until the flask is empty.
    pub drinks: u32,
    /// Ticks for which he still wants to drink, as soon as he can.
    pub thirst: u32,
    /// Ticks until the next burst.
    pub waits: u32,
    /// So many ticks the camera still turns to where he looks.
    pub turns: u32,
}

/// Everybody of a folder of files, in their order.
pub fn all(world: &World) -> Vec<(String, Hero)> {
    let files = world.files::<Hero>();
    let mut all: Vec<_> = files.iter().map(|(name, hero)| (name.clone(), hero.clone())).collect();
    all.sort_by_key(|(_, hero)| hero.order);
    all
}

pub fn of(world: &World, name: &str) -> Hero {
    world.files::<Hero>().get(name).cloned().unwrap_or_else(|| all(world).into_iter().next().unwrap_or_default().1)
}

/// Bring the hero of this run into the level, with the camera behind him.
pub fn enter<C>(world: &mut World, step: &mut Step<C>, run: &Run, place: Transform) -> Option<Entity> {
    let hero = step.spawn(world, &of(world, &run.choice.hero).prefab, "hero", place)?;
    let own = Player {
        health: world.get::<Health>(hero).map_or(100., |own| own.most),
        guard: world.get::<Guard>(hero).map_or(0., |own| own.most),
        ..Player::default()
    };
    world.insert(hero, own);
    let ahead = place.forward();
    let yaw = Vec3::FORWARD.signed_angle_to(Vec3::new(ahead.x, 0., ahead.z), Vec3::UP).to_degrees() as f32;
    world.each::<&mut Rig>(|_, rig| {
        if rig.target.is_none() {
            (rig.target, rig.yaw) = (Some(hero), Some(yaw));
        }
    });
    arm(world, step, run, hero);
    Some(hero)
}

/// Put the weapon of the run into his hand, and give him what he has bought.
pub fn arm<C>(world: &mut World, step: &mut Step<C>, run: &Run, hero: Entity) {
    let ease = run.choice.ease();
    let Some(own) = world.get::<Player>(hero).cloned() else { return };
    if let Some(health) = world.get_mut::<Health>(hero) {
        let share = health.share();
        health.most = ((own.health + run.sum(|one| one.health)) * ease.health).round();
        health.lost = health.most * (1. - share);
    }
    if let Some(guard) = world.get_mut::<Guard>(hero) {
        guard.most = own.guard + run.sum(|one| one.guard);
    }
    let all = of(world, &run.choice.hero).weapons;
    let Some(weapon) = all.get(run.weapon as usize).or(all.last()) else { return };
    let figure = moves::figure(world, hero).unwrap_or(hero);
    let right = |one: &Entity| world.get::<Attached>(*one).is_some_and(|on| on.bone == "handslot.r");
    let held: Vec<Entity> = world.children(figure).iter().copied().filter(right).collect();
    for one in held {
        world.despawn(one);
    }
    let Some(new) = step.spawn(world, &weapon.prefab, "hero.weapon", Transform::default()) else { return };
    let _ = world.attach(new, Some(figure));
    let harm = weapon.harm * (1. + run.sum(|one| one.harm)) * ease.harm;
    if let Some(gun) = world.get_mut::<Gun>(new) {
        (gun.player, gun.at, gun.harm) = (true, Toward::Camera, harm);
    } else {
        // The blade itself is as long as its trail.
        let blade = world.get::<Blade>(new).cloned();
        let ends = world.get::<Trail>(new).map(|trail| (trail.from, trail.to));
        let blade = blade.unwrap_or_else(|| {
            let (_, to) = ends.unwrap_or((Vec3::ZERO, Vec3::new(0., 1.1, 0.)));
            Blade { to, ..Blade::default() }
        });
        world.insert(new, Blade { harm, ..blade });
    }
}

/// Look at the nearest foe before the camera and circle around him, or stop that. With nobody there the camera goes
/// behind the hero.
pub fn lock(world: &mut World, physics: &Physics, hero: Entity) {
    let Some(own) = world.get::<ThirdPerson>(hero) else { return };
    let is_free = own.foe.is_none();
    let foe = if is_free { nearest(world, physics, hero, RULES.lock, 60.) } else { None };
    if let Some(own) = world.get_mut::<Player>(hero).filter(|_| is_free && foe.is_none()) {
        own.turns = 24;
    }
    if let Some(own) = world.get_mut::<ThirdPerson>(hero) {
        own.foe = foe;
    }
}

/// Whether no wall is between the two.
pub fn sees(world: &World, physics: &Physics, who: Entity, other: Entity) -> bool {
    let from = health::middle(world, who) + Vec3::UP * 0.4;
    let way = health::middle(world, other) - from;
    physics.ray(from, way, way.length() as f32, &Filter::all().still()).is_none()
}

/// The foe that he sees and that is the nearest to where the camera looks. Who stands beside him counts wherever it
/// looks.
fn nearest(world: &World, physics: &Physics, hero: Entity, far: f32, angle: f32) -> Option<Entity> {
    let from = world.global(hero).origin;
    let ahead = View::of(world).along(Vec2::new(0., 1.));
    let cost = |who: Entity| {
        let way = world.global(who).origin - from;
        let turned = way.angle_to(ahead).to_degrees();
        let is_there = turned < f64::from(angle) || way.length() < 4.5;
        (is_there && way.length() < f64::from(far) && way.y.abs() < 3.).then_some(way.length() + turned * 0.06)
    };
    let foes = world.all::<enemy::Enemy>().map(|(who, _)| who).filter(|who| is_up(world, *who));
    let near = foes.filter_map(|who| Some((who, cost(who)?))).filter(|(who, _)| sees(world, physics, hero, *who));
    near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(who, _)| who)
}

pub fn is_up(world: &World, who: Entity) -> bool {
    world.get::<Health>(who).is_some_and(|own| !own.is_down())
}

/// Once in each tick: who is beaten, far away or behind a wall is not looked at any more, but the next one who is near.
/// `system/fight` tells the camera about him, and it turns by itself.
pub fn follow<C>(world: &mut World, step: &Step<C>, physics: &Physics, hero: Entity) {
    let Some(foe) = world.get::<ThirdPerson>(hero).and_then(|own| own.foe) else {
        let ahead = moves::figure(world, hero).map(|figure| world.global(figure).basis * Vec3::FORWARD);
        let own = world.get_mut::<Player>(hero).filter(|own| own.turns > 0);
        let ahead = ahead.filter(|_| own.map(|own| own.turns -= 1).is_some());
        if let Some(ahead) = ahead {
            world.each::<&mut Rig>(|_, rig| turn(rig, ahead));
        }
        return;
    };
    let way = if world.contains(foe) { world.global(foe).origin - world.global(hero).origin } else { Vec3::ZERO };
    let is_gone = !world.contains(foe) || !is_up(world, foe) || way.length() > f64::from(RULES.lock) * 1.4;
    if is_gone || step.tick.0.is_multiple_of(40) && !sees(world, physics, hero, foe) {
        // On to the next one, if he stands near.
        let next = nearest(world, physics, hero, 7., 100.);
        if let Some(own) = world.get_mut::<ThirdPerson>(hero) {
            own.foe = next;
        }
    }
}

/// Turn the camera a part of the way, but never far in one tick.
fn turn(rig: &mut Rig, to: Vec3) {
    let now = rig.yaw.unwrap_or(0.);
    let to = Vec3::FORWARD.signed_angle_to(Vec3::new(to.x, 0., to.z), Vec3::UP).to_degrees() as f32;
    let left = (to - now + 540.).rem_euclid(360.) - 180.;
    rig.yaw = Some(now + (left * 0.18).clamp(-12., 12.));
    let pitch = rig.pitch.unwrap_or(-11.);
    rig.pitch = Some(pitch + (-15. - pitch) * 0.11);
}

/// The end: he has it on his head, and one sees his face at last.
pub fn triumph<C>(world: &mut World, step: &mut Step<C>, hero: Entity, crown: &str) {
    let figure = moves::figure(world, hero).unwrap_or(hero);
    if let Some(crown) = step.spawn(world, crown, "hero.crown", Transform::default()) {
        if let Some(on) = world.get_mut::<Attached>(crown) {
            on.position.y += 0.2; // A helmet is higher than hair.
        }
        let _ = world.attach(crown, Some(figure));
    }
    moves::play(world, step, hero, &["cheer", "taunt"], 0.2);
    let ahead = world.global(figure).basis * Vec3::FORWARD;
    let yaw = Vec3::FORWARD.signed_angle_to(Vec3::new(ahead.x, 0., ahead.z), Vec3::UP).to_degrees() as f32;
    world.each::<&mut Rig>(|_, rig| {
        // He stands beside the page then.
        (rig.yaw, rig.pitch, rig.side, rig.distance) = (Some(yaw + 160.), Some(-6.), Some(-0.9), Some(3.6));
    });
    step.cut(hero);
}

/// The wish to drink, or why that is not possible. The flask helps only when it is empty, so not in the middle of a
/// fight. Who has just been hit or strikes drinks as soon as he can.
pub fn drink<C>(world: &mut World, step: &mut Step<C>, run: &mut Run, hero: Entity) -> Option<&'static str> {
    let hurt = world.get::<Health>(hero).is_some_and(|own| own.lost > 0. && !own.is_down());
    let busy = moves::is_busy(world, hero);
    let own = world.get_mut::<Player>(hero).filter(|own| own.drinks == 0)?;
    if run.flasks == 0 || !hurt {
        step.sound("error", ()).volume = 0.4;
        return Some(if hurt { "The flasks are empty" } else { "Not hurt" });
    }
    own.thirst = if busy { own.thirst.max(45) } else { 0 };
    if busy {
        return None;
    }
    run.flasks -= 1;
    moves::play_over(world, step, hero, &["drink"], 0.1);
    step.sound("drink", world.global(hero).origin);
    if let Some(own) = world.get_mut::<Player>(hero) {
        own.drinks = 40;
    }
    None
}

/// Heal somebody by a part of what he can take, and show it.
pub fn heal<C>(world: &mut World, step: &mut Step<C>, hero: Entity, share: f32) {
    let Some(own) = world.get_mut::<Health>(hero) else { return };
    let points = own.heal(own.most * share);
    if points > 0. {
        numbers::heal(world, step.tick, hero, points);
        let at = world.global(hero).origin;
        step.effect_for(world, "healing", at, 0.7);
        step.sound("heal", at);
    }
}

/// What goes on by itself: the flask becomes empty, and the next burst comes nearer.
pub fn step<C>(world: &mut World, step: &mut Step<C>, run: &mut Run, hero: Entity) {
    if step.is_frozen(world) || !is_up(world, hero) {
        return;
    }
    let Some(own) = world.get_mut::<Player>(hero) else { return };
    own.waits = own.waits.saturating_sub(1);
    own.drinks = own.drinks.saturating_sub(1);
    let empty = own.drinks == 1;
    let thirsty = own.thirst > 0;
    own.thirst = own.thirst.saturating_sub(1);
    if empty {
        heal(world, step, hero, RULES.flask);
    }
    if thirsty && !moves::is_busy(world, hero) {
        // It was possible when he wished it.
        let _ = drink(world, step, run, hero);
    }
}

/// The ring of force of a mage: everybody around him is hurt and flies away.
pub fn burst<C>(world: &mut World, step: &mut Step<C>, physics: &Physics, hero: Entity, burst: &Burst) -> Vec<Hit> {
    let ready = world.get::<Player>(hero).is_some_and(|own| own.waits == 0) && is_up(world, hero);
    if !ready || moves::is_busy(world, hero) {
        return Vec::new();
    }
    let at = world.global(hero).origin;
    moves::play(world, step, hero, &["summon", "cast_long", "cast"], 0.08);
    step.effect(world, "nova", at);
    step.sound("summon", at);
    step.shake(world, 0.35, at);
    if let Some(own) = world.get_mut::<Player>(hero) {
        own.waits = (burst.every * 60.) as u32;
    }
    let place = Transform { position: at + Vec3::UP, ..Transform::default() };
    let parts = physics.overlap(&Solid::Ball { radius: burst.radius }, &place, &Filter::all().without(hero));
    let mut all: Vec<Entity> = parts.into_iter().filter_map(|part| health::owner(world, part)).collect();
    all.sort_unstable();
    all.dedup();
    all.retain(|who| !health::are_friends(world, hero, *who) && is_up(world, *who));
    let mut hits = Vec::new();
    for to in all {
        let middle = health::middle(world, to);
        let push = Vec3::new(middle.x - at.x, 0., middle.z - at.z).normalized() * f64::from(burst.push);
        let blow = Blow { to: Some(to), by: Some(hero), harm: burst.harm, at: middle, push, kind: "magic".into() };
        hits.push(health::hurt(world, blow));
    }
    hits
}

/// He has a gun or a staff, so the key for a strike shoots.
pub fn shoots(world: &World) -> bool {
    world.all::<Gun>().any(|(_, gun)| gun.player)
}
