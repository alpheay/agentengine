//! What happens in the ticks, and whether somebody hears it and sees it in how the figures move.
use super::eye::belongs;
use super::sources::Sources;
use super::tape::Moment;
use super::{Facts, Flaw, Flaws, Topic, kind};
use crate::game::{Game, Place};
use crate::host::Host;
use crate::look::{Flash, Material, Mesh};
use crate::motion::record::{Walk, figures, flat_height, walk};
use crate::sound::SoundSource;
use agentengine_animation::{Animator, Pose, footing};
use agentengine_core::{Transform3D, Vec2, Vec3};
use agentengine_particles::Emitter;
use agentengine_sprite::{Sprite, SpriteAnimation};
use agentengine_world::{Entity, Transform2, World};
use std::collections::{BTreeMap, BTreeSet};

/// A sound belongs to what happened so many ticks before or after it.
const BEFORE: u64 = 3;
const AFTER: u64 = 14;
/// A foe raises its weapon first, so that somebody can get out of the way, and the blade sounds when it comes down.
const RAISES: u64 = 75;
/// What is taken flies to its taker first, and leaves its place so softly that nobody can say when.
const FLIES: u64 = 24;
/// Metres to a sound that has no owner.
const NEAR: f64 = 6.;
/// So long a figure has to go before its pose says something, in ticks.
const GOES: u64 = 45;
/// Poses are compared after so many.
const APART: u64 = 10;

/// Words in the names of states and clips, whatever else the name has.
const STRIKE: [&str; 22] = [
    "strike", "attack", "swing", "slash", "punch", "kick", "shoot", "fire", "cast", "throw", "heavy", "thrust", "spin",
    "bash", "bite", "claw", "stab", "chop", "slam", "lunge", "smash", "spit",
];
const HURT: [&str; 7] = ["hurt", "hit", "flinch", "stagger", "damage", "pain", "ouch"];
const DIE: [&str; 7] = ["die", "dead", "death", "dying", "dies", "ko", "defeat"];
/// Other words for how a game shows that somebody was hit, and that somebody is no more.
const BLOW: [&str; 4] = ["flash", "shake", "effect", "wound"];
const END: [&str; 6] = ["effect", "burst", "fade", "explosion", "explode", "ragdoll"];
/// Fields of components that hold how much life somebody has.
const LIFE: [&str; 8] = ["health", "hp", "life", "lives", "hearts", "hitpoints", "hit_points", "lost"];

pub fn says(name: &str, words: &[&str]) -> bool {
    name.split(|c: char| !c.is_alphabetic()).any(|part| words.contains(&part.to_lowercase().as_str()))
}

/// Whether the sentence about something silent is about what this action does.
pub fn is_told(action: &str, what: &str) -> bool {
    let is = |kind: Kind, words: &[&str]| what.contains(kind.words().0) && says(action, words);
    is(Kind::Jump, &["jump", "leap", "hop"]) || is(Kind::Strike, &STRIKE)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Jump,
    Land,
    Strike,
    Hurt,
    Death,
    PickUp,
}
impl Kind {
    /// What it is called, how much its silence takes from the game, and what kind of sound it needs.
    fn words(self) -> (&'static str, f64, &'static str) {
        match self {
            Self::Jump => ("jumps", 0.45, "jump"),
            Self::Land => ("lands after a fall", 0.3, "land"),
            Self::Strike => ("strikes or shoots", 0.6, "swing whoosh"),
            Self::Hurt => ("is hurt", 0.6, "hurt hit"),
            Self::Death => ("dies or is destroyed", 0.55, "die"),
            Self::PickUp => ("is picked up", 0.5, "pick up coin"),
        }
    }
}

struct Happening {
    tick: u64,
    kind: Kind,
    who: Entity,
    name: String,
    at: Vec3,
    /// Whether anything shows it: a state, a flash, particles.
    shown: bool,
    /// When and where it began, if that was earlier: a coin rings when it is taken, and is gone when it has flown to
    /// whoever took it.
    from: Option<(u64, Vec3)>,
}

struct Heard {
    tick: u64,
    name: String,
    by: Option<Entity>,
    at: Option<Vec3>,
}

