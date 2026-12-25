//! After the bots have looked around: what of it is a mistake? Each suspicion is tried again before it is told.
use super::archive::{Key, Node};
use super::explore::{Explorer, Shared, name_of};
use super::moves::Move;
use super::policy::is_menu;
use super::runner::{Moment, Runner};
use super::{HashMap, HashSet};
use crate::crash::guard;
use crate::game::Game;
use agentengine_core::{Fault, Result, Tick, Vec3};
use agentengine_reflect::{Kind, Reflect, Value, diff, state_hash, variant};
use agentengine_sim::Simulation;
use agentengine_world::World;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that the report tells.
#[derive(Clone, Debug, Default)]
pub struct Finding {
    /// `crash`, `trap`, `growth` and so on.
    pub kind: &'static str,
    pub text: String,
    pub more: Vec<String>,
    /// Somebody has to repair it. Without this it is only worth to know.
    pub bad: bool,
    /// The first state and what was done from there.
    pub way: Option<(usize, Vec<Move>)>,
    pub place: Option<Vec3>,
    /// Written later: the script that repeats it.
    pub file: Option<String>,
    pub picture: Option<String>,
}
impl Finding {
    pub fn new(kind: &'static str, bad: bool, text: impl Into<String>) -> Self {
        Self { kind, bad, text: text.into(), ..Self::default() }
    }
}

/// How the end of some moves is told apart: by the mistake that comes, or none.
fn mistake<G: Game>(explorer: &mut Explorer<G>, moves: &[Move]) -> Option<(Fault, usize)> {
    for (i, one) in moves.iter().enumerate() {
        let played = explorer.runner.play(one);
        if let Some(fault) = played.broken {
            return Some((fault, i));
        }
        if let Some(text) = explorer.runner.errors().into_iter().next() {
            return Some((Fault::new(text), i));
        }
        let facts = explorer.eyes.facts(explorer.runner.game());
        if let Some(path) = facts.bad {
            return Some((Fault::new(format!("`{path}` is no number any more")), i));
        }
        if let Err(fault) = explorer.runner.widgets() {
            return Some((fault, i));
        }
        if played.quit {
            return None;
        }
    }
    None
}

/// Leave out what is not needed, for as long as `same` still says yes. Each part is tried from the state right before
/// it, so only the rest is played again.
pub fn shorten<G: Game>(
    explorer: &mut Explorer<G>,
    start: &Moment<G>,
    mut moves: Vec<Move>,
    until: Instant,
    same: &mut dyn FnMut(&mut Explorer<G>, &[Move]) -> bool,
) -> Vec<Move> {
    let mut size = moves.len().div_ceil(2);
    while size > 0 && Instant::now() < until {
        let (mut i, mut before) = (0, moves.len());
        explorer.runner.back_to(start);
        let mut here = explorer.runner.moment();
        while i < moves.len() && Instant::now() < until {
            let end = (i + size).min(moves.len());
            let rest: Vec<Move> = moves[end..].to_vec();
            explorer.runner.back_to(&here);
            if !(rest.is_empty() && i == 0) && same(explorer, &rest) {
                moves.drain(i..end);
                continue;
            }
            explorer.runner.back_to(&here);
            explorer.runner.play_all(&moves[i..end]);
            here = explorer.runner.moment();
            i = end;
        }
        std::mem::swap(&mut before, &mut size);
        size = if size == 1 { 0 } else { before.min(moves.len().max(1)).div_ceil(2).min(before - 1) };
    }
    // Then what is left with fewer fingers and less time.
    explorer.runner.back_to(start);
    let mut here = explorer.runner.moment();
    for i in 0..moves.len() {
        let mut tries: Vec<Move> = Vec::new();
        let one = &moves[i];
        for k in 0..one.taps.len() {
            let mut less = one.clone();
            less.taps.remove(k);
            tries.push(less);
        }
        for k in 0..one.held.len() {
            let mut less = one.clone();
            less.held.remove(k);
            tries.push(less);
        }
        for k in 0..one.axes.len() {
            let mut less = one.clone();
            less.axes.remove(k);
            tries.push(less);
        }
        if one.point.is_some() {
            tries.push(Move { point: None, ..one.clone() });
        }
        for part in [8, 2] {
            tries.push(Move { ticks: (one.ticks / part).max(1), ..one.clone() });
        }
        for less in tries {
            if Instant::now() > until {
                return moves;
            }
            // Only one of them at a time is right, and the next one begins with it.
            let mut merged = moves[i].clone();
            if less.ticks < merged.ticks {
                merged.ticks = less.ticks;
            } else {
                merged.taps.retain(|name| less.taps.contains(name));
                merged.held.retain(|name| less.held.contains(name));
                merged.axes.retain(|axis| less.axes.contains(axis));
                merged.point = merged.point.and(less.point);
            }
            if merged == moves[i] {
                continue;
            }
            let rest: Vec<Move> = std::iter::once(merged.clone()).chain(moves[i + 1..].iter().cloned()).collect();
            explorer.runner.back_to(&here);
            if same(explorer, &rest) {
                moves[i] = merged;
            }
        }
        explorer.runner.back_to(&here);
        explorer.runner.play(&moves[i]);
        here = explorer.runner.moment();
    }
    moves
}

