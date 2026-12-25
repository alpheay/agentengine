//! Splits a script into steps and words, and reads JSON as people type it.
use crate::problem::{Problem, Result};
use serde_json::{Map, Value};

/// One word of a step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    /// It stood in quotes as a whole, so it is a text and never a number.
    pub quoted: bool,
}

impl From<&str> for Word {
    fn from(text: &str) -> Self {
        Self { text: text.to_owned(), quoted: false }
    }
}

/// A step before anybody knows what it means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// One-based, in the script.
    pub number: usize,
    pub text: String,
    pub words: Vec<Word>,
}

/// Steps end at `;` or at the end of a line. What is in brackets or quotes stays together, also over
/// several lines. `#` followed by a space starts a comment.
pub fn split(script: &str, first: usize) -> Result<Vec<Line>> {
    let mut lines = Vec::new();
    let mut scan = Scan { text: script, at: 0, number: first };
    let (mut words, mut start, mut number) = (Vec::new(), 0, first);
    loop {
        scan.blanks();
        let end = scan.at;
        match scan.peek() {
            Some('\n' | ';') | None => {
                if !words.is_empty() {
                    let text = script[start..end].trim().to_owned();
                    lines.push(Line { number, text, words: std::mem::take(&mut words) });
                }
                if scan.next().is_none() {
                    return Ok(lines);
                }
            }
            Some('#') if words.is_empty() || scan.text[scan.at + 1..].starts_with([' ', '\n']) => {
                // The text of the step ends before the comment.
                if !words.is_empty() {
                    let text = script[start..end].trim().to_owned();
                    lines.push(Line { number, text, words: std::mem::take(&mut words) });
                }
                while scan.peek().is_some_and(|c| c != '\n') {
                    scan.next();
                }
            }
            Some(_) => {
                if words.is_empty() {
                    (start, number) = (scan.at, scan.number);
                }
                words.push(scan.word()?);
            }
        }
    }
}

struct Scan<'a> {
    text: &'a str,
    at: usize,
    number: usize,
}

impl Scan<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }
    fn next(&mut self) -> Option<char> {
        let next = self.peek()?;
        self.at += next.len_utf8();
        self.number += usize::from(next == '\n');
        Some(next)
    }
    fn blanks(&mut self) {
        while self.peek().is_some_and(|c| c.is_whitespace() && c != '\n') {
            self.next();
        }
    }

    fn word(&mut self) -> Result<Word> {
        if let Some(quote @ ('"' | '\'')) = self.peek() {
            let text = self.quoted(quote)?;
            if self.peek().is_none_or(|c| c.is_whitespace() || c == ';') {
                return Ok(Word { text, quoted: true });
            }
            return Err(self.wrong("a quoted word has something right behind its end"));
        }
        let start = self.at;
        while let Some(c) = self.peek() {
            match c {
                '{' | '[' => self.brackets()?,
                '"' => drop(self.quoted('"')?),
                ';' => break,
                // The two things of `distance(player, door)` stay together.
                '(' if &self.text[start..self.at] == "distance" => self.parenthesis()?,
                c if c.is_whitespace() => break,
                _ => drop(self.next()),
            }
        }
        Ok(self.text[start..self.at].into())
    }

    fn parenthesis(&mut self) -> Result<()> {
        let open = self.wrong("`)` is missing at the end");
        while self.next().ok_or_else(|| open.clone())? != ')' {}
        Ok(())
    }

    /// Read a text in quotes and return what is inside.
    fn quoted(&mut self, quote: char) -> Result<String> {
        let open = self.wrong(&format!("{quote} is never closed"));
        self.next();
        let mut text = String::new();
        loop {
            match self.next().ok_or_else(|| open.clone())? {
                c if c == quote => return Ok(text),
                '\\' if quote == '"' => match self.next().ok_or_else(|| open.clone())? {
                    'n' => text.push('\n'),
                    't' => text.push('\t'),
                    c @ ('"' | '\\') => text.push(c),
                    // Such as in a path of Windows.
                    c => text.extend(['\\', c]),
                },
                c => text.push(c),
            }
        }
    }

    /// Go to the end of what an opening bracket starts.
    fn brackets(&mut self) -> Result<()> {
        let mut open = Vec::new();
        let start = self.wrong("");
        loop {
            match self.peek() {
                Some('{') => open.push('}'),
                Some('[') => open.push(']'),
                Some(c @ ('}' | ']')) => {
                    if open.pop() != Some(c) {
                        return Err(self.wrong(&format!("`{c}` has no beginning")));
                    }
                }
                Some('"') => {
                    self.quoted('"')?;
                    continue;
                }
                Some(_) => {}
                None => {
                    let end = open.pop().unwrap_or('}');
                    return Err(Problem { cause: format!("`{end}` is missing at the end"), ..start });
                }
            }
            self.next();
            if open.is_empty() {
                return Ok(());
            }
        }
    }

    fn wrong(&self, cause: &str) -> Problem {
        Problem { place: format!("line {}", self.number), ..Problem::usage(cause) }
    }
}

/// JSON that may lack its quotes, as after a shell has taken them: `{move: {x: 1}, name: big crate}`.
/// What is no JSON at all is a text.
pub fn value(word: &Word) -> Value {
    if word.quoted {
        return word.text.clone().into();
    }
    let text = word.text.trim();
    serde_json::from_str(text).ok().or_else(|| Loose { rest: text }.whole()).unwrap_or_else(|| text.into())
}