/// What is known of a figure from the ticks before.
struct Past {
    name: String,
    at: Vec3,
    walk: Option<Walk>,
    air: u64,
    states: Vec<String>,
    life: Option<f64>,
    /// The most that it ever had.
    most: f64,
    /// What a blow can change about how it looks, beside how it moves.
    skin: Vec<f32>,
    /// Ticks on foot, and what was heard of it then.
    steps: (u64, u64),
    model: bool,
    /// The pose when it was last looked at, and how long it has not changed while the figure went.
    pose: Option<(u64, Vec3, Form)>,
    stiff: (u64, f64),
    dies: u64,
}

/// How something looks, to see whether it changes.
#[derive(PartialEq)]
enum Form {
    /// The toes, seen from the figure: whoever breathes and slides moves all but these.
    Feet(Vec<Vec3>),
    Bones(Pose),
    Picture(String),
}
impl Form {
    fn of_bones(library: &agentengine_animation::Library, model: &str, pose: Pose) -> Self {
        let feet = library.rig(model).map(|rig| footing(rig, 1., &pose, &Transform3D::IDENTITY)).unwrap_or_default();
        if feet.is_empty() { Self::Bones(pose) } else { Self::Feet(feet.iter().map(|foot| foot.toe).collect()) }
    }
    /// Whether it has changed while the figure went so far.
    fn moves(&self, other: &Self, way: f64) -> bool {
        match (self, other) {
            (Self::Feet(a), Self::Feet(b)) => a.iter().zip(b).any(|(a, b)| (*a - *b).length() > way * 0.1),
            (Self::Bones(a), Self::Bones(b)) => a.bones.iter().zip(&b.bones).any(|(a, b)| {
                let (p, q) = (a.rotation, b.rotation);
                let turned = 1. - (p.x * q.x + p.y * q.y + p.z * q.z + p.w * q.w).abs();
                turned > 2e-6 || (a.position - b.position).length() > 1e-3
            }),
            (a, b) => a != b,
        }
    }
}

struct Thing {
    name: String,
    at: Vec3,
    since: u64,
    figure: bool,
    size: f64,
    /// The last tick in which it was where it belongs, and where that is.
    rest: (u64, Vec3),
}

#[derive(Default)]
pub struct Events {
    figures: BTreeMap<Entity, Past>,
    things: BTreeMap<Entity, Thing>,
    /// Everything of the tick before, seen or not.
    known: BTreeSet<Entity>,
    all: Vec<Happening>,
    heard: Vec<Heard>,
    /// Which component of a type holds life, by the name of the component.
    lives: BTreeMap<&'static str, Option<&'static str>>,
    music: BTreeSet<String>,
    ambience: BTreeSet<String>,
    names: BTreeSet<String>,
    /// Kinds of things that are seen, and in how many ticks.
    kinds: BTreeMap<String, u64>,
    states: BTreeSet<String>,
    /// Ticks, and those in which something at all could be seen of a world.
    ticks: u64,
    /// The unit of a flat world as a part of a figure.
    unit: f64,
    /// When something about a figure has changed that somebody can see.
    changes: BTreeMap<Entity, Vec<u64>>,
    /// Where something new has come, and when.
    new: Vec<(u64, Vec3)>,
    /// A figure has gone somewhere by itself.
    goes: bool,
}

/// Colors and effects of a figure and its parts.
fn skin(world: &World, walks: Entity) -> Vec<f32> {
    let mut all = Vec::new();
    let mut open = vec![walks];
    while let Some(one) = open.pop() {
        open.extend(world.children(one));
        if let Some(own) = world.get::<Material>(one) {
            all.extend([own.color.r, own.color.g, own.color.b, own.color.a, own.energy]);
            all.extend([own.emission.r, own.emission.g, own.emission.b]);
        }
        if let Some(sprite) = world.get::<Sprite>(one) {
            all.extend([sprite.flash.a, sprite.tint.r, sprite.tint.g, sprite.tint.b, sprite.tint.a]);
        }
        if let Some(emitter) = world.get::<Emitter>(one) {
            all.extend([f32::from(u8::from(emitter.on)), emitter.bursts.len() as f32, emitter.since as f32]);
        }
        all.push(f32::from(u8::from(world.has::<Flash>(one))));
    }
    all
}

fn place(world: &World, entity: Entity) -> Vec3 {
    if world.has::<Transform2>(entity) {
        let at = agentengine_sprite::global2(world, entity).origin;
        return Vec3::new(at.x, at.y, 0.);
    }
    world.global(entity).origin
}

