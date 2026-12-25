//! What a transition waits for, written like `speed > 0.1 and grounded and not (tired or time < 2)`.
use crate::value::Parameter;
use agentengine_core::Fault;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Condition {
    Always,
    Any(Vec<Self>),
    All(Vec<Self>),
    Not(Box<Self>),
    /// Something is switched on, or not zero.
    On(Term),
    Compare(Term, Relation, Term),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Term {
    Number(f64),
    Parameter(String),
    /// Seconds in the current state.
    Time,
    /// Whether the clip of the current state has been played to its end.
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Relation {
    Less,
    AtMost,
    More,
    AtLeast,
    Equal,
    Different,
}

/// What a condition can look at.
pub(crate) struct Situation<'a> {
    pub parameters: &'a BTreeMap<String, Parameter>,
    pub time: f64,
    pub finished: bool,
    /// The windows that are open.
    pub open: &'a [String],
}

impl Condition {
    pub fn parse(text: &str) -> Result<Self, Fault> {
        let words = split(text)?;
        if words.is_empty() {
            return Ok(Self::Always);
        }
        let mut parser = Parser { words: &words, at: 0 };
        let condition = parser.any()?;
        match parser.next() {
            None => Ok(condition),
            Some(word) => Err(wrong(&format!("`{word}` is not expected there"))),
        }
    }

    pub fn holds(&self, now: &Situation) -> bool {
        match self {
            Self::Always => true,
            Self::Any(list) => list.iter().any(|c| c.holds(now)),
            Self::All(list) => list.iter().all(|c| c.holds(now)),
            Self::Not(inner) => !inner.holds(now),
            Self::On(term) => term.number(now) != 0.0,
            Self::Compare(a, relation, b) => {
                let (a, b) = (a.number(now), b.number(now));
                match relation {
                    Relation::Less => a < b,
                    Relation::AtMost => a <= b,
                    Relation::More => a > b,
                    Relation::AtLeast => a >= b,
                    Relation::Equal => a == b,
                    Relation::Different => a != b,
                }
            }
        }
    }

    /// The names of the parameters in it.
    pub fn names<'a>(&'a self, found: &mut Vec<&'a str>) {
        let mut term = |term: &'a Term| {
            if let Term::Parameter(name) = term {
                found.push(name);
            }
        };
        match self {
            Self::Always => {}
            Self::On(on) => term(on),
            Self::Compare(a, _, b) => {
                term(a);
                term(b);
            }
            Self::Not(inner) => inner.names(found),
            Self::Any(list) | Self::All(list) => list.iter().for_each(|inner| inner.names(found)),
        }
    }
}

impl Term {
    fn number(&self, now: &Situation) -> f64 {
        match self {
            Self::Number(number) => *number,
            Self::Parameter(name) => match now.parameters.get(name) {
                Some(value) => value.number(),
                None => f64::from(u8::from(now.open.contains(name))),
            },
            Self::Time => now.time,
            Self::Finished => f64::from(u8::from(now.finished)),
        }
    }
}

fn wrong(what: &str) -> Fault {
    Fault::new(format!("this condition cannot be read: {what}"))
        .fix("write it like `speed > 0.1 and grounded and not tired`, or `finished`, or `time > 2`")
}

fn split(text: &str) -> Result<Vec<String>, Fault> {
    let mut words = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let two = rest.get(..2).filter(|two| ["<=", ">=", "==", "!=", "&&", "||"].contains(two));
        let length = if let Some(two) = two {
            two.len()
        } else if "<>=()!".contains(first) {
            1
        } else if first.is_alphanumeric() || "_-+.".contains(first) {
            rest.find(|c: char| !(c.is_alphanumeric() || "_-+.".contains(c))).unwrap_or(rest.len())
        } else {
            return Err(wrong(&format!("`{first}` has no meaning")));
        };
        words.push(match &rest[..length] {
            "&&" => "and".to_owned(),
            "||" => "or".to_owned(),
            "!" => "not".to_owned(),
            "=" => "==".to_owned(),
            word => word.to_owned(),
        });
        rest = rest[length..].trim_start();
    }
    Ok(words)
}

