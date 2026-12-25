//! Many bots at once that look for everything that a game has. Each goes back to a state that promises something new,
//! plays on from there for a few moves, and tells the others what it has seen.
use super::archive::{Archive, Grid, Key, Node, Seen, Visit};
use super::heads::Heads;
use super::moves::Move;
use super::player::{self, Votes, Who};
use super::policy::{Keys, Policy, is_menu};
use super::rules::Rules;
use super::runner::{Played, Pulse, Runner};
use super::sense::{Eyes, Paths, things};
use super::skill::{Play, SKILLS, Worth};
use super::{HashMap, HashSet};
use crate::base::{self, Base};
use crate::bot::{Bot, Plan, Said, position};
use crate::game::Game;
use agentengine_core::{Aabb, Fault, Result, Vec2, Vec3};
use agentengine_scene::Origin;
use agentengine_world::{Entity, Random, World};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

/// Something that went wrong right after these moves.
pub struct Broken<G: Game> {
    pub fault: Fault,
    pub from: Arc<Node<G>>,
    pub moves: Vec<Move>,
    pub ticks: u32,
    pub count: u32,
}
impl<G: Game> Broken<G> {
    pub fn all_moves(&self) -> Vec<Move> {
        self.from.moves().into_iter().chain(self.moves.iter().cloned()).collect()
    }
}

/// One of the states in which the bots begin.
pub struct Root {
    pub scene: Option<String>,
    pub seed: u64,
}

/// What all bots share.
pub struct Shared<G: Game> {
    /// The files of the game, for each thread.
    pub common: base::Common,
    pub roots: Vec<Root>,
    pub rules: Rules,
    pub paths: Arc<RwLock<Paths>>,
    pub archive: Mutex<Archive<G>>,
    pub votes: Mutex<Votes>,
    pub keys: Arc<Mutex<Keys>>,
    pub who: RwLock<Option<(Who, f64)>>,
    /// The levels that were seen, by the names of their scene files.
    pub levels: Mutex<Vec<Vec<String>>>,
    /// Roughly how large each was. One that has grown is measured again.
    sizes: Mutex<HashSet<(usize, u32)>>,
    bounds: Mutex<Option<Aabb>>,
    /// The scene files that were seen from the usual start on.
    pub scenes: Mutex<HashSet<String>>,
    pub broken: Mutex<BTreeMap<String, Broken<G>>>,
    /// Ticks that took long, by how long.
    pub slow: Mutex<Vec<(Duration, Arc<Node<G>>, Vec<Move>, u32)>>,
    /// The longest tick that has loaded a level, and which one.
    pub loading: Mutex<(Duration, usize)>,
    pub won: Mutex<Option<(Arc<Node<G>>, u32)>>,
    pub lost: Mutex<Option<Arc<Node<G>>>>,
    /// Entities with a component of the game, by level, component and name: how near the player came, and where they
    /// were then.
    pub near: Mutex<HashMap<(usize, &'static str, String), (f64, Vec3)>>,
    /// Another value than in the files, for the runs that are compared.
    pub change: RwLock<Option<(String, String)>>,
    /// What each bot does at the moment.
    pub doing: Vec<Mutex<Option<(Arc<Node<G>>, Vec<Move>)>>>,
    pub ticks: AtomicU64,
    pub moves: AtomicU64,
    /// How often somebody went back and on again.
    pub tries: AtomicU64,
    pub nanos: AtomicU64,
}

/// The scene files that a world was made of.
fn scenes(world: &World) -> Vec<String> {
    let mut names: Vec<String> = agentengine_scene::loaded(world).into_iter().map(|(name, _)| name).collect();
    names.sort();
    names
}

impl<G: Game> Shared<G> {
    /// `room` is how many states fit into memory.
    pub fn new(
        common: base::Common,
        roots: Vec<(Root, Arc<Node<G>>)>,
        rules: Rules,
        paths: Arc<RwLock<Paths>>,
        room: usize,
        jobs: usize,
    ) -> Self {
        let (roots, mut nodes): (Vec<Root>, Vec<Arc<Node<G>>>) = roots.into_iter().unzip();
        let shared = Self {
            common,
            roots,
            rules,
            paths,
            archive: Mutex::new(Archive::new(Vec::new(), room)),
            votes: Mutex::default(),
            keys: Arc::new(Mutex::new(Keys::new(jobs))),
            who: RwLock::default(),
            levels: Mutex::default(),
            sizes: Mutex::default(),
            bounds: Mutex::default(),
            scenes: Mutex::default(),
            broken: Mutex::default(),
            slow: Mutex::default(),
            loading: Mutex::default(),
            won: Mutex::default(),
            lost: Mutex::default(),
            near: Mutex::default(),
            change: RwLock::default(),
            doing: (0..jobs).map(|_| Mutex::default()).collect(),
            ticks: AtomicU64::default(),
            moves: AtomicU64::default(),
            tries: AtomicU64::default(),
            nanos: AtomicU64::default(),
        };
        for node in nodes.iter_mut().filter_map(Arc::get_mut) {
            if let Ok(Some(moment)) = node.moment.get_mut() {
                let level = shared.level(moment.game(), node.root);
                node.seen = Arc::new(Seen { level, ..Seen::clone(&node.seen) });
            }
        }
        if let Ok(mut archive) = shared.archive.lock() {
            *archive = Archive::new(nodes, room);
        }
        shared
    }

