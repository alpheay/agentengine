//! What can be moved in a dungeon: levers, crystals, plates, gates, chests, and stones to push.
use super::fight::{Hero, brief};
use super::state::{Command, State};
use crate::kit::flat_top_down::{Doing, FlatTopDown};
use crate::kit::inventory::{self, Bag};
use crate::kit::pickup::{self, Usable};
use agentengine_game::physics::{Filter2, Shape2 as Solid};
use agentengine_game::prelude::*;
use agentengine_game::sprite::Tilemap;
use std::collections::BTreeMap;

/// Something that is on or off. Gates ask for it by the name of the entity: `gate = { when = "lever-1/trigger/on" }`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Trigger {
    pub kind: Kind,
    pub on: bool,
    /// It cannot be put back.
    pub stays: bool,
    /// Its pictures when it is off and on.
    pub looks: Vec<String>,
    /// What the hero is told when it goes on, for a gate may be far away.
    pub says: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Kind {
    /// The hero uses it with the key.
    #[default]
    Lever,
    /// The sword or an arrow sets it ringing.
    Crystal,
    /// The hero or a stone stands on it.
    Plate,
}

/// It is open when that is so, written as behind an `if` in a talk, or to whoever has the thing for its `lock`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Gate {
    pub when: String,
    /// A thing of `assets/items` that opens it. It stays in the lock.
    pub lock: String,
    pub open: bool,
    /// Once it was open it does not shut again.
    pub stays: bool,
    /// The clips of its picture: how it opens, and how it shuts.
    pub looks: [String; 2],
    pub sound: String,
    /// How it is shown now.
    #[reflect(live)]
    pub shown: bool,
}
impl Default for Gate {
    fn default() -> Self {
        let looks = ["door-opens".to_owned(), "door-closes".to_owned()];
        let (when, lock, sound) = (String::new(), String::new(), "world/gate-open".into());
        Self { when, lock, open: false, stays: true, looks, sound, shown: false }
    }
}

/// A chest with one kind of thing: `chest = { holds = "bow" }`. With `when` it is only there as soon as that is so.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Chest {
    pub holds: BTreeMap<String, u32>,
    pub when: String,
    pub open: bool,
    /// The clip with which it opens.
    pub looks: String,
    #[reflect(live)]
    pub shown: bool,
}
impl Default for Chest {
    fn default() -> Self {
        let (holds, when, looks) = (BTreeMap::new(), String::new(), "chest-full".into());
        Self { holds, when, open: false, looks, shown: false }
    }
}

/// Lava becomes floor, cell by cell, when that is so: `bridge = { size = [2, 3], when = "crystal/trigger/on" }`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Bridge {
    pub size: Vec2,
    pub when: String,
    /// Ticks since then.
    #[reflect(live)]
    pub ticks: u32,
}

/// It goes one cell on when the hero pushes it, and back to its place when he leaves the room too early.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Stone {
    pub home: Option<Vec2>,
    pub to: Option<Vec2>,
    pub pushed: u32,
    pub room: String,
}

impl State {
    /// Everything that moves or opens.
    pub fn work(&mut self, step: &mut Step<Command>) {
        for it in self.world.having::<&Trigger>() {
            let kind = self.world.get::<Trigger>(it).map(|own| own.kind);
            let pulled = kind == Some(Kind::Lever) && pickup::answer(&mut self.world, it).is_some();
            if pulled || kind == Some(Kind::Plate) && self.is_pressed(it) {
                self.ring(step, it);
            }
            self.look(it);
        }
        self.stones(step);
        for it in self.world.having::<&Gate>() {
            self.gate(step, it);
        }
        for it in self.world.having::<&Chest>() {
            self.chest(step, it);
        }
        self.bridges(step);
    }

