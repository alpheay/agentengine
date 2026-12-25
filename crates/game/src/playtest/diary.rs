//! One game told line by line: what has changed from one tick to the next, as far as somebody would tell it. Nothing here
//! knows a game. It takes what [`Game::playtest`] says, what the game writes with `step.log`, and what the state shows:
//! pages, doors, things that come and go, somebody who is hit.
use super::checks::show;
use super::explore::ask;
use super::moves::Move;
use super::player::Who;
use super::report::{clock, number};
use super::rules::Rules;
use super::sense::{Code, Eyes, Facts, Id, Paths, get};
use super::{HashMap, HashSet};
use crate::bot::{Said, position};
use crate::game::Game;
use crate::host::Host;
use agentengine_core::Vec3;
use agentengine_reflect::{Reflect, Value, json};
use agentengine_world::{Entity, World};
use std::collections::BTreeSet;
use std::sync::{Arc, RwLock};

/// What a line tells. Where there are too many lines, the last of these are left out first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    End,
    Fault,
    Death,
    Told,
    Stuck,
    Idle,
    Scene,
    Hurt,
    Progress,
    Event,
    Beaten,
    Healed,
    Value,
    State,
    Thing,
    Score,
    Hit,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::End => "end",
            Self::Fault => "mistake",
            Self::Death => "death",
            Self::Told => "told",
            Self::Stuck => "stuck",
            Self::Idle => "idle",
            Self::Scene => "scene",
            Self::Hurt => "hurt",
            Self::Progress => "progress",
            Self::Event => "event",
            Self::Beaten => "beaten",
            Self::Healed => "healed",
            Self::Value => "value",
            Self::State => "state",
            Self::Thing => "thing",
            Self::Score => "score",
            Self::Hit => "hit",
        }
    }
    fn is_number(self) -> bool {
        matches!(self, Self::Progress | Self::Value | Self::Score)
    }
    /// How much a picture of it is worth, and by how much less that of the next one.
    fn worth(self) -> f64 {
        match self {
            Self::End => 100.,
            Self::Fault => 95.,
            Self::Death => 90.,
            Self::Stuck | Self::Idle => 85.,
            Self::Told => 80.,
            Self::Hurt => 75.,
            Self::Scene => 65.,
            Self::Progress => 55.,
            Self::Event => 50.,
            Self::Beaten => 45.,
            Self::Thing => 40.,
            Self::State => 35.,
            Self::Healed | Self::Value => 30.,
            Self::Score => 20.,
            Self::Hit => 10.,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Line {
    pub tick: u32,
    /// The same went on until this tick.
    pub until: u32,
    pub at: Option<Vec3>,
    pub kind: Kind,
    /// What has changed, or who it was about.
    name: String,
    text: String,
    /// The number before and after it, for a line about one.
    from: f64,
    to: f64,
    times: u32,
}
impl Line {
    fn new(tick: u32, at: Option<Vec3>, kind: Kind, text: impl Into<String>) -> Self {
        let (name, from, to) = Default::default();
        Self { tick, until: tick, at, kind, name, text: text.into(), from, to, times: 1 }
    }
    fn about(self, name: &str, from: f64, to: f64) -> Self {
        Self { name: name.into(), from, to, ..self }
    }
    pub fn what(&self) -> String {
        let (name, by) = (&self.name, number((self.to - self.from).abs()));
        let long = f64::from(self.until - self.tick) / 60.;
        let times = match self.times {
            1 => String::new(),
            _ if long >= 1. => format!(", {} times in {long:.0} s", self.times),
            times => format!(", {times} times"),
        };
        match self.kind {
            Kind::Hurt => format!("hurt by {by}{times}"),
            // It heals a little in each tick.
            Kind::Healed if long >= 1. => format!("healed by {by} in {long:.0} s"),
            Kind::Healed => format!("healed by {by}"),
            Kind::Hit => format!("{name} is hit for {by}{times}"),
            Kind::Value | Kind::Score | Kind::Progress => {
                format!("{name} {} -> {}", number(self.from), number(self.to))
            }
            Kind::Stuck => format!("no further for {long:.0} s"),
            Kind::Idle if name.is_empty() => format!("does nothing for {long:.0} s"),
            Kind::Idle => format!("only holds {name} for {long:.0} s"),
            _ => format!("{}{times}", self.text),
        }
    }
}

/// How it was at one tick.
struct Look {
    at: Option<Vec3>,
    /// In the order of `names`. What was not told is no number.
    numbers: Vec<f64>,
}

/// Where a component of the game keeps how whole somebody is.
#[derive(Clone, Copy)]
struct Whole {
    key: Option<&'static str>,
    /// It counts what is lost, and this is how much there was.
    lost: Option<Option<&'static str>>,
}

const HEALTH: [&str; 12] = [
    "health",
    "hp",
    "life",
    "lives",
    "hearts",
    "hull",
    "shield",
    "shields",
    "armor",
    "armour",
    "hitpoints",
    "vitality",
];
const LEFT: [&str; 6] = ["left", "now", "current", "value", "points", "amount"];
const LOST: [&str; 3] = ["lost", "damage", "taken"];
const MOST: [&str; 4] = ["most", "max", "full", "limit"];

fn is_health(name: &str) -> bool {
    HEALTH.contains(&name.to_lowercase().as_str())
}

impl Whole {
    fn of(name: &str, item: &dyn Reflect) -> Option<Self> {
        let first = |names: &[&'static str]| names.iter().copied().find(|key| part(item, key).is_some());
        if !is_health(name) {
            return first(&HEALTH).map(|key| Self { key: Some(key), lost: None });
        }
        if part(item, "").is_some() {
            return Some(Self { key: None, lost: None });
        }
        let lost = || Some(Self { key: Some(first(&LOST)?), lost: Some(first(&MOST)) });
        first(&LEFT).map(|key| Self { key: Some(key), lost: None }).or_else(lost)
    }
    /// How much is left. One that only counts what is lost never says that nothing is left.
    fn read(self, item: &dyn Reflect) -> Option<f64> {
        let own = part(item, self.key.unwrap_or(""))?;
        Some(match self.lost {
            None => own,
            Some(most) => most.and_then(|key| part(item, key)).unwrap_or(1e9) - own,
        })
    }
}
/// A number in a component, or the component as one.
fn part(item: &dyn Reflect, key: &str) -> Option<f64> {
    if key.is_empty() {
        return item.to_value().as_f64();
    }
    let mut found = None;
    item.with_part(key, &mut |part| found = part.to_value().as_f64());
    found
}

pub struct Diary {
    /// The tick of the game that the first look is told as.
    pub begins: u64,
    eyes: Eyes,
    paths: Arc<RwLock<Paths>>,
    who: Option<Who>,
    names: Vec<String>,
    looks: Vec<Look>,
    said: Said,
    facts: Facts,
    /// How often each fact has changed. One that does so all the time is nothing to tell.
    changes: HashMap<Id, u32>,
    /// The texts of the state, by their codes.
    texts: HashMap<(Id, Code), String>,
    state: Vec<(u32, Id, String, String)>,
    /// What there is of the game, with its name and its place.
    there: HashMap<Entity, (String, Option<Vec3>, u32)>,
    now: Vec<Entity>,
    /// What came and went, and for how long it was there.
    went: Vec<(u32, String, Option<Vec3>, Option<u32>)>,
    scenes: Vec<String>,
    wholes: HashMap<&'static str, Option<Whole>>,
    health: HashMap<Entity, f64>,
    flows: HashSet<String>,
    /// What the hands do from a tick on, until they do something else: the keys that they hold. `None` is more than that.
    hands: Vec<(u32, Option<String>)>,
    lines: Vec<Line>,
}

/// In the first ticks everything finds its place, and that is nothing to tell.
const SETTLES: u32 = 3;
/// And a picture of the first second shows only a page that fades in.
const BEGINS: u32 = 60;
/// A fact that changes more often than this is a clock or a motion.
const OFTEN: u32 = 12;
/// Things of one kind that come and go more often are shots, sparks and coins, and other lines tell those.
const MASSES: usize = 12;
/// Lines of the same kind that follow each other so closely are one.
const TOGETHER: u32 = 45;
/// Whoever comes no further for so long is stuck.
const STILL: u32 = 480;
/// Hands that let go for no longer than this still do the same.
const BRIEF: u32 = 3;

impl Diary {
    pub fn new<G: Game>(host: &Host<G>, paths: Arc<RwLock<Paths>>, who: Option<Who>) -> Self {
        let eyes = Eyes::new(paths.clone(), host.session.base());
        Self {
            begins: 0,
            eyes,
            paths,
            who,
            names: Vec::new(),
            looks: Vec::new(),
            said: Said::default(),
            facts: Facts::default(),
            changes: HashMap::default(),
            texts: HashMap::default(),
            state: Vec::new(),
            there: HashMap::default(),
            now: Vec::new(),
            went: Vec::new(),
            scenes: Vec::new(),
            wholes: HashMap::default(),
            health: HashMap::default(),
            flows: HashSet::default(),
            hands: Vec::new(),
            lines: Vec::new(),
        }
    }

    /// What the hands do in the tick that comes. Tell it before [`look`](Self::look).
    pub fn hands(&mut self, one: &Move) {
        let is_more = one.act.is_some() || !one.taps.is_empty() || one.axes.iter().any(|(_, value)| *value != 0.);
        let what = (!is_more).then(|| one.held.join(", "));
        if self.hands.last().is_none_or(|(_, last)| *last != what) {
            self.hands.push((self.looks.len() as u32, what));
        }
    }

    /// Look at the state after a tick, or at the first one.
    pub fn look<G: Game>(&mut self, host: &Host<G>, rules: &Rules) -> &Said {
        let game = &host.session.state.game;
        let tick = self.looks.len() as u32;
        let place = self.who.as_ref().and_then(|who| who.place(game));
        let (said, own) = ask(game, rules, place);
        let at = own.or(place);
        let before = self.looks.last().and_then(|look| look.at);

        let mut numbers = vec![f64::NAN; self.names.len()];
        let deaths = said.deaths.map(f64::from);
        let all = said.values.iter().map(|(name, value)| (name.as_str(), Some(*value)));
        for (name, value) in all.chain([("score", said.score), ("deaths", deaths), ("progress", said.progress)]) {
            let Some(value) = value else { continue };
            let i = self.names.iter().position(|own| own == name).unwrap_or_else(|| {
                self.names.push(name.to_owned());
                numbers.push(f64::NAN);
                self.names.len() - 1
            });
            numbers[i] = value;
        }
        self.looks.push(Look { at, numbers });

        if said.deaths > self.said.deaths && self.said.deaths.is_some() {
            self.lines.push(Line::new(tick, before.or(at), Kind::Death, "dies"));
        }
        for text in said.tells.iter().filter(|text| !self.said.tells.contains(text)) {
            self.lines.push(Line::new(tick, at, Kind::Told, text.clone()));
        }
        for (_, event) in host.session.log(host.session.tick) {
            if let Some((kind, text)) = told(&event) {
                self.lines.push(Line::new(tick, at, kind, text));
            }
        }
        if let Some(world) = game.world() {
            let me = said.player.or_else(|| self.who.as_ref()?.entity(world));
            self.things(world, tick);
            // The game tells the health of its player itself, in most games.
            let is_told = said.values.keys().any(|name| is_health(name));
            self.hits(world, tick, at, me.map(|me| (me, is_told)));
        }
        self.state(game, tick);
        self.said = said;
        &self.said
    }

    /// Facts of the state that are not the same as before.
    fn state<G: Game>(&mut self, game: &G, tick: u32) {
        let now = self.eyes.facts(game);
        let paths = self.paths.clone();
        let Ok(paths) = paths.read() else { return };
        let old = std::mem::take(&mut self.facts);
        // Mostly the same facts in the same order.
        let mut others: Option<HashMap<Id, Code>> = None;
        for (i, (id, code)) in now.all.iter().enumerate() {
            let before = match old.all.get(i) {
                Some((own, before)) if own == id => Some(*before),
                _ => others.get_or_insert_with(|| old.all.iter().copied().collect()).get(id).copied(),
            };
            if before == Some(*code) || self.changes.get(id).is_some_and(|count| *count > OFTEN) {
                continue;
            }
            let name = &paths.names[*id as usize];
            let deep = name.strip_prefix(paths.world.as_str()).unwrap_or(name).matches('/').count();
            let is_number = (8..0x8000_0000).contains(code) && !paths.variants.contains_key(id);
            // The gear of a car in the world is nothing to tell. The number of the wave may be.
            if deep > 2
                || is_number && name.starts_with(&paths.world) && !paths.world.is_empty()
                || name.contains('*')
                || ["(count)", "/version"].iter().any(|end| name.ends_with(end))
            {
                continue;
            }
            let text = self.text(game, &paths, *id, *code);
            let Some(before) = before.filter(|_| tick > SETTLES) else { continue };
            *self.changes.entry(*id).or_default() += 1;
            let from = self.text(game, &paths, *id, before);
            if let (Some(from), Some(to)) = (from, text)
                && ![&from, &to].iter().any(|text| is_entity(text))
            {
                self.state.push((tick, *id, from, to));
            }
        }
        self.facts = now;
    }
    /// A code in words. `None` for a number that was too large to be told exactly.
    fn text<G: Game>(&mut self, game: &G, paths: &Paths, id: Id, code: Code) -> Option<String> {
        if let Some(name) = paths.variant(id, code) {
            return Some(name.into());
        }
        match code {
            0 => Some("none".into()),
            1 => Some("there".into()),
            2 => Some("no".into()),
            3 => Some("yes".into()),
            8..200 => Some((i64::from(code) - 72).to_string()),
            200..0x8000_0000 => None,
            _ => {
                let known = self.texts.entry((id, code)).or_insert_with(|| {
                    let keys: Vec<&str> = paths.names[id as usize].split('/').collect();
                    get(game, &keys).and_then(|value| Some(value.as_str()?.to_owned())).unwrap_or_default()
                });
                Some(known.clone())
            }
        }
    }

    /// What has come and what is gone, among the entities with a component of the game.
    fn things(&mut self, world: &World, tick: u32) {
        let mut now = Vec::with_capacity(self.now.len());
        for own in &self.eyes.own {
            world.each_named(own, &mut |entity, _| now.push(entity));
        }
        now.sort_unstable();
        now.dedup();
        if now == self.now {
            // Where they are is only asked for now and then: for a thing that is taken this is near enough.
            if tick.is_multiple_of(10) {
                for (entity, (_, at, _)) in &mut self.there {
                    *at = position(world, *entity);
                }
            }
            return;
        }
        let gone: Vec<Entity> = self.now.iter().filter(|old| now.binary_search(old).is_err()).copied().collect();
        for entity in gone {
            if let Some((name, at, since)) = self.there.remove(&entity) {
                self.went.push((tick, name, at, Some(tick - since)));
            }
        }
        for entity in now.iter().filter(|new| self.now.binary_search(new).is_err()) {
            let (name, at) = (name_of(world, *entity, &self.eyes.own), position(world, *entity));
            // The same name again is the same thing for everybody who looks: a weapon that is changed.
            let known = self.went.iter().rposition(|(when, own, ..)| *when == tick && *own == name);
            if let Some(known) = known {
                self.went.remove(known);
            } else if tick > SETTLES {
                self.went.push((tick, name.clone(), at, None));
            }
            self.there.insert(*entity, (name, at, tick));
        }
        self.now = now;
        let scenes: Vec<String> = agentengine_scene::loaded(world).into_iter().map(|(name, _)| name).collect();
        if scenes != self.scenes {
            if tick > SETTLES && !scenes.is_empty() {
                let at = self.looks.last().and_then(|look| look.at);
                self.lines.push(Line::new(tick, at, Kind::Scene, format!("comes to {}", scenes.join(", "))));
            }
            self.scenes = scenes;
        }
    }

    /// Who has less health than before.
    fn hits(&mut self, world: &World, tick: u32, at: Option<Vec3>, me: Option<(Entity, bool)>) {
        for own in &self.eyes.own {
            let mut known = self.wholes.get(own).copied();
            if known.is_some_and(|whole| whole.is_none()) {
                continue;
            }
            world.each_named(own, &mut |entity, item| {
                let whole = *known.get_or_insert_with(|| Whole::of(own, item));
                let Some(now) = whole.and_then(|whole| whole.read(item)) else { return };
                let Some(before) = self.health.insert(entity, now).filter(|before| now < *before) else { return };
                let is_me = me.is_some_and(|(me, _)| me == entity);
                if tick <= SETTLES || is_me && me.is_some_and(|(_, is_told)| is_told) {
                    return;
                }
                let known = self.there.get(&entity).map(|(name, ..)| name.clone());
                let name = known.unwrap_or_else(|| name_of(world, entity, &self.eyes.own));
                let (kind, text) =
                    if now <= 0. { (Kind::Beaten, format!("{name} is beaten")) } else { (Kind::Hit, String::new()) };
                let line = if is_me { Line::new(tick, at, Kind::Hurt, "") } else { Line::new(tick, at, kind, text) };
                self.lines.push(line.about(&name, before, now));
            });
            if let Some(known) = known {
                self.wholes.insert(own, known);
            }
        }
    }

    fn at(&self, tick: u32) -> Option<Vec3> {
        self.looks.get(tick as usize).and_then(|look| look.at)
    }
    /// All values of one number, from the first tick to the last.
    fn series(&self, i: usize) -> impl Iterator<Item = f64> + '_ {
        self.looks.iter().map(move |look| look.numbers.get(i).copied().unwrap_or(f64::NAN))
    }

    /// Lines about the numbers that the game tells. Gives the ticks at which each has changed.
    fn numbers(&mut self) -> Vec<BTreeSet<u32>> {
        let mut all = Vec::new();
        for i in 0..self.names.len() {
            let name = self.names[i].clone();
            let mut changes = Vec::new();
            let mut last = f64::NAN;
            for (tick, now) in self.series(i).enumerate() {
                if now != last && !now.is_nan() && !last.is_nan() {
                    changes.push((tick as u32, last, now));
                }
                last = if now.is_nan() { last } else { now };
            }
            all.push(changes.iter().map(|(tick, ..)| *tick).collect());
            if name == "deaths" {
                continue;
            }
            // How often somebody would say that it has changed.
            let runs = changes.windows(2).filter(|two| two[1].0 - two[0].0 > TOGETHER).count();
            let flows = changes.len() * 5 > self.looks.len();
            if flows {
                self.flows.insert(name.clone());
            }
            if flows || !is_health(&name) && runs > if name == "score" { 40 } else { OFTEN as usize } {
                continue;
            }
            for (tick, from, to) in changes {
                let kind = match name.as_str() {
                    _ if is_health(&name) => {
                        if to < from {
                            Kind::Hurt
                        } else {
                            Kind::Healed
                        }
                    }
                    "score" => Kind::Score,
                    "progress" => Kind::Progress,
                    _ => Kind::Value,
                };
                self.lines.push(Line::new(tick, self.at(tick), kind, "").about(&name, from, to));
            }
        }
        all
    }

    /// Lines about the state, without what the numbers have told already.
    fn facts(&mut self, known: Vec<BTreeSet<u32>>) {
        let Ok(paths) = self.paths.read() else { return };
        let plain = |id: Id| {
            let name = &paths.names[id as usize];
            name.strip_prefix(paths.world.as_str()).filter(|_| !paths.world.is_empty()).unwrap_or(name).to_owned()
        };
        // `door-1/open` and `door-2/open` are of one kind.
        let kind = |id: Id| plain(id).chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
        let mut kinds: Vec<(String, BTreeSet<u32>, usize)> = Vec::new();
        // The moods of all rivals together are as restless as one that changes all the time.
        let part = |id: Id| {
            let name = paths.names[id as usize].strip_prefix(paths.world.as_str())?;
            Some(name.split_once('/').filter(|_| !paths.world.is_empty())?.1)
        };
        let mut parts: HashMap<&str, u32> = HashMap::default();
        for part in self.state.iter().filter_map(|(_, id, ..)| part(*id)) {
            *parts.entry(part).or_default() += 1;
        }
        self.state.retain(|(_, id, ..)| {
            let all = part(*id).map_or(0, |part| parts[part]);
            all <= 2 * OFTEN && self.changes.get(id).is_none_or(|count| *count <= OFTEN)
        });
        for (tick, id, ..) in &self.state {
            let name = kind(*id);
            match kinds.iter_mut().find(|(own, ..)| *own == name) {
                Some((_, ticks, count)) => {
                    ticks.insert(*tick);
                    *count += 1;
                }
                None => kinds.push((name, BTreeSet::from([*tick]), 1)),
            }
        }
        let mut told = known;
        // What the game has said itself needs no second line.
        let said: BTreeSet<u32> = self.lines.iter().map(|line| line.tick).collect();
        let mut good = HashSet::default();
        for (name, ticks, count) in kinds {
            // What changes and is soon as before is a part of a motion.
            let quick = ticks.iter().zip(ticks.iter().skip(1)).filter(|(a, b)| *b - *a < 2 * TOGETHER).count();
            if count <= OFTEN as usize && quick * 3 < count && !told.contains(&ticks) && !ticks.is_subset(&said) {
                told.push(ticks);
                good.insert(name);
            }
        }
        let mut at: Vec<(u32, Vec<String>)> = Vec::new();
        for (tick, id, from, to) in self.state.iter().filter(|(_, id, ..)| good.contains(&kind(*id))) {
            let text = format!("{} {from} -> {to}", plain(*id));
            match at.last_mut().filter(|(last, _)| last == tick) {
                Some((_, all)) => all.push(text),
                None => at.push((*tick, vec![text])),
            }
        }
        let lines = at.into_iter().map(|(tick, all)| Line::new(tick, self.at(tick), Kind::State, some(&all, 2)));
        self.lines.extend(lines.collect::<Vec<_>>());
    }

    /// Lines about what came and went.
    fn comings(&mut self) {
        let kind = |name: &str| name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-').to_owned();
        let mut kinds: HashMap<String, (usize, usize)> = HashMap::default();
        for (_, name, _, stayed) in &self.went {
            let (all, short) = kinds.entry(kind(name)).or_default();
            *all += 1;
            *short += usize::from(stayed.is_some_and(|ticks| ticks < 180));
        }
        let mut at: Vec<(u32, bool, Vec<String>)> = Vec::new();
        let mut last = u32::MAX;
        for (tick, name, place, stayed) in &self.went {
            // A new level comes with all that is in it.
            if self.lines.iter().any(|line| line.kind == Kind::Scene && line.tick == *tick) {
                continue;
            }
            let is_new = std::mem::replace(&mut last, *tick) != *tick;
            let many = is_new.then(|| self.went.iter().filter(|(own, ..)| own == tick).count());
            let (all, short) = kinds[&kind(name)];
            // Whoever is beaten is gone soon, and nobody asks about that.
            let falls =
                |line: &Line| line.kind == Kind::Beaten && line.name == *name && tick - line.tick.min(*tick) < 600;
            if stayed.is_some() && self.lines.iter().any(falls) {
                continue;
            }
            if all > MASSES || short > 0 || many.is_some_and(|many| many > 2 * MASSES) {
                continue;
            }
            let far = place.zip(self.at(tick.saturating_sub(1))).map(|(a, b)| a.distance_to(b));
            let far = far.map_or(String::new(), |far| format!(" ({far:.1} away)"));
            let text = format!("{name}{far}");
            match at.last_mut().filter(|(last, gone, _)| last == tick && *gone == stayed.is_some()) {
                Some((.., all)) => all.push(text),
                None => at.push((*tick, stayed.is_some(), vec![text])),
            }
        }
        for (tick, gone, all) in at {
            let is = match (all.len(), gone) {
                (1, true) => "is gone",
                (_, true) => "are gone",
                (1, false) => "is there",
                (_, false) => "are there",
            };
            self.lines.push(Line::new(tick, self.at(tick), Kind::Thing, format!("{} {is}", some(&all, 3))));
        }
    }

    /// How far somebody comes from each tick on in the time after which they are stuck, and how far that is mostly.
    fn ways(&self) -> (Vec<Option<f64>>, Option<f64>) {
        let far = |from: usize| {
            let (a, b) = (self.looks[from].at?, self.looks.get(from + STILL as usize)?.at?);
            Some(a.distance_to(b))
        };
        let ways: Vec<Option<f64>> = (0..self.looks.len()).map(far).collect();
        let mut known: Vec<f64> = ways.iter().flatten().copied().collect();
        known.sort_by(f64::total_cmp);
        let usual = known.get(known.len() * 9 / 10).copied();
        (ways, usual)
    }

    /// Where the hands did nothing, or held the same keys, whatever happened around them. Whoever falls or drives all the
    /// time has no need to press more.
    fn idle(&mut self) {
        let end = self.looks.len() as u32;
        let near = self.ways().1.unwrap_or(0.) * 0.5;
        let from = |i: usize| self.hands.get(i).map_or(end, |(tick, _)| *tick);
        let (mut i, mut found) = (0, Vec::new());
        while i < self.hands.len() {
            let what = &self.hands[i].1;
            let (mut last, mut next) = (i, i + 1);
            // Whoever lets go for a moment and presses again does the same.
            while let Some((_, then)) = self.hands.get(next) {
                if then == what {
                    last = next;
                } else if then.as_deref() != Some("") || from(next + 1) - from(next) > BRIEF {
                    break;
                }
                next += 1;
            }
            let (tick, until) = (from(i), from(last + 1) - 1);
            if let Some(what) = what.as_ref().filter(|_| until - tick >= STILL) {
                let at = self.at(tick);
                let stays = |look: &Look| at.zip(look.at).is_none_or(|(a, b)| a.distance_to(b) <= near.max(0.05));
                if self.looks[tick as usize..=until as usize].iter().all(stays) {
                    found.push(Line { until, ..Line::new(tick, at, Kind::Idle, "").about(what, 0., 0.) });
                }
            }
            i = last + 1;
        }
        self.lines.extend(found);
    }

    /// Where somebody came no further, although nothing else happened.
    fn stuck(&mut self) {
        let (ways, usual) = self.ways();
        let Some(usual) = usual else { return };
        if usual <= 0.05 && self.lines.is_empty() {
            let end = self.looks.len() as u32 - 1;
            self.lines.push(Line { until: end, ..Line::new(0, self.at(0), Kind::Stuck, "") });
        }
        if usual <= 0.05 {
            return;
        }
        let mut busy: Vec<u32> = self.lines.iter().flat_map(|line| [line.tick, line.until]).collect();
        busy.sort_unstable();
        let (mut tick, mut found) = (0, Vec::new());
        while tick < ways.len() {
            if ways[tick].is_none_or(|far| far > usual * 0.06) {
                tick += 1;
                continue;
            }
            let from = self.looks[tick].at;
            let near = |look: &&Look| from.zip(look.at).is_some_and(|(a, b)| a.distance_to(b) <= usual * 0.06);
            let end = tick + self.looks[tick..].iter().take_while(near).count() - 1;
            let next = busy[busy.partition_point(|own| *own < tick as u32)..].first();
            let end = next.map_or(end, |next| end.min(*next as usize));
            if end - tick >= STILL as usize {
                found.push(Line { until: end as u32, ..Line::new(tick as u32, from, Kind::Stuck, "") });
            }
            tick = end + 1;
        }
        self.lines.extend(found);
    }

    /// The whole diary. `end` is how it ended.
    pub fn finish(mut self, end: String, most: usize) -> Told {
        let last = self.looks.len().saturating_sub(1) as u32;
        let known = self.numbers();
        self.facts(known);
        self.comings();
        self.idle();
        self.stuck();
        let mut lines = std::mem::take(&mut self.lines);
        lines.sort_by_key(|line| (line.tick, line.kind));
        // The end says it already.
        lines.retain(|line| line.kind != Kind::Death || line.tick < last || !end.starts_with("lost"));
        lines.push(Line::new(last, self.at(last), Kind::End, end));
        // Each line tells which numbers have changed, so a number needs one of its own only where nothing else happens.
        let others: HashSet<u32> = lines.iter().filter(|line| !line.kind.is_number()).map(|line| line.tick).collect();
        lines.retain(|line| !line.kind.is_number() || !others.contains(&line.tick));
        let mut lines = together(lines);
        let mut left: Vec<(Kind, usize)> = Vec::new();
        // What the game writes again and again, such as that it has saved, is no news.
        let (mut told, before) = (HashMap::<String, usize>::default(), lines.len());
        lines.retain(|line| {
            let times = told.entry(line.text.clone()).or_default();
            *times += 1;
            line.kind != Kind::Event || *times <= 2 || most == usize::MAX
        });
        if lines.len() < before {
            left.push((Kind::Event, before - lines.len()));
        }
        // Nobody hits a fire that burns down.
        lines.retain(|line| {
            let burns = line.times >= 10 && line.times * 5 >= line.until - line.tick;
            line.kind != Kind::Hit || !burns && number(line.from - line.to) != "0"
        });
        while lines.len() > most {
            let Some(least) = lines.iter().map(|line| line.kind).max() else { break };
            let (own, over) = (lines.iter().filter(|line| line.kind == least).count(), lines.len() - most);
            let drop = over.min(own);
            // The smallest changes, and of those that are equal the last ones.
            let mut sizes: Vec<(f64, usize)> = lines
                .iter()
                .enumerate()
                .filter(|(_, line)| line.kind == least)
                .map(|(i, line)| ((line.to - line.from).abs(), i))
                .collect();
            sizes.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
            let out: HashSet<usize> = sizes.into_iter().take(drop).map(|(_, i)| i).collect();
            let mut i = 0;
            lines.retain(|_| {
                i += 1;
                !out.contains(&(i - 1))
            });
            left.push((least, drop));
            if least == Kind::End {
                break;
            }
        }
        Told { begins: self.begins, names: self.names, looks: self.looks, flows: self.flows, lines, left }
    }
}

/// The name of an entity, or what it is and its number.
fn name_of(world: &World, entity: Entity, own: &[&'static str]) -> String {
    if let Some(name) = world.name(entity) {
        return name.to_owned();
    }
    let names = world.component_names(entity);
    let what = own.iter().find(|own| names.contains(own) && !is_health(own));
    what.map_or_else(|| world.label(entity), |what| format!("{what} {}", world.label(entity)))
}

/// `12v3`: a name that says nothing to anybody.
fn is_entity(text: &str) -> bool {
    text.split_once('v').is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok())
}

/// Lines of the same kind that follow each other closely are one.
fn together(lines: Vec<Line>) -> Vec<Line> {
    let mut all: Vec<Line> = Vec::new();
    for line in lines {
        let same = all.last_mut().filter(|last| {
            let same = last.kind == line.kind && last.name == line.name && last.text == line.text;
            same && line.kind != Kind::Death && line.tick - last.until <= TOGETHER
        });
        match same {
            Some(last) => (last.until, last.to, last.times) = (line.until, line.to, last.times + 1),
            None => all.push(line),
        }
    }
    all
}

/// The first of them, and how many more there are.
fn some(all: &[String], most: usize) -> String {
    let more = all.len().saturating_sub(most);
    let text = all[..all.len() - more].join(", ");
    if more > 0 { format!("{text} and {more} more") } else { text }
}

/// What the game has written with `step.log`, in words. Sounds and the like are for others.
fn told(event: &Value) -> Option<(Kind, String)> {
    let short = |value: &Value| match value {
        Value::String(text) => text.clone(),
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), number),
        other => {
            let text = other.to_string();
            if text.chars().count() > 40 { format!("{}..", text.chars().take(38).collect::<String>()) } else { text }
        }
    };
    let Value::Object(all) = event else { return Some((Kind::Event, short(event))) };
    let level = all.get("level").and_then(Value::as_str).unwrap_or_default();
    let text = all.get("text").and_then(Value::as_str);
    match (level, text) {
        ("debug", _) => None,
        ("error", Some(text)) => Some((Kind::Fault, format!("mistake: {text}"))),
        ("warn", Some(text)) => Some((Kind::Event, format!("warning: {text}"))),
        (_, Some(text)) => Some((Kind::Event, text.into())),
        _ => {
            let parts = all.iter().map(|(key, value)| match value {
                Value::Bool(true) => key.clone(),
                value => format!("{key} {}", short(value)),
            });
            Some((Kind::Event, parts.collect::<Vec<_>>().join(", ")))
        }
    }
}