impl Events {
    pub fn somebody_goes(&self) -> bool {
        self.goes
    }
    /// Whether anything can be seen on somebody, or beside them, about when something happened.
    fn shows(&self, one: &Happening) -> bool {
        let when = one.tick.saturating_sub(2)..one.tick + 12;
        let unit = self.unit.max(0.01);
        one.shown
            || self.changes.get(&one.who).is_some_and(|all| all.iter().any(|tick| when.contains(tick)))
            || self.new.iter().any(|(tick, at)| when.contains(tick) && (*at - one.at).length() < 2.5 * unit)
    }

    /// How much life an entity has, whatever the game calls it.
    fn life(&mut self, world: &World, entity: Entity) -> Option<f64> {
        for name in world.component_names(entity) {
            let known = self.lives.get(name).copied();
            let field = known.unwrap_or_else(|| {
                let item = world.component(entity, name)?;
                let own = LIFE.iter().find(|field| number(item, field).is_some()).copied();
                // `health = 3`, or `health = { now = 3 }`.
                own.or_else(|| {
                    let inner = ["now", "current", "value", "left", "amount", "points", "0"];
                    let called = LIFE.contains(&name);
                    inner.into_iter().find(|field| called && number(item, field).is_some())
                })
            });
            self.lives.insert(name, field);
            if let Some(field) = field {
                let value = world.component(entity, name).and_then(|item| number(item, field))?;
                return Some(if field == "lost" { -value } else { value });
            }
        }
        None
    }

    /// Another world gives the same numbers to other things: then most of them are gone, or have another name, or are
    /// somewhere else at once, and nobody has died of it.
    fn is_another(&self, world: &World) -> bool {
        let differs = |(entity, old): &(&Entity, &Thing)| {
            let name = world.name(**entity).unwrap_or("#");
            !world.contains(**entity)
                || name != old.name && !(name == "#" && old.name.contains('#'))
                || (place(world, **entity) - old.at).length() > 2. * old.size
        };
        let others = self.things.iter().filter(differs).count();
        others >= 4 && others * 2 > self.things.len()
    }

