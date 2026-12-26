//! The same ticks once with an input and once without it.
use super::notes::{BY_PATH, POINTER};
use super::{Heeded, Input, Notes, Taken, Trace, Verdict};
use crate::brief::{is_known, marks};
use crate::controls::acts::Act;
use crate::controls::{Controls, Source};
use crate::critic::eye::player;
use crate::game::Game;
use crate::motion::record::walk;
use crate::recording::Standing;
use crate::session::Session;
use crate::tape::{Hands, Stretch};
use agentengine_core::Result;
use agentengine_reflect::{Change, Kind, Reflect, Value, diff, variant};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// So many inputs are looked at, the last ones. Each needs a copy of the game, and its ticks once more.
pub(super) const INPUTS: usize = 24;
/// A wheel turns in steps. After so many ticks of rest it begins anew.
const PAUSE: usize = 10;
/// So many ticks it goes on at most to see whether all went as it had gone.
const SURE: usize = 600;
/// So many ticks after an input at least, also after the end of what was played, and so many at most.
const LEAST: usize = 60;
const MOST: usize = 120;
/// In every one of the first ticks somebody looks whether something is different, and then less and less often.
const FIRST: usize = 8;
/// So many ticks later the same input is tried once more if nothing came of it.
const AGAIN: [usize; 5] = [6, 12, 24, 48, 96];
/// So many ticks are given to that.
const TRIED: usize = 3;
/// What a game writes down for itself, such as that a jump came a little too early, is gone after so many ticks.
const NOTE: u64 = 30;
const EVENTS: usize = 40;
/// The rank of what says least.
const LOOSE: u8 = 8;

/// An input as the hands have it.
struct Found {
    act: Option<Act>,
    /// Commands that came past the keys, or from the interface: those that wait before each tick.
    sent: BTreeMap<usize, Range<usize>>,
    /// Its ticks, counted from the start of the stretch.
    at: usize,
    last: usize,
    /// The ticks in which this key has typed something. A window tells it again and again while the key is down.
    typed: Vec<usize>,
    /// How far a stick was moved at most, and how far it has to be, if it never was.
    dead: Option<[f64; 2]>,
    /// The widget with the focus of a page that was open.
    page: Option<String>,
    input: Input,
}

impl Input {
    fn new(name: String) -> Self {
        Self {
            name,
            tick: 0,
            taken: None,
            bound: Vec::new(),
            asked: Vec::new(),
            commands: Vec::new(),
            refused: Vec::new(),
            changed: Vec::new(),
            left: Vec::new(),
            when: 0,
            loose: [0; 2],
            until: 0,
            events: Vec::new(),
            hints: Vec::new(),
            verdict: Verdict::NotLookedAt,
        }
    }
}

