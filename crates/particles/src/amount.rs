//! Numbers and colours that differ between particles and change over their life.
use agentengine_core::Color;
use agentengine_reflect::{FieldShape, Reader, Reflect, Shape, Shapes, StateHash, TypeKind, Value, json};

/// Points from 0 to 1 with straight lines between them. Without points it is 1 everywhere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve(Vec<(f32, f32)>);

impl Curve {
    /// Times must grow. `Curve::new([(0., 0.), (0.2, 1.), (1., 0.)])`
    pub fn new(points: impl Into<Vec<(f32, f32)>>) -> Self {
        Self(points.into())
    }
    pub fn points(&self) -> &[(f32, f32)] {
        &self.0
    }
    pub fn at(&self, time: f32) -> f32 {
        between(&self.0, time, |a, b, t| a + (b - a) * t).unwrap_or(1.)
    }
    /// The largest and the smallest value.
    pub fn limits(&self) -> (f32, f32) {
        let values = self.0.iter().map(|p| p.1);
        if self.0.is_empty() {
            return (1., 1.);
        }
        (values.clone().fold(f32::INFINITY, f32::min), values.fold(f32::NEG_INFINITY, f32::max))
    }
    /// The area below the curve from 0 to `time`.
    pub fn area(&self, time: f64) -> f64 {
        let time = time.clamp(0., 1.);
        let (Some(first), Some(last)) = (self.0.first(), self.0.last()) else { return time };
        let mut sum = f64::from(first.1) * time.min(f64::from(first.0));
        for pair in self.0.windows(2) {
            let ((a, u), (b, v)) = (pair[0], pair[1]);
            let (a, b, u, v) = (f64::from(a), f64::from(b), f64::from(u), f64::from(v));
            if time > a && b > a {
                let end = time.min(b);
                let at_end = u + (v - u) * (end - a) / (b - a);
                sum += (end - a) * (u + at_end) * 0.5;
            }
        }
        sum + f64::from(last.1) * (time - f64::from(last.0)).max(0.)
    }
}
impl<const N: usize> From<[(f32, f32); N]> for Curve {
    fn from(points: [(f32, f32); N]) -> Self {
        Self(points.into())
    }
}

/// The value at a time. The ends reach beyond the first and the last point.
fn between<T: Copy>(points: &[(f32, T)], time: f32, mix: impl Fn(T, T, f32) -> T) -> Option<T> {
    let (first, last) = (points.first()?, points.last()?);
    let after = points.iter().position(|p| p.0 > time);
    Some(match after {
        Some(0) => first.1,
        None => last.1,
        Some(i) => {
            let (a, b) = (points[i - 1], points[i]);
            mix(a.1, b.1, (time - a.0) / (b.0 - a.0))
        }
    })
}

/// Read `[[0, x], [0.5, y], [1, z]]`, or `[x, y, z]` at equal distances.
fn points<T>(
    value: &Value,
    reader: &mut Reader,
    what: &str,
    is_pair: impl Fn(&Value) -> bool,
    read: impl Fn(&Value, &mut Reader) -> Option<T>,
) -> Option<Vec<(f32, T)>> {
    let Some(list) = value.as_array().filter(|list| !list.is_empty()) else {
        reader.expected(&format!("{what} over time, such as [[0, ...], [0.5, ...], [1, ...]]"), value);
        return None;
    };
    let mut result = Some(Vec::with_capacity(list.len()));
    let mut before = -1.;
    for (i, item) in list.iter().enumerate() {
        let point = reader.within(&i.to_string(), |reader| {
            if !is_pair(item) {
                let time = if list.len() == 1 { 0. } else { i as f32 / (list.len() - 1) as f32 };
                return Some((time, read(item, reader)?));
            }
            let pair = item.as_array()?;
            let time = f32::from_value(&pair[0], reader)?;
            if !(0. ..=1.).contains(&time) || time <= before {
                reader.problem(
                    format!("the time {time} is not between 0 and 1, or not after the one before it"),
                    "give times that grow from 0 (birth) to 1 (death)",
                );
                return None;
            }
            before = time;
            Some((time, read(&pair[1], reader)?))
        });
        match (point, &mut result) {
            (Some(point), Some(list)) => list.push(point),
            _ => result = None,
        }
    }
    result
}

fn pair_of_numbers(value: &Value) -> bool {
    value.as_array().is_some_and(|pair| pair.len() == 2 && pair.iter().all(Value::is_number))
}

