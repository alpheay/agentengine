#![doc = include_str!("../README.md")]
extern crate self as agentengine_reflect;

mod also;
mod copy;
mod diff;
mod fields;
mod implement;
mod look;
mod reader;
mod roles;
mod shape;

pub use agentengine_core::closest;
pub use agentengine_reflect_derive::{Component, Key, Reflect};
pub use agentengine_sim::StateHash;
pub use also::Also;
pub use copy::copy_with;
pub use diff::{Change, brief, diff};
pub use fields::{Group, same_name, whole};
#[doc(hidden)]
pub use fields::{hash_added, says_something};
pub use look::{find, fits, meant, outline, state_hash, variant, write, write_value};
pub use reader::{Problem, Reader, exact};
pub use roles::{LeftOut, Marked};
pub use serde_json::{self, Map, Value, json};
pub use shape::{FieldShape, Shape, Shapes, TypeKind, TypeShape, VariantShape};

use agentengine_core::{Color, Fault, Result, Vec3};

/// How a value looks from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Shown as a whole. It can still have parts, like the `x` of a vector.
    Leaf,
    /// Parts with names.
    Object,
    /// Parts with numbers.
    List,
}

/// One part of a value.
#[derive(Clone, Copy)]
pub struct Part<'a> {
    pub key: &'a str,
    pub item: &'a dyn Reflect,
    /// Belongs to the state: it is hashed and saved. `transient` fields do not.
    pub saved: bool,
}

/// State that can be read, changed, hashed, saved and described by the names of its parts.
///
/// Derive it. The methods without a default are what a hand-written implementation needs.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be seen by agents, saved or hashed",
    label = "needs `Reflect`",
    note = "derive it with `#[derive(Reflect)]`, or leave the field out of the state with `#[reflect(skip)]`",
    note = "a `HashMap` or `HashSet` has another order in every run: use `BTreeMap` or `BTreeSet`"
)]
pub trait Reflect: Send + Sync {
    fn part_kind(&self) -> Kind {
        Kind::Leaf
    }

    /// As JSON, for people and agents.
    fn to_value(&self) -> Value {
        whole(self, false)
    }

    /// As JSON from which [`from_value`](Self::from_value) makes exactly the same state again.
    fn to_save(&self) -> Value {
        whole(self, true)
    }

    /// Everything that can influence a later step.
    fn hash_state(&self, hash: &mut StateHash) {
        self.each_part(&mut |part| {
            if part.saved {
                part.item.hash_state(hash)
            }
        });
    }

    /// Visit every part, always in the same order.
    fn each_part(&self, _visit: &mut dyn FnMut(Part<'_>)) {}

    /// The names of all variants if this is an enum, also when it is an `Option` without one. Otherwise nothing.
    fn variants(&self) -> &'static [&'static str] {
        &[]
    }

    /// The same for the type.
    fn variant_names() -> &'static [&'static str]
    where
        Self: Sized,
    {
        &[]
    }

    /// Visit the part with this key. `false` if there is none.
    fn with_part(&self, key: &str, visit: &mut dyn FnMut(&dyn Reflect)) -> bool {
        let mut found = false;
        self.each_part(&mut |part| {
            if !found && part.key == key {
                found = true;
                visit(part.item);
            }
        });
        found
    }

    /// The other name of a field that can be written in two ways, see [`Also`]: `lens` for `fov`, and `fov` for `lens`.
    fn other_name(&self, _key: &str) -> Option<&'static str> {
        None
    }

    /// Lines in the world that show this part over a picture: the shapes of a physics, the ways of a
    /// navigation. `overlay` is the name that somebody has asked for. In a flat world Z is 0.
    fn overlay_lines(&self, _overlay: &str, _line: &mut dyn FnMut(Vec3, Vec3, Color)) {}

    /// The value itself, for code that has only a state and looks for a part that it knows: the camera finds the
    /// physics of a game this way. Whoever says it here is asked for no parts then.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }

    /// What stands between two places, for somebody who shows or plays the state and does not know its physics: is a
    /// sound behind a wall? In a flat world Z is 0, and only the physics of that kind of world answers.
    fn wall_between(&self, _from: Vec3, _to: Vec3, _flat: bool) -> Option<Wall> {
        None
    }

    /// Change what is at `path`, or this value itself when the path is empty. An object
    /// changes only the fields that it names. Problems go to the reader.
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader);

    /// Make a new one. `None` after a problem, which goes to the reader.
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self>
    where
        Self: Sized;

    /// The same once more, exactly as [`to_save`](Self::to_save) and [`from_value`](Self::from_value) would give it, but
    /// without the way through values. So a field with `skip` or `transient` begins anew, and nothing that such a field
    /// shares with others, such as an `Arc<Mutex<..>>`, leads from the copy back to the original.
    ///
    /// Without an implementation of its own it goes that way. If everything in a type is saved, `Some(self.clone())` is
    /// all that it needs.
    fn copy_state(&self, reader: &mut Reader) -> Option<Self>
    where
        Self: Sized,
    {
        Self::from_value(&self.to_save(), reader)
    }

    /// What a field of this type is when a file does not mention it. With `strict`, for files
    /// that people write, only what is empty by nature. Otherwise, for saves, also zero.
    fn when_absent(_strict: bool) -> Option<Self>
    where
        Self: Sized,
    {
        None
    }

    /// The type, for documentation and for checking input. Named types go to `shapes`.
    fn describe(shapes: &mut Shapes) -> Shape
    where
        Self: Sized;
}

