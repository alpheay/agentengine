//! What types look like, for documentation and for tools.
use crate::{Also, Map, Value, json};
use std::fmt::Write;

/// The type of a value.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Any,
    Bool,
    /// With the name of the Rust type, which gives its limits.
    Whole(&'static str),
    Number,
    Text,
    /// Text that names something of this type, such as an entity.
    Handle(&'static str),
    /// A vector, colour or rotation: this many numbers.
    Vector(&'static str, usize),
    Record(&'static str, Vec<(&'static str, Shape)>),
    List(Box<Shape>),
    Array(Box<Shape>, usize),
    Map(Box<Shape>),
    Tuple(Vec<Shape>),
    Optional(Box<Shape>),
    /// One of these, and the value itself says which: a number or a name.
    Either(Vec<Shape>),
    /// In [`Shapes`].
    Named(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldShape {
    pub name: &'static str,
    pub doc: &'static str,
    pub shape: Shape,
    /// `None` when a file has to give it.
    pub default: Option<Value>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Can be seen, but does not belong to the saved state.
    pub transient: bool,
    /// Neither hashed nor saved while it has its default, because it came later.
    pub added: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VariantShape {
    pub name: &'static str,
    pub doc: &'static str,
    /// The only field stands for the whole.
    pub bare: bool,
    pub list: bool,
    pub fields: Vec<FieldShape>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeKind {
    Struct { list: bool, fields: Vec<FieldShape> },
    Enum { variants: Vec<VariantShape> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeShape {
    pub name: String,
    pub doc: &'static str,
    pub kind: TypeKind,
}

/// The named types that others refer to.
#[derive(Clone, Debug, Default)]
pub struct Shapes {
    /// By the full name of the Rust type, in the order of their first use.
    types: Vec<(&'static str, TypeShape)>,
    /// Of the types that have any, by the same name.
    roles: Vec<(&'static str, Roles)>,
    /// The field that a text alone stands for, of the types that have one.
    short: Vec<(&'static str, &'static str)>,
    /// The fields that can be written in another way: the type, the field, and how.
    also: Vec<(&'static str, &'static str, Also)>,
}

/// The names of the fields of a type that are more, or less, than a setting.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Roles {
    pub live: &'static [&'static str],
    pub memory: &'static [&'static str],
}

/// What stands in the description of a type for which a text alone is one field.
fn short(key: &str) -> String {
    format!("A text alone is its `{key}`.")
}

impl Shapes {
    pub fn types(&self) -> impl Iterator<Item = &TypeShape> {
        self.types.iter().map(|(_, shape)| shape)
    }
    pub fn get(&self, name: &str) -> Option<&TypeShape> {
        self.types().find(|shape| shape.name == name)
    }

    /// Say which fields of a type are `live` and which are `memory`. The derive does it, within
    /// [`named`](Self::named).
    pub fn roles(&mut self, full: &'static str, live: &'static [&'static str], memory: &'static [&'static str]) {
        self.roles.push((full, Roles { live, memory }));
    }
    /// Say that a text alone stands for this field of a type. The derive does it, within [`named`](Self::named).
    pub fn text_is(&mut self, full: &'static str, field: &'static str) {
        self.short.push((full, field));
    }
    /// Say that a field of a type can be written in another way. The derive does it, within [`named`](Self::named).
    pub fn also(&mut self, full: &'static str, field: &'static str, also: Also) {
        self.also.push((full, field, also));
    }
    fn also_of(&self, name: &str) -> impl Iterator<Item = (&'static str, &Also)> {
        let full = self.types.iter().find(|(_, shape)| shape.name == name).map(|(full, _)| *full);
        self.also.iter().filter(move |(of, ..)| Some(*of) == full).map(|(_, field, also)| (*field, also))
    }
    fn short_of(&self, name: &str) -> Option<&'static str> {
        let (full, _) = self.types.iter().find(|(_, shape)| shape.name == name)?;
        self.short.iter().find(|(of, _)| of == full).map(|(_, field)| *field)
    }
    pub(crate) fn roles_of(&self, name: &str) -> Roles {
        let full = self.types.iter().find(|(_, shape)| shape.name == name).map(|(full, _)| *full);
        self.roles.iter().find(|(of, _)| Some(*of) == full).map(|(_, roles)| *roles).unwrap_or_default()
    }

    /// Whether the code only remembers this field of a type for itself, see `#[reflect(memory)]`.
    pub fn remembers(&self, name: &str, field: &str) -> bool {
        self.roles_of(name).memory.contains(&field)
    }

    /// Describe a type once. It can contain itself.
    pub fn named(
        &mut self,
        full: &'static str,
        name: &str,
        doc: &'static str,
        kind: impl FnOnce(&mut Self) -> TypeKind,
    ) -> Shape {
        if let Some((_, known)) = self.types.iter().find(|(id, _)| *id == full) {
            return Shape::Named(known.name.clone());
        }
        let mut unique = name.to_owned();
        for n in 2.. {
            if self.get(&unique).is_none() {
                break;
            }
            // `Shape2` and `Shape22` would look like a series.
            let between = if name.ends_with(|c: char| c.is_ascii_digit()) { "_" } else { "" };
            unique = format!("{name}{between}{n}");
        }
        let at = self.types.len();
        let empty = TypeKind::Enum { variants: Vec::new() };
        self.types.push((full, TypeShape { name: unique.clone(), doc, kind: empty }));
        let kind = kind(self);
        self.types[at].1.kind = kind;
        Shape::Named(unique)
    }

    /// A short description of all types, close to Rust. Made to be read, by people and agents.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for shape in self.types() {
            if !out.is_empty() {
                out.push('\n');
            }
            comment(&mut out, "", shape.doc);
            comment(&mut out, "", &self.short_of(&shape.name).map(short).unwrap_or_default());
            match &shape.kind {
                TypeKind::Struct { list: false, fields } => {
                    let _ = writeln!(out, "{} {{", shape.name);
                    for one in fields {
                        field(&mut out, "    ", one);
                        for (key, also) in self.also_of(&shape.name).filter(|(key, _)| *key == one.name) {
                            comment(&mut out, "    ", also.doc);
                            let (name, min, max) = (also.key, also.min, also.max);
                            let _ = writeln!(out, "    {name}: number ({min} to {max}), instead of `{key}`");
                        }
                    }
                    out.push_str("}\n");
                }
                TypeKind::Struct { fields, .. } => {
                    let _ = writeln!(out, "{} {}", shape.name, listed(fields));
                }
                TypeKind::Enum { variants } => {
                    let _ = writeln!(out, "{} = one of", shape.name);
                    for variant in variants {
                        comment(&mut out, "    ", variant.doc);
                        match (&variant.fields[..], variant.bare, variant.list) {
                            ([], ..) => {
                                let _ = writeln!(out, "    \"{}\"", variant.name);
                            }
                            ([only], true, _) => {
                                let _ = writeln!(out, "    {{ {}: {} }}", variant.name, name(&only.shape));
                            }
                            (fields, _, true) => {
                                let _ = writeln!(out, "    {{ {}: {} }}", variant.name, listed(fields));
                            }
                            (fields, ..) => {
                                let _ = writeln!(out, "    {{ {}: {{", variant.name);
                                fields.iter().for_each(|f| field(&mut out, "        ", f));
                                out.push_str("    } }\n");
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// A JSON Schema of `root`, for tools that check input before they send it.
    pub fn json_schema(&self, root: &Shape) -> Value {
        let mut schema = self.schema(root);
        let definitions: Map<String, Value> =
            self.types().map(|shape| (shape.name.clone(), self.type_schema(shape))).collect();
        if let Some(map) = schema.as_object_mut().filter(|_| !definitions.is_empty()) {
            map.insert("$defs".into(), Value::Object(definitions));
        }
        schema
    }

    fn type_schema(&self, shape: &TypeShape) -> Value {
        let mut schema = match &shape.kind {
            TypeKind::Struct { list, fields } => self.fields_schema(fields, *list),
            TypeKind::Enum { variants } => {
                let choice = |v: &VariantShape| {
                    let mut choice = match (&v.fields[..], v.bare) {
                        ([], _) => json!({"const": v.name}),
                        (fields, bare) => {
                            let inner =
                                if bare { self.field_schema(&fields[0]) } else { self.fields_schema(fields, v.list) };
                            json!({"type": "object", "properties": {v.name: inner}, "required": [v.name],
                                "additionalProperties": false})
                        }
                    };
                    describe(&mut choice, v.doc);
                    choice
                };
                json!({"oneOf": variants.iter().map(choice).collect::<Vec<_>>()})
            }
        };
        for (key, also) in self.also_of(&shape.name) {
            let doc = format!("{} Instead of `{key}`.", also.doc);
            schema["properties"][also.key] =
                json!({"type": "number", "description": doc, "minimum": also.min, "maximum": also.max});
        }
        if let Some(key) = self.short_of(&shape.name) {
            schema = json!({"anyOf": [{"type": "string", "description": short(key)}, schema]});
        }
        describe(&mut schema, shape.doc);
        schema
    }

    fn fields_schema(&self, fields: &[FieldShape], list: bool) -> Value {
        if list {
            let items: Vec<Value> = fields.iter().map(|f| self.field_schema(f)).collect();
            return json!({"type": "array", "prefixItems": items, "minItems": items.len(), "maxItems": items.len()});
        }
        let properties: Map<String, Value> = fields.iter().map(|f| (f.name.to_owned(), self.field_schema(f))).collect();
        let required: Vec<&str> = fields.iter().filter(|f| f.default.is_none()).map(|f| f.name).collect();
        json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
    }

    fn field_schema(&self, field: &FieldShape) -> Value {
        let mut schema = self.schema(&field.shape);
        describe(&mut schema, field.doc);
        if let Some(map) = schema.as_object_mut() {
            let limits = [("minimum", field.min.map(Value::from)), ("maximum", field.max.map(Value::from))];
            let more = [("default", field.default.clone().filter(|v| !v.is_null()))];
            map.extend(limits.into_iter().chain(more).filter_map(|(key, v)| v.map(|v| (key.to_owned(), v))));
        }
        schema
    }

    fn schema(&self, shape: &Shape) -> Value {
        match shape {
            Shape::Any => json!({}),
            Shape::Bool => json!({"type": "boolean"}),
            Shape::Whole(kind) if kind.starts_with('u') => json!({"type": "integer", "minimum": 0}),
            Shape::Whole(_) => json!({"type": "integer"}),
            Shape::Number => json!({"type": "number"}),
            Shape::Text => json!({"type": "string"}),
            Shape::Handle(kind) => json!({"type": "string", "description": format!("the name of an {kind}")}),
            Shape::Vector("Color", _) => json!({"description": "\"#rrggbb\", a name, [r, g, b] or [r, g, b, a]"}),
            Shape::Vector("Quat", _) => {
                json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 4,
                "description": "[x, y, z] in degrees, or a quaternion [x, y, z, w]"})
            }
            Shape::Vector(kind, n) => {
                let item = if kind.ends_with('i') { "integer" } else { "number" };
                json!({"type": "array", "items": {"type": item}, "minItems": n, "maxItems": n})
            }
            Shape::Record(_, fields) => {
                let properties: Map<String, Value> =
                    fields.iter().map(|(name, shape)| ((*name).to_owned(), self.schema(shape))).collect();
                json!({"type": "object", "properties": properties, "additionalProperties": false})
            }
            Shape::List(item) => json!({"type": "array", "items": self.schema(item)}),
            Shape::Array(item, n) => json!({"type": "array", "items": self.schema(item), "minItems": n, "maxItems": n}),
            Shape::Map(item) => json!({"type": "object", "additionalProperties": self.schema(item)}),
            Shape::Tuple(items) => {
                json!({"type": "array", "prefixItems": items.iter().map(|i| self.schema(i)).collect::<Vec<_>>()})
            }
            Shape::Optional(item) => json!({"anyOf": [self.schema(item), {"type": "null"}]}),
            Shape::Either(items) => json!({"anyOf": items.iter().map(|i| self.schema(i)).collect::<Vec<_>>()}),
            Shape::Named(name) => json!({"$ref": format!("#/$defs/{name}")}),
        }
    }
}

fn describe(schema: &mut Value, doc: &str) {
    if let Some(map) = schema.as_object_mut().filter(|_| !doc.is_empty()) {
        map.insert("description".into(), doc.into());
    }
}

fn comment(out: &mut String, indent: &str, doc: &str) {
    for line in doc.lines() {
        let _ = writeln!(out, "{}", format!("{indent}// {line}").trim_end());
    }
}

fn field(out: &mut String, indent: &str, field: &FieldShape) {
    comment(out, indent, field.doc);
    let _ = write!(out, "{indent}{}: {}", field.name, name(&field.shape));
    match (field.min, field.max) {
        (Some(min), Some(max)) => {
            let _ = write!(out, " ({min} to {max})");
        }
        (Some(min), None) => {
            let _ = write!(out, " (at least {min})");
        }
        (None, Some(max)) => {
            let _ = write!(out, " (at most {max})");
        }
        (None, None) => {}
    }
    // A default with parts of its own is told where its type is.
    let is_whole = |value: &&Value| value.as_object().is_some_and(|parts| !parts.is_empty());
    if let Some(default) = field.default.as_ref().filter(|v| !v.is_null() && !is_whole(v)) {
        let _ = write!(out, " = {default}");
    }
    out.push_str(if field.transient { ", not saved\n" } else { "\n" });
}

fn listed(fields: &[FieldShape]) -> String {
    format!("[{}]", fields.iter().map(|f| name(&f.shape)).collect::<Vec<_>>().join(", "))
}

/// The type in one line.
impl Shape {
    /// As it stands behind the name of a field.
    pub fn text(&self) -> String {
        name(self)
    }
}

fn name(shape: &Shape) -> String {
    match shape {
        Shape::Any => "any".into(),
        Shape::Bool => "bool".into(),
        Shape::Whole(kind) => (*kind).into(),
        Shape::Number => "number".into(),
        Shape::Text => "text".into(),
        Shape::Handle(kind) => (*kind).into(),
        Shape::Vector(kind, _) => (*kind).into(),
        Shape::Record(_, fields) => {
            let fields: Vec<String> = fields.iter().map(|(key, shape)| format!("{key}: {}", name(shape))).collect();
            format!("{{ {} }}", fields.join(", "))
        }
        Shape::List(item) => format!("[{}, ...]", name(item)),
        Shape::Array(item, n) => format!("[{}; {n}]", name(item)),
        Shape::Map(item) => format!("{{ key: {}, ... }}", name(item)),
        Shape::Tuple(items) => format!("[{}]", items.iter().map(name).collect::<Vec<_>>().join(", ")),
        Shape::Optional(item) => format!("{} or null", name(item)),
        Shape::Either(items) => items.iter().map(name).collect::<Vec<_>>().join(" or "),
        Shape::Named(name) => name.clone(),
    }
}
