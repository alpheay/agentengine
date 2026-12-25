//! Bots that play to win, as well as people of some skill do: they try a few moves in their head, which is a copy of
//! the game, take the one that looks best, and are late, make mistakes and aim beside.
use super::archive::{Archive, Grid, Key, Node, Seen};
use super::explore::{Explorer, ask, plan};
use super::heads::Task as Attempt;
use super::moves::{Move, Name};
use super::policy::is_menu;
use super::runner::{Moment, Played};
use super::sense::{Code, Id};
use super::{HashMap, HashSet};
use crate::bot::Plan;
use crate::game::{Game, Mouse};
use agentengine_core::{Fault, Result, Vec2, Vec3};
use agentengine_reflect::closest;
use agentengine_world::Random;
use std::collections::BinaryHeap;
use std::sync::Arc;
use std::time::Instant;

/// The number of a skill by its name.
pub fn skill(name: &str) -> Result<usize> {
    let names = SKILLS.map(|skill| skill.name);
    let found = names.iter().position(|own| *own == name);
    found.ok_or_else(|| Fault::new(format!("there is no skill `{name}`")).fix(closest(name, names.into_iter())))
}

/// How well somebody plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skill {
    pub name: &'static str,
    /// Ticks from what is seen until the hands follow. Everybody knows about it and begins earlier.
    pub late: u32,
    /// By so many ticks they are wrong about that.
    pub unsure: u32,
    /// Ticks until the next decision.
    pub every: u32,
    /// How often something else is done than what was meant.
    pub mistakes: f64,
    /// How many moves are tried in the head, and how many ticks far.
    pub tries: usize,
    pub ahead: u32,
    /// How often they think of what comes after that, such as spikes to land on.
    pub careful: f64,
    /// How many whole turns they have learned: a jump, and the dash in the air that belongs to it.
    pub learned: usize,
    /// How far the pointer is beside, in pixels.
    pub aim: f64,
}

pub const SKILLS: [Skill; 3] = [
    Skill {
        name: "beginner",
        late: 14,
        unsure: 5,
        every: 14,
        mistakes: 0.15,
        tries: 6,
        ahead: 26,
        careful: 0.6,
        learned: 0,
        aim: 60.,
    },
    Skill {
        name: "average",
        late: 8,
        unsure: 2,
        every: 10,
        mistakes: 0.05,
        tries: 9,
        ahead: 34,
        careful: 0.95,
        learned: 1,
        aim: 25.,
    },
    Skill {
        name: "good",
        late: 4,
        unsure: 1,
        every: 8,
        mistakes: 0.01,
        tries: 12,
        ahead: 40,
        careful: 1.,
        learned: 3,
        aim: 8.,
    },
];

/// How one of them has played.
#[derive(Clone, Debug, Default)]
pub struct Run {
    pub skill: usize,
    pub seed: u64,
    pub won: bool,
    pub lost: bool,
    /// The bots had no more time. It counts for nothing.
    pub cut: bool,
    pub ticks: u32,
    /// The level and the place of each.
    pub deaths: Vec<(usize, Vec3)>,
    pub died: u32,
    pub score: Option<f64>,
    pub progress: Option<f64>,
    /// How much of the shortest known way to the end it came, from 0 to 1, if somebody has won.
    pub way: Option<f64>,
    /// Where it was, every half second.
    pub trail: Vec<(usize, Vec3)>,
    /// Things that were still there when it had won, or came to another level.
    pub left: Vec<Id>,
    pub values: Vec<(String, f64)>,
    /// The game has said what to do, at least once.
    pub planned: bool,
    /// All that the hands did, only for the best game of each bot.
    pub moves: Vec<Move>,
}
impl Run {
    /// Whether it is more worth to be looked at: won and quick, or else farther.
    pub fn is_better(&self, other: &Self) -> bool {
        let far = |own: Option<f64>, other: Option<f64>| own.unwrap_or(-1e300).total_cmp(&other.unwrap_or(-1e300));
        let come = far(self.progress, other.progress).then(far(self.way, other.way)).then(far(self.score, other.score));
        let quick = other.ticks.cmp(&self.ticks);
        self.won.cmp(&other.won).then(if self.won { quick } else { come.then(quick) }).is_gt()
    }
}

/// How many ticks it is from each situation to the end of the game, as far as the explorers know.
#[derive(Clone, Default)]
pub struct Worth {
    grid: Arc<Grid>,
    all: Vec<Spot>,
    exact: HashMap<Key, u32>,
    /// Those at the same place on the same page.
    beside: HashMap<(u64, Option<[i32; 3]>), Vec<u32>>,
    /// How much each fact tells: one that changes all the time says little.
    telling: Vec<f64>,
    /// The whole ways of those who came farthest, from the first state to the last.
    ways: Vec<Way>,
    /// All places that somebody came to, and from where, with the ticks for that.
    places: HashMap<Place, u32>,
    into: Vec<Vec<(u32, u32)>>,
    /// Things that somebody has left where they were and has come on all the same.
    spare: HashSet<Id>,
    /// What was true for those who came out of a page to the next level, or won there.
    passed: HashMap<u64, Vec<Vec<(Id, Code)>>>,
    /// Nobody cares for things.
    blind: bool,
    /// Ticks for one unit of way.
    pub pace: f64,
    /// The longest way of all.
    most: f64,
    /// How many ticks it is from the start to where somebody has won, or came farthest.
    pub far: Option<f64>,
    /// The same as [`left`](Self::left) says it, with what each task counts.
    whole: f64,
    pub is_won: bool,
    has_places: bool,
}
/// The last states of the best ways, and whether the game is won there.
pub type Ends<G> = Vec<(Arc<Node<G>>, bool)>;
/// Ticks from one point of a way to the next.
const STRIDE: u32 = 6;
/// What it is worth, in ticks, to have done something for good, so that nobody stands beside it and waits.
const DONE: f64 = 45.;

/// The number of a thing among the facts, which are few.
fn fact(thing: u32) -> Id {
    thing | 1 << 31
}

/// Facts of tasks that somebody has given up for now.
type Given = HashSet<(Id, Code)>;
/// A place on a page.
type Place = (u64, [i32; 3]);

/// A whole way, and what has to be done on it.
#[derive(Clone, Default)]
struct Way {
    points: Vec<Point>,
    tasks: Vec<Task>,
    /// Ticks from each place to the end.
    end: Vec<f64>,
}
/// Something that has changed for good on a way: a coin was taken, a door opened, a level began. Whoever has not done it
/// yet has to go there, also when it was missed.
#[derive(Clone)]
struct Task {
    /// The point of the way at which it was done.
    at: usize,
    /// What has to be gone after that, and what has to be there.
    gone: Vec<(Id, Code)>,
    new: Vec<(Id, Code)>,
    /// The point at which that was used up, such as a key for a door.
    used: Option<usize>,
    /// Ticks from each place to there.
    far: Vec<f64>,
}
impl Way {
    /// What is left to do on it. Whoever has opened the door needs no key.
    fn open(&self, there: &[(Id, Code)], given: &Given) -> Vec<&Task> {
        let is_used = |task: &Task| {
            let opens = |other: &Task| other.used.is_none() && !other.is_open(there);
            task.used.is_some_and(|used| self.tasks.iter().any(|other| near(other.at, used) && opens(other)))
        };
        let is_given =
            |task: &Task| !given.is_empty() && task.gone.iter().chain(&task.new).all(|one| given.contains(one));
        self.tasks.iter().filter(|task| task.is_open(there) && !is_used(task) && !is_given(task)).collect()
    }
}
/// Whether something else happened at about the same time as this.
fn near(at: usize, used: usize) -> bool {
    (used.saturating_sub(1)..=used + 2).contains(&at)
}
impl Task {
    fn is_open(&self, facts: &[(Id, Code)]) -> bool {
        let has = |fact: &(Id, Code)| facts.binary_search(fact).is_ok();
        self.gone.iter().any(has) || !self.new.iter().all(has)
    }
}
/// More tasks than that nobody keeps in mind.
const TASKS: usize = 64;

/// One state on such a way.
#[derive(Clone)]
struct Point {
    left: f64,
    at: Vec3,
    page: u64,
    facts: Vec<(Id, Code)>,
    /// Those facts, and the things that are there.
    there: Vec<(Id, Code)>,
    progress: Option<f64>,
    /// What was done next.
    next: Vec<Move>,
}
/// A situation from which somebody knows a way.
#[derive(Clone)]
struct Spot {
    left: f64,
    at: Option<Vec3>,
    facts: Vec<(Id, Code)>,
    progress: Option<f64>,
    /// What somebody went on to from here: how long it is from there, where that is, and what was done.
    on: Vec<(f64, Option<Vec3>, Move)>,
}

