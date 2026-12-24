use crate::Value;

/// A part that differs between two states. `null` where it does not exist.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub path: String,
    pub before: Value,
    pub after: Value,
}

/// What differs between two values of [`find`](crate::find) or [`Reflect::value`](crate::Reflect::to_value):
/// the smallest parts, except that a list of numbers such as a position is one part.
pub fn diff(before: &Value, after: &Value) -> Vec<Change> {
    let mut changes = Vec::new();
    compare(before, after, String::new(), &mut changes);
    changes
}

fn compare(before: &Value, after: &Value, path: String, changes: &mut Vec<Change>) {
    if before == after {
        return;
    }
    let join = |key: &str| if path.is_empty() { key.to_owned() } else { format!("{path}/{key}") };
    match (before, after) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, old) in a {
                compare(old, b.get(key).unwrap_or(&Value::Null), join(key), changes);
            }
            for (key, new) in b.iter().filter(|(key, _)| !a.contains_key(*key)) {
                compare(&Value::Null, new, join(key), changes);
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() > 4 || !a.iter().chain(b).all(Value::is_number) => {
            for i in 0..a.len().max(b.len()) {
                let part = |list: &[Value]| list.get(i).cloned().unwrap_or(Value::Null);
                compare(&part(a), &part(b), join(&i.to_string()), changes);
            }
        }
        _ => changes.push(Change { path, before: before.clone(), after: after.clone() }),
    }
}
