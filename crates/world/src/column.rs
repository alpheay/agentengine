//! The components of one type.
use crate::{AnyComponent, Component};
use agentengine_reflect::{Reader, Reflect, StateHash, Value};
use std::any::Any;

/// A place for every entity, and a bit for every place that is in use.
#[derive(Clone)]
pub(crate) struct Column<T> {
    items: Vec<Option<T>>,
    bits: Vec<u64>,
    version: u64,
}

impl<T> Default for Column<T> {
    fn default() -> Self {
        Self { items: Vec::new(), bits: Vec::new(), version: 0 }
    }
}

impl<T: Component> Column<T> {
    pub fn insert(&mut self, index: u32, item: T) -> Option<T> {
        let place = index as usize;
        if place >= self.items.len() {
            self.items.resize_with(place + 1, || None);
            self.bits.resize(place / 64 + 1, 0);
        }
        self.bits[place / 64] |= 1 << (place % 64);
        self.version += 1;
        self.items[place].replace(item)
    }
    pub fn take(&mut self, index: u32) -> Option<T> {
        let place = index as usize;
        let item = self.items.get_mut(place)?.take()?;
        self.bits[place / 64] &= !(1 << (place % 64));
        self.version += 1;
        Some(item)
    }
    pub fn get(&self, index: u32) -> Option<&T> {
        self.items.get(index as usize)?.as_ref()
    }
    pub fn get_mut(&mut self, index: u32) -> Option<&mut T> {
        self.version += 1;
        self.items.get_mut(index as usize)?.as_mut()
    }
    pub fn iter(&self) -> impl Iterator<Item = (u32, &T)> + '_ {
        self.items.iter().enumerate().filter_map(|(i, item)| Some((i as u32, item.as_ref()?)))
    }
    pub fn word(&self, word: usize) -> u64 {
        self.bits.get(word).copied().unwrap_or(0)
    }
    pub fn version(&self) -> u64 {
        self.version
    }
}

/// A column whose type is only known by name.
pub(crate) trait AnyColumn: Send + Sync {
    fn name(&self) -> &'static str;
    fn any(&self) -> &dyn Any;
    fn any_mut(&mut self) -> &mut dyn Any;
    fn into_any(self: Box<Self>) -> Box<dyn Any>;
    fn copy(&self) -> Box<dyn AnyColumn>;
    /// See [`Reflect::copy_state`].
    fn copy_state(&self, reader: &mut Reader) -> Option<Box<dyn AnyColumn>>;
    fn item(&self, index: u32) -> Option<&dyn Reflect>;
    fn each(&self, visit: &mut dyn FnMut(u32, &dyn Reflect));
    fn lift(&self, index: u32) -> Option<AnyComponent>;
    fn remove(&mut self, index: u32);
    /// Change a component, or read one where none is.
    fn set(&mut self, index: u32, path: &[&str], value: &Value, reader: &mut Reader);
    fn hash(&self, hash: &mut StateHash);
}

impl<T: Component> AnyColumn for Column<T> {
    fn name(&self) -> &'static str {
        T::NAME
    }
    fn any(&self) -> &dyn Any {
        self
    }
    fn any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
    fn copy(&self) -> Box<dyn AnyColumn> {
        Box::new(self.clone())
    }
    fn copy_state(&self, reader: &mut Reader) -> Option<Box<dyn AnyColumn>> {
        let copy = |item: &Option<T>| item.copy_state(reader);
        let items = self.items.iter().map(copy).collect::<Option<_>>()?;
        Some(Box::new(Self { items, bits: self.bits.clone(), version: self.version }))
    }
    fn item(&self, index: u32) -> Option<&dyn Reflect> {
        self.get(index).map(|item| item as &dyn Reflect)
    }
    fn each(&self, visit: &mut dyn FnMut(u32, &dyn Reflect)) {
        self.iter().for_each(|(index, item)| visit(index, item));
    }
    fn lift(&self, index: u32) -> Option<AnyComponent> {
        self.get(index).cloned().map(AnyComponent::new)
    }
    fn remove(&mut self, index: u32) {
        self.take(index);
    }
    fn set(&mut self, index: u32, path: &[&str], value: &Value, reader: &mut Reader) {
        if path.is_empty() && value.is_null() {
            self.take(index);
        } else if let Some(item) = self.get_mut(index) {
            item.set_at(path, value, reader);
        } else if path.is_empty() {
            if let Some(item) = T::from_value(value, reader) {
                self.insert(index, item);
            }
        } else {
            let whole = if let [field] = path { format!(", such as {{\"{field}\": {value}}}") } else { String::new() };
            reader.problem("the entity does not have it", format!("set the whole component first{whole}"));
        }
    }
    fn hash(&self, hash: &mut StateHash) {
        let mut count = 0;
        for (index, item) in self.iter() {
            hash.word(index.into());
            item.hash_state(hash);
            count += 1;
        }
        hash.word(count);
    }
}