/// All that the hands do in some ticks. `before` are the hands before the first of all ticks.
fn collect<G: Game>(hands: &[&Hands<G>], wanted: Range<usize>, before: &Controls) -> Vec<Found> {
    let mut all: Vec<Found> = Vec::new();
    // The keys that type, and what goes down after the wanted ticks.
    let (mut typing, mut others) = (Vec::new(), BTreeSet::new());
    let nothing = Notes::default();
    for i in wanted.start..hands.len() {
        // Then only the end of something is still of interest: a button sends its command when the mouse comes up.
        let late = i >= wanted.end;
        let (controls, waiting) = hands[i];
        let old = if i == 0 { before } else { &hands[i - 1].0 };
        let found = |name: String, act: Option<Act>| Found {
            act,
            sent: BTreeMap::new(),
            at: i,
            last: i,
            typed: Vec::new(),
            dead: None,
            page: None,
            input: Input::new(name),
        };
        let mut own = BTreeSet::new();
        let notes = controls.aside.as_ref().map_or(&nothing, |aside| &aside.notes);
        for Taken { input, down, by, why, sent, .. } in &notes.taken {
            own.extend(sent.clone());
            if late && *down {
                others.insert(input);
            }
            let known = all.iter().rposition(|one| one.input.taken.is_some() && one.input.name == *input);
            let at = match known.filter(|_| !down && !others.contains(input)) {
                Some(known) => known,
                // A key that comes up, and nothing comes of that.
                None if late || !*down && sent.is_empty() => continue,
                None => {
                    let mut one = found(input.clone(), None);
                    one.input.taken = Some((by.clone(), (*why).to_owned()));
                    all.push(one);
                    all.len() - 1
                }
            };
            if !sent.is_empty() {
                all[at].last = i;
                all[at].sent.insert(i, sent.clone());
            }
        }
        if late {
            continue;
        }
        for act in controls.acts(old) {
            // The end of something that was seen when it began.
            let ends = |one: &Found| match (&act, &one.act) {
                (Act::Up(own), Some(Act::Key(key) | Act::Again(key))) => own == key,
                (Act::NameUp(own), Some(Act::Name(name))) => own == name,
                _ => false,
            };
            let goes_on = act == Act::Mouse && all.iter().any(|one| one.act == Some(Act::Mouse));
            if goes_on || all.iter().any(ends) {
                continue;
            }
            if act == Act::Wheel
                && let Some(one) = all.iter_mut().rev().find(|one| one.act == Some(Act::Wheel) && one.last + PAUSE >= i)
            {
                one.last = i;
                continue;
            }
            if act == Act::Text {
                let is_key = |one: &Found| matches!(one.act, Some(Act::Key(Source::Key(_))));
                let new: Vec<usize> = (0..all.len()).filter(|k| all[*k].at == i && is_key(&all[*k])).collect();
                if !new.is_empty() {
                    typing = new;
                }
                typing.retain(|k: &usize| all[*k].last >= i);
                typing.iter().for_each(|k| all[*k].typed.push(i));
                // Nor is it news of a key that was down before all this.
                let is_old = |key: Act| !all.iter().any(|one| one.act.as_ref() == Some(&key));
                if !typing.is_empty() || controls.letters().any(is_old) {
                    continue;
                }
            }
            let mut one = found(controls.name_of(&act), Some(act.clone()));
            one.input.bound = controls.bound(&act);
            one.last += hands[i + 1..].iter().take_while(|(later, _)| later.goes_on(&act, controls)).count();
            // A stick needs some ticks for its way.
            let farther =
                |most: [f64; 2], one: Option<[f64; 2]>| one.map(|one| if one[0] > most[0] { one } else { most });
            one.dead = hands[i..=one.last].iter().map(|(later, _)| later.too_little(&act)).try_fold([0.; 2], farther);
            let shadow = notes.keys.iter().find(|(name, _)| act == Act::Name(name.clone()));
            one.input.hints.extend(shadow.map(|(_, taken)| {
                format!(
                    "by its name it goes past the interface: `{}` of a player is taken by `{}`, {}",
                    taken.input, taken.by, taken.why
                )
            }));
            let is_click = matches!(act, Act::Key(Source::Mouse(_)));
            let beside = notes.beside.as_ref().filter(|(_, far)| is_click && *far <= 100.);
            one.input
                .hints
                .extend(beside.map(|(path, far)| {
                    format!("the click was beside the interface: `{path}` is {far:.0} pixels away")
                }));
            one.page = notes.page.clone().filter(|_| has_key(&act));
            all.push(one);
        }
        for (k, command) in waiting.iter().enumerate().filter(|(k, _)| !own.contains(k)) {
            let name = format!("send {}", variant(command).unwrap_or_else(|| line(&command.to_value())));
            // Many scripts send one in every tick.
            let known = all.iter_mut().rev().find(|one| one.input.name == name && one.last + 1 == i);
            match known {
                Some(one) => {
                    one.last = i;
                    one.sent.insert(i, k..k + 1);
                }
                None => {
                    let mut one = found(name, None);
                    one.sent.insert(i, k..k + 1);
                    all.push(one);
                }
            }
        }
    }
    all
}

impl Found {
    /// The hands of a tick without this.
    fn without<G: Game>(&self, i: usize, (controls, waiting): &Hands<G>, before: &Controls) -> Hands<G> {
        let mut controls = controls.clone();
        match &self.act {
            Some(act) if i <= self.last => controls.undo(act, before),
            Some(act) if i == self.last + 1 => controls.undo_end(act),
            _ => {}
        }
        if self.typed.contains(&i) {
            controls.undo(&Act::Text, before);
        }
        let own = self.sent.get(&i).cloned().unwrap_or_default();
        let rest = waiting.iter().enumerate().filter(|(k, _)| !own.contains(k));
        (controls, rest.map(|(_, command)| command.clone()).collect())
    }
}