    /// Look at the state after a tick.
    pub fn tick<G: Game>(&mut self, host: &mut Host<G>, moment: Moment, player: Option<Entity>) {
        let tick = moment.tick;
        self.ticks += 1;
        for cue in host.session.sounds.drain(..) {
            let at = match cue.sound.place {
                Place::Everywhere => None,
                Place::At(at) => Some(at),
                Place::Flat(at) => Some(Vec3::new(at.x, at.y, 0.)),
            };
            self.names.insert(cue.sound.name.clone());
            self.heard.push(Heard { tick, name: cue.sound.name, by: cue.sound.by, at });
        }
        for name in host.session.stingers.drain(..) {
            self.heard.push(Heard { tick, name, by: None, at: None });
        }
        host.session.rumbles.clear();
        self.music.extend(host.session.now.tune.as_ref().map(|tune| tune.name.clone()));
        let Some(world) = host.session.world() else { return };
        for (_, source) in world.all::<SoundSource>().filter(|(_, source)| source.on && source.repeat) {
            if !self.ambience.contains(&source.file) {
                self.ambience.insert(source.file.clone());
            }
        }
        if moment.first || self.is_another(world) {
            // Nothing of what was before leads here.
            self.figures.clear();
            self.things.clear();
            self.known.clear();
        }
        let library = host.composer.library.figures();
        let all = figures(world);
        let mut now = BTreeSet::new();
        for (figure, walks) in &all {
            now.insert(*walks);
            let at = place(world, *walks);
            let walk = walk(world, *walks);
            let unit = if world.has::<Transform2>(*walks) { flat_height(world, *walks) / 1.8 } else { 1. };
            self.unit = self.unit.max(unit);
            let animator = world.get::<Animator>(*figure);
            let mut states: Vec<String> = Vec::new();
            if let Some(animator) = animator {
                states.push(animator.playing.last().map_or(&animator.state, |one| &one.state).clone());
                states.extend(animator.layers.values().map(|layer| layer.state.clone()).filter(|one| !one.is_empty()));
            }
            let drawn = || world.children(*walks).iter().copied().chain([*figure, *walks]);
            states.extend(drawn().filter_map(|one| world.get::<SpriteAnimation>(one)).map(|one| one.clip.clone()));
            let life = self.life(world, *walks);
            let skin = skin(world, *walks);
            let Some(old) = self.figures.get_mut(walks) else {
                let model = drawn().any(|one| matches!(world.get::<Mesh>(one), Some(Mesh::Model { .. })));
                self.states.extend(states.iter().cloned());
                let past = Past {
                    name: world.label(*walks),
                    at,
                    walk,
                    air: 0,
                    states,
                    life,
                    most: life.unwrap_or(0.),
                    skin,
                    steps: (0, 0),
                    model,
                    pose: None,
                    stiff: (0, 0.),
                    dies: 0,
                };
                self.figures.insert(*walks, past);
                continue;
            };
            let mut happens = |kind: Kind, shown: bool| {
                let name = old.name.clone();
                self.all.push(Happening { tick, kind, who: *walks, name, at, shown, from: None });
            };
            if let (Some(now), Some(before)) = (walk, old.walk) {
                let rises = |walk: &Walk| walk.velocity.dot(walk.up);
                // Whoever pounces is heard by its bite, and by nothing before.
                let strikes = states.iter().any(|state| says(state, &STRIKE));
                if before.on_ground && !now.on_ground && rises(&now) > 1.5 * unit && !strikes {
                    happens(Kind::Jump, true);
                }
                if !before.on_ground && now.on_ground && old.air >= 12 && rises(&before) < -3. * unit {
                    happens(Kind::Land, true);
                }
                old.air = if now.on_ground { 0 } else { old.air + 1 };
            }
            for state in &states {
                if old.states.contains(state) {
                    continue;
                }
                self.states.insert(state.clone());
                if says(state, &DIE) {
                    happens(Kind::Death, true);
                    old.dies = tick;
                } else if says(state, &STRIKE) {
                    happens(Kind::Strike, true);
                }
            }
            old.most = life.map_or(old.most, |life| life.max(old.most));
            // Hunger and poison take a little in each tick, and that is no blow.
            let less = life.zip(old.life).is_some_and(|(now, before)| now < before - 1e-6 - old.most.abs() * 0.01);
            let new_state = states.iter().any(|state| !old.states.contains(state));
            if new_state || old.skin != skin {
                self.changes.entry(*walks).or_default().push(tick);
            }
            let hurts = states.iter().any(|state| !old.states.contains(state) && says(state, &HURT));
            if less || hurts && life.is_none() {
                happens(Kind::Hurt, new_state);
            }
            let way = at - old.at;
            let flat_way = walk.map_or(way, |walk| way - walk.up * way.dot(walk.up));
            let speed = flat_way.length() / agentengine_core::Tick::DT;
            self.goes |= walk.is_some() && speed > 0.3 * unit;
            // A leap is no walk.
            if walk.is_some_and(|walk| walk.on_ground && !walk.flies) && speed > 0.8 * unit && speed < 40. * unit {
                old.steps.0 += 1;
            }
            // Whatever is heard of a figure that goes may be its steps.
            old.steps.1 += self
                .heard
                .iter()
                .rev()
                .take_while(|one| one.tick == tick)
                .filter(|one| {
                    let other = ["jump", "land"].iter().any(|word| one.name.contains(word)) || says(&one.name, &STRIKE);
                    one.name.contains("step") || !other && one.by.is_some_and(|by| belongs(world, by, *walks))
                })
                .count() as u64;
            if tick.is_multiple_of(APART) {
                let form = match animator {
                    Some(own) => library.pose(world, *figure).map(|pose| Form::of_bones(&library, &own.model, pose)),
                    None => picture(world, *walks).map(Form::Picture),
                };
                let on_foot = walk.is_none_or(|walk| walk.on_ground && !walk.flies);
                if let Some(form) = form.filter(|_| world.parent(*walks).is_none()) {
                    if let Some((_, from, before)) = &old.pose {
                        let way = (at - *from).length();
                        let goes = way > 0.5 * unit * APART as f64 / 60. && way < 6. * unit;
                        if form.moves(before, way) || !on_foot {
                            old.stiff = (0, 0.);
                        } else if goes {
                            old.stiff = (old.stiff.0 + APART, old.stiff.1 + way);
                        }
                    }
                    old.pose = Some((tick, at, form));
                }
            }
            old.at = at;
            (old.walk, old.states, old.skin) = (walk, states, skin);
            old.life = life.or(old.life);
        }
        drop(library);
        self.gone(world, tick, player, &now);
    }

