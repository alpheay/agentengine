//! A component or a file as lines for sliders: what there is, how it is called, and how far it can sensibly go.
use agentengine_core::{Color, Quat, Vec3};
use agentengine_reflect::{FieldShape, Shape, Shapes, TypeKind, Value, json};
use std::collections::BTreeMap;

/// One value, or a group of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// From the component or the file: `shape/capsule/radius`.
    pub path: String,
    /// The last part of it, as a person reads it.
    pub name: String,
    /// The comment in the code, or in the file.
    pub doc: String,
    pub kind: Kind,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Number(Limits),
    Switch,
    /// Names with their comments, and what to write for them.
    Choice(Vec<(String, String, Value)>),
    Color,
    /// A rotation, shown in degrees.
    Turn,
    /// Some numbers that belong together.
    Vector(usize),
    /// Points from 0 to 1 with a number at each.
    Curve,
    Text,
    /// The name of another entity.
    Entity,
    /// Nothing at the moment. This is what it can become.
    Empty(Value),
    Group(Vec<Row>),
    /// Can only be read.
    Fixed,
}

/// What a number is allowed to be.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub whole: bool,
}

impl Limits {
    pub fn clamp(&self, n: f64) -> f64 {
        let n = if self.whole { n.round() } else { n };
        n.max(self.min.unwrap_or(f64::NEG_INFINITY)).min(self.max.unwrap_or(f64::INFINITY))
    }
    /// Where a slider begins and ends for a number that was `usual` when somebody began, and is `now`.
    pub fn range(&self, usual: f64, now: f64) -> (f64, f64) {
        let wide = nice(usual.abs().max(now.abs() * 0.4) * 3.);
        let (mut low, mut high) = match (self.min, self.max) {
            (Some(min), Some(max)) => (min, max),
            _ if wide == 0. && self.whole => (0., 10.),
            _ if wide == 0. => (if self.min.is_some() { 0. } else { -1. }, 1.),
            _ if usual < 0. || now < 0. => (-wide, wide),
            _ => (0., wide),
        };
        // A maximum such as a million is a limit and no advice.
        if self.max.is_some_and(|max| wide > 0. && max > wide * 50.) {
            high = wide;
        }
        if self.min.is_some_and(|min| wide > 0. && min < -wide * 50.) {
            low = -wide;
        }
        low = low.max(self.min.unwrap_or(f64::NEG_INFINITY)).min(now);
        high = high.min(self.max.unwrap_or(f64::INFINITY)).max(now);
        if self.whole {
            high = high.ceil().max(low + 1.);
        }
        (low, if high > low { high } else { low + 1. })
    }
}

/// 1, 2 or 5 with zeros, not less than `n`.
pub fn nice(n: f64) -> f64 {
    if n <= 0. || !n.is_finite() {
        return 0.;
    }
    let ten = 10_f64.powi(n.log10().floor() as i32);
    let found = [1., 2., 5., 10.].into_iter().find(|step| step * ten >= n * (1. - 1e-9)).unwrap_or(10.);
    // 0.30000000000000004 is 0.3.
    format!("{:.6e}", found * ten).parse().unwrap_or(n)
}

/// How far one step of a slider goes: about two hundred of them, and no odd numbers.
pub fn step(low: f64, high: f64, whole: bool) -> f64 {
    let step = nice((high - low) / 250.);
    if whole { step.round().max(1.) } else { step }
}

/// A number as short as it can be written without a loss that matters.
pub fn short(n: f64) -> String {
    let size = n.abs();
    let digits = match size {
        _ if n.fract() == 0. => 0,
        _ if size >= 1000. => 1,
        _ if size >= 100. => 2,
        _ if size >= 1. => 3,
        _ => 4 + (-size.log10()).max(0.) as usize,
    };
    let text = format!("{n:.digits$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    if text == "-0" { "0".into() } else { text.into() }
}

/// A value in one short line.
pub fn told(value: &Value) -> String {
    match value {
        Value::Null => "nothing".into(),
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), short),
        Value::String(text) => text.clone(),
        Value::Array(list) => format!("[{}]", list.iter().map(told).collect::<Vec<_>>().join(", ")),
        Value::Object(map) => {
            let all: Vec<String> = map.iter().map(|(key, value)| format!("{key} = {}", told(value))).collect();
            format!("{{ {} }}", all.join(", "))
        }
        other => other.to_string(),
    }
}

