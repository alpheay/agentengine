//! `Reflect` for numbers, text, collections and the types of `agentengine-core`.
use crate::{Key, Kind, Part, Reader, Reflect, Shape, Shapes, StateHash, Value};
use agentengine_core::{
    Aabb, Basis, Color, Plane, Quat, Rect2, Rect2i, Tick, Transform2D, Transform3D, Vec2, Vec2i, Vec3, Vec3i, Vec4,
    Vec4i,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// A value without parts that is replaced as a whole.
macro_rules! leaf {
    () => {
        fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
            if let Some(key) = path.first() {
                return reader.problem(format!("there is no `{key}` in a single value"), "end the path before it");
            }
            if let Some(new) = Self::from_value(value, reader) {
                *self = new;
            }
        }
    };
}

/// Everything in it is saved.
macro_rules! cloned {
    () => {
        fn copy_state(&self, _: &mut Reader) -> Option<Self> {
            Some(self.clone())
        }
    };
}

/// Text that stands for a number, from a command line.
pub(crate) fn number(value: &Value) -> Option<f64> {
    match value {
        Value::String(text) => match text.as_str() {
            "inf" => Some(f64::INFINITY),
            "-inf" => Some(f64::NEG_INFINITY),
            "nan" => Some(f64::NAN),
            _ => None,
        },
        other => other.as_f64(),
    }
}

fn whole_number(value: &Value) -> Option<i128> {
    if let Some(n) = value.as_i64() {
        return Some(n.into());
    }
    if let Some(n) = value.as_u64() {
        return Some(n.into());
    }
    let n = value.as_f64()?;
    (n.fract() == 0. && n.abs() < 9e15).then_some(n as i128)
}

macro_rules! integers {
    ($($kind:ident),*) => {$(
        impl Reflect for $kind {
            fn to_value(&self) -> Value { Value::from(*self) }
            fn to_save(&self) -> Value { Value::from(*self) }
            fn hash_state(&self, hash: &mut StateHash) { hash.word(*self as u64) }
            fn copy_state(&self, _: &mut Reader) -> Option<Self> { Some(*self) }
            leaf!();
            fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
                let whole = whole_number(value);
                let read = whole.and_then(|n| $kind::try_from(n).ok());
                if whole.is_none() {
                    reader.expected("a whole number", value);
                } else if read.is_none() {
                    reader.expected(&format!("a whole number from {} to {}", $kind::MIN, $kind::MAX), value);
                }
                read
            }
            fn when_absent(strict: bool) -> Option<Self> { (!strict).then_some(0) }
            fn describe(_: &mut Shapes) -> Shape { Shape::Whole(stringify!($kind)) }
        }
        impl Key for $kind {
            fn text(&self) -> String { self.to_string() }
            fn parse(text: &str) -> Option<Self> { text.parse().ok() }
        }
    )*};
}
integers!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

impl Reflect for f64 {
    fn to_value(&self) -> Value {
        match *self {
            n if n.is_finite() => Value::from(n),
            n if n.is_nan() => "nan".into(),
            n if n > 0. => "inf".into(),
            _ => "-inf".into(),
        }
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.float(*self)
    }
    cloned!();
    leaf!();
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let read = number(value);
        if read.is_none() {
            reader.expected("a number", value);
        }
        read
    }
    fn when_absent(strict: bool) -> Option<Self> {
        (!strict).then_some(0.)
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Number
    }
}

impl Reflect for f32 {
    /// The shortest number that is this one again, so `0.1` and not `0.10000000149011612`.
    fn to_value(&self) -> Value {
        if !self.is_finite() || (self.fract() == 0. && self.abs() < 1e7) {
            return f64::from(*self).to_value();
        }
        self.to_string().parse::<f64>().unwrap_or(f64::from(*self)).to_value()
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.float32(*self)
    }
    cloned!();
    leaf!();
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let wide = f64::from_value(value, reader)?;
        let read = wide as f32;
        if read.is_infinite() && wide.is_finite() {
            reader.expected("a number that is not so large", value);
            return None;
        }
        Some(read)
    }
    fn when_absent(strict: bool) -> Option<Self> {
        (!strict).then_some(0.)
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Number
    }
}

