//! Sword, bow and what they hit, what hurts on the ground, and how heavy the bag is.
use super::maps::Place;
use super::state::{Command, State};
use super::works::{Kind, Trigger};
use crate::kit::enemy_flat::{self, EnemyFlat};
use crate::kit::flat_top_down::{self, Doing, FlatTopDown, Walks};
use crate::kit::health::{self, Blow, Health, Hit};
use crate::kit::inventory::{self, Bag};
use crate::kit::menus::Outcome;
use crate::kit::{hit, numbers, pickup};
use agentengine_game::physics::{Filter2, Shape2 as Solid};
use agentengine_game::prelude::*;
use agentengine_game::{Spot, sprite::Tilemap};
use std::collections::BTreeMap;

pub static EFFORTS: Tuning<BTreeMap<String, Effort>> =
    Tuning::new("assets/effort.toml", include_str!("../assets/effort.toml"));

/// How heavy the bag is, from `assets/effort.toml`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Effort {
    /// What the blows of foes take, and how much they stand: 1 is what the prefabs say.
    pub harm: f32,
    pub health: f32,
    /// `easy`, `normal` or `hard`: how quick and how clever foes are.
    pub level: enemy_flat::Level,
    /// How often a foe or a pot leaves something, from 0 to 1, and how often that is a heart.
    pub drops: f32,
    pub hearts: f32,
    /// How much faster the guardian is.
    pub guardian: f32,
    /// After each fall all blows take so much less, until the hero comes to another map.
    pub easier: f32,
}
impl Default for Effort {
    fn default() -> Self {
        let level = enemy_flat::Level::Normal;
        Self { harm: 1., health: 1., level, drops: 0.6, hearts: 0.4, guardian: 1., easier: 0.1 }
    }
}

/// What the arms of the hero do. The legs belong to `flat_top_down`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Hero {
    pub act: Act,
    /// How long already, in ticks.
    pub ticks: u32,
    /// What was pressed too early. It is done as soon as it can be.
    pub next: Option<Act>,
    pub waits: u32,
    /// Where this blow goes, and the next one if the mouse says so.
    pub way: Vec2,
    pub aim: Option<Vec2>,
    /// Whom this blow has hit.
    pub struck: Vec<Entity>,
    /// How far the sword reaches, and how wide its bow is to each side, in degrees.
    pub reach: f32,
    pub wide: f32,
    /// The last place on firm ground.
    pub firm: Vec2,
    /// The legs while the arms are at work.
    pub legs: Option<Walks>,
}
impl Default for Hero {
    fn default() -> Self {
        let (next, legs) = (None, None);
        let (act, struck, firm) = (Act::Rest, Vec::new(), Vec2::ZERO);
        Self { act, ticks: 0, next, waits: 0, way: Vec2::DOWN, aim: None, struck, reach: 1.45, wide: 80., firm, legs }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Act {
    #[default]
    Rest,
    Strike,
    Shoot,
    /// Holds something new up into the light.
    Cheer,
}
/// Ticks: from when to when a blow hits, how long it is, when the arrow leaves, and how long a shot is.
const HITS: [u32; 2] = [3, 8];
const STRIKE: u32 = 16;
const LOOSE: u32 = 9;
const SHOOT: u32 = 19;
const CHEER: u32 = 66;

/// An arrow of the hero.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Arrow {
    pub velocity: Vec2,
    pub harm: f32,
    /// Metres that it still flies.
    pub left: f32,
}

/// It falls to pieces at the first blow, and may leave something: `breakable = { sound = "world/pot-break" }`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Breakable {
    pub sound: String,
    /// A clip of `sprites/stuff.webp`.
    pub looks: String,
    /// Always the same thing. Empty is what `assets/effort.toml` gives.
    pub holds: String,
}

/// Something small that is seen for a moment.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Brief {
    pub ticks: u32,
    pub velocity: Vec2,
    /// It comes and goes slowly, and is as strong as this in between, from 0 to 1.
    pub fades: f32,
    #[reflect(live)]
    pub age: u32,
}

