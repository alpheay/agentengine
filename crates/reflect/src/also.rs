//! A number that can be written in two ways.
use crate::{Map, Reader, Reflect, Value};

/// Another way to write a field that is a number: a `lens` in millimetres for a `fov` in degrees.
///
/// Only the field is state. The other key reads and changes it wherever somebody writes a name: in files, in paths and
/// in commands. So nothing can ever say two different things, and saves and recordings know nothing of it.
///
/// ```
/// use agentengine_reflect::{Also, Reflect, find, write};
///
/// const KNOTS: Also = Also {
///     key: "knots",
///     doc: "The speed as sailors say it.",
///     min: 0.,
///     max: 100.,
///     read: |knots| knots * 0.5144,
///     show: |speed| (speed / 0.5144 * 100.).round() / 100.,
/// };
/// #[derive(Reflect)]
/// struct Ship {
///     /// In metres per second.
///     #[reflect(also = KNOTS)]
///     speed: f64,
/// }
/// let mut ship = Ship { speed: 0. };
/// write(&mut ship, "knots", "10").unwrap();
/// assert_eq!((ship.speed, find(&ship, "knots").unwrap()[0].1.as_f64()), (5.144, Some(10.)));
/// assert_eq!(ship.to_save().to_string(), r#"{"speed":5.144}"#);
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Also {
    pub key: &'static str,
    pub doc: &'static str,
    /// The limits of what can be written.
    pub min: f64,
    pub max: f64,
    /// The number of the field for what was written.
    pub read: fn(f64) -> f64,
    /// What to write for the number of the field. Round it: 35 shall be 35 again.
    pub show: fn(f64) -> f64,
}

impl Also {
    fn number(&self, value: &Value, reader: &mut Reader) -> Option<Value> {
        let written = f64::from_value(value, reader)?;
        reader.range(&written, Some(self.min), Some(self.max)).then(|| (self.read)(written).into())
    }

    /// Whether only one of the two is there.
    #[doc(hidden)]
    pub fn alone(&self, key: &str, value: &Value, reader: &mut Reader) -> bool {
        let both = value.as_object().is_some_and(|map| map.contains_key(key) && map.contains_key(self.key));
        if both {
            let cause = format!("`{}` is another way to write `{key}`, and here are both", self.key);
            reader.add(Some(self.key), cause, "keep the one that is meant".into());
        }
        !both
    }

    /// The field from an object that has this key. `None` if it has not.
    #[doc(hidden)]
    pub fn find<T: Reflect>(&self, map: &Map<String, Value>, reader: &mut Reader) -> Option<Option<T>> {
        let value = map.get(self.key)?;
        Some(reader.within(self.key, |reader| T::from_value(&self.number(value, reader)?, reader)))
    }

    #[doc(hidden)]
    pub fn set(&self, field: &mut dyn Reflect, path: &[&str], value: &Value, reader: &mut Reader) {
        reader.within(self.key, |reader| {
            // Below a number is nothing, and the number itself says so best.
            let number = if path.is_empty() { self.number(value, reader) } else { Some(value.clone()) };
            number.into_iter().for_each(|number| field.set_at(path, &number, reader));
        });
    }

    #[doc(hidden)]
    pub fn shown(&self, field: &dyn Reflect) -> f64 {
        (self.show)(field.to_value().as_f64().unwrap_or(f64::NAN))
    }
}
