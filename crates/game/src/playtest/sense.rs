//! What a bot sees of a state that it knows nothing about: small facts by their paths, such as `door/open` is true.
use super::{HashMap, HashSet};
use crate::base::Base;
use crate::game::Game;
use agentengine_reflect::{Kind, Reflect, Value, variant};
use agentengine_world::{Transform, Transform2, World};
use std::sync::{Arc, RwLock};

/// The value of a fact. Large numbers are only told apart by their size.
pub type Code = u32;
/// The number of a path in [`Paths`].
pub type Id = u32;

const NONE: Code = 0;
const SOME: Code = 1;
const NO: Code = 2;
const YES: Code = 3;
/// The first variant of an enum, or the lowest number.
const VARIANT: Code = 8;
/// Numbers up to this are told apart.
const EXACT: i64 = 64;
/// More instances of a component than this are only counted.
const FEW: usize = 8;
/// A game with more facts than this shows only the first.
const MOST: usize = 4096;
const DEEP: usize = 7;

/// All paths that were ever seen, shared by the bots.
#[derive(Clone, Default)]
pub struct Paths {
    ids: HashMap<String, Id>,
    pub names: Vec<String>,
    /// The names behind the codes of variants.
    pub variants: HashMap<Id, &'static [&'static str]>,
    /// The path of the world, with a `/`.
    pub world: String,
    /// Paths that say nothing about where the game is, such as the number of deaths.
    pub without: Vec<String>,
}
impl Paths {
    fn id(&mut self, path: &str) -> Option<Id> {
        if let Some(id) = self.ids.get(path) {
            return Some(*id);
        }
        if self.names.len() >= MOST || self.without.iter().any(|own| own == path) {
            return None;
        }
        let id = self.names.len() as Id;
        self.ids.insert(path.to_owned(), id);
        self.names.push(path.to_owned());
        Some(id)
    }
    /// Whether a fact says which part of the game this is: right in the state, and no number but that of a level.
    pub fn is_page(&self, id: Id, values: &HashSet<Code>) -> bool {
        let name = &self.names[id as usize];
        let level = ["level", "stage", "chapter", "room", "floor", "map", "area"].contains(&name.as_str());
        !name.contains('/') && (level || self.variants.contains_key(&id) || values.iter().all(|code| *code <= YES))
    }
    /// The name of a variant from its code.
    pub fn variant(&self, id: Id, code: Code) -> Option<&'static str> {
        self.variants.get(&id)?.get(code.checked_sub(VARIANT)? as usize).copied()
    }
}

/// What one state looks like.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub all: Vec<(Id, Code)>,
    /// A number that is none, by its path.
    pub bad: Option<String>,
    /// How many parts the state has. One that grows forever has ever more.
    pub size: usize,
}

/// The eyes of one bot.
pub struct Eyes {
    paths: Arc<RwLock<Paths>>,
    /// So that the lock is hardly ever asked.
    known: HashMap<String, Option<Id>>,
    told: HashSet<Id>,
    /// The components that the game has made itself.
    pub own: Vec<&'static str>,
    path: String,
}

/// The components of a game that are none of the engine.
pub fn own_components(base: &Base) -> Vec<&'static str> {
    base.types.names().filter(|name| !crate::brief::is_known(&base.types, name)).collect()
}

/// One part of the state. `None` if nothing is there.
pub fn get(item: &dyn Reflect, keys: &[&str]) -> Option<Value> {
    let Some((first, rest)) = keys.split_first() else { return Some(shown(item)) };
    let mut found = None;
    item.with_part(first, &mut |part| found = get(part, rest));
    found
}
/// The name of a variant without its fields.
/// The names of the entities with a component of the game, as numbers. What there is in masses is nothing that somebody
/// remembers one by one.
pub fn things(world: &World, own: &[&str], level: usize) -> Vec<u32> {
    let mut all: Vec<u32> = Vec::new();
    for own in own {
        let before = all.len();
        world.each_named(own, &mut |entity, _| {
            let name = world.name(entity).unwrap_or_default().bytes();
            let start = 0x811c_9dc5 ^ level as u32;
            all.push(name.fold(start, |all, byte| (all ^ u32::from(byte)).wrapping_mul(0x0100_0193)));
        });
        if all.len() - before > 96 {
            all.truncate(before);
        }
    }
    all.sort_unstable();
    all.dedup();
    all
}

fn shown(item: &dyn Reflect) -> Value {
    match variant(item) {
        Some(name) => name.into(),
        None => item.to_value(),
    }
}
fn code(value: &Value) -> Option<Code> {
    Some(match value {
        Value::Null => NONE,
        Value::Bool(on) => NO + Code::from(*on),
        Value::Number(n) => {
            let n = n.as_i64()?;
            if n.abs() <= EXACT {
                (n + EXACT) as Code + VARIANT
            } else if n.unsigned_abs() > 1 << 40 {
                // Bits of a random generator, and no amount.
                return None;
            } else {
                200 + n.unsigned_abs().ilog2() * 2 + Code::from(n < 0)
            }
        }
        _ => return None,
    })
}

impl Eyes {
    pub fn new(paths: Arc<RwLock<Paths>>, base: &Base) -> Self {
        Self {
            paths,
            known: HashMap::default(),
            told: HashSet::default(),
            own: own_components(base),
            path: String::new(),
        }
    }