/// Mistakes that a bot has come across: does it happen again, and what is the shortest way there?
pub fn broken<G: Game>(explorer: &mut Explorer<G>, name: &str, until: Instant) -> Option<Finding> {
    let shared = explorer.shared;
    let (fault, root, moves, count) = {
        let all = shared.broken.lock().ok()?;
        let one = all.get(name)?;
        (one.fault.clone(), one.from.root, one.all_moves(), one.count)
    };
    let start = first(shared, root)?;
    let is_panic = |fault: &Fault| fault.cause.contains("panicked");
    let kind = if is_panic(&fault) { "crash" } else { "error" };
    let mut finding = Finding::new(kind, true, fault.cause.split(" (in tick").next().unwrap_or_default());
    if !fault.file.is_empty() {
        finding.text += &format!(" at {}:{}", fault.file, fault.line);
    }
    let mut same = |explorer: &mut Explorer<G>, moves: &[Move]| {
        mistake(explorer, moves).is_some_and(|(fault, _)| name_of(&fault) == name)
    };
    explorer.runner.back_to(&start);
    if !same(explorer, &moves) {
        finding.more.push("it did not come again on the same way: something in the step is not in the state".into());
        finding.way = Some((root, moves));
        return Some(finding);
    }
    let mut moves = shorten(explorer, &start, moves, until, &mut same);
    // What comes after the mistake is not needed.
    explorer.runner.back_to(&start);
    if let Some((_, last)) = mistake(explorer, &moves) {
        moves.truncate(last + 1);
    }
    let ticks: u32 = moves.iter().map(|one| one.ticks).sum();
    finding.more.push(format!(
        "after {}, {:.1} s{}",
        many(moves.len(), "move"),
        f64::from(ticks) / 60.,
        if count > 1 { format!("; the bots came to it {count} times") } else { String::new() }
    ));
    finding.way = Some((root, moves));
    if let Some(files) = is_panic(&fault).then(|| record(shared, &finding)).flatten() {
        finding.more.push(files);
    }
    Some(finding)
}

/// Play it once more in a new game, as a script does, with everything that a crash leaves behind.
fn record<G: Game>(shared: &Shared<G>, finding: &Finding) -> Option<String> {
    let (root, moves) = finding.way.as_ref()?;
    let root = &shared.roots[*root];
    let mut runner = Runner::<G>::begin(shared.base(), root.scene.as_deref(), root.seed).ok()?;
    runner.host.session.keeps = true;
    runner.host.session.root.clone_from(&shared.common.folder);
    let fault = runner.play_all(moves).broken?;
    let folder = format!("{}/", shared.common.folder.display());
    let state = fault.fix.split("`--state ").nth(1)?.split('`').next()?;
    Some(format!("right before it: {}", state.replace(&folder, "")))
}

pub fn many(count: usize, what: &str) -> String {
    if count == 1 { format!("1 {what}") } else { format!("{count} {what}s") }
}

/// The state in which a root begins.
pub fn first<G: Game>(shared: &Shared<G>, root: usize) -> Option<Arc<Moment<G>>> {
    let node = {
        let archive = shared.archive.lock().ok()?;
        let mut node = archive.cells[archive.roots[root].first().copied()? as usize].node.clone();
        while let Some((up, _)) = &node.up {
            node = up.clone();
        }
        node
    };
    let moment = node.moment.lock().ok()?;
    moment.clone()
}

/// Situations as the traps see them: the page and the place, without what the foes do.
type Spot = (u64, Option<[i32; 3]>);
fn spot(key: &Key) -> Spot {
    (key.page, key.place)
}

