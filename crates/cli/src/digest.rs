//! The difference of two states for somebody who wants to know what happened. What an engine computes for itself and
//! what has hardly moved is not told one by one, but always that it is left out, and where.
use crate::show::{self, Change};
use serde_json::Value;

/// How many digits a number needs here.
const DIGITS: i32 = 5;
/// So many names stand in one line.
const NAMES: usize = 6;

/// What the game says about its state, see the verb `marks`. An older game says nothing.
#[derive(Default)]
pub struct Marks {
    /// The keys above the entities.
    world: Option<Vec<String>>,
    /// Numbers that move all the time. A `*` in a path is any key.
    live: Vec<Vec<String>>,
    /// What no rule of the game reads.
    memory: Vec<Vec<String>>,
}

impl Marks {
    /// Whether a path is a note of the code.
    pub fn is_memory(&self, path: &str) -> bool {
        let path = keys(path);
        self.memory.iter().any(|above| within(&path, above))
    }

    pub fn read(value: &Value) -> Self {
        let paths = |key: &str| {
            let paths = value[key].as_array().into_iter().flatten();
            paths.filter_map(Value::as_str).map(keys).collect()
        };
        Self { world: value["world"].as_str().map(keys), live: paths("live"), memory: paths("memory") }
    }

    /// The name of an entity and the path below it.
    fn entity<'a>(&self, path: &'a [String]) -> Option<(&'a str, &'a [String])> {
        let (name, rest) = path.strip_prefix(self.world.as_deref()?)?.split_first()?;
        Some((name, rest))
    }
}

fn keys(path: &str) -> Vec<String> {
    path.split('/').filter(|key| !key.is_empty()).map(str::to_owned).collect()
}

/// Whether a path is this one or below it.
fn within(path: &[String], above: &[String]) -> bool {
    path.len() >= above.len() && path.iter().zip(above).all(|(key, wanted)| wanted == "*" || key == wanted)
}

/// A number that changes by less is where it was.
fn unseen(path: &[String]) -> f64 {
    match path.last().map(String::as_str) {
        Some("spin" | "degrees") => 0.1,
        Some("rotation") => 0.001,
        _ => 0.01,
    }
}

/// Whether two numbers, or lists of them, are the same for these eyes.
fn near(old: &Value, new: &Value, fits: &dyn Fn(f64, f64) -> bool) -> bool {
    match (old, new) {
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(a, b, fits)),
        _ => old.as_f64().zip(new.as_f64()).is_some_and(|(a, b)| fits(a, b)),
    }
}

/// What has changed, a line for each part, and in the last line what is left out.
pub fn digest(before: &Value, after: &Value, marks: &Marks) -> Vec<String> {
    let mut changes = Vec::new();
    show::changed("", before, after, &mut changes);
    let (mut out, mut came) = (Vec::new(), Vec::new());
    let (mut still, mut memory): (Vec<String>, Vec<String>) = Default::default();
    // The same change of several entities is one line, at the place of the first.
    let mut same: Vec<(Vec<String>, String, String)> = Vec::new();
    // So is a part that several got or lost.
    let mut parts: Vec<Parts> = Vec::new();
    for Change { path, old, new } in changes {
        let keys = keys(&path);
        let entity = marks.entity(&keys);
        if let Some(above) = marks.memory.iter().find(|above| within(&keys, above)) {
            let shown = &keys[..above.len()];
            // Of whom does not matter.
            let shown = marks.entity(shown).map_or_else(|| shown.join("/"), |(_, rest)| rest.join("/"));
            add(&mut memory, shown);
            continue;
        }
        let (Some(old), Some(new)) = (old, new) else {
            let sign = if new.is_some() { '+' } else { '-' };
            let value = old.or(new).unwrap_or(&Value::Null);
            match entity {
                Some((name, [])) => came.push((sign, name.to_owned(), looks(value), place(value))),
                Some((name, rest)) => {
                    let (rest, one) = (rest.join("/"), (name.to_owned(), value));
                    match parts.iter_mut().find(|known| known.sign == sign && known.rest == rest) {
                        Some(known) => known.of.push(one),
                        None => {
                            out.push((Some(Line::Parts(parts.len())), String::new()));
                            parts.push(Parts { sign, rest, of: vec![one] });
                        }
                    }
                }
                None => out.push((None, format!("{sign} {}", show::clip(&path, value)))),
            }
            continue;
        };
        if entity.is_some_and(|(_, rest)| rest == ["id"]) {
            let ids = show::arrow(old, new, DIGITS);
            let name = path.trim_end_matches("/id");
            out.push((None, format!("{name} is another entity now: {ids}")));
            continue;
        }
        let rounding = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs());
        let is_live = marks.live.iter().any(|above| within(&keys, above));
        if near(old, new, &rounding) || (is_live && near(old, new, &|a, b| (a - b).abs() < unseen(&keys))) {
            add(&mut still, entity.map_or(path, |(name, _)| name.to_owned()));
            continue;
        }
        let change = show::arrow(old, new, DIGITS);
        let Some((name, rest)) = entity else {
            out.push((None, format!("{path}: {change}")));
            continue;
        };
        let rest = rest.join("/");
        match same.iter_mut().find(|(_, own, known)| *own == rest && *known == change) {
            Some((names, ..)) => names.push(name.to_owned()),
            None => {
                out.push((Some(Line::Same(same.len())), String::new()));
                same.push((vec![name.to_owned()], rest, change));
            }
        }
    }
    let world = marks.world.as_ref().map(|keys| keys.join("/")).unwrap_or_default();
    let mut lines = grouped(&world, came);
    for (at, line) in out {
        match at {
            Some(Line::Same(at)) => {
                let (names, rest, change) = &same[at];
                lines.push(format!("{}/{rest}: {change}", show::join(&world, &together(names))));
            }
            Some(Line::Parts(at)) => parts[at].tell(&world, &mut lines),
            None => lines.push(line),
        }
    }
    let nothing = lines.is_empty();
    let mut left = Vec::new();
    if !still.is_empty() {
        left.push(format!("changes too small to matter in {}", list(&still)));
    }
    if !memory.is_empty() {
        left.push(format!("what the engine notes for itself in {}", list(&memory)));
    }
    if left.is_empty() {
        lines.extend(nothing.then(|| "nothing has changed".into()));
    } else {
        let first = if nothing { "nothing else has changed; " } else { "" };
        lines.push(format!("{first}left out: {}. `--all` shows them", left.join(", and ")));
    }
    lines
}