/// As short as `send` takes it: `{way: [1, 0, 0], jump: true}`.
fn loose(value: &Value) -> String {
    let list = |all: Vec<String>| all.join(", ");
    match value {
        Value::Object(all) => {
            format!("{{{}}}", list(all.iter().map(|(key, value)| format!("{key}: {}", loose(value))).collect()))
        }
        Value::Array(all) => format!("[{}]", list(all.iter().map(loose).collect())),
        Value::Number(number) if number.is_f64() => {
            format!("{}", (number.as_f64().unwrap_or_default() * 1000.).round() / 1000. + 0.)
        }
        Value::String(text) if !text.is_empty() => text.clone(),
        _ => value.to_string(),
    }
}
/// A value in a line: `0, 6.2, 0`.
pub(super) fn line(value: &Value) -> String {
    let mut text = loose(value);
    if value.as_array().is_some_and(|all| !all.is_empty() && all.iter().all(Value::is_number)) {
        text = text[1..text.len() - 1].to_owned();
    }
    if value.is_null() {
        text = "nothing".into();
    }
    if text.len() <= 72 { text } else { format!("{}..", &text[..text.floor_char_boundary(70)]) }
}
/// What somebody would leave out: `false`, 0, an arrow of no length, an empty list.
fn is_nothing(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::Number(number) => number.as_f64() == Some(0.),
        Value::String(text) => text.is_empty(),
        Value::Array(all) => all.iter().all(is_nothing),
        Value::Object(all) => all.values().all(is_nothing),
        Value::Bool(true) => false,
    }
}
/// The name of a command and what it holds.
fn parts(command: &Value) -> Option<(&String, &Value)> {
    command.as_object().filter(|all| all.len() == 1).and_then(|all| all.iter().next())
}
/// `jump`, or `walk 1`. Of one that comes also without the input only what differs: `move jump false -> true`.
fn command(command: &Value, without: &[Value]) -> String {
    let Some((name, value)) = parts(command) else { return line(command) };
    let others = without.iter().filter_map(parts).find(|(other, _)| *other == name);
    match others.map(|(_, other)| diff(other, value)).filter(|changes| !changes.is_empty()) {
        Some(changes) if value.is_object() => {
            let one = |change: &Change| format!("{} {} -> {}", change.path, line(&change.before), line(&change.after));
            format!("{name} {}", changes.iter().take(3).map(one).collect::<Vec<_>>().join(", "))
        }
        _ => match value.as_object().filter(|_| !is_nothing(value)) {
            Some(all) => {
                let some = all.iter().filter(|(_, value)| !is_nothing(value));
                format!("{name} {}", line(&some.map(|(key, value)| (key.clone(), value.clone())).collect()))
            }
            None => format!("{name} {}", line(value)),
        },
    }
}

/// What is there and not in the other list, as often as it is there more.
fn more<T: PartialEq + Clone>(with: &[T], without: &[T]) -> Vec<T> {
    let mut rest: Vec<&T> = without.iter().collect();
    let is_new = |one: &&T| match rest.iter().position(|other| other == one) {
        Some(at) => {
            rest.swap_remove(at);
            false
        }
        None => true,
    };
    with.iter().filter(is_new).cloned().collect()
}

/// What touches what since the last tick, by whatever part of the state has a list of this name.
fn touches<G: Game>(game: &G) -> Vec<String> {
    let mut all = Vec::new();
    game.each_part(&mut |part| {
        if part.item.part_kind() != Kind::Object {
            return;
        }
        part.item.with_part("events", &mut |events| {
            for event in events.to_value().as_array().into_iter().flatten() {
                let Some((what, who)) = event.as_object().and_then(|all| all.iter().next()) else { continue };
                all.extend(match (what.to_lowercase().as_str(), who["a"].as_str(), who["b"].as_str()) {
                    ("enter", Some(a), Some(b)) => Some(format!("{a} touches {b}")),
                    ("leave", Some(a), Some(b)) => Some(format!("{a} leaves {b}")),
                    ("broke", ..) => who["joint"].as_str().map(|joint| format!("the joint {joint} breaks")),
                    _ => None,
                });
            }
        });
    });
    all
}

/// Which parts of the state say most, and which say nothing.
struct Eyes {
    /// The path of the entities.
    world: Option<Vec<String>>,
    /// No rule of the game reads these.
    memory: Vec<Vec<String>>,
    player: Option<String>,
}

fn keys(path: &str) -> Vec<String> {
    path.split('/').filter(|key| !key.is_empty()).map(str::to_owned).collect()
}

