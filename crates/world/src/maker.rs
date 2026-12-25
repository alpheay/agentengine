//! Components that stand for several entities.
use agentengine_reflect::{Component, Value};

/// A component that brings parts: a plan of rooms brings its walls and doors, a fence its posts.
///
/// Scene files, prefabs and `spawn` ask for them when they make the entity, and treat them as if they stood below
/// `parts` in the file. So a check finds the mistakes in them, a changed file changes what lives, and a scene can say
/// more about one of them: `parts.door-1.light = {}`. A component that a program inserts or changes makes nothing.
///
/// Add it with [`Types::add_maker`](crate::Types::add_maker). The same component has to make the same parts at all times.
pub trait Maker: Component {
    fn make(&self, parts: &mut Parts);
}

/// The parts that a [`Maker`] wants, and what is wrong with its fields.
#[derive(Clone, Debug, Default)]
pub struct Parts {
    pub list: Vec<Part>,
    pub mistakes: Vec<Mistake>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    /// What a scene file would say of it, such as `json!({"prefab": "wall", "at": [0, 0, 3]})`.
    pub table: Value,
    /// The field that has asked for it. Mistakes in the table are told there.
    pub spot: Spot,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mistake {
    pub spot: Spot,
    pub cause: String,
    pub fix: String,
}

/// A place in the component, so that a mistake is told with its line and column in the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spot {
    /// Such as `legend/s`. Empty for the whole component.
    pub path: String,
    /// The line and the letter in a field with text, both from 0.
    pub letter: Option<(usize, usize)>,
}

impl Spot {
    /// A letter in a field with text. Lines and letters count from 0.
    pub fn letter(path: impl Into<String>, line: usize, letter: usize) -> Self {
        Self { path: path.into(), letter: Some((line, letter)) }
    }
}
impl From<&str> for Spot {
    fn from(path: &str) -> Self {
        Self { path: path.into(), letter: None }
    }
}
impl From<String> for Spot {
    fn from(path: String) -> Self {
        Self { path, letter: None }
    }
}

impl Parts {
    /// One more, as `parts.NAME = { .. }` would say it.
    pub fn add(&mut self, name: impl Into<String>, table: Value, spot: impl Into<Spot>) {
        self.list.push(Part { name: name.into(), table, spot: spot.into() });
    }
    /// Something is wrong. The file is refused with all mistakes at once, so go on looking.
    pub fn mistake(&mut self, spot: impl Into<Spot>, cause: impl Into<String>, fix: impl Into<String>) {
        self.mistakes.push(Mistake { spot: spot.into(), cause: cause.into(), fix: fix.into() });
    }
}