/// A diary that is written.
pub struct Told {
    begins: u64,
    names: Vec<String>,
    looks: Vec<Look>,
    /// Numbers that change all the time, such as a clock.
    flows: HashSet<String>,
    pub lines: Vec<Line>,
    left: Vec<(Kind, usize)>,
}

impl Told {
    /// How many ticks it was.
    pub fn ticks(&self) -> u32 {
        self.looks.len().saturating_sub(1) as u32
    }

    /// The numbers that are not the same as at the line before, as `health 100 -> 82`. The first line has all.
    fn numbers(&self) -> Vec<Vec<(String, f64, f64)>> {
        let mut known = self.looks.first().map(|look| look.numbers.clone()).unwrap_or_default();
        known.resize(self.names.len(), f64::NAN);
        // What lasts ends with other numbers, as far as no other line tells them.
        let next = self.lines.iter().skip(1).map(|line| line.tick).chain([u32::MAX]);
        let line = |(line, next): (&Line, u32)| {
            let look = &self.looks[(line.until.min(next) as usize).min(self.looks.len() - 1)];
            let mut changed = Vec::new();
            for (i, now) in look.numbers.iter().enumerate().filter(|(_, now)| !now.is_nan()) {
                let before = std::mem::replace(&mut known[i], *now);
                // Not a change that nobody would see in the text.
                if before != *now && number(before) != number(*now) {
                    changed.push((self.names[i].clone(), before, *now));
                }
            }
            changed
        };
        self.lines.iter().zip(next).map(line).collect()
    }

