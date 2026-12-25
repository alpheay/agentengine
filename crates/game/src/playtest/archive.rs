//! What all bots together know: the places and situations that somebody has seen, how to come there, and which of them
//! promise something new. A situation is a cell: the facts that change seldom, and roughly where the player is.
use super::moves::Move;
use super::policy::is_menu;
use super::runner::{Moment, Runner, Usable};
use super::sense::{Code, Facts, Id};
use super::{HashMap, HashSet};
use crate::bot::Said;
use crate::controls::Heard;
use crate::game::Game;
use agentengine_core::{Aabb, Vec3};
use agentengine_world::Random;
use std::sync::{Arc, Mutex};

/// What a bot sees at one moment.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    /// Which of the levels that the bots know.
    pub level: usize,
    pub facts: Facts,
    /// The things of the game that are there, such as coins and doors: their names as numbers, sorted. Too many
    /// different ones to tell situations apart, but what is missing of them was done.
    pub things: Arc<Vec<u32>>,
    pub place: Option<Vec3>,
    pub said: Said,
    pub widgets: Vec<Usable>,
    pub heard: Arc<Heard>,
}

impl Seen {
    /// Won or lost: a game that has ended says nothing about how it goes on.
    pub fn is_over(&self) -> bool {
        self.said.won == Some(true) || self.said.lost == Some(true)
    }
}

/// A state that somebody has reached, and the way there.
pub struct Node<G: Game> {
    /// The node before, and what was done from there on. The first state has none.
    pub up: Option<(Arc<Node<G>>, Vec<Move>)>,
    /// Which of the first states it began with.
    pub root: usize,
    /// Since the first state.
    pub ticks: u32,
    /// Forgotten when there are too many: the way there leads to the same.
    pub moment: Mutex<Option<Arc<Moment<G>>>>,
    pub seen: Arc<Seen>,
}

/// Somebody who goes back plays at most so many ticks again.
const FAR: u32 = 240;

impl<G: Game> Node<G> {
    /// Everything that was done since the first state.
    pub fn moves(&self) -> Vec<Move> {
        let mut parts: Vec<&[Move]> = Vec::new();
        let mut at = self;
        while let Some((up, moves)) = &at.up {
            parts.push(moves);
            at = up;
        }
        parts.into_iter().rev().flatten().cloned().collect()
    }

    fn has_moment(&self) -> bool {
        self.moment.lock().is_ok_and(|moment| moment.is_some())
    }
    /// Whether the last state in memory before this one is long ago.
    fn is_far(&self) -> bool {
        let mut at = self.up.as_ref();
        while let Some((up, _)) = at {
            if self.ticks > up.ticks + FAR {
                return true;
            }
            if up.has_moment() {
                return false;
            }
            at = up.up.as_ref();
        }
        true
    }

    /// Bring a game there. `false` if the way there has another end now, which only happens to a game that is not
    /// deterministic.
    pub fn restore(self: &Arc<Self>, runner: &mut Runner<G>) -> bool {
        let mut below = Vec::new();
        let mut at = self;
        let start = loop {
            if let Some(moment) = at.moment.lock().ok().and_then(|moment| moment.clone()) {
                break moment;
            }
            let Some((up, moves)) = &at.up else { return false };
            below.push(moves);
            at = up;
        };
        runner.back_to(&start);
        for moves in below.into_iter().rev() {
            if runner.play_all(moves).broken.is_some() {
                return false;
            }
        }
        true
    }
}

/// A long way would end one node inside of the end of another, as deep as the way is long.
impl<G: Game> Drop for Node<G> {
    fn drop(&mut self) {
        let mut next = self.up.take();
        while let Some((node, _)) = next {
            next = Arc::try_unwrap(node).ok().and_then(|mut node| node.up.take());
        }
    }
}

