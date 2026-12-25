//! Components of types that are only known by name.
use crate::column::AnyColumn;
use crate::{Component, Entity, Types, World};
use agentengine_reflect::{Reader, Reflect, Value};
use std::any::Any;

/// A component outside of a world, of any type. A scene file becomes a list of these, and every
/// entity made from it gets copies.
pub struct AnyComponent(Box<dyn Held>);

trait Held: Send + Sync {
    fn name(&self) -> &'static str;
    fn copy(&self) -> Box<dyn Held>;
    fn item(&self) -> &dyn Reflect;
    fn item_mut(&mut self) -> &mut dyn Reflect;
    fn any(&self) -> &dyn Any;
    fn any_mut(&mut self) -> &mut dyn Any;
    fn put(&self, world: &mut World, entity: Entity);
}

struct Holder<T>(T);

impl<T: Component> Held for Holder<T> {
    fn name(&self) -> &'static str {
        T::NAME
    }
    fn copy(&self) -> Box<dyn Held> {
        Box::new(Self(self.0.clone()))
    }
    fn item(&self) -> &dyn Reflect {
        &self.0
    }
    fn item_mut(&mut self) -> &mut dyn Reflect {
        &mut self.0
    }
    fn any(&self) -> &dyn Any {
        &self.0
    }
    fn any_mut(&mut self) -> &mut dyn Any {
        &mut self.0
    }
    fn put(&self, world: &mut World, entity: Entity) {
        world.insert(entity, self.0.clone());
    }
}

impl Clone for AnyComponent {
    fn clone(&self) -> Self {
        Self(self.0.copy())
    }
}

impl AnyComponent {
    pub fn new<T: Component>(component: T) -> Self {
        Self(Box::new(Holder(component)))
    }
    pub fn name(&self) -> &'static str {
        self.0.name()
    }
    pub fn item(&self) -> &dyn Reflect {
        self.0.item()
    }
    pub fn item_mut(&mut self) -> &mut dyn Reflect {
        self.0.item_mut()
    }
    /// `None` if it has another type.
    pub fn get<T: Component>(&self) -> Option<&T> {
        self.0.any().downcast_ref()
    }
    pub fn get_mut<T: Component>(&mut self) -> Option<&mut T> {
        self.0.any_mut().downcast_mut()
    }
}

impl Types {
    /// Make a component by name. `None` after a problem, which goes to the reader.
    pub fn read(&self, name: &str, value: &Value, reader: &mut Reader) -> Option<AnyComponent> {
        match self.get(name) {
            Some(kind) => (kind.read)(value, reader),
            None => {
                reader.problem(format!("there is no component `{name}`"), self.advice(name));
                None
            }
        }
    }
}

impl World {
    /// Give an entity a copy of a component, in place of the one it had.
    pub fn put(&mut self, entity: Entity, component: &AnyComponent) {
        component.0.put(self, entity);
    }
    fn column_named(&self, name: &str) -> Option<&dyn AnyColumn> {
        self.columns[*self.by_type.get(&self.types().get(name)?.id)?].as_deref()
    }
    /// A component by name.
    pub fn component(&self, entity: Entity, name: &str) -> Option<&dyn Reflect> {
        if !self.contains(entity) {
            return None;
        }
        self.column_named(name)?.item(entity.index)
    }
    /// A copy of a component by name.
    pub fn copy_component(&self, entity: Entity, name: &str) -> Option<AnyComponent> {
        if !self.contains(entity) {
            return None;
        }
        self.column_named(name)?.lift(entity.index)
    }
    /// Visit all components of this name, in the order of their entities.
    pub fn each_named(&self, name: &str, visit: &mut dyn FnMut(Entity, &dyn Reflect)) {
        if let Some(column) = self.column_named(name) {
            column.each(&mut |index, item| {
                if let Some(entity) = self.at(index) {
                    visit(entity, item);
                }
            });
        }
    }
    /// The names of all components of an entity, sorted.
    pub fn component_names(&self, entity: Entity) -> Vec<&'static str> {
        if !self.contains(entity) {
            return Vec::new();
        }
        let has = |column: &&dyn AnyColumn| column.item(entity.index).is_some();
        self.sorted().into_iter().filter(has).map(|column| column.name()).collect()
    }
}