/// One of the small clips of `sprites/stuff.webp`: leaf petal spark ring splash dust burst shards.
pub fn brief<C>(world: &mut World, step: &mut Step<C>, clip: &str, at: Vec2) -> Option<Entity> {
    let it = step.spawn(world, "brief", clip, json!({"at": at, "sprite_animation": {"clip": clip}}))?;
    Some(it)
}

/// Luck that is the same again in the same place at the same time.
pub fn chance(tick: Tick, at: Vec2) -> Random {
    Random::new(tick.0 ^ u64::from(at.x.to_bits()) << 24 ^ u64::from(at.y.to_bits()))
}

impl State {
    pub fn effort(&self) -> Effort {
        let own = EFFORTS.get().get(&self.effort).cloned().unwrap_or_default();
        Effort { harm: own.harm * (1. - self.trip.eased), ..own }
    }
    pub fn set_effort(&mut self, name: &str, step: &mut Step<Command>) {
        if EFFORTS.get().contains_key(name) {
            self.effort = name.into();
            step.log(json!({"effort": name}));
        } else {
            let names = EFFORTS.get().keys().cloned().collect::<Vec<_>>().join(", ");
            let told = format!("assets/effort.toml has no `{name}`");
            step.fault(Fault::new(told).fix(format!("one of {names}")));
        }
    }
    /// The foes of a map that was just loaded, as heavy as the player wants them.
    pub fn arm(&mut self) {
        let effort = self.effort();
        self.world.each::<(&mut EnemyFlat, &mut Health)>(|_, (foe, own)| {
            own.most *= effort.health;
            (foe.harm, foe.shot.harm) = (foe.harm * effort.harm, foe.shot.harm * effort.harm);
            foe.level = effort.level;
        });
        // Where no sun shines a pale line shows who is there.
        if self.world.first::<Place>().is_some_and(|(_, place)| !place.sky) {
            let pale = Color::hex(0xf0d8a8c0);
            self.world.each::<(&EnemyFlat, &mut Sprite)>(|_, (_, own)| (own.outline, own.outline_width) = (pale, 1.));
        }
    }
    /// Back from a save after a fall: well again, and it is a little easier.
    pub fn again(&mut self, falls: u32) {
        let easier = 1. - self.effort().easier.clamp(0., 0.9);
        let part = (0..falls - self.falls).fold(1., |part, _| part * easier);
        self.falls = falls;
        if falls.is_multiple_of(3) && self.effort != "light" {
            self.murmur("Is the bag too heavy? Any letterbox takes some of it.");
        }
        self.trip.eased = 1. - (1. - self.trip.eased) * part;
        self.world.each::<&mut EnemyFlat>(|_, foe| (foe.harm, foe.shot.harm) = (foe.harm * part, foe.shot.harm * part));
        self.heal();
    }
    /// At the edge, and not again as long as it can be read.
    pub fn murmur(&mut self, text: &str) {
        if self.hud.messages.iter().all(|own| own.text != text) {
            self.hud.say("", text);
        }
    }
    /// The next thing that the arms do.
    pub fn wish(&mut self, act: Act) {
        if let Some(hero) = self.player().and_then(|who| self.world.get_mut::<Hero>(who)) {
            (hero.next, hero.waits) = (Some(act), 12);
        }
    }

    /// The next blow goes there.
    pub fn aim(&mut self, to: Vec2) {
        let Some((who, at)) = self.stands() else { return };
        let way = (to - at - Vec2::new(0., 0.35)).normalized();
        if let Some(hero) = self.world.get_mut::<Hero>(who).filter(|_| way != Vec2::ZERO) {
            hero.aim = Some(way);
        }
    }