impl Reflect for bool {
    fn to_value(&self) -> Value {
        Value::Bool(*self)
    }
    fn to_save(&self) -> Value {
        Value::Bool(*self)
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.word((*self).into())
    }
    cloned!();
    leaf!();
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        if !value.is_boolean() {
            reader.expected("true or false", value);
        }
        value.as_bool()
    }
    fn when_absent(strict: bool) -> Option<Self> {
        (!strict).then_some(false)
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Bool
    }
}

impl Reflect for String {
    fn to_value(&self) -> Value {
        Value::String(self.clone())
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.bytes(self.as_bytes())
    }
    cloned!();
    leaf!();
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        if !value.is_string() {
            reader.expected("text", value);
        }
        value.as_str().map(str::to_owned)
    }
    fn when_absent(strict: bool) -> Option<Self> {
        (!strict).then(String::new)
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Text
    }
}
impl Key for String {
    fn text(&self) -> String {
        self.clone()
    }
    fn parse(text: &str) -> Option<Self> {
        Some(text.to_owned())
    }
}

impl Reflect for char {
    fn to_value(&self) -> Value {
        self.to_string().into()
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.word(u64::from(u32::from(*self)))
    }
    cloned!();
    leaf!();
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let mut letters = value.as_str().unwrap_or_default().chars();
        let (Some(letter), None) = (letters.next(), letters.next()) else {
            reader.expected("one letter", value);
            return None;
        };
        Some(letter)
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Text
    }
}

impl Reflect for () {
    fn to_value(&self) -> Value {
        Value::Null
    }
    fn to_save(&self) -> Value {
        Value::Null
    }
    cloned!();
    leaf!();
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        reader.nothing(value).then_some(())
    }
    fn when_absent(_: bool) -> Option<Self> {
        Some(())
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Any
    }
}

/// Any JSON, for data that only the game understands.
impl Reflect for Value {
    fn to_value(&self) -> Value {
        self.clone()
    }
    fn to_save(&self) -> Value {
        self.clone()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.bytes(self.to_string().as_bytes())
    }
    cloned!();
    leaf!();
    fn from_value(value: &Value, _: &mut Reader) -> Option<Self> {
        Some(value.clone())
    }
    fn when_absent(_: bool) -> Option<Self> {
        Some(Value::Null)
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::Any
    }
}

impl<T: Reflect> Reflect for Option<T> {
    fn part_kind(&self) -> Kind {
        self.as_ref().map_or(Kind::Leaf, Reflect::part_kind)
    }
    fn to_value(&self) -> Value {
        self.as_ref().map_or(Value::Null, Reflect::to_value)
    }
    fn to_save(&self) -> Value {
        self.as_ref().map_or(Value::Null, Reflect::to_save)
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.word(self.is_some().into());
        self.iter().for_each(|item| item.hash_state(hash));
    }
    fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
        self.iter().for_each(|item| item.each_part(visit));
    }
    fn with_part(&self, key: &str, visit: &mut dyn FnMut(&dyn Reflect)) -> bool {
        self.as_ref().is_some_and(|item| item.with_part(key, visit))
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        match self {
            None if !path.is_empty() => reader.problem("nothing is here", "set the whole value first"),
            _ if path.is_empty() && value.is_null() => *self = None,
            Some(item) => item.set_at(path, value, reader),
            None => *self = T::from_value(value, reader),
        }
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        if value.is_null() { Some(None) } else { T::from_value(value, reader).map(Some) }
    }
    fn copy_state(&self, reader: &mut Reader) -> Option<Self> {
        self.as_ref().map_or(Some(None), |item| item.copy_state(reader).map(Some))
    }
    fn when_absent(_: bool) -> Option<Self> {
        Some(None)
    }
    fn variants(&self) -> &'static [&'static str] {
        T::variant_names()
    }
    fn variant_names() -> &'static [&'static str] {
        T::variant_names()
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        Shape::Optional(Box::new(T::describe(shapes)))
    }
}