    /// Who was there in the tick before and is no longer.
    fn gone(&mut self, world: &World, tick: u64, player: Option<Entity>, figures: &BTreeSet<Entity>) {
        let mut next: BTreeMap<Entity, Thing> = BTreeMap::new();
        let is_seen = |one: Entity| {
            world.has::<Mesh>(one) || world.has::<Sprite>(one) || world.has::<Animator>(one) || figures.contains(&one)
        };
        let mut new: Vec<(Vec3, String)> = Vec::new();
        let known = std::mem::take(&mut self.known);
        for entity in world.entities() {
            if world.parent(entity).is_some() {
                continue;
            }
            self.known.insert(entity);
            let shown = is_seen(entity) || world.children(entity).iter().any(|one| is_seen(*one));
            if !known.contains(&entity) && !known.is_empty() {
                new.push((place(world, entity), world.label(entity)));
            }
            if !shown {
                continue;
            }
            let at = place(world, entity);
            let since = self.things.get(&entity).map_or(tick, |old| old.since);
            let figure = figures.contains(&entity);
            let name = match self.things.get(&entity) {
                Some(old) => old.name.clone(),
                None => world.label(entity),
            };
            if !figure && tick.is_multiple_of(30) {
                *self.kinds.entry(kind(&name).to_owned()).or_default() += 1;
            }
            let size = self.unit.max(0.01);
            // It may bob up and down, and somebody can put it somewhere else.
            let rest = match self.things.get(&entity) {
                Some(old) if (at - old.rest.1).length() < 0.35 * size => (tick, old.rest.1),
                Some(old) if (at - old.at).length() > 1e-3 * size => old.rest,
                _ => (tick, at),
            };
            next.insert(entity, Thing { name, at, since, figure, size, rest });
        }
        let old = std::mem::replace(&mut self.things, next);
        let before = old.len();
        let gone: Vec<(Entity, Thing)> = old.into_iter().filter(|(entity, _)| !world.contains(*entity)).collect();
        // Another level is no death: nearly everything goes, or whoever has gone is there again.
        let again = gone.iter().any(|(entity, thing)| {
            Some(*entity) != player
                && thing.figure
                && !thing.name.contains('#')
                && new.iter().any(|(_, name)| *name == thing.name)
        });
        if gone.len() > 2 && gone.len() * 2 > before || again && gone.len() > 2 {
            self.figures.retain(|entity, _| world.contains(*entity));
            return;
        }
        self.new.extend(new.iter().map(|(at, _)| (tick, *at)));
        let here = player.filter(|one| world.contains(*one)).map(|one| place(world, one));
        let eye = crate::rig::placed(world);
        // Whom nobody can see may be taken away at once. Outside of the picture there is still a shadow or a sound.
        let is_far = |at: Vec3| {
            let size = Vec2::new(1600., 900.);
            let inside = |at: Vec2| (-300. ..1900.).contains(&at.x) && (-300. ..1200.).contains(&at.y);
            eye.as_ref().is_some_and(|eye| !eye.project(at, size).is_some_and(inside))
        };
        for (entity, thing) in gone {
            let past = self.figures.remove(&entity);
            // Shots and sparks come and go.
            if tick - thing.since < 60 {
                continue;
            }
            let unit = thing.size;
            if thing.figure {
                let past_life = past.as_ref().is_some_and(|past| past.life.is_some());
                let died = past.as_ref().is_some_and(|past| past.dies > 0 && past.dies + 400 > tick);
                // Something else in its place: a body, a cloud, a prize.
                let replaced = new.iter().any(|(at, _)| (*at - thing.at).length() < 2.5 * unit);
                let named = |name: &str| !thing.name.contains('#') && name == thing.name;
                if new.iter().any(|(_, name)| named(name)) {
                    // Taken away and put somewhere else, as at a new start.
                    continue;
                }
                if !died && past.is_some_and(|past| past.life.is_some() || past.walk.is_some()) {
                    let kind = Kind::Death;
                    self.all.push(Happening {
                        tick,
                        kind,
                        who: entity,
                        name: thing.name,
                        at: thing.at,
                        shown: replaced || !past_life || is_far(thing.at),
                        from: None,
                    });
                }
            } else if here.is_some_and(|here| (here - thing.at).length() < 2.6 * unit) {
                let Thing { name, at, rest, .. } = thing;
                let kind = Kind::PickUp;
                self.all.push(Happening { tick, kind, who: entity, name, at, shown: true, from: Some(rest) });
            }
        }
    }