    /// Sword and bow, and the arrows in the air.
    pub fn hands(&mut self, step: &mut Step<Command>) -> Vec<Hit> {
        let mut hits = self.arrows(step);
        self.pass();
        let Some((who, at)) = self.stands() else { return hits };
        if step.is_frozen(&self.world) {
            return hits;
        }
        let Some(mut hero) = self.world.get::<Hero>(who).cloned() else { return hits };
        let Some((doing, looks)) = self.world.get::<FlatTopDown>(who).map(|own| (own.doing, own.looks)) else {
            return hits;
        };
        hero.waits = hero.waits.saturating_sub(1);
        if hero.waits == 0 {
            hero.next = None;
        }
        let stopped = matches!(doing, Doing::Dash | Doing::Hurt | Doing::Down);
        let long = [0, STRIKE, SHOOT, CHEER][hero.act as usize];
        hero.ticks += 1;
        if hero.act != Act::Rest && (stopped || hero.ticks > long) {
            hero.act = Act::Rest;
            if let Some(legs) = hero.legs.take() {
                self.world.insert(who, legs);
            }
        }
        if let Some(next) = hero.next.filter(|_| hero.act == Act::Rest && !stopped && !self.waits()) {
            (hero.next, hero.ticks) = (None, 0);
            hero.struck.clear();
            // Whoever plays with keys alone strikes at the foe beside him, too.
            let beside = || self.ahead(who, at + Vec2::new(0., 0.35), looks, 2., 1.75).filter(|_| next == Act::Strike);
            hero.way = hero.aim.take().or_else(beside).unwrap_or(looks);
            if self.can(step, who, next) {
                if let Some(own) = self.world.get_mut::<FlatTopDown>(who) {
                    own.looks = hero.way;
                }
                hero.act = next;
                hero.legs = self.world.get::<Walks>(who).cloned();
                self.world.remove::<Walks>(who);
                self.pose(who, next, hero.way);
            }
        }
        let tick = hero.ticks;
        match hero.act {
            Act::Strike => {
                if tick == HITS[0] {
                    let sound = step.sound("combat/swing", at);
                    (sound.volume, sound.pitch) = (0.7, 1.15);
                }
                if (HITS[0]..=HITS[1]).contains(&tick) {
                    hits.extend(self.strike(step, who, at, &mut hero));
                }
            }
            Act::Shoot if tick == LOOSE => self.loose(step, who, at, hero.way),
            _ => {}
        }
        if let Some(own) = self.world.get_mut::<FlatTopDown>(who) {
            own.pace = [1., 0.4, 0.25, 0.][hero.act as usize];
            // The first step into a blow.
            if hero.act == Act::Strike && tick < 4 {
                own.pace = 0.9;
            }
        }
        self.world.insert(who, hero);
        hits
    }

    /// Whether there is something in the hand for it.
    fn can(&mut self, step: &mut Step<Command>, who: Entity, act: Act) -> bool {
        let Some(bag) = self.world.get::<Bag>(who) else { return false };
        match act {
            Act::Strike if !bag.worn.contains_key("hand") => {
                step.sound("ui/refuse", ()).volume = 0.5;
                self.murmur("Nothing in the hand but letters.");
                false
            }
            Act::Shoot if !bag.worn.contains_key("bow") => {
                step.sound("ui/refuse", ()).volume = 0.5;
                self.murmur("That would need a bow.");
                false
            }
            Act::Shoot if bag.count("arrows") == 0 => {
                step.sound("ui/refuse", ()).volume = 0.5;
                self.murmur("No arrows. Pots and shops have some.");
                false
            }
            _ => true,
        }
    }

    /// The clip of the whole body for this side.
    pub fn pose(&mut self, who: Entity, act: Act, looks: Vec2) {
        let side = match looks.x.abs() > looks.y.abs() {
            true => "side",
            false if looks.y > 0. => "up",
            false => "down",
        };
        let clip = match act {
            Act::Strike => format!("strike-{side}"),
            Act::Shoot => format!("shoot-{side}"),
            _ => "cheer".into(),
        };
        if let Some(own) = self.world.get_mut::<SpriteAnimation>(who) {
            own.speed = 1.;
            own.restart(&clip);
        }
        if let Some(own) = self.world.get_mut::<Sprite>(who) {
            own.flip_x = side == "side" && looks.x < 0. && act != Act::Cheer;
        }
    }

