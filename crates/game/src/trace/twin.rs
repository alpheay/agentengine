//! The same ticks once with an input and once without it.
use super::notes::{BY_PATH, POINTER};
use super::{Heeded, Input, Notes, Taken, Trace, Verdict};
use crate::brief::{is_known, marks};
use crate::controls::Controls;
use crate::controls::acts::Act;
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

/// So many inputs are looked at. Each needs a copy of the game, and its ticks once more.
const INPUTS: usize = 24;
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
    for i in wanted {
        let (controls, waiting) = hands[i];
        let old = if i == 0 { before } else { &hands[i - 1].0 };
        let found = |name: String, act: Option<Act>| Found {
            act,
            sent: BTreeMap::new(),
            at: i,
            last: i,
            page: None,
            input: Input::new(name),
        };
        let mut own = BTreeSet::new();
        let nothing = Notes::default();
        let notes = controls.aside.as_ref().map_or(&nothing, |aside| &aside.notes);
        for Taken { input, down, by, why, sent, .. } in &notes.taken {
            own.extend(sent.clone());
            let known = all.iter().rposition(|one| one.input.taken.is_some() && one.input.name == *input);
            let at = match known.filter(|_| !down) {
                Some(known) => known,
                // A key that comes up, and nothing comes of that.
                None if !*down && sent.is_empty() => continue,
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
            let mut one = found(controls.name_of(&act), Some(act.clone()));
            one.input.bound = controls.bound(&act);
            one.last += hands[i + 1..].iter().take_while(|(later, _)| later.goes_on(&act, controls)).count();
            let shadow = notes.keys.iter().find(|(name, _)| act == Act::Name(name.clone()));
            one.input.hints.extend(shadow.map(|(_, taken)| {
                format!(
                    "by its name it goes past the interface: `{}` of a player is taken by `{}`, {}",
                    taken.input, taken.by, taken.why
                )
            }));
            let is_click = matches!(act, Act::Key(crate::controls::Source::Mouse(_)));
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
        if let Some(act) = self.act.as_ref().filter(|_| i <= self.last) {
            controls.undo(act, before);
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
        let mut all: Vec<_> = diff(&values[0], &values[1])
            .into_iter()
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
    ticks: u64,
    since: Option<u64>,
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
        Ok(Self {
            until: end.clamp(found.at + LEAST, found.at + MOST),
            found,
            without,
            before: before.clone(),
            first,
            differs: false,
            ever: BTreeSet::new(),
            ticks: 0,
            since: None,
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
        self.ever.len() <= 1 && self.ticks <= NOTE && input.events.is_empty() && input.left.is_empty()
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
        events.extend(more(beat.touches, &touches(&self.without.state.game)));
        let room = EVENTS.saturating_sub(input.events.len());
        input.events.extend(events.into_iter().take(room).map(|event| (tick, event)));

        if heeded.loads {
            // From here on it is another game. The saved ones are not here, so this one cannot go there.
            (self.until, self.found.input.until) = (i + 1, tick);
            return Ok(());
        }
        let differs = self.without.hash() != beat.hash;
        let ends = i + 1 >= self.until;
        let news = differs && !self.differs;
        self.differs = differs;
        if differs && (ends || news || age < FIRST || (age + 1).is_power_of_two()) {
            let (changes, loose) = beat.eyes.differences(&self.without, with);
            self.ever.extend(changes.iter().map(|change| change.path.clone()));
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
            let same = with.hash() == without.hash();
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
        let dead = act.and_then(|act| controls.too_little(act));
        let little = self.is_little();
        let mut input = self.found.input;
        let is_sent = !input.commands.is_empty() || !self.found.sent.is_empty();
        input.verdict = match (&input.refused.first(), self.since) {
            _ if self.stopped.is_some() => Verdict::Stopped { why: self.stopped.unwrap_or_default() },
            (Some((what, why)), _) => {
                // The input says already what it was about.
                let is_known = input.bound.contains(what) || input.name.ends_with(what.as_str());
                Verdict::Refused { why: if is_known { why.clone() } else { format!("{what}: {why}") } }
            }
            (None, Some(_)) if little => {
                Verdict::OnlyNoted { paths: self.ever.into_iter().collect(), ticks: self.ticks }
            }
            (None, Some(ticks)) => Verdict::Works { ticks },
            _ if is_sent => Verdict::NothingChanged,
            _ if dead.is_some() => {
                let [moved, dead] = dead.unwrap_or_default();
                Verdict::DeadZone { moved, dead }
            }
            _ if input.asked.is_empty() && input.bound.is_empty() && act.is_some_and(has_key) => Verdict::Unbound,
            _ if input.asked.is_empty() => Verdict::NeverAsked,
            _ => Verdict::NoCommand,
        };
        if matches!(input.verdict, Verdict::Works { .. }) {
            // Only what a player with a key would find is still worth a word.
            input.hints.retain(|hint| hint.starts_with("by its name"));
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

/// Compute the ticks of a stretch from `from` to `to` once more, and tell what came of all that the hands did.
pub(super) fn look<G: Game>(stretch: &Stretch<G>, [from, to]: [u64; 2], before: Option<&Controls>) -> Result<Trace> {
    let (start, hands) = (stretch.start, &stretch.hands);
    // The tick of the first hands.
    let first = start.tick.0 + 1;
    let wanted = from.saturating_sub(first) as usize..((to + 1).saturating_sub(first) as usize).min(hands.len());
    let calm = hands.first().map_or_else(|| start.controls.clone(), |(controls, _)| controls.calm());
    let before = before.unwrap_or(&calm);
    let mut found = collect::<G>(hands, wanted.clone(), before);
    let mut done: Vec<(usize, Input)> = Vec::new();
    let mut coming: Vec<Vec<(usize, Found)>> = (0..wanted.end).map(|_| Vec::new()).collect();
    let mut looked = 0;
    for (k, mut one) in found.drain(..).enumerate() {
        one.input.tick = first + one.at as u64;
        one.input.verdict = match (&one.input.taken, &one.act) {
            _ if start.is_played() => Verdict::Played,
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
            _ if looked == INPUTS => Verdict::NotLookedAt,
            _ => {
                looked += 1;
                coming[one.at].push((k, one));
                continue;
            }
        };
        done.push((k, one.input));
    }

    let mut session = start.copy()?;
    session.heed();
    let mut twins: Vec<(usize, Twin<G>)> = Vec::new();
    let (mut times, mut hash, mut eyes) = (Vec::new(), None, None);
    let mut notes = Vec::new();
    for i in 0.. {
        if i >= wanted.end && twins.is_empty() {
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
        if i + 1 == hands.len() {
            hash = Some(session.hash());
        }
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
        hash,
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
