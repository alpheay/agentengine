//! Talks as text files: reads `assets/dialogues/*.txt`, goes through them, and knows what was said and done. How a talk
//! looks is the work of `system/dialogue`, and tasks are in `system/quest`.
use agentengine_game::prelude::*;
use agentengine_game::reflect::{closest, find, write_value};
use std::collections::{BTreeMap, BTreeSet};

/// Everything that talks and tasks remember. Keep it in the state: `Dialogue` has one.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Story {
    /// What the talks have set, such as `coins` with `[set coins += 1]`.
    pub values: BTreeMap<String, Value>,
    /// How often a place was reached, `mira/hello`, and a choice was taken, `mira/hello/who-are-you`.
    pub seen: BTreeMap<String, u32>,
    /// What the rest of the game says about itself, see [`tell`](Self::tell).
    pub facts: BTreeMap<String, Value>,
    /// For `random:`.
    pub random: Random,
}

impl Default for Story {
    fn default() -> Self {
        Self { values: BTreeMap::new(), seen: BTreeMap::new(), facts: BTreeMap::new(), random: Random::new(1) }
    }
}

/// Where somebody is in a talk.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct At {
    /// The name of the file, without its ending.
    pub talk: String,
    pub place: String,
    /// Counted from the beginning of the place, so that a change of another place moves nothing.
    pub step: u32,
}

/// What comes next in a talk.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    Say(Line),
    Ask(Vec<Choice>),
    /// Something that the story does not do by itself.
    Do(Act),
    End,
    /// The file has changed, or goes round without an end. The talk is over.
    Lost(Fault),
}

/// Something that is said, with its values in it.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Line {
    /// The name of an entity, or `you`, or `me`. Nobody, if it is empty.
    pub who: String,
    pub mood: String,
    /// With its marks: `*strong*`, `~waving~`, `^shaking^`. See [`spans`].
    pub text: String,
    /// What happens while it is said.
    pub cues: Vec<Cue>,
}

/// Something in the middle of a line.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Cue {
    /// After so many letters.
    pub at: u32,
    /// As it is in the file, without the brackets.
    pub what: String,
}

/// Something that the player can say.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Choice {
    pub text: String,
    /// It cannot be taken, and this is why.
    pub locked: Option<String>,
    /// It was taken before.
    pub old: bool,
    /// The one that is meant by Escape.
    pub bye: bool,
    /// Its name in [`Story::seen`], and where it goes on.
    pub key: String,
    pub to: u32,
}

/// What a talk does beside talking.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Set {
        name: String,
        how: How,
        to: Expr,
    },
    Give {
        item: String,
        count: Expr,
    },
    Take {
        item: String,
        count: Expr,
    },
    /// `quest NAME` begins it, `quest NAME done` and `failed` end it, and any other word is a step that is done.
    Quest {
        name: String,
        what: String,
    },
    /// A command of the game, written as after `agentengine send`.
    Send {
        name: String,
        with: Vec<(String, Expr)>,
    },
    Play {
        who: String,
        what: String,
    },
    Sound(String),
    Music(String),
    Stinger(String),
    Effect {
        name: String,
        who: String,
    },
    Shake(f64),
    Wait(f64),
    /// How fast the letters of this line come from here on. 1 is as usual.
    Pace(f64),
    /// Where the camera looks. `all` is everybody who talks.
    Look(String),
    Turn {
        who: String,
        to: String,
    },
    /// Say something over somebody's head, beside this talk.
    Shout(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    Set,
    Add,
    Less,
}

/// What a talk has asked of the game or told it. `Dialogue::step` gives them back.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Told {
    /// A talk has begun, with somebody, or with nobody.
    Began {
        talk: String,
        with: Option<Entity>,
    },
    Ended {
        talk: String,
        with: Option<Entity>,
    },
    /// For the bag of the player.
    Give {
        item: String,
        count: u32,
    },
    Take {
        item: String,
        count: u32,
    },
    /// For the tasks.
    Quest {
        name: String,
        what: String,
    },
    /// For [`command`].
    Send(Value),
}

/// The command of the game that a talk has sent with `[send open_gate]`. `None` if it was no `send`, and a fault if there
/// is no such command.
pub fn command<C: Reflect>(told: &Told) -> Option<Result<C>> {
    let Told::Send(what) = told else { return None };
    Some(agentengine_game::reflect::parse::<C>(what))
}

/// All of one file. The game reads the files by itself, see [`types`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Talk {
    pub places: Vec<Place>,
    /// What stands before the first place: `[set coins = 3]` is what it is before anybody sets it.
    pub first: Vec<(String, Expr)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub name: String,
    pub line: u32,
    /// Something outside of the talks begins here.
    pub open: bool,
    steps: Vec<Stop>,
}

#[derive(Clone, Debug, PartialEq)]
struct Stop {
    line: u32,
    what: What,
}

#[derive(Clone, Debug, PartialEq)]
enum What {
    Say {
        who: String,
        mood: String,
        text: Vec<Bit>,
    },
    /// With where it goes on when none is left.
    Ask(Vec<Offer>, usize),
    Do(Act),
    /// Go on there if this is not so.
    Unless(Expr, usize),
    Go(usize),
    /// To another place, as it is written.
    Jump(String),
    Pick {
        how: Pick,
        key: String,
        ways: Vec<usize>,
        after: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pick {
    /// Any, but not the same twice in a row.
    Random,
    /// The first way once, then the second.
    Once,
    /// One after the other, and the last one stays.
    Turns,
}

#[derive(Clone, Debug, PartialEq)]
struct Offer {
    line: u32,
    text: Vec<Bit>,
    key: String,
    once: bool,
    bye: bool,
    when: Option<Expr>,
    needs: Option<(Expr, Vec<Bit>)>,
    to: usize,
}

/// A part of a text.
#[derive(Clone, Debug, PartialEq)]
enum Bit {
    Text(String),
    Value(Expr),
    Either(Expr, Vec<Bit>, Vec<Bit>),
    Cue(String),
}

/// Something that can be worked out, such as `coins >= 3 and not quest.cat.done`.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Value(Value),
    Name(String),
    Not(Box<Expr>),
    Two(Box<Expr>, Op, Box<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Or,
    And,
    Is,
    IsNot,
    Less,
    AtMost,
    More,
    AtLeast,
    Plus,
    Minus,
    Times,
    By,
}

/// Longer lines do not fit well into a box.
const LONG: usize = 280;
/// Whoever goes on this often without a word goes round.
const STEPS: usize = 2000;
const VERBS: [&str; 16] = [
    "set", "give", "take", "quest", "send", "play", "sound", "music", "stinger", "effect", "shake", "wait", "pace",
    "look", "turn", "shout",
];

/// Lets the game read `assets/dialogues/*.txt`, again whenever one changes, and tell what is wrong in them. `agentengine
/// describe dialogues` shows [`ABOUT`].
pub fn types(types: &mut Types) {
    types.texts::<Talk>("dialogues", "txt", ABOUT, Talk::read).check_files("dialogues", check);
}

/// How a talk is written.
pub const ABOUT: &str = r#"
# A line that begins with `#` is a note. What stands before the first place are values at the beginning.
[set coins = 3]  # Behind a line a note needs two spaces.

== hello
mira (wave): Good morning, {you}! Have you seen my *cat*?
once:
    mira: She is ~round~, she is grey, and she is [wait 0.4] ^gone^.
> A cat? [once]
    mira: Four legs, no manners.
    -> hello
> Here she is. [if bag.cat]
    [take cat] [set coins += 5] [play mira cheer]
    mira: Pudding! You get {coins == 1: one coin | {coins} coins}.
    -> end
> I could look for her for money. [needs coins < 10: you are rich enough]
    [quest cat]
    -> gus/asks
> Bye. [bye]
if quest.cat.done and seen.hello > 1:
    mira: Come back when you want to be scratched.
else:
    mira: Mind the step.

# Who speaks
#   mira: ..           The name of an entity, `you` for who has begun the talk, `me` for whose talk it is. `:` is nobody.
#   mira (sad): ..     Her mood: a movement of her graph, such as wave, cheer, yes, no, and a picture if there is one.
#   A long text goes on in the next line, farther right.
# In a text
#   *strong*  ~waving~  ^shaking^     {coins}     {coins > 3: yes | no}     \* is the sign itself
#   [..] does something when the letters get there.
# What a line in brackets does
#   [set coins += 1]  [set met]  [set gate/opens/open = true]
#                     anything in the world, by its path. A part of an entity: `gate.lamp/light/energy`
#   [give apple 2]  [take coin 3]  [quest cat]  [quest cat found]  [quest cat done]  [quest cat failed]
#   [send open_gate]  [send walk x=1 y=0]     a command of the game, as after `agentengine send`
#   [play cheer]  [play gus wave]  [look gus]  [look all]  [turn gus to mira]  [shout gus/complains]
#   [sound coin]  [music fight]  [music off]  [stinger found]  [effect sparks]  [shake 0.3]  [wait 0.5]  [pace 0.5]
# Choices, one below the other, with what follows farther right. After it the talk goes on below all choices.
#   [once] is gone after it was taken, [if ..] is only there if it is so, [needs ..: why] is there and locked,
#   [bye] is taken with Escape. Anything else in brackets is done when it is taken.
# Where it goes on
#   -> place     -> file/place     -> end. The end of a place is the end of the talk.
#   == place [start]     somebody outside of the talks begins here
# What is said when
#   if ..:   else if ..:   else:     once:   else:     random:     in turn:
#   The ways of the last two begin with `-`: `- mira: Nice weather.` The last one of `in turn:` stays.
# What can be asked, with and or not == != < <= > >= + - * / ( )
#   coins   "text"   seen.hello   seen.gus/asks   seen.hello/a-cat   bag.apple
#   quest.cat.new, and .open .done .failed .ready .found for the step `found`: see `system/quest`
#   hero/health/now     anything in the world, by its path
"#;

// Values.

/// Nothing, 0, false and an empty text are not so. All else is.
pub fn is_so(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(is) => *is,
        Value::Number(number) => number.as_f64() != Some(0.),
        Value::String(text) => !text.is_empty(),
        Value::Array(all) => !all.is_empty(),
        Value::Object(all) => !all.is_empty(),
    }
}
/// What is missing counts as 0.
pub fn number(value: &Value) -> f64 {
    match value {
        Value::Number(number) => number.as_f64().unwrap_or(0.),
        Value::Bool(is) => f64::from(u8::from(*is)),
        Value::String(text) => text.trim().parse().unwrap_or(0.),
        _ => 0.,
    }
}
/// As a player reads it: `3`, and not `3.0`.
pub fn shown(value: &Value) -> String {
    match value {
        Value::Null => "0".into(),
        Value::String(text) => text.clone(),
        Value::Number(_) => {
            let number = (number(value) * 100.).round() / 100.;
            if number == 0. { "0".into() } else { number.to_string() }
        }
        other => other.to_string(),
    }
}
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Bool(_), _) | (_, Value::Bool(_)) => is_so(a) == is_so(b),
        (Value::Null, other) | (other, Value::Null) => !is_so(other),
        (Value::Number(_), _) | (_, Value::Number(_)) => number(a) == number(b),
        _ => a == b,
    }
}
fn of_number(number: f64) -> Value {
    if number == number.trunc() && number.abs() < 1e15 { json!(number as i64) } else { json!(number) }
}

