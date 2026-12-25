//! Values of graph files and animators that can be written in more than one way.
use agentengine_reflect::{Reader, Reflect, Shape, Shapes, StateHash, Value};

/// Read and changed as a whole.
macro_rules! whole {
    ($type:ty, $shape:expr) => {
        fn to_save(&self) -> Value {
            self.to_value()
        }
        fn copy_state(&self, _: &mut Reader) -> Option<Self> {
            Some(self.clone())
        }
        fn set_at(&mut self, path: &[&str], value: &Value, reader: &mut Reader) {
            if let Some(key) = path.first() {
                return reader.problem(format!("there is no `{key}` in a single value"), "end the path before it");
            }
            if let Some(new) = Self::from_value(value, reader) {
                *self = new;
            }
        }
        fn describe(_: &mut Shapes) -> Shape {
            $shape
        }
    };
}

/// What the rules of a graph look at: a number, or something that is so or not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Parameter {
    Number(f64),
    Switch(bool),
}

impl Parameter {
    /// A switch counts as 0 or 1.
    pub fn number(self) -> f64 {
        match self {
            Self::Number(number) => number,
            Self::Switch(on) => f64::from(u8::from(on)),
        }
    }
    pub fn is_on(self) -> bool {
        self.number() != 0.0
    }
}

impl From<f64> for Parameter {
    fn from(number: f64) -> Self {
        Self::Number(number)
    }
}
impl From<f32> for Parameter {
    fn from(number: f32) -> Self {
        Self::Number(number.into())
    }
}
impl From<i32> for Parameter {
    fn from(number: i32) -> Self {
        Self::Number(number.into())
    }
}
impl From<bool> for Parameter {
    fn from(on: bool) -> Self {
        Self::Switch(on)
    }
}

impl Reflect for Parameter {
    fn to_value(&self) -> Value {
        match self {
            Self::Number(number) => number.to_value(),
            Self::Switch(on) => (*on).into(),
        }
    }
    fn hash_state(&self, hash: &mut StateHash) {
        match self {
            Self::Number(number) => number.hash_state(hash),
            Self::Switch(on) => hash.word(2 + u64::from(*on)),
        }
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let switch = value.as_bool().or(match value.as_str() {
            Some("true") => Some(true),
            Some("false") => Some(false),
            _ => None,
        });
        if let Some(on) = switch {
            return Some(Self::Switch(on));
        }
        let number = value.as_f64().or_else(|| value.as_str()?.parse().ok());
        // A game can have divided by 0, and what it has saved must load.
        let number = number.filter(|n| !n.is_nan() || !reader.is_strict());
        if number.is_none() {
            reader.expected("a number, true or false", value);
        }
        number.map(Self::Number)
    }
    whole!(Self, Shape::Any);
}

/// How a parameter begins: a number, a switch, `"trigger"` for something that happens once, or `"told"` for something
/// that the step of the game knows and writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Beginning {
    Value(Parameter),
    Trigger,
    /// Begins with 0.
    Told,
}

impl Reflect for Beginning {
    fn to_value(&self) -> Value {
        match self {
            Self::Value(value) => value.to_value(),
            Self::Trigger => "trigger".into(),
            Self::Told => "told".into(),
        }
    }
    fn hash_state(&self, hash: &mut StateHash) {
        match self {
            Self::Value(value) => value.hash_state(hash),
            Self::Trigger => hash.word(4),
            Self::Told => hash.word(5),
        }
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        match value.as_str() {
            Some("trigger") => return Some(Self::Trigger),
            Some("told") => return Some(Self::Told),
            _ => {}
        }
        if value.is_string() {
            reader.expected("a number, true, false, \"trigger\" or \"told\"", value);
            return None;
        }
        Parameter::from_value(value, reader).map(Self::Value)
    }
    whole!(Self, Shape::Any);
}

/// A number, or the name of a parameter that gives it.
#[derive(Clone, Debug, PartialEq)]
pub enum Amount {
    Number(f64),
    Parameter(String),
}

impl Reflect for Amount {
    fn to_value(&self) -> Value {
        match self {
            Self::Number(number) => number.to_value(),
            Self::Parameter(name) => name.as_str().into(),
        }
    }
    fn hash_state(&self, hash: &mut StateHash) {
        match self {
            Self::Number(number) => number.hash_state(hash),
            Self::Parameter(name) => name.hash_state(hash),
        }
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        match value {
            Value::String(name) => Some(Self::Parameter(name.clone())),
            other => {
                let number = other.as_f64();
                if number.is_none() {
                    reader.expected("a number or the name of a parameter", other);
                }
                number.map(Self::Number)
            }
        }
    }
    whole!(Self, Shape::Any);
}

/// Where a clip is in a blend space: `1.4`, or `[x, y]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot(pub [f64; 2]);

impl Reflect for Spot {
    fn to_value(&self) -> Value {
        let [x, y] = self.0;
        if y == 0.0 { x.into() } else { vec![x, y].into() }
    }
    fn hash_state(&self, hash: &mut StateHash) {
        self.0.iter().for_each(|n| n.hash_state(hash));
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let number = |value: &Value| value.as_f64().filter(|n| n.is_finite());
        let spot = match value {
            Value::Array(list) if list.len() == 2 => number(&list[0]).zip(number(&list[1])).map(|(x, y)| [x, y]),
            other => number(other).map(|x| [x, 0.0]),
        };
        if spot.is_none() {
            reader.expected("a number, or two numbers [x, y]", value);
        }
        spot.map(Self)
    }
    whole!(Self, Shape::Any);
}

/// One name, or a list of names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names(pub Vec<String>);

impl Reflect for Names {
    fn to_value(&self) -> Value {
        match &self.0[..] {
            [one] => one.as_str().into(),
            list => list.to_vec().into(),
        }
    }
    fn hash_state(&self, hash: &mut StateHash) {
        self.0.hash_state(hash);
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let names = match value {
            Value::String(name) => Some(vec![name.clone()]),
            Value::Array(list) => list.iter().map(|name| name.as_str().map(str::to_owned)).collect(),
            _ => None,
        };
        if names.is_none() {
            reader.expected("a name, or a list of names", value);
        }
        names.map(Self)
    }
    whole!(Self, Shape::Any);
}

/// Times in seconds: `0.4`, or a list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Times(pub Vec<f64>);

impl Reflect for Times {
    fn to_value(&self) -> Value {
        self.0.clone().into()
    }
    fn hash_state(&self, hash: &mut StateHash) {
        self.0.hash_state(hash);
    }
    fn from_value(value: &Value, reader: &mut Reader) -> Option<Self> {
        let times = match value {
            Value::Array(list) => list.iter().map(Value::as_f64).collect(),
            other => other.as_f64().map(|time| vec![time]),
        };
        let times = times.filter(|times: &Vec<f64>| times.iter().all(|t| t.is_finite() && *t >= 0.0));
        if times.is_none() {
            reader.expected("a time in seconds, or a list of times", value);
        }
        times.map(Self)
    }
    whole!(Self, Shape::Any);
}