    /// Whether the player never came away from the start, and nothing else happened either.
    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(|line| matches!(line.kind, Kind::End | Kind::Stuck | Kind::Idle))
    }
    /// Whether there is nothing at all to tell.
    pub fn is_quiet(&self) -> bool {
        self.lines.iter().all(|line| line.kind == Kind::End)
    }

    pub fn text(&self) -> Vec<String> {
        let numbers = self.numbers();
        let start = self.looks.first();
        let places = self.looks.iter().any(|look| look.at.is_some());
        let mut rows: Vec<[String; 5]> = vec![["tick", "time", "place", "what", "numbers"].map(str::to_owned)];
        let place = |at: Option<Vec3>| at.map_or(String::new(), show);
        let all = |look: &Look| {
            let all = self.names.iter().zip(&look.numbers).filter(|(_, now)| !now.is_nan());
            all.map(|(name, now)| format!("{name} {}", number(*now))).collect::<Vec<_>>().join(", ")
        };
        let first = self.looks.iter().take(SETTLES as usize + 1).find_map(|look| look.at);
        rows.extend(start.map(|look| [self.begins.to_string(), clock(0.), place(first), "begins".into(), all(look)]));
        for (line, numbers) in self.lines.iter().zip(numbers) {
            let numbers = numbers.iter().filter(|(name, ..)| {
                // The text of the line has these.
                *name != line.name || !line.kind.is_number()
            });
            let numbers = numbers.map(|(name, from, to)| match from.is_nan() || self.flows.contains(name) {
                true => format!("{name} {}", number(*to)),
                false => format!("{name} {} -> {}", number(*from), number(*to)),
            });
            let numbers = numbers.collect::<Vec<_>>().join(", ");
            let tick = (self.begins + u64::from(line.tick)).to_string();
            match rows.last_mut().filter(|row| row[0] == tick) {
                // What happens at the same time is one line.
                Some(row) => {
                    row[3] = format!("{}; {}", row[3], line.what());
                    row[4] = [row[4].as_str(), &numbers]
                        .into_iter()
                        .filter(|text| !text.is_empty())
                        .collect::<Vec<_>>()
                        .join(", ");
                }
                None => rows.push([tick, clock(line.tick.into()), place(line.at), line.what(), numbers]),
            }
        }
        let wide = |i: usize, most: usize| rows.iter().map(|row| row[i].chars().count()).max().unwrap_or(0).min(most);
        let (at, what) = (wide(2, 24), wide(3, 56));
        let mut lines: Vec<String> = Vec::new();
        for [tick, time, place, text, numbers] in &rows {
            let place = if places { format!("{place:<at$}  ") } else { String::new() };
            let text = if text.chars().count() > 120 {
                text.chars().take(118).chain("..".chars()).collect()
            } else {
                text.clone()
            };
            lines.push(format!("  {tick:>6}  {time:>5}  {place}{text:<what$}  {numbers}").trim_end().to_owned());
        }
        if !self.left.is_empty() {
            let left = self.left.iter().map(|(kind, count)| format!("{count} of the kind `{}`", kind.name()));
            lines.push(format!("  left out: {}", left.collect::<Vec<_>>().join(", ")));
        }
        lines
    }

    pub fn data(&self) -> Value {
        let lines = self.lines.iter().zip(self.numbers()).map(|(line, _)| {
            let look = &self.looks[(line.until as usize).min(self.looks.len() - 1)];
            let numbers = self.names.iter().zip(&look.numbers).filter(|(_, now)| !now.is_nan());
            json!({
                "tick": self.begins + u64::from(line.tick), "until": self.begins + u64::from(line.until), "kind": line.kind.name(), "what": line.what(),
                "at": line.at.map(|at| [at.x, at.y, at.z].map(|one| (f64::from(one) * 1e3).round() / 1e3)),
                "numbers": numbers.map(|(name, now)| (name.clone(), Value::from(*now))).collect::<Value>(),
            })
        });
        lines.collect()
    }

    /// The moments that are worth a look: a tick for each, and what happens there.
    pub fn moments(&self, most: usize) -> Vec<(u32, String)> {
        let (mut seen, mut same) = (HashMap::<Kind, i32>::default(), HashMap::<&str, i32>::default());
        for line in &self.lines {
            *same.entry(&line.text).or_default() += 1;
        }
        let mut all: Vec<(f64, u32, String)> = Vec::new();
        // The hardest hit first.
        let settled = |line: &&Line| line.tick >= BEGINS || line.kind == Kind::End;
        let mut lines: Vec<&Line> = self.lines.iter().filter(settled).collect();
        let size = |line: &Line| if line.kind == Kind::Hurt { (line.to - line.from).abs() } else { 0. };
        lines.sort_by(|a, b| size(b).total_cmp(&size(a)).then(a.tick.cmp(&b.tick)));
        for line in lines {
            let count = seen.entry(line.kind).or_default();
            // Something that happens once is worth more than what happens again and again.
            let again = if line.text.is_empty() { 1 } else { same[line.text.as_str()] };
            let worth = line.kind.worth() * 0.7_f64.powi(*count + again - 1);
            *count += 1;
            let tick = match line.kind {
                // One tick later the hero can be somewhere else again.
                Kind::Death => line.tick.saturating_sub(1),
                Kind::Stuck | Kind::Idle => line.tick.midpoint(line.until),
                _ => line.tick,
            };
            all.push((worth, tick, line.what()));
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out: Vec<(u32, String)> = Vec::new();
        for (_, tick, what) in all {
            if out.len() < most && out.iter().all(|(own, _)| own.abs_diff(tick) >= 60) {
                out.push((tick, what));
            }
        }
        out.sort_by_key(|(tick, _)| *tick);
        out
    }
}