struct Parser<'a> {
    words: &'a [String],
    at: usize,
}

impl<'a> Parser<'a> {
    fn next(&mut self) -> Option<&'a str> {
        let word = self.words.get(self.at)?;
        self.at += 1;
        Some(word)
    }

    fn skip(&mut self, word: &str) -> bool {
        let is = self.words.get(self.at).is_some_and(|next| next == word);
        self.at += usize::from(is);
        is
    }

    fn any(&mut self) -> Result<Condition, Fault> {
        let mut list = vec![self.all()?];
        while self.skip("or") {
            list.push(self.all()?);
        }
        Ok(if list.len() == 1 { list.remove(0) } else { Condition::Any(list) })
    }

    fn all(&mut self) -> Result<Condition, Fault> {
        let mut list = vec![self.one()?];
        while self.skip("and") {
            list.push(self.one()?);
        }
        Ok(if list.len() == 1 { list.remove(0) } else { Condition::All(list) })
    }

    fn one(&mut self) -> Result<Condition, Fault> {
        if self.skip("not") {
            return Ok(Condition::Not(Box::new(self.one()?)));
        }
        if self.skip("(") {
            let inner = self.any()?;
            return if self.skip(")") { Ok(inner) } else { Err(wrong("a `)` is missing")) };
        }
        let first = self.term()?;
        let relation = match self.words.get(self.at).map(String::as_str) {
            Some("<") => Relation::Less,
            Some("<=") => Relation::AtMost,
            Some(">") => Relation::More,
            Some(">=") => Relation::AtLeast,
            Some("==") => Relation::Equal,
            Some("!=") => Relation::Different,
            _ => return Ok(Condition::On(first)),
        };
        self.at += 1;
        Ok(Condition::Compare(first, relation, self.term()?))
    }

    fn term(&mut self) -> Result<Term, Fault> {
        let word = self.next().ok_or_else(|| wrong("it ends too early"))?;
        Ok(match word {
            "true" => Term::Number(1.0),
            "false" => Term::Number(0.0),
            "time" => Term::Time,
            "finished" => Term::Finished,
            "and" | "or" | "not" | "(" | ")" | "<" | ">" | "<=" | ">=" | "==" | "!=" => {
                return Err(wrong(&format!("`{word}` is not expected there")));
            }
            word => match word.parse::<f64>() {
                Ok(number) if number.is_finite() => Term::Number(number),
                _ if word.starts_with(|c: char| c.is_alphabetic() || c == '_') => Term::Parameter(word.to_owned()),
                _ => return Err(wrong(&format!("`{word}` is neither a number nor a name"))),
            },
        })
    }
}

#[test]
fn conditions_read_like_sentences() {
    let parameters = [("speed", 2.0.into()), ("grounded", true.into()), ("tired", false.into())];
    let parameters = parameters.map(|(name, value)| (name.to_owned(), value)).into();
    let holds = |text: &str| {
        let now = Situation { parameters: &parameters, time: 1.0, finished: false, open: &["cancel".to_owned()] };
        Condition::parse(text).unwrap().holds(&now)
    };
    for yes in [
        "",
        "speed > 0.1 and grounded",
        "not tired",
        "tired or time>=1",
        "grounded and cancel",
        "!(tired || speed < -1) && true",
        "speed==2",
    ] {
        assert!(holds(yes), "{yes}");
    }
    for no in ["finished", "speed < 2 or tired", "not grounded", "grounded and (tired or time > 1)", "missing"] {
        assert!(!holds(no), "{no}");
    }
    for bad in ["speed >", "and", "(speed", "speed 3", "speed > $", "1x > 2", "speed > 1 grounded"] {
        assert!(Condition::parse(bad).is_err(), "{bad}");
    }
}