/// What a value is for a person, if the numbers alone do not say it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Like {
    #[default]
    Itself,
    Color,
    Turn,
}
impl Like {
    pub fn of(kind: &Kind) -> Self {
        match kind {
            Kind::Color => Self::Color,
            Kind::Turn => Self::Turn,
            _ => Self::Itself,
        }
    }
    /// `#ff8800`, or degrees around x, y and z.
    pub fn told(self, value: &Value) -> String {
        let better = match self {
            Self::Color => color(value).map(color_text),
            Self::Turn => degrees(value).map(|angles| format!("[{}]", angles.map(short).join(", "))),
            Self::Itself => None,
        };
        better.unwrap_or_else(|| told(value))
    }
}

/// `most_speed` is `Most speed`.
pub fn spoken(name: &str) -> String {
    let mut name = name.replace(['_', '-'], " ");
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    name
}

pub fn numbers(value: &Value) -> Option<Vec<f64>> {
    value.as_array()?.iter().map(Value::as_f64).collect()
}
pub fn color(value: &Value) -> Option<Color> {
    match value {
        Value::String(text) if text.starts_with('#') && Color::html_is_valid(text) => Some(Color::html(text)),
        value => match numbers(value)?[..] {
            [r, g, b] => Some(Color::new(r as f32, g as f32, b as f32, 1.)),
            [r, g, b, a] => Some(Color::new(r as f32, g as f32, b as f32, a as f32)),
            _ => None,
        },
    }
}
/// `#ff8800`, or the numbers if it is brighter than white.
pub fn color_text(color: Color) -> String {
    let parts = [color.r, color.g, color.b, color.a];
    if parts.iter().any(|part| *part > 1.) {
        return told(&json!(parts));
    }
    let [r, g, b, a] = parts.map(|part| (part.clamp(0., 1.) * 255.).round() as u8);
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}
/// Degrees around x, y and z.
pub fn degrees(value: &Value) -> Option<[f64; 3]> {
    let [x, y, z, w] = numbers(value)?[..] else { return None };
    let turn = Quat::new(x as f32, y as f32, z as f32, w as f32);
    let angles = turn.is_normalized().then(|| turn.get_euler() * (180. / std::f64::consts::PI))?;
    Some([angles.x, angles.y, angles.z].map(|n| (f64::from(n) * 1000.).round() / 1000. + 0.))
}
pub fn turn(degrees: [f64; 3]) -> Value {
    let [x, y, z] = degrees.map(|n| (n * std::f64::consts::PI / 180.) as f32);
    let turn = Quat::from_euler(Vec3::new(x, y, z));
    json!([turn.x, turn.y, turn.z, turn.w])
}

/// The lines of a value. `shape` is its type if somebody knows it, and `notes` are the comments of a file by path.
pub struct Maker<'a> {
    pub shapes: &'a Shapes,
    pub notes: &'a BTreeMap<String, String>,
}

