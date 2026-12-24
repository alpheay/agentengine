use crate::{AnyComponent, Component, Entity, World};
use agentengine_reflect::{Reader, Shape, Shapes, Value, closest};
use std::any::TypeId;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub(crate) struct Type {
    pub id: TypeId,
    pub read: fn(&Value, &mut Reader) -> Option<AnyComponent>,
    set: fn(&mut World, Entity, &[&str], &Value, &mut Reader),
    shape: fn(&mut Shapes) -> Shape,
}

/// The component types that can be used by name: in scene files, in saves and by agents.
#[derive(Clone, Default)]
pub struct Types(BTreeMap<&'static str, Type>);

impl Types {
    pub fn new() -> Self {
        Self::default()
    }

    /// Panics if another type already has this name, or if it is `id` or `parent`, which every entity shows
    /// next to its components. `#[component(name = "...")]` gives a type another name.
    pub fn add<T: Component>(&mut self) -> &mut Self {
        let taken = ["id", "parent"].contains(&T::NAME);
        assert!(!taken, "a component cannot be called `{0}`: use `#[component(name = \"my_{0}\")]`", T::NAME);
        let id = TypeId::of::<T>();
        let set = |world: &mut World, entity: Entity, path: &[&str], value: &Value, reader: &mut Reader| {
            use crate::column::AnyColumn;
            world.make_column::<T>().set(entity.index, path, value, reader);
        };
        let read = |value: &Value, reader: &mut Reader| T::from_value(value, reader).map(AnyComponent::new);
        let old = self.0.insert(T::NAME, Type { id, read, set, shape: T::describe });
        assert!(old.is_none_or(|old| old.id == id), "two component types are called `{}`", T::NAME);
        self
    }
    pub(crate) fn get(&self, name: &str) -> Option<&Type> {
        self.0.get(name)
    }
    /// What to do about a name that does not exist.
    pub(crate) fn advice(&self, name: &str) -> String {
        match closest(name, self.names()) {
            advice if advice.starts_with("did") => advice,
            advice => format!("{advice}; a new one has to be added to the `Types` of the game"),
        }
    }
    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.0.keys().copied()
    }
    pub fn contains(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }
    /// The type of one component.
    pub fn shape(&self, name: &str, shapes: &mut Shapes) -> Option<Shape> {
        Some((self.get(name)?.shape)(shapes))
    }
    /// The type of every component, by its name.
    pub fn shapes(&self, shapes: &mut Shapes) -> BTreeMap<&'static str, Shape> {
        self.0.iter().map(|(name, kind)| (*name, (kind.shape)(shapes))).collect()
    }
}

impl World {
    /// Change a component by name, or give the entity one that it does not have. `null` removes it.
    pub fn set_component(&mut self, entity: Entity, name: &str, path: &[&str], value: &Value, reader: &mut Reader) {
        if !self.contains(entity) {
            return reader.problem("the entity does not exist", "");
        }
        match self.types.0.get(name).copied() {
            Some(kind) => reader.within(name, |reader| (kind.set)(self, entity, path, value, reader)),
            None if reader.is_strict() => {
                reader.problem(format!("there is no component `{name}`"), self.types.advice(name));
            }
            None => reader.note(format!("there is no component `{name}`")),
        }
    }
}