/// The same, but brackets have to be right.
pub fn json(word: &Word) -> Result<Value> {
    let found = value(word);
    if !word.quoted && found.is_string() && word.text.trim_start().starts_with(['{', '[']) {
        let error = serde_json::from_str::<Value>(&word.text).map_or_else(|e| e.to_string(), |_| String::new());
        return Err(Problem::usage(format!("`{}` is not JSON: {error}", word.text)));
    }
    Ok(found)
}

struct Loose<'a> {
    rest: &'a str,
}

impl Loose<'_> {
    fn whole(mut self) -> Option<Value> {
        // A text on its own is not the business of this reader.
        if !self.rest.starts_with(['{', '[']) {
            return None;
        }
        let value = self.item()?;
        self.rest.trim().is_empty().then_some(value)
    }

    fn eat(&mut self, c: char) -> bool {
        let rest = self.rest.trim_start();
        let found = rest.strip_prefix(c);
        self.rest = found.unwrap_or(rest);
        found.is_some()
    }

    fn item(&mut self) -> Option<Value> {
        if self.eat('{') {
            let mut map = Map::new();
            while !self.eat('}') {
                let key = self.text(&[':', '=', '}', ','])?;
                if key.0.is_empty() || !(self.eat(':') || self.eat('=')) {
                    return None;
                }
                map.insert(key.0, self.item()?);
                if !self.eat(',') && !self.rest.starts_with('}') {
                    return None;
                }
            }
            return Some(Value::Object(map));
        }
        if self.eat('[') {
            let mut list = Vec::new();
            while !self.eat(']') {
                list.push(self.item()?);
                if !self.eat(',') && !self.rest.starts_with(']') {
                    return None;
                }
            }
            return Some(list.into());
        }
        let (text, quoted) = self.text(&[',', '}', ']'])?;
        if quoted {
            return Some(text.into());
        }
        (!text.is_empty()).then(|| serde_json::from_str(&text).unwrap_or_else(|_| text.into()))
    }

    /// A text in quotes, or everything up to one of these characters.
    fn text(&mut self, ends: &[char]) -> Option<(String, bool)> {
        let rest = self.rest.trim_start();
        if let Some(quote @ ('"' | '\'')) = rest.chars().next() {
            let mut scan = Scan { text: rest, at: 0, number: 0 };
            let text = scan.quoted(quote).ok()?;
            self.rest = &rest[scan.at..];
            return Some((text, true));
        }
        let end = rest.find(ends)?;
        self.rest = &rest[end..];
        Some((rest[..end].trim_end().to_owned(), false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn words(script: &str) -> Vec<(usize, Vec<String>)> {
        let lines = split(script, 1).unwrap();
        lines.into_iter().map(|line| (line.number, line.words.into_iter().map(|w| w.text).collect())).collect()
    }

    #[test]
    fn steps_and_words() {
        let script = "step 5; send {\"a\": \"; }\"} ;;\n# nothing\nset name \"big; crate\" # why\n\nrepeat 2 {\n step\n step 2\n}\nset sky #ff8800";
        let expected: Vec<(usize, Vec<&str>)> = vec![
            (1, vec!["step", "5"]),
            (1, vec!["send", "{\"a\": \"; }\"}"]),
            (3, vec!["set", "name", "big; crate"]),
            (5, vec!["repeat", "2", "{\n step\n step 2\n}"]),
            (9, vec!["set", "sky", "#ff8800"]),
        ];
        let found = words(script);
        let found: Vec<(usize, Vec<&str>)> =
            found.iter().map(|(n, w)| (*n, w.iter().map(String::as_str).collect())).collect();
        assert_eq!(found, expected);
        assert_eq!(split(script, 1).unwrap()[2].text, "set name \"big; crate\"");
        for (script, line, cause) in
            [("a\nsend {b", 2, "`}` is missing"), ("say \"x", 1, "never closed"), ("send }\nx [}", 2, "no beginning")]
        {
            let problem = split(script, 1).unwrap_err();
            assert!(problem.place == format!("line {line}") && problem.cause.contains(cause), "{problem}");
        }
    }

    #[test]
    fn json_without_its_quotes() {
        for (text, expected) in [
            ("{jump:1}", json!({"jump": 1})),
            ("{move: {x: 1, y: -0.5}, name: big crate}", json!({"move": {"x": 1, "y": -0.5}, "name": "big crate"})),
            ("{'a': 'x, y', b: [1, two, \"3\",], c: {}}", json!({"a": "x, y", "b": [1, "two", "3"], "c": {}})),
            ("{x=1}", json!({"x": 1})),
            ("true", json!(true)),
            ("12.5", json!(12.5)),
            ("jump", json!("jump")),
            ("big crate", json!("big crate")),
            ("[]", json!([])),
        ] {
            assert_eq!(json(&text.into()).unwrap(), expected, "{text}");
        }
        assert_eq!(value(&Word { text: "5".into(), quoted: true }), json!("5"));
        for text in ["{a}", "{a: 1", "[1, 2", "{: 1}", "{a: 1} b", "{a: }"] {
            assert!(json(&text.into()).is_err(), "{text}");
        }
    }
}