impl<T: Reflect> Reflect for Box<T> {
    fn part_kind(&self) -> Kind {
        (**self).part_kind()
    }
    fn to_value(&self) -> Value {
        (**self).to_value()
    }
    fn to_save(&self) -> Value {
        (**self).to_save()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        (**self).hash_state(hash)
    }
    fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
        (**self).each_part(visit)
    }
    fn with_part(&self, key: &str, visit: &mut dyn FnMut(&dyn Reflect)) -> bool {
        (**self).with_part(key, visit)
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        (**self).set_at(path, value, reader)
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        T::from_value(value, reader).map(Box::new)
    }
    fn copy_state(&self, reader: &mut Reader) -> Option<Self> {
        (**self).copy_state(reader).map(Box::new)
    }
    fn when_absent(strict: bool) -> Option<Self> {
        T::when_absent(strict).map(Box::new)
    }
    fn variants(&self) -> &'static [&'static str] {
        T::variant_names()
    }
    fn variant_names() -> &'static [&'static str] {
        T::variant_names()
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        T::describe(shapes)
    }
}

/// Numbered items. Appending is `set` at the position after the last.
macro_rules! sequence {
    ($kind:ident) => {
        impl<T: Reflect> Reflect for $kind<T> {
            fn part_kind(&self) -> Kind {
                Kind::List
            }
            fn hash_state(&self, hash: &mut StateHash) {
                hash.word(self.len() as u64);
                self.iter().for_each(|item| item.hash_state(hash));
            }
            fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
                for (i, item) in self.iter().enumerate() {
                    visit(Part { key: &i.to_string(), item, saved: true });
                }
            }
            fn with_part(&self, key: &str, visit: &mut dyn FnMut(&dyn Reflect)) -> bool {
                key.parse::<usize>().ok().and_then(|i| self.get(i)).map(|item| visit(item)).is_some()
            }
            fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
                let Some((key, rest)) = path.split_first() else {
                    if let Some(new) = Self::from_value(value, reader) {
                        *self = new;
                    }
                    return;
                };
                let count = self.len();
                match key.parse::<usize>() {
                    Ok(i) if i < count => reader.within(key, |reader| self[i].set_at(rest, value, reader)),
                    Ok(i) if i == count && rest.is_empty() => {
                        let new = reader.within(key, |reader| T::from_value(value, reader));
                        self.extend(new);
                    }
                    _ => reader.problem(
                        format!("there is no item `{key}` among {count}"),
                        format!("use a number below {count}, or {count} to append"),
                    ),
                }
            }
            fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
                let Some(items) = value.as_array() else {
                    reader.expected("a list", value);
                    return None;
                };
                let read = |(i, item): (usize, &Value)| reader.within(&i.to_string(), |r| T::from_value(item, r));
                // Look at all of them, so that every problem is told.
                let read: Vec<Option<T>> = items.iter().enumerate().map(read).collect();
                read.into_iter().collect()
            }
            fn copy_state(&self, reader: &mut Reader) -> Option<Self> {
                self.iter().map(|item| item.copy_state(reader)).collect()
            }
            fn when_absent(_: bool) -> Option<Self> {
                Some(Self::new())
            }
            fn describe(shapes: &mut Shapes) -> Shape {
                Shape::List(Box::new(T::describe(shapes)))
            }
        }
    };
}
sequence!(Vec);
sequence!(VecDeque);

