//! The maps, the ways between them, the rooms of the temple, and the light of the day.
use super::fight::{Hero, brief};
use super::guardian::Guardian;
use super::state::{Command, State};
use super::works::{Chest, Gate, Trigger};
use crate::kit::inventory::{self, Bag};
use crate::kit::pickup::{Pickup, Usable};
use crate::kit::quest::{self, Mark, Quest, Sign};
use crate::kit::transition::{Cover, Transition};
use crate::kit::{enemy_flat, health::Health};
use agentengine_game::physics::Shape2;
use agentengine_game::prelude::*;
use agentengine_game::sprite::{Ambient2, Light2, Tilemap};
use std::collections::BTreeSet;

pub static DAY: Tuning<Day> = Tuning::new("assets/day.toml", include_str!("../assets/day.toml"));

/// The light of a day outside, from `assets/day.toml`.
#[derive(Clone, Debug, Reflect)]
pub struct Day {
    /// When the game begins.
    pub starts: f32,
    /// So many hours go by in a minute.
    pub speed: f32,
    /// It does not get later than this by itself: the evening waits for the feast.
    pub until: f32,
    /// Behind the title.
    pub title: f32,
    /// In their order. Between two of them the light goes over.
    pub hours: Vec<Hour>,
}
#[derive(Clone, Debug, Reflect)]
pub struct Hour {
    pub hour: f32,
    pub color: Color,
    pub energy: f32,
    /// How bright windows and lanterns are, from 0 to 1.
    pub lamps: f32,
}

/// Where the hero is and was, and what stays as he has left it.
#[derive(Clone, Debug, Default, Reflect)]
#[reflect(default)]
pub struct Trip {
    /// The scene that is seen.
    pub map: String,
    /// Where he goes as soon as nobody sees the picture.
    pub goes: Option<String>,
    /// All that was taken, opened or beaten, such as `temple/bow-chest`.
    pub done: BTreeSet<String>,
    /// What there was in this map, by name.
    pub had: Vec<String>,
    /// Maps that he has seen.
    pub seen: BTreeSet<String>,
    /// So many seconds the name of a new place is still shown.
    pub names: f32,
    /// The room of the temple.
    pub room: String,
    pub cover: Transition,
    /// The hour of the day, and to which one it goes now.
    pub hour: f32,
    pub sleeps: Option<f32>,
    /// How much less all blows take on this map, for the hero fell here: 0 is nothing.
    pub eased: f32,
    /// Of the game, for whoever has no `step`.
    pub ticks: u64,
    /// Keys that the player has used. A [`Tip`] about them is not shown any more.
    pub knows: BTreeSet<String>,
}

/// Seconds that the name of a place is seen.
pub const NAMES: f32 = 3.4;

/// One in each scene: `place = { name = "Lilybank", music = "explore", sky = true }`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Place {
    /// It is shown when the hero comes here for the first time.
    pub name: String,
    pub text: String,
    pub music: String,
    /// How much of the music is heard when nothing happens, from 0 to 1.
    pub heat: f32,
    /// It is outside, and `assets/day.toml` says how bright it is.
    pub sky: bool,
    /// Foes that were beaten stay so.
    pub once: bool,
}

/// Whoever walks into it comes out elsewhere: `door = { to = "inn/door" }`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Door {
    /// Scene and entity. The hero comes out of that door, or stands beside that thing.
    pub to: String,
    /// In which direction one goes in.
    pub way: Vec2,
    pub size: Vec2,
    pub sound: String,
    /// Whom one finds behind it. Marks of tasks are here as long as they are not.
    pub leads: Vec<String>,
}
impl Default for Door {
    fn default() -> Self {
        Self {
            to: String::new(),
            way: Vec2::new(0., 1.),
            size: Vec2::new(1.4, 0.8),
            sound: "world/door-open".into(),
            leads: Vec::new(),
        }
    }
}

/// A part of a map that the camera does not leave while the hero is in it. Its entity is in the middle.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Chamber {
    pub size: Vec2,
}
impl Default for Chamber {
    fn default() -> Self {
        Self { size: Vec2::new(20., 12.) }
    }
}

/// This `light2` belongs to the evening: `lamp = { energy = 1.1 }`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
pub struct Lamp {
    pub energy: f32,
}

/// It is only there if this is so when the hero comes, written as behind an `if` in a talk: `only = { when = "party" }`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
pub struct Only {
    pub when: String,
}