impl Maker<'_> {
    /// All fields of a component or a file.
    pub fn rows(&self, value: &Value, shape: Option<&Shape>) -> Vec<Row> {
        match self.row("", "", value, shape, None).kind {
            Kind::Group(rows) => rows,
            // The whole component is one value, such as `at = 3`.
            _ if value.is_null() => Vec::new(),
            _ => vec![self.row("", "value", value, shape, None)],
        }
    }

    fn row(&self, path: &str, name: &str, value: &Value, shape: Option<&Shape>, field: Option<&FieldShape>) -> Row {
        let mut doc = field.map(|field| field.doc.trim().to_owned()).unwrap_or_default();
        if let Some(note) = self.notes.get(path).filter(|note| !doc.contains(note.as_str())) {
            doc = if doc.is_empty() { note.clone() } else { format!("{doc} {note}") };
        }
        if doc.contains("[`") {
            doc = crate::describe::plain(&doc);
        }
        let whole = |shape: Option<&Shape>| matches!(shape, Some(Shape::Whole(_)));
        let (min, max) = field.map_or((None, None), |field| (field.min, field.max));
        let kind = match (shape, value) {
            (Some(Shape::Optional(inner)), Value::Null) => Kind::Empty(self.usual(inner, 4)),
            (Some(Shape::Optional(inner)), _) => self.row(path, name, value, Some(inner), field).kind,
            (_, Value::Bool(_)) => Kind::Switch,
            (Some(Shape::Any) | None, Value::Number(n)) => {
                Kind::Number(Limits { min, max, whole: n.is_i64() || n.is_u64() })
            }
            (shape, Value::Number(_)) => {
                let unsigned = matches!(shape, Some(Shape::Whole(kind)) if kind.starts_with('u'));
                let min = min.or(unsigned.then_some(0.));
                Kind::Number(Limits { min, max, whole: whole(shape) || self.is_whole(shape) })
            }
            (Some(Shape::Vector("Color", _)), _) => Kind::Color,
            (Some(Shape::Vector("Quat", _)), _) if degrees(value).is_some() => Kind::Turn,
            (Some(Shape::Vector(_, count)), Value::Array(_)) => Kind::Vector(*count),
            (Some(Shape::Named(named)), _) => self.named(path, named, value),
            (Some(Shape::Handle(_)), Value::String(_)) => Kind::Entity,
            (Some(Shape::Either(all)), Value::String(_)) if all.iter().any(|one| matches!(one, Shape::Handle(_))) => {
                Kind::Entity
            }
            (Some(Shape::Text), Value::String(_)) => Kind::Text,
            (Some(Shape::Any) | None, Value::String(_)) if color(value).is_some() => Kind::Color,
            (_, Value::String(_)) => Kind::Text,
            (shape, Value::Array(list)) => match numbers(value) {
                _ if is_curve(list) => Kind::Curve,
                Some(all) if (2..=4).contains(&all.len()) => Kind::Vector(all.len()),
                _ => Kind::Group(self.items(path, list, shape)),
            },
            (Some(Shape::Record(_, fields)), Value::Object(map)) => Kind::Group(
                fields
                    .iter()
                    .filter_map(|(key, shape)| Some(self.row(&join(path, key), key, map.get(*key)?, Some(shape), None)))
                    .collect(),
            ),
            (Some(Shape::Map(inner)), Value::Object(map)) => Kind::Group(
                map.iter().map(|(key, value)| self.row(&join(path, key), key, value, Some(inner), None)).collect(),
            ),
            (_, Value::Object(map)) => {
                Kind::Group(map.iter().map(|(key, value)| self.row(&join(path, key), key, value, None, None)).collect())
            }
            (_, Value::Null) => Kind::Fixed,
        };
        Row { path: path.into(), name: spoken(name), doc, kind, value: value.clone() }
    }

    fn items(&self, path: &str, list: &[Value], shape: Option<&Shape>) -> Vec<Row> {
        // The colours over a life: two short lines for each, and not a group with a group in it.
        if list.iter().all(is_stop) {
            let part = |i: usize, part: usize, name: &str| {
                let row = self.row(&format!("{path}/{i}/{part}"), name, &list[i][part], None, None);
                let limits = Limits { min: Some(0.), max: Some(1.), whole: false };
                Row { kind: if part == 0 { Kind::Number(limits) } else { Kind::Color }, ..row }
            };
            let of = |i| [part(i, 1, &format!("colour_{}", i + 1)), part(i, 0, &format!("place_{}", i + 1))];
            return (0..list.len()).flat_map(of).collect();
        }
        let of = |i: usize| match shape {
            Some(Shape::List(inner) | Shape::Array(inner, _)) => Some(&**inner),
            Some(Shape::Tuple(all)) => all.get(i),
            _ => None,
        };
        let name = |i: usize, value: &Value| {
            let own = ["name", "id"].iter().find_map(|key| value.get(key)?.as_str());
            own.map_or_else(|| format!("{}", i + 1), str::to_owned)
        };
        let row =
            |(i, value): (usize, &Value)| self.row(&join(path, &i.to_string()), &name(i, value), value, of(i), None);
        list.iter().enumerate().map(row).collect()
    }

    /// A type of its own around a whole number.
    fn is_whole(&self, shape: Option<&Shape>) -> bool {
        let Some(Shape::Named(name)) = shape else { return false };
        match self.shapes.get(name).map(|shape| &shape.kind) {
            Some(TypeKind::Struct { fields, .. }) => {
                matches!(&fields[..], [one] if matches!(one.shape, Shape::Whole(_)))
            }
            _ => false,
        }
    }

    fn named(&self, path: &str, name: &str, value: &Value) -> Kind {
        let Some(shape) = self.shapes.get(name) else { return Kind::Fixed };
        match &shape.kind {
            TypeKind::Struct { list, fields } => {
                let rows = self.fields(path, name, *list, fields, value);
                match (&rows[..], &fields[..]) {
                    ([], [only]) if !value.is_object() && !value.is_array() => {
                        self.row(path, "", value, Some(&only.shape), Some(only)).kind
                    }
                    _ => Kind::Group(rows),
                }
            }
            TypeKind::Enum { variants } => {
                let own = match value {
                    Value::String(own) => own.as_str(),
                    Value::Object(map) if map.len() == 1 => map.keys().next().map_or("", String::as_str),
                    // A short form that only the type itself can read.
                    _ => return self.row(path, "", value, None, None).kind,
                };
                let options = variants.iter().map(|one| {
                    let inside = match &one.fields[..] {
                        [] => Value::from(one.name),
                        [only] if one.bare => json!({one.name: self.usual_field(only, 4)}),
                        fields if one.list => {
                            json!({one.name: fields.iter().map(|f| self.usual_field(f, 4)).collect::<Vec<_>>()})
                        }
                        fields => json!({one.name: self.usual_fields(fields, 4)}),
                    };
                    (one.name.to_owned(), one.doc.trim().to_owned(), inside)
                });
                let choice = Kind::Choice(options.collect());
                let Some(variant) = variants.iter().find(|one| one.name == own) else { return choice };
                let Some(inner) = value.get(own) else { return choice };
                let below = join(path, own);
                let mut rows = vec![Row {
                    path: path.into(),
                    name: "Kind".into(),
                    doc: variant.doc.trim().into(),
                    kind: choice,
                    value: value.clone(),
                }];
                match &variant.fields[..] {
                    [only] if variant.bare => match self.row(&below, only.name, inner, Some(&only.shape), Some(only)) {
                        Row { kind: Kind::Group(own), .. } => rows.extend(own),
                        row => rows.push(Row { name: spoken(own), ..row }),
                    },
                    fields => rows.extend(self.fields(&below, "", variant.list, fields, inner)),
                }
                Kind::Group(rows)
            }
        }
    }

    fn fields(&self, path: &str, of: &str, list: bool, fields: &[FieldShape], value: &Value) -> Vec<Row> {
        let mut rows = Vec::new();
        for (i, field) in fields.iter().enumerate() {
            if field.transient || self.shapes.remembers(of, field.name) {
                continue;
            }
            let key = if list { i.to_string() } else { field.name.to_owned() };
            let found = if list { value.get(i) } else { value.get(field.name) };
            // A file does not name what has its default.
            let Some(found) = found.or(field.default.as_ref()) else { continue };
            let name = if list { (i + 1).to_string() } else { key.clone() };
            rows.push(self.row(&join(path, &key), &name, found, Some(&field.shape), Some(field)));
        }
        // What nobody has described is shown all the same.
        for (key, value) in value.as_object().into_iter().flatten().filter(|_| !list && of.is_empty()) {
            if !fields.iter().any(|field| field.name == key) {
                rows.push(self.row(&join(path, key), key, value, None, None));
            }
        }
        rows
    }

    fn usual_field(&self, field: &FieldShape, depth: usize) -> Value {
        field.default.clone().unwrap_or_else(|| self.usual(&field.shape, depth))
    }
    fn usual_fields(&self, fields: &[FieldShape], depth: usize) -> Value {
        Value::Object(fields.iter().map(|field| (field.name.to_owned(), self.usual_field(field, depth))).collect())
    }
    /// Something of this type to begin with.
    pub fn usual(&self, shape: &Shape, depth: usize) -> Value {
        match shape {
            Shape::Any | Shape::Optional(_) => Value::Null,
            Shape::Bool => false.into(),
            Shape::Whole(_) => 1.into(),
            Shape::Number => json!(1.0),
            Shape::Text | Shape::Handle(_) => "".into(),
            Shape::Vector("Color", _) => json!([1.0, 1.0, 1.0, 1.0]),
            Shape::Vector("Quat", _) => json!([0.0, 0.0, 0.0, 1.0]),
            Shape::Vector(_, count) => vec![json!(0.0); *count].into(),
            Shape::Array(inner, count) => vec![self.usual(inner, depth); *count].into(),
            Shape::Tuple(all) => all.iter().map(|one| self.usual(one, depth)).collect(),
            Shape::Either(all) => all.first().map_or(Value::Null, |one| self.usual(one, depth)),
            Shape::Record(_, all) => {
                Value::Object(all.iter().map(|(key, one)| ((*key).to_owned(), self.usual(one, depth))).collect())
            }
            Shape::List(_) => json!([]),
            Shape::Map(_) => json!({}),
            Shape::Named(_) if depth == 0 => Value::Null,
            Shape::Named(name) => match self.shapes.get(name).map(|shape| &shape.kind) {
                Some(TypeKind::Struct { list: false, fields }) => self.usual_fields(fields, depth - 1),
                Some(TypeKind::Struct { fields, .. }) => {
                    fields.iter().map(|field| self.usual_field(field, depth - 1)).collect()
                }
                Some(TypeKind::Enum { variants }) => {
                    let plain = variants.iter().find(|one| one.fields.is_empty());
                    plain.map_or(Value::Null, |one| one.name.into())
                }
                None => Value::Null,
            },
        }
    }
}

