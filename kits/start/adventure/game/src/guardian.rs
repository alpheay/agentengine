//! The guardian below the old temple. He leaps, he calls, and an arrow in full cheeks gives him the hiccups.
use super::fight::brief;
use super::state::{Command, State};
use crate::kit::dialogue::Speaker;
use crate::kit::enemy_flat::EnemyShot;
use crate::kit::health::{self, Blow, Health, Hit};
use crate::kit::pickup::Usable;
use agentengine_game::prelude::*;

#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Guardian {
    pub does: Does,
    /// Ticks since it began.
    pub ticks: u32,
    pub from: Vec2,
    pub to: Vec2,
    /// How many leaps come before the next call.
    pub leaps: u32,
    /// How often he had the hiccups.
    pub hiccups: u32,
    /// What he may do, in cells around the middle of his hall.
    pub hall: Vec2,
    pub middle: Option<Vec2>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Does {
    #[default]
    Sleeps,
    Rests,
    Crouches,
    Leaps,
    Lands,
    /// He takes a deep breath: now the bow.
    Puffs,
    Calls,
    Hiccups,
    /// It is over, and he listens.
    Listens,
}

/// Falls from the roof. Before that one sees its shadow.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Rock {
    pub ticks: u32,
    pub height: f32,
}
const FALLS: u32 = 52;

impl State {
    pub fn guardian_heat(&self) -> f32 {
        let own = self.world.first::<Guardian>().map(|(_, own)| own.does);
        if own.is_some_and(|does| !matches!(does, Does::Sleeps | Does::Listens)) { 1. } else { 0. }
    }

    /// The voice from below, wherever one is.
    pub fn broom(&mut self, step: &mut Step<Command>) {
        let place = self.stands().map_or(Vec2::ZERO, |(_, at)| at);
        step.shake(&mut self.world, 0.75, ());
        step.rumble(0.8, 0.9);
        let sound = step.sound("combat/brute-strike", ());
        (sound.pitch, sound.volume) = (0.36, 1.);
        let sound = step.sound("world/rumble", ());
        (sound.pitch, sound.volume) = (0.7, 0.9);
        for number in 0..5 {
            let at = place + vec2(f64::from(number) * 2.3 - 4.6, f64::from(number * 7 % 5) - 1.);
            brief(&mut self.world, step, "dust", at);
        }
    }

    /// He begins.
    pub fn wake(&mut self, step: &mut Step<Command>) {
        let Some(it) = self.world.first::<Guardian>().map(|(it, _)| it) else { return };
        self.frog_does(it, Does::Rests);
        self.broom(step);
    }

    /// Whoever has listened to him once does not have to fight again.
    pub fn frog_is(&mut self) {
        let Some(it) = self.world.first::<Guardian>().map(|(it, _)| it) else { return };
        if self.dialogue.story.is(&self.world, "beaten") {
            self.frog_does(it, Does::Listens);
            self.world.remove::<Health>(it);
            let usable = Usable { text: "Talk".into(), at: Vec3::new(0., 0.4, 0.), reach: 2.6, ..Usable::default() };
            self.world.insert(it, usable);
            if let Some(own) = self.world.get_mut::<Speaker>(it) {
                (own.name, own.talk) = (Some("Broom".into()), "temple/after".into());
            }
        }
    }

    fn frog_does(&mut self, it: Entity, does: Does) {
        let clip = match does {
            Does::Sleeps | Does::Rests | Does::Listens => "idle",
            Does::Crouches => "crouch",
            Does::Leaps => "leap",
            Does::Lands => "land",
            Does::Puffs => "puff",
            Does::Calls => "call",
            Does::Hiccups => "hurt",
        };
        if let Some(own) = self.world.get_mut::<Guardian>(it) {
            (own.does, own.ticks) = (does, 0);
        }
        // With the hiccups every blow counts twice.
        if let Some(own) = self.world.get_mut::<Health>(it) {
            own.takes.insert("blade".into(), if does == Does::Hiccups { 2. } else { 1. });
        }
        if let Some(own) = self.frog_body(it).and_then(|body| self.world.get_mut::<SpriteAnimation>(body)) {
            own.restart(clip);
        }
    }
    fn frog_body(&self, it: Entity) -> Option<Entity> {
        self.world.children(it).iter().copied().find(|part| self.world.label(*part).ends_with("body"))
    }