impl Expr {
    /// Read one alone, such as the condition of a task.
    pub fn read(text: &str) -> Result<Self> {
        let mut scan = Scan { text, at: 0 };
        let made = scan.expr(0).and_then(|made| match scan.rest() {
            "" => Ok(made),
            rest => {
                Err(Flaw::new(scan.at, format!("`{}` is left over", brief(rest)), "combine two with `and` or `or`"))
            }
        });
        made.map_err(|flaw| flaw.fault("", 0))
    }
    /// `get` knows the names.
    pub fn value(&self, get: &dyn Fn(&str) -> Value) -> Value {
        match self {
            Self::Value(value) => value.clone(),
            Self::Name(name) => get(name),
            Self::Not(one) => Value::Bool(!is_so(&one.value(get))),
            Self::Two(a, op, b) => {
                let a = a.value(get);
                match op {
                    Op::Or => return if is_so(&a) { a } else { b.value(get) },
                    Op::And => return if is_so(&a) { b.value(get) } else { a },
                    _ => {}
                }
                let b = b.value(get);
                let (x, y) = (number(&a), number(&b));
                match op {
                    Op::Is => Value::Bool(same(&a, &b)),
                    Op::IsNot => Value::Bool(!same(&a, &b)),
                    Op::Less => Value::Bool(x < y),
                    Op::AtMost => Value::Bool(x <= y),
                    Op::More => Value::Bool(x > y),
                    Op::AtLeast => Value::Bool(x >= y),
                    Op::Plus => match (&a, &b) {
                        (Value::String(a), b) => Value::String(format!("{a}{}", shown(b))),
                        _ => of_number(x + y),
                    },
                    Op::Minus => of_number(x - y),
                    Op::Times => of_number(x * y),
                    _ => of_number(if y == 0. { 0. } else { x / y }),
                }
            }
        }
    }
    /// All names in it.
    pub fn names<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Self::Value(_) => {}
            Self::Name(name) => out.push(name),
            Self::Not(one) => one.names(out),
            Self::Two(a, _, b) => {
                a.names(out);
                b.names(out);
            }
        }
    }
}

// Reading.

/// Something wrong at a letter of a line.
#[derive(Debug)]
struct Flaw {
    at: usize,
    cause: String,
    fix: String,
}
impl Flaw {
    fn new(at: usize, cause: impl Into<String>, fix: impl Into<String>) -> Self {
        Self { at, cause: cause.into(), fix: fix.into() }
    }
    /// So many letters later in its line.
    fn after(mut self, letters: usize) -> Self {
        self.at += letters;
        self
    }
    fn fault(self, path: &str, line: u32) -> Fault {
        Fault::new(format!("{} (column {})", self.cause, self.at + 1)).fix(self.fix).at(path, line)
    }
}

fn brief(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= 30 { text.into() } else { format!("{}..", text.chars().take(28).collect::<String>()) }
}
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
/// The name of a place, a file or an entity.
fn is_name(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| is_word(c) || c == '-')
}
/// `Who are you?` as a part of a name.
fn slug(text: &str) -> String {
    let words = text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
    words.take(6).collect::<Vec<_>>().join("-").to_lowercase()
}

struct Scan<'a> {
    text: &'a str,
    at: usize,
}
impl<'a> Scan<'a> {
    fn rest(&self) -> &'a str {
        self.text[self.at..].trim_start()
    }
    fn skip(&mut self) -> &'a str {
        let rest = self.rest();
        self.at = self.text.len() - rest.len();
        rest
    }
    fn take(&mut self, what: &str) -> bool {
        let is = self.skip().starts_with(what);
        self.at += if is { what.len() } else { 0 };
        is
    }
    fn op(&mut self) -> Option<(Op, u8, usize)> {
        const OPS: [(&str, Op, u8); 14] = [
            ("==", Op::Is, 3),
            ("!=", Op::IsNot, 3),
            ("<=", Op::AtMost, 3),
            (">=", Op::AtLeast, 3),
            ("<", Op::Less, 3),
            (">", Op::More, 3),
            ("&&", Op::And, 2),
            ("||", Op::Or, 1),
            ("+", Op::Plus, 4),
            ("-", Op::Minus, 4),
            ("*", Op::Times, 5),
            ("/", Op::By, 5),
            ("and", Op::And, 2),
            ("or", Op::Or, 1),
        ];
        let rest = self.skip();
        let found = OPS.iter().find(|(text, ..)| {
            let word = text.starts_with(char::is_alphabetic);
            rest.strip_prefix(text).is_some_and(|more| !word || !more.starts_with(is_word))
        });
        found.map(|(text, op, binds)| (*op, *binds, text.len()))
    }
    fn expr(&mut self, least: u8) -> Result<Expr, Flaw> {
        let mut left = self.one()?;
        while let Some((op, binds, length)) = self.op().filter(|(_, binds, _)| *binds > least) {
            self.at += length;
            let right = self.expr(binds)?;
            left = Expr::Two(Box::new(left), op, Box::new(right));
        }
        let rest = self.skip();
        if rest.starts_with('=') && !rest.starts_with("==") {
            return Err(Flaw::new(self.at, "`=` compares nothing", "write `==`, and `[set coins = 3]` to change it"));
        }
        Ok(left)
    }
    fn one(&mut self) -> Result<Expr, Flaw> {
        let rest = self.skip();
        let start = self.at;
        if self.take("(") {
            let inner = self.expr(0)?;
            if !self.take(")") {
                return Err(Flaw::new(start, "this `(` is never closed", "write `)` behind it"));
            }
            return Ok(inner);
        }
        if let Some(quote) = rest.chars().next().filter(|c| ['"', '\''].contains(c)) {
            let Some(end) = rest[1..].find(quote) else {
                return Err(Flaw::new(start, "this text is never closed", format!("write {quote} behind it")));
            };
            self.at += end + 2;
            return Ok(Expr::Value(Value::String(rest[1..=end].into())));
        }
        let digits = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
        if rest.starts_with(|c: char| c.is_ascii_digit())
            && let Ok(number) = rest[..digits].parse::<f64>()
        {
            self.at += digits;
            return Ok(Expr::Value(of_number(number)));
        }
        if rest.starts_with('-') {
            self.at += 1;
            let zero = Box::new(Expr::Value(json!(0)));
            return Ok(Expr::Two(zero, Op::Minus, Box::new(self.expr(5)?)));
        }
        if self.take("!") {
            return Ok(Expr::Not(Box::new(self.expr(5)?)));
        }
        let name = name_of(rest);
        self.at += name.len();
        match name {
            "" if rest.is_empty() => Err(Flaw::new(
                start,
                "something is missing here",
                "a name such as `coins`, a number, or a text in quotes",
            )),
            "" => Err(Flaw::new(
                start,
                format!("`{}` is no name, number or text", brief(rest)),
                "write `coins`, `quest.cat.done`, `bag.apple`, `hero/health/now`, `3` or `\"text\"`",
            )),
            "true" => Ok(Expr::Value(Value::Bool(true))),
            "false" => Ok(Expr::Value(Value::Bool(false))),
            // Not so tight as a sum: `not coins > 3`.
            "not" => Ok(Expr::Not(Box::new(self.expr(2)?))),
            "and" | "or" => Err(Flaw::new(start, format!("something is missing before `{name}`"), "")),
            _ => Ok(Expr::Name(name.into())),
        }
    }
}

