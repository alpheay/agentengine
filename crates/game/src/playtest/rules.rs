//! What counts in a game that does not say so itself: from the command line, or guessed from names.
use crate::bot::Said;
use crate::game::Game;
use agentengine_core::Result;
use agentengine_reflect::{Shape, Shapes, TypeKind};
use agentengine_reflect::{Value, find};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// One part of the state, and when it means something.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub path: String,
    keys: Vec<String>,
    is: Option<(Op, Value)>,
    /// Nobody has said so. It was only a name that looked like it.
    pub guessed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Is,
    Not,
    Less,
    Most,
    Least,
    More,
}
const OPS: [(&str, Op); 6] =
    [("==", Op::Is), ("!=", Op::Not), ("<=", Op::Most), (">=", Op::Least), ("<", Op::Less), (">", Op::More)];

fn same(a: &str, b: &str) -> bool {
    let plain =
        |text: &str| text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    plain(a) == plain(b)
}

impl Rule {
    fn new(path: &str, is: Option<(Op, Value)>, guessed: bool) -> Self {
        Self { path: path.into(), keys: path.split('/').map(str::to_owned).collect(), is, guessed }
    }
    /// `page == Won`, `score > 10`, or a path alone.
    pub fn parse<G: Game>(text: &str, game: &G) -> Result<Self> {
        let at = OPS.iter().filter_map(|(sign, op)| Some((text.find(sign)?, *sign, *op))).min_by_key(|(at, ..)| *at);
        let (path, is) = match at {
            Some((at, sign, op)) => {
                let value = text[at + sign.len()..].trim().trim_matches(['"', '\'']);
                let value = agentengine_reflect::serde_json::from_str(value).unwrap_or_else(|_| value.into());
                (text[..at].trim(), Some((op, value)))
            }
            None => (text.trim(), None),
        };
        // It tells the closest name of a path that is not there.
        if let Err(fault) = find(game, path)
            && path.split('/').count() < 2
        {
            return Err(fault);
        }
        Ok(Self::new(path, is, false))
    }

    fn value<G: Game>(&self, game: &G) -> Option<Value> {
        let keys: Vec<&str> = self.keys.iter().map(String::as_str).collect();
        super::sense::get(game, &keys)
    }
    fn number<G: Game>(&self, game: &G) -> Option<f64> {
        match self.value(game)? {
            Value::Bool(on) => Some(f64::from(u8::from(on))),
            value => value.as_f64(),
        }
    }
    fn is<G: Game>(&self, game: &G) -> Option<bool> {
        let value = self.value(game);
        let Some((op, wanted)) = &self.is else {
            return Some(match value? {
                Value::Bool(on) => on,
                Value::Number(n) => n.as_f64().is_some_and(|n| n > 0.),
                Value::Null => false,
                _ => true,
            });
        };
        let value = value.unwrap_or_default();
        if let (Some(a), Some(b)) = (value.as_f64(), wanted.as_f64()) {
            return Some(match op {
                Op::Is => a == b,
                Op::Not => a != b,
                Op::Less => a < b,
                Op::Most => a <= b,
                Op::Least => a >= b,
                Op::More => a > b,
            });
        }
        let equal = match (&value, wanted) {
            (Value::String(a), Value::String(b)) => same(a, b),
            (a, b) => a == b,
        };
        Some(if *op == Op::Not { !equal } else { equal })
    }
    pub fn text(&self) -> String {
        let Some((op, value)) = &self.is else { return format!("`{}`", self.path) };
        let sign = OPS.iter().find(|(_, own)| own == op).map_or("", |(sign, _)| sign);
        let value = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
        format!("`{} {sign} {value}`", self.path)
    }
}

/// What the command line has said.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    pub won: Option<Rule>,
    pub lost: Option<Rule>,
    pub deaths: Option<Rule>,
    pub score: Option<Rule>,
    pub progress: Option<Rule>,
    /// What the game has spoken of itself, one bit for each. It does so late, when the title has no hero yet, and from
    /// then on no guess counts.
    spoken: Arc<AtomicU8>,
}

const WON: [&str; 8] = ["won", "win", "victory", "finished", "completed", "complete", "beaten", "cleared"];
const LOST: [&str; 9] = ["lost", "lose", "dead", "gameover", "over", "defeat", "defeated", "failed", "died"];
const DEATHS: [&str; 4] = ["deaths", "died", "falls", "respawns"];
const SCORE: [&str; 8] = ["score", "points", "coins", "gold", "gems", "kills", "collected", "stars"];
const PROGRESS: [&str; 6] = ["level", "wave", "stage", "chapter", "progress", "checkpoint"];