/// Where a line comes from that several changes share.
enum Line {
    Same(usize),
    Parts(usize),
}

/// A part, such as a component, that entities got or lost.
struct Parts<'a> {
    sign: char,
    rest: String,
    of: Vec<(String, &'a Value)>,
}

impl Parts<'_> {
    fn tell(&self, world: &str, lines: &mut Vec<String>) {
        let Self { sign, rest, of } = self;
        let path = |names: &str| format!("{sign} {}/{rest}", show::join(world, names));
        let names: Vec<String> = of.iter().map(|(name, _)| name.clone()).collect();
        if of.iter().all(|(_, value)| *value == of[0].1) {
            lines.push(show::clip(&path(&together(&names)), of[0].1));
        } else if of.len() <= 2 {
            lines.extend(of.iter().map(|(name, value)| show::clip(&path(name), value)));
        } else {
            lines.push(path(&together(&names)));
        }
    }
}

/// `{a, b}` in place of a name in a path.
fn together(names: &[String]) -> String {
    if names.len() == 1 { names[0].clone() } else { format!("{{{}}}", list(names)) }
}

fn add(list: &mut Vec<String>, name: String) {
    if !list.contains(&name) {
        list.push(name);
    }
}

fn list(names: &[String]) -> String {
    let shown = names[..names.len().min(NAMES)].join(", ");
    if names.len() > NAMES { format!("{shown} and {} more", names.len() - NAMES) } else { shown }
}

/// What an entity is made of, without what nearly every one has.
fn looks(entity: &Value) -> String {
    let parts = entity.as_object().into_iter().flatten().filter_map(|(name, value)| match name.as_str() {
        "id" | "parent" | "origin" | "transform" | "transform2" => None,
        "emitter" => Some(format!("emitter of {}", show::brief(&value["effect"]))),
        _ => Some(name.clone()),
    });
    parts.collect::<Vec<_>>().join(", ")
}

fn place(entity: &Value) -> String {
    let at = ["transform", "transform2"].iter().find_map(|name| entity.get(*name)?.get("position"));
    at.map_or_else(String::new, |at| format!(" at {}", show::brief_with(at, 4)))
}