macro_rules! whole {
    () => {
        fn to_save(&self) -> Value {
            self.to_value()
        }
        fn copy_state(&self, _: &mut Reader) -> Option<Self> {
            Some(self.clone())
        }
        fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
            if !path.is_empty() {
                return reader.problem("this value is set as a whole", "end the path before it");
            }
            if let Some(new) = Self::from_value(value, reader) {
                *self = new;
            }
        }
    };
}

impl Reflect for Curve {
    whole!();
    fn to_value(&self) -> Value {
        self.0.iter().map(|(t, v)| json!([t.to_value(), v.to_value()])).collect()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        self.0.hash_state(hash);
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        if value.as_array().is_some_and(Vec::is_empty) {
            return Some(Self::default());
        }
        points(value, reader, "numbers", pair_of_numbers, f32::from_value).map(Self)
    }
    fn when_absent(_: bool) -> Option<Self> {
        Some(Self::default())
    }
    fn describe(_: &mut Shapes) -> Shape {
        Shape::List(Box::new(Shape::Tuple(vec![Shape::Number, Shape::Number])))
    }
}

/// A number of a particle: `0.5`, one from a range for each particle as `[0.2, 0.5]`, or either of them
/// times a curve over its life: `{ value = 0.5, over_life = [[0, 0], [0.2, 1], [1, 0]] }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Amount {
    pub low: f32,
    pub high: f32,
    pub over_life: Curve,
}

impl Amount {
    /// The largest and the smallest value at any time.
    pub fn limits(&self) -> (f32, f32) {
        let (low, high) = self.over_life.limits();
        let all = [self.low * low, self.low * high, self.high * low, self.high * high];
        (all.into_iter().fold(f32::INFINITY, f32::min), all.into_iter().fold(f32::NEG_INFINITY, f32::max))
    }
    pub fn over_life(mut self, curve: impl Into<Curve>) -> Self {
        self.over_life = curve.into();
        self
    }
}
impl From<f32> for Amount {
    fn from(value: f32) -> Self {
        [value, value].into()
    }
}
impl From<[f32; 2]> for Amount {
    fn from([low, high]: [f32; 2]) -> Self {
        Self { low, high, over_life: Curve::default() }
    }
}

const AMOUNT: &str = "A number that can differ between particles and change over their life.\n\
`0.5`, `[0.2, 0.5]` for one from this range, or `{ value = 0.5, over_life = [[0, 1], [1, 0]] }`,\n\
where the curve from birth (0) to death (1) multiplies the value. Only the curve is enough too: `[[0, 1], [1, 0]]`.";

impl Reflect for Amount {
    whole!();
    fn to_value(&self) -> Value {
        let value = if self.low == self.high {
            self.low.to_value()
        } else {
            json!([self.low.to_value(), self.high.to_value()])
        };
        if self.over_life.0.is_empty() {
            return value;
        }
        json!({ "value": value, "over_life": self.over_life.to_value() })
    }
    fn hash_state(&self, hash: &mut StateHash) {
        hash.float32(self.low);
        hash.float32(self.high);
        self.over_life.hash_state(hash);
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        match value {
            Value::Object(_) => {
                let map = reader.map("Amount", &["value", "over_life"], false, value)?;
                let curve = reader.field(&map, "over_life", &[], || Some(Curve::default()));
                let start = match map.get("value") {
                    None => Some(Self::from(1.)),
                    Some(value) => reader.within("value", |reader| {
                        if value.is_object() {
                            reader.expected("a number or [low, high]", value);
                            return None;
                        }
                        Self::from_value(value, reader)
                    }),
                };
                Some(Self { over_life: curve?, ..start? })
            }
            Value::Array(_) if pair_of_numbers(value) => <[f32; 2]>::from_value(value, reader).map(Self::from),
            Value::Array(list) if list.first().is_some_and(Value::is_array) => {
                Curve::from_value(value, reader).map(|curve| Self::from(1.).over_life(curve))
            }
            Value::Array(_) => {
                reader.expected("a number, [low, high] or { value = ..., over_life = [[0, 1], [1, 0]] }", value);
                None
            }
            _ => f32::from_value(value, reader).map(Self::from),
        }
    }
    fn when_absent(strict: bool) -> Option<Self> {
        (!strict).then(|| Self::from(1.))
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        described::<Self>(shapes, "Amount", AMOUNT, |shapes| {
            [("value", Shape::Number, "Or a range `[low, high]`."), ("over_life", Curve::describe(shapes), "")].into()
        })
    }
}