/// A colour and where it stands from 0 to 1.
fn is_stop(value: &Value) -> bool {
    let Some([at, own]) = value.as_array().map(Vec::as_slice) else { return false };
    at.as_f64().is_some_and(|at| (0. ..=1.).contains(&at)) && own.is_string() && color(own).is_some()
}

fn is_curve(list: &[Value]) -> bool {
    let points: Option<Vec<[f64; 2]>> = list
        .iter()
        .map(|point| match numbers(point)?[..] {
            [at, value] => Some([at, value]),
            _ => None,
        })
        .collect();
    points.is_some_and(|points| {
        points.len() > 1
            && points.iter().all(|point| (0. ..=1.).contains(&point[0]))
            && points.windows(2).all(|two| two[0][0] <= two[1][0])
    })
}

pub fn join(at: &str, key: &str) -> String {
    if at.is_empty() { key.to_owned() } else { format!("{at}/{key}") }
}

/// The value at a path of keys and numbers.
pub fn value_at<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('/').filter(|step| !step.is_empty()).try_fold(value, |value, step| match value {
        Value::Array(list) => list.get(step.parse::<usize>().ok()?),
        value => value.get(step),
    })
}

/// The same for the state of a game, which keeps numbers with fewer digits than a file has.
pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            a == b || a.as_f64().zip(b.as_f64()).is_some_and(|(a, b)| a as f32 == b as f32)
        }
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(key, a)| b.get(key).is_some_and(|b| same(a, b)))
        }
        (a, b) => a == b,
    }
}
