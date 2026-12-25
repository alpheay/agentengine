//! Small life: people who stroll, hens that do not want to go home, and what stands in their way.
use super::fight::{Hero, brief, chance};
use super::state::{Command, State};
use crate::kit::flat_top_down::{FlatTopDown, Walks};
use crate::kit::pickup::{self, Usable};
use agentengine_game::math;
use agentengine_game::physics::{Filter2, Shape2 as Solid};
use agentengine_game::prelude::*;
use agentengine_game::sprite::Tilemap;

/// Walks around a little and stands still again. Also for animals.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Stroll {
    /// How far from home, in cells, and how fast.
    pub far: f32,
    pub speed: f32,
    /// About so many seconds between two walks.
    pub rests: f32,
    pub home: Option<Vec2>,
    #[reflect(live)]
    pub goal: Option<Vec2>,
    #[reflect(live)]
    pub waits: f32,
}
impl Default for Stroll {
    fn default() -> Self {
        Self { far: 2., speed: 1.3, rests: 4., home: None, goal: None, waits: 0. }
    }
}

/// It runs away from the hero, and he can carry it.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Hen {
    pub held: bool,
    /// It is in a coop, and content.
    pub home: bool,
    /// Ticks until it has to take breath, or until it runs again.
    pub breath: u32,
}
/// Where hens belong.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
pub struct Coop {
    pub size: Vec2,
}

impl State {
    pub fn stroll(&mut self, step: &mut Step<Command>) {
        let hero = self.stands().map(|(_, at)| at);
        let waits = self.waits();
        let with = self.dialogue.now.as_ref().and_then(|now| now.with);
        if let Some((with, at)) = with.zip(hero) {
            let way = at - self.place(with);
            if let Some(own) = self.world.get_mut::<Walks>(with) {
                own.way = way.normalized();
            }
        }
        for it in self.world.having::<(&Stroll, &Character2)>() {
            let Some(mut own) = self.world.get::<Stroll>(it).cloned() else { continue };
            let at = self.place(it);
            let home = *own.home.get_or_insert(at);
            let mut walk = Vec2::ZERO;
            let near = hero.is_some_and(|hero| (hero - at).length() < 1.3);
            let hen = self.world.get::<Hen>(it).cloned();
            if let Some(mut hen) = hen.filter(|hen| !hen.held) {
                hen.breath = hen.breath.saturating_sub(1);
                let off = hero.map_or(Vec2::new(99., 0.), |hero| at - hero);
                if !hen.home && off.length() < 2.6 && !waits {
                    if hen.breath == 0 {
                        hen.breath = 105;
                        step.sound("ambience/bird", at);
                    }
                    if hen.breath > 45 {
                        walk = (off.normalized() + off.normalized().orthogonal() * 0.35).normalized() * 3.4;
                    }
                }
                self.world.insert(it, hen);
            }
            if walk == Vec2::ZERO && !waits && !near {
                own.waits -= step.seconds as f32;
                if let Some(goal) = own.goal {
                    walk = (goal - at).normalized() * f64::from(own.speed);
                    if (goal - at).length() < 0.12 || own.waits < 0. {
                        (own.goal, own.waits) = (None, own.rests);
                    }
                } else if own.waits < 0. {
                    let mut random = chance(step.tick, at);
                    let goal = home + random.direction2() * random.range(0.3, 1.) * f64::from(own.far);
                    own.goal = Some(goal);
                    own.waits = (goal - at).length() as f32 / own.speed + 0.3;
                }
            }
            if let Some(body) = self.world.get_mut::<Character2>(it) {
                body.walk = walk;
            }
            self.world.insert(it, own);
        }
        self.carry(step);
    }

    fn held(&self) -> Option<Entity> {
        self.world.all::<Hen>().find(|(_, own)| own.held).map(|(it, _)| it)
    }

    fn carry(&mut self, step: &mut Step<Command>) {
        for it in self.world.having::<&Hen>() {
            if pickup::answer(&mut self.world, it).is_some() && self.held().is_none() {
                self.hold_hen(it, true);
                step.sound("ui/select", self.place(it)).volume = 0.6;
                self.hud.speaks("Hen", "Bok.", 1.2);
            }
        }
        let Some((it, (_, at))) = self.held().zip(self.stands()) else { return };
        if let Some(place) = self.world.get_mut::<Transform2>(it) {
            place.position = at + Vec2::new(0., 0.75);
        }
    }

    fn hold_hen(&mut self, it: Entity, held: bool) {
        if let Some(own) = self.world.get_mut::<Hen>(it) {
            own.held = held;
        }
        if let Some(own) = self.world.get_mut::<Sprite>(it) {
            own.order = if held { 1.2 } else { 0. };
        }
        if let Some(own) = self.world.get_mut::<Collider2>(it) {
            own.sensor = held;
        }
        if let Some(own) = self.world.get_mut::<Usable>(it) {
            own.on = !held;
        }
    }

