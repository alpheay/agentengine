use crate::files::Shelf;
use crate::{AnyComponent, Component, Entity, Maker, Parts, World};
use agentengine_reflect::{Reader, Shape, Shapes, TypeKind, Value, closest};
use std::any::TypeId;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub(crate) struct Type {
    pub id: TypeId,
    /// Where it is in the code.
    path: &'static str,
    pub read: fn(&Value, &mut Reader) -> Option<AnyComponent>,
    set: fn(&mut World, Entity, &[&str], &Value, &mut Reader),
    shape: fn(&mut Shapes) -> Shape,
    about: &'static str,
    /// Another type can take the name.
    yields: bool,
    make: Option<fn(&AnyComponent, &mut Parts)>,
}

/// The component types that can be used by name: in scene files, in saves and by agents.
#[derive(Clone, Default)]
pub struct Types {
    parts: BTreeMap<&'static str, Type>,
    /// Names of components whose place another type has taken, with where both are in the code.
    taken: BTreeMap<&'static str, [&'static str; 2]>,
    /// By their folder, see [`files`](Self::files).
    pub(crate) shelves: BTreeMap<&'static str, Shelf>,
}

impl Types {
    pub fn new() -> Self {
        Self::default()
    }

    /// Panics if another type already has this name, or if it is `id` or `parent`, which every entity shows
    /// next to its components. `#[component(name = "...")]` gives a type another name.
    pub fn add<T: Component>(&mut self) -> &mut Self {
        let id = TypeId::of::<T>();
        let old = self.parts.insert(T::NAME, Self::kind::<T>());
        if let Some(old) = old.filter(|old| old.id != id && old.yields) {
            self.taken.insert(T::NAME, [old.path, std::any::type_name::<T>()]);
        }
        if let Some(old) = old.filter(|old| old.id != id && !old.yields) {
            let (name, own) = (T::NAME, std::any::type_name::<T>());
            panic!(
                "two component types are called `{name}`: {} and {own}. `#[component(name = \"..\")]` gives one of them \
                 another name",
                old.path
            );
        }
        // A world adds what is inserted once more.
        let make = old.filter(|old| old.id == id).and_then(|old| old.make);
        self.parts.entry(T::NAME).and_modify(|kind| kind.make = make);
        self
    }

