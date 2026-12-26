//! `agentengine playtest`: bots that play a game much faster than people do, find what is broken, and tell how hard it
//! is. They need nothing from the game but its keys, its interface and its state, and use what
//! [`Game::playtest`](crate::Game::playtest) says.
//!
//! First they look around ([`explore`]): all together keep a list of the situations that they have seen, and each goes
//! back to one that promises something new. Then every suspicion is tried again and made as short as possible
//! ([`checks`]). In the end bots of several skills play to win ([`skill`]).
mod archive;
mod checks;
mod diary;
mod explore;
pub(crate) mod guest;
mod heads;
mod map;
pub(crate) mod moves;
mod player;
mod policy;
mod report;
mod rules;
mod runner;
mod sense;
mod skill;
#[cfg(test)]
mod tests;
mod values;
pub(crate) mod watch;

use crate::base::Base;
use crate::brief;
use crate::game::{Game, Settings};
use crate::tuning::Tuning;
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Value, json};
use agentengine_world::Random;
use archive::{Node, Seen};
use checks::{Effects, Finding};
use explore::{Explorer, Root, Shared, ask};
use moves::Move;
use report::Report;
use rules::{Rule, Rules};
use runner::{Pulse, Runner};
use sense::{Eyes, Paths};
use skill::{Play, Run, SKILLS, Worth};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

/// Maps that give their parts in the same order each time, or two runs of the same bot would not do the same.
type Order = std::hash::BuildHasherDefault<std::hash::DefaultHasher>;
type HashMap<K, V> = std::collections::HashMap<K, V, Order>;
type HashSet<T> = std::collections::HashSet<T, Order>;

/// What the command line wants to know.
#[derive(Clone, Debug)]
pub struct Options {
    pub seconds: f64,
    /// Bots at the same time.
    pub jobs: usize,
    pub seed: u64,
    /// Begin only here.
    pub scene: Option<String>,
    pub won: Option<String>,
    pub lost: Option<String>,
    pub deaths: Option<String>,
    pub score: Option<String>,
    pub progress: Option<String>,
    /// A value of the game, and what it shall be: the same bots play with each.
    pub compare: Option<(String, Vec<String>)>,
    /// Which numbers of the tables matter for how hard it is.
    pub values: bool,
    /// Only how hard it is: at most so many games of each skill, which get nearly all of the time.
    pub games: Option<usize>,
    /// Ticks after which a run is not won any more.
    pub limit: Option<u32>,
    /// Take pictures, which needs a graphics card.
    pub pictures: bool,
    /// Write the best game that was won into this file, as a recording or a script for `agentengine test`.
    pub keep: Option<PathBuf>,
    /// Tell one game, or how often it is won, and look for nothing.
    pub watch: Option<watch::Wish>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            seconds: 30.,
            jobs: 0,
            seed: 1,
            scene: None,
            won: None,
            lost: None,
            deaths: None,
            score: None,
            progress: None,
            compare: None,
            values: false,
            games: None,
            limit: None,
            pictures: true,
            keep: None,
            watch: None,
        }
    }
}

impl Options {
    pub fn read(text: &str) -> Result<Self> {
        let value: Value = agentengine_reflect::serde_json::from_str(text)
            .map_err(|e| Fault::new(format!("the options of the playtest are no JSON: {e}")))?;
        let word = |key: &str| value[key].as_str().map(str::to_owned);
        let list =
            |all: &Value| all.as_array().into_iter().flatten().filter_map(|v| Some(v.as_str()?.to_owned())).collect();
        let usual = Self::default();
        Ok(Self {
            seconds: value["time"].as_f64().unwrap_or(usual.seconds).max(1.),
            jobs: value["jobs"].as_u64().unwrap_or(0) as usize,
            seed: value["seed"].as_u64().unwrap_or(1),
            scene: word("scene"),
            won: word("won"),
            lost: word("lost"),
            deaths: word("deaths"),
            score: word("score"),
            progress: word("progress"),
            compare: word("compare").map(|key| (key, list(&value["with"]))),
            values: value["values"] == true,
            games: value["games"].as_u64().map(|n| n.clamp(1, 10_000) as usize),
            limit: value["limit"].as_u64().map(|n| n as u32),
            pictures: value["pictures"] != false,
            keep: word("keep").map(PathBuf::from),
            watch: watch::Wish::read(&value["watch"])?,
        })
    }
    /// Half of the processor, so that whoever works beside it does not notice much.
    fn bots(&self) -> usize {
        let all = std::thread::available_parallelism().map_or(4, usize::from);
        if self.jobs > 0 { self.jobs.min(64) } else { (all / 2).clamp(1, 16) }
    }
}