    /// Whoever carries a hen puts it down with the same key. Whether there was one.
    pub fn let_go(&mut self, step: &mut Step<Command>) -> bool {
        let Some((it, (who, at))) = self.held().zip(self.stands()) else { return false };
        let looks = self.world.get::<FlatTopDown>(who).map_or(Vec2::DOWN, |own| own.looks);
        let filter = Filter2::all().still();
        let free = |to: Vec2| {
            let place = Transform2 { position: to + Vec2::new(0., 0.12), ..Transform2::default() };
            self.physics.overlap(&Solid::Ball { radius: 0.22 }, &place, &filter).is_empty()
        };
        let to = [at + looks * 0.8, at + looks * 0.5, at].into_iter().find(|to| free(*to)).unwrap_or(at);
        self.hold_hen(it, false);
        if let Some(place) = self.world.get_mut::<Transform2>(it) {
            place.position = to;
        }
        step.sound("ambience/bird", to);
        brief(&mut self.world, step, "dust", to);
        let coop = self.world.all::<Coop>().find(|(coop, own)| {
            let off = self.place(*coop) - to;
            off.x.abs() < own.size.x * 0.5 && off.y.abs() < own.size.y * 0.5
        });
        if coop.is_some() {
            if let Some(own) = self.world.get_mut::<Hen>(it) {
                own.home = true;
            }
            if let Some(own) = self.world.get_mut::<Stroll>(it) {
                (own.home, own.goal, own.far) = (Some(to), None, 0.8);
            }
            self.world.remove::<Usable>(it);
            let name = self.world.label(it);
            self.trip.done.insert(format!("{}/{name}", self.trip.map));
            self.quests.count(&self.world, "hen", 1);
            brief(&mut self.world, step, "says-heart", to + Vec2::new(0., 0.9));
            step.sound("ui/star", to).volume = 0.5;
        }
        if let Some(hero) = self.world.get_mut::<Hero>(who) {
            hero.next = None;
        }
        true
    }
}

/// Goes gently up and down, as boats do.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Bob {
    pub up: f32,
    pub seconds: f32,
    pub home: Option<Vec2>,
}
impl Default for Bob {
    fn default() -> Self {
        Self { up: 0.06, seconds: 3., home: None }
    }
}

/// Small clips of `sprites/stuff.webp` that come up around it, now here and now there: petals, a fish that jumps.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Breeze {
    pub clip: String,
    pub size: Vec2,
    /// Seconds from one to the next.
    #[reflect(min = 0.02)]
    pub every: f32,
    pub velocity: Vec2,
    pub ticks: u32,
    /// If it comes and goes slowly: how strong it is in between.
    pub fades: f32,
    pub prefab: String,
    pub sound: String,
    /// Only over this tile of the land, such as `water`.
    pub on: String,
    /// It is wherever the camera is.
    pub follows: bool,
    #[reflect(live)]
    pub waits: f32,
}
impl Default for Breeze {
    fn default() -> Self {
        Self {
            clip: "petal".into(),
            size: Vec2::ONE,
            every: 1.,
            velocity: Vec2::ZERO,
            ticks: 40,
            fades: 0.,
            prefab: "brief".into(),
            sound: String::new(),
            on: String::new(),
            follows: false,
            waits: 0.,
        }
    }
}

/// Everything that moves without a reason.
pub fn drift(world: &mut World, step: &mut Step<Command>) {
    let time = step.tick.0 as f64 * Tick::DT;
    let eye = world.first::<Camera2>().and_then(|(it, _)| world.get::<Transform2>(it)).map(|own| own.position);
    world.each::<(&mut Bob, &mut Transform2)>(|_, (own, place)| {
        let home = *own.home.get_or_insert(place.position);
        let part = time / f64::from(own.seconds.max(0.1)) + home.x() * 0.13;
        place.position = home + vec2(0., math::real::sin(part * std::f64::consts::TAU) * f64::from(own.up));
    });
    for it in world.having::<(&Breeze, &Transform2)>() {
        let at = world.get::<Transform2>(it).map_or(Vec2::ZERO, |own| own.position);
        let Some(own) = world.get_mut::<Breeze>(it) else { continue };
        own.waits -= step.seconds as f32;
        if own.waits > 0. {
            continue;
        }
        let mut random = chance(step.tick, at + Vec2::new(it.index() as f32, 0.));
        own.waits = own.every * random.range(0.6, 1.4) as f32;
        let own = own.clone();
        let middle = if own.follows { eye.unwrap_or(at) } else { at };
        let part = |random: &mut Random, size: f64| random.range(-0.5, 0.5) * size;
        let place = middle + vec2(part(&mut random, own.size.x()), part(&mut random, own.size.y()));
        let land = world.find("land").and_then(|land| world.get::<Tilemap>(land));
        let under = land.and_then(|land| land.get(0, land.cell_at(place)));
        if !own.on.is_empty() && under.is_none_or(|tile| tile.to_string() != own.on) {
            continue;
        }
        let changes = json!({
            "at": place,
            "sprite_animation": {"clip": own.clip},
            "brief": {"ticks": own.ticks, "velocity": own.velocity, "fades": own.fades},
        });
        step.spawn(world, &own.prefab, &own.clip, changes);
        if !own.sound.is_empty() {
            step.sound(&own.sound, place).volume = 0.35;
        }
    }
}
