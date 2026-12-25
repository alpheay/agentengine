//! The same bots with other numbers: what changes when a value does.
use super::explore::Shared;
use super::skill::{Run, median};
use crate::base::Base;
use crate::game::{Game, Settings};
use agentengine_core::{Fault, Reload, Result};
use agentengine_reflect::{closest, find};
use agentengine_world::Types;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Runs of bots of these skills, each for so many ticks at most, until then.
pub type Playing<'a> = &'a dyn Fn(&[usize], u32, Instant) -> Result<Vec<Run>>;

/// How long a game may be so that some games fit into a time, if these have taken so long.
fn fitting(limit: u32, (runs, took): (&[Run], Duration), part: Duration, games: usize) -> u32 {
    let ticks: f64 = runs.iter().map(|run| f64::from(run.ticks)).sum();
    let most = ticks / took.as_secs_f64().max(0.01) * part.as_secs_f64() * 0.7 / games as f64;
    (most as u32).clamp(300, limit.max(300))
}

/// Results with each of some values.
#[derive(Clone, Debug, Default)]
pub struct Compared {
    pub what: String,
    pub with: Vec<(String, Vec<Run>)>,
    /// The ticks of the longest game.
    pub limit: u32,
}

/// One number of a table, and how the game is with less and more of it.
#[derive(Clone, Debug)]
pub struct Matter {
    pub what: String,
    /// The usual value, a smaller and a larger one.
    pub values: [f64; 3],
    /// How often it is won, and how long that takes in ticks.
    pub won: [f64; 3],
    pub ticks: [f64; 3],
    pub deaths: [f64; 3],
    /// How much of the way to the end they came, if somebody knows one.
    pub way: [f64; 3],
    pub runs: usize,
}
impl Matter {
    /// How much the game changes with it.
    pub fn weight(&self) -> f64 {
        let far = |all: &[f64; 3], unit: f64| (all[1] - all[0]).abs().max((all[2] - all[0]).abs()) / unit;
        far(&self.won, 1.)
            + far(&self.way, 1.)
            + far(&self.ticks, self.ticks[0].max(60.)) * 0.3
            + far(&self.deaths, self.deaths[0].max(1.)) * 0.2
    }
}

/// A table of the game as it is on the disk, or as the program has it.
struct Table<'a> {
    path: String,
    own: Own<'a>,
    text: String,
    all: toml::Table,
}
enum Own<'a> {
    Table(&'a dyn Reload),
    /// One of the game's own kinds of files, see `Types::files`: the types, its folder, and all that lies there with the
    /// number of this one.
    File(Arc<Types>, &'static str, Arc<Vec<[String; 3]>>, usize),
}
impl Table<'_> {
    /// Take other contents, as if the file was written anew.
    fn replace(&self, text: &str) -> Result<(), Vec<Fault>> {
        match &self.own {
            Own::Table(own) => own.replace(text),
            Own::File(types, folder, all, at) => {
                let mut all = Vec::clone(all);
                text.clone_into(&mut all[*at][2]);
                let mut faults = types.take_files(folder, &all);
                faults.retain(|fault| fault.file == self.path);
                if faults.is_empty() { Ok(()) } else { Err(faults) }
            }
        }
    }
    /// `grades/normal.toml` is enough for one in `assets`.
    fn is_at(&self, file: &str) -> bool {
        self.path == file || self.path.strip_prefix("assets/") == Some(file)
    }
}

fn tables<'a>(folder: &Path, all: &[&'a dyn Reload]) -> Vec<Table<'a>> {
    let read = |own: &&'a dyn Reload| {
        let text = std::fs::read_to_string(folder.join(own.path())).ok()?;
        Some(Table { path: own.path().to_owned(), own: Own::Table(*own), all: toml::from_str(&text).ok()?, text })
    };
    all.iter().filter_map(read).collect()
}

/// The files of the game's own kinds, those that are tables.
fn files(base: &Base) -> Vec<Table<'static>> {
    let mut found = Vec::new();
    for folder in base.types.folders().filter(|folder| base.types.ending_of_files(folder) == "toml") {
        let all = base.library.texts_with(folder, "toml").unwrap_or_default();
        let all: Arc<Vec<[String; 3]>> =
            Arc::new(all.into_iter().map(|(name, path, text)| [name, format!("assets/{path}"), text]).collect());
        found.extend(all.iter().enumerate().filter_map(|(i, [_, path, text])| {
            let own = Own::File(base.types.clone(), folder, all.clone(), i);
            Some(Table { path: path.clone(), own, all: toml::from_str(text).ok()?, text: text.clone() })
        }));
    }
    found
}

