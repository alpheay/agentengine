//! The words behind a command: options first, then what is left.
use crate::problem::{Problem, Result, closest};
use crate::words::Word;
use std::time::Duration;

pub struct Args {
    command: String,
    words: Vec<Word>,
    /// Every option that the command knows, for the advice after a mistake.
    known: Vec<&'static str>,
}

impl Args {
    pub fn new(command: &str, words: Vec<Word>) -> Self {
        Self { command: command.to_owned(), words, known: Vec::new() }
    }

    fn find(&mut self, name: &'static str) -> Option<usize> {
        self.known.push(name);
        self.words.iter().position(|word| {
            !word.quoted && word.text.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with('='))
        })
    }

    /// Whether `--name` is there.
    pub fn flag(&mut self, name: &'static str) -> bool {
        self.find(name).map(|at| self.words.remove(at)).is_some()
    }

    /// `--no-pictures`. Whoever knows `run` says `--no-gpu` for it.
    pub fn no_pictures(&mut self) -> bool {
        let no_gpu = self.flag("--no-gpu");
        self.flag("--no-pictures") || no_gpu
    }

    /// The word behind `--name`, or behind its `=`.
    pub fn word(&mut self, name: &'static str) -> Result<Option<Word>> {
        let Some(at) = self.find(name) else { return Ok(None) };
        let word = self.words.remove(at);
        if let Some(value) = word.text.strip_prefix(name).and_then(|rest| rest.strip_prefix('=')) {
            return Ok(Some(value.into()));
        }
        if at < self.words.len() && !self.words[at].text.starts_with("--") {
            return Ok(Some(self.words.remove(at)));
        }
        Err(self.wrong(format!("`{name}` needs a value")))
    }

    /// The word behind `--name` if it is one of these. Any other is left for whoever asks for it next.
    pub fn one_of(&mut self, name: &'static str, words: &[&'static str]) -> Option<&'static str> {
        self.known.push(name);
        let known = |text: &str| words.iter().copied().find(|word| *word == text);
        for at in 0..self.words.len() {
            let word = &self.words[at];
            let Some(rest) = word.text.strip_prefix(name).filter(|_| !word.quoted) else { continue };
            let (found, count) = match rest.strip_prefix('=') {
                Some(value) => (known(value), 1),
                None if rest.is_empty() => (self.words.get(at + 1).and_then(|next| known(&next.text)), 2),
                None => (None, 0),
            };
            if found.is_some() {
                self.words.drain(at..at + count);
                return found;
            }
        }
        None
    }

    /// All words behind `--name`, up to the next option.
    pub fn words(&mut self, name: &'static str) -> Result<Option<Vec<Word>>> {
        let Some(at) = self.find(name) else { return Ok(None) };
        let mut words = self.words.split_off(at);
        let own = words.remove(0).text;
        let end = words.iter().position(|word| !word.quoted && word.text.starts_with("--"));
        self.words.extend(words.split_off(end.unwrap_or(words.len())));
        if let Some(value) = own.strip_prefix(name).and_then(|rest| rest.strip_prefix('=')) {
            words.insert(0, value.into());
        }
        if words.is_empty() { Err(self.wrong(format!("`{name}` needs a value"))) } else { Ok(Some(words)) }
    }

    pub fn text(&mut self, name: &'static str) -> Result<Option<String>> {
        Ok(self.word(name)?.map(|word| word.text))
    }

    /// The same option again and again, or with commas.
    pub fn list(&mut self, name: &'static str) -> Result<Vec<String>> {
        let mut all = Vec::new();
        while let Some(text) = self.text(name)? {
            // Not between the brackets of `distance(player, door)`.
            let mut deep = 0;
            let parts = text.split(|c| {
                deep += i32::from("([".contains(c)) - i32::from(")]".contains(c));
                c == ',' && deep == 0
            });
            all.extend(parts.map(str::trim).filter(|part| !part.is_empty()).map(str::to_owned));
        }
        Ok(all)
    }

    pub fn number<T: std::str::FromStr>(&mut self, name: &'static str) -> Result<Option<T>> {
        let Some(text) = self.text(name)? else { return Ok(None) };
        self.read(&text, name).map(Some)
    }

    fn read<T: std::str::FromStr>(&self, text: &str, what: &str) -> Result<T> {
        text.parse().map_err(|_| self.wrong(format!("`{what}` needs a number, not `{text}`")))
    }

    /// The next word that is no option.
    pub fn next(&mut self) -> Option<Word> {
        (!self.words.is_empty()).then(|| self.words.remove(0))
    }

    /// The next word, which cannot be an option.
    pub fn maybe(&mut self) -> Result<Option<Word>> {
        self.known_only()?;
        Ok(self.next())
    }

    /// Give a word back that belongs to nobody.
    pub fn put(&mut self, text: String) {
        self.words.insert(0, text.as_str().into());
    }

    pub fn need(&mut self, what: &str) -> Result<Word> {
        self.maybe()?.ok_or_else(|| self.wrong(format!("`{}` needs {what}", self.command)))
    }

    /// The next word as a number, if there is one.
    pub fn count(&mut self, what: &str) -> Result<Option<u64>> {
        let Some(word) = self.maybe()? else { return Ok(None) };
        self.read(&word.text, what).map(Some)
    }

    /// All options are taken by now, so one that is left is a mistake.
    fn known_only(&self) -> Result<()> {
        let option = |word: &&Word| !word.quoted && word.text.len() > 2 && word.text.starts_with("--");
        if let Some(word) = self.words.iter().find(option) {
            let name = word.text.split('=').next().unwrap_or_default();
            let problem = self.wrong(format!("`{}` has no option `{name}`", self.command));
            return Err(if self.known.is_empty() { problem } else { problem.fix(closest(name, &self.known)) });
        }
        Ok(())
    }

    /// Everything that is left.
    pub fn rest(&mut self) -> Result<Vec<Word>> {
        self.known_only()?;
        Ok(std::mem::take(&mut self.words))
    }

    /// Everything that is left, for somebody who knows more options.
    pub fn left(&mut self) -> Vec<Word> {
        std::mem::take(&mut self.words)
    }

    /// Nothing more may follow.
    pub fn end(&mut self) -> Result<()> {
        match &self.rest()?[..] {
            [] => Ok(()),
            [word, ..] => Err(self.wrong(format!("`{}` does not know what to do with `{}`", self.command, word.text))),
        }
    }

    pub fn wrong(&self, cause: String) -> Problem {
        Problem::usage(cause).fix(format!("see `agentengine help {}`", self.command))
    }
}