    /// Like [`add`](Self::add), but another type with this name takes its place, no matter which of them comes first.
    /// For what a library brings in a later version: a program that had a component of this name goes on with its own.
    pub fn offer<T: Component>(&mut self) -> &mut Self {
        let kind = self.parts.entry(T::NAME).or_insert(Type { yields: true, ..Self::kind::<T>() });
        if kind.id != TypeId::of::<T>() {
            self.taken.insert(T::NAME, [std::any::type_name::<T>(), kind.path]);
        }
        self
    }
    /// The components that were [offered](Self::offer) and are not there, because another type has their name: the name,
    /// the type that is missing and the one that has taken its place.
    pub fn taken(&self) -> impl Iterator<Item = (&'static str, [&'static str; 2])> + '_ {
        self.taken.iter().map(|(name, types)| (*name, *types))
    }

    /// Like [`add`](Self::add), for a component that brings parts.
    pub fn add_maker<T: Maker>(&mut self) -> &mut Self {
        self.add::<T>();
        let make = |component: &AnyComponent, parts: &mut Parts| {
            component.get::<T>().into_iter().for_each(|maker| maker.make(parts));
        };
        self.parts.entry(T::NAME).and_modify(|kind| kind.make = Some(make));
        self
    }
    /// The parts that a component brings. `None` if its type is no [`Maker`].
    pub fn parts(&self, component: &AnyComponent) -> Option<Parts> {
        let make = self.get(component.name())?.make?;
        let mut parts = Parts::default();
        make(component, &mut parts);
        Some(parts)
    }
    /// The names of all that are a [`Maker`].
    pub fn makers(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.parts.iter().filter(|(_, kind)| kind.make.is_some()).map(|(name, _)| *name)
    }

    fn kind<T: Component>() -> Type {
        let taken = ["id", "parent"].contains(&T::NAME);
        assert!(!taken, "a component cannot be called `{0}`: use `#[component(name = \"my_{0}\")]`", T::NAME);
        let set = |world: &mut World, entity: Entity, path: &[&str], value: &Value, reader: &mut Reader| {
            use crate::column::AnyColumn;
            world.make_column::<T>().set(entity.index, path, value, reader);
        };
        let read = |value: &Value, reader: &mut Reader| T::from_value(value, reader).map(AnyComponent::new);
        Type {
            id: TypeId::of::<T>(),
            path: std::any::type_name::<T>(),
            read,
            set,
            shape: T::describe,
            about: T::ABOUT,
            yields: false,
            make: None,
        }
    }
    /// Whether both know the same type by this name.
    pub fn agree(&self, other: &Self, name: &str) -> bool {
        self.get(name).zip(other.get(name)).is_some_and(|(one, other)| one.id == other.id)
    }
    pub(crate) fn get(&self, name: &str) -> Option<&Type> {
        self.parts.get(name)
    }
    /// Advice for a name that is no field of `component`, but one of another: somebody has put it into the wrong one. `own`
    /// is the advice without that. It stays if nobody has such a field, or too many do, and it comes first for a slip.
    pub fn elsewhere(&self, component: &str, field: &str, value: &str, own: String) -> String {
        let mut shapes = Shapes::default();
        let types = self.shapes(&mut shapes);
        let has = |shape: &Shape| match shape {
            Shape::Named(name) => shapes.get(name).is_some_and(|shape| match &shape.kind {
                TypeKind::Struct { fields, .. } => fields.iter().any(|one| one.name == field),
                TypeKind::Enum { .. } => false,
            }),
            _ => false,
        };
        // Where an entity comes from is written by nobody.
        let owners = types.iter().filter(|(name, shape)| ![component, "origin"].contains(*name) && has(shape));
        let owners: Vec<&str> = owners.map(|(name, _)| *name).take(4).collect();
        let Some(first) = owners.first().filter(|_| owners.len() < 4) else { return own };
        let all = owners.join(" and ");
        let near = own.strip_prefix("did you mean `").and_then(|rest| rest.split('`').next());
        let write = format!("it is a field of {all}: write `{first} = {{ {field} = {value} }}`");
        match near {
            Some(near) if is_slip(field, near) => format!("{own} `{field}` is a field of {all}"),
            Some(near) => format!("{write}. Or did you mean `{near}`?"),
            None => write,
        }
    }
    /// What to do about a name that does not exist.
    pub(crate) fn advice(&self, name: &str) -> String {
        match closest(name, self.names()) {
            advice if advice.starts_with("did") => advice,
            advice => format!("{advice}; a new one is added in `fn types` of the game"),
        }
    }
    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.parts.keys().copied()
    }
    pub fn contains(&self, name: &str) -> bool {
        self.parts.contains_key(name)
    }
    /// The type of one component.
    pub fn shape(&self, name: &str, shapes: &mut Shapes) -> Option<Shape> {
        Some((self.get(name)?.shape)(shapes))
    }
    /// The comment of a component.
    pub fn about(&self, name: &str) -> &'static str {
        self.get(name).map_or("", |kind| kind.about)
    }
    /// The type of every component, by its name.
    pub fn shapes(&self, shapes: &mut Shapes) -> BTreeMap<&'static str, Shape> {
        self.parts.iter().map(|(name, kind)| (*name, (kind.shape)(shapes))).collect()
    }
}

/// Whether one is the other with a letter more, such as a plural. Any other name that fits elsewhere is hardly a slip.
fn is_slip(one: &str, other: &str) -> bool {
    let is_longer = |long: &str, short: &str| long.strip_prefix(short).is_some_and(|rest| rest.chars().count() == 1);
    is_longer(one, other) || is_longer(other, one)
}

impl World {
    /// Change a component by name, or give the entity one that it does not have. `null` removes it.
    ///
    /// `false` if that was not possible, and the `reader` has the reason. With a `path` the entity must have the component
    /// already: a part of it says too little about the rest.
    pub fn set_component(
        &mut self,
        entity: Entity,
        name: &str,
        path: &[&str],
        value: &Value,
        reader: &mut Reader,
    ) -> bool {
        let before = reader.problems().len();
        if !self.contains(entity) {
            reader.problem("the entity does not exist", "");
            return false;
        }
        match self.types.parts.get(name).copied() {
            Some(kind) => reader.within(name, |reader| {
                (kind.set)(self, entity, path, value, reader);
                let here = reader.path();
                for problem in reader.problems_mut().iter_mut().skip(before).filter(|one| one.path == here) {
                    let Some(key) = &problem.key else { continue };
                    let value = if path.is_empty() { value.get(key).unwrap_or(&Value::Null) } else { value };
                    let own = std::mem::take(&mut problem.fix);
                    problem.fix = self.types.elsewhere(name, key, &value.to_string(), own);
                }
            }),
            None if reader.is_strict() => {
                let fix = self.types.elsewhere("", name, &value.to_string(), self.types.advice(name));
                reader.problem(format!("there is no component `{name}`"), fix);
            }
            None => {
                reader.note(format!("there is no component `{name}`"));
                return false;
            }
        }
        reader.problems().len() == before
    }
}