    /// For a game on this thread.
    pub fn base(&self) -> Base {
        Base::with::<G>(self.common.clone())
    }

    /// The number of the level that is played. A new one is measured.
    pub fn level(&self, game: &G, root: usize) -> usize {
        let Some(world) = game.world() else { return 0 };
        let names = scenes(world);
        if root == 0
            && let Ok(mut scenes) = self.scenes.lock()
            && names.iter().any(|name| !scenes.contains(name))
        {
            scenes.extend(names.iter().cloned());
        }
        let number = {
            let Ok(mut levels) = self.levels.lock() else { return 0 };
            levels.iter().position(|own| *own == names).unwrap_or_else(|| {
                levels.push(names);
                levels.len() - 1
            })
        };
        let size = (number, (world.len() as u32 + 1).ilog2());
        if self.sizes.lock().is_ok_and(|mut sizes| sizes.insert(size))
            && let (Some(new), Ok(mut bounds)) = (player::bounds(world), self.bounds.lock())
        {
            *bounds = Some(bounds.map_or(new, |all| all.merge(new)));
        }
        number
    }

    /// Look at what is known, and tell it into cells of another kind if that is better.
    pub fn sort(&self) {
        let best = self.votes.lock().ok().and_then(|votes| votes.best().filter(|_| votes.count() >= 5.));
        if let (Some(best), Ok(mut who)) = (best, self.who.write()) {
            // Nobody changes their mind for a little.
            if who.as_ref().is_none_or(|(old, far)| *old != best.0 || best.1 > far * 1.5) {
                *who = Some(best);
            }
        }
        let size = self.who.read().ok().and_then(|who| who.as_ref().map(|(_, far)| far * 0.5)).unwrap_or(0.);
        let bounds = self.bounds.lock().ok().and_then(|bounds| *bounds).filter(|_| size > 0.);
        let bounds = bounds.map(|bounds| bounds.grow((size * 12.).max((bounds.size.length() * 0.15).min(size * 40.))));
        if let (Ok(mut archive), Ok(paths)) = (self.archive.lock(), self.paths.read()) {
            archive.sort(size, bounds, |id, values| paths.is_page(id, values));
        }
    }