    /// A switch goes on, or off again.
    pub fn ring(&mut self, step: &mut Step<Command>, it: Entity) {
        let at = self.place(it);
        let Some(own) = self.world.get_mut::<Trigger>(it) else { return };
        if own.on && own.stays {
            return;
        }
        own.on = !own.on;
        let (kind, on, says) = (own.kind, own.on, own.says.clone());
        if on && !says.is_empty() {
            self.murmur(&says);
        }
        let sound = ["world/lever", "world/gem", "world/switch"][kind as usize];
        step.sound(sound, at).pitch = if on { 1. } else { 0.8 };
        if kind == Kind::Crystal {
            brief(&mut self.world, step, "spark", at + Vec2::new(0., 0.5));
        }
        step.shake(&mut self.world, 0.12, at);
    }
    fn look(&mut self, it: Entity) {
        let Some(own) = self.world.get::<Trigger>(it) else { return };
        let Some(frame) = own.looks.get(usize::from(own.on)).cloned() else { return };
        let is_done = own.on && own.stays;
        if let Some(sprite) = self.world.get_mut::<Sprite>(it).filter(|sprite| sprite.frame != frame.as_str().into()) {
            sprite.frame = frame.as_str().into();
            if is_done {
                self.world.remove::<Usable>(it);
            }
        }
    }
    /// Whether a plate has to change.
    fn is_pressed(&self, it: Entity) -> bool {
        let at = self.place(it);
        let near = |place: Vec2| (place.x - at.x).abs() < 0.5 && (place.y - at.y).abs() < 0.5;
        let stone = self
            .world
            .all::<Stone>()
            .any(|(stone, own)| own.to.is_none() && near(self.place(stone) + Vec2::new(0., 0.4)));
        let hero = self.stands().is_some_and(|(_, place)| near(place + Vec2::new(0., 0.15)));
        let on = self.world.get::<Trigger>(it).is_some_and(|own| own.on);
        on != (stone || hero)
    }

    fn gate(&mut self, step: &mut Step<Command>, it: Entity) {
        let Some(mut own) = self.world.get::<Gate>(it).cloned() else { return };
        let at = self.place(it);
        let used = pickup::answer(&mut self.world, it);
        if let Some(who) = used.filter(|_| !own.open) {
            let items = inventory::items(&self.world);
            let fits = self.world.get_mut::<Bag>(who).is_some_and(|bag| bag.take(&own.lock, 1).is_ok());
            if fits {
                own.open = true;
                step.sound("world/door-unlock", at);
            } else {
                step.sound("world/door-locked", at).volume = 0.7;
                self.murmur(&format!("Locked. It wants the {}.", inventory::name(&items, &own.lock)));
            }
        }
        if !own.when.is_empty() && step.tick.0.is_multiple_of(4) && !(own.open && own.stays) {
            let is_so = self.dialogue.story.is(&self.world, &own.when);
            // It never shuts on somebody.
            let free = self.stands().is_none_or(|(_, place)| (place - at).length() > 1.7);
            if is_so || free {
                own.open = is_so;
            }
        }
        if own.open != own.shown {
            own.shown = own.open;
            let clip = &own.looks[usize::from(!own.open)];
            if let Some(animation) = self.world.get_mut::<SpriteAnimation>(it) {
                animation.restart(clip);
            }
            if let Some(body) = self.world.get_mut::<Collider2>(it) {
                body.sensor = own.open;
            }
            if let Some(usable) = self.world.get_mut::<Usable>(it) {
                usable.on = !own.open;
            }
            // Those that were open already when he came say nothing.
            if self.trip.cover.time > 0.1 || !self.trip.cover.is_running() {
                step.sound(&own.sound, at).volume = 0.9;
                step.shake(&mut self.world, 0.25, at);
                if own.open && own.lock.is_empty() {
                    step.sound("ui/secret", ()).volume = 0.6;
                }
            }
        }
        self.world.insert(it, own);
    }

    fn chest(&mut self, step: &mut Step<Command>, it: Entity) {
        let Some(mut own) = self.world.get::<Chest>(it).cloned() else { return };
        if !own.when.is_empty() {
            let there = own.open || self.dialogue.story.is(&self.world, &own.when);
            self.appears(step, it, there);
            if there && self.world.get::<Collider2>(it).is_none_or(|body| !body.sensor) {
                own.when.clear();
            }
        }
        let used = pickup::answer(&mut self.world, it).filter(|_| !own.open);
        if let Some(who) = used {
            own.open = true;
            self.world.remove::<Usable>(it);
            step.sound("world/chest-open", self.place(it));
            for (item, count) in &own.holds {
                inventory::give(&mut self.world, step, who, item, *count);
                self.got(step, item, *count);
            }
        }
        if own.open != own.shown {
            own.shown = own.open;
            if let Some(animation) = self.world.get_mut::<SpriteAnimation>(it) {
                animation.restart(&own.looks);
            }
        }
        self.world.insert(it, own);
    }

    /// A chest that was not there comes out of the dust.
    fn appears(&mut self, step: &mut Step<Command>, it: Entity, there: bool) {
        let at = self.place(it);
        let was = self.world.get::<Sprite>(it).is_some_and(|own| own.visible);
        if let Some(own) = self.world.get_mut::<Sprite>(it) {
            own.visible = there;
        }
        // Nobody gets stuck in it who stands where it comes up.
        let free = self.stands().is_none_or(|(_, hero)| (hero - at).length() > 0.95);
        if let Some(own) = self.world.get_mut::<Collider2>(it) {
            own.sensor = !there || own.sensor && !free;
        }
        if let Some(own) = self.world.get_mut::<Usable>(it) {
            own.on = there;
        }
        if there && !was {
            step.sound("ui/secret", ()).volume = 0.7;
            for x in [-0.5, 0., 0.5] {
                brief(&mut self.world, step, "dust", at + Vec2::new(x, 0.2));
            }
        }
    }

