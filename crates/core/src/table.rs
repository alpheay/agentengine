//! Tuning tables: TOML or JSON data files compiled into the program, replaceable while it runs.
use crate::{Fault, Result};
use serde::de::DeserializeOwned;
use std::ops::RangeInclusive;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, Ordering};
use toml::de::{DeTable, DeValue};

/// One data file and its parsed contents.
///
/// ```text
/// pub static PARTS: Table<Parts> = Table::new("data/parts.json", include_str!("../data/parts.json"));
/// let mass = PARTS.get().mass[id];
/// ```
///
/// The ending of the path chooses the format: `.toml` for tables people tune, where comments matter,
/// `.json` for bulk data such as ship cells.
///
/// The text is compiled in, so the game needs no files and tests need no setup. A development build
/// calls [`Reload::reload`] when the file changes. References from before a reload stay valid and
/// keep the old values: each reload leaks one copy, which is fine for a tuning session.
///
/// Limits and references that the types cannot express go into a function:
///
/// ```text
/// pub static PARTS: Table<Parts> = Table::new(PATH, TEXT).checked(|parts, problems| {
///     for (i, part) in parts.part.iter().enumerate() {
///         problems.range(format!("part.{i}.mass"), part.mass, 0.1..=500.0);
///         problems.known(format!("part.{i}.metal"), &part.metal, METALS.get().contains_key(&part.metal));
///     }
/// });
/// ```
pub struct Table<T: 'static> {
    path: &'static str,
    text: &'static str,
    check: fn(&T, &mut Problems),
    first: OnceLock<T>,
    newer: AtomicPtr<T>,
}

impl<T: DeserializeOwned + Send + Sync> Table<T> {
    pub const fn new(path: &'static str, text: &'static str) -> Self {
        Self { path, text, check: |_, _| {}, first: OnceLock::new(), newer: AtomicPtr::new(std::ptr::null_mut()) }
    }

    /// Add rules that [`Reload::check`] and a reload apply. They may read other tables.
    pub const fn checked(mut self, check: fn(&T, &mut Problems)) -> Self {
        self.check = check;
        self
    }

    /// The current contents. Panics on the first use when the compiled-in file does not fit its type,
    /// which a test of every table must rule out with [`Reload::check`]. Does not apply the rules of
    /// [`Table::checked`], so two tables may refer to each other.
    pub fn get(&'static self) -> &'static T {
        let newer = self.newer.load(Ordering::Acquire);
        if newer.is_null() {
            return self
                .first
                .get_or_init(|| parse(self.path, self.text).unwrap_or_else(|faults| panic!("{}", list(&faults))));
        }
        // SAFETY: only `reload` stores here, always a leaked `Box<T>` that is never freed or changed.
        #[allow(unsafe_code)]
        unsafe {
            &*newer
        }
    }
}

/// A table whose file can be read again.
pub trait Reload: Sync {
    /// Path from the repository root.
    fn path(&self) -> &'static str;
    /// Everything wrong with the compiled-in file. For the test of a crate's tables.
    fn check(&self) -> Vec<Fault>;
    /// Check and take over new contents. Keeps the old ones on any fault, and returns all of them.
    fn replace(&self, text: &str) -> Result<(), Vec<Fault>>;
    /// The types behind the values with their comments and limits, for a tool that knows this form. `None` if the table
    /// cannot tell.
    fn shape(&self) -> Option<Box<dyn std::any::Any>> {
        None
    }
    /// Like [`Reload::replace`], for callers that want only the first fault.
    fn reload(&self, text: &str) -> Result<()> {
        self.replace(text).map_err(|mut faults| faults.swap_remove(0))
    }
}

impl<T: DeserializeOwned + Send + Sync> Table<T> {
    fn read(&self, text: &str) -> Result<T, Vec<Fault>> {
        let value = parse(self.path, text)?;
        let mut problems = Problems::default();
        (self.check)(&value, &mut problems);
        let faults = problems.faults(self.path, text);
        if faults.is_empty() { Ok(value) } else { Err(faults) }
    }
}

impl<T: DeserializeOwned + Send + Sync> Reload for Table<T> {
    fn path(&self) -> &'static str {
        self.path
    }