/// Groups of situations that lead to each other and to nothing else, although there is much else.
pub fn suspects<G: Game>(shared: &Shared<G>) -> Vec<(HashSet<Spot>, Vec<Arc<Node<G>>>)> {
    let Ok(archive) = shared.archive.lock() else { return Vec::new() };
    let mut numbers: HashMap<Spot, usize> = HashMap::default();
    let mut cells: Vec<Vec<u32>> = Vec::new();
    for (i, cell) in archive.cells.iter().enumerate() {
        let next = numbers.len();
        let number = *numbers.entry(spot(&cell.key)).or_insert(next);
        if number == cells.len() {
            cells.push(Vec::new());
        }
        cells[number].push(i as u32);
    }
    let of = |cell: u32| numbers[&spot(&archive.cells[cell as usize].key)];
    // Whoever has won or lost begins again from everywhere, also from a pit that nobody else can leave.
    let said = |cell: u32| &archive.cells[cell as usize].node.seen.said;
    let is_over = |cell: u32| said(cell).won == Some(true) || said(cell).lost == Some(true);
    let goes_on: Vec<bool> = cells.iter().map(|all| all.iter().any(|cell| !is_over(*cell))).collect();
    let mut ways: Vec<HashSet<usize>> = vec![HashSet::default(); cells.len()];
    let mut tries = vec![0; cells.len()];
    // Where somebody has won, which is no trap.
    let mut goals = HashSet::default();
    for ((start, end), (count, _)) in &archive.edges {
        let (from, to) = (of(*start), of(*end));
        if is_over(*start) && goes_on[from] {
            continue;
        }
        if said(*end).won == Some(true) {
            goals.insert(to);
        }
        tries[from] += count;
        if from != to {
            ways[from].insert(to);
        }
    }
    // One with only one situation can be a game that has only one, or a first page that leads nowhere.
    let alone = archive.cells.len() <= 2;
    let mut found = Vec::new();
    for group in groups(&ways) {
        let set: HashSet<usize> = group.iter().copied().collect();
        let leads_on = group.iter().any(|one| ways[*one].iter().any(|to| !set.contains(to)));
        let tried: u32 = group.iter().map(|one| tries[*one]).sum();
        let small = group.len() <= 6.max(cells.len() / 12) && group.len() * 2 < cells.len();
        if leads_on || !(small || alone) || tried < 12 || !goals.is_disjoint(&set) {
            continue;
        }
        let on = group.iter().any(|one| goes_on[*one]);
        let all = group.iter().flat_map(|one| &cells[*one]).filter(|cell| !(on && is_over(**cell)));
        let mut nodes: Vec<Arc<Node<G>>> = all.map(|cell| archive.cells[*cell as usize].node.clone()).collect();
        nodes.sort_by_key(|node| node.ticks);
        let spots = group.iter().map(|one| spot(&archive.cells[cells[*one][0] as usize].key)).collect();
        found.push((tried, spots, nodes));
    }
    // The most certain ones first.
    found.sort_by_key(|one: &(u32, _, _)| std::cmp::Reverse(one.0));
    found.into_iter().map(|(_, spots, nodes)| (spots, nodes)).take(24).collect()
}

/// Strongly connected parts of a graph.
fn groups(ways: &[HashSet<usize>]) -> Vec<Vec<usize>> {
    // Tarjan, without recursion.
    let mut index = vec![usize::MAX; ways.len()];
    let (mut low, mut on) = (vec![0; ways.len()], vec![false; ways.len()]);
    let (mut stack, mut next, mut out) = (Vec::new(), 0, Vec::new());
    let lists: Vec<Vec<usize>> = ways.iter().map(|to| to.iter().copied().collect()).collect();
    for start in 0..ways.len() {
        if index[start] != usize::MAX {
            continue;
        }
        let mut work = vec![(start, 0)];
        while let Some((node, i)) = work.pop() {
            if i == 0 {
                (index[node], low[node]) = (next, next);
                next += 1;
                stack.push(node);
                on[node] = true;
            }
            if let Some(to) = lists[node].get(i) {
                work.push((node, i + 1));
                if index[*to] == usize::MAX {
                    work.push((*to, 0));
                } else if on[*to] {
                    low[node] = low[node].min(index[*to]);
                }
                continue;
            }
            if let Some((above, _)) = work.last() {
                low[*above] = low[*above].min(low[node]);
            }
            if low[node] == index[node] {
                let mut group = Vec::new();
                while let Some(one) = stack.pop() {
                    on[one] = false;
                    group.push(one);
                    if one == node {
                        break;
                    }
                }
                out.push(group);
            }
        }
    }
    out
}