    fn id(&mut self) -> Option<Id> {
        if let Some(id) = self.known.get(&self.path) {
            return *id;
        }
        let id = self.paths.write().ok()?.id(&self.path);
        self.known.insert(self.path.clone(), id);
        id
    }
    fn tell(&mut self, code: Code, facts: &mut Facts) {
        if let Some(id) = self.id() {
            facts.all.push((id, code));
        }
    }
    fn within(&mut self, key: &str, look: impl FnOnce(&mut Self)) {
        let length = self.path.len();
        if length > 0 {
            self.path.push('/');
        }
        self.path.push_str(key);
        look(self);
        self.path.truncate(length);
    }

    pub fn facts<G: Game>(&mut self, game: &G) -> Facts {
        let mut facts = Facts::default();
        self.path.clear();
        game.each_part(&mut |part| {
            if part.saved {
                self.within(part.key, |eyes| eyes.walk(part.item, 0, &mut facts));
            }
        });
        facts
    }

    fn walk(&mut self, item: &dyn Reflect, depth: usize, facts: &mut Facts) {
        if let Some(any) = item.as_any() {
            // The physics and its like follow from the rest.
            if let Some(world) = any.downcast_ref::<World>() {
                self.world(world, facts);
            }
            return;
        }
        facts.size += 1;
        if let Some(name) = variant(item) {
            let position = item.variants().iter().position(|own| *own == name);
            self.tell(position.map_or(NONE, |i| VARIANT + i as Code), facts);
            if let Some(id) = self.id()
                && self.told.insert(id)
                && let Ok(mut paths) = self.paths.write()
            {
                paths.variants.insert(id, item.variants());
            }
        }
        match item.part_kind() {
            Kind::Leaf => {
                if !item.variants().is_empty() {
                    return;
                }
                let value = item.to_value();
                if value == "nan" && facts.bad.is_none() {
                    facts.bad = Some(self.path.clone());
                }
                if let Some(code) = code(&value) {
                    self.tell(code, facts);
                } else if let Value::String(text) = &value {
                    // A name of a level, for example.
                    let hash = text.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
                    self.tell(hash | 1 << 31, facts);
                }
            }
            Kind::Object if depth < DEEP => {
                if item.variants().is_empty() {
                    self.tell(SOME, facts);
                }
                item.each_part(&mut |part| {
                    if part.saved {
                        self.within(part.key, |eyes| eyes.walk(part.item, depth + 1, facts));
                    }
                });
            }
            Kind::List if depth < DEEP => {
                let mut count = 0;
                item.each_part(&mut |part| {
                    if count < 16 {
                        self.within(part.key, |eyes| eyes.walk(part.item, depth + 1, facts));
                    } else {
                        facts.size += 1;
                    }
                    count += 1;
                });
                self.within("(count)", |eyes| eyes.tell(code(&Value::from(count)).unwrap_or(NONE), facts));
            }
            _ => {}
        }
    }

    fn world(&mut self, world: &World, facts: &mut Facts) {
        facts.size += world.len();
        if facts.bad.is_none() {
            let space = world.all::<Transform>().find(|(_, t)| !t.position.is_finite()).map(|(e, _)| (e, "transform"));
            let flat = world.all::<Transform2>().find(|(_, t)| !t.position.is_finite()).map(|(e, _)| (e, "transform2"));
            if let Some((entity, name)) = space.or(flat) {
                facts.bad = Some(format!("{}/{}/{name}/position", self.path, world.label(entity)));
            }
        }
        self.within("(count)", |eyes| eyes.tell(code(&Value::from(world.len())).unwrap_or(NONE), facts));
        for i in 0..self.own.len() {
            let name = self.own[i];
            // Whoever has no name is one of many, and another one each time.
            let (mut count, mut nameless) = (0, false);
            world.each_named(name, &mut |entity, _| {
                count += 1;
                nameless |= world.name(entity).is_none();
            });
            self.within("*", |eyes| {
                eyes.within(name, |eyes| {
                    eyes.within("(count)", |eyes| eyes.tell(code(&Value::from(count)).unwrap_or(NONE), facts));
                });
            });
            if count <= FEW && !nameless {
                world.each_named(name, &mut |entity, item| {
                    let label = world.label(entity);
                    self.within(&label, |eyes| eyes.within(name, |eyes| eyes.walk(item, 2, facts)));
                });
            } else {
                // How many of them are how.
                let mut sums: HashMap<String, i64> = HashMap::default();
                world.each_named(name, &mut |_, item| {
                    item.each_part(&mut |part| match part.item.to_value() {
                        Value::Bool(true) => *sums.entry(part.key.to_owned()).or_default() += 1,
                        Value::String(text) if !part.item.variants().is_empty() => {
                            *sums.entry(format!("{}={text}", part.key)).or_default() += 1;
                        }
                        _ => {}
                    });
                });
                let mut sums: Vec<_> = sums.into_iter().collect();
                sums.sort();
                for (key, sum) in sums {
                    self.within("*", |eyes| {
                        eyes.within(name, |eyes| {
                            eyes.within(&key, |eyes| eyes.tell(code(&sum.into()).unwrap_or(NONE), facts));
                        });
                    });
                }
            }
        }
    }
}
