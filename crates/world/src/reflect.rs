//! A world as state: entities by name, and below them their components by name.
use crate::column::AnyColumn;
use crate::{Entity, Slot, Types, World};
use agentengine_reflect::{Key, Kind, Map, Part, Reader, Reflect, Shape, Shapes, StateHash, Value, json};
use std::sync::Arc;

/// One entity, to look at.
struct View<'a> {
    world: &'a World,
    entity: Entity,
    columns: &'a [&'a dyn AnyColumn],
}

impl Reflect for View<'_> {
    fn part_kind(&self) -> Kind {
        Kind::Object
    }
    fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
        visit(Part { key: "id", item: &self.entity, saved: true });
        if let Some(parent) = self.world.parent(self.entity) {
            visit(Part { key: "parent", item: &self.world.label(parent), saved: true });
        }
        for column in self.columns {
            if let Some(item) = column.item(self.entity.index) {
                visit(Part { key: column.name(), item, saved: true });
            }
        }
    }
    fn set_at(&mut self, _: &[&str], _: &Value, reader: &mut Reader) {
        reader.problem("this is only a view", "");
    }
    fn from_value(_: &Value, reader: &mut Reader) -> Option<Self> {
        reader.problem("this is only a view", "");
        None
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Any
    }
}

impl World {
    /// Change several components of one entity. `parent` attaches it.
    fn set_entity(&mut self, entity: Entity, value: &Value, reader: &mut Reader) {
        let Some(parts) = value.as_object() else {
            return reader.expected("components by name", value);
        };
        for (name, value) in parts {
            self.set_part(entity, name, &[], value, reader);
        }
    }

    fn change(&mut self, name: &str, path: &[&str], value: &Value, reader: &mut Reader) {
        let known = self.find(name).or_else(|| Entity::parse(name).filter(|e| self.contains(*e)));
        match (known, path.split_first()) {
            (Some(entity), None) if value.is_null() => {
                self.despawn(entity);
            }
            (Some(entity), None) => self.set_entity(entity, value, reader),
            (Some(entity), Some((part, path))) => self.set_part(entity, part, path, value, reader),
            (None, None) if value.is_object() && !name.starts_with('#') => {
                let entity = self.spawn(name);
                self.set_entity(entity, value, reader);
            }
            _ => {
                let names = self.names.0.keys().map(String::as_str);
                reader.problem("there is no such entity", agentengine_reflect::closest(name, names));
            }
        }
    }

    fn set_part(&mut self, entity: Entity, name: &str, path: &[&str], value: &Value, reader: &mut Reader) {
        match name {
            // It is part of what a query shows, and may come back with the rest.
            "id" => {
                if *value != entity.to_value() {
                    reader.within("id", |reader| reader.problem("the id of an entity cannot be changed", ""));
                }
            }
            "parent" => reader.within("parent", |reader| {
                let parent = match value.as_str() {
                    None if value.is_null() => None,
                    Some(name) => match self.find(name).or_else(|| Entity::parse(name)) {
                        Some(parent) => Some(parent),
                        None => return reader.problem(format!("there is no entity `{name}`"), ""),
                    },
                    None => return reader.expected("the name of an entity, or null", value),
                };
                if let Err(fault) = self.attach(entity, parent) {
                    reader.problem(fault.cause, fault.fix);
                }
            }),
            _ => reader.giving(self.names.clone(), |reader| {
                self.set_component(entity, name, path, value, reader);
            }),
        }
    }
}

impl Reflect for World {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn part_kind(&self) -> Kind {
        Kind::Object
    }

    /// Exact, with the places that are free: the next entity gets the same id after a load.
    fn to_save(&self) -> Value {
        let columns = self.sorted();
        let entities: Vec<Value> = self
            .entities()
            .map(|entity| {
                let mut one = Map::new();
                one.insert("id".into(), entity.to_value());
                if let Some(name) = self.name(entity) {
                    one.insert("name".into(), name.into());
                }
                if let Some(parent) = self.parent(entity) {
                    one.insert("parent".into(), parent.to_value());
                }
                let with = columns.iter().filter_map(|c| Some((c.name().to_owned(), c.item(entity.index)?.to_save())));
                one.insert("with".into(), Value::Object(with.collect()));
                Value::Object(one)
            })
            .collect();
        let free: Vec<Value> = self
            .free
            .iter()
            .map(|index| Entity { index: *index, generation: self.slots[*index as usize].generation }.to_value())
            .collect();
        json!({"entities": entities, "free": free})
    }