/// A name with its dots, slashes and hyphens. One of these ends it when no letter follows, so `a - b` is a sum.
fn name_of(text: &str) -> &str {
    let mut end = 0;
    for (i, c) in text.char_indices() {
        let joins = ['.', '/', '-', '#'].contains(&c) && i > 0 && text[i + 1..].starts_with(is_word);
        if !(is_word(c) || joins) || i == 0 && c.is_ascii_digit() {
            break;
        }
        end = i + c.len_utf8();
    }
    &text[..end]
}

impl Act {
    /// Read what stands between two brackets.
    pub fn read(text: &str) -> Result<Self> {
        Self::scan(text).map_err(|flaw| flaw.fault("", 0))
    }
    fn scan(text: &str) -> Result<Self, Flaw> {
        let trimmed = text.trim_start();
        let start = text.len() - trimmed.len();
        let (verb, more) = trimmed.split_once(char::is_whitespace).unwrap_or((trimmed.trim_end(), ""));
        let from = text.len() - more.len();
        let more = more.trim_end();
        let words: Vec<&str> = more.split_whitespace().collect();
        let needs = |fix: &str| Flaw::new(start, format!("`[{}]` does not say enough, or too much", brief(text)), fix);
        let one = |fix: &str| match words[..] {
            [name] => Ok(name.to_owned()),
            _ => Err(needs(fix)),
        };
        let seconds = |fix: &str| match words[..] {
            [number] => number.parse::<f64>().ok().filter(|n| *n >= 0. && n.is_finite()).ok_or_else(|| needs(fix)),
            _ => Err(needs(fix)),
        };
        let expr = |text: &str| {
            let offset = from + more.len() - text.len();
            let mut scan = Scan { text, at: 0 };
            let made = scan.expr(0).map_err(|flaw| flaw.after(offset))?;
            match scan.rest() {
                "" => Ok(made),
                rest => Err(Flaw::new(offset + scan.at, format!("`{}` is left over", brief(rest)), "")),
            }
        };
        let thing = |fix: &str| {
            let (item, count) = more.trim_start().split_once(char::is_whitespace).unwrap_or((more.trim(), "1"));
            if item.is_empty() || item.starts_with(|c: char| c.is_ascii_digit()) {
                return Err(needs(fix));
            }
            let count = if count == "1" { Expr::Value(json!(1)) } else { expr(count)? };
            Ok((item.to_owned(), count))
        };
        Ok(match verb {
            "set" => {
                let name = name_of(more.trim_start());
                let rest = more.trim_start()[name.len()..].trim_start();
                let known = [("+=", How::Add), ("-=", How::Less), ("=", How::Set)];
                let how = known.iter().find_map(|(sign, how)| Some((*how, rest.strip_prefix(sign)?)));
                match how {
                    _ if name.is_empty() => {
                        return Err(needs("write `[set coins = 3]`, `[set coins += 1]` or `[set met]`"));
                    }
                    Some((how, to)) => Self::Set { name: name.into(), how, to: expr(to)? },
                    None if rest.is_empty() => {
                        Self::Set { name: name.into(), how: How::Set, to: Expr::Value(Value::Bool(true)) }
                    }
                    None => return Err(needs("write `[set coins = 3]`, `[set coins += 1]` or `[set met]`")),
                }
            }
            "give" | "take" => {
                let (item, count) = thing("write `[give apple]` or `[take coin 3]`: the thing, and how many")?;
                if verb == "give" { Self::Give { item, count } } else { Self::Take { item, count } }
            }
            "quest" => match words[..] {
                [name] => Self::Quest { name: name.into(), what: "start".into() },
                [name, what] => Self::Quest { name: name.into(), what: what.into() },
                _ => return Err(needs("write `[quest cat]` to begin it, `[quest cat done]`, or `[quest cat STEP]`")),
            },
            "send" => {
                let Some((name, rest)) = words.split_first() else {
                    return Err(needs("write a command of the game: `[send open_gate]` or `[send walk x=1 y=0]`"));
                };
                let mut with = Vec::new();
                for word in rest {
                    let (key, value) = word.split_once('=').unwrap_or(("", word));
                    with.push((key.to_owned(), expr(value)?));
                }
                Self::Send { name: (*name).into(), with }
            }
            "play" => match words[..] {
                [what] => Self::Play { who: String::new(), what: what.into() },
                [who, what] => Self::Play { who: who.into(), what: what.into() },
                _ => return Err(needs("write `[play cheer]` for whoever speaks, or `[play mira cheer]`")),
            },
            "sound" => Self::Sound(one("write `[sound coin]`")?),
            "music" => Self::Music(one("write `[music fight]`, or `[music off]`")?),
            "stinger" => Self::Stinger(one("write `[stinger found]`")?),
            "effect" => match words[..] {
                [name] => Self::Effect { name: name.into(), who: String::new() },
                [name, who] => Self::Effect { name: name.into(), who: who.into() },
                _ => return Err(needs("write `[effect sparks]`, or `[effect sparks mira]`")),
            },
            "shake" => Self::Shake(seconds("write how hard, from 0 to 1: `[shake 0.4]`")?),
            "wait" => Self::Wait(seconds("write the seconds: `[wait 0.5]`")?),
            "pace" => Self::Pace(seconds("write how fast: `[pace 0.5]` is half as fast")?),
            "look" => Self::Look(one("write who: `[look mira]`, or `[look all]`")?),
            "turn" => match words[..] {
                [who, "to", to] | [who, to] => Self::Turn { who: who.into(), to: to.into() },
                _ => return Err(needs("write `[turn mira to gus]`")),
            },
            "shout" => Self::Shout(one("write a place: `[shout gus/complains]`")?),
            _ => {
                let fix = closest(verb, VERBS.into_iter());
                return Err(Flaw::new(
                    start,
                    format!("a talk cannot `{}`", brief(verb)),
                    format!("{fix}, or write `\\[` for a bracket"),
                ));
            }
        })
    }
}

/// Read a text with its values, cues and marks. `at` is the column where it begins.
fn bits(text: &str, inside: bool) -> Result<(Vec<Bit>, usize), Flaw> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut open: Vec<(char, usize)> = Vec::new();
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let next = text[at + c.len_utf8()..].chars().next();
        match c {
            // The marks keep it, and `spans` takes it away.
            '\\' if next.is_some() => {
                let next = next.unwrap_or_default();
                plain.push('\\');
                plain.push(next);
                at += 1 + next.len_utf8();
                continue;
            }
            '|' | '}' if inside => break,
            '{' | '[' => {
                let close = if c == '{' { '}' } else { ']' };
                let Some(length) = matching(&text[at + 1..], c, close) else {
                    let fix = format!("write `{close}` behind it, or `\\{c}` for the sign itself");
                    return Err(Flaw::new(at, format!("this `{c}` is never closed"), fix));
                };
                let inner = &text[at + 1..at + 1 + length];
                if !plain.is_empty() {
                    out.push(Bit::Text(std::mem::take(&mut plain)));
                }
                if c == '[' {
                    Act::scan(inner).map_err(|flaw| flaw.after(at + 1))?;
                    out.push(Bit::Cue(inner.trim().into()));
                } else {
                    out.push(value(inner).map_err(|flaw| flaw.after(at + 1))?);
                }
                at += length + 2;
                continue;
            }
            '*' | '~' | '^' => {
                let before = plain.chars().last().or_else(|| (!out.is_empty()).then_some('x'));
                match open.iter().position(|(mark, _)| *mark == c) {
                    Some(i) if before != Some(' ') => drop(open.remove(i)),
                    None if next.is_some_and(|next| next != ' ') => open.push((c, at)),
                    // With room around it, it is the sign itself.
                    _ => plain.push('\\'),
                }
                plain.push(c);
            }
            _ => plain.push(c),
        }
        at += c.len_utf8();
    }
    if let Some((mark, from)) = open.first() {
        let fix = format!("write `{mark}` behind the last word that it is for, or `\\{mark}` for the sign itself");
        return Err(Flaw::new(*from, format!("this `{mark}` is never closed"), fix));
    }
    if !plain.is_empty() {
        out.push(Bit::Text(plain));
    }
    Ok((out, at))
}

/// How long it is until the bracket that belongs to one before the text.
fn matching(text: &str, open: char, close: char) -> Option<usize> {
    let (mut depth, mut escaped) = (0, false);
    for (i, c) in text.char_indices() {
        match c {
            _ if std::mem::take(&mut escaped) => {}
            '\\' => escaped = true,
            _ if c == open => depth += 1,
            _ if c == close && depth == 0 => return Some(i),
            _ if c == close => depth -= 1,
            _ => {}
        }
    }
    None
}