    pub fn guardian(&mut self, step: &mut Step<Command>) -> Vec<Hit> {
        let mut hits = self.rocks(step);
        let Some((it, own)) = self.world.first::<Guardian>().map(|(it, own)| (it, own.clone())) else { return hits };
        let Some((who, hero)) = self.stands() else { return hits };
        if own.does == Does::Sleeps || step.is_frozen(&self.world) {
            return hits;
        }
        let at = self.place(it);
        let share = self.world.get::<Health>(it).map_or(0., Health::share);
        // Below half he hurries, and the roof joins in.
        let angry = share < 0.5;
        let speed = self.effort().guardian * if angry { 1.2 } else { 1. };
        let long = |ticks: f32| (ticks / speed) as u32;
        let ticks = own.ticks + 1;
        let middle = own.middle.unwrap_or(at);
        let mut height = 0.;
        let mut next = None;
        match own.does {
            Does::Sleeps => {}
            Does::Listens => {}
            Does::Rests if ticks > long(62.) => {
                next = Some(if own.leaps == 0 { Does::Puffs } else { Does::Crouches });
            }
            Does::Rests => {}
            Does::Crouches => {
                if ticks == 1 {
                    let off = (hero - middle).clamp(-own.hall, own.hall);
                    let goal = middle + off;
                    if let Some(own) = self.world.get_mut::<Guardian>(it) {
                        (own.from, own.to, own.middle) = (at, goal, Some(middle));
                    }
                    let changes = json!({"at": goal, "brief": {"ticks": long(26.) + long(38.)}});
                    step.spawn(&mut self.world, "mark", "mark", changes);
                }
                if ticks > long(26.) {
                    next = Some(Does::Leaps);
                    let sound = step.sound("combat/whoosh", at);
                    (sound.pitch, sound.volume) = (0.5, 1.);
                }
            }
            Does::Leaps => {
                let part = f64::from(ticks) / f64::from(long(38.));
                height = 4. * part * (1. - part) * 5.;
                if let Some(place) = self.world.get_mut::<Transform2>(it) {
                    place.position = own.from + (own.to - own.from) * part.min(1.);
                }
                if part >= 1. {
                    next = Some(Does::Lands);
                    height = 0.;
                    step.shake(&mut self.world, 0.6, at);
                    step.rumble(0.7, 0.25);
                    step.sound("world/thud", at);
                    step.sound("combat/body-fall", at).pitch = 0.6;
                    for (x, y) in [(-1.8, 0.), (1.8, 0.), (-1.1, -0.7), (1.1, -0.7), (0., 0.9)] {
                        brief(&mut self.world, step, "dust", own.to + Vec2::new(x, y));
                    }
                    self.wave(step, own.to, 9, 4.2, 0.);
                    hits.extend(self.stomp(who, it, own.to, 1.75, 24.));
                }
            }
            Does::Lands if ticks > long(20.) => {
                let more = own.leaps.saturating_sub(1);
                if let Some(own) = self.world.get_mut::<Guardian>(it) {
                    own.leaps = more;
                }
                next = Some(if angry && more == 1 { Does::Crouches } else { Does::Rests });
            }
            Does::Lands => {}
            Does::Puffs => {
                if ticks == 1 {
                    let sound = step.sound("shots/bow-draw", at);
                    sound.pitch = 0.5;
                    step.sound("ambience/gust", at).volume = 0.9;
                }
                if ticks > long(66.) {
                    next = Some(Does::Calls);
                    self.broom(step);
                }
            }
            Does::Calls => {
                let every = long(20.);
                if ticks % every == 1 && ticks / every < 3 {
                    self.wave(step, at, 12, 5.2, f64::from(ticks / every) * 0.26);
                    step.sound("shots/spell", at).pitch = 0.6;
                }
                if ticks == long(30.) && angry {
                    self.roof(step, hero, middle, own.hall);
                }
                if ticks > long(80.) {
                    next = Some(Does::Rests);
                    if let Some(own) = self.world.get_mut::<Guardian>(it) {
                        own.leaps = if angry { 3 } else { 2 };
                    }
                }
            }
            Does::Hiccups => {
                if ticks % 40 == 1 {
                    let sound = step.sound("ambience/bird", at);
                    sound.pitch = 0.5;
                    step.sound("ui/blip", at).pitch = 1.6;
                    self.dialogue.shout(it, "Hic!");
                }
                height = 0.35 * (1. - (f64::from(ticks % 40) / 12. - 0.5).abs() * 2.).max(0.);
                if ticks > 190 {
                    next = Some(Does::Rests);
                }
            }
        }
        if let Some(own) = self.world.get_mut::<Guardian>(it) {
            own.ticks = ticks;
        }
        if let Some(own) = self.frog_body(it).and_then(|body| self.world.get_mut::<Transform2>(body)) {
            own.position.y = height as f32;
        }
        if let Some(next) = next {
            self.frog_does(it, next);
        }
        hits
    }