/// `90`, `90s`, `15m` or `2h`.
pub fn duration(text: &str) -> Result<Duration> {
    let (number, unit) = text.split_at(text.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(text.len()));
    let factor = match unit {
        "ms" => 0.001,
        "" | "s" => 1.0,
        "m" | "min" => 60.0,
        "h" => 3600.0,
        _ => f64::NAN,
    };
    let seconds = number.parse::<f64>().map_or(f64::NAN, |number| number * factor);
    Duration::try_from_secs_f64(seconds)
        .map_err(|_| Problem::usage(format!("`{text}` is no time")).fix("write 90s, 15m or 2h"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str) -> Args {
        Args::new("step", text.split(' ').map(Word::from).collect())
    }

    #[test]
    fn options_can_stand_anywhere() {
        let mut args = args("5 --watch a/b,c --every=3 --diff --watch d");
        assert_eq!(args.list("--watch").unwrap(), ["a/b", "c", "d"]);
        assert_eq!(args.number::<u64>("--every").unwrap(), Some(3));
        assert!(args.flag("--diff") && !args.flag("--diff"));
        assert_eq!(args.count("a number").unwrap(), Some(5));
        assert!(args.end().is_ok());
    }

    #[test]
    fn mistakes_come_with_advice() {
        let mut one = args("5 --evry 3");
        assert_eq!(one.number::<u64>("--every").unwrap(), None);
        let problem = one.rest().unwrap_err();
        assert!(problem.cause.contains("no option `--evry`") && problem.fix.contains("--every"), "{problem}");
        assert!(args("--every").number::<u64>("--every").unwrap_err().cause.contains("needs a value"));
        assert!(args("--every x").number::<u64>("--every").unwrap_err().cause.contains("not `x`"));
    }

    #[test]
    fn durations() {
        for (text, seconds) in [("90", 90.0), ("1.5m", 90.0), ("2h", 7200.0), ("250ms", 0.25)] {
            assert_eq!(duration(text).unwrap().as_secs_f64(), seconds, "{text}");
        }
        for text in ["", "x", "5 days", "-3"] {
            assert!(duration(text).is_err(), "{text}");
        }
    }
}