    fn check(&self) -> Vec<Fault> {
        self.read(self.text).err().unwrap_or_default()
    }

    fn replace(&self, text: &str) -> Result<(), Vec<Fault>> {
        let next = self.read(text)?;
        self.newer.store(Box::leak(Box::new(next)), Ordering::Release);
        Ok(())
    }
}

fn list(faults: &[Fault]) -> String {
    faults.iter().map(Fault::to_string).collect::<Vec<_>>().join("\n")
}

/// Collects what is wrong with values that have the right types.
///
/// A `key` such as `part.3.mass` leads to the line: names of fields and zero-based positions in lists,
/// separated by dots. If it does not exist, the closest parent is named.
#[derive(Debug, Default)]
pub struct Problems(Vec<(String, Fault)>);

impl Problems {
    pub fn at(&mut self, key: impl Into<String>, cause: impl Into<String>, fix: impl Into<String>) {
        self.0.push((key.into(), Fault::new(cause).fix(fix)));
    }

    /// A number must lie within limits. NaN never does.
    pub fn range(&mut self, key: impl Into<String>, value: f64, allowed: RangeInclusive<f64>) {
        if !allowed.contains(&value) {
            let (low, high) = allowed.into_inner();
            self.at(key, format!("{value} is out of range"), format!("use {low} to {high}"));
        }
    }

    /// A name must refer to something that `exists`.
    pub fn known(&mut self, key: impl Into<String>, name: &str, exists: bool) {
        if !exists {
            self.at(key, format!("nothing is called `{name}`"), "correct the name, or add what it refers to");
        }
    }

    /// The faults with their lines in `text`, sorted by line.
    pub fn faults(self, path: &str, text: &str) -> Vec<Fault> {
        if self.0.is_empty() {
            return Vec::new();
        }
        let toml = if is_toml(path) { DeTable::parse(text).ok() } else { None };
        let place = |key: &str| match &toml {
            Some(table) => locate_toml(table.get_ref(), key),
            None => locate_json(text, key),
        };
        let mut faults: Vec<Fault> =
            self.0.into_iter().map(|(key, fault)| fault.at(path, line(text, place(&key)))).collect();
        faults.sort_by_key(|fault| fault.line);
        faults
    }
}

fn is_toml(path: &str) -> bool {
    path.ends_with(".toml")
}

/// The number of the line with this byte.
fn line(text: &str, offset: usize) -> u32 {
    1 + text.as_bytes()[..offset.min(text.len())].iter().filter(|byte| **byte == b'\n').count() as u32
}

/// Read a data file. `path` names it in the faults, and its ending chooses the format. Reports every
/// mistake in the syntax of TOML, but only the first value that does not fit `T`.
pub fn parse<T: DeserializeOwned>(path: &str, text: &str) -> Result<T, Vec<Fault>> {
    if !is_toml(path) {
        return serde_json::from_str(text).map_err(|error| {
            // The line is a field of its own.
            let cause = error.to_string();
            let cause = cause.rsplit_once(" at line ").map_or(cause.as_str(), |(cause, _)| cause);
            vec![Fault::new(cause).at(path, error.line() as u32).fix(misfit(cause))]
        });
    }
    let fault = |error: &toml::de::Error, fix: &str| {
        let start = error.span().map_or(0, |span| span.start);
        Fault::new(error.message().trim().replace('\n', ", ")).at(path, line(text, start)).fix(fix)
    };
    let (table, errors) = DeTable::parse_recoverable(text);
    if !errors.is_empty() {
        let mut faults: Vec<Fault> = errors.iter().map(|error| fault(error, "correct the TOML")).collect();
        faults.sort_by_key(|fault| fault.line);
        return Err(faults);
    }
    T::deserialize(toml::Deserializer::from(table)).map_err(|error| vec![fault(&error, &misfit(error.message()))])
}

/// What helps against an error of serde. It writes "unknown field `lod`, expected one of `files`, `lods`".
fn misfit(cause: &str) -> String {
    let mut names = cause.split('`').skip(1).step_by(2);
    match names.next() {
        Some(name) if cause.starts_with("unknown ") => crate::closest(name, names),
        _ => "correct the value, or the type that reads it".into(),
    }
}

