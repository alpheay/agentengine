//! Text files whose problems name their line.
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Problem, Reader, Reflect, Value, serde_json};
use toml::de::{DeTable, DeValue};

/// A file that is being read. A name that ends in `.toml` is TOML, any other JSON.
#[derive(Clone, Copy)]
pub(crate) struct File<'a> {
    pub path: &'a str,
    pub text: &'a str,
}

impl File<'_> {
    fn is_toml(&self) -> bool {
        self.path.ends_with(".toml")
    }

    pub fn parse(&self) -> Result<Value> {
        if self.is_toml() {
            return toml::from_str(self.text).map_err(|e| {
                let start = e.span().map_or(0, |span| span.start);
                Fault::new(e.message().trim().replace('\n', ", "))
                    .at(self.path, self.line_at(start))
                    .fix("correct the TOML")
            });
        }
        serde_json::from_str(self.text).map_err(|e| {
            let cause = e.to_string();
            let cause = cause.rsplit_once(" at line ").map_or(cause.as_str(), |(cause, _)| cause);
            Fault::new(cause).at(self.path, e.line() as u32).fix("export the file again")
        })
    }

    /// The whole file as one value. Unknown and missing fields are problems.
    pub fn read<T: Reflect>(&self) -> Result<T> {
        let value = self.parse()?;
        let mut reader = Reader::strict();
        let read = T::from_value(&value, &mut reader);
        self.all(reader.take_problems())?;
        read.ok_or_else(|| Fault::new("the file does not fit").at(self.path, 0))
    }

    /// One fault for all problems, at the line of the first.
    pub fn all(&self, problems: Vec<Problem>) -> Result<()> {
        let mut faults: Vec<Fault> = problems
            .into_iter()
            .map(|p| {
                // The path of a name that should not be there ends before it.
                let wrong = p.cause.split_once("has no `").and_then(|(_, rest)| rest.split('`').next());
                let line = self.line(&format!("{}/{}", p.path, wrong.unwrap_or_default()));
                let cause = if p.path.is_empty() { p.cause } else { format!("{}: {}", p.path, p.cause) };
                Fault::new(cause).at(self.path, line).fix(p.fix)
            })
            .collect();
        faults.sort_by_key(|fault| fault.line);
        together(faults)
    }

    /// The line of what a path such as `clips/run/fps` leads to, or of the last part that exists.
    pub fn line(&self, path: &str) -> u32 {
        let keys: Vec<&str> = path.split('/').filter(|key| !key.is_empty()).collect();
        if self.text.is_empty() {
            return 0;
        }
        let start = if self.is_toml() { find_toml(self.text, &keys) } else { find_json(self.text, &keys) };
        self.line_at(start)
    }

    fn line_at(&self, start: usize) -> u32 {
        self.text.as_bytes()[..start.min(self.text.len())].iter().filter(|b| **b == b'\n').count() as u32 + 1
    }
}

/// The first fault, with the others in its text.
pub(crate) fn together(faults: Vec<Fault>) -> Result<()> {
    let mut faults = faults.into_iter();
    let Some(mut first) = faults.next() else { return Ok(()) };
    for other in faults {
        first.cause += &format!("\n{other}");
    }
    Err(first)
}

fn find_toml(text: &str, keys: &[&str]) -> usize {
    let (table, _) = DeTable::parse_recoverable(text);
    let mut place = 0;
    let mut inside: Option<&DeValue> = None;
    for key in keys {
        let table = match inside {
            None => table.get_ref(),
            Some(DeValue::Table(table)) => table,
            Some(DeValue::Array(list)) => {
                let Some(item) = key.parse().ok().and_then(|i: usize| list.get(i)) else { break };
                place = item.span().start;
                inside = Some(item.get_ref());
                continue;
            }
            Some(_) => break,
        };
        let Some((name, value)) = table.iter().find(|(name, _)| name.get_ref() == key) else { break };
        place = name.span().start;
        inside = Some(value.get_ref());
    }
    place
}