#[derive(PartialEq)]
struct Near(f64, u32);
impl Eq for Near {}
impl Ord for Near {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other.0.total_cmp(&self.0).then(self.1.cmp(&other.1))
    }
}
impl PartialOrd for Near {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The shortest ways to all cells from these, as far as they are shorter than those that are known.
fn ways(edges: &[Vec<(u32, u32)>], from: Vec<(usize, f64)>, mut known: Vec<f64>) -> Vec<f64> {
    let mut queue = BinaryHeap::new();
    for (cell, ticks) in from {
        if ticks < known[cell] {
            known[cell] = ticks;
            queue.push(Near(ticks, cell as u32));
        }
    }
    while let Some(Near(ticks, cell)) = queue.pop() {
        if ticks > known[cell as usize] {
            continue;
        }
        for (to, more) in &edges[cell as usize] {
            let there = ticks + f64::from(*more);
            if there < known[*to as usize] {
                known[*to as usize] = there;
                queue.push(Near(there, *to));
            }
        }
    }
    known
}

impl Worth {
    /// Backwards from where the game was won. As long as nobody has come there from the start, first to where it had
    /// come farthest.
    /// Comes with the states at the end of the best ways, and whether the game was won there, for [`learn`](Self::learn).
    pub fn of<G: Game>(archive: &Archive<G>, pace: f64) -> (Self, Ends<G>) {
        let count = archive.cells.len();
        let (mut on, mut back) = (vec![Vec::new(); count], vec![Vec::new(); count]);
        let said = |i: usize| &archive.cells[i].node.seen.said;
        let edges = || archive.edges.keys().map(|(from, to)| (*from as usize, *to as usize));
        let place = |i: usize| archive.cells[i].key.place;
        // A menu is one situation, wherever the game was stopped for it. So it would lead from each place to every other
        // one, and only what ends there counts. Between two levels there is one too, but few places lead to that.
        let mut doors: HashMap<usize, HashSet<[i32; 3]>> = HashMap::default();
        for (from, to) in edges().filter(|(_, to)| place(*to).is_none()) {
            doors.entry(to).or_default().extend(place(from));
        }
        let is_stop = |i: usize| doors.get(&i).is_some_and(|places| places.len() > 3);
        // Those before the game lead into it.
        let mut front: HashSet<usize> =
            archive.roots.first().and_then(|all| all.first()).map(|i| *i as usize).into_iter().collect();
        loop {
            let more = edges().filter(|(from, to)| front.contains(from) && place(*to).is_none() && !front.contains(to));
            let more: Vec<_> = more.map(|(_, to)| to).collect();
            if more.is_empty() {
                break;
            }
            front.extend(more);
        }
        let leads = |from: usize, to: usize| match (place(from), place(to)) {
            (Some(_), None) => !is_stop(to) || said(to).won == Some(true),
            (None, Some(_)) => !is_stop(from) || front.contains(&from),
            _ => true,
        };
        for ((from, to), (_, ticks)) in
            archive.edges.iter().filter(|((from, to), _)| leads(*from as usize, *to as usize))
        {
            on[*from as usize].push((*to, *ticks));
            back[*to as usize].push((*from, *ticks));
        }
        // Whether somebody died a moment ago on the way there.
        let is_late = |i: usize| {
            let node = &archive.cells[i].node;
            let ups = std::iter::successors(Some(node), |node| node.up.as_ref().map(|(up, _)| up));
            let mut ups = ups.take_while(|up| up.ticks + 240 > node.ticks);
            ups.any(|up| up.seen.said.deaths < node.seen.said.deaths)
        };
        let (mut places, mut into): (HashMap<Place, u32>, Vec<Vec<(u32, u32)>>) = Default::default();
        for ((from, to), (_, ticks)) in &archive.edges {
            let place = |i: u32| Some((archive.cells[i as usize].key.page, place(i as usize)?));
            let (Some(a), Some(b)) = (place(*from), place(*to)) else { continue };
            let (from, to) = (*from as usize, *to as usize);
            if a == b || said(to).deaths > said(from).deaths {
                continue;
            }
            // Whoever dies is soon where the last lamp was, but that is no way.
            let far = (0..3).map(|i| a.1[i].abs_diff(b.1[i])).max().unwrap_or(0);
            if far > 3 && (is_late(from) || is_late(to)) {
                continue;
            }
            let mut number = |place: Place| {
                *places.entry(place).or_insert_with(|| {
                    into.push(Vec::new());
                    into.len() as u32 - 1
                })
            };
            let (a, b) = (number(a), number(b));
            into[b as usize].push((a, *ticks));
        }
        let start: Vec<(usize, f64)> =
            archive.roots.first().and_then(|all| all.first()).map(|i| (*i as usize, 0.)).into_iter().collect();
        let from_start = ways(&on, start.clone(), vec![f64::MAX; count]);
        let won: Vec<(usize, f64)> = (0..count).filter(|i| said(*i).won == Some(true)).map(|i| (i, 0.)).collect();
        // The shortest of each first state.
        let mut ends: Vec<(usize, bool)> = (0..archive.roots.len())
            .filter_map(|root| {
                won.iter()
                    .filter(|(i, _)| archive.cells[*i].node.root == root)
                    .min_by_key(|(i, _)| archive.cells[*i].node.ticks)
            })
            .map(|(i, _)| (*i, true))
            .collect();
        let mut left = ways(&back, won, vec![f64::MAX; count]);
        let mut far = start.first().map(|(i, _)| left[*i]).filter(|ticks| *ticks < f64::MAX);
        let is_won = far.is_some();
        if !is_won {
            let come = |i: usize| said(i).progress.or(said(i).score).filter(|_| from_start[i] < f64::MAX);
            let best = (0..count).filter_map(come).reduce(f64::max);
            let after = left.iter().copied().filter(|ticks| *ticks < f64::MAX).fold(0., f64::max) + UNKNOWN;
            // Where nothing counts yet, the place with the longest way to it is as good a goal as any, and among those
            // that count the same too: a level that has only begun goes on there.
            let is_place = |i: &usize| {
                let cell = &archive.cells[*i];
                let inside = cell.node.seen.place.is_some_and(|at| !archive.grid.is_outside(at));
                cell.key.place.is_some() && inside && from_start[*i] < f64::MAX && said(*i).lost != Some(true)
            };
            let all = (0..count).filter(|i| best.is_none() || come(*i) == best);
            let farthest = all.clone().filter(is_place).max_by(|a, b| from_start[*a].total_cmp(&from_start[*b]));
            let goals: Vec<usize> = if farthest.is_some() {
                farthest.into_iter().collect()
            } else {
                all.filter(|_| best.is_some()).collect()
            };
            far = goals.iter().map(|i| from_start[*i]).reduce(f64::min);
            ends.extend(
                goals.iter().copied().min_by(|a, b| from_start[*a].total_cmp(&from_start[*b])).map(|i| (i, false)),
            );
            left = ways(&back, goals.into_iter().map(|i| (i, after)).collect(), left);
        }
        // Nobody needs what somebody has left behind who has won, or was in the next level a moment later.
        let mut left_there: HashMap<Id, u32> = HashMap::default();
        let mut passed: HashMap<u64, Vec<Vec<(Id, Code)>>> = HashMap::default();
        for cell in &archive.cells {
            let (node, seen) = (&cell.node, &cell.node.seen);
            let last = node.up.as_ref().map(|(up, _)| &up.seen).filter(|last| {
                last.level != seen.level && last.said.deaths == seen.said.deaths && last.place.is_some()
            });
            let won = Some(seen).filter(|seen| seen.said.won == Some(true));
            if let Some(from) = last.or(node.up.as_ref().map(|(up, _)| &up.seen).filter(|_| won.is_some())) {
                passed.entry(archive.grid.key(from).page).or_default().push(archive.grid.told(from));
            }
            for thing in won.or(last).into_iter().flat_map(|seen| seen.things.iter()) {
                *left_there.entry(fact(*thing)).or_default() += 1;
            }
        }
        let spare = left_there.into_iter().filter(|(_, count)| *count > 1).map(|(thing, _)| thing).collect();
        let grid = archive.grid.clone();
        let mut worth = Self { grid, pace, far, is_won, places, into, spare, passed, ..Self::default() };
        worth.telling = archive.facts.iter().map(|fact| 1. / (1. + f64::from(fact.changes) / 50.)).collect();
        for (i, cell) in archive.cells.iter().enumerate().filter(|(i, _)| left[*i] < f64::MAX) {
            let number = worth.all.len() as u32;
            let next = on[i].iter().filter(|(to, _)| left[*to as usize] < left[i]).filter_map(|(to, _)| {
                let node = &archive.cells[*to as usize].node;
                Some((left[*to as usize], node.seen.place, node.up.as_ref()?.1.last()?.clone()))
            });
            let mut next: Vec<_> = next.collect();
            next.sort_by(|a, b| a.0.total_cmp(&b.0));
            next.truncate(4);
            worth.most = worth.most.max(left[i]);
            worth.has_places |= cell.key.place.is_some();
            worth.exact.insert(cell.key, number);
            worth.beside.entry((cell.key.page, cell.key.place)).or_default().push(number);
            let seen = &cell.node.seen;
            worth.all.push(Spot {
                left: left[i],
                at: seen.place,
                facts: archive.grid.told(seen),
                progress: seen.said.progress,
                on: next,
            });
        }
        let ends = ends.into_iter().map(|(end, won)| (archive.cells[end].node.clone(), won)).collect();
        (worth, ends)
    }