    /// Everything in front of the sword, once for each blow.
    fn strike(&mut self, step: &mut Step<Command>, who: Entity, at: Vec2, hero: &mut Hero) -> Vec<Hit> {
        let looks = hero.way;
        let harm = {
            let bag = self.world.get::<Bag>(who);
            let sword = bag.and_then(|bag| bag.worn.get("hand")).map(|thing| thing.item.clone());
            inventory::item(&inventory::items(&self.world), &sword.unwrap_or_default()).harm
        };
        let me = at + Vec2::new(0., 0.35);
        let reaches = |place: Vec2, large: f32| {
            let off = place - me;
            let near = off.length() as f32 - large;
            near < 0.45 || near < hero.reach && looks.angle_to(off).abs().to_degrees() < f64::from(hero.wide)
        };
        let world = &self.world;
        let mine = |it: Entity| health::are_friends(world, who, it) || hero.struck.contains(&it);
        let all = world.all::<Health>().filter(|(it, own)| !own.is_down() && !mine(*it));
        let all = all.filter(|(it, _)| reaches(self.middle(*it), self.large(*it)));
        let all: Vec<Entity> = all.map(|(it, _)| it).collect();
        let mut hits = Vec::new();
        for it in all {
            hero.struck.push(it);
            let to = self.middle(it);
            let push = (to - me).normalized() * 6.5;
            let blow = Blow { to: Some(it), by: Some(who), harm, kind: "blade".into(), ..Blow::default() };
            let (at, push) = (Vec3::new(to.x, to.y, 0.), Vec3::new(push.x, push.y, 0.));
            hits.push(health::hurt(&mut self.world, Blow { at, push, ..blow }));
        }
        let crystals = self.world.all::<Trigger>().filter(|(it, own)| {
            own.kind == Kind::Crystal && !hero.struck.contains(it) && reaches(self.middle(*it), 0.3)
        });
        let crystals: Vec<Entity> = crystals.map(|(it, _)| it).collect();
        for it in crystals {
            hero.struck.push(it);
            self.ring(step, it);
        }
        if hero.ticks == HITS[0] + 1 {
            for far in [0.45, 0.95] {
                for turn in [-0.7, 0., 0.7] {
                    self.mow(step, at + Vec2::new(0., 0.2) + looks.rotated(turn) * far);
                }
            }
        }
        hits
    }

    /// Grass and flowers of the layer `stands` are cut, and now and then something lay in them.
    fn mow(&mut self, step: &mut Step<Command>, at: Vec2) {
        let Some(land) = self.world.find("land") else { return };
        let Some(map) = self.world.get_mut::<Tilemap>(land) else { return };
        let cell = map.cell_at(at);
        let last = map.layers.len().saturating_sub(1);
        let grows = |name: String| ["tuft", "fern", "bush", "clover", "daisy", "poppy"].contains(&name.as_str());
        if !map.get(last, cell).is_some_and(|name| grows(name.to_string())) {
            return;
        }
        map.clear(last, cell);
        let middle = vec2(f64::from(cell[0]) + 0.5, f64::from(cell[1]) + 0.3);
        brief(&mut self.world, step, "leaf", middle);
        step.sound("combat/cloth", middle).volume = 0.5;
        self.leave_something(step, middle, 0.25);
    }

    fn loose(&mut self, step: &mut Step<Command>, who: Entity, at: Vec2, looks: Vec2) {
        let harm = {
            let bag = self.world.get_mut::<Bag>(who);
            let bow = bag.and_then(|bag| {
                bag.take("arrows", 1).ok()?;
                bag.worn.get("bow").map(|thing| thing.item.clone())
            });
            inventory::item(&inventory::items(&self.world), &bow.unwrap_or_default()).harm
        };
        let from = at + Vec2::new(0., 0.4) + looks * 0.5;
        let way = self.ahead(who, from, looks, 9., 0.42).unwrap_or(looks);
        let sound = step.sound("shots/bow-shoot", from);
        sound.volume = 0.8;
        // Its picture points to the upper right.
        let degrees = way.angle().to_degrees() as f32 - 45.;
        let arrow = Arrow { velocity: way * 14., harm, left: 11. };
        let changes = json!({"transform2": {"position": from, "degrees": degrees}, "arrow": arrow.to_value()});
        step.spawn(&mut self.world, "arrow", "arrow", changes);
        self.dialogue.story.tell("shot", true);
    }

