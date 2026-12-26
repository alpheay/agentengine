#![doc = include_str!("../README.md")]
mod any;
mod column;
mod entity;
mod files;
mod maker;
mod query;
mod random;
mod reflect;
mod transform;
mod types;

pub use agentengine_reflect::Component;
pub use any::AnyComponent;
pub use entity::{Entity, Later, Names};
pub use files::{Files, read_file};
pub use maker::{Maker, Mistake, Part, Parts, Spot};
pub use query::{Query, Without};
pub use random::Random;
pub use transform::{Transform, Transform2};
pub use types::Types;

use agentengine_core::{Fault, Result, Transform3D};
use column::{AnyColumn, Column};
use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::{Arc, Mutex};

/// A type id is a hash already.
#[derive(Clone, Copy, Default)]
struct Same(u64);
impl Hasher for Same {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.0 = self.0.rotate_left(5) ^ u64::from_le_bytes(word);
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = n;
    }
}

#[derive(Clone, Debug, Default)]
struct Slot {
    /// Of the entity that is here, or of the next one.
    generation: u32,
    alive: bool,
    name: Option<String>,
    parent: Option<Entity>,
    /// By index, so that the order does not depend on history.
    children: Vec<Entity>,
}

/// Entities and their components. The order of everything depends only on the entities, never on
/// memory or threads, so the same steps give the same world on every computer.
#[derive(Default)]
pub struct World {
    types: Types,
    slots: Vec<Slot>,
    /// Slots without an entity. The lowest is used first.
    free: std::collections::BTreeSet<u32>,
    /// Shared with a `Reader`, so that what is written can name them.
    names: Arc<Names>,
    /// For `box`: every name from `box-2` to below this number is taken. It only saves the search.
    numbers: BTreeMap<String, u32>,
    /// `None` only while [`each`](Self::each) has it.
    columns: Vec<Option<Box<dyn AnyColumn>>>,
    by_type: HashMap<TypeId, usize, BuildHasherDefault<Same>>,
}

impl Clone for World {
    fn clone(&self) -> Self {
        Self {
            types: self.types.clone(),
            slots: self.slots.clone(),
            free: self.free.clone(),
            names: self.names.clone(),
            numbers: self.numbers.clone(),
            columns: self.columns.iter().map(|c| c.as_ref().map(|c| c.copy())).collect(),
            by_type: self.by_type.clone(),
        }
    }
}

impl World {
    /// A world without entities.
    pub fn new() -> Self {
        Self::default()
    }

    /// With component types known by name, so that scenes, saves and agents can use them before
    /// the program does. A type that the program inserts becomes known by itself.
    pub fn with_types(types: Types) -> Self {
        Self { types, ..Self::default() }
    }
    pub fn types(&self) -> &Types {
        &self.types
    }

    /// A new entity. Another one with this name makes it `name-2`, and so on.
    pub fn spawn(&mut self, name: &str) -> Entity {
        let entity = self.spawn_unnamed();
        self.rename(entity, name);
        entity
    }

    /// For what comes in numbers, such as bullets. In paths it is called `#` and its index.
    pub fn spawn_unnamed(&mut self) -> Entity {
        let index = self.free.pop_first().unwrap_or_else(|| {
            self.slots.push(Slot::default());
            self.slots.len() as u32 - 1
        });
        let slot = &mut self.slots[index as usize];
        slot.alive = true;
        Entity { index, generation: slot.generation }
    }

    /// Remove an entity and everything attached to it. `false` if it was gone.
    pub fn despawn(&mut self, entity: Entity) -> bool {
        if !self.contains(entity) {
            return false;
        }
        self.detach(entity);
        let mut gone = vec![entity];
        while let Some(entity) = gone.pop() {
            let slot = &mut self.slots[entity.index as usize];
            gone.append(&mut slot.children);
            let name = slot.name.take();
            *slot = Slot { generation: slot.generation.wrapping_add(1), ..Slot::default() };
            self.free_name(name);
            self.free.insert(entity.index);
            for column in self.columns.iter_mut().flatten() {
                column.remove(entity.index);
            }
        }
        true
    }