    /// The end: what was silent, what was stiff, and what a graph has that nobody ever sees.
    pub fn end<G: Game>(
        mut self,
        host: &Host<G>,
        player: &str,
        sources: &Sources,
        flaws: &mut Flaws,
        facts: &mut Facts,
    ) {
        let hears = |one: &Happening| {
            let when = |(tick, place): (u64, Vec3), before: u64| {
                self.heard.iter().any(|sound| {
                    let near = sound.at.is_none_or(|at| (at - place).length() < NEAR * self.unit.max(0.01));
                    let own = sound.by == Some(one.who);
                    let after = if one.kind == Kind::Strike && says(&sound.name, &STRIKE) { RAISES } else { AFTER };
                    sound.tick + before >= tick
                        && sound.tick <= tick + after
                        && (near || own)
                        && !sound.name.contains("step")
                })
            };
            when((one.tick, one.at), BEFORE) || one.from.is_some_and(|from| when(from, FLIES))
        };
        // By what happened and to which kind of thing.
        let mut groups: BTreeMap<(Kind, String), (Vec<&Happening>, usize)> = BTreeMap::new();
        for one in &self.all {
            let own = groups.entry((one.kind, kind(&one.name).to_owned())).or_default();
            own.1 += usize::from(!hears(one));
            own.0.push(one);
        }
        for ((what, _), (all, silent)) in &groups {
            let Some(first) = all.iter().find(|one| !hears(one)) else { continue };
            if silent * 3 < all.len() * 2 {
                continue;
            }
            let (words, weight, seek) = what.words();
            let own = first.name == player;
            let how = if all.len() == 1 { String::new() } else { format!(", {silent} of {} times", all.len()) };
            let fix = match what {
                Kind::Jump | Kind::Land => "give it `sounds = {}`, which has steps, jumps and landings".to_owned(),
                Kind::Strike => {
                    "name a sound for the event of its clip: `sounds.events = { swing = \"whoosh\" }`".into()
                }
                Kind::PickUp => "call `step.sound(\"coin\", place)` where it is taken away".into(),
                _ => "call `step.sound(NAME, place)` where that is decided".into(),
            };
            let flaw = Flaw::new(Topic::Sound, "silent", if own { weight } else { weight * 0.85 }, 0.9)
                .of(first.name.clone())
                .at(first.tick, None)
                .what(format!("`{}` {words}, and nothing is heard{how}", first.name))
                .fix(fix)
                .seek(format!("sound {seek}"));
            // One entity can be silent in several ways, and each has another cure.
            flaws.add(flaw);
        }
        for past in self.figures.values().filter(|past| past.steps.0 >= 90 && past.steps.1 == 0) {
            let own = past.name == player;
            // The sound of a step comes from the clip of a figure or a sprite sheet, and plain shapes have none.
            let feet = past.pose.is_some();
            let fix = if feet {
                "give it `sounds = {}`; what stands on wood or grass sounds like that with a `surface`"
            } else {
                "its shapes have no feet to be heard: with a figure or a `sprite` whose sheet has the event `footstep`, \
                 `sounds = {}` is enough. Until then call `step.sound(\"step\", place)` while it walks"
            };
            let flaw = Flaw::new(Topic::Sound, "silent steps", if own && feet { 0.45 } else { 0.2 }, 0.9)
                .of(past.name.clone())
                .what(format!(
                    "`{}` walks for {:.1} s without a sound of its steps",
                    past.name,
                    past.steps.0 as f64 / 60.
                ))
                .fix(fix)
                .seek(if feet { "sound step" } else { "hero" });
            flaws.add(flaw);
        }
        let seconds = self.ticks as f64 / 60.;
        match (self.music.is_empty(), self.ambience.is_empty()) {
            (true, true) => flaws.add(
                Flaw::new(Topic::Sound, "no music", 0.5, if seconds > 5. { 0.95 } else { 0.7 })
                    .what(format!(
                        "in {seconds:.0} s there is no music and nothing that sounds all the time, such as wind"
                    ))
                    .fix("give an entity of the scene `music.file`, and another one a `sound` that goes on")
                    .seek("music"),
            ),
            (true, false) => flaws.add(
                Flaw::new(Topic::Sound, "no music", 0.2, 0.7)
                    .what("there is no music, only what sounds all the time")
                    .fix("if the quiet is not meant, give an entity `music.file`, or call `step.music(NAME)`")
                    .seek("music"),
            ),
            _ => {}
        }
        self.animations(host, player, sources, flaws, facts);
        facts.sounds = std::mem::take(&mut self.names).into_iter().collect();
        facts.music = std::mem::take(&mut self.music).into_iter().collect();
        facts.states = std::mem::take(&mut self.states).into_iter().filter(|one| !one.is_empty()).collect();
        let mut figures: Vec<String> =
            self.figures.values().filter(|one| one.name != player).map(|one| kind(&one.name).to_owned()).collect();
        figures.sort();
        figures.dedup();
        facts.figures = figures;
        let mut kinds: Vec<(String, u64)> = std::mem::take(&mut self.kinds).into_iter().collect();
        kinds.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        facts.things = kinds.into_iter().map(|(name, _)| name).filter(|name| !name.contains('#')).take(8).collect();
        let mut told = BTreeSet::new();
        for one in &self.all {
            if told.insert((one.kind, kind(&one.name).to_owned())) && told.len() <= 8 {
                facts.moments.push((one.tick, format!("{} {}", one.name, one.kind.words().0)));
            }
        }
    }