/// `coins`, or `coins == 1: one coin | {coins} coins`.
fn value(text: &str) -> Result<Bit, Flaw> {
    let mut scan = Scan { text, at: 0 };
    let expr = scan.expr(0)?;
    let rest = scan.skip();
    if rest.is_empty() {
        return Ok(Bit::Value(expr));
    }
    let Some(ways) = rest.strip_prefix(':') else {
        let fix = "write `{coins}`, or `{coins == 1: one coin | many coins}`";
        return Err(Flaw::new(scan.at, format!("`{}` is left over", brief(rest)), fix));
    };
    let from = scan.at + 1;
    let (mut yes, length) = bits(ways, true).map_err(|flaw| flaw.after(from))?;
    let mut no = Vec::new();
    if let Some(other) = ways[length..].strip_prefix('|') {
        let (made, end) = bits(other, true).map_err(|flaw| flaw.after(from + length + 1))?;
        if end < other.len() {
            let fix = "one for yes and one for no. More are lines below `if` and `else`";
            return Err(Flaw::new(from + length + 1 + end, "there are more than two ways", fix));
        }
        no = made;
    }
    trim(&mut yes);
    trim(&mut no);
    Ok(Bit::Either(expr, yes, no))
}
fn trim(bits: &mut [Bit]) {
    if let Some(Bit::Text(first)) = bits.first_mut() {
        *first = first.trim_start().into();
    }
    if let Some(Bit::Text(last)) = bits.last_mut() {
        *last = last.trim_end().into();
    }
}

struct Row<'a> {
    line: u32,
    indent: usize,
    text: &'a str,
}

struct Reading<'a> {
    path: &'a str,
    rows: Vec<Row<'a>>,
    at: usize,
    faults: Vec<Fault>,
    steps: Vec<Stop>,
    /// Of `once`, `random` and `in turn` in this place.
    picks: u32,
    keys: BTreeSet<String>,
}