    fn hash_state(&self, hash: &mut StateHash) {
        hash.word(self.slots.len() as u64);
        for slot in &self.slots {
            hash.word(u64::from(slot.generation) << 1 | u64::from(slot.alive));
            if slot.alive {
                hash.bytes(slot.name.as_deref().unwrap_or_default().as_bytes());
                hash.word(slot.parent.map_or(u64::MAX, Entity::to_bits));
            }
        }
        // A type without components counts as one that was never used.
        for column in self.sorted() {
            if self.entities().any(|entity| column.item(entity.index).is_some()) {
                hash.bytes(column.name().as_bytes());
                column.hash(hash);
            }
        }
    }

    fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
        let columns = self.sorted();
        for entity in self.entities() {
            let view = View { world: self, entity, columns: &columns };
            visit(Part { key: &self.label(entity), item: &view, saved: true });
        }
    }

    fn with_part(&self, key: &str, visit: &mut dyn FnMut(&dyn Reflect)) -> bool {
        let entity = self.find(key).or_else(|| Entity::parse(key).filter(|e| self.contains(*e)));
        entity.map(|entity| visit(&View { world: self, entity, columns: &self.sorted() })).is_some()
    }

    /// `player/health/now` changes a component, `player/health` can add one, `player` can add an
    /// entity, and `null` removes what is there. After a problem the world is as before.
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        let before = (self.clone(), reader.problems().len());
        match path.split_first() {
            Some((name, rest)) => reader.within(name, |reader| self.change(name, rest, value, reader)),
            // A whole save, or some entities by name.
            None if value.get("entities").is_some_and(Value::is_array) => {
                let mut whole = Reader::tolerant().give(Arc::new(self.types.clone()));
                match Self::from_value(value, &mut whole) {
                    Some(new) if whole.problems().is_empty() => *self = new,
                    _ => whole.take_problems().into_iter().for_each(|p| reader.problem(p.cause, p.fix)),
                }
            }
            None => match value.as_object() {
                Some(entities) => {
                    for (name, value) in entities {
                        reader.within(name, |reader| self.change(name, &[], value, reader));
                    }
                }
                None => reader.expected("entities by name", value),
            },
        }
        if reader.problems().len() > before.1 {
            *self = before.0;
        }
    }

    /// Needs the `Types` of the game in the reader, see `Reader::give`.
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let types = reader.context::<Types>().map(|types| (*types).clone()).unwrap_or_default();
        let mut world = Self::with_types(types);
        let Some(entities) = value.get("entities").and_then(Value::as_array) else {
            // Written by hand.
            world.set_at(&[], value, reader);
            return Some(world);
        };
        let free = value.get("free").and_then(Value::as_array).into_iter().flatten();
        let ids: Option<Vec<Entity>> = entities.iter().map(|e| Entity::from_value(&e["id"], reader)).collect();
        let free: Option<Vec<Entity>> = free.map(|e| Entity::from_value(e, reader)).collect();
        let (ids, free) = (ids?, free?);
        // Every place is used or free, so a damaged file cannot ask for a huge world.
        let mut slots = vec![None; ids.len() + free.len()];
        for (entity, alive) in ids.iter().map(|e| (e, true)).chain(free.iter().map(|e| (e, false))) {
            match slots.get_mut(entity.index as usize) {
                Some(slot @ None) => *slot = Some(Slot { generation: entity.generation, alive, ..Slot::default() }),
                _ => {
                    reader.problem(format!("the place of entity {entity} is wrong or taken"), "");
                    return None;
                }
            }
        }
        world.slots = slots.into_iter().flatten().collect();
        world.free = free.iter().map(|e| e.index).collect();
        for (entity, one) in ids.iter().zip(entities) {
            reader.within(&entity.to_string(), |reader| {
                if let Some(name) = one["name"].as_str() {
                    world.rename(*entity, name);
                }
                if let Some(parent) = one.get("parent") {
                    let parent = Entity::from_value(parent, reader);
                    if let Err(fault) = world.attach(*entity, parent) {
                        reader.problem(fault.cause, fault.fix);
                    }
                }
                for (name, value) in one["with"].as_object().into_iter().flatten() {
                    world.set_component(*entity, name, &[], value, reader);
                }
            });
        }
        Some(world)
    }

    fn copy_state(&self, reader: &mut Reader) -> Option<Self> {
        let copy = |column: &Option<Box<dyn AnyColumn>>| match column {
            Some(column) => column.copy_state(reader).map(Some),
            None => Some(None),
        };
        Some(Self {
            columns: self.columns.iter().map(copy).collect::<Option<_>>()?,
            types: self.types.clone(),
            slots: self.slots.clone(),
            free: self.free.clone(),
            names: self.names.clone(),
            numbers: self.numbers.clone(),
            by_type: self.by_type.clone(),
        })
    }

    fn when_absent(_: bool) -> Option<Self> {
        Some(Self::new())
    }

    fn describe(_: &mut Shapes) -> Shape {
        Shape::Map(Box::new(Shape::Any))
    }
}