/// Whether nothing leads out of there: bots that do nothing else than to try, for much longer than before.
pub fn trap<G: Game>(
    explorer: &mut Explorer<G>,
    mut spots: HashSet<Spot>,
    nodes: &[Arc<Node<G>>],
    until: Instant,
) -> Option<Finding> {
    let shared = explorer.shared;
    explorer.grid = shared.archive.lock().ok()?.grid.clone();
    let size = explorer.grid.size;
    let whole = nodes.len() == 1 && nodes[0].up.is_none();
    let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let mut extent = |at: Option<Vec3>| {
        if let Some(at) = at {
            low = Vec3::new(low.x.min(at.x), low.y.min(at.y), low.z.min(at.z));
            high = Vec3::new(high.x.max(at.x), high.y.max(at.y), high.z.max(at.z));
        }
    };
    let limit = spots.len() * 3 + 12;
    let (mut runs, mut ticks) = (0, 0);
    let (mut falls, mut keys) = (true, HashSet::default());
    let mut last = nodes[0].seen.clone();
    // Not less than this, or it is only a suspicion.
    while runs < 24 {
        if Instant::now() > until && runs < 10 {
            return None;
        }
        if Instant::now() > until {
            break;
        }
        let node = &nodes[runs % nodes.len().min(4)];
        if !node.restore(&mut explorer.runner) {
            return None;
        }
        let (mut seen, mut left, began) = (node.seen.clone(), if runs == 0 { 2400_u32 } else { 900 }, node.seen.place);
        explorer.policy.forget();
        if runs == 0 {
            // First somebody who only waits.
            let mut before = began;
            for _ in 0..8 {
                explorer.runner.play(&Move::wait(30));
                let now = explorer.look().ok()?;
                falls &= before.zip(now.place).is_some_and(|(a, b)| f64::from(a.y - b.y) > size.max(0.5));
                before = now.place;
                seen = Arc::new(now);
            }
        }
        while left > 0 {
            let one = if runs == 0 { Move::wait(60) } else { explorer.choose(&seen) };
            let played = explorer.runner.play(&one);
            if played.broken.is_some() {
                return None;
            }
            if played.quit {
                break;
            }
            if played.refused {
                break;
            }
            keys.extend(one.axes.iter().map(|(name, _)| name.clone()).chain(one.taps).chain(one.held));
            keys.extend(one.act.map(|(name, _)| name));
            left = left.saturating_sub(played.ticks.max(1));
            ticks += played.ticks;
            seen = Arc::new(explorer.look().ok()?);
            extent(seen.place);
            let key = explorer.grid.key(&seen);
            if spots.contains(&spot(&key)) {
                continue;
            }
            // Right beside what is known, and on the same page: the edge of the same trap, unless there is ever more.
            let beside = key.place.is_some_and(|at| {
                let near = |own: &[i32; 3]| own.iter().zip(&at).all(|(a, b)| a.abs_diff(*b) <= 1);
                spots.iter().any(|(page, own)| *page == key.page && own.as_ref().is_some_and(near))
            });
            let known = shared.archive.lock().is_ok_and(|archive| archive.by_key.contains_key(&key));
            if !beside || spots.len() >= limit || known && !falls {
                return None;
            }
            spots.insert(spot(&key));
        }
        last = seen;
        runs += 1;
    }
    let node = &nodes[0];
    let page = page(shared, &node.seen);
    let on = if page.is_empty() { String::new() } else { format!(" with {page}") };
    let place = node.seen.place;
    let at = place.map(|at| format!(" at {}", show(at))).unwrap_or_default();
    let mut moves = node.moves();
    let tried = format!("tried {runs} times, {:.0} s each", f64::from(ticks) / 60. / runs as f64);
    let extent = if low.x <= high.x { high - low } else { Vec3::ZERO };
    let flat = extent.x.max(extent.z);
    let (kind, text) = if falls {
        ("falls forever", format!("the player falls forever after leaving the level{at}"))
    } else if last.said.lost == Some(true) {
        ("dead end", format!("the game is lost and nothing leads on{on}"))
    } else if is_menu(&last) || !last.widgets.is_empty() && f64::from(flat) < size * 0.5 {
        let names: Vec<String> = last.widgets.iter().take(4).map(|one| format!("`{}`", one.path)).collect();
        ("menu trap", format!("nothing leads out of the menu{on}, not even {}", names.join(" or ")))
    } else if place.is_none() || f64::from(extent.length() as f32) < size * 0.3 {
        let what = if place.is_none() { "nothing leads on" } else { "the player is stuck" };
        ("stuck", format!("{what}{at}{on}: no key changes that"))
    } else {
        ("no way out", format!("there is no way out of a place{at}, {} wide", length(f64::from(flat).max(size))))
    };
    let mut finding = Finding::new(kind, true, text);
    if whole {
        finding.more.push("this is the first state of the game".into());
    }
    if !falls {
        let mut keys: Vec<String> = keys.into_iter().map(|name| name.to_string()).collect();
        keys.sort();
        keys.truncate(10);
        let keys = if keys.is_empty() { "nothing to press".into() } else { keys.join(", ") };
        finding.more.push(format!("{tried}: {keys}"));
    }
    // The way there is one of many. A shorter one is easier to look at.
    if let Some(start) = first(shared, node.root) {
        let goal = spot(&explorer.grid.key(&node.seen));
        let until = Instant::now()
            + Duration::from_millis(700)
                .min(until.saturating_duration_since(Instant::now()) + Duration::from_millis(300));
        moves = shorten(explorer, &start, moves, until, &mut |explorer, moves| {
            let played = explorer.runner.play_all(moves);
            played.broken.is_none()
                && !played.quit
                && explorer.look().is_ok_and(|seen| spot(&explorer.grid.key(&seen)) == goal)
        });
    }
    finding.way = Some((node.root, moves));
    finding.place = place;
    Some(finding)
}