impl<T: Reflect, const N: usize> Reflect for [T; N] {
    fn part_kind(&self) -> Kind {
        Kind::List
    }
    fn hash_state(&self, hash: &mut StateHash) {
        self.iter().for_each(|item| item.hash_state(hash));
    }
    fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
        for (i, item) in self.iter().enumerate() {
            visit(Part { key: &i.to_string(), item, saved: true });
        }
    }
    fn with_part(&self, key: &str, visit: &mut dyn FnMut(&dyn Reflect)) -> bool {
        key.parse::<usize>().ok().and_then(|i| self.get(i)).map(|item| visit(item)).is_some()
    }
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        let Some((key, rest)) = path.split_first() else {
            if let Some(new) = Self::from_value(value, reader) {
                *self = new;
            }
            return;
        };
        match key.parse::<usize>().ok().and_then(|i| self.get_mut(i)) {
            Some(item) => reader.within(key, |reader| item.set_at(rest, value, reader)),
            None => reader.problem(format!("there is no item `{key}` among {N}"), format!("use a number below {N}")),
        }
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let Some(items) = value.as_array().filter(|items| items.len() == N) else {
            reader.expected(&format!("a list of {N}"), value);
            return None;
        };
        let read = |(i, item): (usize, &Value)| reader.within(&i.to_string(), |r| T::from_value(item, r));
        let read: Vec<Option<T>> = items.iter().enumerate().map(read).collect();
        read.into_iter().collect::<Option<Vec<T>>>()?.try_into().ok()
    }
    fn copy_state(&self, reader: &mut Reader) -> Option<Self> {
        self.iter().map(|item| item.copy_state(reader)).collect::<Option<Vec<T>>>()?.try_into().ok()
    }
    fn when_absent(strict: bool) -> Option<Self> {
        let items: Option<Vec<T>> = (0..N).map(|_| T::when_absent(strict)).collect();
        items?.try_into().ok()
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        Shape::Array(Box::new(T::describe(shapes)), N)
    }
}

impl<K: Key, T: Reflect> Reflect for BTreeMap<K, T> {
    fn part_kind(&self) -> Kind {
        Kind::Object
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.word(self.len() as u64);
        for (key, item) in self {
            hash.bytes(key.text().as_bytes());
            item.hash_state(hash);
        }
    }
    fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
        self.iter().for_each(|(key, item)| visit(Part { key: &key.text(), item, saved: true }));
    }
    fn with_part(&self, key: &str, visit: &mut dyn FnMut(&dyn Reflect)) -> bool {
        K::parse(key).and_then(|key| self.get(&key)).map(|item| visit(item)).is_some()
    }
    /// A new key is added, and `null` removes one.
    fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
        let Some((key, rest)) = path.split_first() else {
            if let Some(new) = Self::from_value(value, reader) {
                *self = new;
            }
            return;
        };
        let Some(parsed) = K::read(key, reader) else {
            return reader.problem(format!("`{key}` cannot be a key here"), "");
        };
        if rest.is_empty() && value.is_null() {
            self.remove(&parsed);
            return;
        }
        reader.within(key, |reader| match self.get_mut(&parsed) {
            Some(item) => item.set_at(rest, value, reader),
            None if rest.is_empty() => {
                if let Some(new) = T::from_value(value, reader) {
                    self.insert(parsed, new);
                }
            }
            None => reader.problem("nothing is here", "set the whole value first"),
        });
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let Some(items) = value.as_object() else {
            reader.expected("an object", value);
            return None;
        };
        let mut read = Some(Self::new());
        for (key, item) in items {
            let pair = reader.within(key, |reader| {
                let parsed = K::read(key, reader);
                if parsed.is_none() {
                    reader.problem(format!("`{key}` cannot be a key here"), "");
                }
                T::from_value(item, reader).and_then(|item| Some((parsed?, item)))
            });
            match (pair, &mut read) {
                (Some((key, item)), Some(map)) => drop(map.insert(key, item)),
                _ => read = None,
            }
        }
        read
    }
    fn copy_state(&self, reader: &mut Reader) -> Option<Self> {
        self.iter().map(|(key, item)| Some((key.clone(), item.copy_state(reader)?))).collect()
    }
    fn when_absent(_: bool) -> Option<Self> {
        Some(Self::new())
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        Shape::Map(Box::new(T::describe(shapes)))
    }
}