    /// A little help for eight directions: the way to the nearest foe or crystal that is nearly in front.
    fn ahead(&self, who: Entity, from: Vec2, looks: Vec2, far: f64, wide: f64) -> Option<Vec2> {
        let targets = self.world.all::<Health>().filter(|(it, own)| {
            !own.is_down() && !health::are_friends(&self.world, who, *it) && !self.world.has::<Breakable>(*it)
        });
        let crystals = self.world.all::<Trigger>().filter(|(_, own)| own.kind == Kind::Crystal).map(|(it, _)| it);
        let near = targets.map(|(it, _)| it).chain(crystals).map(|it| self.middle(it) - from);
        let near = near.filter(|off| off.length() < far && looks.angle_to(*off).abs() < wide);
        near.min_by(|a, b| a.length().total_cmp(&b.length())).map(Vec2::normalized)
    }

    fn arrows(&mut self, step: &mut Step<Command>) -> Vec<Hit> {
        let mut hits = Vec::new();
        let player = self.player();
        for it in self.world.having::<&Arrow>() {
            let Some(mut arrow) = self.world.get::<Arrow>(it).cloned() else { continue };
            let at = self.place(it);
            let way = arrow.velocity * step.seconds;
            let far = way.length();
            let to = at + way;
            arrow.left -= far as f32;
            let hit = |place: Vec2, large: f32| (place - to).length() < f64::from(large) + 0.2;
            let world = &self.world;
            let friend = |who: Entity| player.is_some_and(|me| health::are_friends(world, me, who));
            let stands = |(who, own): &(Entity, &Health)| {
                !own.is_down() && !friend(*who) && hit(self.middle(*who), self.large(*who))
            };
            let foe = world.all::<Health>().find(stands).map(|(who, _)| who);
            let rings = |(it, own): &(Entity, &Trigger)| own.kind == Kind::Crystal && hit(self.middle(*it), 0.35);
            let crystal = world.all::<Trigger>().find(rings).map(|(it, _)| it);
            let wall = self.physics.ray(at, way.normalized(), far as f32, &Filter2::all().still());
            if let Some(foe) = foe {
                let push = way.normalized() * 5.;
                let blow =
                    Blow { to: Some(foe), by: player, harm: arrow.harm, kind: "arrow".into(), ..Blow::default() };
                let (at, push) = (Vec3::new(to.x, to.y, 0.), Vec3::new(push.x, push.y, 0.));
                hits.push(health::hurt(&mut self.world, Blow { at, push, ..blow }));
            } else if let Some(crystal) = crystal {
                self.ring(step, crystal);
            } else if wall.is_some() {
                step.sound("shots/arrow-hit", at).volume = 0.5;
                brief(&mut self.world, step, "dust", at);
            } else if arrow.left > 0. {
                self.world.insert(it, arrow);
                if let Some(place) = self.world.get_mut::<Transform2>(it) {
                    place.position = to;
                }
                continue;
            }
            self.world.despawn(it);
        }
        hits
    }

    /// Small things go away again.
    fn pass(&mut self) {
        let mut gone = Vec::new();
        self.world.each::<(&mut Brief, &mut Transform2, &mut Sprite)>(|it, (own, place, sprite)| {
            place.position += own.velocity * Tick::DT;
            own.age += 1;
            if own.fades > 0. {
                sprite.tint.a = own.fades * (own.age.min(own.ticks) as f32 / 90.).min(1.);
            }
            own.ticks = own.ticks.saturating_sub(1);
            if own.ticks == 0 {
                gone.push(it);
            }
        });
        for it in gone {
            self.world.despawn(it);
        }
    }