/// The text is known to be JSON, so this only has to find its way.
fn find_json(text: &str, keys: &[&str]) -> usize {
    let bytes = text.as_bytes();
    let blank = |mut at: usize| {
        while bytes.get(at).is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b',' | b':')) {
            at += 1;
        }
        at
    };
    // Behind a string that starts at `at`.
    let string = |mut at: usize| {
        at += 1;
        while at < bytes.len() && bytes[at] != b'"' {
            at += if bytes[at] == b'\\' { 2 } else { 1 };
        }
        at + 1
    };
    let skip = |mut at: usize| {
        let mut depth = 0;
        while at < bytes.len() {
            match bytes[at] {
                b'"' => {
                    at = string(at);
                    if depth == 0 {
                        return at;
                    }
                    continue;
                }
                b'{' | b'[' => depth += 1,
                b'}' | b']' if depth == 0 => return at,
                b'}' | b']' => {
                    depth -= 1;
                    if depth == 0 {
                        return at + 1;
                    }
                }
                b',' if depth == 0 => return at,
                _ => {}
            }
            at += 1;
        }
        at
    };
    let mut at = blank(0);
    let mut place = at;
    'keys: for key in keys {
        let object = bytes.get(at) == Some(&b'{');
        if !object && bytes.get(at) != Some(&b'[') {
            break;
        }
        at = blank(at + 1);
        for i in 0.. {
            if at >= bytes.len() || matches!(bytes[at], b'}' | b']') {
                break 'keys;
            }
            let start = at;
            let here = if object {
                let end = string(at);
                let name = text.get(at + 1..end - 1).unwrap_or_default();
                at = blank(end);
                name == *key
            } else {
                key.parse() == Ok(i)
            };
            if here {
                place = start;
                continue 'keys;
            }
            at = blank(skip(at));
        }
    }
    place
}

/// A value of a JSON file that knows where it is.
#[derive(Clone)]
pub(crate) struct At<'a> {
    pub file: File<'a>,
    pub path: String,
    pub value: &'a Value,
}

impl<'a> At<'a> {
    pub fn new(file: File<'a>, value: &'a Value) -> Self {
        Self { file, path: String::new(), value }
    }
    pub fn fault(&self, cause: impl std::fmt::Display, fix: impl Into<String>) -> Fault {
        let cause = if self.path.is_empty() { cause.to_string() } else { format!("{}: {cause}", self.path) };
        Fault::new(cause).at(self.file.path, self.file.line(&self.path)).fix(fix)
    }
    fn step(&self, key: impl std::fmt::Display, value: &'a Value) -> Self {
        let path = if self.path.is_empty() { key.to_string() } else { format!("{}/{key}", self.path) };
        Self { file: self.file, path, value }
    }
    /// `None` when it is not there or `null`.
    pub fn get(&self, key: &str) -> Option<Self> {
        self.value.get(key).filter(|v| !v.is_null()).map(|value| self.step(key, value))
    }
    pub fn need(&self, key: &str) -> Result<Self> {
        self.get(key).ok_or_else(|| self.fault(format!("`{key}` is missing"), "export the file again"))
    }
    pub fn items(&self) -> Result<Vec<Self>> {
        let list = self.value.as_array().ok_or_else(|| self.fault("expected a list", ""))?;
        Ok(list.iter().enumerate().map(|(i, value)| self.step(i, value)).collect())
    }
    pub fn entries(&self) -> Result<Vec<(&'a str, Self)>> {
        let map = self.value.as_object().ok_or_else(|| self.fault("expected an object", ""))?;
        Ok(map.iter().map(|(key, value)| (key.as_str(), self.step(key, value))).collect())
    }
    pub fn number(&self) -> Result<f64> {
        self.value.as_f64().ok_or_else(|| self.fault("expected a number", ""))
    }
    pub fn whole(&self) -> Result<i32> {
        let n = self.number()?;
        if n.fract() != 0. || n.abs() > f64::from(i32::MAX) {
            return Err(self.fault("expected a whole number", ""));
        }
        Ok(n as i32)
    }
    pub fn text(&self) -> Result<&'a str> {
        self.value.as_str().ok_or_else(|| self.fault("expected text", ""))
    }
}

/// A path that a file names relative to itself.
pub(crate) fn beside(file: &str, name: &str) -> String {
    let mut parts: Vec<&str> = file.split('/').collect();
    parts.pop();
    for part in name.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_leads_to_its_line() {
        let json = "{\n \"a\": [1, {\"x\": \"}\\\"\"},\n  {\"b\": 2,\n   \"c\": 3}],\n \"d\": 4\n}";
        let file = File { path: "a.json", text: json };
        assert_eq!(
            ["a", "a/1", "a/2/b", "a/2/c", "d", "a/2/nothing", "e"].map(|p| file.line(p)),
            [2, 2, 3, 4, 5, 3, 1]
        );
        let file = File { path: "a.toml", text: "x = 1\n[clips.run]\nfps = 3\nlist = [\n 1,\n 2]\n" };
        assert_eq!(["x", "clips/run/fps", "clips/run/list/1", "clips/run/no"].map(|p| file.line(p)), [1, 3, 6, 2]);
    }

    #[test]
    fn files_beside_others() {
        assert_eq!(beside("maps/one/a.tmj", "../../art/ground.png"), "art/ground.png");
        assert_eq!(beside("a.tmj", "./ground.png"), "ground.png");
    }
}