    /// Go the best ways once more and look around on them, so that everybody knows them as well as if they had been
    /// there. Those who win come first, because the others may go on where one of those begins.
    pub fn learn<G: Game>(&mut self, bot: &mut Explorer<G>, ends: &Ends<G>, until: Instant) {
        for (end, won) in ends {
            let Some(mut way) = self.walk(bot, end, until) else { continue };
            let Some(last) = way.last() else { continue };
            let most = self.ways.iter().filter_map(|way| Some(way.points.first()?.left)).fold(0., f64::max);
            let (mut after, mut wins) = (if *won { 0. } else { most + UNKNOWN }, *won);
            if let (false, Some((_, left, _))) =
                (won, self.along_from(last.at, last.page, (&last.facts, &last.there), last.progress, &Given::default()))
            {
                (after, wins) = (left, true);
            }
            for point in way.iter_mut().rev() {
                after += f64::from(point.next.iter().map(|one| one.ticks).sum::<u32>());
                point.left = after;
            }
            self.most = self.most.max(after);
            let way = self.tasks(way);
            if let (0, Some(first)) = (end.root, way.points.first()) {
                (self.far, self.is_won) = (Some(first.left), wins);
                self.whole = first.left + DONE * way.tasks.len() as f64;
            }
            self.ways.push(way);
        }
    }

    /// Whether things that somebody took on the way are tasks.
    pub fn has_things(&self) -> bool {
        let is_thing = |task: &Task| task.gone.iter().any(|(id, _)| *id >= 1 << 31);
        self.is_won && self.ways.iter().any(|way| way.tasks.iter().any(is_thing))
    }
    /// The same for somebody who takes nothing on the way that is not in it. If the game is won so, nothing has to be.
    pub fn blind(&self) -> Self {
        let mut blind = Self { blind: true, ..self.clone() };
        blind.look_again();
        blind
    }
    /// Nobody needs these things, since somebody has won without them.
    pub fn leave(&mut self, things: impl IntoIterator<Item = Id>) {
        self.spare.extend(things);
        self.look_again();
    }
    fn look_again(&mut self) {
        for i in 0..self.ways.len() {
            let mut points = std::mem::take(&mut self.ways[i].points);
            let keeps = |id: &Id| *id < 1 << 31 || !self.blind && !self.spare.contains(id);
            points.iter_mut().for_each(|point| point.there.retain(|(id, _)| keeps(id)));
            let way = self.tasks(points);
            if let Some(first) = way.points.first().filter(|first| Some(first.left) == self.far) {
                self.whole = first.left + DONE * way.tasks.len() as f64;
            }
            self.ways[i] = way;
        }
    }

    /// The facts of a state, and the things in it that matter for the end, as facts too. Sorted.
    fn there(&self, seen: &Seen) -> Vec<(Id, Code)> {
        let mut all = self.grid.told(seen);
        let things =
            seen.things.iter().map(|thing| fact(*thing)).filter(|fact| !self.blind && !self.spare.contains(fact));
        all.extend(things.map(|fact| (fact, 1)));
        all.sort_unstable();
        all
    }

    /// Ticks from every place to the one of this point.
    fn far(&self, to: &Point) -> Vec<f64> {
        let place = self.grid.place(to.at).and_then(|place| self.places.get(&(to.page, place)));
        ways(&self.into, place.map(|i| (*i as usize, 0.)).into_iter().collect(), vec![f64::MAX; self.into.len()])
    }

    /// What was done for good on this way.
    fn tasks(&self, points: Vec<Point>) -> Way {
        let (Some(first), Some(last)) = (points.first(), points.last()) else { return Way::default() };
        // The points between which each fact was there the last time, and how often each has changed.
        let mut there: HashMap<(Id, Code), (usize, usize)> = HashMap::default();
        let mut changes: HashMap<Id, u32> = HashMap::default();
        for (i, point) in points.iter().enumerate() {
            for fact in &point.there {
                let entry = there.entry(*fact).or_insert((i, i));
                if entry.1 + 1 < i || entry.0 == i && i > 0 {
                    *changes.entry(fact.0).or_default() += 1;
                    entry.0 = i;
                }
                entry.1 = i;
            }
        }
        let mut all: std::collections::BTreeMap<usize, (Vec<_>, Vec<_>)> = Default::default();
        let mut keys = Vec::new();
        let has = |point: &Point, fact| point.there.binary_search(fact).is_ok();
        for (fact, (from, to)) in &there {
            // What goes on and off all the time is nobody's task.
            if changes.get(&fact.0).is_some_and(|count| *count > 3) {
                continue;
            }
            match (has(first, fact), has(last, fact)) {
                (true, false) => all.entry(to + 1).or_default().0.push(*fact),
                (false, true) => all.entry(*from).or_default().1.push(*fact),
                (false, false) if fact.0 < 1 << 31 => keys.push((*from, to + 1, *fact)),
                _ => {}
            }
        }
        // Nor what others came on without.
        for (at, (gone, new)) in &mut all {
            let Some(others) = points.get(*at).and_then(|point| self.passed.get(&point.page)) else { continue };
            let count = |fact: &(Id, Code)| others.iter().filter(|facts| facts.binary_search(fact).is_ok()).count();
            gone.retain(|fact| count(fact) < 2);
            new.retain(|fact| fact.0 >= 1 << 31 || others.len() - count(fact) < 2);
        }
        all.retain(|_, (gone, new)| !gone.is_empty() || !new.is_empty());
        let step = all.len().div_ceil(TASKS).max(1);
        let tasks = all.into_iter().step_by(step);
        let far = |at: usize| self.far(&points[at]);
        let mut tasks: Vec<Task> =
            tasks.map(|(at, (gone, new))| Task { at, gone, new, used: None, far: far(at) }).collect();
        // What came and went again matters when something else was done with it, and not when only the level was over.
        keys.sort_unstable();
        keys.retain(|(_, to, _)| points.get(*to).is_some_and(|point| point.page == points[to - 1].page));
        keys.retain(|(from, to, _)| to - from > 4 && tasks.iter().any(|task| near(task.at, *to)));
        for (at, used, fact) in keys.into_iter().take(TASKS / 4) {
            tasks.push(Task { at, gone: Vec::new(), new: vec![fact], used: Some(used), far: far(at) });
        }
        tasks.sort_by_key(|task| task.at);
        Way { tasks, end: self.far(last), points }
    }

    /// The points of a way, without its loops: whoever dies and begins again has gained nothing.
    fn walk<G: Game>(&self, bot: &mut Explorer<G>, end: &Node<G>, until: Instant) -> Option<Vec<Point>> {
        bot.runner.back_to(&*super::checks::first(bot.shared, end.root)?);
        let (mut points, mut keys): (Vec<Point>, Vec<Key>) = Default::default();
        let mut look = |bot: &mut Explorer<G>, next: Option<Move>| {
            let seen = bot.look_well().ok()?;
            let key = self.grid.key(&seen);
            match (seen.place.filter(|_| key.place.is_some()), points.last_mut()) {
                (Some(at), _) => {
                    let facts = self.grid.told(&seen);
                    let progress = seen.said.progress;
                    let there = self.there(&seen);
                    points.push(Point { left: 0., at, page: key.page, facts, there, progress, next: Vec::new() });
                    points.last_mut()?.next.extend(next);
                    keys.push(key);
                }
                // Through a menu it goes on from the place before.
                (None, Some(last)) => last.next.extend(next),
                _ => {}
            }
            Some(())
        };
        for one in end.moves() {
            let mut left = one.ticks;
            let mut part = one;
            while left > 0 {
                part.ticks = left.min(STRIDE);
                left -= part.ticks;
                look(bot, Some(part.clone()))?;
                if bot.runner.play(&part).broken.is_some() || Instant::now() > until {
                    return None;
                }
                part = part.after();
            }
        }
        look(bot, None)?;
        let last: HashMap<Key, usize> = keys.iter().enumerate().map(|(i, key)| (*key, i)).collect();
        let mut points: Vec<Option<Point>> = points.into_iter().map(Some).collect();
        let (mut way, mut i) = (Vec::new(), 0);
        while let Some(key) = keys.get(i) {
            let then = last[key];
            way.extend(points[then].take());
            i = then + 1;
        }
        Some(way)
    }