/// What [`Reflect::wall_between`] has found on a line. Something that an end of the line is in counts only if nothing
/// else is in between, and then the distance to it is 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    /// Whose it is, as the bits of the entity: the first one, seen from the beginning.
    pub entity: u64,
    /// How far it is to the first wall from the beginning, and to the last one from the end.
    pub near: f32,
    pub far: f32,
    /// How long a metre is in this world.
    pub unit: f32,
}
impl Wall {
    /// Whether it stands between the two, with both of them outside of it. A lamp that is a little inside of a wall is not
    /// behind it.
    pub fn parts(&self) -> bool {
        self.near > 0. && self.far > 0.
    }
}

/// State that entities of a world can carry, under a name of its own.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a component",
    label = "needs `Component`",
    note = "derive it with `#[derive(Clone, Reflect, Component)]`"
)]
pub trait Component: Reflect + Clone + 'static {
    /// The name in paths and scene files, such as `health`.
    const NAME: &'static str;
    /// Its comment, for one that is nothing but a text or a number and so has no type of its own to describe.
    const ABOUT: &'static str = "";
}

/// The key of a map, as text without `/` and `*`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the key of a reflected map",
    note = "use a number or a `String`, or derive `Key` for an enum without data"
)]
pub trait Key: Ord + Clone + Send + Sync {
    fn text(&self) -> String;
    fn parse(text: &str) -> Option<Self>;
    /// Like [`parse`](Self::parse), for a key that means something else in a file, such as the
    /// name of an entity. The reader knows it from its context.
    fn read(text: &str, _reader: &Reader) -> Option<Self> {
        Self::parse(text)
    }
}

/// For the `default` of a field: `"a"` becomes a `String`.
#[doc(hidden)]
pub fn given<T>(value: impl Given<T>) -> T {
    value.give()
}

#[doc(hidden)]
pub trait Given<T> {
    fn give(self) -> T;
}
impl<T> Given<T> for T {
    fn give(self) -> T {
        self
    }
}
impl Given<String> for &str {
    fn give(self) -> String {
        self.to_owned()
    }
}

/// The state as bytes. Read it with [`load`], also after the types have changed.
pub fn save(state: &impl Reflect) -> Vec<u8> {
    state.to_save().to_string().into_bytes()
}

/// State from the bytes of [`save`]. A field that is new since then gets its default, and one
/// that is gone is listed in the notes.
pub fn load<T: Reflect>(bytes: &[u8]) -> Result<(T, Vec<String>)> {
    load_with(bytes, Reader::tolerant())
}

/// Like [`load`], with a reader that knows more, for example the components of a world.
pub fn load_with<T: Reflect>(bytes: &[u8], reader: Reader) -> Result<(T, Vec<String>)> {
    let value = serde_json::from_slice(bytes)
        .map_err(|e| Fault::new(format!("the saved state is damaged: {e}")).fix("start without it"))?;
    finish(&value, reader)
}
fn finish<T: Reflect>(value: &Value, mut reader: Reader) -> Result<(T, Vec<String>)> {
    let state = T::from_value(value, &mut reader);
    let notes = reader.notes().to_vec();
    reader.finish()?;
    state.map(|state| (state, notes)).ok_or_else(|| Fault::new("the saved state does not fit this game"))
}

/// State from JSON that somebody has written: every unknown or missing field is a problem.
pub fn parse<T: Reflect>(value: &Value) -> Result<T> {
    let mut reader = Reader::strict();
    let state = T::from_value(value, &mut reader);
    reader.finish()?;
    state.ok_or_else(|| Fault::new("the value does not fit"))
}