impl Eyes {
    fn new<G: Game>(session: &Session<G>) -> Self {
        let marks = marks(&session.state.game, &session.base().types);
        let memory = marks["memory"].as_array().into_iter().flatten();
        let player = session.world().and_then(|world| player(world).map(|player| world.label(player)));
        Self {
            world: marks["world"].as_str().map(keys),
            memory: memory.filter_map(Value::as_str).map(keys).collect(),
            player,
        }
    }
    /// What is different in `with`, the most telling first.
    /// Also how many at the end are about loose things, pictures of a walk and the camera.
    fn differences<G: Game>(&self, without: &Session<G>, with: &Session<G>) -> (Vec<Change>, usize) {
        let values = [without, with].map(|session| session.state.game.to_value());
        let kept = [without, with].map(|session| session.state.kept.to_json());
        let kept = diff(&kept[0], &kept[1]).into_iter();
        let mut all: Vec<_> = diff(&values[0], &values[1])
            .into_iter()
            .chain(kept.map(|change| Change { path: format!("kept/{}", change.path), ..change }))
            .filter(|change| !is_tiny(&change.before, &change.after))
            .filter_map(|change| Some((self.rank(&keys(&change.path), with)?, change)))
            .collect();
        // Another page or another state says more than a number, and where somebody is and how fast more than the rest.
        let order = |change: &Change| match (&change.before, &change.after) {
            (Value::Null, _) | (_, Value::Null) => 3,
            (Value::String(_) | Value::Bool(_), _) => 0,
            _ if ["position", "velocity"].iter().any(|key| change.path.ends_with(key)) => 1,
            _ => 2,
        };
        all.sort_by_cached_key(|(rank, change)| {
            (*rank, order(change), change.path.matches('/').count(), change.path.clone())
        });
        let loose = all.iter().filter(|(rank, _)| *rank >= LOOSE).count();
        (all.into_iter().map(|(_, change)| change).collect(), loose)
    }
    /// The path of the component that holds this, if it is one of the game itself. Else the same path.
    fn place<G: Game>(&self, path: &str, session: &Session<G>) -> String {
        let all = keys(path);
        let inner = self.world.as_ref().filter(|world| all.starts_with(world)).map(|world| &all[world.len()..]);
        match inner {
            Some([_, name, _, ..]) if !is_known(&session.base().types, name) => {
                all[..all.len() - inner.map_or(0, <[_]>::len) + 2].join("/")
            }
            _ => path.to_owned(),
        }
    }
    fn rank<G: Game>(&self, path: &[String], session: &Session<G>) -> Option<u8> {
        let is_like = |known: &Vec<String>| {
            known.len() <= path.len() && known.iter().zip(path).all(|(known, key)| known == "*" || known == key)
        };
        if self.memory.iter().any(is_like) {
            return None;
        }
        let inner = self.world.as_ref().filter(|world| path.starts_with(world)).map(|world| &path[world.len()..]);
        Some(match inner {
            // Whoever draws lots gets others from here on, and that is no news.
            _ if path.iter().any(|key| key == "random") => 9,
            None => 0,
            // Dust and sparks, and whoever looks at it.
            Some([entity, ..]) if entity.starts_with('#') || is_camera(entity, session) => LOOSE,
            // An entity that is new or gone.
            Some([] | [_]) => 1,
            Some([entity, name, ..]) => {
                let other = u8::from(self.player.as_ref() != Some(entity));
                let types = &session.base().types;
                match name.as_str() {
                    // Which picture of a walk it is differs long after a jump is over.
                    "animator" => LOOSE,
                    "sprite" if path.last().is_some_and(|key| key == "frame") => LOOSE,
                    own if !is_known(types, own) => 2 + other,
                    "transform" | "transform2" | "character" | "character2" | "body" | "body2" => 4 + other,
                    _ => 6 + other,
                }
            }
        })
    }
}

fn is_camera<G: Game>(entity: &str, session: &Session<G>) -> bool {
    let Some(world) = session.world() else { return false };
    let own = |name: &str| world.find(entity).is_some_and(|one| world.component(one, name).is_some());
    ["camera", "camera2"].iter().any(|name| world.types().contains(name) && own(name))
}

/// Two worlds that come to rest in another way are never quite equal.
fn is_tiny(before: &Value, after: &Value) -> bool {
    let near = |a: &Value, b: &Value| match (a.as_f64(), b.as_f64()) {
        _ if a.is_u64() && b.is_u64() || a.is_i64() && b.is_i64() => a == b,
        (Some(a), Some(b)) => (a - b).abs() <= 1e-3 * a.abs().max(1.),
        _ => a == b,
    };
    match (before, after) {
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(a, b)),
        _ => near(before, after),
    }
}

/// What about the state itself lets somebody understand why nothing happens. It is asked before the tick.
fn hints<G: Game>(session: &Session<G>) -> Vec<String> {
    let game = &session.state.game;
    let mut all = Vec::new();
    match Standing::of(game) {
        Some(Standing::Won) => all.push("the game is won already".to_owned()),
        Some(Standing::Lost) => all.push("the game is lost already".to_owned()),
        _ => {}
    }
    const FLAGS: [&str; 10] = ["paus", "over", "menu", "title", "dead", "won", "lost", "done", "stopped", "finished"];
    game.each_part(&mut |part| {
        let is_flag = part.item.part_kind() == Kind::Leaf && FLAGS.iter().any(|flag| part.key.contains(flag));
        if is_flag && part.item.to_value() == Value::Bool(true) {
            all.push(format!("`{}` is true", part.key));
        }
    });
    let Some(world) = session.world() else { return all };
    let still = crate::freeze::left(world);
    match still {
        0 => {}
        // Whoever stops for a page says it in every tick.
        1 => all.push("the world stands still, by `step.freeze`".into()),
        _ => all.push(format!("the world stands still for {still} more ticks, by `step.freeze`")),
    }
    if let Some(player) = player(world)
        && walk(world, player).is_some_and(|walk| !walk.on_ground && !walk.flies)
    {
        all.push(format!("`{}` was in the air", world.label(player)));
    }
    all
}