    /// How much two situations differ, in ticks. Lamps that burn in one and not in the other make a difference, and
    /// progress makes a great one.
    fn other(
        &self,
        (facts, progress): (&[(Id, Code)], Option<f64>),
        (others, other): (&[(Id, Code)], Option<f64>),
    ) -> f64 {
        let missing = |all: &[(Id, Code)], from: &[(Id, Code)]| -> f64 {
            let missing = all.iter().filter(|fact| from.binary_search(fact).is_err());
            missing.map(|(id, _)| self.telling.get(*id as usize).copied().unwrap_or(1.)).sum()
        };
        60. * (missing(facts, others) + missing(others, facts)) + if progress == other { 0. } else { 1000. }
    }

    /// The way that is best from here to the end, how long it is, and how far from here it goes by.
    fn along(&self, seen: &Seen, given: &Given) -> Option<(&[Point], f64, f64)> {
        let key = self.grid.key(seen);
        key.place?;
        self.along_from(seen.place?, key.page, (&self.grid.told(seen), &self.there(seen)), seen.said.progress, given)
    }
    fn along_from(
        &self,
        at: Vec3,
        page: u64,
        (facts, there): (&[(Id, Code)], &[(Id, Code)]),
        progress: Option<f64>,
        given: &Given,
    ) -> Option<(&[Point], f64, f64)> {
        let mut best: Option<(&[Point], f64, f64)> = None;
        for way in &self.ways {
            let open = way.open(there, given);
            let next = open.first();
            let rest = next.map(|next| self.rest(way, &open) - way.points[next.at].left);
            // Whoever has missed something does not go on from here.
            let until = next.map_or(way.points.len(), |next| next.at);
            for (i, point) in way.points[..until].iter().enumerate().filter(|(_, point)| point.page == page) {
                let far = at.distance_to(point.at);
                let left = point.left + rest.unwrap_or(0.) + 2.5 * far * self.pace;
                // The rest only makes it worse.
                if far > 3. * self.grid.size || best.is_some_and(|(_, least, _)| left >= least) {
                    continue;
                }
                let behind = progress.zip(point.progress).is_some_and(|(own, point)| own < point);
                let progress = if behind { progress } else { point.progress };
                let left = left + self.other((facts, progress), (&point.facts, point.progress));
                if best.is_none_or(|(_, least, _)| left < least) {
                    best = Some((&way.points[i..], left, far));
                }
            }
        }
        best
    }

    /// Ticks from the first of these tasks to the end.
    fn rest(&self, way: &Way, open: &[&Task]) -> f64 {
        let points = &way.points;
        let place =
            |at: usize| self.places.get(&(points[at].page, self.grid.place(points[at].at)?)).map(|i| *i as usize);
        // Along the way, or straight on if everything between is done.
        let mut all = 0.;
        for two in open.windows(2) {
            let straight = place(two[0].at).and_then(|i| two[1].far.get(i)).copied().unwrap_or(f64::MAX);
            all += straight.min(points[two[0].at].left - points[two[1].at].left);
        }
        let Some(last) = open.last() else { return 0. };
        all += DONE * open.len() as f64;
        let after = points.last().map_or(0., |last| last.left);
        let straight = place(last.at).and_then(|i| way.end.get(i)).copied().unwrap_or(f64::MAX);
        all + (after + straight).min(points[last.at].left)
    }

    /// The same for somebody who is beside all ways or has missed something: over the places that somebody knows, to the
    /// next task and from there on.
    fn back(&self, seen: &Seen, given: &Given) -> Option<f64> {
        let (at, key) = (seen.place?, self.grid.key(seen));
        let [x, y, z] = key.place?;
        let there = self.there(seen);
        let mut best: Option<f64> = None;
        for way in &self.ways {
            // One that begins in the next level says nothing about the key for this one.
            if !way.points.iter().any(|point| point.page == key.page) {
                continue;
            }
            let open = way.open(&there, given);
            let (far, rest) = match open.first() {
                Some(next) => (&next.far, self.rest(way, &open)),
                None => (&way.end, way.points.last().map_or(0., |last| last.left)),
            };
            for (dx, dy, dz) in around() {
                let place = [x.saturating_add(dx), y.saturating_add(dy), z.saturating_add(dz)];
                let Some(left) = self.places.get(&(key.page, place)).and_then(|i| far.get(*i as usize)) else {
                    continue;
                };
                // The way from here to the middle of that place, so that it goes on evenly.
                let middle = |i: i32| ((f64::from(i) + 0.5) * self.grid.size) as f32;
                let to = Vec3::new(middle(place[0]), middle(place[1]), middle(place[2]));
                let left = left + rest + at.distance_to(to) * self.pace;
                if left < f64::MAX / 2. && best.is_none_or(|least| left < least) {
                    best = Some(left);
                }
            }
        }
        best
    }

    /// The situation that is most like this one, and what it costs that it is another one.
    fn like(&self, seen: &Seen) -> Option<(&Spot, f64)> {
        let key = self.grid.key(seen);
        if let Some(known) = self.exact.get(&key) {
            return Some((&self.all[*known as usize], 0.));
        }
        let facts = self.grid.told(seen);
        let other = |spot: &Spot| {
            let way = seen.place.zip(spot.at).map_or(0., |(a, b)| a.distance_to(b) * self.pace);
            way + self.other((&facts, seen.said.progress), (&spot.facts, spot.progress))
        };
        let near: Vec<Option<[i32; 3]>> = match key.place {
            None => vec![None],
            // Maybe nobody was here, but right beside.
            Some([x, y, z]) => around()
                .map(|(dx, dy, dz)| Some([x.saturating_add(dx), y.saturating_add(dy), z.saturating_add(dz)]))
                .collect(),
        };
        let all = near.iter().filter_map(|place| self.beside.get(&(key.page, *place))).flatten();
        let all = all.map(|i| &self.all[*i as usize]).map(|spot| (spot, other(spot)));
        all.min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.left.total_cmp(&b.0.left)))
    }
    /// Ticks to the end from here, about. `None` if nobody knows a way from here.
    fn left(&self, seen: &Seen, given: &Given) -> Option<f64> {
        // Between two places nobody knows it as well as on a way.
        let back = self.back(seen, given).map(|left| left + 60.);
        match (self.along(seen, given), back) {
            // Beside a way there can be a wall or a ledge between, and only the places know the way around that.
            (Some((_, left, far)), Some(back)) if back > left => {
                return Some(left + (back - left) * (far / self.grid.size).min(1.));
            }
            (Some((_, left, _)), None) => return Some(left),
            (_, Some(back)) => return Some(back),
            _ => {}
        }
        let way = |to: Option<Vec3>| seen.place.zip(to).map_or(0., |(at, to)| at.distance_to(to) * self.pace);
        let (spot, other) = self.like(seen)?;
        let more = 100. + other.min(400.) * 0.1;
        let on = spot.on.iter().map(|(left, there, _)| left + way(*there)).fold(f64::MAX, f64::min);
        Some(on.min(spot.left + way(spot.at)) + more)
    }
    /// What somebody would do next, as the facts of that. `None` if that is to come to the next level, which nobody can
    /// leave out.
    fn next(&self, seen: &Seen, given: &Given) -> Option<Vec<(Id, Code)>> {
        let there = self.there(seen);
        let page = self.grid.key(seen).page;
        let ways = self.ways.iter().filter(|way| way.points.iter().any(|point| point.page == page));
        let mut next = ways.filter_map(|way| Some((way, *way.open(&there, given).first()?)));
        let (way, next) = next.next()?;
        let is_door = next.at > 0 && way.points[next.at].page != way.points[next.at - 1].page;
        if is_door {
            return None;
        }
        Some(next.gone.iter().chain(&next.new).copied().collect())
    }
    /// What the explorers did here to come on.
    fn hints(&self, seen: &Seen, given: &Given) -> impl Iterator<Item = &Move> {
        let along = self.along(seen, given).and_then(|(way, ..)| way.first()?.next.first());
        along.into_iter().chain(self.like(seen).into_iter().flat_map(|(spot, _)| spot.on.iter().map(|(.., one)| one)))
    }
}

