use crate::implement::number;
use crate::{Map, Reflect, Value, look::advice, same_name};
use agentengine_core::{Fault, Result};
use std::any::Any;
use std::borrow::Cow;
use std::sync::Arc;

static NULL: Value = Value::Null;

/// Something that does not fit, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Keys joined by `/`, from the value that was read.
    pub path: String,
    /// The key below `path` that does not exist, if that is the problem. It leads to the line.
    pub key: Option<String>,
    pub cause: String,
    pub fix: String,
}

/// Collects every problem of one input instead of only the first.
pub struct Reader {
    strict: bool,
    quiet: bool,
    path: Vec<String>,
    problems: Vec<Problem>,
    notes: Vec<String>,
    context: Vec<Arc<dyn Any + Send + Sync>>,
}

impl Reader {
    fn new(strict: bool, quiet: bool) -> Self {
        Self { strict, quiet, path: Vec::new(), problems: Vec::new(), notes: Vec::new(), context: Vec::new() }
    }
    /// For what somebody has written: unknown and missing fields are problems.
    pub fn strict() -> Self {
        Self::new(true, false)
    }
    /// For what an older version may have saved.
    pub fn tolerant() -> Self {
        Self::new(false, false)
    }
    #[doc(hidden)]
    pub fn quiet(strict: bool) -> Self {
        Self::new(strict, true)
    }
    pub fn is_strict(&self) -> bool {
        self.strict
    }

    /// Something that a type needs to read its values, such as the components that exist.
    pub fn give<T: Any + Send + Sync>(mut self, context: Arc<T>) -> Self {
        self.context.push(context);
        self
    }
    /// The same for as long as `read` runs.
    pub fn giving<T: Any + Send + Sync, R>(&mut self, context: Arc<T>, read: impl FnOnce(&mut Self) -> R) -> R {
        self.context.push(context);
        let result = read(self);
        self.context.pop();
        result
    }
    pub fn context<T: Any + Send + Sync>(&self) -> Option<Arc<T>> {
        self.context.iter().rev().find_map(|c| c.clone().downcast().ok())
    }

    /// Read a part. Its problems get this key.
    pub fn within<R>(&mut self, key: &str, read: impl FnOnce(&mut Self) -> R) -> R {
        if self.quiet {
            return read(self);
        }
        self.path.push(key.to_owned());
        let result = read(self);
        self.path.pop();
        result
    }