/// How facts and places become cells. All bots use the same one until it changes.
#[derive(Clone, Debug, Default)]
pub struct Grid {
    pub version: u32,
    /// Sorted.
    pub facts: Vec<Id>,
    /// Those of them that are no numbers and belong to no entity: which page is shown, whether it is paused.
    pub page: Vec<Id>,
    /// How large a place is.
    pub size: f64,
    /// Whoever is outside of this has left the level.
    pub bounds: Option<Aabb>,
}

/// The name of a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Key {
    /// Of the facts.
    pub mode: u64,
    /// Of the few that tell which part of the game this is.
    pub page: u64,
    pub place: Option<[i32; 3]>,
}

/// Outside of everything all places are the same.
const OUTSIDE: [i32; 3] = [i32::MIN; 3];

fn mix(hash: u64, word: u64) -> u64 {
    (hash ^ word).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29)
}

impl Grid {
    pub fn key(&self, seen: &Seen) -> Key {
        let hash = |facts: &[Id], all: &[(Id, Code)]| {
            let telling = all.iter().filter(|(id, _)| facts.binary_search(id).is_ok());
            telling.fold(1, |hash, (id, code)| mix(mix(hash, u64::from(*id)), u64::from(*code)))
        };
        let widgets = |hash, widget: &Usable| widget.path.bytes().fold(hash, |hash, byte| mix(hash, byte.into()));
        Key {
            mode: seen.widgets.iter().fold(hash(&self.facts, &seen.facts.all), widgets),
            page: mix(hash(&self.page, &seen.facts.all), seen.level as u64),
            // A menu is the same wherever the game was stopped for it.
            place: seen.place.filter(|_| !is_menu(seen)).and_then(|at| self.place(at)),
        }
    }
    /// The facts of a state that tell it apart. Sorted.
    pub fn told(&self, seen: &Seen) -> Vec<(Id, Code)> {
        let mut told: Vec<_> =
            seen.facts.all.iter().filter(|(id, _)| self.facts.binary_search(id).is_ok()).copied().collect();
        told.sort_unstable();
        told
    }
    pub fn place(&self, at: Vec3) -> Option<[i32; 3]> {
        if self.size <= 0. || !at.is_finite() {
            return None;
        }
        if self.is_outside(at) {
            return Some(OUTSIDE);
        }
        Some([at.x, at.y, at.z].map(|side| (f64::from(side) / self.size).floor() as i32))
    }
    /// Whether somebody is beyond everything that there is.
    pub fn is_outside(&self, at: Vec3) -> bool {
        self.bounds.is_some_and(|bounds| !bounds.has_point(at))
    }
}

pub struct Cell<G: Game> {
    pub key: Key,
    pub node: Arc<Node<G>>,
    /// How often somebody went on from here.
    pub chosen: u32,
    pub visits: u32,
}

/// All cells at the same place: the lamps that burn are others.
struct Spot {
    page: u64,
    place: [i32; 3],
    visits: u32,
    /// How often somebody went on from here.
    chosen: u32,
    cells: Vec<u32>,
    /// The visit that has found it.
    found: u64,
}