/// A place and those beside it.
fn around() -> impl Iterator<Item = (i32, i32, i32)> {
    (-1..=1).flat_map(|dx| (-1..=1).flat_map(move |dy| (-1..=1).map(move |dz| (dx, dy, dz))))
}

/// The first so many ticks of these moves, and the rest.
pub fn split(all: &[Move], ticks: u32) -> (Vec<Move>, Vec<Move>) {
    let (mut first, mut rest, mut left) = (Vec::new(), Vec::new(), ticks);
    for one in all {
        let now = one.ticks.min(left);
        left -= now;
        first.extend((now > 0).then(|| Move { ticks: now, ..one.clone() }));
        if now < one.ticks {
            let after = if now > 0 { one.after() } else { one.clone() };
            rest.push(Move { ticks: one.ticks - now, ..after });
        }
    }
    (first, rest)
}

/// What was done on a known way from this point on, for about so many ticks.
fn go_on(way: &[Point], ticks: u32) -> Vec<Move> {
    let mut left = ticks;
    let mut all = Vec::new();
    for one in way.iter().flat_map(|point| &point.next) {
        if left == 0 || one.act.is_some() {
            break;
        }
        let ticks = one.ticks.min(left);
        left -= ticks;
        all.push(Move { ticks, ..one.clone() });
    }
    all
}

/// How somebody walks: which keys lead where, as the last tries have shown it.
#[derive(Default)]
struct Walk {
    /// How much nearer the best try has brought it in one tick.
    fast: f64,
    /// Axes, and the way that they led to.
    ways: Vec<(Vec<(Name, f64)>, Vec3)>,
    /// Where and when somebody has decided the last time.
    last: Option<(Vec3, u64)>,
    /// What the plan wanted to be pressed then.
    press: Vec<String>,
}
impl Walk {
    fn learn(&mut self, one: &Move, way: Vec3) {
        if one.axes.is_empty() {
            return;
        }
        self.ways.retain(|(axes, _)| *axes != one.axes);
        self.ways.push((one.axes.clone(), way));
    }
    /// Whether what the hands do brings it about as near as anything could, and it is not there yet.
    fn goes_well(&mut self, at: Option<Vec3>, goal: Vec3, tick: u64) -> bool {
        let last = std::mem::replace(&mut self.last, at.map(|at| (at, tick)));
        let (Some((before, since)), Some(at)) = (last, at) else { return false };
        let (ticks, left) = (tick.saturating_sub(since) as f64, at.distance_to(goal));
        let gain = before.distance_to(goal) - left;
        self.fast > 0. && ticks > 0. && gain >= self.fast * 0.8 * ticks && left > self.fast * ticks * 1.5
    }
    /// The axes that lead there most directly.
    fn towards(&self, way: Vec3) -> Option<Vec<(Name, f64)>> {
        let near = |to: &Vec3| to.dot(way) / to.length().max(1e-3) / way.length().max(1e-3);
        let best = self.ways.iter().max_by(|a, b| near(&a.1).total_cmp(&near(&b.1)))?;
        (near(&best.1) > 0.5).then(|| best.0.clone())
    }
}

/// Where nobody was, it is so much farther than from everywhere else, in ticks.
const UNKNOWN: f64 = 600.;
/// So many ticks more, only to see whether somebody dies.
const SEEN: u32 = 36;
/// After so many ticks without coming on, somebody tries something else.
const PATIENCE: u32 = 420;
/// After so many ticks without any effect somebody presses a key again.
const IDLE: u32 = 40;
/// What a death costs, in ticks.
const DEATH: f64 = 1500.;

pub struct Play<'a, G: Game> {
    pub worth: &'a Worth,
    pub skill: Skill,
    /// What they did last.
    hands: Move,
    /// It was won and lost before they came.
    over: (bool, bool),
    /// Where this run was already, for a game in which nobody knows the way.
    been: HashMap<(u64, Option<[i32; 3]>), u32>,
    pressed: HashMap<Name, u32>,
    /// What was too hard, or cannot be done from here. The least that was left to do until now, and since how many ticks
    /// it has not become less.
    given: Given,
    least: f64,
    since: u32,
    /// The rest of a learned turn that the hands are in.
    turn: Vec<Move>,
    /// Keys that load a level, and then also those that open a page. Nobody tries those in the head.
    slow: Vec<String>,
    knows_pages: bool,
    /// Axes that lead nowhere, once somebody has asked: they turn the view up and down, or aim.
    views: Option<Vec<String>>,
    /// For somebody who has a place to go to.
    walk: Walk,
    /// For so many ticks nothing has come of what the hands do.
    idle: u32,
    planned: bool,
    /// The game has gone on already, up to where the hands follow what was decided the last time.
    is_there: bool,
    last: Seen,
    kind: std::marker::PhantomData<G>,
}

impl<'a, G: Game> Play<'a, G> {
    pub fn new(worth: &'a Worth, skill: Skill, seen: &Seen) -> Self {
        let (been, pressed, slow, knows_pages, walk, idle, planned, is_there, given, since, turn, kind) =
            Default::default();
        let (hands, over, views) = Default::default();
        Self {
            worth,
            skill,
            hands,
            over,
            views,
            been,
            pressed,
            slow,
            knows_pages,
            walk,
            idle,
            planned,
            is_there,
            given,
            since,
            turn,
            least: f64::MAX,
            last: seen.clone(),
            kind,
        }
    }

    /// One game from its start to its end, or to the last tick that is allowed.
    pub fn run(
        explorer: &mut Explorer<G>,
        worth: &'a Worth,
        (number, skill): (usize, Skill),
        start: &Moment<G>,
        limit: u32,
        until: Instant,
    ) -> Result<Run> {
        explorer.runner.back_to(start);
        let seen = explorer.look_well()?;
        Self::sit(explorer, worth, skill, &seen).go(explorer, number, limit, Some(until))
    }

    /// Somebody who begins to play in the state that is seen.
    pub fn sit(explorer: &Explorer<G>, worth: &'a Worth, skill: Skill, seen: &Seen) -> Self {
        let slow = explorer.shared.keys.lock().map(|keys| keys.slow()).unwrap_or_default();
        Self { slow, ..Self::new(worth, skill, seen) }
    }
    /// They go on in a game that somebody else has begun, and know what they have learned. The keys are up. Where it is won
    /// or lost already they have something else to do there.
    pub fn again(&mut self, seen: Seen) -> &mut Self {
        self.over = (seen.said.won == Some(true), seen.said.lost == Some(true));
        self.last = seen;
        self.turn.clear();
        self
    }