    /// Bubbles to all sides.
    fn wave(&mut self, step: &mut Step<Command>, at: Vec2, count: u32, speed: f64, turn: f64) {
        let harm = 14. * self.effort().harm;
        let by = self.world.first::<Guardian>().map(|(it, _)| it);
        for number in 0..count {
            let way = Vec2::RIGHT.rotated(std::f64::consts::TAU * f64::from(number) / f64::from(count) + turn);
            let shot = EnemyShot { velocity: way * speed, harm, by, left: 2.6, radius: 0.28, ..EnemyShot::default() };
            if let Some(it) = step.spawn(&mut self.world, "bubble", "bubble", json!({"at": at + way * 1.3})) {
                self.world.insert(it, shot);
            }
        }
    }

    /// Who stands there is hurt, except in a roll.
    fn stomp(&mut self, who: Entity, by: Entity, at: Vec2, wide: f64, harm: f32) -> Option<Hit> {
        let off = self.place(who) - at;
        let harm = harm * self.effort().harm;
        let push = off.normalized() * 11.;
        let blow = Blow {
            to: Some(who),
            by: Some(by),
            harm,
            at: Vec3::new(at.x + off.x, at.y + off.y, 0.),
            push: Vec3::new(push.x, push.y, 0.),
            ..Blow::default()
        };
        (Vec2::new(off.x, off.y * 1.3).length() < wide).then(|| health::hurt(&mut self.world, blow))
    }

    /// Five stones, the first where the hero is.
    fn roof(&mut self, step: &mut Step<Command>, hero: Vec2, middle: Vec2, hall: Vec2) {
        let mut random = Random::new(step.tick.0);
        for number in 0..5 {
            let to = if number == 0 {
                hero
            } else {
                let x = random.range(-1., 1.) * (hall.x() + 1.5);
                middle + vec2(x, random.range(-1., 1.) * (hall.y() + 1.))
            };
            step.spawn(&mut self.world, "rock", "rock", json!({"at": to, "rock": {"ticks": number * 9}}));
        }
    }

    fn rocks(&mut self, step: &mut Step<Command>) -> Vec<Hit> {
        let mut hits = Vec::new();
        for it in self.world.having::<&Rock>() {
            let Some(mut own) = self.world.get::<Rock>(it).cloned() else { continue };
            own.ticks += 1;
            let left = 1. - (f64::from(own.ticks) - 9. * 4.).max(0.) / f64::from(FALLS);
            let at = self.place(it);
            if own.ticks > FALLS + 36 {
                brief(&mut self.world, step, "shards", at + Vec2::new(0., 0.3));
                step.sound("world/thud-stone", at);
                step.shake(&mut self.world, 0.2, at);
                if let Some(who) = self.player() {
                    hits.extend(self.stomp(who, it, at, 0.85, 16.));
                }
                self.world.despawn(it);
                continue;
            }
            for part in self.world.children(it).to_vec() {
                let is_stone = self.world.label(part).ends_with("stone");
                if let Some(place) = self.world.get_mut::<Transform2>(part).filter(|_| is_stone) {
                    place.position.y = (9. * left * left) as f32;
                }
            }
            self.world.insert(it, own);
        }
        hits
    }

    /// An arrow while he takes breath, and the last blow.
    pub fn frog_feels(&mut self, step: &mut Step<Command>, hits: &[Hit]) {
        let Some((it, does)) = self.world.first::<Guardian>().map(|(it, own)| (it, own.does)) else { return };
        for hit in hits.iter().filter(|hit| hit.blow.to == Some(it) && hit.is_hurt()) {
            if hit.is_death() {
                self.frog_does(it, Does::Listens);
                self.world.remove::<Health>(it);
                for shot in self.world.having::<&EnemyShot>() {
                    self.world.despawn(shot);
                }
                self.dialogue.begin("temple/beaten");
                return;
            }
            if hit.blow.kind == "arrow" && does == Does::Puffs {
                self.frog_does(it, Does::Hiccups);
                step.sound("shots/spell-hit", self.place(it));
                step.shake(&mut self.world, 0.5, ());
                if let Some(own) = self.world.get_mut::<Guardian>(it) {
                    (own.hiccups, own.leaps) = (own.hiccups + 1, 2);
                }
                self.dialogue.story.tell("hiccups", true);
            }
        }
    }
}