    /// Lava and spikes.
    pub fn ground(&mut self, step: &mut Step<Command>) -> Vec<Hit> {
        let Some((who, at)) = self.stands() else { return Vec::new() };
        let dashes = self.world.get::<FlatTopDown>(who).is_some_and(|own| own.doing == Doing::Dash);
        let Some(land) = self.world.find("land").and_then(|land| self.world.get::<Tilemap>(land)) else {
            return Vec::new();
        };
        let tile = |at: Vec2| land.get(0, land.cell_at(at)).map(|name| name.to_string()).unwrap_or_default();
        let feet = at + Vec2::new(0., 0.1);
        let under = tile(feet);
        let (deep, spikes) = (under == "lava", under == "spikes");
        let firm = [(-0.5, 0.), (0.5, 0.), (0., -0.5), (0., 0.5)].iter().all(|(x, y)| {
            let near = tile(feet + Vec2::new(*x, *y));
            near != "lava" && near != "spikes"
        });
        let out = (step.tick.0 as f64 * Tick::DT) % 2.67;
        let sharp = spikes && (1.62..2.55).contains(&out);
        if let Some(hero) = self.world.get_mut::<Hero>(who).filter(|_| firm && !deep && !spikes) {
            hero.firm = at;
        }
        if !(deep || sharp) || dashes || self.waits() {
            return Vec::new();
        }
        let kind = if deep { "fire" } else { "blade" };
        let harm = 20. * self.effort().harm.max(0.5) * (1. - self.trip.eased);
        let spot = Vec3::new(at.x, at.y, 0.);
        let blow = Blow { to: Some(who), harm, kind: kind.into(), at: spot, ..Blow::default() };
        let hit = health::hurt(&mut self.world, blow);
        if deep {
            brief(&mut self.world, step, "fire", at);
            step.sound("shots/fireball-hit", at);
            let firm = self.world.get::<Hero>(who).map_or(at, |hero| hero.firm);
            if let Some(place) = self.world.get_mut::<Transform2>(who) {
                place.position = firm;
            }
            if let Some(body) = self.world.get_mut::<Character2>(who) {
                body.velocity = Vec2::ZERO;
            }
        }
        vec![hit]
    }

    /// Everything that a hit does besides taking health.
    pub fn feel(&mut self, step: &mut Step<Command>, hits: &[Hit]) {
        flat_top_down::knock(&mut self.world, hits);
        enemy_flat::knock(&mut self.world, hits);
        self.frog_feels(step, hits);
        hit::show(&mut self.world, step, hits);
        numbers::show(&mut self.world, step.tick, hits);
        let player = self.player();
        for hit in hits.iter().filter(|hit| hit.is_hurt()) {
            let Some(to) = hit.blow.to else { continue };
            if Some(to) == player {
                self.hud.hurt(hit.taken / 40., None);
                step.rumble(0.6, 0.18);
                continue;
            }
            if !hit.is_death() {
                // Nobody strikes his dummy without hearing from him.
                let master = self.world.find("master").filter(|_| self.world.label(to).starts_with("dummy"));
                if let Some(master) = master {
                    let says = ["HA!", "LOUDER!", "Better.", "AND BREATHE!"][(step.tick.0 / 32 % 4) as usize];
                    self.dialogue.shout(master, says);
                }
                continue;
            }
            let at = self.place(to);
            if let Some(own) = self.world.get::<Breakable>(to).cloned() {
                step.sound(&own.sound, at).volume = 0.8;
                brief(&mut self.world, step, &own.looks, at + Vec2::new(0., 0.3));
                self.world.despawn(to);
                if own.holds.is_empty() {
                    self.leave_something(step, at, 1.);
                } else {
                    self.scatter(step, at, &own.holds, 1);
                }
            } else if self.world.has::<EnemyFlat>(to) {
                self.quests.defeat(&self.world, to);
                self.leave_something(step, at, 1.4);
            }
        }
        let down = player.and_then(|who| self.world.get::<Health>(who)).filter(|own| own.is_down());
        if down.is_some_and(|own| own.calm > 75) && !self.menus.is_over() {
            self.falls += 1;
            // The game goes on from a save that knows nothing of it.
            step.keep("falls", self.falls);
            let end =
                Outcome::new().title("Return to sender").text("The Silent Post tries every address twice. At least.");
            self.menus.lose(step, end);
        }
    }