/// Shown as a list of its keys.
impl<K: Key> Reflect for BTreeSet<K> {
    fn to_value(&self) -> Value {
        self.iter().map(Key::text).collect()
    }
    fn to_save(&self) -> Value {
        self.to_value()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.word(self.len() as u64);
        self.iter().for_each(|key| hash.bytes(key.text().as_bytes()));
    }
    cloned!();
    leaf!();
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let Some(items) = value.as_array() else {
            reader.expected("a list", value);
            return None;
        };
        let key = |item: &Value| {
            let read = item.as_str().map(str::to_owned).or_else(|| item.is_number().then(|| item.to_string()));
            let read = read.and_then(|text| K::read(&text, reader));
            if read.is_none() {
                reader.expected("a key", item);
            }
            read
        };
        items.iter().map(key).collect::<Vec<_>>().into_iter().collect()
    }
    fn when_absent(_: bool) -> Option<Self> {
        Some(Self::new())
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::List(Box::new(Shape::Text))
    }
}

macro_rules! tuples {
    ($(($($t:ident $n:tt),+))*) => {$(
        impl<$($t: Reflect),+> Reflect for ($($t,)+) {
            fn part_kind(&self) -> Kind { Kind::List }
            fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
                $(visit(Part { key: stringify!($n), item: &self.$n, saved: true });)+
            }
            fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
                reader.fields("tuple", &[$(stringify!($n)),+], true, path, value, &mut |key, path, value, reader| {
                    $(if key == stringify!($n) {
                        reader.within(key, |reader| self.$n.set_at(path, value, reader));
                        return true;
                    })+
                    false
                });
            }
            fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
                let map = reader.map("tuple", &[$(stringify!($n)),+], true, value)?;
                let strict = reader.is_strict();
                Some(($(reader.field(&map, stringify!($n), &[], || $t::when_absent(strict))?,)+))
            }
            fn copy_state(&self, reader: &mut Reader) -> Option<Self> { Some(($(self.$n.copy_state(reader)?,)+)) }
            fn when_absent(strict: bool) -> Option<Self> { Some(($($t::when_absent(strict)?,)+)) }
            fn describe(shapes: &mut Shapes) -> Shape { Shape::Tuple(vec![$($t::describe(shapes)),+]) }
        }
    )*};
}
tuples!((A 0) (A 0, B 1) (A 0, B 1, C 2) (A 0, B 1, C 2, D 3));

/// Numbers that belong together. Shown as a list, and reached by name.
macro_rules! vectors {
    ($($kind:ident $part:ident $n:literal: $($f:ident),+;)*) => {$(
        impl Reflect for $kind {
            fn to_value(&self) -> Value { Value::Array(vec![$(self.$f.to_value()),+]) }
            fn to_save(&self) -> Value { self.to_value() }
            fn hash_state(&self, hash: &mut StateHash) { $(self.$f.hash_state(hash);)+ }
            fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
                $(visit(Part { key: stringify!($f), item: &self.$f, saved: true });)+
            }
            fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
                if path.is_empty() && !value.is_object() {
                    if let Some(new) = Self::from_value(value, reader) { *self = new; }
                    return;
                }
                reader.fields(stringify!($kind), &[$(stringify!($f)),+], false, path, value, &mut |key, path, value, reader| {
                    $(if key == stringify!($f) {
                        reader.within(key, |reader| self.$f.set_at(path, value, reader));
                        return true;
                    })+
                    false
                });
            }
            fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
                if let Some(special) = vectors!(@special $kind, value, reader) { return special; }
                let names = [$(stringify!($f)),+];
                let known = names.contains(&"x") || names.contains(&"r");
                let parts: Option<Vec<&Value>> = match value {
                    Value::Array(list) if list.len() == $n => Some(list.iter().collect()),
                    Value::Object(map) if known && map.len() == $n => names.iter().map(|n| map.get(*n)).collect(),
                    _ => None,
                };
                let Some(parts) = parts else {
                    reader.expected(vectors!(@what $kind $n), value);
                    return None;
                };
                let mut parts = parts.into_iter();
                Some(Self { $($f: <$part as Reflect>::from_value(parts.next()?, reader)?),+ })
            }
            fn copy_state(&self, _: &mut Reader) -> Option<Self> { Some(*self) }
            fn when_absent(strict: bool) -> Option<Self> { (!strict).then(Self::default) }
            fn describe(_: &mut Shapes) -> Shape { Shape::Vector(stringify!($kind), $n) }
        }
    )*};
    (@special Quat, $value:ident, $reader:ident) => { turn($value, $reader) };
    (@special Color, $value:ident, $reader:ident) => { paint($value, $reader) };
    (@special $kind:ident, $value:ident, $reader:ident) => { None::<Option<Self>> };
    (@what Quat $n:literal) => { "a rotation: [x, y, z] in degrees, or a quaternion [x, y, z, w]" };
    (@what Color $n:literal) => { "a colour: \"#rrggbb\", a name, [r, g, b] or [r, g, b, a]" };
    (@what $kind:ident $n:literal) => { concat!("a list of ", $n, " numbers") };
}
vectors! {
    Vec2 f32 2: x, y;
    Vec3 f32 3: x, y, z;
    Vec4 f32 4: x, y, z, w;
    Vec2i i32 2: x, y;
    Vec3i i32 3: x, y, z;
    Vec4i i32 4: x, y, z, w;
    Quat f32 4: x, y, z, w;
    Color f32 4: r, g, b, a;
}