    fn animations<G: Game>(
        &mut self,
        host: &Host<G>,
        player: &str,
        sources: &Sources,
        flaws: &mut Flaws,
        facts: &mut Facts,
    ) {
        let mut reacts: BTreeMap<String, bool> = BTreeMap::new();
        for one in self.all.iter().filter(|one| one.kind == Kind::Hurt) {
            *reacts.entry(kind(&one.name).to_owned()).or_default() |= self.shows(one);
        }
        for one in self.all.iter().filter(|one| !one.shown) {
            match one.kind {
                // For the player games draw something over the whole picture, and a question asks for it.
                Kind::Hurt if !reacts[kind(&one.name)] && one.name != player => flaws.add(
                    Flaw::new(Topic::Animation, "no reaction", 0.5, 0.8)
                        .of(one.name.clone())
                        .at(one.tick, None)
                        .what(format!("`{}` loses life, and nothing of that can be seen on it", one.name))
                        .fix("play `hurt` or call `animator.flinch`, and give it a `flash` for some ticks")
                        .seek("hit flash impact"),
                ),
                Kind::Death => flaws.add(
                    Flaw::new(Topic::Animation, "vanishes", 0.55, 0.8)
                        .of(one.name.clone())
                        .at(one.tick, None)
                        .what(format!("`{}` is gone from one tick to the next, without falling or an effect", one.name))
                        .fix("play a state such as `die`, and take it away seconds later, or leave an effect in its place"),
                ),
                _ => {}
            }
        }
        let Some(world) = host.session.world() else { return };
        let library = host.composer.library.figures();
        let mut graphs: BTreeSet<String> = BTreeSet::new();
        for (figure, walks) in figures(world) {
            let Some(animator) = world.get::<Animator>(figure) else { continue };
            let Some(graph) = library.graph(&animator.graph) else { continue };
            let has = |words: &[&str]| graph.states.keys().any(|state| says(state, words));
            let label = world.label(walks);
            let life = self.figures.get(&walks).is_some_and(|past| past.life.is_some());
            let ends = self.all.iter().any(|one| one.kind == Kind::Death && kind(&one.name) == kind(&label));
            if life && !ends {
                facts.alive.insert(kind(&label).to_owned());
            }
            if life && sources.has_code() {
                // The code can show it in many ways, so only a game without any of them is told.
                let hurt =
                    has(&HURT) || reacts.contains_key(kind(&label)) || sources.tells(&HURT) || sources.tells(&BLOW);
                let dies = has(&DIE) || ends || sources.tells(&DIE) || sources.tells(&END);
                let missing: Vec<&str> =
                    [("`hurt`", hurt), ("`die`", dies)].iter().filter(|(_, has)| !has).map(|(name, _)| *name).collect();
                if !missing.is_empty() {
                    let missing = missing.join(" and ");
                    flaws.add(
                        Flaw::new(Topic::Animation, "missing states", 0.45, 0.65)
                            .of(label.clone())
                            .what(format!(
                                "`{label}` has a life to lose, but its graph `{}` has no state for {missing}, and no line \
                                 of the game shows it in another way",
                                animator.graph,
                            ))
                            .fix("add the states with their clips, or use a graph that has them")
                            .seek("animation graph"),
                    );
                }
            }
            let file = sources.graph(&animator.graph);
            if file.is_empty() || !graphs.insert(animator.graph.clone()) || !sources.has_code() {
                continue;
            }
            // Nothing leads to it, and no line of the game names it.
            let mut dead: Vec<String> = Vec::new();
            for (name, _) in graph.states.iter().filter(|(name, _)| !self.states.contains(*name)) {
                let led = graph.transitions.iter().any(|one| one.to == *name)
                    || graph.states.values().any(|one| one.then == *name)
                    || graph.start == *name
                    || graph.layers.values().any(|one| one.start == *name)
                    || graph.start.is_empty() && graph.states.keys().next() == Some(name);
                if !led && sources.uses(name) == 0 {
                    dead.push(format!("`{name}`"));
                }
            }
            // A graph for many games has more than one of them needs.
            if !dead.is_empty() && dead.len() * 3 <= graph.states.len() {
                let mut flaw = Flaw::new(Topic::Animation, "never plays", 0.2, 0.85)
                    .of(label)
                    .what(format!("in the graph `{}` nothing leads to {}", animator.graph, dead.join(", ")))
                    .fix("add a transition, call `animator.play`, or delete the state");
                flaw.place = file;
                flaws.add(flaw);
            }
        }
    }

