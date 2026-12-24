//! What the fields of a type are for, so that a tool can leave out what nobody asked for: settings that have their
//! default, and what the code only remembers for itself.
use crate::shape::{FieldShape, Shape, Shapes, TypeKind};
use crate::{Map, Value};

/// What [`Shapes::shorten`] has taken away.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    /// How many fields had their default.
    pub defaults: usize,
    /// The paths of fields with `#[reflect(memory)]`.
    pub memory: Vec<String>,
}

/// What [`Shapes::marked`] has found: paths with `*` for any key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marked {
    /// Fields with `#[reflect(live)]`, which change by themselves.
    pub live: Vec<String>,
    pub memory: Vec<String>,
}

/// A type can contain itself.
const DEPTH: usize = 12;

impl Shapes {
    /// Take the fields that say nothing out of a value of this type: those with their default, unless they are
    /// `live`, and those that are `memory`. A choice such as `{ball: {}}` stays, and so does the length of a list.
    pub fn shorten(&self, shape: &Shape, value: &mut Value) -> LeftOut {
        let mut out = LeftOut::default();
        self.short(shape, value, "", &mut out);
        out
    }

    fn short(&self, shape: &Shape, value: &mut Value, at: &str, out: &mut LeftOut) {
        match (shape, value) {
            (Shape::Named(name), value) => match (self.get(name).map(|shape| &shape.kind), value) {
                (Some(TypeKind::Struct { list: false, fields }), Value::Object(map)) => {
                    self.short_fields(name, fields, map, at, out);
                }
                (Some(TypeKind::Struct { fields, .. }), Value::Array(items)) => {
                    let pairs = fields.iter().zip(items).enumerate();
                    pairs.for_each(|(i, (field, item))| self.short(&field.shape, item, &join(at, &i.to_string()), out));
                }
                (Some(TypeKind::Enum { variants }), Value::Object(map)) => {
                    let Some((key, inner)) = map.iter_mut().next() else { return };
                    let Some(variant) = variants.iter().find(|variant| variant.name == key) else { return };
                    let at = join(at, key);
                    match (&variant.fields[..], inner) {
                        ([only], inner) if variant.bare => self.short(&only.shape, inner, &at, out),
                        (fields, Value::Object(map)) => self.short_fields(name, fields, map, &at, out),
                        _ => {}
                    }
                }
                _ => {}
            },
            (Shape::List(item) | Shape::Array(item, _), Value::Array(items)) => {
                let items = items.iter_mut().enumerate();
                items.for_each(|(i, value)| self.short(item, value, &join(at, &i.to_string()), out));
            }
            (Shape::Map(item), Value::Object(map)) => {
                map.iter_mut().for_each(|(key, value)| self.short(item, value, &join(at, key), out));
            }
            (Shape::Optional(item), value) if !value.is_null() => self.short(item, value, at, out),
            _ => {}
        }
    }

    fn short_fields(
        &self,
        name: &str,
        fields: &[FieldShape],
        map: &mut Map<String, Value>,
        at: &str,
        out: &mut LeftOut,
    ) {
        let roles = self.roles_of(name);
        // It keeps the order of the others.
        map.retain(|key, value| {
            let Some(field) = fields.iter().find(|field| field.name == key) else { return true };
            if !roles.live.contains(&field.name) && field.default.as_ref() == Some(value) {
                out.defaults += 1;
                return false;
            }
            if roles.memory.contains(&field.name) {
                out.memory.push(join(at, field.name));
                return false;
            }
            self.short(&field.shape, value, &join(at, field.name), out);
            true
        });
    }

    /// The paths of everything that is `live` or `memory` in a value of this type, with `*` for the keys of maps and
    /// lists.
    pub fn marked(&self, shape: &Shape) -> Marked {
        let mut found = Marked::default();
        self.mark(shape, "", DEPTH, &mut found);
        found
    }

    fn mark(&self, shape: &Shape, at: &str, depth: usize, found: &mut Marked) {
        let Some(depth) = depth.checked_sub(1) else { return };
        match shape {
            Shape::Named(name) => {
                let roles = self.roles_of(name);
                let mut each = |field: &FieldShape, at: String| {
                    if roles.memory.contains(&field.name) {
                        found.memory.push(at);
                    } else if roles.live.contains(&field.name) {
                        found.live.push(at);
                    } else {
                        self.mark(&field.shape, &at, depth, found);
                    }
                };
                match self.get(name).map(|shape| &shape.kind) {
                    Some(TypeKind::Struct { fields, .. }) => {
                        fields.iter().for_each(|field| each(field, join(at, field.name)));
                    }
                    Some(TypeKind::Enum { variants }) => {
                        for variant in variants {
                            let at = join(at, variant.name);
                            let inner =
                                |field: &FieldShape| if variant.bare { at.clone() } else { join(&at, field.name) };
                            variant.fields.iter().for_each(|field| each(field, inner(field)));
                        }
                    }
                    None => {}
                }
            }
            Shape::List(item) | Shape::Array(item, _) | Shape::Map(item) => {
                self.mark(item, &join(at, "*"), depth, found);
            }
            Shape::Optional(item) => self.mark(item, at, depth, found),
            _ => {}
        }
    }
}

fn join(at: &str, key: &str) -> String {
    if at.is_empty() { key.to_owned() } else { format!("{at}/{key}") }
}