struct Twin<G: Game> {
    found: Found,
    without: Session<G>,
    /// The hands before the input, and those of its first tick, with it and without it.
    before: Controls,
    first: [Hands<G>; 2],
    /// No tick from here on.
    until: usize,
    /// How it was in the last tick.
    differs: bool,
    /// All that was ever different, and in how many ticks something was.
    ever: BTreeSet<String>,
    /// The same, with a component of the game itself as one: it writes down a press in several fields.
    places: BTreeSet<String>,
    ticks: u64,
    since: Option<u64>,
    /// The first in which the game has said no.
    refused: Option<u64>,
    /// The game has asked for it after it was over.
    later: Option<u64>,
    /// So many ticks later the same would have worked.
    works_later: Option<usize>,
    hints: Vec<String>,
    unknown: BTreeSet<String>,
    heard: BTreeSet<String>,
    waits: bool,
    stopped: Option<String>,
}

/// One tick of the game with all inputs.
struct Beat<'a, G: Game> {
    /// From the start of the stretch.
    i: usize,
    tick: u64,
    with: &'a Session<G>,
    heeded: &'a Heeded,
    hash: u64,
    touches: &'a [String],
    hands: Option<&'a Hands<G>>,
    eyes: &'a Eyes,
}

impl<G: Game> Twin<G> {
    fn new(found: Found, session: &Session<G>, hands: &Hands<G>, before: &Controls, end: usize) -> Result<Self> {
        let mut without = session.copy()?;
        without.heed();
        let first = [hands.clone(), found.without::<G>(found.at, hands, before)];
        // A button sends its command when the mouse comes up.
        let begins = found.sent.keys().next().map_or(found.at, |first| *first);
        Ok(Self {
            until: end.clamp(begins + LEAST, begins + MOST),
            found,
            without,
            before: before.clone(),
            first,
            differs: false,
            ever: BTreeSet::new(),
            places: BTreeSet::new(),
            ticks: 0,
            since: None,
            refused: None,
            later: None,
            works_later: None,
            hints: hints(session),
            unknown: BTreeSet::new(),
            heard: BTreeSet::new(),
            waits: false,
            stopped: None,
        })
    }
    fn go(&mut self, i: usize, hands: Option<&Hands<G>>) {
        if let Some(hands) = hands {
            let (controls, waiting) = self.found.without::<G>(i, hands, &self.before);
            self.without.take_over(controls, waiting);
        }
        self.without.step();
    }
    /// The game stops in this tick. If it goes on without the input, then that was the reason.
    fn stops(&mut self, i: usize, hands: Option<&Hands<G>>, why: &str) {
        self.go(i, hands);
        self.stopped = self.without.broken.is_none().then(|| why.to_owned());
    }

    /// Whether what is different is no more than a note that the game has made for itself.
    fn is_little(&self) -> bool {
        let input = &self.found.input;
        self.places.len() <= 1 && self.ticks <= NOTE && input.events.is_empty() && input.left.is_empty()
    }