impl Rules {
    /// Fill what is missing by the names in the state. What is found is told, and never taken for sure.
    pub fn guess<G: Game>(&mut self, said: &Said) {
        let (mut shapes, mut found) = (Shapes::default(), Found::default());
        let shape = G::describe(&mut shapes);
        found.look(&shapes, &shape, "", false);
        let knows = |known: bool, rule: &Option<Rule>| known || rule.is_some();
        // A game that says how it is won and nothing of being lost cannot be lost.
        let speaks = said.won.is_some() || said.lost.is_some() || self.won.is_some() || self.lost.is_some();
        if !speaks {
            let rule =
                |flag: &Flag| Rule::new(&flag.path, flag.variant.then(|| (Op::Is, flag.name.as_str().into())), true);
            let won = found.flag(&WON);
            self.won = won.map(rule);
            // `over/won` is not there while the battle goes on, and false when it was lost.
            let other = won.filter(|won| won.later && !won.variant);
            let other = other.map(|won| Rule::new(&won.path, Some((Op::Is, false.into())), true));
            self.lost = found.flag(&LOST).map(rule).or(other);
        }
        if !knows(said.deaths.is_some(), &self.deaths) {
            self.deaths = found.number(&DEATHS);
        }
        if !knows(said.score.is_some(), &self.score) {
            self.score = found.number(&SCORE);
        }
        if !knows(said.progress.is_some(), &self.progress) {
            self.progress = found.number(&PROGRESS);
        }
    }

    pub fn apply<G: Game>(&self, game: &G, said: &mut Said) {
        let own = [
            said.won.is_some(),
            said.lost.is_some(),
            said.deaths.is_some(),
            said.score.is_some(),
            said.progress.is_some(),
        ];
        let now = own.iter().enumerate().fold(0, |all, (i, own)| all | u8::from(*own) << i);
        let spoken = self.spoken.fetch_or(now, Relaxed) | now;
        let [won, lost, deaths, score, progress] = self.all(spoken);
        said.won = said.won.or_else(|| won?.is(game));
        said.lost = said.lost.or_else(|| lost?.is(game));
        said.deaths = said.deaths.or_else(|| Some(deaths?.number(game)? as u32));
        said.score = said.score.or_else(|| score?.number(game));
        said.progress = said.progress.or_else(|| progress?.number(game));
    }

    /// The rules, without guesses about what the game has spoken of.
    fn all(&self, spoken: u8) -> [Option<&Rule>; 5] {
        let mut all = [&self.won, &self.lost, &self.deaths, &self.score, &self.progress].map(Option::as_ref);
        for (i, rule) in all.iter_mut().enumerate() {
            *rule = rule.filter(|rule| !rule.guessed || spoken >> i & 1 == 0);
        }
        all
    }

    /// What means that somebody has won, if it is a part of the state and not only in the code of the game.
    pub fn is_won(&self) -> Option<&Rule> {
        self.all(self.spoken.load(Relaxed))[0]
    }

    /// For the report: what is only a guess.
    pub fn guesses(&self) -> Vec<String> {
        let all = ["won", "lost", "deaths", "score", "progress"].into_iter().zip(self.all(self.spoken.load(Relaxed)));
        let guessed = all.filter_map(|(name, rule)| Some((name, rule.filter(|rule| rule.guessed)?)));
        guessed.map(|(name, rule)| format!("{name} is {}", rule.text())).collect()
    }
}

/// Everything in the state whose name can mean something.
#[derive(Default)]
struct Found {
    flags: Vec<Flag>,
    numbers: Vec<(String, String)>,
}
struct Flag {
    path: String,
    name: String,
    /// It is a variant of an enum, and not a value that is true or false.
    variant: bool,
    /// What is around it is not always there, such as the result of a battle that still goes on.
    later: bool,
}
impl Found {
    // The better name counts first, then the shorter path.
    fn flag(&self, names: &[&str]) -> Option<&Flag> {
        names.iter().find_map(|name| {
            let fits = self.flags.iter().filter(|own| same(&own.name, name));
            fits.min_by_key(|own| own.path.matches('/').count())
        })
    }
    fn number(&self, names: &[&str]) -> Option<Rule> {
        names.iter().find_map(|name| {
            let fits = self.numbers.iter().filter(|own| same(&own.1, name));
            Some(Rule::new(&fits.min_by_key(|own| own.0.matches('/').count())?.0, None, true))
        })
    }

    /// From the types, because what is won is often not there before it is.
    fn look(&mut self, shapes: &Shapes, shape: &Shape, path: &str, later: bool) {
        // Not into the entities: what is won does not belong to one of them.
        if path.matches('/').count() > 2 {
            return;
        }
        let name = path.rsplit('/').next().unwrap_or_default().to_owned();
        match shape {
            Shape::Bool => self.flags.push(Flag { path: path.into(), name, variant: false, later }),
            Shape::Whole(_) | Shape::Number => self.numbers.push((path.into(), name)),
            Shape::Optional(inner) => self.look(shapes, inner, path, true),
            Shape::Named(of) => match shapes.get(of).map(|shape| &shape.kind) {
                Some(TypeKind::Struct { list: false, fields }) => {
                    for field in fields.iter().filter(|field| !field.transient) {
                        let path = if path.is_empty() { field.name.into() } else { format!("{path}/{}", field.name) };
                        self.look(shapes, &field.shape, &path, later);
                    }
                }
                Some(TypeKind::Enum { variants }) => self.flags.extend(variants.iter().map(|variant| Flag {
                    path: path.into(),
                    name: variant.name.into(),
                    variant: true,
                    later,
                })),
                _ => {}
            },
            _ => {}
        }
    }
}