    pub fn is_done(&self) -> bool {
        self.archive.lock().is_ok_and(|archive| archive.is_done())
    }
}

/// How many moves a bot plays before it goes back.
const FAR: [u32; 5] = [4, 8, 8, 16, 40];
/// How often somebody follows the plan of the game, if it has one.
const FOLLOWS: f64 = 0.3;
/// Visits that are told together, so that the bots do not wait for each other.
const TOGETHER: usize = 48;
/// After so many ticks of falling somebody looks whether it ever ends.
const FALLS: u32 = 150;
/// The bounds of a level without any.
const FAR_AWAY: f32 = 1e6;
/// A tick that takes this long is looked at again later.
const SLOW: Duration = Duration::from_millis(5);

/// Gets what the hands have done, the game after it, and whether [`Game::playtest`] has said what a player would do. It
/// says whether it wants to hear more.
pub type Follower<G> = Box<dyn FnMut(&[Move], &Runner<G>, bool) -> bool>;

pub struct Explorer<'a, G: Game> {
    pub shared: &'a Shared<G>,
    me: usize,
    pub runner: Runner<G>,
    pub eyes: Eyes,
    pub policy: Policy,
    pub grid: Arc<Grid>,
    visits: Vec<Visit<G>>,
    /// Cells that are known, with the ticks of the way there.
    known: HashMap<Key, u32>,
    /// What this bot has played since it told so.
    played: (u64, u64),
    /// The game knows what to do, at least in some states.
    plans: bool,
    /// Somebody who follows a game while it is played.
    pub follower: Option<Follower<G>>,
    /// Keys that only open a page, once somebody has asked.
    pub pages: Option<Vec<String>>,
    /// Where others can help it to think.
    pub heads: Arc<Heads<G>>,
}

/// So that the same mistake with other numbers counts once.
pub fn name_of(fault: &Fault) -> String {
    let mut name = format!("{}:{} ", fault.file, fault.line);
    let mut digit = false;
    // An entity that is made anew has another name each time.
    for c in fault.cause.split(" (in tick").next().unwrap_or_default().chars() {
        match c.is_ascii_digit() {
            true if !digit => name.push('#'),
            true => {}
            false => name.push(c),
        }
        digit = c.is_ascii_digit();
    }
    name
}

impl<'a, G: Game> Explorer<'a, G> {
    /// `me` is the number of the bot.
    pub fn new(shared: &'a Shared<G>, me: usize, seed: u64, pulse: Option<Arc<Pulse>>) -> Result<Self> {
        let runner = Runner::begin(shared.base(), shared.roots[0].scene.as_deref(), shared.roots[0].seed)?;
        Ok(Self::with(shared, me, runner, seed, pulse))
    }
    /// The same with a game that has begun.
    pub fn with(shared: &'a Shared<G>, me: usize, mut runner: Runner<G>, seed: u64, pulse: Option<Arc<Pulse>>) -> Self {
        runner.pulse = pulse;
        let eyes = Eyes::new(shared.paths.clone(), runner.host.session.base());
        Self {
            shared,
            me,
            runner,
            eyes,
            policy: Policy::new(Random::new(seed), shared.keys.clone()),
            grid: Arc::default(),
            visits: Vec::new(),
            known: HashMap::default(),
            played: (0, 0),
            plans: false,
            follower: None,
            pages: None,
            heads: Arc::default(),
        }
    }

    /// What the present state looks like.
    pub fn look(&mut self) -> Result<Seen> {
        let facts = self.eyes.facts(self.runner.game());
        let who = self.shared.who.read().ok().and_then(|who| who.clone());
        let place = who.and_then(|(who, _)| who.place(self.runner.game()));
        let (said, own) = ask(self.runner.game(), &self.shared.rules, place);
        let (widgets, _) = self.runner.widgets()?;
        let level = self.shared.level(self.runner.game(), 1);
        Ok(Seen {
            level,
            facts,
            things: Arc::default(),
            place: own.or(place),
            said,
            widgets,
            heard: Arc::new(self.runner.heard()),
        })
    }