/// One move from cell to cell.
pub struct Visit<G: Game> {
    pub from: Option<Key>,
    pub key: Key,
    /// The facts that are others than before it.
    pub changed: Vec<(Id, Code)>,
    /// For a cell that this bot did not know, or knew only on a longer way.
    pub node: Option<Arc<Node<G>>>,
    pub ticks: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Fact {
    pub changes: u32,
    pub values: HashSet<Code>,
}

/// A fact with more values than this is a clock or a counter, and says nothing about where the game is.
const VALUES: usize = 24;
/// The same for one that changes in more than this part of all moves. Where places tell situations apart, only what
/// stays for longer does so as well: a lamp that burns, and no dash.
const RESTLESS: [f64; 2] = [0.12, 0.03];

pub struct Archive<G: Game> {
    pub grid: Arc<Grid>,
    pub cells: Vec<Cell<G>>,
    pub by_key: HashMap<Key, u32>,
    /// The cells of each first state.
    pub roots: Vec<Vec<u32>>,
    /// How often a move led from one cell to another, and its shortest time.
    pub edges: HashMap<(u32, u32), (u32, u32)>,
    pub facts: Vec<Fact>,
    modes: HashMap<u64, u32>,
    spots: Vec<Spot>,
    by_spot: HashMap<(u64, [i32; 3]), u32>,
    pub visits: u64,
    /// The visit that has found the last new cell.
    pub last_new: u64,
    /// The one that came farther than all before it.
    last_best: u64,
    /// Ever since the bots began, so that a new grid is no new start.
    pub ever: u64,
    /// Those with a state in memory, oldest first.
    kept: std::collections::VecDeque<Arc<Node<G>>>,
    /// So many states fit into memory.
    room: usize,
    forgot: bool,
    most: usize,
    /// The most progress and score so far.
    pub best: f64,
}

impl<G: Game> Archive<G> {
    pub fn new(roots: Vec<Arc<Node<G>>>, room: usize) -> Self {
        let mut archive = Self {
            grid: Arc::default(),
            cells: Vec::new(),
            by_key: HashMap::default(),
            roots: vec![Vec::new(); roots.len()],
            edges: HashMap::default(),
            facts: Vec::new(),
            modes: HashMap::default(),
            spots: Vec::new(),
            by_spot: HashMap::default(),
            visits: 0,
            last_new: 0,
            last_best: 0,
            ever: 0,
            kept: Default::default(),
            room,
            forgot: false,
            most: VALUES,
            best: 0.,
        };
        for root in roots {
            for (id, code) in &root.seen.facts.all {
                archive.learn(*id, *code, false);
            }
            let key = archive.grid.key(&root.seen);
            archive.enter(key, root);
        }
        archive
    }

    fn learn(&mut self, id: Id, code: Code, changed: bool) {
        let id = id as usize;
        if self.facts.len() <= id {
            self.facts.resize_with(id + 1, Fact::default);
        }
        let fact = &mut self.facts[id];
        fact.changes += u32::from(changed);
        if fact.values.len() < 256 {
            fact.values.insert(code);
        }
    }

    /// A cell for this key, new or with the shorter way.
    fn enter(&mut self, key: Key, node: Arc<Node<G>>) -> (u32, bool) {
        if let Some(index) = self.by_key.get(&key) {
            let cell = &mut self.cells[*index as usize];
            if node.ticks < cell.node.ticks && node.root == cell.node.root {
                cell.node = node;
            }
            return (*index, false);
        }
        let index = self.cells.len() as u32;
        self.by_key.insert(key, index);
        self.roots[node.root].push(index);
        *self.modes.entry(key.mode).or_default() += 1;
        if let Some(place) = key.place {
            let new = self.spots.len() as u32;
            let spot = *self.by_spot.entry((key.page, place)).or_insert(new);
            if spot == new {
                self.spots.push(Spot {
                    page: key.page,
                    place,
                    visits: 0,
                    chosen: 0,
                    cells: Vec::new(),
                    found: self.visits,
                });
            }
            self.spots[spot as usize].cells.push(index);
        }
        self.cells.push(Cell { key, node, chosen: 0, visits: 0 });
        (index, true)
    }

    /// Take over what a bot has seen, unless it has used an old grid. Returns whether it did.
    pub fn take(&mut self, visits: &mut Vec<Visit<G>>, version: u32) -> bool {
        let fits = version == self.grid.version;
        for visit in visits.drain(..) {
            self.ever += 1;
            for (id, code) in visit.changed {
                self.learn(id, code, true);
            }
            if !fits {
                continue;
            }
            self.visits += 1;
            if let Some(node) = visit.node {
                let progress = node.seen.said.progress.or(node.seen.said.score).unwrap_or(0.);
                if progress > self.best {
                    (self.best, self.last_best) = (progress, self.visits);
                }
                self.kept.push_back(node.clone());
                if self.enter(visit.key, node).1 {
                    self.last_new = self.visits;
                }
            }
            let Some(to) = self.by_key.get(&visit.key).copied() else { continue };
            self.cells[to as usize].visits += 1;
            if let Some(spot) = self.spot(&visit.key) {
                self.spots[spot].visits += 1;
            }
            if let Some(from) = visit.from.and_then(|key| self.by_key.get(&key).copied()) {
                let edge = self.edges.entry((from, to)).or_insert((0, u32::MAX));
                *edge = (edge.0 + 1, edge.1.min(visit.ticks));
            }
        }
        self.forget();
        fits
    }