    fn bridges(&mut self, step: &mut Step<Command>) {
        let Some(land) = self.world.find("land") else { return };
        for it in self.world.having::<&Bridge>() {
            let Some(own) = self.world.get::<Bridge>(it).cloned() else { continue };
            if !self.dialogue.story.is(&self.world, &own.when) {
                continue;
            }
            let corner = self.place(it) - own.size * 0.5;
            let number = own.ticks / 7;
            let (wide, high) = (own.size.x.round() as u32, own.size.y.round() as u32);
            if number >= wide * high {
                continue;
            }
            let at = corner + Vec2::new((number % wide) as f32 + 0.5, (number / wide) as f32 + 0.5);
            if own.ticks.is_multiple_of(7) {
                if let Some(map) = self.world.get_mut::<Tilemap>(land) {
                    let cell = map.cell_at(at);
                    map.set(0, cell, "floor");
                    map.clear(1, cell);
                }
                brief(&mut self.world, step, "dust", at);
                step.sound("world/thud-stone", at).volume = 0.6;
            }
            if let Some(own) = self.world.get_mut::<Bridge>(it) {
                own.ticks += 1;
            }
        }
    }

    fn stones(&mut self, step: &mut Step<Command>) {
        let room = self.trip.room.clone();
        let Some((who, at)) = self.stands() else { return };
        let Some((doing, looks)) = self.world.get::<FlatTopDown>(who).map(|own| (own.doing, own.looks)) else { return };
        let way = match looks.x.abs() > looks.y.abs() {
            true => Vec2::new(looks.x.signum(), 0.),
            false => Vec2::new(0., looks.y.signum()),
        };
        let straight = looks.dot(way) > 0.9 && doing == Doing::Push;
        for it in self.world.having::<&Stone>() {
            let Some(mut own) = self.world.get::<Stone>(it).cloned() else { continue };
            let place = self.place(it);
            let home = *own.home.get_or_insert(place);
            if own.room.is_empty() {
                own.room = self.room_at(home).map(|(it, _)| self.world.label(it)).unwrap_or_default();
            }
            let mut to = place;
            if own.room != room && !room.is_empty() {
                let all = self.world.all::<Trigger>().filter(|(_, own)| own.kind == Kind::Plate).all(|(_, own)| own.on);
                if !all {
                    (to, own.to) = (home, None);
                }
            } else if let Some(goal) = own.to {
                let off = goal - place;
                let far = 3.2 * step.seconds;
                if off.length() <= far {
                    (to, own.to) = (goal, None);
                    step.sound("world/thud-stone", goal).volume = 0.6;
                } else {
                    to = place + off.normalized() * far;
                }
            } else {
                let off = place - at - Vec2::new(0., -0.35);
                let ahead = off.dot(way);
                let beside = (off - way * ahead).length();
                own.pushed = if straight && ahead > 0. && ahead < 1.15 && beside < 0.45 { own.pushed + 1 } else { 0 };
                if own.pushed > 12 {
                    own.pushed = 0;
                    if self.is_free(place + way, it) {
                        own.to = Some(place + way);
                        step.sound("world/stone-push", place).volume = 0.8;
                        brief(&mut self.world, step, "dust", place);
                    }
                }
            }
            if let Some(own) = self.world.get_mut::<Transform2>(it).filter(|own| own.position != to) {
                own.position = to;
            }
            self.world.insert(it, own);
        }
    }

    /// A stone finds floor there, and nothing else.
    fn is_free(&self, at: Vec2, stone: Entity) -> bool {
        let Some(land) = self.world.find("land").and_then(|land| self.world.get::<Tilemap>(land)) else { return false };
        let middle = at + Vec2::new(0., 0.4);
        let floor = land.get(0, land.cell_at(middle)).is_some_and(|name| name.to_string() == "floor");
        let shape = Solid::Ball { radius: 0.3 };
        let place = Transform2 { position: middle, ..Transform2::default() };
        let found = self.physics.overlap(&shape, &place, &Filter2::all());
        floor && !found.iter().any(|it| *it != stone && !self.world.has::<Trigger>(*it) && !self.world.has::<Hero>(*it))
    }
}