    /// Only where it is and what counts, for whoever tries out where a key leads to.
    pub fn glance(&self) -> Seen {
        let who = self.shared.who.read().ok().and_then(|who| who.clone());
        let place = who.and_then(|(who, _)| who.place(self.runner.game()));
        let (said, own) = ask(self.runner.game(), &self.shared.rules, place);
        Seen { place: own.or(place), said, ..Seen::default() }
    }

    /// The same with all things that are there. It takes longer.
    pub fn look_well(&mut self) -> Result<Seen> {
        let seen = self.look()?;
        Ok(self.with_things(&seen))
    }
    fn with_things(&self, seen: &Seen) -> Seen {
        let all = self.runner.game().world().map(|world| things(world, &self.eyes.own, seen.level));
        Seen { things: Arc::new(all.unwrap_or_default()), ..seen.clone() }
    }

    fn tell(&mut self) -> bool {
        let (ticks, moves) = std::mem::take(&mut self.played);
        self.shared.ticks.fetch_add(ticks, Relaxed);
        self.shared.moves.fetch_add(moves, Relaxed);
        let Ok(mut archive) = self.shared.archive.lock() else { return false };
        archive.take(&mut self.visits, self.grid.version)
    }

    /// Pixels at which the entities of the game are.
    fn spots(&mut self) -> Vec<Vec2> {
        if self.runner.look().is_err() {
            return Vec::new();
        }
        let controls = &self.runner.host.session.controls;
        let Some(world) = self.runner.game().world() else { return Vec::new() };
        let mut spots = Vec::new();
        for name in &self.eyes.own {
            world.each_named(name, &mut |entity, _| {
                if spots.len() >= 64 {
                    return;
                }
                let Some(at) = position(world, entity) else { return };
                let canvas = match (&controls.flat, &controls.eye) {
                    (Some(flat), _) => Some(flat.to_canvas(Vec2::new(at.x, at.y))),
                    (_, Some(eye)) => eye.project(at, controls.size),
                    _ => None,
                };
                let Some(canvas) = canvas else { return };
                let inside =
                    canvas.x >= 0. && canvas.y >= 0. && canvas.x < controls.size.x && canvas.y < controls.size.y;
                if inside {
                    let pixel = canvas * (1. / controls.scale);
                    spots.push(Vec2::new(pixel.x.round(), pixel.y.round()));
                }
            });
        }
        spots
    }

    /// What to do next in this state.
    pub fn choose(&mut self, seen: &Seen) -> Move {
        let is_mouse = |name: &String| name.starts_with("mouse ");
        let points = seen.heard.pointer || !seen.heard.motion && seen.heard.actions.iter().any(is_mouse);
        let spots = if points { self.spots() } else { Vec::new() };
        let (size, pointer) = (self.runner.host.size, self.runner.pointer);
        let moves = seen.place.is_some() && !is_menu(seen);
        self.policy.choose(seen, moves, size, &spots, pointer)
    }

    /// Play on from one state after the other, until the time is over.
    pub fn explore(&mut self, until: Instant) {
        self.explore_for(u32::MAX, until);
    }
    /// Go back and on again so many times, if there is time for that.
    pub fn explore_for(&mut self, tries: u32, until: Instant) {
        let mut since = Instant::now();
        for _ in 0..tries {
            if Instant::now() >= until {
                break;
            }
            let fits = self.visits.len() < TOGETHER || self.tell();
            let node = {
                let Ok(mut archive) = self.shared.archive.lock() else { return };
                if archive.grid.version != self.grid.version || !fits {
                    self.grid = archive.grid.clone();
                    self.visits.clear();
                    self.known =
                        archive.by_key.iter().map(|(key, i)| (*key, archive.cells[*i as usize].node.ticks)).collect();
                }
                archive.pick(&mut self.policy.random)
            };
            self.shared.tries.fetch_add(1, Relaxed);
            if !node.restore(&mut self.runner) {
                continue;
            }
            let steps = *self.policy.random.pick(&FAR).unwrap_or(&8);
            self.play_on(node, steps, until);
            self.shared.nanos.fetch_add(since.elapsed().as_nanos() as u64, Relaxed);
            since = Instant::now();
        }
        self.tell();
    }