/// Which part of the game this is, in words: `page` = Paused.
pub fn page<G: Game>(shared: &Shared<G>, seen: &super::archive::Seen) -> String {
    let (Ok(archive), Ok(paths)) = (shared.archive.lock(), shared.paths.read()) else { return String::new() };
    let page = &archive.grid.page;
    let told = seen.facts.all.iter().filter(|(id, _)| page.binary_search(id).is_ok());
    let words = told.filter_map(|(id, code)| {
        let name = &paths.names[*id as usize];
        paths.variant(*id, *code).map(|variant| format!("`{name}` = {variant}"))
    });
    words.take(3).collect::<Vec<_>>().join(", ")
}

pub fn show(at: Vec3) -> String {
    if at.z == 0. { format!("{:.1}, {:.1}", at.x, at.y) } else { format!("{:.1}, {:.1}, {:.1}", at.x, at.y, at.z) }
}
pub fn length(far: f64) -> String {
    if far >= 10. { format!("{far:.0}") } else { format!("{far:.1}") }
}

/// The same moves in two new games, and once with a saved game in the middle.
pub fn same_again<G: Game>(explorer: &mut Explorer<G>, node: &Arc<Node<G>>, until: Instant) -> Result<Option<Finding>> {
    let shared = explorer.shared;
    let (root, moves) = (&shared.roots[node.root], node.moves());
    let begin = || Runner::<G>::begin(shared.base(), root.scene.as_deref(), root.seed);
    let (mut one, mut other) = (begin()?, begin()?);
    let differs = |one: &Runner<G>, other: &Runner<G>| state_hash(one.game()) != state_hash(other.game());
    let told = |one: &Runner<G>, other: &Runner<G>| {
        let changes = diff(&one.game().to_value(), &other.game().to_value());
        let first: Vec<String> = changes
            .iter()
            .take(3)
            .map(|change| format!("`{}` is {} and {}", change.path, brief(&change.before), brief(&change.after)))
            .collect();
        first.join("; ")
    };
    if differs(&one, &other) {
        let text = "`Game::new` gives another first state each time, for the same seed";
        let mut finding = Finding::new("not deterministic", true, text);
        finding.more.push(told(&one, &other));
        return Ok(Some(finding));
    }
    let middle = moves.len() / 2;
    for (i, step) in moves.iter().enumerate() {
        if Instant::now() > until {
            return Ok(None);
        }
        for tick in 0..step.ticks.max(1) {
            // The hands do something in the first tick, and the rest only goes on.
            let part = if tick == 0 { Move { ticks: 1, ..step.clone() } } else { step.after() };
            let ends = |runner: &mut Runner<G>| {
                let played = runner.play(&part);
                played.broken.is_some() || played.quit
            };
            if ends(&mut one) | ends(&mut other) {
                return Ok(None);
            }
        }
        if differs(&one, &other) {
            let text = format!("the same commands lead to another state, seen at tick {}", one.tick());
            let mut finding = Finding::new("not deterministic", true, text);
            finding.more.push(told(&one, &other));
            finding.more.push(
                "the step uses something that is not in the state: a clock, a `HashMap`, a `static` or another random number"
                    .into(),
            );
            finding.way = Some((node.root, moves[..=i].to_vec()));
            return Ok(Some(finding));
        }
        if i == middle {
            let bytes = one.host.session.save();
            let controls = one.host.session.controls.clone();
            other.host.session.load(&bytes)?;
            other.host.session.controls = controls;
            if differs(&one, &other) {
                let mut finding = Finding::new("not saved", true, "a saved game comes back as another state");
                finding.more.push(told(&one, &other));
                finding.way = Some((node.root, moves[..=i].to_vec()));
                return Ok(Some(finding));
            }
        }
    }
    Ok(None)
}