    /// Play on from the present state, up to the end or for so many ticks.
    pub fn go(&mut self, explorer: &mut Explorer<G>, number: usize, limit: u32, until: Option<Instant>) -> Result<Run> {
        let (skill, worth) = (self.skill, self.worth);
        let play = self;
        let mut run = Run { skill: number, seed: explorer.runner.host.session.seed, ..Run::default() };
        let first = play.last.said.deaths.unwrap_or(0);
        let mut trail = 0;
        let mut level = explorer.shared.level(explorer.runner.game(), 1);
        while run.ticks < limit {
            if until.is_some_and(|until| Instant::now() > until) {
                run.cut = true;
                break;
            }
            let (before, began) = (play.last.place, run.ticks);
            // The hands are still busy with what was decided before.
            let off = explorer.policy.random.whole(0, i64::from(skill.unsure) * 2) as u32;
            let delay = (skill.late + off).saturating_sub(skill.unsure);
            let hands = play.hands.clone();
            let mut played = play.meanwhile(&hands, delay);
            // What is tried in the head has an interface of its own. The game that goes on keeps what has the focus there.
            // And what the pointer points to, because looking where to aim moves it.
            let menu = std::mem::take(&mut explorer.runner.host.menu);
            let session = &explorer.runner.host.session;
            let (eye, flat, aimed) = (session.controls.eye, session.controls.flat, session.aimed);
            let next = play.decide(explorer, &hands, delay);
            explorer.runner.host.menu = menu;
            // Unless the time has passed in truth meanwhile, and the camera with it.
            if !play.is_there {
                let session = &mut explorer.runner.host.session;
                (session.controls.eye, session.controls.flat, session.aimed) = (eye, flat, aimed);
            }
            let mut next = next?;
            let mistake = explorer.policy.random.chance(skill.mistakes);
            if mistake {
                next = play.other(&play.last, &hands, &mut explorer.policy.random);
                play.turn.clear();
            }
            if next.act.is_some() {
                played.clear();
            }
            let waits = played.len();
            next.ticks = next.ticks.max(1);
            if play.turn.is_empty() {
                next.ticks = next.ticks.min(skill.every);
                played.push(next);
            } else {
                let (now, rest) = split(&play.turn, skill.every);
                played.extend(now);
                play.turn = rest;
            }
            let mut ends = false;
            if play.is_there {
                run.ticks += delay;
                explorer.shared.ticks.fetch_add(delay.into(), std::sync::atomic::Ordering::Relaxed);
            }
            let done = if play.is_there { waits } else { 0 };
            for one in &played[done..] {
                let done = explorer.runner.play(one);
                run.ticks += done.ticks;
                explorer.shared.ticks.fetch_add(done.ticks.into(), std::sync::atomic::Ordering::Relaxed);
                ends |= done.broken.is_some() || done.quit;
            }
            run.moves.extend(played.iter().cloned());
            if let Some(mut follower) = explorer.follower.take() {
                if !follower(&played, &explorer.runner, play.planned) {
                    break;
                }
                explorer.follower = Some(follower);
            }
            play.hands = played.pop().unwrap_or_default();
            let now = explorer.look_well()?;
            let deaths = now.said.deaths.unwrap_or(0).saturating_sub(first);
            if deaths > run.died {
                run.died = deaths;
                run.deaths.extend(before.map(|at| (level, at)));
            }
            let key = explorer.grid.key(&now);
            *play.been.entry((key.page, key.place)).or_default() += 1;
            if run.ticks >= trail {
                level = explorer.shared.level(explorer.runner.game(), 1);
                run.trail.extend(now.place.map(|at| (level, at)));
                trail = run.ticks + 30;
            }
            (run.won, run.lost) = (now.said.won == Some(true), now.said.lost == Some(true));
            let goes_on = now.level != play.last.level && now.said.deaths == play.last.said.deaths && !run.lost;
            if run.won || goes_on {
                let there = if run.won { &now.things } else { &play.last.things };
                run.left.extend(there.iter().map(|thing| fact(*thing)));
            }
            run.score = now.said.score;
            // Whoever dies begins again, and has come as far as before all the same.
            run.progress = run.progress.into_iter().chain(now.said.progress).reduce(f64::max);
            run.values = now.said.values.clone().into_iter().collect();
            if let (Some(far), true) = (worth.far.map(|far| far.max(worth.whole)).filter(|far| *far > 0.), worth.is_won)
            {
                // A menu is no part of the way, but some games are nothing else.
                let counts = now.place.is_some() || !worth.has_places;
                let left =
                    if run.won { Some(0.) } else { counts.then(|| worth.left(&now, &Given::default())).flatten() };
                let come = left.map_or(0., |left| (1. - left / far).clamp(0., 1.));
                run.way = Some(run.way.unwrap_or(0.).max(come));
            }
            let far = now.place.zip(play.last.place).map_or(0., |(a, b)| a.distance_to(b));
            play.idle = if far > 0.05 || now.said != play.last.said { 0 } else { play.idle + run.ticks - began };
            let is_new = now.level != play.last.level || now.said.deaths != play.last.said.deaths;
            play.last = now;
            play.go_on(is_new, run.ticks - began, &mut explorer.policy.random);
            if run.lost {
                let new = run.deaths.is_empty();
                run.deaths.extend(before.filter(|_| new).map(|at| (level, at)));
                run.died = run.died.max(1);
            }
            if run.won && !play.over.0 || run.lost && !play.over.1 || ends {
                break;
            }
        }
        run.planned = play.planned;
        Ok(run)
    }

    /// Nobody tries the same for ever: what does not work is left for later. And what was left before is taken up again
    /// half of the time, since the door that does not open may need the key that was too high.
    fn go_on(&mut self, is_new: bool, ticks: u32, random: &mut Random) {
        let left = self.worth.left(&self.last, &self.given).unwrap_or(f64::MAX);
        if is_new {
            self.turn.clear();
        }
        if is_new || left < self.least - 30. {
            (self.least, self.since) = (left, 0);
            return;
        }
        self.since += ticks;
        if self.since > PATIENCE {
            let next = self.worth.next(&self.last, &self.given);
            if next.is_none() || random.chance(0.5) {
                self.given.clear();
            }
            self.given.extend(next.into_iter().flatten());
            (self.least, self.since) = (f64::MAX, 0);
        }
    }

    /// What the hands do until they follow what is decided now.
    fn meanwhile(&self, hands: &Move, ticks: u32) -> Vec<Move> {
        let (mut all, _) = split(&self.turn, ticks);
        let left = ticks - all.iter().map(|one| one.ticks).sum::<u32>();
        let last = all.last().unwrap_or(hands).after();
        all.extend((left > 0).then_some(Move { ticks: left, ..last }));
        all
    }

    /// How good a state is. Less is better.
    fn value(&self, explorer: &Explorer<G>, seen: &Seen, goal: Option<Vec3>, before: &Seen) -> f64 {
        let said = &seen.said;
        if said.won == Some(true) {
            return -1e6;
        }
        let died = said.deaths.unwrap_or(0).saturating_sub(before.said.deaths.unwrap_or(0));
        let mut value = f64::from(died) * DEATH + if said.lost == Some(true) { 1e5 } else { 0. };
        let gain = |now: Option<f64>, old: Option<f64>| now.zip(old).map_or(0., |(now, old)| now - old);
        if let Some(goal) = goal {
            let pace = if self.worth.pace > 0. { self.worth.pace } else { 10. };
            return value + seen.place.map_or(1e4, |at| at.distance_to(goal) * pace);
        }
        // Whoever does not come on tries something else after a while.
        let key = explorer.grid.key(seen);
        match (explorer.grid.key(before).place, key.place) {
            // A pause only puts off what comes.
            (Some(_), None) => value += 2. * DEATH,
            // And it begins with leaving the menus.
            (None, Some(_)) => value -= 1e4,
            _ => {}
        }
        let been = self.been.get(&(key.page, key.place)).copied().unwrap_or(0);
        if let Some(left) = self.worth.left(seen, &self.given) {
            return value + left + f64::from(been).min(400.) * 2. - gain(said.score, before.said.score).min(3.) * 8.;
        }
        // Nobody knows how it is won from here: go where nobody was, and take what counts.
        value += self.worth.most + UNKNOWN;
        let far = seen.place.zip(before.place).map_or(0., |(a, b)| a.distance_to(b) * self.worth.pace);
        value += f64::from(been).min(20.) * 12. - far.min(40.);
        value - gain(said.score, before.said.score) * 60. - gain(said.progress, before.said.progress) * 2000.
    }

    fn decide(&mut self, explorer: &mut Explorer<G>, hands: &Move, delay: u32) -> Result<Move> {
        if explorer.pages.is_none() && !is_menu(&self.last) && !self.last.heard.actions.is_empty() {
            explorer.pages = Some(self.pages(explorer));
        }
        if let Some(pages) = explorer.pages.as_ref().filter(|_| !self.knows_pages) {
            self.slow.extend(pages.iter().cloned());
            self.knows_pages = true;
        }
        let mut way = plan(explorer.runner.game(), self.last.place, &mut explorer.policy.random);
        self.planned |= !way.is_empty();
        // Only somebody who gets on can tell which axes have a part in it.
        if way.go.is_some() && self.views.is_none() && self.walk.fast > 0. {
            self.views = Some(self.views(explorer));
        }
        self.is_there = false;
        if way.says_how() {
            // The hands follow later, and everybody thinks of where they are then: whoever runs to an edge jumps there.
            let from = explorer.runner.moment();
            let late = self.skill.late.max(1);
            let (soon, rest) = split(&self.meanwhile(hands, late.max(delay)), late.min(delay));
            let goes_on = |done: Played| done.broken.is_none() && !done.quit;
            let mut goes = goes_on(explorer.runner.play_all(&soon));
            // Where the hands follow in truth, which can be earlier or later than one thinks.
            let mut there = None;
            if delay < late {
                there = Some(explorer.runner.moment());
                goes &= goes_on(explorer.runner.play_all(&rest));
            }
            if goes {
                let at = explorer.glance().place;
                let then = plan(explorer.runner.game(), at, &mut explorer.policy.random);
                way = if then.says_how() { then } else { way };
            }
            // Nothing is played twice for somebody who looks at nothing before the hands follow.
            self.is_there = goes && way.is_exact() && !way.wait && way.aim.is_none() && delay > 0;
            if self.is_there {
                match there {
                    Some(there) => explorer.runner.back_to(&there),
                    None => self.is_there = goes_on(explorer.runner.play_all(&rest)),
                }
            }
            if !self.is_there {
                explorer.runner.back_to(&from);
            }
        }
        self.decide_with(explorer, hands, &way)
    }