/// Byte offset of a key.
fn locate_toml(table: &DeTable, key: &str) -> usize {
    let mut place = 0;
    let mut inside: Option<&DeValue> = None;
    for step in key.split('.') {
        let table = match inside {
            None => table,
            Some(DeValue::Table(table)) => table,
            Some(DeValue::Array(list)) => {
                let Some(item) = step.parse().ok().and_then(|i: usize| list.get(i)) else { break };
                place = item.span().start;
                inside = Some(item.get_ref());
                continue;
            }
            Some(_) => break,
        };
        let Some((name, value)) = table.iter().find(|(name, _)| name.get_ref() == step) else { break };
        place = name.span().start;
        inside = Some(value.get_ref());
    }
    place
}

/// Byte offset of a key in valid JSON.
fn locate_json(text: &str, key: &str) -> usize {
    let mut json = Json { text: text.as_bytes(), at: 0 };
    let mut place = 0;
    for step in key.split('.') {
        match json.enter(step) {
            Some(start) => place = start,
            None => break,
        }
    }
    place
}

/// A position in JSON text that has been read successfully before.
struct Json<'a> {
    text: &'a [u8],
    at: usize,
}

impl Json<'_> {
    /// The next byte that is not space, or 0 at the end.
    fn next(&mut self) -> u8 {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        self.text.get(self.at).copied().unwrap_or(0)
    }

    fn skip_string(&mut self) {
        self.at += 1;
        while let Some(byte) = self.text.get(self.at) {
            self.at += if *byte == b'\\' { 2 } else { 1 };
            if *byte == b'"' {
                return;
            }
        }
    }

    fn skip_value(&mut self) {
        let mut depth = 0;
        loop {
            match self.next() {
                0 => return,
                b'"' => self.skip_string(),
                b'{' | b'[' => {
                    depth += 1;
                    self.at += 1;
                }
                b'}' | b']' | b',' | b':' if depth == 0 => return,
                b'}' | b']' => {
                    depth -= 1;
                    self.at += 1;
                }
                _ => self.at += 1,
            }
            if depth == 0 && matches!(self.next(), b'}' | b']' | b',') {
                return;
            }
        }
    }

    /// Go to the value of a field or list item. Returns where the item begins.
    fn enter(&mut self, step: &str) -> Option<usize> {
        let object = match self.next() {
            b'{' => true,
            b'[' => false,
            _ => return None,
        };
        for index in 0.. {
            self.at += 1;
            if matches!(self.next(), 0 | b'}' | b']') {
                return None;
            }
            let start = self.at;
            let found = if object {
                self.skip_string();
                let name = self.text.get(start..self.at).and_then(|name| serde_json::from_slice::<String>(name).ok());
                self.next();
                self.at += 1;
                name.as_deref() == Some(step)
            } else {
                step.parse() == Ok(index)
            };
            if found {
                self.next();
                return Some(start);
            }
            self.skip_value();
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Tuning {
        thrust: f64,
    }

    static TUNING: Table<Tuning> = Table::new("data/tuning.json", r#"{"thrust": 2.5}"#);

    #[test]
    fn a_reload_replaces_good_data_and_refuses_bad_data() {
        let before = TUNING.get();
        assert_eq!(before.thrust, 2.5);
        TUNING.reload("{\"thrust\": 3.0}").unwrap();
        assert_eq!((before.thrust, TUNING.get().thrust), (2.5, 3.0));
        let fault = TUNING.reload("{\n\"thurst\": 3.0}").unwrap_err();
        assert_eq!((fault.file.as_str(), fault.line), ("data/tuning.json", 2));
        assert_eq!(fault.fix, "did you mean `thrust`?");
        assert_eq!(TUNING.get().thrust, 3.0);
    }
    #[test]
    fn toml_faults_name_the_line() {
        static NOTED: Table<Tuning> = Table::new("data/noted.toml", "# Newtons\nthrust = 1.0\n");
        assert_eq!(NOTED.get().thrust, 1.0);
        let fault = NOTED.reload("# Newtons\n\nthrust = \"much\"\n").unwrap_err();
        assert_eq!((fault.file.as_str(), fault.line), ("data/noted.toml", 3));
    }

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Parts {
        part: Vec<Part>,
        metals: Names,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Part {
        mass: f64,
        metal: String,
    }
    type Names = std::collections::BTreeMap<String, u32>;

    fn rules(parts: &Parts, problems: &mut Problems) {
        for (i, part) in parts.part.iter().enumerate() {
            problems.range(format!("part.{i}.mass"), part.mass, 0.5..=100.0);
            problems.known(format!("part.{i}.metal"), &part.metal, parts.metals.contains_key(&part.metal));
        }
    }

    const PARTS_TOML: &str = r#"
# Kilograms.
[[part]]
mass = 12
metal = "iron"

[[part]]
mass = 0.5
metal = "zinc"

[metals]
iron = 1
zinc = 2
"#;
    const PARTS_JSON: &str = r#"{
  "part": [
    {"mass": 12, "metal": "iron"},
    {
      "metal": "zinc",
      "mass": 0.5
    }
  ],
  "metals": {"iron": 1, "a \"]},": 3,
    "zinc": 2}
}"#;
    static IN_TOML: Table<Parts> = Table::new("data/parts.toml", PARTS_TOML).checked(rules);
    static IN_JSON: Table<Parts> = Table::new("data/parts.json", PARTS_JSON).checked(rules);

    fn lines(table: &'static dyn Reload, text: &str) -> Vec<(u32, String)> {
        table.replace(text).unwrap_err().into_iter().map(|fault| (fault.line, fault.cause)).collect()
    }

    #[test]
    fn every_broken_rule_has_its_line() {
        assert_eq!((IN_TOML.check(), IN_JSON.check()), (vec![], vec![]));
        let causes = |mass, metal| [(mass, "-1 is out of range".into()), (metal, "nothing is called `zink`".into())];
        let break_it = |text: &str| {
            text.replace("0.5", "-1").replace("\"zinc\"\n", "\"zink\"\n").replace("\"zinc\",", "\"zink\",")
        };
        assert_eq!(lines(&IN_TOML, &break_it(PARTS_TOML)), causes(8, 9));
        let mut json = causes(6, 5);
        json.reverse();
        assert_eq!(lines(&IN_JSON, &break_it(PARTS_JSON)), json);
        // Nothing of a file with a fault is taken over.
        assert_eq!((IN_TOML.get().part[1].mass, IN_JSON.get().part[1].mass), (0.5, 0.5));
        let fault = IN_TOML.reload(&PARTS_TOML.replace("0.5", "nan")).unwrap_err();
        assert_eq!(fault.to_string(), "data/parts.toml:8: NaN is out of range (fix: use 0.5 to 100)");
    }

    #[test]
    fn every_mistake_in_the_syntax_has_its_line() {
        let text = PARTS_TOML.replace("mass = 12", "mass = ").replace("zinc = 2", "zinc 2");
        let found: Vec<u32> = lines(&IN_TOML, &text).into_iter().map(|(line, _)| line).collect();
        assert_eq!(found, [4, 13]);
        let missing = lines(&IN_TOML, &PARTS_TOML.replace("mass = 0.5\n", ""));
        assert_eq!(missing, [(7, "missing field `mass`".into())]);
    }

    #[test]
    fn keys_lead_to_the_closest_place() {
        let toml = DeTable::parse(PARTS_TOML).unwrap();
        for (key, in_toml, in_json) in [
            ("part.0", 3, 3),
            ("part.1.metal", 9, 5),
            ("part.7", 3, 2),
            ("part.1.metal.x", 9, 5),
            ("metals.zinc", 13, 10),
            ("metals.lead", 11, 9),
            ("nothing", 1, 1),
        ] {
            let found =
                (line(PARTS_TOML, locate_toml(toml.get_ref(), key)), line(PARTS_JSON, locate_json(PARTS_JSON, key)));
            assert_eq!(found, (in_toml, in_json), "{key}");
        }
    }

    #[test]
    fn maps_keep_the_order_of_the_file() {
        let map: toml::Table = parse("a.toml", "zinc = 1\nargon = 2\niron = 3\n").unwrap();
        assert_eq!(map.keys().collect::<Vec<_>>(), ["zinc", "argon", "iron"]);
    }
}