    fn play_on(&mut self, node: Arc<Node<G>>, steps: u32, until: Instant) {
        let mut seen = node.seen.clone();
        let (mut up, mut trail, mut ticks) = (node, Vec::new(), 0);
        let mut key = self.grid.key(&seen);
        // For how many ticks it has only gone down, and from where.
        let (mut fell, mut top) = (0, seen.place);
        self.policy.forget();
        let unsure = self.shared.votes.lock().is_ok_and(|votes| votes.count() < 24.);
        if unsure && !is_menu(&seen) && self.policy.random.chance(0.15) {
            let moment = self.runner.moment();
            let votes = player::experiment(&mut self.runner, &moment, &seen.heard, &self.eyes.own, &self.shared.keys);
            if let Ok(mut all) = self.shared.votes.lock() {
                all.add(votes);
            }
            self.runner.back_to(&moment);
        }
        // A game that knows what to do comes farther than any chance, and there is more to find.
        let worth = Worth::default();
        self.plans |= !plan(self.runner.game(), seen.place, &mut self.policy.random).is_empty();
        let follows = self.plans && self.policy.random.chance(FOLLOWS);
        let mut planned = follows.then(|| Play::new(&worth, SKILLS[2], &seen));
        let steps = if planned.is_some() { steps * 4 } else { steps };
        for _ in 0..steps {
            let one = planned.as_mut().and_then(|play| play.follow(self, &seen, trail.last()));
            let mut one = one.unwrap_or_else(|| self.choose(&seen));
            self.doing(&up, &trail, &one);
            let played = self.runner.play(&one);
            self.played.0 += u64::from(played.ticks);
            self.played.1 += 1;
            one.ticks = played.ticks.max(1);
            if let Some(fault) = played.broken {
                // The tick that breaks it is one more.
                one.ticks = played.ticks + 1;
                trail.push(one);
                return self.breaks(fault, &up, trail, ticks + played.ticks);
            }
            if played.refused || played.quit {
                return;
            }
            ticks += one.ticks;
            trail.push(one);
            if played.slowest.0 > SLOW {
                self.slow(&played, &up, &trail);
            }
            if played.loading > SLOW
                && let Ok(mut loading) = self.shared.loading.lock()
                && loading.0 < played.loading
            {
                *loading = (played.loading, self.shared.level(self.runner.game(), up.root));
            }
            let now = match self.look() {
                Ok(now) => Arc::new(now),
                Err(fault) => return self.breaks(fault, &up, trail, ticks),
            };
            for text in self.runner.errors() {
                self.breaks(Fault::new(text), &up, trail.clone(), ticks);
            }
            if let Some(path) = &now.facts.bad {
                let fault = Fault::new(format!("`{path}` is no number any more"))
                    .fix("look for a division by zero or a root of something negative before this tick");
                return self.breaks(fault, &up, trail, ticks);
            }
            let down = seen.place.zip(now.place).is_some_and(|(before, now)| now.y < before.y);
            (fell, top) = if down { (fell + one_ticks(&trail), top) } else { (0, now.place) };
            if fell > FALLS && self.grid.bounds.is_none() {
                self.falls(top);
                fell = 0;
            }
            let next = self.grid.key(&now);
            let all = up.ticks + ticks;
            let new = self.known.get(&next).is_none_or(|known| f64::from(all) < f64::from(*known) * 0.7);
            self.policy.learn(!self.known.contains_key(&next), played.slowest.0.max(played.loading));
            let changed: Vec<_> = {
                let before: HashMap<_, _> = seen.facts.all.iter().copied().collect();
                now.facts.all.iter().filter(|(id, code)| before.get(id) != Some(code)).copied().collect()
            };
            let took = one_ticks(&trail);
            let made = new.then(|| {
                self.known.insert(next, all);
                let moment = Arc::new(self.runner.moment());
                let level = self.shared.level(self.runner.game(), up.root);
                let node = Arc::new(Node {
                    root: up.root,
                    ticks: all,
                    moment: Mutex::new(Some(moment)),
                    seen: Arc::new(self.with_things(&now)),
                    up: Some((up.clone(), std::mem::take(&mut trail))),
                });
                self.near(&now, level);
                self.ends(&node);
                node
            });
            self.visits.push(Visit { from: Some(key), key: next, changed, node: made.clone(), ticks: took });
            if let Some(node) = made {
                (up, ticks) = (node, 0);
            }
            (key, seen) = (next, now);
            if self.visits.len() >= TOGETHER * 2 && !self.tell() || Instant::now() > until {
                return;
            }
        }
    }