fn described<T>(
    shapes: &mut Shapes,
    name: &str,
    doc: &'static str,
    fields: impl FnOnce(&mut Shapes) -> Vec<(&'static str, Shape, &'static str)>,
) -> Shape {
    shapes.named(std::any::type_name::<T>(), name, doc, |shapes| {
        let field = |(name, shape, doc)| FieldShape {
            name,
            doc,
            shape,
            default: Some(Value::Null),
            min: None,
            max: None,
            transient: false,
            added: false,
        };
        TypeKind::Struct { list: false, fields: fields(shapes).into_iter().map(field).collect() }
    })
}

/// The colour of a particle.
#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    One(Color),
    /// Each particle has a mixture of the two.
    Between(Color, Color),
    /// Each particle has one of them.
    Any(Vec<Color>),
}

/// The colour of a particle: `"orange"`, a mixture for each particle as `["red", "yellow"]`, one of several as
/// `{ any = ["red", "blue"] }`, and over its life `{ over_life = ["white", "orange", "#40000000"] }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tint {
    pub start: Start,
    /// Multiplies `start`. Empty: white.
    pub over_life: Vec<(f32, Color)>,
}

impl Tint {
    /// As many as fit into the table of the graphics card.
    pub const MOST: usize = 8;
    pub fn over_life(points: impl Into<Vec<(f32, Color)>>) -> Self {
        Self { start: Start::One(Color::WHITE), over_life: points.into() }
    }
    pub fn at(&self, time: f32) -> Color {
        between(&self.over_life, time, |a, b, t| a.lerp(b, f64::from(t))).unwrap_or(Color::WHITE)
    }
    pub(crate) fn starts(&self) -> Vec<Color> {
        match &self.start {
            Start::One(color) => vec![*color],
            Start::Between(a, b) => vec![*a, *b],
            Start::Any(list) => list.clone(),
        }
    }
}
impl From<Color> for Tint {
    fn from(color: Color) -> Self {
        Self { start: Start::One(color), over_life: Vec::new() }
    }
}

const TINT: &str = "A colour: `\"orange\"`, `\"#ff880080\"` with alpha or `[r, g, b, a]`.\n\
`[\"red\", \"yellow\"]` mixes the two for each particle, and `{ any = [\"red\", \"blue\"] }` gives each one of them.\n\
`{ over_life = [\"white\", \"orange\", \"#40000000\"] }` runs from birth to death. With times:\n\
`[[0, \"white\"], [0.3, \"orange\"], [1, \"#00000000\"]]`. In `{ any = ..., over_life = ... }` the two multiply.";

fn is_color(value: &Value) -> bool {
    value.is_string() || value.as_array().is_some_and(|list| list.first().is_some_and(Value::is_number))
}
/// A time and a colour.
fn is_timed(item: &Value) -> bool {
    item.as_array().is_some_and(|pair| pair.len() == 2 && pair[0].is_number() && is_color(&pair[1]))
}
fn list_of_colors(value: &Value, reader: &mut Reader) -> Option<Vec<Color>> {
    let list = Vec::<Color>::from_value(value, reader)?;
    if list.is_empty() || list.len() > Tint::MOST {
        reader.problem(format!("{} colours to choose from", list.len()), format!("give 1 to {}", Tint::MOST));
        return None;
    }
    Some(list)
}

