//! The result on one page, as JSON, and as files that repeat every finding.
use super::checks::{Effects, Finding, length, many, show};
use super::explore::Shared;
use super::map::{self, Marks};
use super::moves::script;
use super::runner::Runner;
use super::skill::{Run, SKILLS, is_luck, is_noise, median};
use super::values::{Compared, Matters};
use super::{Options, checks};
use crate::base::Base;
use crate::game::Game;
use crate::picture::Shot;
use agentengine_core::{Fault, Vec3};
use agentengine_reflect::{Reflect, Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct Report {
    title: String,
    /// `.x/playtest` of the game, and the same as a path from there.
    out: PathBuf,
    shown: String,
    scene: Option<String>,
    seed: u64,
    jobs: usize,
    /// The scenes in which bots began, beside the usual start.
    scenes: Vec<String>,
    /// Those that the game takes care of itself.
    own_scenes: Vec<String>,
    /// Those that are a part of others.
    included: Vec<String>,
    commands: Vec<&'static str>,
    pub findings: Vec<Finding>,
    pub effects: Effects,
    /// How often each command came while the bots looked around.
    pub sent: BTreeMap<String, u32>,
    pub looked: Duration,
    pub checked: Duration,
    /// How long the games took in which they wanted to win.
    pub played: Duration,
    /// They stopped before the time was over, for there was nothing new.
    pub finished: bool,
    pub limit: u32,
    pub runs: Vec<Run>,
    pub compared: Compared,
    pub values: Matters,
    maps: Vec<String>,
    /// What became of the best game.
    best: Vec<String>,
}

/// `2:05` of a game.
pub fn clock(ticks: f64) -> String {
    let seconds = (ticks / 60.).round() as u64;
    if seconds >= 3600 {
        format!("{} h {:02} min", seconds / 3600, seconds % 3600 / 60)
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}
pub fn number(value: f64) -> String {
    // Without the sign of a zero.
    let value = (value * 10.).round() / 10. + 0.;
    if value.fract() == 0. || value.abs() >= 100. { format!("{value:.0}") } else { format!("{value:.1}") }
}
pub fn percent(part: usize, of: usize) -> String {
    format!("{:.0} %", 100. * part as f64 / of.max(1) as f64)
}
fn percent_of(share: f64) -> String {
    format!("{:.0} %", 100. * share)
}
/// Several names, and how many more there are.
fn list(names: &[String], most: usize) -> String {
    let mut text = names.iter().take(most).cloned().collect::<Vec<_>>().join(", ");
    if names.len() > most {
        let _ = write!(text, " and {} more", names.len() - most);
    }
    text
}

impl Report {
    pub fn new<G: Game>(folder: &Path, options: &Options, base: &Base, scenes: Vec<String>) -> Self {
        let out = folder.join(".x/playtest");
        // Only what an earlier playtest has written.
        for file in std::fs::read_dir(&out).into_iter().flatten().flatten() {
            let path = file.path();
            if path.extension().is_some_and(|end| end == "play" || end == "png") {
                let _ = std::fs::remove_file(path);
            }
        }
        Self {
            title: base.title.to_string(),
            out,
            shown: ".x/playtest".into(),
            scene: options.scene.clone(),
            seed: options.seed,
            jobs: options.bots(),
            scenes,
            own_scenes: base.own_names::<G>(),
            included: base.included(),
            commands: G::Command::variant_names().to_vec(),
            findings: Vec::new(),
            effects: Effects::default(),
            sent: BTreeMap::new(),
            looked: Duration::ZERO,
            checked: Duration::ZERO,
            played: Duration::ZERO,
            finished: false,
            limit: 0,
            runs: Vec::new(),
            compared: Compared::default(),
            values: Matters::default(),
            maps: Vec::new(),
            best: Vec::new(),
        }
    }

    /// Add findings, each kind of the same once.
    pub fn take(&mut self, all: impl Iterator<Item = Finding>) {
        for finding in all {
            let same = |own: &Finding| {
                let near = match (own.place, finding.place) {
                    (Some(a), Some(b)) => a.distance_to(b) < 6.,
                    (a, b) => a == b && own.text == finding.text,
                };
                own.kind == finding.kind && (own.text == finding.text || near || finding.kind == "falls forever")
            };
            let once = ["growth", "slow", "not deterministic", "not saved"].contains(&finding.kind);
            if self.findings.iter().any(|own| same(own) || once && own.kind == finding.kind) {
                continue;
            }
            self.findings.push(finding);
        }
    }

    /// Whether the game has an end or a count that bots can play for.
    pub fn can_be_played<G: Game>(&self, shared: &Shared<G>) -> bool {
        let said = checks::first(shared, 0).map(|start| super::ask(start.game(), &shared.rules, None).0);
        said.is_some_and(|said| {
            said.won.is_some() || said.lost.is_some() || said.score.is_some() || said.progress.is_some()
        })
    }

    /// What follows from everything together.
    fn conclude<G: Game>(&mut self, shared: &Shared<G>) {
        // What was there from the start, that nobody came near although they came to others of its kind.
        let missed = self.missed(shared);
        let archive = shared.archive.lock();
        let Ok(archive) = archive else { return };
        let says_won = archive.cells.first().is_some_and(|cell| cell.node.seen.said.won.is_some());
        let won = shared.won.lock().is_ok_and(|won| won.is_some()) || self.runs.iter().any(|run| run.won);
        if says_won && !won && self.compared.with.is_empty() && self.values.all.is_empty() {
            let (done, stuck) = (self.finished || archive.is_done(), archive.is_stuck());
            let how = shared.rules.won.as_ref().map(|rule| format!(", which is {}", rule.text())).unwrap_or_default();
            let (cells, moves) = (thousands(archive.cells.len() as u64), thousands(archive.visits));
            let mut finding = if done {
                let text = format!("nobody can win{how}: the bots have seen all that they can reach");
                Finding::new("never won", true, text)
            } else if stuck && !missed.is_empty() {
                let text = format!("nobody can win{how}, it seems: no way leads to {}", list(&missed, 3));
                Finding::new("never won", true, text)
            } else {
                Finding::new("not won yet", false, format!("no bot has won{how}"))
            };
            finding.more.push(if done {
                let rest = thousands(archive.visits - archive.last_new);
                format!("{cells} situations, and nothing new in the last {rest} of {moves} moves")
            } else if stuck {
                format!("no new place and no progress in the second half of {moves} moves: look whether it can be won")
            } else {
                "they still found new places at the end: give them more `--time`, or a goal in `Game::playtest`".into()
            });
            let told = archive.cells.iter().filter_map(|cell| cell.node.seen.said.progress);
            let most = told.chain(self.runs.iter().filter_map(|run| run.progress)).reduce(f64::max);
            let score = self.runs.iter().filter_map(|run| run.score).fold(archive.best, f64::max);
            match most {
                Some(most) => finding.more.push(format!("they came to a progress of {}", number(most))),
                None if score > 0. => finding.more.push(format!("they came to a score of {}", number(score))),
                None => {}
            }
            self.findings.push(finding);
        }
        // What was tried often enough and has never done anything.
        for (what, all) in
            [("command", &self.effects.commands), ("key", &self.effects.keys), ("button", &self.effects.widgets)]
        {
            let without: Vec<String> = all
                .iter()
                .filter(|(_, (tries, did))| *did == 0 && *tries >= if what == "button" { 2 } else { 8 })
                .map(|(name, (tries, _))| format!("`{name}` ({tries} times)"))
                .collect();
            if !without.is_empty() {
                let bad = what != "key";
                let does = match what {
                    "command" => "changes nothing",
                    "key" => "sends no command",
                    _ => "does nothing",
                };
                let text = match without.len() {
                    1 => format!("the {what} {} {does}, wherever it was tried", without[0]),
                    _ => format!("each {what} of these {does}, wherever it was tried: {}", list(&without, 6)),
                };
                self.findings.push(Finding::new("no effect", bad, text));
            }
        }
        // Whoever begins in one scene does not see the rest.
        if self.scene.is_some() {
            return self.order();
        }
        let known = |name: &&&str| !self.sent.contains_key(**name) && !self.effects.commands.contains_key(**name);
        let never: Vec<String> = self.commands.iter().filter(known).map(|name| format!("`{name}`")).collect();
        if !never.is_empty() {
            let text = format!("no key and no button has sent the command {}", list(&never, 8));
            self.findings.push(Finding::new("never sent", false, text));
        }
        // Everybody waits a little for a level, but not long.
        if let (Ok(loading), Ok(levels)) = (shared.loading.lock(), shared.levels.lock())
            && loading.0 > Duration::from_millis(200)
        {
            let name = levels.get(loading.1).map(|names| names.join(", ")).filter(|name| !name.is_empty());
            let name = name.map_or("a level".into(), |name| format!("`{name}`"));
            let text = format!(
                "a tick that begins {name} took up to {:.0} ms in this build, with {} at once",
                loading.0.as_secs_f64() * 1e3,
                many(self.jobs, "bot")
            );
            self.findings.push(Finding::new("loading", false, text));
        }
        // The keys that nobody listens to.
        if let Some(start) = archive.cells.first().and_then(|cell| cell.node.moment.lock().ok()?.clone()) {
            drop(start);
            let bindings = crate::game::Settings::of::<G>().bindings;
            let heard = |name: &String| {
                archive
                    .cells
                    .iter()
                    .any(|cell| cell.node.seen.heard.actions.contains(name) || cell.node.seen.heard.axes.contains(name))
            };
            let unheard: Vec<String> = bindings
                .actions()
                .keys()
                .chain(bindings.axes().keys())
                .filter(|name| !heard(name))
                .map(|name| format!("`{name}`"))
                .collect();
            if !unheard.is_empty() {
                let text = format!("the game never asked for the action {}, which has keys", list(&unheard, 8));
                self.findings.push(Finding::new("never asked", false, text));
            }
        }
        if let Ok(seen) = shared.scenes.lock()
            && self.scene.is_none()
            && !seen.is_empty()
        {
            let missing: Vec<String> = self
                .scenes
                .iter()
                .filter(|name| !seen.contains(*name) && !self.own_scenes.contains(name))
                .filter(|name| !self.included.contains(name))
                .map(|name| format!("`{name}`"))
                .collect();
            if !missing.is_empty() {
                let text = format!("the scene {} was never reached from the start", list(&missing, 8));
                self.findings.push(Finding::new("never seen", false, text));
            }
        }
        if let Ok(paths) = shared.paths.read() {
            let mut fields: BTreeMap<String, (Vec<&'static str>, Vec<&'static str>)> = BTreeMap::new();
            for (id, fact) in archive.facts.iter().enumerate() {
                let Some(all) = paths.variants.get(&(id as u32)) else { continue };
                let name = &paths.names[id];
                // All entities with this component together.
                let field = match name.strip_prefix(&paths.world).filter(|_| !paths.world.is_empty()) {
                    Some(rest) => rest.split_once('/').map_or(rest, |(_, field)| field).to_owned(),
                    None => name.clone(),
                };
                let in_list = field.split('/').any(|part| part.starts_with(|c: char| c.is_ascii_digit()));
                if in_list || field.matches('/').count() > 2 || all.len() > 12 {
                    continue;
                }
                let entry = fields.entry(field).or_insert((all.to_vec(), Vec::new()));
                entry.1.extend(fact.values.iter().filter_map(|code| paths.variant(id as u32, *code)));
            }
            let mut never = Vec::new();
            for (field, (all, seen)) in fields {
                let missing: Vec<&str> = all.into_iter().filter(|name| !seen.contains(name)).collect();
                // One that never changes deep in something is a setting, and no part of the game.
                let changes = seen.iter().any(|name| *name != seen[0]) || !field.contains('/');
                if !missing.is_empty() && !seen.is_empty() && changes {
                    never.push(format!("`{field}` = {}", missing.join(" or ")));
                }
            }
            if !never.is_empty() {
                self.findings.push(Finding::new("never seen", false, list(&never, 6)));
            }
        }
        if let (Ok(near), Ok(levels)) = (shared.near.lock(), shared.levels.lock())
            && archive.grid.size > 0.
        {
            let reach = (archive.grid.size * 1.5).max(1.);
            // One entity with several components counts once, and a part of something not at all.
            let mut all: BTreeMap<usize, BTreeMap<&str, (f64, Vec3)>> = BTreeMap::new();
            for ((level, _, name), one) in near.iter().filter(|((.., name), _)| !name.contains('.')) {
                all.entry(*level).or_default().insert(name, *one);
            }
            for (level, all) in all {
                let count = all.len();
                let mut far: Vec<(&str, (f64, Vec3))> = all.into_iter().filter(|(_, (far, _))| *far > reach).collect();
                // The farthest say most about what is closed.
                far.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
                if far.is_empty() {
                    continue;
                }
                let told: Vec<String> = far
                    .iter()
                    .map(|(name, (far, at))| format!("`{name}` at {} ({} away)", show(*at), length(*far)))
                    .collect();
                let name = levels.get(level).map(|names| names.join(", ")).filter(|name| !name.is_empty());
                let name = name.map(|name| format!(" in `{name}`")).unwrap_or_default();
                let text = format!("{} of {count} things{name}: {}", far.len(), list(&told, 4));
                self.findings.push(Finding::new("never reached", false, text));
            }
        }
        drop(archive);
        self.order();
    }

    /// Things of the first state that nobody came near, although somebody did to others of the same kind: `coin-6`,
    /// when `coin-1` to `coin-5` are no secret.
    fn missed<G: Game>(&self, shared: &Shared<G>) -> Vec<String> {
        let Some(start) = checks::first(shared, 0) else { return Vec::new() };
        let size = shared.archive.lock().map(|archive| archive.grid.size).unwrap_or_default();
        let (Some(world), Ok(near)) = (start.game().world(), shared.near.lock()) else { return Vec::new() };
        let reach = (size * 1.5).max(1.);
        let kind = |name: &str| name.rsplit_once('-').map(|(kind, _)| kind.to_owned());
        let mut all: BTreeMap<&str, (&str, f64, Vec3)> = BTreeMap::new();
        for ((_, component, name), (far, at)) in near.iter().filter(|((.., name), _)| !name.contains('.')) {
            all.insert(name, (component, *far, *at));
        }
        let is_near = |own: &str, component: &str| {
            all.iter().any(|(name, (other, far, _))| {
                *far <= reach && component == *other && kind(name).is_some_and(|kind| kind == own)
            })
        };
        all.iter()
            .filter(|(name, (component, far, at))| {
                let stays =
                    |entity| crate::bot::position(world, entity).is_some_and(|there| there.distance_to(*at) < 1.);
                *far > reach
                    && world.find(name).is_some_and(stays)
                    && kind(name).is_some_and(|kind| is_near(&kind, component))
            })
            .map(|(name, (_, _, at))| format!("`{name}` at {}", show(*at)))
            .collect()
    }

    fn order(&mut self) {
        // What has to be repaired comes first, and crashes before everything.
        self.findings.sort_by_key(|one| (!one.bad, one.kind != "hang", one.kind != "crash", one.kind != "error"));
    }

    /// Write the scripts, and draw the maps.
    pub fn pictures<G: Game>(&mut self, shared: &Shared<G>, options: &Options) {
        self.conclude(shared);
        self.write();
        let Ok(mut runner) = Runner::<G>::begin(shared.base(), self.scene.as_deref(), self.seed) else { return };
        if options.pictures {
            for finding in self.findings.iter_mut().filter(|one| one.bad && one.place.is_some()).take(4) {
                let (Some((root, moves)), Some(file)) = (&finding.way, &finding.file) else { continue };
                let Some(start) = checks::first(shared, *root) else { continue };
                runner.back_to(&start);
                if runner.play_all(moves).broken.is_some() {
                    continue;
                }
                let name = file.replace(".play", ".png");
                let shot = Shot::new([960, 540]);
                let Ok(picture) = crate::crash::guard(|| runner.host.take(&shot)).and_then(|done| done) else { break };
                if picture.write_png(self.out.join(name.rsplit('/').next().unwrap_or_default())).is_ok() {
                    finding.picture = Some(name);
                }
            }
        }
        self.draw(shared, &mut runner, options.pictures);
        self.keep(shared, options);
    }

    /// The best game as a script, to look at it, and as a test if somebody wants to have it.
    fn keep<G: Game>(&mut self, shared: &Shared<G>, options: &Options) {
        let runs = self.runs.iter().filter(|run| !run.moves.is_empty());
        let mut best = runs.reduce(|a, b| if b.is_better(a) { b } else { a }).cloned();
        let mut who =
            best.as_ref().map(|run| format!("a player of the skill `{}`", SKILLS[run.skill].name)).unwrap_or_default();
        // Who only looks around tries much more, and sometimes comes to the end that nobody else has found.
        if best.as_ref().is_none_or(|run| !run.won)
            && let Ok(won) = shared.won.lock()
            && let Some((node, _)) = won.as_ref().filter(|(node, _)| node.root == 0)
        {
            let run = Run { seed: self.seed, won: true, ticks: node.ticks, moves: node.moves(), ..Run::default() };
            (best, who) = (Some(run), "a bot that only looked around".into());
        }
        let Some(run) = best else { return };
        let mut start = self.scene.iter().map(|scene| format!("--scene {scene} ")).collect::<String>();
        if run.seed != 1 {
            let _ = write!(start, "--seed {} ", run.seed);
        }
        let time = clock(run.ticks.into());
        let how = match run.progress {
            _ if run.won => format!("won in {time} by {who}"),
            Some(far) => format!("not won, with a progress of {} by {who}", number(far)),
            None => format!("not won, in {time} by {who}"),
        };
        let file = format!("{}/best.play", self.shown);
        let command = format!("agentengine run {start}{file}");
        let moves = script(&run.moves);
        if std::fs::write(self.out.join("best.play"), format!("# The best game: {how}\n# {command}\n{moves}")).is_err()
        {
            return;
        }
        self.best.push(format!("Best game  {how}: {command}"));
        let Some(file) = &options.keep else { return };
        let shown = file.strip_prefix(self.out.ancestors().nth(2).unwrap_or(&self.out)).unwrap_or(file).display();
        self.best.push(if !run.won {
            format!("           {shown} is not written, for no bot has won")
        } else {
            match self.kept(shared, &run, file, &start, &moves) {
                Ok(()) => format!("           it is kept in {shown}, and `agentengine test` plays it"),
                Err(fault) => format!("           {shown} is not written: {}", fault.cause),
            }
        });
    }

    fn kept<G: Game>(
        &self,
        shared: &Shared<G>,
        run: &Run,
        file: &Path,
        start: &str,
        moves: &str,
    ) -> agentengine_core::Result<()> {
        let mut runner = Runner::<G>::begin(shared.base(), self.scene.as_deref(), run.seed)?;
        runner.host.session.record()?;
        runner.play_all(&run.moves);
        if super::ask(runner.game(), &shared.rules, None).0.won != Some(true) {
            return Err(Fault::new("the same keys did not win again, so the game is not deterministic"));
        }
        let bytes = if file.extension().is_some_and(|end| end == "replay") {
            runner.host.session.finish()?.to_bytes()
        } else {
            let start = if start.is_empty() { String::new() } else { format!("start {}\n", start.trim_end()) };
            let won = shared.rules.is_won().map(|rule| format!("expect {}\n", rule.text().replace('`', "")));
            let won =
                won.unwrap_or_else(|| "# Only the code of the game knows that it is won: `expect` it here.\n".into());
            format!("# A game that a bot has won.\n{start}{moves}{won}").into_bytes()
        };
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        Ok(std::fs::write(file, bytes)?)
    }

    fn draw<G: Game>(&mut self, shared: &Shared<G>, runner: &mut Runner<G>, graphics: bool) {
        let names = shared.levels.lock().map(|levels| levels.clone()).unwrap_or_default();
        let Ok(archive) = shared.archive.lock() else { return };
        let mut levels: BTreeMap<usize, (Marks, std::sync::Arc<super::Node<G>>)> = BTreeMap::new();
        for cell in &archive.cells {
            let node = &cell.node;
            let Some(at) = node.seen.place.filter(|at| at.is_finite() && !archive.grid.is_outside(*at)) else {
                continue;
            };
            let entry = levels.entry(node.seen.level).or_insert_with(|| (Marks::default(), node.clone()));
            entry.0.been.push(at);
            if node.ticks < entry.1.ticks && node.root <= entry.1.root {
                entry.1 = node.clone();
            }
        }
        drop(archive);
        let all = self.runs.iter().chain(self.compared.with.iter().flat_map(|(_, runs)| runs));
        for run in all {
            for (level, at) in &run.deaths {
                if let Some((marks, _)) = levels.get_mut(level) {
                    marks.deaths.push(*at);
                }
            }
            if let (true, Some((level, at))) = (run.won, run.trail.last())
                && let Some((marks, _)) = levels.get_mut(level)
            {
                marks.won.push(*at);
            }
        }
        // Those in which most happened.
        let mut levels: Vec<_> =
            levels.into_iter().filter(|(_, (marks, _))| marks.been.len() > 8 || !marks.deaths.is_empty()).collect();
        levels.sort_by_key(|(_, (marks, _))| std::cmp::Reverse(marks.deaths.len() * 100 + marks.been.len()));
        for (i, (level, (mut marks, node))) in levels.into_iter().take(3).enumerate() {
            for (number, finding) in self.findings.iter().enumerate().filter(|(_, one)| one.bad) {
                let there = finding.way.as_ref().zip(finding.place);
                // A finding belongs to the level in which its way ends.
                if let Some(((root, moves), at)) = there
                    && let Some(start) = checks::first(shared, *root)
                {
                    runner.back_to(&start);
                    runner.play_all(moves);
                    if shared.level(runner.game(), 1) == level {
                        marks.found.push((at, (number + 1).to_string()));
                    }
                }
            }
            if !node.restore(runner) {
                continue;
            }
            let name = names.get(level).map(|names| names.join(", ")).filter(|names| !names.is_empty());
            let deaths = marks.deaths.len();
            let died = if self.runs.is_empty() { String::new() } else { format!(", {}", many(deaths, "death")) };
            marks.title = format!("{}: {} places{died}", name.unwrap_or_else(|| self.title.clone()), marks.been.len());
            let Ok(picture) = crate::crash::guard(|| map::draw(runner, &marks, graphics)).and_then(|done| done) else {
                continue;
            };
            let file = if i == 0 { "map.png".to_owned() } else { format!("map-{}.png", i + 1) };
            if std::fs::create_dir_all(&self.out).is_ok() && picture.write_png(self.out.join(&file)).is_ok() {
                self.maps.push(format!("{}/{file}", self.shown));
            }
        }
    }

    /// A script for every finding that has a way.
    fn write(&mut self) {
        let _ = std::fs::create_dir_all(&self.out);
        for (i, finding) in self.findings.iter_mut().enumerate() {
            let Some((root, moves)) = &finding.way else { continue };
            let file = format!("{}-{}.play", i + 1, finding.kind.replace(' ', "-"));
            let scene = if *root == 0 { self.scene.clone() } else { self.scenes.get(root - 1).cloned() };
            let mut start = String::new();
            if let Some(scene) = scene {
                let _ = write!(start, "--scene {scene} ");
            }
            if self.seed != 1 {
                let _ = write!(start, "--seed {} ", self.seed);
            }
            let path = format!("{}/{file}", self.shown);
            let run = format!("agentengine run {start}{path}");
            let text = format!("# {}: {}\n# {run}\n{}", finding.kind, finding.text.replace('\n', " "), script(moves));
            if std::fs::write(self.out.join(&file), text).is_ok() {
                finding.more.push(run);
                finding.file = Some(path);
            }
        }
    }

    /// Everything in lines and as data.
    pub fn finish<G: Game>(mut self, shared: &Shared<G>, began: Instant) -> Value {
        if self.findings.iter().any(|one| one.way.is_some() && one.file.is_none()) {
            self.write();
        }
        let (ticks, tries) = (shared.ticks.load(Relaxed), shared.tries.load(Relaxed));
        let seconds = began.elapsed().as_secs_f64();
        let mut lines = vec![format!(
            "{}: {} have played {} of it in {seconds:.0} s, {} times as fast as a person",
            self.title,
            many(self.jobs, "bot"),
            clock(ticks as f64),
            thousands((ticks as f64 / 60. / seconds) as u64),
        )];
        lines.extend(self.too_short(shared));
        let (bad, notes): (Vec<&Finding>, Vec<&Finding>) = self.findings.iter().partition(|one| one.bad);
        lines.push(String::new());
        lines.push(if bad.is_empty() {
            "Nothing is broken, as far as they came.".into()
        } else {
            many(bad.len(), "finding")
        });
        for finding in &bad {
            lines.push(format!("  {:<18}{}", finding.kind, finding.text));
            lines.extend(finding.more.iter().map(|more| format!("  {:<18}{more}", "")));
            lines.extend(finding.picture.iter().map(|file| format!("  {:<18}{file}", "")));
        }
        let mut data = json!({
            "game": G::NAME,
            "ok": bad.is_empty(),
            "findings": bad.iter().map(|one| self.value(one)).collect::<Vec<_>>(),
            "notes": notes.iter().map(|one| self.value(one)).collect::<Vec<_>>(),
        });
        lines.push(String::new());
        lines.push("Seen".into());
        let looked = self.looked.as_secs_f64();
        if let Ok(archive) = shared.archive.lock() {
            let places: std::collections::HashSet<_> =
                archive.cells.iter().filter_map(|cell| Some((cell.node.seen.level, cell.key.place?))).collect();
            let who = shared.who.read().ok().and_then(|who| who.as_ref().map(|(who, _)| who.name()));
            let place =
                if places.is_empty() { String::new() } else { format!(", {} places", thousands(places.len() as u64)) };
            let player = who.as_ref().map(|who| format!(" of `{who}`")).unwrap_or_default();
            let rest = 100. * (archive.visits - archive.last_new) as f64 / archive.visits.max(1) as f64;
            lines.push(format!(
                "  {} situations{place}{player}, from {} states a second; nothing new in the last {rest:.0} % of the moves",
                thousands(archive.cells.len() as u64),
                thousands((tries as f64 / looked.max(0.1)) as u64),
            ));
            data["seen"] = json!({"situations": archive.cells.len(), "places": places.len(), "player": who,
                "moves": shared.moves.load(Relaxed), "finished": self.finished || archive.is_done()});
        }
        for note in &notes {
            lines.push(format!("  {:<18}{}", note.kind, note.text));
            lines.extend(note.more.iter().map(|more| format!("  {:<18}{more}", "")));
        }
        self.played(shared, &mut lines, &mut data);
        self.compared(&mut lines, &mut data);
        self.matter(&mut lines, &mut data);
        if !self.maps.is_empty() {
            lines.push(String::new());
            lines.push(format!("Map  {}", self.maps.join(", ")));
        }
        lines.extend(self.best.iter().cloned());
        data["maps"] = json!(self.maps);
        let games = self.runs.len() + self.compared.with.iter().map(|(_, runs)| runs.len()).sum::<usize>();
        data["speed"] = json!({
            "seconds": seconds, "looked": looked, "checked": self.checked.as_secs_f64(),
            "played": self.played.as_secs_f64(), "bots": self.jobs, "ticks": ticks, "ticks_per_second": (ticks as f64 / seconds).round(),
            "tries": tries, "tries_per_second": (tries as f64 / looked.max(0.1)).round(), "runs": games,
            "runs_per_second": (games as f64 / self.played.as_secs_f64().max(0.1) * 10.).round() / 10.,
        });
        data["text"] = json!(lines);
        data
    }

    fn value(&self, one: &Finding) -> Value {
        json!({"kind": one.kind, "text": one.text, "more": one.more, "file": one.file, "picture": one.picture,
            "at": one.place.map(Vec3::to_array)})
    }

    fn played<G: Game>(&self, shared: &Shared<G>, lines: &mut Vec<String>, data: &mut Value) {
        let runs: Vec<&Run> = self.runs.iter().collect();
        if runs.is_empty() {
            return;
        }
        lines.push(String::new());
        let guesses = shared.rules.guesses();
        lines.push(format!(
            "Played to win, {} at most: {}, {:.1} a second",
            clock(self.limit.into()),
            many(runs.len(), "game"),
            runs.len() as f64 / self.played.as_secs_f64().max(0.1)
        ));
        lines.extend(table(&by_skill(&self.runs)));
        if !runs.iter().any(|run| run.won) {
            lines.extend(self.nearly(shared));
        }
        lines.extend(self.stands(shared));
        if runs.iter().any(|run| run.way.is_some_and(|way| way < 1.)) {
            lines.push("  way: how much of the shortest way to the end, that the bots know, they came".into());
        }
        let late = runs.iter().filter(|run| !run.cut && !run.won && !run.lost && run.ticks >= self.limit).count();
        if late > 0 {
            lines.push(format!(
                "  playing: neither won nor lost after {}. They are not too weak, `--limit {}s` lets them go on",
                clock(self.limit.into()),
                self.limit / 60 * 4
            ));
        }
        if runs.iter().any(|run| run.cut) {
            lines.push("  cut: the time of the bots was over before that of the game, so give more `--time`".into());
        }
        if !guesses.is_empty() {
            lines.push(format!("  guessed from names: {}; `Game::playtest` says it for sure", guesses.join(", ")));
        }
        let deaths = spots(&runs);
        let total: usize = deaths.iter().map(|(_, count)| count).sum();
        let died: u32 = runs.iter().map(|run| run.died).sum();
        if died as usize > total {
            lines.push(format!(
                "  the place of {} of {} is not known, and no map has them: `bot.player` tells who the player is",
                died as usize - total,
                many(died as usize, "death")
            ));
        }
        if total > 0 {
            let worst: Vec<String> = deaths
                .iter()
                .take(4)
                .map(|(at, count)| format!("{} ({})", show(*at), percent(*count, total)))
                .collect();
            lines.push(format!("  most die at {}", worst.join(", ")));
        }
        data["skills"] = summary(&self.runs);
        data["deaths"] =
            deaths.iter().take(20).map(|(at, count)| json!({"at": at.to_array(), "count": count})).collect();
        data["guessed"] = json!(guesses);
    }

    /// Most games had no time to come to an end, so nobody can say how hard it is. This comes before all else, with the
    /// time that would be enough for four games of each skill.
    fn too_short<G: Game>(&self, shared: &Shared<G>) -> Option<String> {
        let cut = self.runs.iter().filter(|run| run.cut).count();
        if cut * 2 <= self.runs.len() {
            return None;
        }
        let ticks: f64 = self.runs.iter().map(|run| f64::from(run.ticks)).sum();
        let speed = ticks / self.played.as_secs_f64().max(0.1);
        let best = shared.won.lock().ok().and_then(|won| won.as_ref().map(|(node, _)| f64::from(node.ticks)));
        let longest = self.runs.iter().map(|run| f64::from(run.ticks)).fold(0., f64::max);
        let game = best.map_or(longest * 3., |ticks| (ticks * 1.5).max(longest)).min(self.limit.into());
        // The share of the time that `--games` gives to them.
        let seconds = 12. * game / speed.max(1.) / 0.4;
        let what = if cut == self.runs.len() {
            "too short to tell anything about winning"
        } else {
            "too short to say how hard it is"
        };
        Some(format!(
            "The time was {what}: {cut} of {} were cut. `--games 4 --time {}m` is for them alone",
            many(self.runs.len(), "game"),
            (seconds / 60.).ceil().clamp(1., 60.)
        ))
    }

    /// A progress that nobody has ever brought above that of the start. The bots go by it before they go by the score.
    fn stands<G: Game>(&self, shared: &Shared<G>) -> Option<String> {
        let archive = shared.archive.lock().ok()?;
        let start = archive.cells.first()?.node.seen.said.progress?;
        let all = archive.cells.iter().filter_map(|cell| cell.node.seen.said.progress);
        let most = all.chain(self.runs.iter().filter_map(|run| run.progress)).fold(start, f64::max);
        (most <= start).then(|| {
            format!(
                "  `progress` was {} at the start and never more. The bots go to where it is highest, and do not look at the \
                 score while there is one: with a number that stands still they have no goal. Let it grow with each \
                 thing that brings a player nearer to the end, or leave it out",
                number(start)
            )
        })
    }

    /// Why nobody has won: how far each came, and what ended it.
    fn nearly<G: Game>(&self, shared: &Shared<G>) -> Vec<String> {
        let whats: [(&str, fn(&Run) -> Option<f64>); 2] =
            [("progress", |run| run.progress), ("score", |run| run.score)];
        let Some((name, what)) = whats.into_iter().find(|(_, what)| self.runs.iter().any(|run| what(run).is_some()))
        else {
            return Vec::new();
        };
        let mut told = Vec::new();
        for (i, skill) in SKILLS.iter().enumerate() {
            let own: Vec<&Run> = self.runs.iter().filter(|run| run.skill == i).collect();
            let Some(best) = own.iter().filter_map(|run| what(run)).reduce(f64::max) else { continue };
            let mut ends = Vec::new();
            for (how, count) in [
                ("lost", own.iter().filter(|run| run.lost).count()),
                ("out of time", own.iter().filter(|run| !run.lost).count()),
            ] {
                ends.extend((count > 0).then(|| format!("{count} {how}")));
            }
            told.push(format!("{} {} ({})", skill.name, number(best), ends.join(", ")));
        }
        let most = shared.archive.lock().ok().map(|archive| {
            let told = archive.cells.iter().filter_map(|cell| cell.node.seen.said.progress);
            told.reduce(f64::max)
        });
        let most = most.flatten().filter(|_| name == "progress");
        let most = most.map(|most| format!("; those who only looked around {}", number(most))).unwrap_or_default();
        vec![format!("  nobody has won. The farthest {name} of each: {}{most}", told.join(", "))]
    }

    fn compared(&self, lines: &mut Vec<String>, data: &mut Value) {
        let Some((first, base)) = self.compared.with.first() else { return };
        lines.push(String::new());
        lines.push(format!(
            "{}, with the same {} of {} at most for each",
            self.compared.what,
            many(base.len(), "game"),
            clock(self.compared.limit.into())
        ));
        for (value, runs) in &self.compared.with {
            lines.push(format!("  with {value}"));
            lines.extend(table(&by_skill(runs)));
        }
        if base.is_empty() {
            lines.push("  no game came to its end with each of them: give more `--time`, or less `--limit`".into());
        }
        for (value, runs) in self.compared.with[1..].iter().filter(|_| !base.is_empty()) {
            let won = |runs: &[Run]| (runs.iter().filter(|run| run.won).count(), runs.len());
            let (one, other) = (won(base), won(runs));
            let share = |(won, of): (usize, usize)| won as f64 / of.max(1) as f64;
            let how = match (is_luck(one, other), share(one) > share(other)) {
                (true, _) => format!("is won about as often as {first}"),
                (_, true) => format!("is harder than {first}"),
                _ => format!("is easier than {first}"),
            };
            lines.push(format!("  {value} {how}: {} instead of {}", percent(other.0, other.1), percent(one.0, one.1)));
            // The same seeds stand side by side, so each game is compared with its own twin.
            let mut changed = Vec::new();
            let all: [(&str, fn(&Run) -> Option<f64>); 5] = [
                ("deaths", |run| Some(run.died.into())),
                ("score", |run| run.score),
                ("progress", |run| run.progress),
                ("way", |run| run.way),
                ("seconds", |run| Some(f64::from(run.ticks) / 60.)),
            ];
            for (name, what) in all {
                let pairs: Vec<(f64, f64)> =
                    base.iter().zip(runs).filter_map(|(a, b)| Some((what(a)?, what(b)?))).collect();
                if !is_noise(&pairs.iter().map(|(a, b)| b - a).collect::<Vec<_>>()) {
                    let mean = |all: f64| all / pairs.len() as f64;
                    let mean = |all| if name == "way" { percent_of(mean(all)) } else { number(mean(all)) };
                    let (a, b) = pairs.iter().fold((0., 0.), |all, one| (all.0 + one.0, all.1 + one.1));
                    let (one, other) = (mean(a), mean(b));
                    // Who dies has lost, and that was told.
                    if one != other && !(name == "deaths" && pairs.iter().all(|(a, b)| a.max(*b) <= 1.)) {
                        changed.push(format!("{name} {other} instead of {one}"));
                    }
                }
            }
            lines.push(if changed.is_empty() {
                "    everything else differs no more than by luck".into()
            } else {
                format!("    on average, and more than by luck: {}", changed.join(", "))
            });
        }
        let all: Vec<Value> =
            self.compared.with.iter().map(|(value, runs)| json!({"value": value, "skills": summary(runs)})).collect();
        data["compared"] = json!({"what": self.compared.what, "with": all});
    }

    fn matter(&self, lines: &mut Vec<String>, data: &mut Value) {
        let Matters { all: values, skill, numbers, limit } = &self.values;
        if values.is_empty() {
            if *numbers > 0 {
                lines.push(String::new());
                lines.push("No game came to its end while a value was tried: give more `--time`".into());
            }
            return;
        }
        lines.push(String::new());
        lines.push(format!(
            "Which values matter, for bots of the skill `{}` in games of {} at most: the usual value, less and more",
            SKILLS[*skill].name,
            clock((*limit).into())
        ));
        let ways = values.iter().any(|one| one.way.iter().any(|way| *way > 0. && *way < 1.));
        let mut head = format!("  {:<28}{:>22}{:>20}{:>20}{:>18}", "", "value", "won", "time to win", "deaths");
        if ways {
            head += &format!("{:>18}", "way");
        }
        lines.push(head);
        for one in values.iter().take(12) {
            let three = |all: [String; 3]| all.join(" ");
            let share = |all: [f64; 3]| three(all.map(|n| format!("{:.0}%", n * 100.)));
            let mut line = format!(
                "  {:<28}{:>22}{:>20}{:>20}{:>18}",
                one.what,
                three(one.values.map(|n| ((n * 1000.).round() / 1000.).to_string())),
                share(one.won),
                three(one.ticks.map(|n| if n > 0. { clock(n) } else { "-".into() })),
                three(one.deaths.map(|n| format!("{n:.1}"))),
            );
            if ways {
                line += &format!("{:>18}", share(one.way));
            }
            lines.push(line);
        }
        let least = values.iter().map(|one| one.runs).min().unwrap_or(0);
        lines.push(format!(
            "  from {} or more for each; with few of them small differences are only luck",
            many(least, "game")
        ));
        if *numbers > values.len() {
            lines.push(format!(
                "  {} of {numbers} numbers were tried, from all parts of the tables; `--compare` asks for any one",
                values.len()
            ));
        }
        data["values"] = values
            .iter()
            .map(|one| {
                json!({"value": one.what, "tried": one.values, "won": one.won, "ticks": one.ticks, "deaths": one.deaths,
                "way": one.way, "runs": one.runs, "weight": one.weight()})
            })
            .collect();
    }
}

/// Where deaths are close to each other, the most first.
pub fn spots(runs: &[&Run]) -> Vec<(Vec3, usize)> {
    let mut all: Vec<(usize, Vec3, usize)> = Vec::new();
    for (level, at) in runs.iter().flat_map(|run| &run.deaths) {
        match all.iter_mut().find(|(own, there, _)| own == level && there.distance_to(*at) < 2.5) {
            Some((.., count)) => *count += 1,
            None => all.push((*level, *at, 1)),
        }
    }
    all.sort_by_key(|one| std::cmp::Reverse(one.2));
    all.into_iter().map(|(_, at, count)| (at, count)).collect()
}

/// The games of each skill.
fn by_skill(runs: &[Run]) -> Vec<(String, Vec<&Run>)> {
    let own = |i: usize| runs.iter().filter(|run| run.skill == i).collect::<Vec<_>>();
    let rows = SKILLS.iter().enumerate().map(|(i, skill)| (skill.name.to_owned(), own(i)));
    rows.filter(|(_, own)| !own.is_empty()).collect()
}

/// One line for each row.
pub fn table(rows: &[(String, Vec<&Run>)]) -> Vec<String> {
    let runs: Vec<&Run> = rows.iter().flat_map(|(_, own)| own.iter().copied()).collect();
    let wide = rows.iter().map(|(name, _)| name.chars().count() + 1).max().unwrap_or(0).max(12);
    let has = |what: fn(&Run) -> Option<f64>| runs.iter().any(|run| what(run).is_some());
    let (score, progress) = (has(|run| run.score), has(|run| run.progress));
    let mut names: Vec<&String> = runs.iter().flat_map(|run| run.values.iter().map(|(name, _)| name)).collect();
    names.sort();
    names.dedup();
    let cut = runs.iter().any(|run| run.cut);
    let mut head =
        format!("  {:<wide$}{:>6}{:>8}{:>8}{:>14}{:>10}", "", "games", "won", "lost", "time to win", "deaths");
    if cut {
        head += &format!("{:>6}", "cut");
    }
    // Whoever sees 8 % won and does not see these takes the game for far too hard.
    let late = |run: &&&Run| !run.cut && !run.won && !run.lost;
    let playing = runs.iter().any(|run| late(&run));
    if playing {
        head += &format!("{:>10}", "playing");
    }
    if score {
        head += &format!("{:>10}", "score");
    }
    if progress {
        head += &format!("{:>10}", "progress");
    }
    let way = runs.iter().any(|run| run.way.is_some_and(|way| way < 1.));
    if way {
        head += &format!("{:>10}", "way");
    }
    names.iter().for_each(|name| head += &format!("{name:>12}"));
    let mut lines = vec![head];
    for (name, own) in rows {
        let count = own.len();
        let mean = |all: Vec<f64>| all.iter().sum::<f64>() / all.len().max(1) as f64;
        let won: Vec<f64> = own.iter().filter(|run| run.won).map(|run| f64::from(run.ticks)).collect();
        // A share of games that nobody has played to the end says nothing.
        if own.iter().all(|run| run.cut) {
            lines.push(format!("  {name:<wide$}{count:>6}  too short to tell: all were cut"));
            continue;
        }
        let mut line = format!(
            "  {name:<wide$}{count:>6}{:>8}{:>8}{:>14}{:>10}",
            percent(won.len(), count),
            percent(own.iter().filter(|run| run.lost).count(), count),
            median(won).map_or("-".into(), clock),
            format!("{:.1}", mean(own.iter().map(|run| f64::from(run.died)).collect())),
        );
        if cut {
            line += &format!("{:>6}", own.iter().filter(|run| run.cut).count());
        }
        if playing {
            line += &format!("{:>10}", percent(own.iter().filter(late).count(), count));
        }
        if score {
            line += &format!(
                "{:>10}",
                number((mean(own.iter().filter_map(|run| run.score).collect()) * 10.).round() / 10.)
            );
        }
        if progress {
            line += &format!(
                "{:>10}",
                number((mean(own.iter().filter_map(|run| run.progress).collect()) * 10.).round() / 10.)
            );
        }
        if way {
            line += &format!("{:>10}", percent_of(mean(own.iter().filter_map(|run| run.way).collect())));
        }
        for name in &names {
            let all = own.iter().filter_map(|run| run.values.iter().find(|(own, _)| own == *name).map(|(_, n)| *n));
            line += &format!("{:>12}", number((mean(all.collect()) * 10.).round() / 10.));
        }
        lines.push(line);
    }
    lines
}

fn summary(runs: &[Run]) -> Value {
    let rows = by_skill(runs).into_iter().map(|(name, own)| {
        let mut row = counted(&own);
        row["skill"] = name.into();
        row
    });
    rows.collect()
}
/// How some games went, as numbers.
pub fn counted(own: &[&Run]) -> Value {
    let mean = |all: Vec<f64>| (!all.is_empty()).then(|| all.iter().sum::<f64>() / all.len() as f64);
    let won: Vec<f64> = own.iter().filter(|run| run.won).map(|run| f64::from(run.ticks)).collect();
    json!({
        "games": own.len(), "won": won.len(),
        "lost": own.iter().filter(|run| run.lost).count(), "cut": own.iter().filter(|run| run.cut).count(),
        "ticks_to_win": median(won),
        "deaths": mean(own.iter().map(|run| f64::from(run.died)).collect()),
        "score": mean(own.iter().filter_map(|run| run.score).collect()),
        "progress": mean(own.iter().filter_map(|run| run.progress).collect()),
        "way": mean(own.iter().filter_map(|run| run.way).collect()),
    })
}