/// Three numbers are angles in degrees, about x, y and z.
fn turn(value: &Value, reader: &mut Reader) -> Option<Option<Quat>> {
    value.as_array().filter(|list| list.len() == 3)?;
    Some(Vec3::from_value(value, reader).map(|degrees| Quat::from_euler(degrees * (std::f64::consts::PI / 180.))))
}

/// Text, or three numbers without an alpha.
fn paint(value: &Value, reader: &mut Reader) -> Option<Option<Color>> {
    if let Some(text) = value.as_str() {
        let color = Color::html_is_valid(text).then(|| Color::html(text)).or_else(|| Color::named(text));
        if color.is_none() {
            reader.expected("a colour such as \"#ff8800\" or \"orange\"", value);
        }
        return Some(color);
    }
    value.as_array().filter(|list| list.len() == 3)?;
    Some(Vec3::from_value(value, reader).map(|v| Color::new(v.x, v.y, v.z, 1.)))
}

/// Structs of `agentengine-core`, by their public fields.
macro_rules! records {
    ($($kind:ident: $($f:ident $part:ty),+;)*) => {$(
        impl Reflect for $kind {
            fn part_kind(&self) -> Kind { Kind::Object }
            fn each_part(&self, visit: &mut dyn FnMut(Part<'_>)) {
                $(visit(Part { key: stringify!($f), item: &self.$f, saved: true });)+
            }
            fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
                reader.fields(stringify!($kind), &[$(stringify!($f)),+], false, path, value, &mut |key, path, value, reader| {
                    $(if key == stringify!($f) {
                        reader.within(key, |reader| self.$f.set_at(path, value, reader));
                        return true;
                    })+
                    false
                });
            }
            fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
                let map = reader.map(stringify!($kind), &[$(stringify!($f)),+], false, value)?;
                let strict = reader.is_strict();
                Some(Self { $($f: reader.field(&map, stringify!($f), &[], || <$part as Reflect>::when_absent(strict))?),+ })
            }
            fn copy_state(&self, _: &mut Reader) -> Option<Self> { Some(*self) }
            fn when_absent(strict: bool) -> Option<Self> { (!strict).then(Self::default) }
            fn describe(shapes: &mut Shapes) -> Shape {
                Shape::Record(stringify!($kind), vec![$((stringify!($f), <$part as Reflect>::describe(shapes))),+])
            }
        }
    )*};
}
records! {
    Basis: rows [Vec3; 3];
    Transform2D: x Vec2, y Vec2, origin Vec2;
    Transform3D: basis Basis, origin Vec3;
    Rect2: position Vec2, size Vec2;
    Rect2i: position Vec2i, size Vec2i;
    Aabb: position Vec3, size Vec3;
    Plane: normal Vec3, d f32;
}

impl Reflect for Tick {
    fn to_value(&self) -> Value {
        self.0.into()
    }
    fn to_save(&self) -> Value {
        self.0.into()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.word(self.0)
    }
    cloned!();
    leaf!();
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        u64::from_value(value, reader).map(Self)
    }
    fn when_absent(strict: bool) -> Option<Self> {
        (!strict).then_some(Self(0))
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        u64::describe(shapes)
    }
}
