//! What is the same in space and in the plane.
use agentengine_reflect::{Reader, Reflect, Shape, Shapes, StateHash, Value};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How a body moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect, Serialize, Deserialize)]
pub enum BodyKind {
    /// By gravity, pushes and what it hits.
    #[default]
    Dynamic,
    /// By the game: change its transform, or give it a velocity. It pushes others and nothing
    /// stops it. For doors, lifts and moving platforms.
    Kinematic,
    /// Not at all.
    Fixed,
}

/// Drives a hinge or a slider.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Serialize, Deserialize)]
pub struct Motor {
    /// Degrees or metres per second.
    #[reflect(default = 0.0)]
    pub speed: f32,
    /// Go to this angle in degrees, or this place in metres, and stay there. `speed` is then
    /// the fastest that it goes, and 0 means as fast as it can.
    #[reflect(default)]
    pub target: Option<f32>,
    /// The largest torque in newton metres, or force in newtons.
    #[reflect(default = 1000.0, min = 0)]
    pub strength: f32,
}

impl Motor {
    pub fn speed(speed: f32) -> Self {
        Self { speed, target: None, strength: 1000. }
    }
    pub fn to(target: f32) -> Self {
        Self { speed: 0., target: Some(target), strength: 1000. }
    }
}

/// Something that the physics could not do as it was asked.
#[derive(Clone, Debug, PartialEq, Reflect, Serialize, Deserialize)]
pub struct Problem {
    /// The name of the entity, or `#` and its place.
    pub entity: String,
    pub cause: String,
    pub fix: String,
}

/// A set of collision layers. In files: `"all"`, `"none"`, `"player"`, `["player", "crate"]`,
/// `"!debris"` for all but one, or a number with one bit for each layer.
///
/// A name is a layer as soon as somebody uses it. There can be 32.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Layers {
    All,
    None,
    Bits(u32),
    /// Those with a `!` are taken away: from the others, or from all if there are no others.
    Names(Vec<String>),
}

impl From<&str> for Layers {
    fn from(name: &str) -> Self {
        [name].into()
    }
}
impl From<u32> for Layers {
    fn from(bits: u32) -> Self {
        Self::Bits(bits)
    }
}
impl<const N: usize> From<[&str; N]> for Layers {
    fn from(names: [&str; N]) -> Self {
        Self::of(names.into_iter().map(str::to_owned).collect())
    }
}
impl From<Vec<String>> for Layers {
    fn from(names: Vec<String>) -> Self {
        Self::of(names)
    }
}

impl Layers {
    fn of(names: Vec<String>) -> Self {
        match names.as_slice() {
            [] => Self::None,
            [one] if one == "all" => Self::All,
            [one] if one == "none" => Self::None,
            _ => Self::Names(names),
        }
    }
}

impl Reflect for Layers {
    fn to_value(&self) -> Value {
        match self {
            Self::All => "all".into(),
            Self::None => "none".into(),
            Self::Bits(bits) => (*bits).into(),
            Self::Names(names) if names.len() == 1 => names[0].clone().into(),
            Self::Names(names) => names.clone().into(),
        }
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        match self {
            Self::All => hash.word(1),
            Self::None => hash.word(2),
            Self::Bits(bits) => hash.word(3 | u64::from(*bits) << 8),
            // As they come back from a save.
            Self::Names(names) => match Self::of(names.clone()) {
                Self::Names(names) => names.hash_state(hash),
                other => other.hash_state(hash),
            },
        }
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        if !path.is_empty() {
            return reader.problem("layers have no parts", "set all of them, such as [\"player\", \"crate\"]");
        }
        if let Some(new) = Self::from_value(value, reader) {
            *self = new;
        }
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let bits = value.as_u64().and_then(|bits| u32::try_from(bits).ok()).map(Self::Bits);
        let name = || value.as_str().map(Self::from);
        let names = || value.as_array()?.iter().map(|v| v.as_str().map(str::to_owned)).collect::<Option<_>>();
        let read = bits.or_else(name).or_else(|| names().map(Self::of));
        if read.is_none() {
            reader.expected("layers: \"all\", \"none\", a name, a list of names or 32 bits", value);
        }
        read
    }
    fn copy_state(&self, _: &mut Reader) -> Option<Self> {
        Some(self.clone())
    }
    fn when_absent(_: bool) -> Option<Self> {
        None
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Any
    }
}

/// Which bit a name has. In the order in which names were first used.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct LayerTable {
    pub names: Vec<String>,
    /// Those that a collider has been on.
    pub used: u32,
}