/// Physics without a down.
pub fn still() -> Physics2 {
    let mut physics = Physics2::new();
    physics.gravity = Vec2::ZERO;
    physics
}

/// It stands elsewhere, and stays there, if this is so when the hero comes: `moved = { when = "party", at = [3, 4] }`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
pub struct Moved {
    pub when: String,
    pub at: Vec2,
}

/// A talk begins as soon as the hero is there: `begins = { talk = "temple/hall", size = [4, 1] }`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Begins {
    pub talk: String,
    pub size: Vec2,
    pub when: String,
}

/// A key that is shown while the hero is near, until he has used it: `tip = { key = "dash", text = "Roll" }`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Tip {
    /// An action, or `right+up` for walking.
    pub key: String,
    pub text: String,
    pub size: Vec2,
    pub when: String,
}
impl Default for Tip {
    fn default() -> Self {
        Self { key: String::new(), text: String::new(), size: Vec2::new(6., 5.), when: String::new() }
    }
}

impl State {
    /// Go there through the dark.
    pub fn go(&mut self, to: &str) {
        if self.trip.goes.is_none() {
            self.trip.goes = Some(to.into());
            self.trip.cover = Transition { cover: Cover::Circle, accent: Color::TRANSPARENT, ..Transition::default() };
            self.trip.cover.start();
        }
    }

    /// Doors, the change of the picture, and the room that the camera shows.
    pub fn travel(&mut self, step: &mut Step<Command>) {
        self.trip.ticks = step.tick.0;
        if self.trip.cover.step(step.seconds) {
            if let Some(hour) = self.trip.sleeps.take() {
                self.trip.hour = hour;
            }
            if let Some(to) = self.trip.goes.take() {
                self.arrive(step, &to);
                self.menus.saves.checkpoint(step);
            }
        }
        let Some((who, at)) = self.stands() else { return };
        let looks = self.world.get::<Character2>(who).map_or(Vec2::ZERO, |body| body.walk);
        let is_in = |it: Entity, size: Vec2| {
            let off = self.place(it) - at;
            off.x.abs() <= size.x * 0.5 && off.y.abs() <= size.y * 0.5
        };
        let is_so = |when: &str| when.is_empty() || self.dialogue.story.is(&self.world, when);
        let into = self.world.all::<Door>().find(|(it, door)| is_in(*it, door.size) && looks.dot(door.way) > 0.5);
        let into = into.map(|(_, door)| (door.to.clone(), door.sound.clone()));
        let begins = self.world.all::<Begins>().find(|(it, own)| is_in(*it, own.size) && is_so(&own.when));
        let begins = begins.map(|(_, own)| own.talk.clone());
        let is_new = |own: &Tip| !self.trip.knows.contains(&own.key) && is_so(&own.when);
        let tips = self.world.all::<Tip>().filter(|(it, own)| is_in(*it, own.size) && is_new(own));
        let tips: Vec<Tip> = tips.map(|(_, own)| own.clone()).collect();
        let room = self.room_at(at);
        if let Some((to, sound)) = into.filter(|_| self.trip.goes.is_none() && !self.waits()) {
            if !sound.is_empty() {
                step.sound(&sound, at).volume = 0.6;
            }
            self.go(&to);
        }
        if let Some((it, size)) = room {
            let limits = Rect2::new(self.place(it) - size * 0.5, size);
            let name = self.world.label(it);
            let near = |(foe, own): &(Entity, &Health)| {
                self.world.has::<enemy_flat::EnemyFlat>(*foe) && !own.is_down() && {
                    limits.has_point(self.place(*foe))
                }
            };
            let foes = self.world.all::<Health>().filter(near).count();
            let is_here = !self.trip.room.is_empty();
            // Whoever falls begins again at the door of the room.
            if is_here && self.trip.room != name && !self.waits() {
                self.menus.saves.checkpoint(step);
            }
            self.trip.room = name;
            // A little more below, for the belt with the quick things lies there.
            let below = Vec2::new(0., 1.2);
            let view = Rect2::new(limits.position - below, size + below);
            // From room to room the picture slides, and through a door it is there at once.
            self.world.each::<&mut Camera2>(|_, camera| {
                let from = camera.limits.filter(|_| is_here).unwrap_or(view);
                let slides = |from: Vec2, to: Vec2| from.move_toward(to, 0.9);
                camera.limits = Some(Rect2::new(slides(from.position, view.position), slides(from.size, view.size)));
            });
            self.dialogue.story.tell("foes", foes as u32);
        }
        self.dialogue.story.tell("room", self.trip.room.as_str());
        self.dialogue.story.tell("map", self.trip.map.as_str());
        // The picture makes room for the box of a talk, and has the guardian in it as a whole.
        let talk = Vec2::new(0., if self.dialogue.holds() { -1.4 } else { 0. });
        let frog = self.world.first::<Guardian>().map(|(it, _)| self.place(it) + Vec2::new(0., 2.2) - at);
        let frog = frog.filter(|off| off.length() < 11.).unwrap_or(Vec2::ZERO) * 0.5;
        self.world.each::<&mut Camera2>(|_, camera| camera.offset = talk + frog);
        if self.waits() {
            return;
        }
        // After what a task has to say, for both are in the same place.
        if self.quests.notices.is_empty() {
            self.trip.names = (self.trip.names - step.seconds as f32).max(0.);
        }
        if let Some(talk) = begins {
            self.dialogue.begin(&talk);
        }
        // One thing after the other: what the task says, the name of the place, then the key.
        if self.trip.names <= 0. && self.quests.notices.is_empty() {
            tips.iter().for_each(|own| self.show_key(&own.key, &own.text));
        }
    }

