use crate::{Kind, Map, Part, Reader, Reflect, Shape, Shapes, StateHash, Value, state_hash};

/// The parts of a value as one object or list.
pub fn whole<T: Reflect + ?Sized>(item: &T, save: bool) -> Value {
    let show = |part: &Part<'_>| if save { part.item.to_save() } else { part.item.to_value() };
    if item.part_kind() == Kind::List {
        let mut list = Vec::new();
        item.each_part(&mut |part| {
            if part.saved || !save {
                list.push(show(&part))
            }
        });
        return Value::Array(list);
    }
    let mut map = Map::new();
    item.each_part(&mut |part| {
        if part.saved || !save {
            map.insert(part.key.to_owned(), show(&part));
        }
    });
    Value::Object(map)
}

/// `Dynamic`, `dynamic` and `DYNAMIC` name the same variant.
pub fn same_name(a: &str, b: &str) -> bool {
    a == b || {
        let letters = |text: &str| text.chars().filter(|c| *c != '_').flat_map(char::to_lowercase).collect::<Vec<_>>();
        letters(a) == letters(b)
    }
}

/// Whether a field that came later than others has another value than its default.
pub fn says_something(held: &dyn Reflect, default: Option<&dyn Reflect>) -> bool {
    default.is_none_or(|default| state_hash(default) != state_hash(held))
}

/// The hash of a field that came later than others. While it has its default nothing is written, as when it was not there.
pub fn hash_added(key: &str, held: &dyn Reflect, default: Option<&dyn Reflect>, hash: &mut StateHash) {
    if says_something(held, default) {
        hash.bytes(key.as_bytes());
        held.hash_state(hash);
    }
}

/// The fields of a variant, to look at.
pub struct Group<'a> {
    pub list: bool,
    pub parts: &'a [Part<'a>],
}

impl Reflect for Group<'_> {
    fn part_kind(&self) -> Kind {
        if self.list { Kind::List } else { Kind::Object }
    }
    fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
        self.parts.iter().for_each(|part| visit(*part));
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