    fn step(&mut self, beat: &Beat<G>) -> Result<()> {
        let Beat { i, with, heeded, .. } = beat;
        let (tick, age) = (beat.tick, i - self.found.at);
        self.go(*i, beat.hands);
        let Some(own) = &self.without.heeded else { return Ok(()) };
        let input = &mut self.found.input;
        if let Some(act) = &self.found.act {
            let controls = &self.first[0].0;
            let asked = controls.asked(act, &heeded.heard);
            if *i <= self.found.last {
                if heeded.heard.text && self.found.typed.contains(i) && !input.asked.iter().any(|name| name == "text") {
                    input.asked.push("text".into());
                }
                input.asked.extend(asked.into_iter().filter(|name| !input.asked.contains(name)).collect::<Vec<_>>());
                self.unknown.extend(heeded.unknown.iter().cloned());
                self.heard.extend(heeded.heard.actions.iter().chain(&heeded.heard.axes).cloned());
            } else if !asked.is_empty() {
                self.later.get_or_insert(tick);
            }
        }
        self.waits |= age == 0 && heeded.waits;
        // One that comes later comes of what the state is then.
        for one in more(&heeded.commands, &own.commands).into_iter().filter(|_| *i <= self.found.last + 1) {
            let command = command(&one, &own.commands);
            if input.commands.len() < EVENTS && !input.commands.iter().any(|(_, known)| *known == command) {
                input.commands.push((tick, command));
            }
        }
        let refused = |all: &Heeded| all.refused.iter().map(|(what, why)| format!("{what}\n{why}")).collect::<Vec<_>>();
        // What is refused later is about another input.
        for one in more(&refused(heeded), &refused(own)).into_iter().filter(|_| *i <= self.found.last) {
            self.refused.get_or_insert(age as u64 + 1);
            let (what, why) = one.split_once('\n').unwrap_or_default();
            if !input.refused.iter().any(|(known, _)| known == what) {
                input.refused.push((what.to_owned(), why.to_owned()));
            }
        }
        let mut events = more(&heeded.asks, &own.asks);
        if !events.is_empty() {
            self.since.get_or_insert(age as u64 + 1);
        }
        events.extend(more(&heeded.events, &own.events));
        let is_new = |music: &&String| !input.events.iter().any(|(_, known)| known == *music);
        events.extend(heeded.music.iter().filter(|_| heeded.music != own.music).filter(is_new).cloned());
        events.extend(more(beat.touches, &touches(&self.without.state.game)));
        let room = EVENTS.saturating_sub(input.events.len());
        input.events.extend(events.into_iter().take(room).map(|event| (tick, event)));

        if heeded.loads {
            // From here on it is another game. The saved ones are not here, so this one cannot go there.
            (self.until, self.found.input.until) = (i + 1, tick);
            return Ok(());
        }
        let differs = self.without.hash() != beat.hash || self.without.state.kept != with.state.kept;
        let ends = i + 1 >= self.until;
        let news = differs && !self.differs;
        self.differs = differs;
        if differs && (ends || news || age < FIRST || (age + 1).is_power_of_two()) {
            let (changes, loose) = beat.eyes.differences(&self.without, with);
            self.ever.extend(changes.iter().map(|change| change.path.clone()));
            self.places.extend(changes.iter().map(|change| beat.eyes.place(&change.path, with)));
            if self.found.input.changed.is_empty() && !changes.is_empty() {
                self.since.get_or_insert(age as u64 + 1);
                (self.found.input.when, self.found.input.loose[0]) = (tick, loose);
                self.found.input.changed.clone_from(&changes);
            }
            if ends {
                (self.found.input.left, self.found.input.loose[1]) = (changes, loose);
            }
        }
        self.ticks += u64::from(differs && self.since.is_some());
        self.found.input.until = tick;
        self.try_again(age, beat.eyes)
    }

    /// Nothing came of a command so far. Perhaps it was only the wrong moment.
    fn try_again(&mut self, age: usize, eyes: &Eyes) -> Result<()> {
        let input = &self.found.input;
        let lost = !input.commands.is_empty() && input.refused.is_empty() && self.is_little();
        if !lost || self.works_later.is_some() || !AGAIN.contains(&(age + 1)) {
            return Ok(());
        }
        let [mut with, mut without] = [self.without.copy()?, self.without.copy()?];
        let [first, plain] = self.first.clone();
        with.take_over(first.0, first.1);
        without.take_over(plain.0, plain.1);
        for _ in 0..TRIED {
            with.step();
            without.step();
            let same = with.hash() == without.hash() && with.state.kept == without.state.kept;
            let changes = if same { Vec::new() } else { eyes.differences(&without, &with).0 };
            if changes.iter().any(|change| !self.ever.contains(&change.path)) {
                self.works_later = Some(age + 1);
                break;
            }
        }
        Ok(())
    }

