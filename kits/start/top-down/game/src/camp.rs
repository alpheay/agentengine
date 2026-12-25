//! The camp: the fire that must not go out, the fence around it, and those who break it.
use super::nights::Phase;
use super::state::{Command, State};
use super::wild::{Chest, Deadwood, Dog};
use crate::kit::clock::Clock;
use crate::kit::enemy::{self, Enemy};
use crate::kit::health::{self, Blow, Health, Hit, Outcome};
use crate::kit::moves;
use crate::kit::pickup::{self, Usable};
use agentengine_game::math::real;
use agentengine_game::nav::Goal;
use agentengine_game::physics::{Character, Collider};
use agentengine_game::prelude::*;
use agentengine_game::world::{Maker, Parts};
use agentengine_game::{Toward, Turns};

pub static TUNE: Tuning<Tune> = Tuning::new("assets/game.toml", include_str!("../assets/game.toml"));

/// `assets/game.toml`, whose comments tell what each number is.
#[derive(Debug, Reflect)]
pub struct Tune {
    pub reach: f32,
    pub day: Day,
    pub ranger: Ranger,
    pub ember: Ember,
    pub storm: Storm,
    pub fire: Fire,
    pub fence: Posts,
}
#[derive(Debug, Reflect)]
pub struct Day {
    #[reflect(min = 5)]
    pub lasts: f32,
    #[reflect(min = 1)]
    pub dusk: f32,
    #[reflect(min = 1)]
    pub dawn: f32,
    pub begins: f32,
    pub ends: f32,
}
#[derive(Debug, Reflect)]
pub struct Ranger {
    #[reflect(min = 1)]
    pub health: f32,
    pub run: f32,
    pub aims: f32,
    pub harm: f32,
    #[reflect(min = 4)]
    pub draw: f32,
    #[reflect(min = 1)]
    pub arrow: f32,
    pub second: f32,
    pub dodge: f32,
    pub herb: f32,
    pub morning: f32,
    pub wood: u32,
    pub herbs: u32,
    pub most_herbs: u32,
    pub venison: f32,
}
#[derive(Debug, Reflect)]
pub struct Ember {
    pub harm: f32,
    pub blast: f32,
    pub rest: f32,
    #[reflect(min = 1)]
    pub speed: f32,
}
#[derive(Debug, Reflect)]
pub struct Storm {
    pub arrows: u32,
    pub harm: f32,
    pub radius: f32,
    #[reflect(min = 1)]
    pub loads: f32,
}
#[derive(Debug, Reflect)]
pub struct Fire {
    #[reflect(min = 1)]
    pub lasts: f32,
    pub log: f32,
    pub light: f32,
    pub range: f32,
    pub cold: f32,
    pub arrows: f32,
}
#[derive(Debug, Reflect)]
pub struct Posts {
    #[reflect(min = 1)]
    pub health: f32,
}

/// Makes the fence: so many pieces on a ring, without those where the gates are. The first one is in the north.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Palisade {
    pub radius: f32,
    pub pieces: u32,
    pub gates: Vec<u32>,
}
impl Maker for Palisade {
    fn make(&self, parts: &mut Parts) {
        for piece in (0..self.pieces).filter(|piece| !self.gates.contains(piece)) {
            let turn = f64::from(piece) * 360. / f64::from(self.pieces);
            let out = Vec2::from_angle(turn.to_radians()) * f64::from(self.radius);
            let place = json!({"position": [out.y, 0, -out.x], "rotation": [0, -turn, 0]});
            let table = json!({"prefab": "valley/fence", "transform": place, "on_ground": {}});
            parts.add(format!("piece-{piece}"), table, "pieces");
        }
    }
}

/// A piece of the fence. Down is down, until somebody mends it.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Fence {
    pub down: bool,
}

/// Somebody who has something else to do before he fights: `fence` is the next piece of it, `fire` is the fire.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Raids {
    pub what: String,
    /// What one of his blows takes from it.
    pub blow: f32,
    /// The piece that he goes for, once he has chosen it.
    pub at: Option<Entity>,
    /// Ticks since his arm went up.
    pub swings: u32,
    /// He is through, or somebody has hit him.
    pub done: bool,
}
/// Ticks from one swing to the next, and until the blow falls.
const SWINGS: [u32; 2] = [84, 34];

pub fn types(types: &mut Types) {
    types.add_maker::<Palisade>();
    types.add::<Fence>();
    types.add::<Raids>();
}

impl State {
    /// How much wood is in the fire, from 0 to 1.
    pub fn fuel(&self) -> f32 {
        self.world.find("fire").and_then(|fire| self.world.get::<Health>(fire)).map_or(0., Health::share)
    }
    /// How much of the fence stands.
    pub fn whole_fences(&self) -> f32 {
        let all: Vec<bool> = self.world.all::<Fence>().map(|(_, own)| !own.down).collect();
        all.iter().filter(|stands| **stands).count() as f32 / all.len().max(1) as f32
    }