impl Reflect for Tint {
    whole!();
    fn to_value(&self) -> Value {
        let start = match &self.start {
            Start::One(color) => color.to_value(),
            Start::Between(a, b) => json!([a.to_value(), b.to_value()]),
            Start::Any(list) => json!({ "any": list.to_value() }),
        };
        if self.over_life.is_empty() {
            return start;
        }
        let over: Vec<Value> = self.over_life.iter().map(|(t, c)| json!([t.to_value(), c.to_value()])).collect();
        match &self.start {
            Start::One(color) if *color == Color::WHITE => json!({ "over_life": over }),
            Start::Any(list) => json!({ "any": list.to_value(), "over_life": over }),
            _ => json!({ "value": start, "over_life": over }),
        }
    }
    fn hash_state(&self, hash: &mut StateHash) {
        self.starts().hash_state(hash);
        self.over_life.hash_state(hash);
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        if is_color(value) || !matches!(value, Value::Array(_) | Value::Object(_)) {
            return Color::from_value(value, reader).map(Self::from);
        }
        let over_life =
            |list: &Value, reader: &mut Reader| points(list, reader, "colours", is_timed, Color::from_value);
        if value.as_array().is_some_and(|list| list.first().is_some_and(is_timed)) {
            return over_life(value, reader).map(Self::over_life);
        }
        if value.is_array() {
            let list = Vec::<Color>::from_value(value, reader)?;
            let [a, b] = list[..] else {
                reader.expected("two colours to mix; for one of several write { any = [...] }", value);
                return None;
            };
            return Some(Self { start: Start::Between(a, b), over_life: Vec::new() });
        }
        let map = reader.map("Tint", &["value", "any", "over_life"], false, value)?;
        let start = match (map.get("value"), map.get("any")) {
            (Some(_), Some(_)) => {
                reader.problem("both `value` and `any`", "give one of them");
                None
            }
            (Some(value), None) if value.is_object() => reader.within("value", |reader| {
                reader.expected("a colour or two colours", value);
                None
            }),
            (Some(value), None) => reader.within("value", |r| Self::from_value(value, r)).map(|tint| tint.start),
            (None, Some(list)) => reader.within("any", |reader| list_of_colors(list, reader)).map(Start::Any),
            (None, None) => Some(Start::One(Color::WHITE)),
        };
        let over_life = match map.get("over_life") {
            None => Some(Vec::new()),
            Some(list) => reader.within("over_life", |reader| over_life(list, reader)),
        };
        Some(Self { start: start?, over_life: over_life? })
    }
    fn when_absent(strict: bool) -> Option<Self> {
        (!strict).then(|| Color::WHITE.into())
    }
    fn describe(shapes: &mut Shapes) -> Shape {
        let color = || Shape::Vector("Color", 4);
        described::<Self>(shapes, "Tint", TINT, |_| {
            vec![
                ("value", color(), "Or two colours to mix."),
                ("any", Shape::List(Box::new(color())), ""),
                ("over_life", Shape::List(Box::new(color())), "Or pairs `[time, colour]`."),
            ]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentengine_reflect::parse;

    #[test]
    fn every_form_reads_and_writes_the_same() {
        for value in [
            json!(0.5),
            json!([0.25, 0.5]),
            json!({ "value": 0.5, "over_life": [[0., 1.], [1., 0.]] }),
            json!({ "value": [1., 2.], "over_life": [[0., 1.], [0.25, 3.]] }),
        ] {
            assert_eq!(parse::<Amount>(&value).unwrap().to_value(), value);
        }
        let short = parse::<Amount>(&json!({ "over_life": [0, 1, 0] })).unwrap();
        assert_eq!(short.over_life.points(), [(0., 0.), (0.5, 1.), (1., 0.)]);
        assert_eq!((short.over_life.at(0.25), short.over_life.at(2.)), (0.5, 0.));
        for value in [json!("red"), json!(["red", "blue"]), json!([1, 0.5, 0]), json!({ "any": ["red", "#0f0"] })] {
            let tint = parse::<Tint>(&value).unwrap();
            assert_eq!(parse::<Tint>(&tint.to_value()).unwrap(), tint);
        }
        let fire =
            parse::<Tint>(&json!({ "over_life": [[0, "white"], [0.5, [1, 0.5, 0]], [1, "#00000000"]] })).unwrap();
        assert_eq!(fire.at(0.25), Color::new(1., 0.75, 0.5, 1.));
        assert_eq!(parse::<Tint>(&fire.to_value()).unwrap(), fire);
        assert_eq!(parse::<Tint>(&fire.to_value()["over_life"]).unwrap(), fire);
        assert_eq!(parse::<Amount>(&json!([[0, 0], [0.5, 1], [1, 0]])).unwrap(), short);
    }
    #[test]
    fn mistakes_say_what_is_expected() {
        let cause = |value| parse::<Amount>(&value).unwrap_err().to_string();
        assert!(cause(json!({ "value": 1, "over_live": [0, 1] })).contains("did you mean `over_life`?"));
        assert!(cause(json!({ "over_life": [[0, 1], [0, 2]] })).contains("over_life/1"));
        assert!(cause(json!([1, 2, 3])).contains("[low, high]"));
        assert!(parse::<Tint>(&json!("orangge")).is_err());
        assert!(parse::<Tint>(&json!(["red", "green", "blue"])).unwrap_err().cause.contains("any"));
    }
    #[test]
    fn the_area_counts_what_a_rate_emits() {
        let curve = Curve::new([(0.25, 1.), (0.75, 0.)]);
        assert_eq!(Curve::default().area(0.5), 0.5);
        assert!((curve.area(0.25) - 0.25).abs() < 1e-9);
        assert!((curve.area(1.) - 0.5).abs() < 1e-9);
        assert!((curve.area(0.5) - (0.25 + 0.1875)).abs() < 1e-9);
    }
}