/// Entities that came or went, one line for each kind of which there are many.
fn grouped(world: &str, mut all: Vec<(char, String, String, String)>) -> Vec<String> {
    let stem = |name: &str| name.trim_end_matches(|c: char| c.is_ascii_digit()).to_owned();
    // The name of an entity without one is its number, such as `#12v0`.
    let kind = |name: &str| if name.starts_with('#') { "#".to_owned() } else { stem(name) };
    let mut out = Vec::new();
    while let Some((sign, name, parts, _)) = all.first().cloned() {
        let alike =
            |one: &(char, String, String, String)| one.0 == sign && one.2 == parts && kind(&one.1) == kind(&name);
        let (own, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(alike);
        all = rest;
        let what = if parts.is_empty() { String::new() } else { format!(" ({parts})") };
        if own.len() <= 3 {
            out.extend(own.iter().map(|(_, name, _, at)| format!("{sign} {}{at}{what}", show::join(world, name))));
        } else {
            let names: Vec<String> = own.iter().map(|(_, name, ..)| name.clone()).collect();
            out.push(format!("{sign} {} in {world}: {}{what}", own.len(), list(&names)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn marks() -> Marks {
        Marks::read(&json!({"world": "world", "live": ["world/*/body/velocity", "world/*/body/spin"],
            "memory": ["physics/contacts", "world/*/walker/memory", "world/*/animator/layers/*/playing"]}))
    }

    #[test]
    fn what_happened_is_told_and_the_rest_is_named() {
        let body = |x: f64, spin: f64| json!({"body": {"velocity": [x, x * 1e-6], "spin": spin, "mass": 1}});
        let crate_at = |x: f64| json!({"id": "9v0", "transform": {"position": [x, 1]}, "crate": {}});
        let before = json!({"world": {"a": body(0., 0.), "b": body(1., 0.05), "coin": {"id": "3v0"},
            "fox": {"walker": {"memory": {"ticks": 5}}, "animator": {"layers": {"arm": {"playing": [1]}}}}},
            "physics": {"contacts": [1, 2]}, "score": 1, "clock": 3.0});
        let after = json!({"world": {"a": body(2., 0.), "b": body(1.005, 0.), "crate-1": crate_at(3.),
            "fox": {"walker": {"memory": {"ticks": 9}}, "animator": {"layers": {"arm": {"playing": [2]}}}}},
            "physics": {"contacts": [2, 2, 3]}, "score": 2, "clock": 2.9999999});
        let expected = [
            "- world/coin",
            "+ world/crate-1 at [3, 1] (crate)",
            "world/a/body/velocity: [0, 0] -> [2, 0]",
            "score: 1 -> 2",
            "left out: changes too small to matter in b, clock, and what the engine notes for itself in walker/memory, \
             animator/layers/arm/playing, physics/contacts. `--all` shows them",
        ];
        assert_eq!(digest(&before, &after, &marks()), expected);
        assert_eq!(digest(&before, &before, &marks()), ["nothing has changed"]);
        // A small change of a setting was made by somebody.
        let mut heavier = before.clone();
        heavier["world"]["a"]["body"]["mass"] = json!(1.001);
        assert_eq!(digest(&before, &heavier, &marks()), ["world/a/body/mass: 1 -> 1.001"]);
        // Without `marks` nothing is left out.
        assert_eq!(digest(&json!({"a": 1.0}), &json!({"a": 1.001}), &Marks::default()), ["a: 1 -> 1.001"]);
    }

    #[test]
    fn what_many_do_at_once_is_one_line() {
        let world = |count: usize, turn: i32, id: &str| {
            let coins = (1..=9).map(|i| (format!("coin-{i}"), json!({"id": id, "turn": turn})));
            let shots = (0..count).map(|i| (format!("#{i}v0"), json!({"emitter": {"effect": "dust"}})));
            json!({"world": coins.chain(shots).collect::<serde_json::Map<_, _>>()})
        };
        assert_eq!(
            digest(&world(0, 1, "1v0"), &world(5, 2, "1v0"), &marks()),
            [
                "+ 5 in world: #0v0, #1v0, #2v0, #3v0, #4v0 (emitter of dust)",
                "world/{coin-1, coin-2, coin-3, coin-4, coin-5, coin-6 and 3 more}/turn: 1 -> 2"
            ]
        );
        // What the engine gives to everybody in the first tick.
        let bodies = |has: bool| {
            let body = |i: i32| if has { json!({"size": i, "sleeps": false}) } else { json!({}) };
            json!({"world": {"a": body(1), "b": body(2), "c": body(3)}})
        };
        let (none, all) = (bodies(false), bodies(true));
        assert_eq!(digest(&none, &all, &marks()), ["+ world/{a, b, c}/size", "+ world/{a, b, c}/sleeps = false"]);
        let again = digest(&json!({"world": {"a": {"id": "1v0"}}}), &json!({"world": {"a": {"id": "1v1"}}}), &marks());
        assert_eq!(again, ["world/a is another entity now: 1v0 -> 1v1"]);
    }
}