pub fn brief(value: &Value) -> String {
    let mut text = value.to_string();
    if text.len() > 40 {
        let mut end = 38;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text += "..";
    }
    text
}

/// How many parts there are below each path. Entities and numbers in a list count as one kind.
fn parts(item: &dyn Reflect, path: &mut String, depth: usize, all: &mut BTreeMap<String, usize>) {
    if let Some(any) = item.as_any()
        && let Some(world) = any.downcast_ref::<World>()
    {
        // By what they are called, without their number.
        for entity in world.entities() {
            let label = world.label(entity);
            let kind = label.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-');
            let kind = if kind == "#" || kind.is_empty() { "without a name" } else { kind };
            *all.entry(format!("{path}/{kind}")).or_default() += 1;
        }
        return;
    }
    if depth > 6 || item.as_any().is_some() || item.part_kind() == Kind::Leaf {
        return;
    }
    let is_list = item.part_kind() == Kind::List;
    let mut count = 0;
    item.each_part(&mut |part| {
        count += 1;
        let length = path.len();
        if !path.is_empty() {
            path.push('/');
        }
        path.push_str(if is_list { "*" } else { part.key });
        if !is_list || count <= 2000 {
            parts(part.item, path, depth + 1, all);
        }
        path.truncate(length);
    });
    // A map has other keys all the time, and a struct never.
    *all.entry(path.clone()).or_default() += count;
}

/// Whether a long game grows without an end, or becomes slow.
pub fn growth<G: Game>(
    explorer: &mut Explorer<G>,
    node: &Arc<Node<G>>,
    waits: bool,
    ticks: u32,
    until: Instant,
) -> Vec<Finding> {
    if !node.restore(&mut explorer.runner) {
        return Vec::new();
    }
    let began = Instant::now();
    let mut found = Vec::new();
    let mut counts: Vec<(u64, BTreeMap<String, usize>, f64)> = Vec::new();
    let mut seen = node.seen.clone();
    let mut done: Vec<Move> = Vec::new();
    let first_tick = explorer.runner.tick();
    explorer.policy.forget();
    for part in 0..5 {
        if part > 0 {
            let (mut left, mut best) = (ticks / 4, f64::MAX);
            while left > 0 {
                let one = if waits { Move::wait(120) } else { explorer.choose(&seen) };
                let from = Instant::now();
                let played = explorer.runner.play(&one);
                if played.broken.is_some() || played.quit {
                    return found;
                }
                // The fastest of many is what the step takes when nobody else uses the computer.
                best = best.min(from.elapsed().as_secs_f64() * 1e3 / f64::from(played.ticks.max(1)));
                left = left.saturating_sub(played.ticks.max(1));
                done.push(one);
                if let Ok(now) = explorer.look() {
                    seen = Arc::new(now);
                }
                if Instant::now() > until {
                    return found;
                }
            }
            if let Some(last) = counts.last_mut() {
                last.2 = best;
            }
        }
        let mut all = BTreeMap::new();
        parts(explorer.runner.game(), &mut String::new(), 0, &mut all);
        counts.push((explorer.runner.tick(), all, 0.));
    }
    let way = || Some((node.root, node.moves().into_iter().chain(done.iter().cloned()).collect::<Vec<_>>()));
    let count = |i: usize, name: &str| counts[i].1.get(name).copied().unwrap_or(0);
    let mut grows: Vec<(String, [usize; 5])> = Vec::new();
    for name in counts[4].1.keys() {
        let all: [usize; 5] = std::array::from_fn(|i| count(i, name));
        let steps: Vec<usize> = all.windows(2).map(|pair| pair[1].saturating_sub(pair[0])).collect();
        // It goes on as fast as it began. What fills up and stays so is fine.
        if steps.iter().all(|step| *step > 0)
            && steps[3] * 2 >= steps[0]
            && all[4] >= all[0] + 100
            && all[4] >= all[1] * 2
        {
            grows.push((name.clone(), all));
        }
    }
    grows.sort_by(|a, b| b.1[4].cmp(&a.1[4]));
    let seconds = (counts[4].0 - first_tick) as f64 / 60.;
    if let Some((name, all)) = grows.first() {
        let doing = if waits { "while nobody does anything" } else { "while somebody plays" };
        let name = name.trim_start_matches('/');
        let text = format!("`{name}` grows forever: from {} to {} in {seconds:.0} s, {doing}", all[0], all[4]);
        let mut finding = Finding::new("growth", true, text);
        finding.more.push(format!("each quarter of that time: {}", all.map(|n| n.to_string()).join(", ")));
        finding.way = way();
        found.push(finding);
    }
    let (first, last) = (counts[0].2, counts[3].2);
    if last > first * 3. && last > 1. && began.elapsed() < Duration::from_secs(600) {
        let text = format!(
            "ticks become slower the longer the game runs: {first:.2} ms, and {last:.2} ms after {seconds:.0} s"
        );
        let mut finding = Finding::new("slow", true, text);
        finding.way = way();
        found.push(finding);
    }
    found
}