    /// What somebody does who only looks around, but knows the plan of the game. `None` if that has none here.
    pub fn follow(&mut self, explorer: &mut Explorer<G>, seen: &Seen, hands: Option<&Move>) -> Option<Move> {
        let plan = plan(explorer.runner.game(), seen.place, &mut explorer.policy.random);
        if plan.is_empty() {
            return None;
        }
        self.last = seen.clone();
        let own = Move::default();
        self.decide_with(explorer, hands.unwrap_or(&own), &plan).ok()
    }

    fn decide_with(&mut self, explorer: &mut Explorer<G>, hands: &Move, plan: &Plan) -> Result<Move> {
        let seen = self.last.clone();
        let from = explorer.runner.moment();
        if !plan.is_empty() && plan.go.is_none() {
            self.turn.clear();
        }
        if let Some(widget) = &plan.click {
            return Ok(Move::click(&widget.as_str().into(), self.skill.every));
        }
        let aim = plan.aim.and_then(|at| aimed(explorer, at, self.skill.aim));
        if plan.is_exact() || plan.says_how() {
            let one = with(Move::wait(self.skill.every), plan, aim);
            // Whoever holds a key and sees that nothing comes of it lets go, and presses it again.
            if self.idle >= IDLE && !one.held.is_empty() && !plan.wait {
                self.idle = 0;
                return Ok(Move { held: Vec::new(), ticks: 2, ..one });
            }
            return Ok(one);
        }
        // What the plan wants no more is let go.
        let press = std::mem::replace(&mut self.walk.press, plan.press.clone());
        let mut free = hands.after();
        free.held
            .retain(|name| !press.iter().any(|own| **own == **name) || plan.press.iter().any(|own| **own == **name));
        if let Some(goal) = plan.go
            && self.walk.goes_well(seen.place, goal, explorer.runner.tick())
        {
            return Ok(self.level(with(Move { ticks: self.skill.every, ..free }, plan, aim), plan));
        }
        // To walk to a place needs no thinking.
        let (count, ahead) = if plan.go.is_some() { (6, 16) } else { (usize::MAX, self.skill.ahead) };
        let mut tries = if is_menu(&seen) && plan.go.is_none() {
            self.buttons(&seen, &mut explorer.policy.random)
        } else {
            self.moves(explorer, &seen, &free, plan.go.is_none())
        };
        if let Some((goal, at)) = plan.go.zip(seen.place)
            && let Some(known) = self.walk.towards(goal - at)
        {
            tries.insert(0, Move { ticks: self.skill.every, axes: known, ..free.clone() });
        }
        // What is tried in the head: whole turns of somebody who has come on from here, and each of these for a while.
        let mut turns: Vec<Vec<Move>> = Vec::new();
        let mut enough = f64::MIN;
        if let Some((way, ..)) = self.worth.along(&seen, &self.given).filter(|_| plan.go.is_none()) {
            // Whoever is in the middle of a turn goes on with it. And not everybody stands exactly where that one stood,
            // so it begins a little earlier or later too.
            turns.push(split(&self.turn, self.skill.late).1);
            turns.extend((0..self.skill.learned.min(way.len())).map(|skipped| go_on(&way[skipped..], 3 * ahead)));
            turns.retain(|turn| turn.iter().map(|one| one.ticks).sum::<u32>() > self.skill.every);
            for one in turns.iter_mut().flatten() {
                *one = with(std::mem::take(one), plan, aim);
            }
            enough = self.worth.left(&seen, &self.given).map_or(f64::MIN, |left| left - f64::from(ahead) * 0.8);
        }
        let mut heads: Vec<Vec<Move>> = turns.iter().map(|turn| split(turn, ahead + SEEN / 2).0).collect();
        let learned = heads.len();
        for (i, one) in tries.drain(..).take(count).enumerate() {
            let one = with(one, plan, aim);
            // Half of them go on for as long as somebody looks ahead, and the others let go: onto a lift, and wait there.
            let short = i % 2 == 1 && one.act.is_none();
            let first = if short { self.skill.every } else { ahead.max(one.ticks) };
            let rest = Move::wait(if short { ahead.saturating_sub(first).max(1) } else { 1 });
            heads.push(vec![Move { ticks: first, ..one }, rest]);
        }
        // Until the hands follow they go on as before.
        explorer.runner.play_all(&self.meanwhile(hands, self.skill.late.max(1)));
        let (from, soon) = (Arc::new(from), Arc::new(explorer.runner.moment()));
        let desk = explorer.heads.clone();
        desk.ask(heads.iter().map(|head| Attempt {
            from: if head[0].act.is_some() { from.clone() } else { soon.clone() },
            moves: head.clone(),
            well: plan.go.is_none(),
        }));
        // For somebody who has a place to go to: how far it is, and for how many ticks they look ahead.
        let way = plan.go.zip(seen.place).map(|(goal, at)| (goal, at.distance_to(goal)));
        let long = f64::from(self.skill.late.max(1) + ahead + 1);
        let mut best = 0.;
        let mut ends = Vec::new();
        for (i, head) in heads.iter().enumerate() {
            let Some((after, end)) = desk.answer(explorer, i)? else { continue };
            // The first of two that are as good.
            let value = self.value(explorer, &after, plan.go, &seen) + i as f64 * 0.01;
            ends.push((value, i, end));
            // In the middle of a blow or at a door the hands do nothing, whatever they do.
            let still = |(own, i, _): &(f64, usize, _)| (own - *i as f64 * 0.01 - ends[0].0).abs() < 1e-3;
            if plan.go.is_some() && i == 2 && ends.len() == 3 && after.place == seen.place && ends.iter().all(still) {
                break;
            }
            // It goes as well as it can, so there is no need to think of anything else.
            if i < learned && value < enough {
                break;
            }
            if let (Some((goal, far)), Some(from), Some(to)) = (way, seen.place, after.place) {
                self.walk.learn(&head[0], to - from);
                let fast = (far - to.distance_to(goal)) / long;
                best = f64::max(best, fast);
                // As near as somebody can come. Whoever is hurt on the way thinks of all the others too.
                let lives = after.said.lost != Some(true) && after.said.deaths == seen.said.deaths;
                if lives && self.walk.fast > 0. && fast > self.walk.fast * 0.85 {
                    break;
                }
            }
        }
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        if way.is_some() {
            // What was quick once is not for ever: a slope, mud, a fight.
            self.walk.fast = f64::max(best, self.walk.fast * 0.9);
        }
        let mut best = ends.first().map_or(0, |(_, i, _)| *i);
        // Whoever has learned it does not jump where nobody can land.
        let careful = explorer.policy.random.chance(self.skill.careful);
        if careful && seen.place.is_some() && plan.go.is_none() {
            // A pause saves nobody, it only puts off what comes.
            let worst = ends.first().map_or(0., |(value, ..)| value + DEATH);
            for (_, i, end) in ends.iter().filter(|(value, ..)| *value < worst) {
                let lives =
                    [Move::wait(SEEN), Move { ticks: SEEN, ..heads[*i][heads[*i].len().saturating_sub(2)].after() }]
                        .iter()
                        .any(|then| {
                            explorer.runner.back_to(end);
                            explorer.runner.play(then);
                            let said = ask(explorer.runner.game(), &explorer.shared.rules, None).0;
                            said.lost != Some(true) && said.deaths <= seen.said.deaths
                        });
                if lives {
                    best = *i;
                    break;
                }
            }
        }
        explorer.runner.back_to(&from);
        self.turn = if best < learned { turns.swap_remove(best) } else { Vec::new() };
        let one = heads.swap_remove(best).swap_remove(0);
        if let Some((name, _)) = &one.act {
            *self.pressed.entry(name.clone()).or_default() += 1;
        }
        Ok(self.level(one, plan))
    }

    /// The buttons of a menu. Those that were not pressed in this run come first.
    fn buttons(&self, seen: &Seen, random: &mut Random) -> Vec<Move> {
        let mut all: Vec<&Name> = seen.widgets.iter().map(|one| &one.path).collect();
        all.retain(|path| !super::policy::ends(path));
        random.shuffle(&mut all);
        all.sort_by_key(|path| self.pressed.get(*path).copied().unwrap_or(0));
        let mut tries: Vec<Move> =
            all.into_iter().take(self.skill.tries.max(6)).map(|path| Move::click(path, self.skill.every)).collect();
        tries.push(Move::wait(self.skill.every));
        tries
    }