    /// A key above the head of the hero, for the edge below belongs to the belt.
    pub fn show_key(&mut self, key: &str, text: &str) {
        if let Some((_, at)) = self.stands() {
            self.hud.sign(at + Vec2::new(0., 1.75), key, text);
        }
    }

    /// The room around this place, and its size.
    pub fn room_at(&self, at: Vec2) -> Option<(Entity, Vec2)> {
        let all = self.world.all::<Chamber>().map(|(it, own)| (it, own.size));
        all.into_iter().find(|(it, size)| {
            let off = self.place(*it) - at;
            off.x.abs() <= size.x * 0.5 && off.y.abs() <= size.y * 0.5
        })
    }

    /// The hero comes into another map, with all that he has.
    pub fn arrive(&mut self, step: &mut Step<Command>, to: &str) {
        let (map, at) = to.split_once('/').unwrap_or((to, "start"));
        let mut new = step.start(0, None).world();
        // He is there first, for a scene may ask for him.
        let who = step.spawn(&mut new, "pip", "player", json!({"at": [0, 0]}));
        if !step.load_scene(&mut new, map) {
            return;
        }
        let door = new.find(at).or_else(|| new.first::<Door>().map(|(it, _)| it).filter(|_| !to.contains('/')));
        let Some(door) = door else {
            let near = new.entities().filter_map(|it| new.name(it)).collect::<Vec<_>>().join(", ");
            let told = format!("{map}.toml has no `{at}`, to which `{to}` goes");
            return step.fault(Fault::new(told).fix(format!("one of {near}")));
        };
        self.leave();
        let old = std::mem::replace(&mut self.world, new);
        let way = self.world.get::<Door>(door).map_or(Vec2::new(0., -1.), |door| -door.way);
        let at = self.place(door) + way * 0.75;
        let known = old
            .find("player")
            .map(|who| (old.get::<Health>(who).cloned(), old.get::<Bag>(who).cloned(), old.get::<Hero>(who).cloned()));
        if let Some(who) = who {
            if let Some(place) = self.world.get_mut::<Transform2>(who) {
                place.position = at;
            }
            if known.is_none() && map != "village" {
                // `--scene temple`: whoever builds it does not fetch the arms first.
                for (item, count) in [("sword", 1), ("bow", 1), ("arrows", 30)] {
                    inventory::give(&mut self.world, step, who, item, count);
                }
            }
            if let Some((Some(was), Some(bag), Some(hero))) = known {
                let own = self.world.get_mut::<Health>(who).expect("the prefab has it");
                (own.most, own.lost) = (was.most, was.lost);
                // The numbers of what is worn count again from the beginning.
                self.world.insert(who, Bag { now: Default::default(), wishes: Vec::new(), ..bag });
                self.world.insert(who, Hero { reach: hero.reach, ..Hero::default() });
            }
            if let Some(own) = self.world.get_mut::<crate::kit::flat_top_down::FlatTopDown>(who) {
                own.wish.look = way;
            }
            self.world.each::<&mut Camera2>(|_, camera| camera.follow = Some(who));
        }
        (self.trip.map, self.trip.room, self.trip.eased) = (map.into(), String::new(), 0.);
        self.physics = still();
        self.fence();
        self.settle();
        self.arm();
        self.frog_is();
        if self.trip.hour == 0. {
            self.trip.hour = DAY.get().starts;
        }
        let place = self.world.first::<Place>().map(|(_, own)| own.clone()).unwrap_or_default();
        self.trip.names = 0.;
        // So a saved game is called.
        self.menus.saves.level = place.name.clone();
        if self.trip.seen.insert(map.into()) && !place.name.is_empty() {
            self.trip.names = NAMES;
        }
    }