    /// The fire burns down, the cold comes when it is out, and the fence shows what is left of it.
    pub fn camp(&mut self, step: &mut Step<Command>) {
        let tune = &TUNE.get().fire;
        let (night, power, level) = (self.run.night(), self.run.power, self.run.level());
        let is_night = self.is_night();
        let Some(fire) = self.world.find("fire") else { return };
        let before = self.fuel();
        let burns = level.burns * night.burns.filter(|_| is_night).unwrap_or(1.) / (1. + power.logs);
        if let Some(health) = self.world.get_mut::<Health>(fire).filter(|own| !own.is_down()) {
            // It burns slower by day, when nobody looks after it.
            health.lost += health.most / tune.lasts * Tick::DT as f32 * burns * if is_night { 1. } else { 0.4 };
        }
        let fuel = self.fuel();
        if before > 0. && fuel <= 0. {
            self.hud.say("fire", "The fire is out! Bring wood.");
            step.sound("steam", self.at(Some(fire)));
            step.stinger("lost");
        } else if before >= 0.25 && fuel < 0.25 && is_night {
            self.hud.say("fire", "The fire burns low.");
            step.sound("warning", ());
        }
        // Its light breathes, and is as wide as the fire is large.
        let flicker = noise(step.tick.0) * 0.12 + 1.;
        let dark = self.world.first::<Clock>().map_or(1., |(_, clock)| clock.dark);
        let size = if fuel > 0. { 0.35 + 0.65 * fuel } else { 0. };
        // A new log lets it blaze up for a second.
        let since = self.run.ticks - self.run.fed.min(self.run.ticks);
        let flare = if self.run.fed > 0 { (1. - since as f32 / 70.).max(0.) } else { 0. };
        for part in self.world.children(fire).to_vec() {
            if let Some(emitter) = self.world.get_mut::<Emitter>(part) {
                (emitter.on, emitter.scale) = (fuel > 0., 0.55 + size * 0.75 + flare * 0.5);
            }
            if let Some(light) = self.world.get_mut::<Light>(part) {
                light.energy = tune.light * size * flicker as f32 * (0.3 + 0.7 * dark) * (1. + flare * 0.8);
                light.range = tune.range * (0.5 + size * 0.5) * (1. + power.light);
            }
        }
        if let Some(sound) = self.world.get_mut::<SoundSource>(fire) {
            sound.volume = size;
        }
        if let (true, Some(who)) = (fuel <= 0. && is_night && step.tick.0.is_multiple_of(60), self.player()) {
            let blow = Blow { to: Some(who), harm: tune.cold * level.harm, kind: "ice".into(), ..Blow::default() };
            let (at, blow) = (self.at(Some(who)) + Vec3::UP, blow);
            let hit = health::hurt(&mut self.world, Blow { at, ..blow });
            self.run.blows.push(Hit { slow: true, ..hit });
        }
        if let Some(own) = self.world.get_mut::<Usable>(fire) {
            own.text = match self.run.phase {
                // At night the words would be in the way as long as the fire is large enough.
                _ if self.run.wood > 0 && fuel < if is_night { 0.7 } else { 0.9 } => "Put on a log".into(),
                Phase::Day if !self.run.hurries => "Wait for the night".into(),
                _ => String::new(),
            };
            own.on = !own.text.is_empty();
        }
        self.show_fences(step);
    }

    fn show_fences(&mut self, step: &mut Step<Command>) {
        let most = TUNE.get().fence.health * (1. + self.run.power.fence);
        for piece in self.world.having::<&Fence>() {
            let Some(health) = self.world.get_mut::<Health>(piece) else { continue };
            health.most = most;
            let (down, share) = (health.is_down(), health.share());
            let was = self.world.get::<Fence>(piece).is_some_and(|own| own.down);
            if let Some(own) = self.world.get_mut::<Usable>(piece) {
                own.on = share < 0.95 && self.run.wood > 0;
            }
            if was == down {
                continue;
            }
            self.world.insert(piece, Fence { down });
            if down {
                self.world.remove::<Collider>(piece);
                let at = self.at(Some(piece));
                step.sound("crate-break", at);
                step.effect(&mut self.world, "hit-wood", at + Vec3::UP * 0.5);
                step.shake(&mut self.world, 0.4, at);
            } else {
                let size = Vec3::new(3., 1.1, 0.2);
                self.world.insert(piece, Collider::cuboid(size).at(Vec3::UP * 0.55));
            }
            for (index, part) in self.world.children(piece).to_vec().into_iter().enumerate() {
                // The first part is the whole one, the second is broken.
                if (index == 1) == down {
                    self.world.remove::<Hidden>(part);
                } else {
                    self.world.insert(part, Hidden {});
                }
            }
        }
    }

    pub fn mend_all(&mut self) {
        for piece in self.world.having::<&Fence>() {
            if let Some(health) = self.world.get_mut::<Health>(piece) {
                health.revive(1.);
            }
        }
    }