    pub fn contains(&self, entity: Entity) -> bool {
        self.slots.get(entity.index as usize).is_some_and(|s| s.alive && s.generation == entity.generation)
    }
    pub fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// All entities, by index.
    pub fn entities(&self) -> impl Iterator<Item = Entity> + '_ {
        let alive = |(index, slot): (usize, &Slot)| {
            slot.alive.then_some(Entity { index: index as u32, generation: slot.generation })
        };
        self.slots.iter().enumerate().filter_map(alive)
    }
    fn at(&self, index: u32) -> Option<Entity> {
        let slot = self.slots.get(index as usize)?;
        slot.alive.then_some(Entity { index, generation: slot.generation })
    }

    /// By name, or by what [`label`](Self::label) gives for one without.
    pub fn find(&self, name: &str) -> Option<Entity> {
        match name.strip_prefix('#') {
            Some(index) => self.at(index.parse().ok()?),
            None => {
                let found = self.names.0.get(name).copied();
                if cfg!(debug_assertions) && found.is_none() {
                    self.tell_of_part(name);
                }
                found
            }
        }
    }
    /// Whoever asks for `lamp` and has only a `door.lamp` would wait for it for ever. Said once for each name, and not in
    /// a build for players.
    #[cold]
    fn tell_of_part(&self, name: &str) {
        static TOLD: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
        let ends = |known: &&String| known.strip_suffix(name).is_some_and(|around| around.ends_with('.'));
        let Some(part) = self.names.0.keys().find(ends).filter(|_| !name.is_empty()) else { return };
        if TOLD.lock().is_ok_and(|mut told| told.insert(name.to_owned())) {
            eprintln!("`World::find`: there is no `{name}`, but `{part}`: a part is found by its whole name");
        }
    }
    /// All names, for a `Reader` that has to understand `"door"` where an entity belongs.
    pub fn names(&self) -> Arc<Names> {
        self.names.clone()
    }
    pub fn name(&self, entity: Entity) -> Option<&str> {
        self.contains(entity).then(|| self.slots[entity.index as usize].name.as_deref()).flatten()
    }
    /// How paths and messages call an entity: its name, or `#` and its index.
    pub fn label(&self, entity: Entity) -> String {
        self.name(entity).map_or_else(|| format!("#{}", entity.index), str::to_owned)
    }
    /// Give an entity a name, made unique and without the letters that paths use. Returns it.
    pub fn rename(&mut self, entity: Entity, name: &str) -> String {
        if !self.contains(entity) {
            return String::new();
        }
        let wanted: String = name.chars().map(|c| if matches!(c, '/' | '*' | '#') { '_' } else { c }).collect();
        let old = self.slots[entity.index as usize].name.take();
        self.free_name(old);
        if wanted.is_empty() {
            return String::new();
        }
        let mut unique = wanted.clone();
        if self.names.0.contains_key(&unique) {
            let mut number = self.numbers.get(&wanted).copied().unwrap_or(2);
            loop {
                unique = format!("{wanted}-{number}");
                number += 1;
                if !self.names.0.contains_key(&unique) {
                    break;
                }
            }
            self.numbers.insert(wanted, number);
        }
        Arc::make_mut(&mut self.names).0.insert(unique.clone(), entity);
        self.slots[entity.index as usize].name = Some(unique.clone());
        unique
    }

    fn free_name(&mut self, name: Option<String>) {
        let Some(name) = name else { return };
        Arc::make_mut(&mut self.names).0.remove(&name);
        if let Some((base, number)) = name.rsplit_once('-') {
            if let (Some(next), Ok(number)) = (self.numbers.get_mut(base), number.parse::<u32>()) {
                *next = number.clamp(2, *next);
            }
        }
    }

    /// Attach to another entity, or to nothing. The transform then counts from the parent, and
    /// the entity goes when the parent goes.
    pub fn attach(&mut self, entity: Entity, parent: Option<Entity>) -> Result<()> {
        let missing = |world: &Self, e: Entity| Fault::new(format!("entity {} does not exist", world.label(e)));
        if !self.contains(entity) {
            return Err(missing(self, entity));
        }
        let mut above = parent;
        while let Some(next) = above {
            if !self.contains(next) {
                return Err(missing(self, next));
            }
            if next == entity {
                return Err(Fault::new(format!("{} cannot be attached to itself", self.label(entity))));
            }
            above = self.parent(next);
        }
        self.detach(entity);
        self.slots[entity.index as usize].parent = parent;
        if let Some(parent) = parent {
            let children = &mut self.slots[parent.index as usize].children;
            let place = children.binary_search(&entity).unwrap_or_else(|place| place);
            children.insert(place, entity);
        }
        Ok(())
    }
    fn detach(&mut self, entity: Entity) {
        if let Some(parent) = self.slots[entity.index as usize].parent.take() {
            self.slots[parent.index as usize].children.retain(|child| *child != entity);
        }
    }
    pub fn parent(&self, entity: Entity) -> Option<Entity> {
        self.contains(entity).then(|| self.slots[entity.index as usize].parent).flatten()
    }
    pub fn children(&self, entity: Entity) -> &[Entity] {
        if self.contains(entity) { &self.slots[entity.index as usize].children } else { &[] }
    }

    fn column<T: Component>(&self) -> Option<&Column<T>> {
        let column = self.columns[*self.by_type.get(&TypeId::of::<T>())?].as_ref();
        column.unwrap_or_else(|| panic!("`{}` is in use by the `each` around this", T::NAME)).any().downcast_ref()
    }
    fn column_mut<T: Component>(&mut self) -> Option<&mut Column<T>> {
        let column = self.columns[*self.by_type.get(&TypeId::of::<T>())?].as_mut();
        column.unwrap_or_else(|| panic!("`{}` is in use by the `each` around this", T::NAME)).any_mut().downcast_mut()
    }
    fn make_column<T: Component>(&mut self) -> &mut Column<T> {
        if !self.by_type.contains_key(&TypeId::of::<T>()) {
            self.types.add::<T>();
            self.by_type.insert(TypeId::of::<T>(), self.columns.len());
            self.columns.push(Some(Box::new(Column::<T>::default())));
        }
        self.column_mut::<T>().expect("it was just made")
    }
    /// The columns in the order of their names, which is the same in every run.
    fn sorted(&self) -> Vec<&dyn AnyColumn> {
        let mut columns: Vec<_> = self.columns.iter().flatten().map(|c| &**c).collect();
        columns.sort_by_key(|c| c.name());
        columns
    }

    /// Give an entity a component, in place of the one it had. Nothing happens to one that is gone.
    pub fn insert<T: Component>(&mut self, entity: Entity, component: T) -> Option<T> {
        if !self.contains(entity) {
            return None;
        }
        self.make_column::<T>().insert(entity.index, component)
    }
    /// The same, for a chain: `world.with(player, Health(3)).with(player, Speed(2.))`.
    pub fn with<T: Component>(&mut self, entity: Entity, component: T) -> &mut Self {
        self.insert(entity, component);
        self
    }
    pub fn remove<T: Component>(&mut self, entity: Entity) -> Option<T> {
        if !self.contains(entity) {
            return None;
        }
        self.column_mut::<T>()?.take(entity.index)
    }
    pub fn get<T: Component>(&self, entity: Entity) -> Option<&T> {
        if !self.contains(entity) {
            return None;
        }
        self.column::<T>()?.get(entity.index)
    }
    pub fn get_mut<T: Component>(&mut self, entity: Entity) -> Option<&mut T> {
        if !self.contains(entity) {
            return None;
        }
        self.column_mut::<T>()?.get_mut(entity.index)
    }
    pub fn has<T: Component>(&self, entity: Entity) -> bool {
        self.get::<T>(entity).is_some()
    }

    /// One component of every entity that has it.
    pub fn all<T: Component>(&self) -> impl Iterator<Item = (Entity, &T)> + '_ {
        let column = self.column::<T>();
        column.into_iter().flat_map(|c| c.iter()).filter_map(|(index, item)| Some((self.at(index)?, item)))
    }
    /// The only one, or the first. For a player, a camera and the like.
    pub fn first<T: Component>(&self) -> Option<(Entity, &T)> {
        self.all::<T>().next()
    }
    /// Another number after every change of a component of this type, so that whoever keeps something knows when it is old.
    /// Two worlds have the same one only if one is a copy of the other and nobody has changed that type since.
    pub fn version<T: Component>(&self) -> u64 {
        self.column::<T>().map_or(0, Column::version)
    }

    /// Visit the entities that have all of these components:
    /// `world.each::<(&mut Transform, &Speed)>(|entity, (transform, speed)| ...)`.
    ///
    /// `Option<&T>` takes a component that may be missing, and `Without<T>` leaves out entities
    /// that have it. To reach other entities meanwhile, use [`having`](Self::having).
    pub fn each<Q: Query>(&mut self, mut visit: impl FnMut(Entity, Q::Item<'_>)) {
        let words = self.slots.len().div_ceil(64);
        let Some(mut held) = Q::take(self) else { return };
        for word in 0..words {
            let mut bits = Q::narrow(&held, word, u64::MAX);
            while bits != 0 {
                let index = (word * 64) as u32 + bits.trailing_zeros();
                bits &= bits - 1;
                if let (Some(entity), Some(item)) = (self.at(index), Q::item(&mut held, index)) {
                    visit(entity, item);
                }
            }
        }
        Q::give(held, self);
    }

    /// The entities that have all of these components, as a list. Meanwhile the world can change.
    pub fn having<Q: Query>(&mut self) -> Vec<Entity> {
        let mut list = Vec::new();
        self.each::<Q>(|entity, _| list.push(entity));
        list
    }

    /// Where an entity is in the world, with all of its parents.
    pub fn global(&self, entity: Entity) -> Transform3D {
        let own = |entity| self.get::<Transform>(entity).map_or(Transform3D::IDENTITY, Transform::matrix);
        let mut place = own(entity);
        let mut above = self.parent(entity);
        while let Some(parent) = above {
            place = own(parent) * place;
            above = self.parent(parent);
        }
        place
    }
}