    /// What the hands could do now: go on, what the explorers did here unless the game has a plan, and some others.
    fn moves(&self, explorer: &mut Explorer<G>, seen: &Seen, hands: &Move, is_own: bool) -> Vec<Move> {
        let mut tries = vec![hands.after()];
        let hints =
            self.worth.hints(seen, &self.given).filter(|hint| is_own && hint.act.is_none()).take(self.skill.tries / 3);
        tries.extend(hints.map(|hint| Move { ticks: self.skill.every, ..hint.clone() }));
        while tries.len() < self.skill.tries {
            let one = self.other(
                seen,
                &tries[explorer.policy.random.whole(0, tries.len() as i64 - 1) as usize],
                &mut explorer.policy.random,
            );
            if !tries.contains(&one) || explorer.policy.random.chance(0.2) {
                tries.push(one);
            }
        }
        if !seen.widgets.is_empty() && explorer.policy.random.chance(0.1) {
            tries.extend(self.buttons(seen, &mut explorer.policy.random).into_iter().take(2));
        }
        tries
    }

    /// Keys that only open a page, such as the pause. Nobody who plays has a use for them, and a world that stands still
    /// looks better than one that strikes. What is wanted of a page a plan says, or whoever has learned it.
    fn pages(&self, explorer: &mut Explorer<G>) -> Vec<String> {
        let from = explorer.runner.moment();
        let keys =
            self.last.heard.actions.iter().filter(|name| !super::policy::ends(name) && !self.slow.contains(name));
        let opens = |name: &&String| {
            explorer.runner.play(&Move { taps: vec![name.as_str().into()], ..Move::wait(12) });
            let is_page = explorer.look().is_ok_and(|now| is_menu(&now));
            explorer.runner.back_to(&from);
            is_page
        };
        keys.filter(opens).cloned().collect()
    }

    /// Axes that turn only the view: they do something, and make no difference to where somebody comes, neither alone nor
    /// with one of the others.
    fn views(&self, explorer: &mut Explorer<G>) -> Vec<String> {
        let axes = &self.last.heard.axes;
        let from = explorer.runner.moment();
        let mut goes = |hands: &[(&String, f64)]| {
            let axes = hands.iter().map(|(name, value)| (name.as_str().into(), *value)).collect();
            explorer.runner.play(&Move { axes, ..Move::wait(30) });
            let end = (explorer.glance().place, explorer.runner.host.session.hash());
            explorer.runner.back_to(&from);
            end
        };
        let mut is_view = |axis: &&String| {
            let mut held = vec![Vec::new()];
            held.extend(axes.iter().filter(|own| own != axis).flat_map(|own| [vec![(own, 1.)], vec![(own, -1.)]]));
            let (mut turns, mut leads) = (false, false);
            for hands in held {
                let without = goes(&hands);
                for value in [1., -1.] {
                    let with = goes(&[&hands[..], &[(*axis, value)]].concat());
                    turns |= with.1 != without.1;
                    leads |= with.0.zip(without.0).is_none_or(|(a, b)| a.distance_to(b) > 1e-3);
                    if leads {
                        return false;
                    }
                }
            }
            turns
        };
        axes.iter().filter(|axis| is_view(axis)).cloned().collect()
    }
    /// Whoever goes to a place does not need those, and would look at the sky all the way.
    fn level(&self, mut one: Move, plan: &Plan) -> Move {
        if let (Some(views), Some(_)) = (&self.views, plan.go) {
            let is_view = |name: &Name| views.iter().any(|own| **own == **name);
            one.axes.retain(|(name, _)| !is_view(name) || plan.push.iter().any(|(own, _)| **own == **name));
        }
        one
    }

    /// Something else than this.
    fn other(&self, seen: &Seen, one: &Move, random: &mut Random) -> Move {
        let mut other = one.after();
        let (axes, keys) = (&seen.heard.axes, &seen.heard.actions);
        if !axes.is_empty() && (keys.is_empty() || random.chance(0.6)) {
            other.axes.clear();
            for axis in axes {
                match random.whole(0, 2) {
                    0 => {}
                    side => other.axes.push((axis.as_str().into(), if side == 1 { 1. } else { -1. })),
                }
            }
        }
        let keys: Vec<&String> =
            keys.iter().filter(|name| !super::policy::ends(name) && !self.slow.contains(name)).collect();
        if random.chance(0.5) {
            other.held.clear();
        }
        if let Some(key) = random.pick(&keys).filter(|_| random.chance(0.6)) {
            let key: Name = key.as_str().into();
            if random.chance(0.6) {
                other.held.retain(|name| *name != key);
                other.taps.push(key);
            } else if !other.held.contains(&key) {
                other.held.push(key);
            }
        }
        other.ticks = self.skill.every;
        other
    }
}

/// What the plan of the game adds to a move.
fn with(mut one: Move, plan: &Plan, aim: Option<Vec2>) -> Move {
    for (axis, value) in &plan.push {
        one.axes.retain(|(name, _)| **name != **axis);
        one.axes.push((axis.as_str().into(), *value));
    }
    for name in &plan.press {
        if !one.held.iter().any(|own| **own == **name) {
            one.held.push(name.as_str().into());
        }
    }
    one.point = aim.or(one.point);
    one
}

/// Where the pointer has to go, in pixels, so that it is on this place, or that the view turns there.
fn aimed<G: Game>(explorer: &mut Explorer<G>, at: Vec3, beside: f64) -> Option<Vec2> {
    explorer.runner.look().ok()?;
    let random = &mut explorer.policy.random;
    let mut noise = || (random.unit() + random.unit() - 1.) * beside;
    let noise = Vec2::new(noise() as f32, noise() as f32);
    let controls = &explorer.runner.host.session.controls;
    let game = explorer.runner.game();
    let pixels = 1. / controls.scale;
    if let (Mouse::Captured, Some(view), Some(eye)) = (game.mouse(), game.view(), &controls.eye) {
        let way = at - eye.place.origin;
        let level = Vec2::new(way.x, way.z).length();
        let real = agentengine_core::real::atan2;
        let yaw = real(-f64::from(way.x), -f64::from(way.z)).to_degrees() as f32;
        let pitch = real(f64::from(way.y), level).to_degrees() as f32;
        let turn = |to: f32, from: f32| ((to - from + 540.).rem_euclid(360.) - 180.) / view.speed.max(1e-4);
        let motion = Vec2::new(-turn(yaw, view.yaw), -(pitch - view.pitch) / view.speed.max(1e-4));
        return Some(explorer.runner.pointer + motion * pixels + noise);
    }
    let canvas = match (&controls.flat, &controls.eye) {
        (Some(flat), _) => flat.to_canvas(Vec2::new(at.x, at.y)),
        (_, Some(eye)) => eye.project(at, controls.size)?,
        _ => return None,
    };
    Some(canvas * pixels + noise)
}

/// For the report: the half of all values are below.
pub fn median(mut all: Vec<f64>) -> Option<f64> {
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 2).copied()
}

/// Whether two shares of wins are different, or only luck. Of `n` runs each.
pub fn is_luck((a, n): (usize, usize), (b, m): (usize, usize)) -> bool {
    if n == 0 || m == 0 {
        return true;
    }
    let (n, m) = (n as f64, m as f64);
    let (p, q) = (a as f64 / n, b as f64 / m);
    let all = (a + b) as f64 / (n + m);
    let spread = (all * (1. - all) * (1. / n + 1. / m)).sqrt();
    // Two of the usual spreads: wrong in one of twenty.
    spread == 0. || (p - q).abs() < 2. * spread
}

/// Whether differences between twins are only luck: so close to 0 that others would lie on the other side of it.
pub fn is_noise(all: &[f64]) -> bool {
    let n = all.len() as f64;
    if n < 5. {
        return true;
    }
    let mean = all.iter().sum::<f64>() / n;
    let spread = (all.iter().map(|one| (one - mean) * (one - mean)).sum::<f64>() / (n - 1.) / n).sqrt();
    // A little more than for many, because few say less.
    mean.abs() <= (2. + 4. / n) * spread || mean == 0.
}

#[test]
fn luck_is_told_from_a_difference() {
    assert!(is_noise(&[1., -1., 2., -2., 1.]) && is_noise(&[3., 3.]) && is_noise(&[0.; 9]));
    assert!(!is_noise(&[3., 2., 4., 3., 3.]));
    assert!(is_luck((5, 10), (6, 10)) && is_luck((0, 0), (3, 3)) && is_luck((4, 4), (4, 4)));
    assert!(!is_luck((50, 100), (80, 100)));
}

#[test]
fn a_turn_goes_on_where_the_hands_are() {
    let jump = Move { taps: vec!["jump".into()], held: vec!["run".into()], ..Move::wait(6) };
    let (now, rest) = split(&[jump.clone(), Move::wait(4)], 2);
    assert_eq!(now, [Move { ticks: 2, ..jump.clone() }]);
    // Whoever is in the air does not press it again.
    assert_eq!(rest, [Move { ticks: 4, ..jump.after() }, Move::wait(4)]);
    assert_eq!(split(std::slice::from_ref(&jump), 9), (vec![jump], vec![]));
}