    /// Whatever stands before the ranger: a log for the fire, a piece of the fence, a dead tree, a chest or the dog.
    pub fn use_it(&mut self, step: &mut Step<Command>) {
        let Some(who) = self.player().filter(|_| !self.menus.is_paused() && self.run.cards.is_empty()) else { return };
        if moves::is_busy(&self.world, who) {
            return;
        }
        let Some(it) = pickup::touch(&mut self.world, who) else { return };
        let at = self.at(Some(it));
        if self.world.has::<Deadwood>(it) {
            self.chop(step, it);
        } else if self.world.has::<Chest>(it) {
            self.open_chest(step, it);
        } else if self.world.has::<Dog>(it) {
            self.free_dog(step, it);
        } else if self.run.wood > 0 && (self.world.has::<Fence>(it) || self.fuel() < 0.9) {
            self.run.wood -= 1;
            self.run.fed = self.run.ticks;
            let is_fence = self.world.has::<Fence>(it);
            if let Some(health) = self.world.get_mut::<Health>(it) {
                let share = if is_fence { 1. } else { health.share() + TUNE.get().fire.log / 100. };
                health.revive(share);
                health.safe = 0;
            }
            self.plays(step, if is_fence { "hammer" } else { "throw" });
            step.sound(if is_fence { "hammer" } else { "fireball" }, at);
            step.effect(&mut self.world, if is_fence { "hit-wood" } else { "sparks" }, at + Vec3::UP * 0.5);
            step.shake(&mut self.world, 0.12, at);
        } else if self.run.phase == Phase::Day && self.run.ticks > self.run.fed + 90 {
            // Not whoever still wants to put on logs.
            self.run.hurries = true;
            step.sound("confirm", ());
        }
    }

    /// Those with the axes go to the nearest piece of the fence and cut it down, thieves run to the fire.
    pub fn break_things(&mut self, step: &mut Step<Command>) {
        if step.is_frozen(&self.world) {
            return;
        }
        for who in self.world.having::<(&Raids, &Enemy, &Walker)>() {
            let mut now = self.world.get::<Raids>(who).cloned().unwrap_or_default();
            let health = self.world.get::<Health>(who).cloned().unwrap_or_default();
            if now.done || health.is_down() {
                continue;
            }
            let (at, is_fire) = (self.at(Some(who)), now.what == "fire");
            let world = &self.world;
            let far = |thing: Entity| (world.global(thing).origin - at).length();
            let stands = |thing: &Entity| world.get::<Health>(*thing).is_some_and(|own| !own.is_down());
            let next = || {
                let all = world.all::<Fence>().map(|(piece, _)| piece).filter(stands);
                all.min_by(|one, other| far(*one).total_cmp(&far(*other)))
            };
            let chosen = now.at.or_else(|| if is_fire { world.find("fire") } else { next() });
            let Some(thing) = chosen.filter(stands).filter(|_| !is_fire || health.lost == 0.) else {
                // It is down and the way is free, or he has to defend himself.
                now.done = true;
                self.world.insert(who, now);
                continue;
            };
            now.at = Some(thing);
            let (to, is_near) = (self.at(Some(thing)), far(thing) < 1.9);
            enemy::hold(&mut self.world, who, 2);
            // The middle of a piece is in the fence, so he walks to its outer side, and to his side of the fire.
            let out = if is_fire { at - to } else { to };
            let mut way = Vec3::ZERO;
            if let Some(walker) = self.world.get_mut::<Walker>(who) {
                walker.goal = Some(Goal::Point(to + out.normalized() * 1.2));
                way = if is_near { Vec3::ZERO } else { walker.wanted };
            }
            if let Some(character) = self.world.get_mut::<Character>(who) {
                character.walk = way;
            }
            if let Some(turns) = self.world.get_mut::<Turns>(who) {
                turns.at = if is_near { Toward::Point(to) } else { Toward::Walk };
            }
            if is_near {
                self.swing(step, who, thing, &mut now);
            }
            self.world.insert(who, now);
        }
    }

    fn swing(&mut self, step: &mut Step<Command>, who: Entity, thing: Entity, own: &mut Raids) {
        let (at, is_fire) = (self.at(Some(thing)) + Vec3::UP * 0.6, own.what == "fire");
        if own.swings == 0 {
            moves::play(&mut self.world, step, who, &["heavy", "strike"], 0.12);
            step.sound("brute-strike", at);
        }
        own.swings = (own.swings + 1) % SWINGS[0];
        if own.swings != SWINGS[1] {
            return;
        }
        let kind = if is_fire { "quench" } else { "axe" };
        let blow = Blow { to: Some(thing), by: Some(who), harm: own.blow, kind: kind.into(), at, ..Blow::default() };
        if health::hurt(&mut self.world, blow).outcome != Outcome::Nothing {
            step.sound(if is_fire { "steam" } else { "chop" }, at);
            step.effect(&mut self.world, if is_fire { "sparks" } else { "hit-wood" }, at);
            step.shake(&mut self.world, 0.15, at);
        }
    }
}

/// A soft up and down for the light of a flame, from -1 to 1, from the tick alone.
fn noise(tick: u64) -> f64 {
    let time = tick as f64 * Tick::DT;
    (real::sin(time * 9.1) + real::sin(time * 14.3 + 1.) + real::sin(time * 23.7 + 2.)) / 3.
}