/// What `--compare` has named.
struct Named<'a> {
    tables: Vec<Table<'a>>,
    /// The table and the path in it, or else a path of the state.
    at: Option<(usize, String)>,
    path: String,
    what: String,
}

/// `key` is a value in a table (`harm`, `foe/harm`, `tune.toml:foe/harm`, `grades/hard.toml:harm`) or a path of the state.
fn named<'a, G: Game>(base: &Base, all: &[&'a dyn Reload], key: &str, game: &G) -> Result<Named<'a>> {
    let mut tables = tables(&base.folder, all);
    tables.extend(files(base));
    let (file, path) = key.split_once(':').map_or((None, key), |(file, path)| (Some(file), path));
    if let Some(file) = file.filter(|file| !tables.iter().any(|table| table.is_at(file))) {
        let fault = Fault::new(format!("this game has no table `{file}`"));
        return Err(fault.fix(closest(file, tables.iter().map(|table| table.path.trim_start_matches("assets/")))));
    }
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut known: Vec<String> = Vec::new();
    for (i, table) in tables.iter().enumerate().filter(|(_, table)| file.is_none_or(|file| table.is_at(file))) {
        let mut own = Vec::new();
        leaves(&toml::Value::Table(table.all.clone()), "", &mut own);
        found.extend(
            own.iter()
                .filter(|(own, _)| own == path || own.ends_with(&format!("/{path}")))
                .map(|(own, _)| (i, own.clone())),
        );
        known.extend(own.into_iter().map(|(own, _)| own));
    }
    // One that is exactly so named is meant, and not those that end like it.
    if found.iter().any(|(_, own)| own == path) {
        found.retain(|(_, own)| own == path);
    }
    let in_state = file.is_none() && find(game, path).is_ok_and(|all| !all.is_empty());
    let what = match &found[..] {
        [(i, own)] => format!("{own} of {}", tables[*i].path),
        [] if in_state => path.to_owned(),
        [] => {
            return Err(Fault::new(format!("there is no value `{key}` in the tables or the state of this game"))
                .fix(closest(path, known.iter().map(String::as_str))));
        }
        several => {
            let all: Vec<String> =
                several.iter().take(6).map(|(i, own)| format!("`{}:{own}`", tables[*i].path)).collect();
            return Err(Fault::new(format!("`{key}` is in {} places", several.len()))
                .fix(format!("take one of {}", all.join(", "))));
        }
    };
    let at = found.pop();
    // Whoever has mistyped a value wants to know it before the bots have played for a minute.
    Ok(Named { tables, at, path: path.to_owned(), what })
}

/// Whether `--compare` names a value that is there, and all of the values fit, before anybody plays.
pub fn can_compare<G: Game>(
    base: &Base,
    all: &[&dyn Reload],
    (key, values): (&str, &[String]),
    game: &G,
) -> Result<()> {
    let named = named(base, all, key, game)?;
    let Some((table, own)) = &named.at else { return Ok(()) };
    let table = &named.tables[*table];
    let fits = values.iter().try_for_each(|value| {
        let changed = with(&table.all, own, &parse(value)).unwrap_or_default();
        table.replace(&changed).map_err(|faults| {
            faults.into_iter().next().unwrap_or_else(|| Fault::new(format!("`{value}` does not fit")))
        })
    });
    let _ = table.replace(&table.text);
    fits
}

/// All values below a table by their paths.
fn leaves(value: &toml::Value, path: &str, all: &mut Vec<(String, toml::Value)>) {
    let join = |key: &str| if path.is_empty() { key.to_owned() } else { format!("{path}/{key}") };
    match value {
        toml::Value::Table(table) => table.iter().for_each(|(key, value)| leaves(value, &join(key), all)),
        toml::Value::Array(list) => {
            list.iter().enumerate().for_each(|(i, one)| leaves(one, &join(&i.to_string()), all))
        }
        value => all.push((path.to_owned(), value.clone())),
    }
}