    /// Whoever falls for so long and does nothing against it has left the level. All that is far below the place where
    /// that began is then one place, for a game without a world that would tell how large it is.
    fn falls(&mut self, top: Option<Vec3>) {
        let from = self.runner.moment();
        let height = |bot: &Self| Some(bot.shared.who.read().ok()?.as_ref()?.0.place(bot.runner.game())?.y);
        let mut last = height(self);
        let forever = (0..10).all(|_| {
            self.runner.play(&Move::wait(60));
            let now = height(self);
            let down = last.zip(now).is_some_and(|(before, now)| f64::from(before - now) > self.grid.size);
            last = now;
            down
        });
        self.runner.back_to(&from);
        if let (true, Some(top), Ok(mut bounds)) = (forever, top, self.shared.bounds.lock()) {
            let position = Vec3::new(-FAR_AWAY, top.y - self.grid.size as f32, -FAR_AWAY);
            bounds.get_or_insert(Aabb { position, size: Vec3::splat(2. * FAR_AWAY) });
        }
    }

    /// For whoever looks after bots that never come back.
    fn doing(&self, up: &Arc<Node<G>>, trail: &[Move], one: &Move) {
        if let Some(Ok(mut doing)) = self.shared.doing.get(self.me).map(Mutex::lock) {
            *doing = Some((up.clone(), trail.iter().cloned().chain([one.clone()]).collect()));
        }
    }

    fn slow(&self, played: &Played, up: &Arc<Node<G>>, trail: &[Move]) {
        let Ok(mut slow) = self.shared.slow.lock() else { return };
        slow.push((played.slowest.0, up.clone(), trail.to_vec(), played.slowest.1));
        slow.sort_by_key(|one| std::cmp::Reverse(one.0));
        slow.truncate(12);
    }

    /// Remember the first and the shortest way to a mistake.
    fn breaks(&self, fault: Fault, from: &Arc<Node<G>>, moves: Vec<Move>, ticks: u32) {
        let Ok(mut all) = self.shared.broken.lock() else { return };
        let ticks = from.ticks + ticks;
        let many = all.len();
        match all.get_mut(&name_of(&fault)) {
            Some(known) => {
                known.count += 1;
                if ticks < known.ticks {
                    *known = Broken { fault, from: from.clone(), moves, ticks, count: known.count };
                }
            }
            None if many < 40 => {
                all.insert(name_of(&fault), Broken { fault, from: from.clone(), moves, ticks, count: 1 });
            }
            None => {}
        }
    }

    fn ends(&self, node: &Arc<Node<G>>) {
        if node.seen.said.won == Some(true)
            && let Ok(mut won) = self.shared.won.lock()
        {
            match won.as_mut() {
                Some((best, count)) => {
                    *count += 1;
                    if node.ticks < best.ticks && best.root == node.root {
                        *best = node.clone();
                    }
                }
                None => *won = Some((node.clone(), 1)),
            }
        }
        if node.seen.said.lost == Some(true)
            && let Ok(mut lost) = self.shared.lost.lock()
            && lost.as_ref().is_none_or(|old| node.ticks < old.ticks)
        {
            *lost = Some(node.clone());
        }
    }

