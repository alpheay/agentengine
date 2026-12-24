use agentengine_reflect::{Key, Reader, Reflect, Shape, Shapes, StateHash, Value};
use std::fmt;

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
        let text = value.as_str().unwrap_or_default();
        let named = reader.context::<Names>().and_then(|names| names.0.get(text).copied());
        let read = named.or_else(|| Self::parse(text));
        if read.is_none() {
            reader.expected("an entity: its name, or its id such as \"12v0\"", value);
        }
        read
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Text
    }
}

/// Entities by the names that a file uses for them. Give it to the `Reader`.
#[derive(Clone, Debug, Default)]
pub struct Names(pub std::collections::BTreeMap<String, Entity>);