    /// Nobody walks out of the picture.
    fn fence(&mut self) {
        let land = self.world.find("land").and_then(|land| self.world.get::<Tilemap>(land));
        let Some([x0, y0, x1, y1]) = land.and_then(Tilemap::bounds) else { return };
        let size = Vec2::new((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
        let middle = Vec2::new(x0 as f32, y0 as f32) + size * 0.5;
        for way in [Vec2::UP, Vec2::DOWN, Vec2::LEFT, Vec2::RIGHT] {
            let position = middle + Vec2::new(way.x * (size.x * 0.5 + 1.), way.y * (size.y * 0.5 + 1.));
            let along = Vec2::new(way.y.abs(), way.x.abs());
            let shape = Shape2::Box { size: Vec2::new(2. + along.x * size.x, 2. + along.y * size.y) };
            let place = Transform2 { position, ..Transform2::default() };
            let it = self.world.spawn("edge");
            self.world.insert(it, place);
            self.world.insert(it, Collider2 { shape, ..Collider2::default() });
        }
    }

    /// Remember what was done here.
    pub fn leave(&mut self) {
        for name in std::mem::take(&mut self.trip.had) {
            let is_done = self.world.find(&name).is_none_or(|it| {
                self.world.get::<Trigger>(it).is_some_and(|own| own.on && own.stays)
                    || self.world.get::<Gate>(it).is_some_and(|own| own.open)
                    || self.world.get::<Chest>(it).is_some_and(|own| own.open)
                    || self.world.get::<Health>(it).is_some_and(Health::is_down)
            });
            if is_done {
                self.trip.done.insert(format!("{}/{name}", self.trip.map));
            }
        }
    }

    /// Make a map that was just loaded as the hero has left it.
    fn settle(&mut self) {
        let world = &mut self.world;
        let story = &self.dialogue.story;
        let missing = world.all::<Only>().filter(|(_, own)| !story.is(world, &own.when)).map(|(it, _)| it);
        for it in missing.collect::<Vec<_>>() {
            world.despawn(it);
        }
        let moved = world.all::<Moved>().filter(|(_, own)| story.is(world, &own.when)).map(|(it, own)| (it, own.at));
        for (it, at) in moved.collect::<Vec<_>>() {
            if let Some(place) = world.get_mut::<Transform2>(it) {
                place.position = at;
            }
            world.remove::<super::folk::Stroll>(it);
        }
        let once = world.first::<Place>().is_some_and(|(_, own)| own.once);
        let stays = |it: &Entity| {
            world.has::<Pickup>(*it)
                || world.has::<Trigger>(*it)
                || world.has::<Gate>(*it)
                || world.has::<Chest>(*it)
                || once && world.has::<enemy_flat::EnemyFlat>(*it)
        };
        let all: Vec<Entity> = world.entities().filter(stays).collect();
        for it in all {
            let name = world.label(it);
            if self.trip.done.contains(&format!("{}/{name}", self.trip.map)) {
                if let Some(own) = world.get_mut::<Trigger>(it) {
                    own.on = true;
                } else if let Some(own) = world.get_mut::<Gate>(it) {
                    own.open = true;
                } else if let Some(own) = world.get_mut::<Chest>(it) {
                    own.open = true;
                    world.remove::<Usable>(it);
                } else {
                    world.despawn(it);
                }
            } else {
                self.trip.had.push(name);
            }
        }
    }

    /// The light, the lamps and the music, also behind the title.
    pub fn sky(&mut self, step: &mut Step<Command>) {
        let Some((_, place)) = self.world.first::<Place>() else { return };
        let place = place.clone();
        if !self.menus.playing.is_empty() && !place.music.is_empty() {
            step.music(&place.music);
            step.heat(enemy_flat::heat(&self.world).max(place.heat).max(self.guardian_heat()));
        }
        if !place.sky {
            return;
        }
        let day = DAY.get();
        if !self.menus.is_paused() && self.trip.hour < day.until {
            self.trip.hour = (self.trip.hour + day.speed * step.seconds as f32 / 60.).min(day.until);
        }
        let hour = if self.menus.playing.is_empty() { day.title } else { self.trip.hour };
        let after = day.hours.iter().position(|own| own.hour > hour).unwrap_or(day.hours.len() - 1).max(1);
        let (one, two) = (&day.hours[after - 1], &day.hours[after]);
        let part = ((hour - one.hour) / (two.hour - one.hour).max(0.01)).clamp(0., 1.);
        let mix = |a: f32, b: f32| a + (b - a) * part;
        let (color, energy) = (one.color.lerp(two.color, part.into()), mix(one.energy, two.energy));
        let lamps = mix(one.lamps, two.lamps);
        self.world.each::<&mut Ambient2>(|_, light| (light.color, light.energy) = (color, energy));
        self.world.each::<(&mut Light2, &Lamp)>(|_, (light, lamp)| {
            light.energy = lamp.energy * lamps;
            light.visible = light.energy > 0.02;
        });
    }

    /// Whoever is not here is behind a door. Marks of tasks are at that door then. At the feast nobody asks for anything.
    pub fn signposts(&mut self) {
        let world = &self.world;
        let party = self.trip.map == "village" && self.dialogue.story.is(world, "party");
        self.quests.marks.retain(|mark| mark.sign != Sign::New || !party);
        let files = world.files::<Quest>();
        let mut to = BTreeSet::new();
        for (name, own) in self.quests.all.iter().filter(|(_, own)| own.state == quest::State::Open) {
            let steps = files.get(name).into_iter().flat_map(|quest| &quest.steps);
            let left = steps.filter(|goal| !own.done.contains(&goal.name) || goal.name.is_empty());
            for (number, goal) in left.enumerate() {
                if number > 0 && !goal.also {
                    break;
                }
                let has =
                    !goal.bring.is_empty() && self.quests.bag.get(&goal.bring).is_some_and(|own| *own >= goal.count);
                to.extend(
                    [&goal.mark, &goal.talk].into_iter().chain(has.then_some(&goal.to)).filter(|who| !who.is_empty()),
                );
            }
        }
        let doors: Vec<(Entity, &Door)> = world.all::<Door>().collect();
        for who in to.into_iter().filter(|who| world.find(who).is_none()) {
            let door = doors.iter().find(|(_, door)| doors.len() == 1 || door.leads.contains(who));
            if let Some((at, _)) = door.filter(|(at, _)| self.quests.marks.iter().all(|mark| mark.at != *at)) {
                self.quests.marks.push(Mark { at: *at, sign: Sign::There });
            }
        }
    }

    /// Until another hour, in a bed.
    pub fn sleep(&mut self, hour: f32, step: &mut Step<Command>) {
        self.trip.sleeps = Some(hour);
        self.trip.cover = Transition { hold: 1.2, close: 0.9, title: "Zzz".into(), ..Transition::new(Cover::Fade) };
        self.trip.cover.start();
        self.heal();
        step.stinger("found");
    }
    pub fn heal(&mut self) {
        if let Some(own) = self.player().and_then(|who| self.world.get_mut::<Health>(who)) {
            own.lost = 0.;
        }
    }
    /// At a shrine.
    pub fn rest(&mut self, step: &mut Step<Command>) {
        self.heal();
        self.leave_mark();
        self.menus.saves.checkpoint(step);
        if let Some((_, at)) = self.stands() {
            step.sound("shots/heal", at);
            brief(&mut self.world, step, "spark", at + Vec2::new(0., 0.6));
        }
    }
    /// What was done here is known also after another try.
    fn leave_mark(&mut self) {
        let had = self.trip.had.clone();
        self.leave();
        self.trip.had = had;
    }

    /// Where the hero stands.
    pub fn stands(&self) -> Option<(Entity, Vec2)> {
        let who = self.player()?;
        Some((who, self.place(who)))
    }
    pub fn place(&self, it: Entity) -> Vec2 {
        self.world.get::<Transform2>(it).map_or(Vec2::ZERO, |own| own.position)
    }
}