impl Talk {
    /// Read a file. All that is wrong in it comes at once.
    pub fn read(path: &str, text: &str) -> Result<Self, Vec<Fault>> {
        let mut rows = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let content = line.trim();
            // A single `#` belongs to the text: `Room # 5`.
            let content = content.split_once("  # ").map_or(content, |(own, _)| own.trim_end());
            if content.is_empty() || content.starts_with('#') {
                continue;
            }
            let before = &line[..line.len() - line.trim_start().len()];
            let indent = before.chars().fold(0, |at, c| if c == '\t' { (at / 4 + 1) * 4 } else { at + 1 });
            rows.push(Row { line: i as u32 + 1, indent, text: content });
        }
        let mut reader =
            Reading { path, rows, at: 0, faults: Vec::new(), steps: Vec::new(), picks: 0, keys: BTreeSet::new() };
        let talk = reader.talk();
        if reader.faults.is_empty() { Ok(talk) } else { Err(reader.faults) }
    }
    pub fn place(&self, name: &str) -> Option<&Place> {
        self.places.iter().find(|place| place.name == name)
    }
    /// Everybody who says something in it, by name, with the first line.
    pub fn speakers(&self) -> BTreeMap<&str, u32> {
        let mut all = BTreeMap::new();
        for step in self.places.iter().flat_map(|place| &place.steps) {
            if let What::Say { who, .. } = &step.what {
                all.entry(who.as_str()).or_insert(step.line);
            }
        }
        all.remove("");
        all
    }
    /// All that is done in it, with the line.
    pub fn acts(&self) -> impl Iterator<Item = (u32, Act)> + '_ {
        fn cues(bits: &[Bit], out: &mut Vec<Act>) {
            for bit in bits {
                match bit {
                    Bit::Cue(what) => out.extend(Act::scan(what)),
                    Bit::Either(_, yes, no) => {
                        cues(yes, out);
                        cues(no, out);
                    }
                    _ => {}
                }
            }
        }
        self.places.iter().flat_map(|place| &place.steps).flat_map(|step| {
            let mut found = Vec::new();
            match &step.what {
                What::Do(act) => found.push(act.clone()),
                What::Say { text, .. } => cues(text, &mut found),
                _ => {}
            }
            found.into_iter().map(|act| (step.line, act))
        })
    }
    /// All that is asked in it, with the line.
    pub fn exprs(&self) -> Vec<(u32, &Expr)> {
        fn of<'a>(bits: &'a [Bit], line: u32, out: &mut Vec<(u32, &'a Expr)>) {
            for bit in bits {
                match bit {
                    Bit::Value(expr) => out.push((line, expr)),
                    Bit::Either(expr, yes, no) => {
                        out.push((line, expr));
                        of(yes, line, out);
                        of(no, line, out);
                    }
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        for step in self.places.iter().flat_map(|place| &place.steps) {
            match &step.what {
                What::Say { text, .. } => of(text, step.line, &mut out),
                What::Unless(expr, _) => out.push((step.line, expr)),
                What::Do(Act::Set { to: expr, .. } | Act::Give { count: expr, .. } | Act::Take { count: expr, .. }) => {
                    out.push((step.line, expr))
                }
                What::Ask(all, _) => {
                    for one in all {
                        of(&one.text, one.line, &mut out);
                        out.extend(one.when.iter().map(|expr| (one.line, expr)));
                        if let Some((expr, why)) = &one.needs {
                            out.push((one.line, expr));
                            of(why, one.line, &mut out);
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }
}

impl Reading<'_> {
    fn flaw(&mut self, line: u32, flaw: Flaw) {
        self.faults.push(flaw.fault(self.path, line));
    }
    fn wrong(&mut self, row: usize, cause: impl Into<String>, fix: impl Into<String>) {
        let (line, at) = (self.rows[row].line, self.rows[row].indent);
        self.flaw(line, Flaw::new(at, cause, fix));
    }
    fn push(&mut self, line: u32, what: What) -> usize {
        self.steps.push(Stop { line, what });
        self.steps.len() - 1
    }

    fn talk(&mut self) -> Talk {
        let mut talk = Talk::default();
        while let Some(row) = self.rows.get(self.at) {
            let (text, line) = (row.text, row.line);
            if let Some(head) = text.strip_prefix("==") {
                self.at += 1;
                let (name, open) = self.head(head.trim_matches(['=', ' ', '\t']), line);
                if let Some(other) = talk.places.iter().find(|place| place.name == name) {
                    let cause = format!("`{name}` is there already, in line {}", other.line);
                    self.wrong(self.at - 1, cause, "give one of them another name");
                }
                let steps = self.place();
                talk.places.push(Place { name, line, open, steps });
                continue;
            }
            // What values are at the beginning.
            if talk.places.is_empty() && text.starts_with("[set ") && text.ends_with(']') {
                self.at += 1;
                match Act::scan(&text[1..text.len() - 1]) {
                    Ok(Act::Set { name, how: How::Set, to }) => talk.first.push((name, to)),
                    Ok(_) => self.wrong(self.at - 1, "a beginning is no change", "write `[set coins = 3]`"),
                    Err(flaw) => self.flaw(line, flaw.after(1)),
                }
                continue;
            }
            // A small talk needs no name.
            let steps = self.place();
            talk.places.push(Place { name: "start".into(), line, open: false, steps });
        }
        if talk.places.is_empty() && self.faults.is_empty() {
            let fix = "write `== hello` and below it a line such as `mira: Good morning!`";
            self.faults.push(Fault::new("nobody says anything here").fix(fix).at(self.path, 1));
        }
        talk
    }

    /// `hello`, or `again [start]`.
    fn head(&mut self, text: &str, line: u32) -> (String, bool) {
        let (name, more) = text.split_once('[').map_or((text, ""), |(name, more)| (name.trim(), more));
        let open = more.trim_end_matches(']').trim();
        if !is_name(name) || name == "end" {
            let fix = "write one word: `== hello`, `== at-the-well`. `end` is taken";
            self.flaw(line, Flaw::new(3, format!("`{}` is no name for a place", brief(name)), fix));
        }
        if !["", "start"].contains(&open) {
            let fix = "`[start]` is for a place where something outside of the talks begins";
            self.flaw(line, Flaw::new(3 + name.len(), format!("a place knows no `[{}]`", brief(open)), fix));
        }
        (name.into(), open == "start")
    }

    /// The steps up to the next head.
    fn place(&mut self) -> Vec<Stop> {
        (self.steps, self.picks) = (Vec::new(), 0);
        self.keys.clear();
        while let Some(row) = self.rows.get(self.at).filter(|row| !row.text.starts_with("==")) {
            let indent = row.indent;
            self.block(indent);
        }
        if self.steps.is_empty() && self.at > 0 {
            self.wrong(self.at - 1, "nothing happens in this place", "write a line below it, such as `mira: Hello!`");
        }
        std::mem::take(&mut self.steps)
    }

    /// Everything with the same indent. `true` if nobody comes out at its end.
    fn block(&mut self, indent: usize) -> bool {
        let mut ends = false;
        while let Some(row) = self.rows.get(self.at) {
            if row.indent < indent || row.text.starts_with("==") {
                break;
            }
            if row.indent > indent {
                let fix = "begin it below the line before. Only what follows `> choice`, `if`, `once:` and `random:` \
                           is farther right";
                self.wrong(self.at, "this is farther right than what it belongs to", fix);
                let deeper = self.rows[self.at].indent;
                self.block(deeper);
                continue;
            }
            if ends {
                let fix = "take it away, or put it before what goes on elsewhere";
                self.wrong(self.at, "nobody gets here: everything before goes on elsewhere", fix);
            }
            ends = self.statement(indent);
        }
        ends
    }

    /// What is below a line, and farther right.
    fn below(&mut self, indent: usize) -> Option<bool> {
        let deeper = self.rows.get(self.at).filter(|row| row.indent > indent && !row.text.starts_with("=="))?.indent;
        Some(self.block(deeper))
    }

    fn statement(&mut self, indent: usize) -> bool {
        let row = &self.rows[self.at];
        let (text, line) = (row.text, row.line);
        if text.starts_with("->") {
            self.at += 1;
            return self.jump(text, line);
        }
        if text.starts_with('>') {
            return self.choices(indent);
        }
        if text.starts_with('[') {
            self.at += 1;
            self.acts(text, line, indent);
            return false;
        }
        let word = text.split(|c: char| !is_word(c)).next().unwrap_or("");
        let colon = |start: &str| text.strip_prefix(start).is_some_and(|rest| rest.trim_start().starts_with(':'));
        match word {
            "if" if text[2..].starts_with(' ') => return self.branch(indent),
            "once" if colon("once") => return self.once(indent),
            "random" if colon("random") => return self.pick(indent, Pick::Random),
            "in" if text.starts_with("in turn:") => return self.pick(indent, Pick::Turns),
            "else" => {
                let fix = "put it below an `if ..:` or `once:` with the same beginning, with nothing else in between";
                self.wrong(self.at, "this `else` belongs to nothing", fix);
                self.at += 1;
                self.below(indent);
                return false;
            }
            _ => {}
        }
        self.say(indent);
        false
    }

    /// `-> there`. It always goes.
    fn jump(&mut self, text: &str, line: u32) -> bool {
        let to = text[2..].trim();
        if !to.split('/').all(is_name) || to.split('/').count() > 2 {
            let fix = "write `-> bye`, `-> gus/bye` for a place of another file, or `-> end`";
            let at = self.rows[self.at - 1].indent;
            self.flaw(line, Flaw::new(at, format!("`{}` is no place", brief(to)), fix));
        }
        self.push(line, What::Jump(to.into()));
        true
    }

    /// `[give apple] [sound coin]`
    fn acts(&mut self, text: &str, line: u32, indent: usize) {
        let mut at = 0;
        while at < text.len() {
            let rest = &text[at..];
            let Some(inner) = rest.strip_prefix('[') else {
                let fix = "a line that begins with `[` only does something. What is said begins with who says it: \
                           `mira: [wait 1] Well.`";
                self.flaw(line, Flaw::new(indent + at, format!("nobody says `{}`", brief(rest)), fix));
                return;
            };
            let Some(length) = matching(inner, '[', ']') else {
                self.flaw(line, Flaw::new(indent + at, "this `[` is never closed", "write `]` behind it"));
                return;
            };
            match Act::scan(&inner[..length]) {
                Ok(act) => drop(self.push(line, What::Do(act))),
                Err(flaw) => self.flaw(line, flaw.after(indent + at + 1)),
            }
            at += length + 2;
            at = text.len() - text[at..].trim_start().len();
        }
    }

    /// `mira (sad): Good *morning*.`, which goes on in lines that are farther right.
    fn say(&mut self, indent: usize) {
        let (text, line) = (self.rows[self.at].text, self.rows[self.at].line);
        self.at += 1;
        let head = text.split_once(':').map(|(head, rest)| (head.trim(), rest));
        let who = head.and_then(|(head, rest)| match head.split_once('(') {
            None => Some((head, "", rest)),
            Some((who, mood)) => Some((who.trim(), mood.strip_suffix(')')?.trim(), rest)),
        });
        let who = who.filter(|(who, mood, _)| (who.is_empty() || is_name(who)) && (mood.is_empty() || is_name(mood)));
        let Some((who, mood, rest)) = who else {
            let fix = "write who says it: `mira: Hello.`, `mira (sad): Oh.`, or `: It rains.` if nobody does. A choice \
                       begins with `>`, what is done stands in `[..]`, and `->` goes to a place";
            self.flaw(line, Flaw::new(indent, format!("`{}` is nothing that a talk knows", brief(text)), fix));
            while self.rows.get(self.at).is_some_and(|row| row.indent > indent) {
                self.at += 1;
            }
            return;
        };
        let column = indent + text.len() - rest.trim_start().len();
        // Where each line of the file begins in the whole text.
        let mut all = rest.trim().to_owned();
        let mut parts = vec![(0, line, column)];
        while let Some(row) = self.rows.get(self.at).filter(|row| row.indent > indent && !row.text.starts_with("==")) {
            if row.text.starts_with('>') || row.text.starts_with("->") {
                break;
            }
            all.push_str(if all.is_empty() { "" } else { " " });
            parts.push((all.len(), row.line, row.indent));
            all.push_str(row.text);
            self.at += 1;
        }
        if all.is_empty() {
            self.flaw(line, Flaw::new(column, "nothing is said here", "write a text behind the colon"));
            return;
        }
        match bits(&all, false) {
            Ok((text, _)) => drop(self.push(line, What::Say { who: who.into(), mood: mood.into(), text })),
            Err(mut flaw) => {
                let (from, line, column) = *parts.iter().rfind(|(from, ..)| *from <= flaw.at).unwrap_or(&parts[0]);
                flaw.at = flaw.at - from + column;
                self.flaw(line, flaw);
            }
        }
    }

    /// `if coins >= 3:`, with what is below it or behind it, and `else`.
    fn branch(&mut self, indent: usize) -> bool {
        let (mut ends, mut whole) = (true, false);
        let mut leave = Vec::new();
        loop {
            let (text, line) = (self.rows[self.at].text, self.rows[self.at].line);
            let after = text.strip_prefix("else").map_or(text, str::trim_start);
            let test = after.strip_prefix("if ").map(|rest| {
                let from = text.len() - rest.len();
                let mut scan = Scan { text: rest, at: 0 };
                let made = scan.expr(0).and_then(|expr| match scan.take(":") {
                    true => Ok((expr, from + scan.at)),
                    false => {
                        let left = scan.rest();
                        let cause = if left.is_empty() {
                            "a `:` is missing".into()
                        } else {
                            format!("`{}` is left over", brief(left))
                        };
                        Err(Flaw::new(scan.at, cause, "write `if coins >= 3:`, and below it what happens then"))
                    }
                });
                made.map_err(|flaw| flaw.after(indent + from))
            });
            let (skip, rest) = match test {
                Some(Ok((expr, rest))) => (Some(self.push(line, What::Unless(expr, 0))), rest),
                Some(Err(flaw)) => {
                    self.flaw(line, flaw);
                    (None, text.len())
                }
                None => {
                    whole = true;
                    (None, text.find(':').map_or(text.len(), |at| at + 1))
                }
            };
            ends &= self.body(indent, rest);
            leave.push(self.push(line, What::Go(0)));
            if let Some(skip) = skip {
                let next = self.steps.len();
                if let What::Unless(_, to) = &mut self.steps[skip].what {
                    *to = next;
                }
            }
            if whole || !self.is_else(indent) {
                break;
            }
        }
        self.leave(leave);
        ends && whole
    }

    fn is_else(&self, indent: usize) -> bool {
        self.rows.get(self.at).is_some_and(|row| {
            let more = row.text.strip_prefix("else").map(str::trim_start);
            row.indent == indent && more.is_some_and(|more| more.starts_with(':') || more.starts_with("if "))
        })
    }

    /// What stands behind the colon of the present line, or below it.
    fn body(&mut self, indent: usize, from: usize) -> bool {
        let row = &self.rows[self.at];
        let (text, line) = (row.text, row.line);
        let rest = text[from.min(text.len())..].trim_start();
        if !rest.is_empty() {
            let at = indent + text.len() - rest.len();
            self.rows[self.at] = Row { line, indent: at, text: rest };
            return self.statement(at);
        }
        self.at += 1;
        self.below(indent).unwrap_or_else(|| {
            let fix = "write what happens below it, farther right";
            self.flaw(line, Flaw::new(indent, "nothing belongs to this", fix));
            false
        })
    }

    fn leave(&mut self, all: Vec<usize>) {
        let next = self.steps.len();
        for one in all {
            if let What::Go(to) = &mut self.steps[one].what {
                *to = next;
            }
        }
    }

    fn key(&mut self) -> String {
        self.picks += 1;
        format!("#{}", self.picks)
    }

    fn once(&mut self, indent: usize) -> bool {
        let line = self.rows[self.at].line;
        let key = self.key();
        let pick = self.push(line, What::Pick { how: Pick::Once, key, ways: Vec::new(), after: 0 });
        let first = self.steps.len();
        let from = self.rows[self.at].text.find(':').map_or(0, |at| at + 1);
        let mut ends = self.body(indent, from);
        let mut leave = vec![self.push(line, What::Go(0))];
        let mut ways = vec![first];
        if self.is_else(indent) && !self.rows[self.at].text[4..].trim_start().starts_with("if ") {
            ways.push(self.steps.len());
            let from = self.rows[self.at].text.find(':').map_or(0, |at| at + 1);
            ends &= self.body(indent, from);
            leave.push(self.push(line, What::Go(0)));
        } else {
            ends = false;
        }
        self.leave(leave);
        self.settle(pick, ways);
        ends
    }

    /// `random:` or `in turn:`, with a `-` before each way.
    fn pick(&mut self, indent: usize, how: Pick) -> bool {
        let line = self.rows[self.at].line;
        self.at += 1;
        let key = self.key();
        let pick = self.push(line, What::Pick { how, key, ways: Vec::new(), after: 0 });
        let (mut ways, mut leave, mut ends) = (Vec::new(), Vec::new(), true);
        while let Some(row) = self.rows.get(self.at) {
            let Some(rest) = row.text.strip_prefix('-').filter(|rest| rest.starts_with(' ')) else { break };
            if row.indent < indent {
                break;
            }
            let (own, line) = (row.indent, row.line);
            let text = rest.trim_start();
            let at = own + row.text.len() - text.len();
            self.rows[self.at] = Row { line, indent: at, text };
            ways.push(self.steps.len());
            ends &= self.block(at);
            leave.push(self.push(line, What::Go(0)));
        }
        if ways.is_empty() {
            let fix = "write the ways below it, each with a `-`: `- mira: Nice weather.`";
            self.flaw(line, Flaw::new(indent, "there is nothing to choose from", fix));
        }
        self.leave(leave);
        self.settle(pick, ways);
        ends
    }

    fn settle(&mut self, pick: usize, all: Vec<usize>) {
        let next = self.steps.len();
        if let What::Pick { ways, after, .. } = &mut self.steps[pick].what {
            (*ways, *after) = (all, next);
        }
    }

    /// All choices that stand below each other, and what follows each.
    fn choices(&mut self, indent: usize) -> bool {
        let line = self.rows[self.at].line;
        let ask = self.push(line, What::Ask(Vec::new(), 0));
        let (mut all, mut leave, mut ends, mut always) = (Vec::new(), Vec::new(), true, false);
        while let Some(row) = self.rows.get(self.at) {
            let is_one = row.indent == indent && row.text.starts_with('>');
            if !is_one {
                break;
            }
            let (text, line) = (row.text, row.line);
            self.at += 1;
            let start = self.steps.len();
            match self.choice(text, line) {
                Ok(mut one) => {
                    always |= !one.once && one.when.is_none() && one.needs.is_none();
                    while !self.keys.insert(one.key.clone()) {
                        one.key.push('+');
                    }
                    one.to = start;
                    all.push(one);
                }
                Err(flaw) => self.flaw(line, flaw.after(indent)),
            }
            ends &= self.below(indent).unwrap_or(false);
            leave.push(self.push(line, What::Go(0)));
        }
        self.leave(leave);
        let next = self.steps.len();
        self.steps[ask].what = What::Ask(all, next);
        ends && always
    }

    /// `> Here is your cat. [if bag.cat] [once]`. What it does when it is taken goes before what is below it.
    fn choice(&mut self, text: &str, line: u32) -> Result<Offer, Flaw> {
        let mut one = Offer {
            line,
            text: Vec::new(),
            key: String::new(),
            once: false,
            bye: false,
            when: None,
            needs: None,
            to: 0,
        };
        let mut said = String::new();
        let mut at = 1;
        while let Some(c) = text[at..].chars().next() {
            if c == '\\' {
                let length = text[at + 1..].chars().next().map_or(0, char::len_utf8);
                said.push_str(&text[at..at + 1 + length]);
                at += 1 + length;
                continue;
            }
            if c != '[' {
                // A bracket in a value is none of the choice.
                let length =
                    if c == '{' { matching(&text[at + 1..], '{', '}').map_or(1, |n| n + 2) } else { c.len_utf8() };
                said.push_str(&text[at..at + length]);
                at += length;
                continue;
            }
            let Some(length) = matching(&text[at + 1..], '[', ']') else {
                return Err(Flaw::new(at, "this `[` is never closed", "write `]` behind it, or `\\[`"));
            };
            let inner = &text[at + 1..at + 1 + length];
            let place = at + 1;
            let expr = |from: usize| {
                let mut scan = Scan { text: &inner[from..], at: 0 };
                let made = scan.expr(0).map_err(|flaw| flaw.after(place + from))?;
                Ok::<_, Flaw>((made, scan.rest()))
            };
            let over = |rest: &str| Flaw::new(place, format!("`{}` is left over", brief(rest)), "");
            match inner.split_whitespace().next().unwrap_or("") {
                "once" => one.once = true,
                "bye" => one.bye = true,
                "if" => {
                    let (made, rest) = expr(2)?;
                    if !rest.is_empty() {
                        return Err(over(rest));
                    }
                    one.when = Some(made);
                }
                "needs" => {
                    let (made, rest) = expr(5)?;
                    let why = match rest.strip_prefix(':') {
                        Some(why) => bits(why.trim(), false).map_err(|flaw| flaw.after(place))?.0,
                        None if rest.is_empty() => Vec::new(),
                        None => return Err(over(rest)),
                    };
                    one.needs = Some((made, why));
                }
                _ => {
                    let act = Act::scan(inner).map_err(|mut flaw| {
                        if flaw.cause.starts_with("a talk cannot") {
                            flaw.fix = format!(
                                "{}. A choice also has `[once]`, `[bye]`, `[if ..]` and `[needs ..]`",
                                flaw.fix
                            );
                        }
                        flaw.after(place)
                    })?;
                    self.push(line, What::Do(act));
                }
            }
            at += length + 2;
        }
        let said = said.trim();
        if said.is_empty() {
            return Err(Flaw::new(0, "this choice says nothing", "write `> Who are you?`"));
        }
        one.key = slug(said);
        one.text = bits(said, false).map_err(|flaw| flaw.after(2))?.0;
        Ok(one)
    }
}

// Going through a talk.

impl Story {
    /// Say something that talks and tasks can ask for: after `story.tell("bag", json!({"apple": 2}))` there is
    /// `bag.apple`. Call it in each step, or whenever it changes.
    pub fn tell(&mut self, name: &str, what: impl Into<Value>) {
        let what = what.into();
        if self.facts.get(name) != Some(&what) {
            self.facts.insert(name.into(), what);
        }
    }

    /// What a name stands for: `coins`, `bag.apple`, `quest.cat.done`, `seen.hello` for a place of this talk or
    /// `seen.mira/hello`, or `hero/health/now` for anything in the world. What nobody knows is null, which counts as 0.
    pub fn get(&self, world: &World, talk: &str, name: &str) -> Value {
        if let Some(place) = name.strip_prefix("seen.") {
            let own = self.seen.get(place).or_else(|| self.seen.get(&format!("{talk}/{place}")));
            return json!(own.copied().unwrap_or(0));
        }
        if let Some(value) = self.values.get(name) {
            return value.clone();
        }
        let mut words = name.split('.');
        if let Some(fact) = words.next().and_then(|head| self.facts.get(head)) {
            return words.try_fold(fact, |all, word| all.get(word)).cloned().unwrap_or(Value::Null);
        }
        if name.contains('/') {
            return find(world, name).ok().and_then(|found| Some(found.into_iter().next()?.1)).unwrap_or(Value::Null);
        }
        let files = world.files::<Talk>();
        let own = files.get(talk).into_iter().chain(files.values()).flat_map(|talk| &talk.first);
        let first = own.into_iter().find(|(own, _)| own == name);
        first.map_or(Value::Null, |(_, expr)| expr.value(&|_| Value::Null))
    }
    pub fn value(&self, world: &World, talk: &str, expr: &Expr) -> Value {
        expr.value(&|name| self.get(world, talk, name))
    }
    /// The same as a number of things.
    pub fn count(&self, world: &World, talk: &str, expr: &Expr) -> u32 {
        number(&self.value(world, talk, expr)).round().clamp(0., 1e9) as u32
    }
    /// Whether something is so that is written like behind an `if`. A mistake in it is not so.
    pub fn is(&self, world: &World, test: &str) -> bool {
        Expr::read(test).is_ok_and(|expr| is_so(&self.value(world, "", &expr)))
    }

    /// Where a talk begins: `mira` for the first place of `assets/dialogues/mira.txt`, or `mira/again`.
    pub fn begin(&mut self, world: &World, talk: &str) -> Result<At> {
        let (file, place) = talk.split_once('/').unwrap_or((talk, ""));
        let files = world.files::<Talk>();
        let own = files.find(file).map_err(|fault| fault.at(format!("assets/dialogues/{file}.txt"), 0))?;
        let known = if place.is_empty() { own.places.first() } else { own.place(place) };
        let Some(found) = known else {
            let fix = closest(place, own.places.iter().map(|place| place.name.as_str()));
            return Err(Fault::new(format!("there is no place `{place}`")).fix(fix).at(path_of(file), 0));
        };
        Ok(self.enter(file, &found.name))
    }
    fn enter(&mut self, talk: &str, place: &str) -> At {
        *self.seen.entry(format!("{talk}/{place}")).or_default() += 1;
        At { talk: talk.into(), place: place.into(), step: 0 }
    }

    /// Go on until something has to be shown, or done by somebody else. After [`Next::Ask`] call
    /// [`choose`](Self::choose), and after all others this again.
    pub fn next(&mut self, world: &mut World, at: &mut At) -> Next {
        let files = world.files::<Talk>();
        for _ in 0..STEPS {
            let Some(place) = files.get(&at.talk).and_then(|talk| talk.place(&at.place)) else {
                return Next::Lost(Fault::new(format!("`{}/{}` is gone", at.talk, at.place)).at(path_of(&at.talk), 0));
            };
            let Some(stop) = place.steps.get(at.step as usize) else { return Next::End };
            at.step += 1;
            match &stop.what {
                What::Say { who, mood, text } => {
                    let (text, cues) = self.text(world, &at.talk, text);
                    return Next::Say(Line { who: who.clone(), mood: mood.clone(), text, cues });
                }
                What::Ask(all, after) => {
                    let choices = self.choices(world, at, all);
                    if choices.is_empty() {
                        at.step = *after as u32;
                        continue;
                    }
                    // A changed file shows here at once.
                    at.step -= 1;
                    return Next::Ask(choices);
                }
                What::Do(act) => {
                    if let Some(act) = self.act(world, &at.talk, act) {
                        return Next::Do(act);
                    }
                }
                What::Unless(expr, to) => {
                    if !is_so(&self.value(world, &at.talk, expr)) {
                        at.step = *to as u32;
                    }
                }
                What::Go(to) => at.step = *to as u32,
                What::Jump(to) if to == "end" => return Next::End,
                What::Jump(to) => match resolve(&files, &at.talk, to) {
                    Some((talk, place)) => *at = self.enter(&talk, &place),
                    None => {
                        return Next::Lost(
                            Fault::new(format!("there is no place `{to}`")).at(path_of(&at.talk), stop.line),
                        );
                    }
                },
                What::Pick { how, key, ways, after } => {
                    let way = self.pick(*how, format!("{}/{}/{key}", at.talk, at.place), ways.len());
                    at.step = way.and_then(|way| ways.get(way)).copied().unwrap_or(*after) as u32;
                }
            }
        }
        let cause = format!("`{}` goes round and round, and nobody says anything", at.place);
        Next::Lost(Fault::new(cause).fix("let somebody say something on the way").at(path_of(&at.talk), 0))
    }
    /// Whether there is something to choose now, without anything that happens or is said before. So the choices can
    /// stand below the last line, before anybody goes on.
    pub fn asks(&self, world: &World, at: &At) -> bool {
        let files = world.files::<Talk>();
        // What is counted on the way there is counted in a copy.
        let (mut at, mut copy) = (at.clone(), None::<Self>);
        for _ in 0..STEPS {
            let story = copy.as_ref().unwrap_or(self);
            let Some(place) = files.get(&at.talk).and_then(|talk| talk.place(&at.place)) else { return false };
            at.step = match place.steps.get(at.step as usize).map(|stop| &stop.what) {
                Some(What::Ask(all, _)) => return !story.choices(world, &at, all).is_empty(),
                Some(What::Go(to)) => *to as u32,
                Some(What::Unless(expr, to)) if !is_so(&story.value(world, &at.talk, expr)) => *to as u32,
                Some(What::Unless(..)) => at.step + 1,
                Some(What::Jump(to)) if to != "end" => {
                    let Some((talk, place)) = resolve(&files, &at.talk, to) else { return false };
                    at = copy.get_or_insert_with(|| self.clone()).enter(&talk, &place);
                    continue;
                }
                Some(What::Pick { how: how @ (Pick::Once | Pick::Turns), key, ways, after }) => {
                    let key = format!("{}/{}/{key}", at.talk, at.place);
                    let way = copy.get_or_insert_with(|| self.clone()).pick(*how, key, ways.len());
                    way.and_then(|way| ways.get(way)).copied().unwrap_or(*after) as u32
                }
                _ => return false,
            };
        }
        false
    }
    /// Take one of the choices that [`next`](Self::next) has given.
    pub fn choose(&mut self, at: &mut At, choice: &Choice) {
        *self.seen.entry(choice.key.clone()).or_default() += 1;
        at.step = choice.to;
    }

    /// Do what belongs to the story. What does not comes back.
    pub fn act(&mut self, world: &mut World, talk: &str, act: &Act) -> Option<Act> {
        let Act::Set { name, how, to } = act else { return Some(act.clone()) };
        let to = self.value(world, talk, to);
        let to = match how {
            How::Set => to,
            How::Add => match self.get(world, talk, name) {
                Value::String(before) => Value::String(before + &shown(&to)),
                before => of_number(number(&before) + number(&to)),
            },
            How::Less => of_number(number(&self.get(world, talk, name)) - number(&to)),
        };
        if !name.contains('/') {
            self.values.insert(name.clone(), to);
        } else if write_value(world, name, &to).is_err() {
            return Some(act.clone());
        }
        None
    }
    /// The command that `[send ..]` stands for. A word that is no name is a text.
    pub fn send(&self, world: &World, talk: &str, name: &str, with: &[(String, Expr)]) -> Value {
        let value = |expr: &Expr| match (expr, self.value(world, talk, expr)) {
            (Expr::Name(word), Value::Null) => json!(word),
            (_, value) => value,
        };
        match with {
            [] => json!(name),
            [(key, one)] if key.is_empty() => json!({name: value(one)}),
            all => json!({name: all.iter().map(|(key, one)| (key.clone(), value(one))).collect::<BTreeMap<_, _>>()}),
        }
    }

    fn pick(&mut self, how: Pick, key: String, ways: usize) -> Option<usize> {
        let before = self.seen.get(&key).copied().unwrap_or(0);
        let last = ways.checked_sub(1)?;
        let (way, now) = match how {
            Pick::Once => ((before > 0).into(), 1),
            Pick::Turns => ((before as usize).min(last), before.saturating_add(1)),
            Pick::Random => {
                let others = if before > 0 && last > 0 { last - 1 } else { last };
                let way = self.random.whole(0, others as i64) as usize;
                let way = way + usize::from(before > 0 && last > 0 && way + 1 >= before as usize);
                (way, way as u32 + 1)
            }
        };
        self.seen.insert(key, now);
        (way < ways).then_some(way)
    }

    fn choices(&self, world: &World, at: &At, all: &[Offer]) -> Vec<Choice> {
        let mut out = Vec::new();
        for one in all {
            let key = format!("{}/{}/{}", at.talk, at.place, one.key);
            let old = self.seen.get(&key).is_some_and(|times| *times > 0);
            let is = |expr: &Expr| is_so(&self.value(world, &at.talk, expr));
            if one.once && old || one.when.as_ref().is_some_and(|expr| !is(expr)) {
                continue;
            }
            let locked = one.needs.as_ref().filter(|(expr, _)| !is(expr));
            out.push(Choice {
                text: self.text(world, &at.talk, &one.text).0,
                locked: locked.map(|(_, why)| plain(&self.text(world, &at.talk, why).0)),
                old,
                bye: one.bye,
                key,
                to: one.to as u32,
            });
        }
        // What cannot be taken is no choice.
        if out.iter().all(|one| one.locked.is_some()) {
            out.clear();
        }
        out
    }

    /// With all values in it, and what happens at which letter.
    fn text(&self, world: &World, talk: &str, bits: &[Bit]) -> (String, Vec<Cue>) {
        fn add(story: &Story, world: &World, talk: &str, bits: &[Bit], text: &mut String, cues: &mut Vec<Cue>) {
            for bit in bits {
                match bit {
                    // A cue between two words leaves one space there, and not two.
                    Bit::Text(more) if text.is_empty() || text.ends_with(' ') => text.push_str(more.trim_start()),
                    Bit::Text(more) => text.push_str(more),
                    Bit::Cue(what) => cues.push(Cue { at: letters(text), what: what.clone() }),
                    Bit::Value(expr) => text.push_str(&escaped(&shown(&story.value(world, talk, expr)))),
                    Bit::Either(expr, yes, no) => {
                        let way = if is_so(&story.value(world, talk, expr)) { yes } else { no };
                        add(story, world, talk, way, text, cues);
                    }
                }
            }
        }
        let (mut text, mut cues) = (String::new(), Vec::new());
        add(self, world, talk, bits, &mut text, &mut cues);
        (text, cues)
    }
}

/// The file and the place that a jump means: a place beside it, `gus/bye`, or `gus` for the first place there.
fn resolve(files: &BTreeMap<String, Talk>, talk: &str, to: &str) -> Option<(String, String)> {
    let found = |file: &str, place: &str| Some((file.to_owned(), files.get(file)?.place(place)?.name.clone()));
    match to.split_once('/') {
        Some((file, place)) => found(file, place),
        None => found(talk, to).or_else(|| Some((to.into(), files.get(to)?.places.first()?.name.clone()))),
    }
}

fn path_of(talk: &str) -> String {
    format!("assets/dialogues/{talk}.txt")
}

// Texts.

/// A part of a line with one look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub text: String,
    /// `*so*`
    pub strong: bool,
    /// `~so~`
    pub waves: bool,
    /// `^so^`
    pub shakes: bool,
}

/// The parts of a line, without the marks.
pub fn spans(text: &str) -> Vec<Span> {
    let mut out = vec![Span::default()];
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        let mut next = out[out.len() - 1].clone();
        match c {
            '*' => next.strong = !next.strong,
            '~' => next.waves = !next.waves,
            '^' => next.shakes = !next.shakes,
            c => {
                let c = if c == '\\' { chars.next().unwrap_or(c) } else { c };
                out.iter_mut().last().into_iter().for_each(|last| last.text.push(c));
                continue;
            }
        }
        next.text.clear();
        out.push(next);
    }
    out.retain(|span| !span.text.is_empty());
    out
}
/// Only its letters.
pub fn plain(text: &str) -> String {
    spans(text).into_iter().map(|span| span.text).collect()
}
fn letters(text: &str) -> u32 {
    plain(text).chars().count() as u32
}
fn escaped(text: &str) -> String {
    text.chars().flat_map(|c| ['\\', c].into_iter().skip(usize::from(!"*~^\\".contains(c)))).collect()
}

// Looking for mistakes that no line shows alone.

/// All that is wrong between the talks: places that do not exist or are never reached, talks that go round, choices that
/// can all be gone, and names that nobody knows.
pub fn check(world: &World) -> Vec<Fault> {
    let files = world.files::<Talk>();
    let mut faults = Vec::new();
    let (items, quests) = (world.names_of_files("items"), world.names_of_files("quests"));
    let mut known: BTreeSet<String> = BTreeSet::new();
    for talk in files.values() {
        known.extend(talk.first.iter().map(|(name, _)| name.clone()));
        known.extend(talk.acts().filter_map(|(_, act)| match act {
            Act::Set { name, .. } => Some(name),
            _ => None,
        }));
    }
    let mut met: BTreeSet<(String, String)> = BTreeSet::new();
    let mut open: Vec<(String, String)> = Vec::new();
    for (name, talk) in files.iter() {
        let own = talk.places.iter().enumerate().filter(|(i, place)| *i == 0 || place.open);
        open.extend(own.map(|(_, place)| (name.clone(), place.name.clone())));
    }
    while let Some(next) = open.pop() {
        if !met.insert(next.clone()) {
            continue;
        }
        let Some(place) = files.get(&next.0).and_then(|talk| talk.place(&next.1)) else { continue };
        open.extend(ways(place).into_iter().filter_map(|(_, to)| resolve(&files, &next.0, &to)));
    }
    for (name, talk) in files.iter() {
        let path = path_of(name);
        let mut tell = |line: u32, cause: String, fix: String| faults.push(Fault::new(cause).fix(fix).at(&*path, line));
        for place in &talk.places {
            for (line, to) in ways(place) {
                if to != "end" && resolve(&files, name, &to).is_none() {
                    let places = talk.places.iter().map(|place| place.name.as_str());
                    let fix = match to.split_once('/') {
                        Some((file, there)) => match files.get(file) {
                            Some(other) => closest(there, other.places.iter().map(|place| place.name.as_str())),
                            None => closest(file, files.keys().map(String::as_str)),
                        },
                        None => closest(&to, places.chain(files.keys().map(String::as_str)).chain(["end"])),
                    };
                    tell(line, format!("there is no place `{to}`"), fix);
                }
            }
            if !met.contains(&(name.clone(), place.name.clone())) {
                let fix = format!(
                    "go there with `-> {0}`, or write `== {0} [start]` if a scene or the game begins there",
                    place.name
                );
                tell(place.line, format!("warning: nobody gets to `{}`", place.name), fix);
            }
            if goes_round(&files, name, place) {
                let fix = "let somebody say something on the way, or ask with `if` whether to go on";
                tell(place.line, format!("`{}` goes round for ever, and nobody says anything", place.name), fix.into());
            }
            for (i, stop) in place.steps.iter().enumerate() {
                match &stop.what {
                    What::Say { text, .. } if longest(text) > LONG => {
                        let cause = format!("warning: {} letters are too many for one box", longest(text));
                        tell(stop.line, cause, format!("make two lines of it, each below {LONG}"));
                    }
                    What::Ask(all, after)
                        if *after >= place.steps.len()
                            && i > 0
                            && all.iter().all(|one| one.once || one.when.is_some() || one.needs.is_some()) =>
                    {
                        let cause = "warning: a day comes when none of these choices is left, and the talk stops here";
                        let fix = "leave one without `[once]`, `[if ..]` and `[needs ..]`, such as `> Bye. [bye]`, or \
                                   write a line below them for that day";
                        tell(stop.line, cause.into(), fix.into());
                    }
                    _ => {}
                }
            }
        }
        for (line, act) in talk.acts() {
            let (what, all, asked) = match &act {
                Act::Give { item, .. } | Act::Take { item, .. } => ("thing", &items, item),
                Act::Quest { name, .. } => ("task", &quests, name),
                Act::Shout(to) if resolve(&files, name, to).is_none() => {
                    let places = talk.places.iter().map(|place| place.name.as_str());
                    let fix = closest(to, places.chain(files.keys().map(String::as_str)));
                    tell(line, format!("there is no place `{to}`"), fix);
                    continue;
                }
                _ => continue,
            };
            if let Some(all) = all.as_ref().filter(|all| !all.contains(asked)) {
                tell(line, format!("there is no {what} `{asked}`"), closest(asked, all.iter().map(String::as_str)));
            }
        }
        for (line, expr) in talk.exprs() {
            let mut names = Vec::new();
            expr.names(&mut names);
            for asked in names {
                if known.contains(asked) || ["me", "you"].contains(&asked) {
                    continue;
                }
                let (head, rest) = asked.split_once('.').unwrap_or((asked, ""));
                let one = rest.split('.').next().unwrap_or("");
                match head {
                    "seen" => {
                        let parts: Vec<&str> = rest.split('/').collect();
                        let there =
                            |talk: &str, place: &str| files.get(talk).is_some_and(|talk| talk.place(place).is_some());
                        let is = there(name, parts[0]) || parts.len() > 1 && there(parts[0], parts[1]);
                        if !is {
                            let fix = closest(rest, talk.places.iter().map(|place| place.name.as_str()));
                            tell(line, format!("there is no place `{rest}`"), fix);
                        }
                    }
                    "bag" | "quest" => {
                        let (what, all) = if head == "bag" { ("thing", &items) } else { ("task", &quests) };
                        if let Some(all) = all.as_ref().filter(|all| !all.iter().any(|own| own == one)) {
                            tell(
                                line,
                                format!("there is no {what} `{one}`"),
                                closest(one, all.iter().map(String::as_str)),
                            );
                        }
                    }
                    _ if asked.contains('/')
                        || known.iter().any(|own| own.split('.').next() == Some(head)) && !rest.is_empty() => {}
                    _ => {
                        let near = closest(asked, known.iter().map(String::as_str).chain(["bag", "quest", "seen"]));
                        let fix = format!(
                            "{near}. If the game tells it, write `[set {asked} = 0]` before the first place. A text has quotes"
                        );
                        tell(line, format!("warning: nobody ever sets `{asked}`"), fix);
                    }
                }
            }
        }
    }
    faults.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    faults
}

/// Where one can go from a place, with the line.
fn ways(place: &Place) -> Vec<(u32, String)> {
    let jumps = place.steps.iter().filter_map(|stop| match &stop.what {
        What::Jump(to) => Some((stop.line, to.clone())),
        What::Do(Act::Shout(to)) => Some((stop.line, to.clone())),
        _ => None,
    });
    jumps.collect()
}

/// Whether whoever comes here goes on for ever without a word. What depends on a value is let through.
fn goes_round(files: &BTreeMap<String, Talk>, talk: &str, place: &Place) -> bool {
    let (mut now, mut step) = ((talk.to_owned(), place.name.clone()), 0);
    let mut been = BTreeSet::new();
    while been.insert((now.clone(), step)) {
        let Some(own) = files.get(&now.0).and_then(|talk| talk.place(&now.1)) else { return false };
        match own.steps.get(step).map(|stop| &stop.what) {
            Some(What::Do(Act::Wait(_))) => return false,
            Some(What::Do(_)) => step += 1,
            Some(What::Go(to)) => step = *to,
            Some(What::Jump(to)) => match resolve(files, &now.0, to) {
                Some(next) => (now, step) = (next, 0),
                None => return false,
            },
            _ => return false,
        }
    }
    true
}

/// How many letters a text can have, without its values.
fn longest(bits: &[Bit]) -> usize {
    let of = |bit: &Bit| match bit {
        Bit::Text(text) => letters(text) as usize,
        Bit::Value(_) => 4,
        Bit::Cue(_) => 0,
        Bit::Either(_, yes, no) => longest(yes).max(longest(no)),
    };
    bits.iter().map(of).sum()
}