    pub fn problem(&mut self, cause: impl Into<String>, fix: impl Into<String>) {
        self.add(None, cause.into(), fix.into());
    }
    pub(crate) fn add(&mut self, key: Option<&str>, cause: String, fix: String) {
        if self.quiet {
            // Only whether there is one matters.
            if self.problems.is_empty() {
                self.problems.push(Problem {
                    path: String::new(),
                    key: None,
                    cause: String::new(),
                    fix: String::new(),
                });
            }
            return;
        }
        self.problems.push(Problem { path: self.path.join("/"), key: key.map(str::to_owned), cause, fix });
    }
    pub fn note(&mut self, note: impl Into<String>) {
        if !self.quiet {
            self.notes.push(format!("{}: {}", self.path.join("/"), note.into()));
        }
    }
    pub fn notes(&self) -> &[String] {
        &self.notes
    }
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }
    /// For whoever knows better what to do about them.
    pub fn problems_mut(&mut self) -> &mut [Problem] {
        &mut self.problems
    }
    /// Where it reads now, as in [`Problem::path`].
    pub fn path(&self) -> String {
        self.path.join("/")
    }
    pub fn take_problems(&mut self) -> Vec<Problem> {
        std::mem::take(&mut self.problems)
    }

    /// One fault for all problems.
    pub fn finish(self) -> Result<()> {
        let mut problems = self.problems.into_iter();
        let Some(first) = problems.next() else { return Ok(()) };
        let line = |p: &Problem| if p.path.is_empty() { p.cause.clone() } else { format!("{}: {}", p.path, p.cause) };
        let mut fault = Fault::new(line(&first)).fix(first.fix);
        for problem in problems {
            fault.cause += &format!("\n{}", line(&problem));
            // The same advice does for all.
            if !problem.fix.is_empty() && problem.fix != fault.fix {
                fault.cause += &format!(" (fix: {})", problem.fix);
            }
        }
        Err(fault)
    }

    /// The input has another type.
    pub fn expected(&mut self, what: &str, found: &Value) {
        let mut found = found.to_string();
        if found.len() > 80 {
            found.truncate(found.floor_char_boundary(77));
            found += "...";
        }
        self.problem(format!("expected {what}, found {found}"), "");
    }

    fn no_fields(&mut self, whole: &str, known: &[&str], found: &Value) {
        self.expected(&format!("the fields of `{whole}`"), found);
        if let Some(problem) = self.problems.last_mut().filter(|_| !self.quiet && !known.is_empty()) {
            problem.fix = format!("name them: {}", known.join(", "));
        }
    }

    /// A name that does not exist. For a save this is only a note.
    pub fn unknown(&mut self, whole: &str, key: &str, known: &[&str]) {
        let cause = format!("`{whole}` has no `{key}`");
        if !self.strict {
            return self.note(cause);
        }
        self.add(Some(key), cause, advice(key, known.iter().copied()));
    }

    /// A variant that does not exist cannot be left out, not even in a save.
    pub fn no_variant(&mut self, whole: &str, key: &str, known: &[&str]) {
        self.add(Some(key), format!("`{whole}` has no `{key}`"), advice(key, known.iter().copied()));
    }

    /// Whether a value that somebody has written is within the limits of its field. A save is not
    /// checked: Rust code can go past a limit, and what a game has saved must load.
    pub fn range(&mut self, value: &(impl Reflect + ?Sized), min: Option<f64>, max: Option<f64>) -> bool {
        if !self.strict {
            return true;
        }
        // A vector has to fit in each of its parts.
        let value = value.to_value();
        let fits = |n: f64| min.is_none_or(|min| n >= min) && max.is_none_or(|max| n <= max);
        let fits = match &value {
            Value::Array(list) => list.iter().filter_map(number).all(fits),
            other => number(other).is_none_or(fits),
        };
        if fits {
            return true;
        }
        let fix = match (min, max) {
            (Some(min), Some(max)) => format!("use {min} to {max}"),
            (Some(min), None) => format!("use at least {min}"),
            (None, Some(max)) => format!("use at most {max}"),
            (None, None) => String::new(),
        };
        self.problem(format!("{value} is out of range"), fix);
        false
    }

    /// Nothing may be given for a variant without fields.
    pub fn nothing(&mut self, value: &Value) -> bool {
        let empty = value.is_null() || value.as_object().is_some_and(Map::is_empty) || *value == Value::Bool(true);
        if !empty {
            self.expected("nothing", value);
        }
        empty
    }

    /// The fields of `value` by name. Those of a list are called `0`, `1` and so on.
    pub fn map<'v>(
        &mut self,
        whole: &str,
        known: &[&str],
        list: bool,
        value: &'v Value,
    ) -> Option<Cow<'v, Map<String, Value>>> {
        let map = match value {
            Value::Null => return Some(Cow::Owned(Map::new())),
            Value::Object(map) => Cow::Borrowed(map),
            Value::Array(items) if list => {
                Cow::Owned(items.iter().enumerate().map(|(i, item)| (i.to_string(), item.clone())).collect())
            }
            other => {
                self.no_fields(whole, known, other);
                return None;
            }
        };
        for key in map.keys().filter(|key| !known.contains(&key.as_str())) {
            self.unknown(whole, key, known);
        }
        Some(map)
    }

    /// One field of [`map`](Self::map).
    pub fn field<T: Reflect>(
        &mut self,
        map: &Map<String, Value>,
        key: &str,
        was: &[&str],
        missing: impl FnOnce() -> Option<T>,
    ) -> Option<T> {
        let found = map.get(key).or_else(|| was.iter().find_map(|old| map.get(*old)));
        if let Some(value) = found {
            return self.within(key, |reader| T::from_value(value, reader));
        }
        let default = missing();
        if default.is_none() {
            self.within(key, |r| r.problem("is missing", "give it a value, or its type a `#[reflect(default = ...)]`"));
        }
        default
    }

    /// Change fields: those that an object names, or the one that the path leads to.
    pub fn fields(
        &mut self,
        whole: &str,
        known: &[&str],
        list: bool,
        path: &[&str],
        value: &Value,
        apply: &mut dyn FnMut(&str, &[&str], &Value, &mut Self) -> bool,
    ) {
        if let Some((key, rest)) = path.split_first() {
            if !apply(key, rest, value, self) {
                self.add(Some(key), format!("`{whole}` has no `{key}`"), advice(key, known.iter().copied()));
            }
            return;
        }
        if value.is_null() {
            return self.no_fields(whole, known, value);
        }
        // `map` has already told of those that do not exist.
        if let Some(map) = self.map(whole, known, list, value) {
            for (key, value) in map.iter() {
                apply(key, &[], value, self);
            }
        }
    }

    /// Which variant of an enum is meant: `"stop"` or `{"go": {"speed": 3}}`. The name comes back
    /// as it is among the known ones, or in a save as the new one of an old name in `was`.
    pub fn choice<'v>(
        &mut self,
        whole: &str,
        known: &[&'static str],
        was: &[(&str, &'static str)],
        path: &'v [&'v str],
        value: &'v Value,
    ) -> Option<(&'v str, &'v [&'v str], &'v Value)> {
        let (key, rest, value) = match (path.split_first(), value) {
            (Some((key, rest)), value) => (*key, rest, value),
            (None, Value::String(key)) => (key.as_str(), path, &NULL),
            (None, Value::Object(map)) if map.len() == 1 => {
                let (key, value) = map.iter().next()?;
                (key.as_str(), path, value)
            }
            (None, other) => {
                self.expected(&format!("one of {} for `{whole}`", known.join(", ")), other);
                return None;
            }
        };
        if let Some(key) = exact(known, key) {
            return Some((key, rest, value));
        }
        if self.strict {
            self.unknown(whole, key, known);
            return None;
        }
        let old = was.iter().find(|(old, _)| *old == key).or_else(|| was.iter().find(|(old, _)| same_name(old, key)));
        Some((old.map_or(key, |(_, new)| new), rest, value))
    }
}

/// The name among these that is meant. `v1_10` is not `v11_0`, so the same letters come first.
pub fn exact(known: &[&'static str], name: &str) -> Option<&'static str> {
    known.iter().find(|k| **k == name).or_else(|| known.iter().find(|k| same_name(k, name))).copied()
}