    /// A coin or a heart, if there is luck. `more` is 1 for a pot.
    fn leave_something(&mut self, step: &mut Step<Command>, at: Vec2, more: f32) {
        let effort = self.effort();
        let mut random = chance(step.tick, at);
        // Four leaves on the finger.
        let lucky = self.stands().and_then(|(who, _)| self.world.get::<Bag>(who)?.wears_at("clover")).is_some();
        if !random.chance(f64::from(effort.drops * more) * if lucky { 1.5 } else { 1. }) {
            return;
        }
        let hurt = self.player().and_then(|who| self.world.get::<Health>(who)).is_some_and(|own| own.lost > 0.);
        // Whoever has a bow never stands before a crystal without an arrow for long.
        let bow = self.dialogue.story.is(&self.world, "bag.bow > 0");
        let few = self.dialogue.story.is(&self.world, "bag.arrows < 5");
        if hurt && random.chance(f64::from(effort.hearts)) {
            self.scatter(step, at, "heart", 1);
        } else if bow && (few || random.chance(0.3)) {
            self.scatter(step, at, "arrows", 3);
        } else {
            self.scatter(step, at, "coin", random.whole(1, 3) as u32);
        }
    }
    pub fn scatter(&mut self, step: &mut Step<Command>, at: Vec2, what: &str, count: u32) {
        pickup::scatter(&mut self.world, step, &[(what.into(), count)], Spot::Flat(at), step.tick.0);
    }

    /// Something came into the bag.
    pub fn got(&mut self, step: &mut Step<Command>, item: &str, count: u32) {
        let Some((who, at)) = self.stands() else { return };
        let world = &mut self.world;
        match item {
            "heart" | "heart-piece" => {
                let _ = world.get_mut::<Bag>(who).map(|bag| bag.take(item, count));
                let Some(own) = world.get_mut::<Health>(who) else { return };
                if item == "heart-piece" {
                    own.most += 20. * count as f32;
                    own.lost = 0.;
                    self.cheer(step, item);
                } else {
                    own.heal(20. * count as f32);
                    step.sound("ui/star", at).volume = 0.7;
                }
            }
            "coin" => {
                step.sound("world/coin", at).volume = 0.5;
            }
            _ if inventory::item(&inventory::items(world), item).rank > 0 => self.cheer(step, item),
            _ => {}
        }
    }

    /// He holds it up.
    pub fn cheer(&mut self, step: &mut Step<Command>, item: &str) {
        let Some((who, at)) = self.stands() else { return };
        step.stinger("found");
        let changes = json!({"at": at + Vec2::new(0., 1.05), "sprite": {"frame": item}});
        step.spawn(&mut self.world, "held-up", "held-up", changes);
        let Some(mut hero) = self.world.get::<Hero>(who).cloned() else { return };
        if hero.act == Act::Rest {
            hero.legs = self.world.get::<Walks>(who).cloned();
        }
        (hero.act, hero.ticks, hero.next) = (Act::Cheer, 0, None);
        self.world.remove::<Walks>(who);
        self.world.insert(who, hero);
        self.pose(who, Act::Cheer, Vec2::DOWN);
    }

    /// The middle of the body, and how large it is around it.
    pub fn middle(&self, it: Entity) -> Vec2 {
        let own = self.world.get::<Collider2>(it).map_or(Vec2::ZERO, |own| own.offset);
        self.place(it) + own + Vec2::new(0., 0.2)
    }
    pub fn large(&self, it: Entity) -> f32 {
        let own = self.world.get::<Collider2>(it);
        own.map_or(0.3, |own| match own.shape {
            Solid::Ball { radius } => radius,
            _ => 0.45,
        })
    }
}