    /// Keep as many states as fit into `most` bytes, now that all together take `bytes`. Memory that is free again does
    /// not go back to the system, so this can only be measured as long as nothing was forgotten.
    pub fn fit(&mut self, bytes: usize, most: usize) {
        if !self.forgot && self.kept.len() >= 40 {
            self.room = (most / (bytes / self.kept.len()).max(1)).clamp(48, 20_000);
        } else if self.forgot && bytes > most * 5 / 2 {
            self.room = (self.room * 4 / 5).max(48);
        }
        self.forget();
    }

    /// Give up the oldest states, but none that is far from the one before it: somebody would have to play all of that
    /// again to come back.
    fn forget(&mut self) {
        while self.kept.len() > self.room {
            self.forgot = true;
            for spared in 0..8 {
                let Some(node) = self.kept.pop_front() else { return };
                if spared < 7 && node.is_far() {
                    self.kept.push_back(node);
                    continue;
                }
                if let Ok(mut moment) = node.moment.lock() {
                    *moment = None;
                }
                break;
            }
        }
    }

    /// The facts that tell situations apart.
    fn telling(&self, has_places: bool, is_page: impl Fn(Id, &HashSet<Code>) -> bool) -> Vec<Id> {
        let moves = self.ever.max(1) as f64;
        let most = RESTLESS[usize::from(has_places)];
        let telling = |id: Id| {
            let fact = &self.facts[id as usize];
            let rests = f64::from(fact.changes) / moves <= most || is_page(id, &fact.values);
            (2..=self.most).contains(&fact.values.len()) && rests
        };
        (0..self.facts.len() as Id).filter(|id| telling(*id)).collect()
    }

    /// Look again at what makes a cell. Everything that was found stays, sorted anew. `is_page` says whether a fact can
    /// tell which part of the game this is.
    pub fn sort(&mut self, size: f64, bounds: Option<Aabb>, is_page: impl Fn(Id, &HashSet<Code>) -> bool) {
        if self.cells.len() > 60_000 {
            self.most = (self.most / 2).max(2);
        }
        let facts = self.telling(size > 0., &is_page);
        // A new fact is worth a new grid. One that is only no longer needed costs little, until there are many.
        let known = &self.grid.facts;
        let same = facts.iter().all(|id| known.binary_search(id).is_ok()) && known.len() < facts.len() + 3;
        if same && self.grid.size == size && self.grid.bounds == bounds && self.cells.len() <= 60_000 {
            return;
        }
        let page = facts.iter().copied().filter(|id| is_page(*id, &self.facts[*id as usize].values)).collect();
        self.grid = Arc::new(Grid { version: self.grid.version + 1, facts, page, size, bounds });
        let cells = std::mem::take(&mut self.cells);
        self.by_key.clear();
        self.roots.iter_mut().for_each(Vec::clear);
        self.edges.clear();
        self.modes.clear();
        self.spots.clear();
        self.by_spot.clear();
        (self.visits, self.last_new, self.last_best) = (0, 0, 0);
        for cell in cells {
            let key = self.grid.key(&cell.node.seen);
            let (index, _) = self.enter(key, cell.node);
            self.cells[index as usize].chosen += cell.chosen / 4;
        }
        // The ways between them are not lost.
        for (to, cell) in self.cells.iter().enumerate() {
            let Some((up, _)) = &cell.node.up else { continue };
            if let Some(from) = self.by_key.get(&self.grid.key(&up.seen)).filter(|from| **from != to as u32) {
                self.edges.insert((*from, to as u32), (1, cell.node.ticks - up.ticks));
            }
        }
    }