    /// Who slides without moving its legs, as soon as it is known.
    pub fn stiff_ones<G: Game>(&self, host: &Host<G>, flaws: &mut Flaws) {
        let Some(world) = host.session.world() else { return };
        for (entity, past) in &self.figures {
            if past.stiff.0 < GOES || past.stiff.1 < 0.5 * self.unit {
                continue;
            }
            let animated = world.get::<Animator>(*entity).is_some()
                || world.children(*entity).iter().any(|one| world.has::<Animator>(*one));
            let flat = world.has::<Transform2>(*entity);
            if !animated && !flat && !past.model {
                // Made of shapes, which is told already.
                continue;
            }
            let tick = past.pose.as_ref().map_or(0, |(tick, ..)| tick.saturating_sub(past.stiff.0));
            let (what, fix) = if animated || flat {
                (
                    format!("`{}` goes {:.1} m without moving its legs", past.name, past.stiff.1 / self.unit),
                    if flat {
                        "give it a `sprite_animation` with a clip for walking, and change `clip` when it goes"
                    } else {
                        "its graph needs a transition such as `speed > 0.1` to a clip for walking"
                    },
                )
            } else {
                (
                    format!("`{}` slides around like a statue: it has a model, but no `animator`", past.name),
                    "give it `animator = { model = \"NAME.glb\", graph = \"person\" }` in place of `mesh.model`",
                )
            };
            let flaw = Flaw::new(Topic::Animation, "stiff", 0.75, 0.9)
                .of(past.name.clone())
                .at(tick, None)
                .what(what)
                .fix(fix)
                .seek("animation walk");
            flaws.add(flaw);
        }
    }
}

fn number(item: &dyn agentengine_reflect::Reflect, field: &str) -> Option<f64> {
    let mut found = None;
    item.with_part(field, &mut |part| found = part.to_value().as_f64());
    found
}

/// What a flat figure shows: its image, the frame, and how it is bent.
fn picture(world: &World, entity: Entity) -> Option<String> {
    let mut all = String::new();
    let mut any = false;
    for one in world.children(entity).iter().copied().chain([entity]) {
        if let Some(sprite) = world.get::<Sprite>(one) {
            any = true;
            all += &format!("{} {:?} {:?} ", sprite.image, sprite.frame, sprite.region);
        }
        any |= matches!(world.get::<Mesh>(one), Some(Mesh::Model { .. }));
        if world.has::<Emitter>(one) {
            all += "particles ";
        }
        if let Some(place) = world.get::<Transform2>(one) {
            // Whatever squashes and stretches it is a movement too.
            all += &format!("{:.2} {:.2} ", place.scale.x.abs(), place.scale.y.abs());
            if one != entity {
                all += &format!("{:.1} {:.2} {:.2}", place.degrees, place.position.x, place.position.y);
            }
        }
    }
    any.then_some(all)
}