    /// Where the way of the input ends.
    fn end(mut self, first: u64) -> Input {
        self.found.input.tick = first + self.found.at as u64;
        let (controls, act) = (&self.first[0].0, self.found.act.as_ref());
        let little = self.is_little();
        let mut input = self.found.input;
        let is_sent = !input.commands.is_empty() || !self.found.sent.is_empty();
        let refused = input.refused.first().map(|(what, why)| {
            // The input says already what it was about.
            let is_known = input.bound.contains(what) || input.name.ends_with(what.as_str());
            if is_known { why.clone() } else { format!("{what}: {why}") }
        });
        // What is different from the tick on in which the game says no is only what it does about that, such as a text.
        // Before, or after that, the input has worked, and it was refused only while it was down.
        let says_no = little || self.since.is_none_or(|since| Some(since) == self.refused);
        input.verdict = match (&refused, self.since) {
            _ if self.stopped.is_some() => Verdict::Stopped { why: self.stopped.unwrap_or_default() },
            (Some(why), _) if says_no => Verdict::Refused { why: why.clone() },
            (_, Some(_)) if little => Verdict::OnlyNoted { paths: self.ever.into_iter().collect(), ticks: self.ticks },
            (_, Some(ticks)) => Verdict::Works { ticks },
            _ if is_sent => Verdict::NothingChanged,
            _ if self.found.dead.is_some() => {
                let [moved, dead] = self.found.dead.unwrap_or_default();
                Verdict::DeadZone { moved, dead }
            }
            _ if input.asked.is_empty() && input.bound.is_empty() && act.is_some_and(has_key) => Verdict::Unbound,
            _ if input.asked.is_empty() => Verdict::NeverAsked,
            _ => Verdict::NoCommand,
        };
        if matches!(input.verdict, Verdict::Works { .. }) {
            // Only what a player with a key would find is still worth a word.
            input.hints.retain(|hint| hint.starts_with("by its name"));
            if let (Some(why), Some(ticks)) = (refused, self.refused) {
                let tick = input.tick + ticks - 1;
                input.hints.push(match self.since < self.refused {
                    true => format!("refused from tick {tick} on: {why}"),
                    false => format!("refused before that, in tick {tick}: {why}"),
                });
            }
            return input;
        }
        let list = |names: &mut dyn Iterator<Item = String>, most: usize| {
            let all: Vec<String> = names.collect();
            let more = if all.len() > most { format!(" and {} more", all.len() - most) } else { String::new() };
            all[..all.len().min(most)].join(", ") + &more
        };
        match input.verdict {
            Verdict::Unbound => {
                let keys = controls.all_keys();
                if keys.is_empty() && !self.heard.is_empty() {
                    let heard = list(&mut self.heard.iter().map(|name| format!("`{name}`")), 8);
                    input.hints.push(format!("the game asks for {heard}"));
                } else if !keys.is_empty() {
                    input.hints.push(format!("there are: {}", list(&mut keys.into_iter(), 8)));
                }
            }
            Verdict::NeverAsked => {
                let heard = list(&mut self.heard.difference(&self.unknown).map(|name| format!("`{name}`")), 8);
                input.hints.push(if heard.is_empty() {
                    "it asked for nothing at all".into()
                } else {
                    format!("it asked for {heard}")
                });
                input.hints.extend(self.later.map(|tick| format!("it does ask for it in tick {tick}")));
            }
            _ => {}
        }
        let is_open = matches!(input.verdict, Verdict::Unbound | Verdict::NeverAsked);
        for name in self.unknown.iter().filter(|_| is_open) {
            input.hints.push(format!("it asked for `{name}`, and no action or axis has this name"));
        }
        let says_all = matches!(
            input.verdict,
            Verdict::Unbound | Verdict::DeadZone { .. } | Verdict::Refused { .. } | Verdict::Stopped { .. }
        );
        if !says_all {
            let page = self.found.page.map(|page| format!("a page is open, where `{page}` has the focus"));
            input.hints.extend(page);
            if self.waits {
                input.hints.push("the game says that it waits, with `step.waits`".into());
            }
            input.hints.extend(self.hints);
        }
        if let Some(ticks) = self.works_later.filter(|_| !says_all) {
            input.hints.push(format!("the same {ticks} ticks later works, so it is up to the moment"));
        }
        input
    }
}

fn has_key(act: &Act) -> bool {
    matches!(act, Act::Key(_) | Act::Up(_) | Act::Stick(_) | Act::Axis(_))
}