    fn spot(&self, key: &Key) -> Option<usize> {
        self.by_spot.get(&(key.page, key.place?)).map(|spot| *spot as usize)
    }

    /// One of many, rather a new one: the one with the most weight of some that are asked.
    fn rather(count: usize, random: &mut Random, weight: impl Fn(usize) -> f64) -> usize {
        let last = count as i64 - 1;
        let asked = (0..14).map(|i| random.whole(if i < 4 { last - last / 8 } else { 0 }, last) as usize);
        asked.map(|i| (weight(i), i)).max_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |(_, i)| i)
    }

    /// Where somebody goes on: at the edge of what is known, or in a rare situation, and rather where few were.
    pub fn pick(&mut self, random: &mut Random) -> Arc<Node<G>> {
        let index = if self.spots.len() > 8 && random.chance(0.5) { self.edge(random) } else { self.rare(random) };
        let cell = &mut self.cells[index as usize];
        cell.chosen += 1;
        let (key, node) = (cell.key, cell.node.clone());
        if let Some(spot) = self.spot(&key) {
            self.spots[spot].chosen += 1;
        }
        node
    }

    /// A place with others beside it at which nobody was.
    fn edge(&self, random: &mut Random) -> u32 {
        let few = |count: u32| 1. / (f64::from(count) + 1.).sqrt();
        let spot = Self::rather(self.spots.len(), random, |i| {
            let spot = &self.spots[i];
            let beside = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
            let is_new = |by: &&[i32; 3]| {
                let place = std::array::from_fn(|side| spot.place[side].saturating_add(by[side]));
                !self.by_spot.contains_key(&(spot.page, place))
            };
            // Nobody comes on where everybody falls.
            let new = if spot.place == OUTSIDE { 0 } else { beside.iter().filter(is_new).count() };
            (0.2 + new as f64) * few(spot.visits) * few(spot.chosen)
        });
        let cells = &self.spots[spot].cells;
        let cell = Self::rather(cells.len(), random, |i| self.weight(&self.cells[cells[i] as usize]));
        cells[cell]
    }

    fn rare(&self, random: &mut Random) -> u32 {
        // The usual start gets half of the time, all others share the rest.
        let others = self.roots.len() as i64 - 1;
        let root = if others == 0 || random.chance(0.5) { 0 } else { random.whole(1, others) as usize };
        // The cells of a scene can all belong to the usual start too.
        let all = if self.roots[root].is_empty() { &self.roots[0] } else { &self.roots[root] };
        all[Self::rather(all.len(), random, |i| self.weight(&self.cells[all[i] as usize]))]
    }
    fn weight(&self, cell: &Cell<G>) -> f64 {
        let few = |count: u32| 1. / (f64::from(count) + 1.).sqrt();
        let mut weight = few(cell.chosen) * few(cell.visits).sqrt();
        weight *= 0.1 + few(self.modes.get(&cell.key.mode).copied().unwrap_or(0));
        weight *= 0.1 + self.spot(&cell.key).map_or(0.5, |spot| few(self.spots[spot].visits));
        let said = &cell.node.seen.said;
        if self.best > 0. && said.progress.or(said.score).unwrap_or(0.) >= self.best * 0.9 {
            weight *= 2.;
        }
        if cell.node.seen.is_over() {
            weight *= 0.2;
        }
        weight
    }

    /// Nothing new for a long time.
    pub fn is_done(&self) -> bool {
        self.visits > 6000 && self.visits - self.last_new > 4000.max(self.visits / 2)
    }

    /// No new place and no progress in the second half of all moves, though what they have seen there could still be
    /// put together in new ways.
    pub fn is_stuck(&self) -> bool {
        let half = self.visits / 2;
        let late = self.spots.iter().rev().take_while(|spot| spot.found > half).count();
        self.visits > 8000 && !self.spots.is_empty() && late * 100 <= self.spots.len() && self.last_best <= half
    }
}