/// Two pictures late is what everybody sees, also in a build that is not the fastest.
const SLOW: Duration = Duration::from_millis(33);
/// Other programs run too, so the fastest of these counts.
const TRIES: usize = 8;

/// A tick that took long: does it again, when nobody disturbs?
pub fn slow<G: Game>(explorer: &mut Explorer<G>, until: Instant) -> Option<Finding> {
    let all = std::mem::take(&mut *explorer.shared.slow.lock().ok()?);
    let mut best: Option<(Duration, Finding)> = None;
    for (_, node, moves, tick) in all {
        let mut least = Duration::MAX;
        for _ in 0..TRIES {
            if Instant::now() > until {
                break;
            }
            if !node.restore(&mut explorer.runner)
                || explorer.runner.play_all(&moves[..moves.len() - 1]).broken.is_some()
            {
                break;
            }
            let Some(last) = moves.last() else { break };
            let mut part = Move { ticks: 1, ..last.clone() };
            for i in 0..=tick {
                let took = explorer.runner.play(&part).slowest.0;
                if i == tick {
                    least = least.min(took);
                }
                part = last.after();
            }
        }
        if least == Duration::MAX
            || least < Duration::from_millis(8)
            || best.as_ref().is_some_and(|(old, _)| *old > least)
        {
            continue;
        }
        let ms = least.as_secs_f64() * 1e3;
        let at = node.ticks + moves.iter().rev().skip(1).map(|one| one.ticks).sum::<u32>() + tick + 1;
        let text = format!("tick {at} takes {ms:.0} ms, and one of 60 pictures a second has 16 ms for everything");
        let mut finding = Finding::new("slow", least > SLOW, text);
        finding.more.push(format!("the fastest of {TRIES} tries in this build; players have a faster one"));
        finding.way = Some((node.root, node.moves().into_iter().chain(moves).collect()));
        best = Some((least, finding));
    }
    best.map(|(_, finding)| finding)
}

/// How often something was tried, and how often it has changed anything.
#[derive(Clone, Debug, Default)]
pub struct Effects {
    pub commands: BTreeMap<String, (u32, u32)>,
    pub keys: BTreeMap<String, (u32, u32)>,
    pub widgets: BTreeMap<String, (u32, u32)>,
}
impl Effects {
    /// Whether a command has done something so often that nobody needs to try it again.
    fn does(&self, command: &str) -> bool {
        self.commands.get(command).is_some_and(|(_, did)| *did > 2)
    }
    pub fn merge(&mut self, other: Self) {
        for (own, more) in
            [(&mut self.commands, other.commands), (&mut self.keys, other.keys), (&mut self.widgets, other.widgets)]
        {
            for (name, (tries, did)) in more {
                let entry = own.entry(name).or_default();
                *entry = (entry.0 + tries, entry.1 + did);
            }
        }
    }
}