/// The states that the bots can go back to may take so much memory, in bytes.
const MEMORY: usize = 800 << 20;
/// A tick that takes longer than this will never end.
const FOREVER: Duration = Duration::from_secs(10);

/// What this program has in memory now, where the system can say it.
fn memory() -> Option<usize> {
    if cfg!(windows) {
        return None;
    }
    let me = std::process::id().to_string();
    let said = std::process::Command::new("ps").args(["-o", "rss=", "-p", &me]).output().ok()?;
    let kilobytes: usize = String::from_utf8(said.stdout).ok()?.trim().parse().ok()?;
    Some(kilobytes << 10)
}

/// Run work on some threads, each with a bot of its own, and look after ticks that never end.
fn together<G: Game, T: Send>(
    shared: &Shared<G>,
    jobs: usize,
    seed: u64,
    hang: &(dyn Fn(usize) + Sync),
    work: impl Fn(&mut Explorer<'_, G>, usize) -> T + Sync,
) -> Result<Vec<T>> {
    let pulses: Vec<Arc<Pulse>> = (0..jobs).map(|_| Arc::default()).collect();
    let left = AtomicUsize::new(jobs);
    std::thread::scope(|scope| {
        let threads: Vec<_> = pulses
            .iter()
            .enumerate()
            .map(|(me, pulse)| {
                let (work, left, pulse) = (&work, &left, pulse.clone());
                let thread = std::thread::Builder::new().name(format!("bot {me}")).stack_size(32 << 20);
                let tables = crate::tuning::apart();
                thread.spawn_scoped(scope, move || {
                    crate::tuning::go_on_with(tables);
                    let bot = Explorer::new(shared, me, seed.wrapping_mul(1009).wrapping_add(me as u64), Some(pulse));
                    let done = bot.and_then(|mut bot| {
                        bot.grid = shared.archive.lock().map(|archive| archive.grid.clone()).unwrap_or_default();
                        crate::crash::guard(|| work(&mut bot, me))
                    });
                    left.fetch_sub(1, Relaxed);
                    done
                })
            })
            .collect();
        while left.load(Relaxed) > 0 {
            std::thread::sleep(Duration::from_millis(20));
            for (me, pulse) in pulses.iter().enumerate() {
                if pulse.lasts(FOREVER) {
                    hang(me);
                }
            }
        }
        let mut all = Vec::new();
        for thread in threads {
            let done = thread.map_err(Fault::from)?.join();
            all.push(done.map_err(|_| Fault::new("a bot has ended before its time"))??);
        }
        Ok(all)
    })
}

/// The first state of the game or of one of its scenes, as the bots see it.
fn root<G: Game>(
    base: &Base,
    (number, root): (usize, Root),
    rules: &Rules,
    paths: &Arc<RwLock<Paths>>,
) -> Result<(Root, Arc<Node<G>>)> {
    let runner = Runner::<G>::begin(base.clone(), root.scene.as_deref(), root.seed)?;
    rooted(runner, (number, root), rules, paths)
}
/// The same, with a game that has begun already.
fn rooted<G: Game>(
    mut runner: Runner<G>,
    (number, root): (usize, Root),
    rules: &Rules,
    paths: &Arc<RwLock<Paths>>,
) -> Result<(Root, Arc<Node<G>>)> {
    let mut eyes = Eyes::new(paths.clone(), runner.host.session.base());
    // The first ticks make the ground solid and the like. Nobody wants to do that again each time that they go back.
    let start = runner.moment();
    let wait = Move::wait(2);
    if runner.play(&wait).broken.is_some() {
        runner.back_to(&start);
    }
    let facts = eyes.facts(runner.game());
    let (said, place) = ask(runner.game(), rules, None);
    let widgets = runner.widgets()?.0;
    let seen = Seen { facts, place, said, widgets, heard: Arc::new(runner.heard()), ..Seen::default() };
    let seen = Arc::new(seen);
    let ticks = runner.tick() as u32;
    let node = |up, ticks, moment| {
        Arc::new(Node { up, root: number, ticks, moment: Mutex::new(Some(Arc::new(moment))), seen: seen.clone() })
    };
    let first = node(None, 0, start);
    let node = if ticks == 0 { first } else { node(Some((first, vec![wait])), ticks, runner.moment()) };
    Ok((root, node))
}

/// What the bots know before they begin.
struct Ground<G: Game> {
    settings: Settings,
    base: Base,
    rules: Rules,
    paths: Arc<RwLock<Paths>>,
    first: Runner<G>,
}

/// Read the files, begin a first game, and learn from it what counts.
fn ground<G: Game>(folder: &Path, options: &Options) -> Result<Ground<G>> {
    let settings = Settings::of::<G>();
    // As at any other start.
    crate::files::Files::new(folder, &settings.tables).read(true);
    let base = Base::open::<G>(folder)?;
    let first = Runner::<G>::begin(base.clone(), options.scene.as_deref(), options.seed)?;
    let mut rules = Rules::default();
    for (own, text) in [
        (&mut rules.won, &options.won),
        (&mut rules.lost, &options.lost),
        (&mut rules.deaths, &options.deaths),
        (&mut rules.score, &options.score),
        (&mut rules.progress, &options.progress),
    ] {
        *own = text.as_ref().map(|text| Rule::parse(text, first.game())).transpose()?;
    }
    let (rules, paths) = marks(first.game(), rules);
    Ok(Ground { settings, base, rules, paths, first })
}

/// What counts in a game, as far as nobody has said it, and where its parts have their names.
fn marks<G: Game>(game: &G, mut rules: Rules) -> (Rules, Arc<RwLock<Paths>>) {
    let said = ask(game, &Rules::default(), None).0;
    rules.guess::<G>(&said);
    let mut paths = Paths::default();
    if let Some(place) = game.world().and_then(|world| brief::place(game, world)) {
        paths.world = format!("{place}/");
    }
    paths.without.extend(rules.deaths.iter().map(|rule| rule.path.clone()));
    (rules, Arc::new(RwLock::new(paths)))
}

/// Play the game in all ways, and tell what came out.
pub fn playtest<G: Game>(folder: &Path, options: &Options) -> Result<Value> {
    let began = Instant::now();
    let share = |part: f64| began + Duration::from_secs_f64(options.seconds * part);
    let jobs = options.bots();
    let Ground { settings, base, rules, paths, first } = ground::<G>(folder, options)?;
    let names = base.names::<G>();
    if let Some((key, all)) = &options.compare {
        values::can_compare(&base, &settings.tables, (key, all), first.game())?;
    }
    let bytes = first.host.session.save().len();
    drop(first);
    let small = memory().unwrap_or(0);

    let mut roots =
        vec![root::<G>(&base, (0, Root { scene: options.scene.clone(), seed: options.seed }), &rules, &paths)?];
    let (mut refused, mut scenes) = (Vec::new(), Vec::new());
    if options.scene.is_none() {
        for name in names.iter().take(24) {
            match root::<G>(
                &base,
                (roots.len(), Root { scene: Some(name.clone()), seed: options.seed }),
                &rules,
                &paths,
            ) {
                Ok(root) => {
                    scenes.push(name.clone());
                    roots.push(root);
                }
                Err(fault) => refused.push((name.clone(), fault)),
            }
        }
    }
    // A guess until it can be measured: in memory a state is larger than as text.
    let room = (MEMORY / (bytes * 12 + 4096)).clamp(48, 20_000);
    let shared = Shared::<G>::new(base.common(), roots, rules, paths, room, jobs);
    let mut report = Report::new::<G>(folder, options, &base, scenes);
    for (name, fault) in refused {
        // A scene file that others include is none that a game starts with.
        if base.own_names::<G>().contains(&name) || fault.cause.contains("panicked") {
            let mut finding =
                Finding::new("crash", true, format!("the scene `{name}` does not start: {}", fault.cause));
            finding.more.extend((!fault.file.is_empty()).then(|| format!("at {}:{}", fault.file, fault.line)));
            report.findings.push(finding);
        }
    }

    // A tick that never ends takes its thread along, so the whole program ends with it.
    let known = Mutex::new(report.clone());
    let hang = |me: usize| {
        let Ok(mut report) = known.lock() else { return };
        let mut finding = Finding::new("hang", true, "a tick never ends");
        finding
            .more
            .push("the bots gave up after 10 s of computing the same tick, and with it on everything else".into());
        if let Some(Ok(doing)) = shared.doing.get(me).map(Mutex::lock)
            && let Some((node, moves)) = doing.as_ref()
        {
            finding.way = Some((node.root, node.moves().into_iter().chain(moves.iter().cloned()).collect()));
        }
        report.findings.insert(0, finding);
        println!("{}", report.clone().finish(&shared, began));
        std::process::exit(0);
    };

    // Look around.
    let playing = options.compare.is_some() || options.values;
    let only = options.games.is_some();
    // Without an end or a count there is nothing to play for, and more time to look.
    let can = report.can_be_played(&shared);
    let until = share(if playing || can && only {
        0.35
    } else if can {
        0.5
    } else {
        0.75
    });
    let done = AtomicUsize::new(0);
    let counts = together(&shared, jobs, options.seed, &hang, |bot, me| {
        bot.runner.host.session.counted = Some(Default::default());
        if me == 0 {
            // One of them also keeps order. In the beginning often, for the first facts decide what is worth a look.
            let mut pause = Duration::from_millis(60);
            while Instant::now() < until && done.load(Relaxed) == 0 {
                bot.explore(until.min(Instant::now() + pause));
                shared.sort();
                if let (Some(now), Ok(mut archive)) = (memory(), shared.archive.lock()) {
                    archive.fit(now.saturating_sub(small), MEMORY);
                }
                if shared.is_done() && began.elapsed().as_secs_f64() > options.seconds * 0.1 {
                    done.store(1, Relaxed);
                }
                pause = (pause * 2).min(Duration::from_millis(1500));
            }
        } else {
            while Instant::now() < until && done.load(Relaxed) == 0 {
                bot.explore(until.min(Instant::now() + Duration::from_millis(250)));
            }
        }
        bot.runner.host.session.counted.take().unwrap_or_default()
    })?;
    for (name, count) in counts.into_iter().flatten() {
        *report.sent.entry(name).or_default() += count;
    }
    report.looked = began.elapsed();
    report.finished = done.load(Relaxed) == 1;
    if let Ok(mut known) = known.lock() {
        known.clone_from(&report);
    }

    check(
        &shared,
        options,
        jobs,
        &hang,
        &mut report,
        share(if only && !playing {
            // Only what is broken is told.
            0.
        } else if playing {
            0.5
        } else if can {
            0.7
        } else {
            0.95
        }),
    )?;

    report.checked = began.elapsed().saturating_sub(report.looked);
    // Play to win.
    let pace =
        shared.who.read().ok().and_then(|who| who.as_ref().map(|(_, far)| f64::from(player::TRY) / far.max(1e-6)));
    let learned = shared.archive.lock().map(|archive| Worth::of(&archive, pace.unwrap_or(0.)));
    let (worth, ends) = learned.map_err(|_| Fault::new("the bots have ended before their time"))?;
    let worth = if can {
        let until = Instant::now() + Duration::from_secs_f64(options.seconds * 0.05);
        let worth = Mutex::new(worth);
        together(&shared, 1, options.seed, &hang, |bot, _| {
            worth.lock().map(|mut worth| worth.learn(bot, &ends, until)).unwrap_or_default();
        })?;
        let mut worth = worth.into_inner().unwrap_or_default();
        if worth.has_things() {
            // Which of the things that somebody took on the way does the end need? Good players go there without them.
            let blind = worth.blind();
            let limit = (worth.far.unwrap_or(0.) * 1.5) as u32 + 600;
            let until = Instant::now() + Duration::from_secs_f64(options.seconds * 0.1);
            let all = runs(&shared, options, (jobs, &hang), &blind, (&[2], jobs * 2), limit, until)?;
            worth.leave(all.into_iter().flat_map(|run| run.left));
        }
        worth
    } else {
        worth
    };
    // Nobody knows how much longer a game takes that no bot has won.
    let least = if worth.is_won { 1800. } else { 7200. };
    let limit = options.limit.unwrap_or_else(|| (worth.far.unwrap_or(0.) * 4.).clamp(least, 18_000.) as u32);
    report.limit = limit;
    if can {
        let now = Instant::now();
        let play = |skills: &[usize], limit: u32, until: Instant| {
            let most = options.games.map_or(usize::MAX, |games| games * skills.len());
            runs(&shared, options, (jobs, &hang), &worth, (skills, most), limit, until)
        };
        if let Some((key, all)) = &options.compare {
            report.compared = values::compare(&shared, &settings.tables, (key, all), limit, share(1.), &play)?;
        } else if options.values {
            report.values = values::matter(&shared, &settings, limit, share(1.), &play)?;
        }
        if !playing {
            report.runs = play(&[2, 1, 0], limit, share(1.))?;
        }
        report.played = now.elapsed();
    }
    report.pictures(&shared, options);
    Ok(report.finish(&shared, began))
}

/// Try every suspicion again.
fn check<G: Game>(
    shared: &Shared<G>,
    options: &Options,
    jobs: usize,
    hang: &(dyn Fn(usize) + Sync),
    report: &mut Report,
    until: Instant,
) -> Result<()> {
    enum Job<G: Game> {
        Broken(String),
        Trap(HashSet<(u64, Option<[i32; 3]>)>, Vec<Arc<Node<G>>>),
        Again(Arc<Node<G>>),
        Growth(Arc<Node<G>>, bool),
        Slow,
        Effects(Vec<Arc<Node<G>>>),
    }
    let mut all: Vec<Job<G>> = Vec::new();
    if let Ok(broken) = shared.broken.lock() {
        // Those that come often are more likely one of many reasons of the others.
        let mut names: Vec<_> = broken.iter().map(|(name, one)| (one.ticks, name.clone())).collect();
        names.sort();
        all.extend(names.into_iter().take(12).map(|(_, name)| Job::Broken(name)));
    }
    let traps = checks::suspects(shared);
    let (firsts, nodes, long) = {
        let archive = shared.archive.lock().map_err(|_| Fault::new("the bots have ended before their time"))?;
        let mut nodes: Vec<Arc<Node<G>>> = archive.cells.iter().map(|cell| cell.node.clone()).collect();
        let firsts: Vec<_> =
            archive.roots.iter().filter_map(|all| Some(nodes[*all.first()? as usize].clone())).collect();
        let mut random = Random::new(options.seed ^ 77);
        random.shuffle(&mut nodes);
        let mut long = nodes.clone();
        long.retain(|node| node.ticks < 12_000);
        long.sort_by_key(|node| std::cmp::Reverse(node.ticks));
        long.truncate(jobs.clamp(2, 6));
        (firsts, nodes, long)
    };
    all.extend(long.into_iter().map(Job::Again));
    all.push(Job::Slow);
    // From the usual start, and from where the game is played.
    let is_played = |seen: &archive::Seen| !policy::is_menu(seen) && !seen.is_over();
    let played = nodes.iter().find(|node| node.root == 0 && node.ticks > 0 && is_played(&node.seen));
    for waits in [true, false] {
        all.extend(played.into_iter().chain(firsts.first()).take(1).map(|node| Job::Growth(node.clone(), waits)));
    }
    let sample = nodes.len().min(480);
    all.extend(nodes[..sample].chunks(sample.div_ceil(jobs * 2).max(1)).map(|part| Job::Effects(part.to_vec())));
    all.extend(traps.into_iter().map(|(spots, nodes)| Job::Trap(spots, nodes)));
    let (next, found, effects) = (AtomicUsize::new(0), Mutex::new(Vec::new()), Mutex::new(Effects::default()));
    // The checks of one kind come one after the other, and what they find is told in this order.
    together(shared, jobs, options.seed ^ 5, hang, |bot, _| {
        loop {
            let number = next.fetch_add(1, Relaxed);
            let Some(job) = all.get(number) else { return };
            let late = Instant::now() > until;
            let mut some = Vec::new();
            match job {
                // Mistakes are always told, and with more time also in few steps.
                Job::Broken(name) => {
                    some.extend(checks::broken(bot, name, until.max(Instant::now() + Duration::from_millis(400))))
                }
                _ if late => {}
                Job::Trap(spots, nodes) => some.extend(checks::trap(bot, spots.clone(), nodes, until)),
                Job::Again(node) => some.extend(checks::same_again(bot, node, until).ok().flatten()),
                Job::Growth(node, waits) => some.extend(checks::growth(bot, node, *waits, 24_000, until)),
                Job::Slow => some.extend(checks::slow(bot, until)),
                Job::Effects(nodes) => {
                    let mut own = Effects::default();
                    for node in nodes {
                        if Instant::now() > until {
                            break;
                        }
                        checks::effects(bot, node, &mut own);
                    }
                    if let Ok(mut effects) = effects.lock() {
                        effects.merge(own);
                    }
                }
            }
            if let Ok(mut found) = found.lock() {
                found.extend(some.into_iter().map(|one| (number, one)));
            }
        }
    })?;
    let mut found = found.into_inner().unwrap_or_default();
    found.sort_by_key(|(number, _)| *number);
    report.take(found.into_iter().map(|(_, finding)| finding));
    report.effects = effects.into_inner().unwrap_or_default();
    Ok(())
}

/// Many games of bots with these skills, but not more than so many. Each skill gets the same seeds.
fn runs<G: Game>(
    shared: &Shared<G>,
    options: &Options,
    (jobs, hang): (usize, &(dyn Fn(usize) + Sync)),
    worth: &Worth,
    (skills, most): (&[usize], usize),
    limit: u32,
    until: Instant,
) -> Result<Vec<Run>> {
    let next = AtomicUsize::new(0);
    let began = Instant::now();
    // What has begun may end, or only the short games would count.
    let late = until;
    let until = began + until.saturating_duration_since(began).mul_f64(0.7);
    let scene = shared.roots[0].scene.clone();
    let all = together(shared, jobs, options.seed ^ 9, hang, |bot, _| {
        let mut own: Vec<Run> = Vec::new();
        loop {
            let number = next.fetch_add(1, Relaxed);
            if Instant::now() > until || number >= most {
                return own;
            }
            let skill = skills[number % skills.len()];
            let seed = options.seed + (number / skills.len()) as u64;
            // The hands of a bot are chance too, and the same for the same game.
            bot.policy.random = Random::new(seed * 31 + skill as u64);
            let Ok(mut start) = Runner::<G>::begin(bot.runner.host.session.base().clone(), scene.as_deref(), seed)
            else {
                continue;
            };
            if let Some((path, value)) = shared.change.read().ok().and_then(|change| change.clone()) {
                let game = &mut start.host.session.state.game;
                for (path, _) in agentengine_reflect::find(game, &path).unwrap_or_default() {
                    let _ = agentengine_reflect::write(game, &path, &value);
                }
            }
            let start = start.moment();
            if let Ok(mut run) = Play::run(bot, worth, (skill, SKILLS[skill]), &start, limit, late) {
                // The moves of a thousand games would fill the memory.
                match own.iter_mut().find(|old| !old.moves.is_empty()) {
                    Some(best) if run.is_better(best) => best.moves = Vec::new(),
                    Some(_) => run.moves = Vec::new(),
                    None => {}
                }
                own.push(run);
            }
        }
    })?;
    let mut all: Vec<Run> = all.into_iter().flatten().collect();
    all.sort_by_key(|run| (run.skill, run.seed));
    Ok(all)
}

/// For the program of a game: one line of JSON.
pub fn program<G: Game>(folder: &Path, text: &str, draws: bool) -> Value {
    let read = Options::read(text).map(|all| Options { pictures: all.pictures && draws, ..all });
    let done = read.and_then(|options| match &options.watch {
        Some(wish) => watch::watch::<G>(folder, &options, wish),
        None => playtest::<G>(folder, &options),
    });
    done.unwrap_or_else(|fault| json!({"fault": fault.to_string()}))
}

/// The theme of the interface is a table too, and no number in it makes a game harder.
fn is_theme(settings: &Settings, path: &str) -> bool {
    settings.theme.is_some_and(|theme: &Tuning<_>| agentengine_core::Reload::path(theme) == path)
}