    /// How near the player came to the things of the game.
    fn near(&self, seen: &Seen, level: usize) {
        let (Some(at), Some(world)) = (seen.place, self.runner.game().world()) else { return };
        let who = self.shared.who.read().ok().and_then(|who| who.as_ref()?.0.entity(world));
        let mut found = Vec::new();
        // Whoever stands below a gate that has opened or a lamp is there.
        let half = if crate::plane::has_plane(world) { 1. } else { 0.5 };
        let far = |there: Vec3| {
            let way = there - at;
            Vec3::new(way.x, way.y * half, way.z).length()
        };
        for own in &self.eyes.own {
            world.each_named(own, &mut |entity, _| {
                if Some(entity) != who
                    && !crate::plane::is_behind(world, entity)
                    && let (Some(name), Some(there)) = (world.name(entity), position(world, entity))
                {
                    found.push(((level, *own, kind_of(world, entity, name)), far(there), there, entity));
                }
            });
            if found.len() > 256 {
                break;
            }
        }
        // A level that is one entity with a thousand parts is wherever one of them is. That takes long, so nobody asks
        // again after somebody was there.
        let reach = self.grid.size * 1.5;
        let whole: Vec<usize> = {
            let Ok(near) = self.shared.near.lock() else { return };
            let is_far = |name| near.get(name).is_none_or(|(far, _)| *far > reach);
            let all = found.iter().enumerate();
            all.filter(|(_, (name, far, _, entity))| {
                *far > reach && !world.children(*entity).is_empty() && is_far(name)
            })
            .map(|(i, _)| i)
            .collect()
        };
        for i in whole {
            let mut parts = world.children(found[i].3).to_vec();
            while let Some(part) = parts.pop() {
                parts.extend(world.children(part));
                let there = position(world, part).filter(|_| !crate::plane::is_behind(world, part));
                found[i].1 = there.map_or(found[i].1, |there| found[i].1.min(far(there)));
            }
        }
        let Ok(mut near) = self.shared.near.lock() else { return };
        for (name, far, there, _) in found {
            if near.len() > 4000 && !near.contains_key(&name) {
                continue;
            }
            let entry = near.entry(name).or_insert((f64::MAX, there));
            if far < entry.0 {
                *entry = (far, there);
            }
        }
    }
}

/// What a game makes while it is played comes and goes: a spark, a shot, the next enemy. All together are one thing,
/// `spark-*`, and what a scene has placed is one by itself.
fn kind_of(world: &World, entity: Entity, name: &str) -> String {
    let is_placed = world.get::<Origin>(entity).is_some_and(|origin| origin.file.starts_with("scenes/"));
    let stem = name.rsplit_once('-').filter(|(_, number)| number.parse::<u32>().is_ok()).map(|(stem, _)| stem);
    stem.filter(|_| !is_placed).map_or_else(|| name.to_owned(), |stem| format!("{stem}-*"))
}

fn one_ticks(trail: &[Move]) -> u32 {
    trail.last().map_or(0, |one| one.ticks)
}

/// What the game says about this state, and what follows from the rules of whoever has asked. With the place of the
/// player when the game names one.
pub fn ask<G: Game>(game: &G, rules: &Rules, at: Option<Vec3>) -> (Said, Option<Vec3>) {
    let mut bot = Bot { acts: false, ..Bot::new(at, Random::new(1)) };
    game.playtest(&mut bot);
    rules.apply(game, &mut bot.said);
    let own = bot.said.player.and(bot.at);
    (bot.said, own)
}

/// What the game would do now.
pub fn plan<G: Game>(game: &G, at: Option<Vec3>, random: &mut Random) -> Plan {
    let mut bot = Bot::new(at, Random::new(random.bits()));
    game.playtest(&mut bot);
    bot.plan
}