impl LayerTable {
    fn bit(&self, name: &str) -> Option<u32> {
        self.names.iter().position(|known| known == name).map(|place| 1 << place)
    }
    /// The bits. A name that no collider has mentioned stands for nothing.
    pub fn bits(&self, layers: &Layers) -> u32 {
        let names = match layers {
            Layers::All => return u32::MAX,
            Layers::None => return 0,
            Layers::Bits(bits) => return *bits,
            Layers::Names(names) if names.is_empty() => return 0,
            Layers::Names(names) => names,
        };
        let some = |name: &str| if name == "all" { u32::MAX } else { self.bit(name).unwrap_or(0) };
        let (mut with, mut without, mut only_without) = (0, 0, true);
        for name in names {
            match name.strip_prefix('!') {
                Some(name) => without |= some(name),
                None => {
                    with |= some(name);
                    only_without = false;
                }
            }
        }
        (if only_without { u32::MAX } else { with }) & !without
    }
    /// The bits, with a new one for each new name. The error is the first name without a place.
    pub fn learn(&mut self, layers: &Layers) -> Result<u32, String> {
        if let Layers::Names(names) = layers {
            for name in names.iter().map(|name| name.trim_start_matches('!')) {
                if name != "all" && self.bit(name).is_none() {
                    if self.names.len() == 32 {
                        return Err(name.to_owned());
                    }
                    self.names.push(name.to_owned());
                }
            }
        }
        Ok(self.bits(layers))
    }
    /// Names that only occur where somebody asks for them. Most likely they are misspelled.
    pub fn unused(&self) -> impl Iterator<Item = &str> {
        self.names.iter().enumerate().filter(|(i, _)| self.used & 1 << i == 0).map(|(_, name)| name.as_str())
    }
}

/// The points and triangles of a model, for [`Shape::Model`](crate::Shape::Model).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Model<P> {
    pub points: Vec<P>,
    pub triangles: Vec<[u32; 3]>,
    pub hash: u64,
}
pub(crate) type Models<P> = BTreeMap<String, Model<P>>;

/// For `#[serde(with = "entity")]`.
pub(crate) mod entity {
    use agentengine_world::Entity;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(entity: &Option<Entity>, to: S) -> Result<S::Ok, S::Error> {
        entity.map(Entity::to_bits).serialize(to)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Entity>, D::Error> {
        Ok(Option::deserialize(from)?.map(Entity::from_bits))
    }
}

/// Why a shape cannot be made, and what to do.
pub(crate) type Refusal = (String, String);

pub(crate) fn refuse<T>(cause: impl Into<String>, fix: impl Into<String>) -> Result<T, Refusal> {
    Err((cause.into(), fix.into()))
}

/// No size and no place is meant to be larger. An inertia multiplies five lengths, and beyond this it would be
/// no number any more, on which Rapier can panic.
pub(crate) const LARGEST: f32 = 1e7;

/// A length that must be more than nothing.
pub(crate) fn positive(what: &str, value: f32) -> Result<f32, Refusal> {
    if value > 0. && value <= LARGEST {
        return Ok(value);
    }
    refuse(format!("the {what} of the shape is {value}"), format!("give it a {what} above 0 and up to {LARGEST}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_reflect::{json, parse, state_hash as hash};

    #[test]
    fn layers_by_name_and_by_bits() {
        let mut table = LayerTable::default();
        let read = |value: Value| parse::<Layers>(&value).unwrap();
        assert_eq!(table.learn(&read(json!(["player", "crate"]))), Ok(0b11));
        assert_eq!(table.learn(&read(json!("!crate"))), Ok(!0b10));
        assert_eq!(table.learn(&read(json!(["all", "!player"]))), Ok(!0b01));
        assert_eq!(table.learn(&read(json!(["debris", "crate", "!crate"]))), Ok(0b100));
        assert_eq!((table.bits(&Layers::from("nobody")), table.bits(&read(json!(6)))), (0, 6));
        for text in [json!("all"), json!("none"), json!("a"), json!(["a", "!b"]), json!(7)] {
            assert_eq!(read(text.clone()).to_save(), text);
        }
        // However it is written in Rust, it means and hashes the same after a save.
        for names in [vec![], vec!["all"], vec!["none"], vec!["b", "a", "b"]] {
            let layers = Layers::Names(names.into_iter().map(String::from).collect());
            let saved = parse::<Layers>(&layers.to_save()).unwrap();
            assert_eq!((table.bits(&layers), hash(&layers)), (table.bits(&saved), hash(&saved)), "{layers:?}");
        }
        assert!(parse::<Layers>(&json!({"a": 1})).is_err());
        for name in 3..32 {
            table.learn(&Layers::from(format!("{name}").as_str())).unwrap();
        }
        assert_eq!(table.learn(&Layers::from("one-too-many")), Err("one-too-many".to_owned()));
    }
}
