use agentengine_reflect::{Key, Reader, Reflect, Shape, Shapes, StateHash, Value};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Mutex, PoisonError};

/// The handle of an entity. It never refers to a later entity in the same place.
/// As text it is `12v3`: the place, and how many were there before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Entity {
    pub(crate) index: u32,
    pub(crate) generation: u32,
}

impl Entity {
    /// A small number for tables beside the world. A later entity can get it again.
    pub fn index(self) -> usize {
        self.index as usize
    }
    /// Both numbers in one, for the user data of other libraries.
    pub fn to_bits(self) -> u64 {
        u64::from(self.generation) << 32 | u64::from(self.index)
    }
    pub fn from_bits(bits: u64) -> Self {
        Self { index: bits as u32, generation: (bits >> 32) as u32 }
    }
}

impl fmt::Display for Entity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}v{}", self.index, self.generation)
    }
}

impl Key for Entity {
    fn text(&self) -> String {
        self.to_string()
    }
    fn parse(text: &str) -> Option<Self> {
        let (index, generation) = text.split_once('v')?;
        Some(Self { index: index.parse().ok()?, generation: generation.parse().ok()? })
    }
    fn read(text: &str, reader: &Reader) -> Option<Self> {
        if let Some(later) = reader.context::<Later>() {
            return Some(later.handle(text));
        }
        let named = reader.context::<Names>().and_then(|names| names.0.get(text).copied());
        named.or_else(|| Self::parse(text))
    }
}

/// Where a scene is loaded, a name can stand for an entity: see [`Names`].
impl Reflect for Entity {
    fn to_value(&self) -> Value {
        self.to_string().into()
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.word(self.to_bits());
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        if !path.is_empty() {
            return reader.problem("an entity handle has no parts", "look for the entity itself in the world");
        }
        if let Some(new) = Self::from_value(value, reader) {
            *self = new;
        }
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let read = value.as_str().and_then(|text| Self::read(text, reader));
        if read.is_none() {
            reader.expected("an entity: its name, or its id such as \"12v0\"", value);
        }
        read
    }
    fn copy_state(&self, _: &mut Reader) -> Option<Self> {
        Some(*self)
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Handle("Entity")
    }
}

/// Entities by the names that a file uses for them. Give it to the `Reader`.
#[derive(Clone, Debug, Default)]
pub struct Names(pub std::collections::BTreeMap<String, Entity>);

/// For files that are read before their entities exist: every name is taken, and stands for a
/// handle that no world gives out. Give it to the `Reader`, and put the entities in later.
#[derive(Debug, Default)]
pub struct Later(Mutex<Known>);

#[derive(Debug, Default)]
struct Known {
    names: Vec<String>,
    /// Only looked into, so its order does not matter.
    places: HashMap<String, u32>,
    asked: u64,
}

impl Later {
    const GENERATION: u32 = u32::MAX;

    /// The handle for a name, always the same one.
    pub fn handle(&self, name: &str) -> Entity {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        known.asked += 1;
        let index = known.places.get(name).copied().unwrap_or_else(|| {
            let index = known.names.len() as u32;
            known.names.push(name.to_owned());
            known.places.insert(name.to_owned(), index);
            index
        });
        Entity { index, generation: Self::GENERATION }
    }
    /// How often a name was read. If it stays the same, there was none in what was read meanwhile.
    pub fn count(&self) -> u64 {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).asked
    }
    /// What a handle stands for. `None` for that of a real entity.
    pub fn name(&self, handle: Entity) -> Option<String> {
        let known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        known.names.get(handle.index as usize).filter(|_| handle.generation == Self::GENERATION).cloned()
    }
}