/// The next ticks with some commands and without them, from the same state.
fn matters<G: Game>(runner: &mut Runner<G>, from: &Moment<G>, base: &[G::Command], more: &[G::Command]) -> bool {
    let mut after = |commands: &[G::Command]| {
        runner.back_to(from);
        let state = &mut runner.host.session.state;
        let done = guard(|| {
            state.step(Tick(from.tick() + 1), commands);
            let told = !state.told.asks.is_empty() || state.told.sounds.len() + state.told.log.len() > 0;
            let hash = state_hash(&state.game);
            for i in 2..10 {
                state.step(Tick(from.tick() + i), base);
            }
            (hash, state_hash(&state.game), told)
        });
        done.ok()
    };
    let without = after(base);
    let with: Vec<G::Command> = base.iter().chain(more).cloned().collect();
    without != after(&with)
}

/// Try each key and button in this state, and whether what comes of it changes anything.
pub fn effects<G: Game>(explorer: &mut Explorer<G>, node: &Arc<Node<G>>, all: &mut Effects) {
    if !node.restore(&mut explorer.runner) {
        return;
    }
    let from = explorer.runner.moment();
    let runner = &mut explorer.runner;
    let name = |command: &G::Command| variant(command).unwrap_or_else(|| "()".into());
    let asked = |runner: &mut Runner<G>, one: &Move| {
        runner.back_to(&from);
        let controls = &mut runner.host.session.controls;
        controls.end_tick();
        for (axis, value) in &one.axes {
            let _ = controls.push(axis, Some(*value));
        }
        for key in &one.held {
            let _ = controls.hold(key, None);
        }
        let mut commands = Vec::new();
        let controls = runner.host.session.controls.clone();
        guard(|| from.game().controls(&controls, &mut commands)).ok().map(|()| commands)
    };
    let Some(base) = asked(runner, &Move::wait(1)) else { return };
    let heard = node.seen.heard.clone();
    let axes = heard.axes.iter().map(|axis| Move { axes: vec![(axis.as_str().into(), 1.)], ..Move::wait(1) });
    let keys = heard.actions.iter().map(|key| Move { held: vec![key.as_str().into()], ..Move::wait(1) });
    for one in axes.chain(keys) {
        let Some(commands) = asked(runner, &one) else { continue };
        let key = one.axes.iter().map(|(name, _)| name).chain(&one.held).next().map(ToString::to_string);
        let entry = all.keys.entry(key.unwrap_or_default()).or_default();
        let new: Vec<G::Command> =
            commands.iter().filter(|one| !base.iter().any(|old| old.to_value() == one.to_value())).cloned().collect();
        entry.0 += 1;
        entry.1 += u32::from(!new.is_empty());
        for command in new {
            if all.does(&name(&command)) {
                continue;
            }
            let did = matters(runner, &from, &base, std::slice::from_ref(&command));
            let entry = all.commands.entry(name(&command)).or_default();
            *entry = (entry.0 + 1, entry.1 + u32::from(did));
        }
    }
    runner.back_to(&from);
    let keys_before = &runner.host.session.controls.bindings().clone();
    for widget in node.seen.widgets.iter().take(24) {
        if widget.role != agentengine_ui::Role::Button && widget.role != agentengine_ui::Role::MenuItem {
            continue;
        }
        runner.back_to(&from);
        let Ok(commands) = guard(|| runner.host.act(&widget.path, agentengine_ui::Act::Click)).and_then(|done| done)
        else {
            continue;
        };
        // Beside a command it can change the keys of the player, or only what the page shows.
        let own = runner.host.session.controls.bindings() != keys_before
            || runner.widgets().is_ok_and(|(after, _)| after != node.seen.widgets);
        let entry = all.widgets.entry(widget.path.to_string()).or_default();
        *entry = (entry.0 + 1, entry.1 + u32::from(!commands.is_empty() || own));
        for command in commands {
            let mut reader = agentengine_reflect::Reader::tolerant();
            if let Some(command) = G::Command::from_value(&command, &mut reader).filter(|one| !all.does(&name(one))) {
                let did = matters(runner, &from, &base, std::slice::from_ref(&command));
                let entry = all.commands.entry(name(&command)).or_default();
                *entry = (entry.0 + 1, entry.1 + u32::from(did));
            }
        }
    }
}
