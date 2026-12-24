//! Why something did not work, in the form that every command prints.
use agentengine_remote::Failure;
use serde_json::{Value, json};
use std::fmt::{self, Write};

pub type Result<T> = std::result::Result<T, Problem>;

/// The exit code of the program says what kind of problem it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// It was asked, and the answer is no: a refusal, a failed test, two things that differ.
    No = 1,
    /// The command itself is wrong.
    Usage = 2,
    /// No game runs, or it is not clear which one is meant.
    NoGame = 3,
    /// The game crashed, ended or is stuck.
    Lost = 4,
    /// The game does not compile.
    Build = 5,
    /// The time was over before the work was done.
    Late = 6,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub kind: Kind,
    /// Where it is, as `file:line`, or empty.
    pub place: String,
    pub cause: String,
    pub fix: String,
}

impl Problem {
    pub fn new(kind: Kind, cause: impl Into<String>) -> Self {
        Self { kind, place: String::new(), cause: cause.into(), fix: String::new() }
    }
    pub fn no(cause: impl Into<String>) -> Self {
        Self::new(Kind::No, cause)
    }
    pub fn usage(cause: impl Into<String>) -> Self {
        Self::new(Kind::Usage, cause)
    }
    pub fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = fix.into();
        self
    }
    /// The problem of a file that cannot be read or written.
    pub fn file(path: &std::path::Path, error: &std::io::Error) -> Self {
        let mut problem = Self::no(error.to_string());
        problem.place = path.display().to_string();
        problem
    }
    pub fn to_value(&self) -> Value {
        let mut value = json!({"code": self.kind as u8, "cause": self.cause});
        for (key, text) in [("place", &self.place), ("fix", &self.fix)] {
            if !text.is_empty() {
                value[key] = text.as_str().into();
            }
        }
        value
    }
}

impl From<Failure> for Problem {
    fn from(failure: Failure) -> Self {
        let line = if failure.line > 0 { format!(":{}", failure.line) } else { String::new() };
        let place = if failure.file.is_empty() { String::new() } else { format!("{}{line}", failure.file) };
        Self { kind: Kind::No, place, cause: failure.cause, fix: failure.fix }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut text = String::from("error: ");
        if !self.place.is_empty() {
            write!(text, "{}: ", self.place)?;
        }
        text.push_str(self.cause.trim_end());
        if !self.fix.is_empty() {
            write!(text, "\n  fix: {}", self.fix)?;
        }
        f.write_str(&text)
    }
}

/// Advice for a name that does not exist: the one that was probably meant, or all.
pub fn closest(name: &str, known: &[&str]) -> String {
    let best = known.iter().map(|k| (distance(name, k), *k)).min();
    match best {
        Some((far, best)) if far <= 1 + name.len() / 4 => format!("did you mean `{best}`?"),
        _ => format!("use one of: {}", known.join(", ")),
    }
}

/// How many letters have to change. A swap of two neighbours is one mistake, and a common one.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut rows = vec![(0..=b.len()).collect::<Vec<usize>>()];
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let change = rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut least = change.min(rows[i - 1][j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                least = least.min(rows[i - 2][j - 2] + 1);
            }
            row.push(least);
        }
        rows.push(row);
    }
    rows[a.len()][b.len()]
}