/// Compute the ticks of a stretch from `from` to `to` once more, and tell what came of all that the hands did. `before` are
/// the hands before the stretch, and `live` is the game if it stands at its end.
pub(super) fn look<G: Game>(
    stretch: &Stretch<G>,
    [from, to]: [u64; 2],
    before: Option<&Controls>,
    live: Option<&Session<G>>,
) -> Result<Trace> {
    let count = stretch.hands.len();
    // What the hands have done since, such as to let a key go. The next tick would see it.
    let next = live.map(|live| (live.controls.clone(), live.waiting().to_vec()));
    let hands: Vec<&Hands<G>> = stretch.hands.iter().copied().chain(&next).collect();
    // The tick of the first hands.
    let first = stretch.start.tick.0 + 1;
    let wanted = from.saturating_sub(first) as usize..((to + 1).saturating_sub(first) as usize).min(count);
    // The shortest way there. Where the state is known again somebody can see whether all goes as it had gone.
    let near = stretch.copies.iter().rev().find(|(at, _)| *at <= wanted.start);
    let (begin, start) = near.map_or((0, stretch.start), |near| *near);
    let known: Vec<(usize, &Session<G>)> =
        stretch.copies.iter().copied().chain(live.map(|live| (count, live))).collect();
    let sure = known.iter().map(|(at, _)| *at).find(|at| (wanted.end..=wanted.end + SURE).contains(at));
    let calm = hands.first().map_or_else(|| start.controls.clone(), |(controls, _)| controls.calm());
    let before = before.unwrap_or(&calm);
    let mut found = collect::<G>(&hands, wanted.clone(), before);
    let mut done: Vec<(usize, Input)> = Vec::new();
    let mut coming: Vec<Vec<(usize, Found)>> = (0..wanted.end).map(|_| Vec::new()).collect();
    let mut open: Vec<(usize, Found)> = Vec::new();
    for (k, mut one) in found.drain(..).enumerate() {
        one.input.tick = first + one.at as u64;
        one.input.verdict = match (&one.input.taken, &one.act) {
            _ if start.played_until().is_some_and(|until| one.input.tick <= until.0) => Verdict::Played,
            (Some((by, why)), _) if one.sent.is_empty() => match why.ends_with("disabled") {
                true => Verdict::Disabled { by: by.clone() },
                false => {
                    if [BY_PATH, POINTER].contains(&why.as_str()) {
                        let none = "`Game::ui` sends no command for it, as it should be for a setting of the player";
                        one.input.hints.push(none.into());
                    }
                    Verdict::Eaten { by: by.clone() }
                }
            },
            (_, Some(Act::Again(_))) => Verdict::DownAlready,
            _ => {
                open.push((k, one));
                continue;
            }
        };
        done.push((k, one.input));
    }
    // Somebody asks about what was pressed last.
    let many = open.len().saturating_sub(INPUTS);
    done.extend(open.drain(..many).map(|(k, one)| (k, one.input)));
    open.into_iter().for_each(|(k, one)| coming[one.at].push((k, one)));

    let mut session = start.copy()?;
    session.heed();
    let mut twins: Vec<(usize, Twin<G>)> = Vec::new();
    let (mut times, mut eyes, mut astray) = (Vec::new(), None, false);
    let mut notes = Vec::new();
    for i in begin.. {
        if i >= sure.unwrap_or(wanted.end) && twins.is_empty() {
            break;
        }
        let now = hands.get(i).copied();
        for (k, one) in coming.get_mut(i).into_iter().flat_map(std::mem::take) {
            let Some(now) = now else { continue };
            let before = if i == 0 { before } else { &hands[i - 1].0 };
            twins.push((k, Twin::new(one, &session, now, before, wanted.end)?));
        }
        // After the last of them the hands stay as they are.
        if let Some((controls, waiting)) = now {
            session.take_over(controls.clone(), waiting.clone());
        }
        session.step();
        if wanted.contains(&i) {
            times.push((session.last_time().as_secs_f64() * 1e3, first + i as u64));
        }
        if let Some(fault) = &session.broken {
            twins.iter_mut().for_each(|(_, twin)| twin.stops(i, now, &fault.cause));
            notes.push(format!("the game stopped in tick {}: {}", first + i as u64, fault.cause));
            break;
        }
        let goes_so = |(at, known): &(usize, &Session<G>)| *at != i + 1 || known.hash() == session.hash();
        astray = astray || !known.iter().all(goes_so);
        if twins.is_empty() {
            continue;
        }
        let eyes = eyes.get_or_insert_with(|| Eyes::new(&session));
        let Some(heeded) = &session.heeded else { break };
        let (state, touches) = (session.hash(), touches(&session.state.game));
        let beat = Beat {
            i,
            tick: first + i as u64,
            with: &session,
            heeded,
            hash: state,
            touches: &touches,
            hands: now,
            eyes,
        };
        for (_, twin) in &mut twins {
            twin.step(&beat)?;
        }
        let (over, rest) = twins.into_iter().partition(|(_, twin)| i + 1 >= twin.until);
        twins = rest;
        done.extend(over.into_iter().map(|(k, twin): (usize, Twin<G>)| (k, twin.end(first))));
    }
    if astray {
        notes.push(
            "computed again, these ticks went another way: a table, a model or a sheet has changed since, or the game uses \
             something that is not in its state, such as a static or a clock. So nothing here is sure"
                .into(),
        );
    }
    done.extend(twins.into_iter().map(|(k, twin)| (k, twin.end(first))));
    done.sort_by_key(|(k, _)| *k);
    times.sort_by(|a, b| a.0.total_cmp(&b.0));
    let time = times.last().map(|(slowest, tick)| (times[times.len() / 2].0, *slowest, *tick));
    let last = first + (wanted.end as u64).max(1) - 1;
    let mut trace = Trace {
        ticks: [first + wanted.start as u64, last],
        inputs: done.into_iter().map(|(_, input)| input).collect(),
        notes,
        time,
        idle: None,
    };
    if trace.inputs.is_empty() {
        let held = hands.get(wanted.start).map(|(controls, _)| controls.fingers()).unwrap_or_default();
        trace.idle = Some(match held.is_empty() {
            true => "nothing was pressed or sent in these ticks".into(),
            false => {
                let names: Vec<_> = held.keys().map(|name| format!("`{name}`")).collect();
                format!("nothing began in these ticks: {} was down before them", names.join(", "))
            }
        });
    }
    Ok(trace)
}