/// The table with one other value.
fn with(all: &toml::Table, path: &str, value: &toml::Value) -> Option<String> {
    let mut whole = toml::Value::Table(all.clone());
    let mut at = &mut whole;
    for key in path.split('/') {
        at = match at {
            toml::Value::Table(table) => table.get_mut(key)?,
            toml::Value::Array(list) => list.get_mut(key.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    *at = match (&*at, value) {
        // `speed = 6` may become 6.5, and a table takes both.
        (toml::Value::Float(_), toml::Value::Integer(n)) => toml::Value::Float(*n as f64),
        _ => value.clone(),
    };
    toml::to_string(&whole).ok()
}

fn parse(text: &str) -> toml::Value {
    let line = format!("value = {text}");
    let read = toml::from_str::<toml::Table>(&line).ok().and_then(|mut table| table.remove("value"));
    read.unwrap_or_else(|| toml::Value::String(text.to_owned()))
}

/// The same games with each of these values, see [`named`].
pub fn compare<G: Game>(
    shared: &Shared<G>,
    all: &[&'static dyn Reload],
    (key, values): (&str, &[String]),
    limit: u32,
    until: Instant,
    play: Playing<'_>,
) -> Result<Compared> {
    let start = super::checks::first(shared, 0).ok_or_else(|| Fault::new("the game has no first state"))?;
    let Named { tables, at, path, what } = named(&shared.base(), all, key, start.game())?;
    let mut compared = Compared { what, limit, with: Vec::new() };
    let began = Instant::now();
    // A few games first, to see how long they may be.
    let all = until.saturating_duration_since(began);
    let first = play(&[0, 1, 2], limit, began + all / 8)?;
    let (took, began) = (began.elapsed(), Instant::now());
    let part = until.saturating_duration_since(began) / values.len().max(1) as u32;
    compared.limit = fitting(limit, (&first, took), part, 24);
    let mut error = None;
    for (i, value) in values.iter().enumerate() {
        if let Some((table, own)) = &at {
            let table = &tables[*table];
            let changed = with(&table.all, own, &parse(value)).unwrap_or_default();
            if let Err(faults) = table.replace(&changed) {
                error =
                    Some(faults.into_iter().next().unwrap_or_else(|| Fault::new(format!("`{value}` does not fit"))));
                break;
            }
        } else {
            let mut game = start.game().clone();
            let own = find(&game, &path).ok().and_then(|all| all.first().map(|(own, _)| own.clone()));
            if let Some(own) = own
                && let Err(fault) = agentengine_reflect::write(&mut game, &own, value)
            {
                error = Some(fault);
                break;
            }
            if let Ok(mut change) = shared.change.write() {
                *change = Some((path.clone(), value.clone()));
            }
        }
        // The same seeds for each, so that only the value is different.
        let runs = play(&[0, 1, 2], compared.limit, began + part * (i as u32 + 1))?;
        compared.with.push((value.clone(), runs));
    }
    if let Some((table, _)) = at {
        let _ = tables[table].replace(&tables[table].text);
    }
    if let Ok(mut change) = shared.change.write() {
        *change = None;
    }
    // Whoever had more time must not look better: only games that all have played to their end.
    let common = compared.with.iter().map(|(_, runs)| {
        runs.iter().filter(|run| !run.cut).map(|run| (run.skill, run.seed)).collect::<std::collections::HashSet<_>>()
    });
    if let Some(common) = common.reduce(|a, b| a.intersection(&b).copied().collect()) {
        compared.with.iter_mut().for_each(|(_, runs)| runs.retain(|run| common.contains(&(run.skill, run.seed))));
    }
    error.map_or(Ok(compared), Err)
}

/// How a few runs went: the part that was won, ticks to that, deaths, and how far they came.
fn result(runs: &[Run]) -> (f64, f64, f64, f64) {
    let all: Vec<&Run> = runs.iter().filter(|run| !run.cut).collect();
    let count = all.len().max(1) as f64;
    let won: Vec<&&Run> = all.iter().filter(|run| run.won).collect();
    let ticks = median(won.iter().map(|run| f64::from(run.ticks)).collect()).unwrap_or(0.);
    let mean = |what: fn(&Run) -> f64| all.iter().map(|run| what(run)).sum::<f64>() / count;
    (won.len() as f64 / count, ticks, mean(|run| run.died.into()), mean(|run| run.way.unwrap_or(0.)))
}

/// What `--values` has found.
#[derive(Clone, Debug, Default)]
pub struct Matters {
    pub all: Vec<Matter>,
    /// The skill of the bots, and how many numbers there are, for not all of them are tried.
    pub skill: usize,
    pub numbers: usize,
    /// The ticks of the longest game.
    pub limit: u32,
}

/// Each number of the tables a quarter smaller and a third larger, with bots that win about half of their games: those
/// who always win or never do say little.
pub fn matter<G: Game>(
    shared: &Shared<G>,
    settings: &Settings,
    limit: u32,
    until: Instant,
    play: Playing<'_>,
) -> Result<Matters> {
    let mut tables = tables(&shared.common.folder, &settings.tables);
    tables.retain(|table| !super::is_theme(settings, &table.path));
    let mut all: Vec<(usize, String, f64, bool)> = Vec::new();
    for (i, table) in tables.iter().enumerate() {
        let mut own = Vec::new();
        leaves(&toml::Value::Table(table.all.clone()), "", &mut own);
        all.extend(own.into_iter().filter_map(|(path, value)| match value {
            toml::Value::Integer(n) if n != 0 => Some((i, path, n as f64, true)),
            toml::Value::Float(n) if n != 0. => Some((i, path, n, false)),
            _ => None,
        }));
    }
    if all.is_empty() {
        return Ok(Matters::default());
    }
    let numbers = all.len();
    let began = Instant::now();
    let first = play(&[0, 1, 2], limit, began + until.saturating_duration_since(began) / 12)?;
    let (took, began) = (began.elapsed(), Instant::now());
    let rest = until.saturating_duration_since(began);
    // A few well measured ones say more than many that are only noise: ten games of half a minute for each.
    let speed = first.iter().map(|run| f64::from(run.ticks)).sum::<f64>() / took.as_secs_f64().max(0.01);
    // Where it is won now and then, it has to go on for long enough for that.
    let won = median(first.iter().filter(|run| run.won).map(|run| f64::from(run.ticks)).collect());
    let least = limit.min(won.map_or(0, |ticks| (ticks * 1.6) as u32).max(1800));
    let games = speed * rest.as_secs_f64() * 0.7 / f64::from(least.max(1));
    let most = ((games / 20.) as usize).clamp(4, 24);
    let step = all.len().div_ceil(most);
    let all: Vec<_> = all.into_iter().step_by(step).collect();
    let part = rest / (all.len() as u32 * 2 + 1);
    let limit = fitting(limit, (&first, took), part, 10).max(least);
    let even = |skill: &usize| {
        let own: Vec<Run> = first.iter().filter(|run| run.skill == *skill).cloned().collect();
        if own.is_empty() { 1. } else { (result(&own).0 - 0.5).abs() }
    };
    // Of those who are as good for it, the quickest to ask.
    let skill = [1, 0, 2].into_iter().min_by(|a, b| even(a).total_cmp(&even(b))).unwrap_or(1);
    let usual = play(&[skill], limit, began + part)?;
    let mut out = Vec::new();
    for (k, (i, path, value, whole)) in all.iter().enumerate() {
        let table = &tables[*i];
        let mut one = Matter {
            what: if tables.len() == 1 { path.clone() } else { format!("{}:{path}", table.path) },
            values: [*value; 3],
            won: [0.; 3],
            ticks: [0.; 3],
            deaths: [0.; 3],
            way: [0.; 3],
            runs: usize::MAX,
        };
        for (n, times) in [(1, 0.75), (2, 4. / 3.)] {
            let mut other = value * times;
            if *whole {
                other = if n == 1 { other.floor() } else { other.ceil() };
            }
            one.values[n] = other;
            let text = if *whole { toml::Value::Integer(other as i64) } else { toml::Value::Float(other) };
            let fits = with(&table.all, path, &text).is_some_and(|text| table.replace(&text).is_ok());
            let runs =
                if fits { play(&[skill], limit, began + part * (k as u32 * 2 + n as u32 + 1))? } else { Vec::new() };
            let _ = table.replace(&table.text);
            let seeds: Vec<u64> = runs.iter().filter(|run| !run.cut).map(|run| run.seed).collect();
            // Against the usual games with the same seeds.
            let same: Vec<Run> = usual.iter().filter(|run| seeds.contains(&run.seed)).cloned().collect();
            one.runs = one.runs.min(seeds.len());
            (one.won[n], one.ticks[n], one.deaths[n], one.way[n]) = result(&runs);
            if n == 1 || same.len() > one.runs {
                (one.won[0], one.ticks[0], one.deaths[0], one.way[0]) = result(&same);
            }
        }
        if one.runs > 0 && one.runs < usize::MAX {
            out.push(one);
        }
    }
    out.sort_by(|a, b| b.weight().total_cmp(&a.weight()));
    Ok(Matters { all: out, skill, numbers, limit })
}

#[test]
fn one_value_of_a_table_changes() {
    let all: toml::Table = toml::from_str("speed = 6.5\n[foe]\nharm = 10\nways = [1, 2]").unwrap();
    let mut own = Vec::new();
    leaves(&toml::Value::Table(all.clone()), "", &mut own);
    let names: Vec<&str> = own.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["speed", "foe/harm", "foe/ways/0", "foe/ways/1"]);
    let changed = with(&all, "foe/harm", &parse("14")).unwrap();
    let changed: toml::Table = toml::from_str(&changed).unwrap();
    assert_eq!((changed["foe"]["harm"].as_integer(), changed["speed"].as_float()), (Some(14), Some(6.5)));
    assert!(with(&all, "speed", &parse("7")).unwrap().contains("speed = 7.0"));
}
