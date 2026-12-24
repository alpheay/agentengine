//! Runs the steps of a script in a game.
use crate::digest::{Marks, digest};
use crate::games::{self, Game, folder, prune};
use crate::out::Context;
use crate::problem::{Kind, Problem, Result};
use crate::process;
use crate::show;
use crate::step::{Action, Step, Watch};
use crate::words::{self, Word};
use agentengine_remote::Compare;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// So often a long run of steps comes back, to see whether the time is over.
const SLICE: Duration = Duration::from_millis(1500);
/// How many pictures and saves without a name of their own are kept.
const PICTURES: usize = 200;

/// What a step has to say.
#[derive(Default)]
struct Done {
    tick: u64,
    value: Value,
    text: Vec<String>,
    /// Only worth a line when nothing else was asked.
    quiet: bool,
    advice: &'static str,
    /// Said also when the text is too long to be shown.
    note: String,
}

/// A state to compare a later one with.
pub struct Before {
    state: Value,
    /// With them only what matters is told.
    marks: Option<Marks>,
}

/// How to see more of a long list of changes.
const PART: &str = "name a part with `--diff PATH`, or use `--lines N` or `--all`";

pub struct Player<'a> {
    pub game: &'a mut Game,
    pub context: &'a mut Context,
    variables: Map<String, Value>,
    /// The tick that the reader knows.
    told: Option<u64>,
    /// How many expectations have held.
    held: usize,
    printed: bool,
    /// A command waits for the next tick.
    waiting: bool,
}

/// Run a script from its first step to its last, or to the first that fails.
pub fn run(game: &mut Game, context: &mut Context, steps: &[Step]) -> Result<()> {
    Player::new(game, context).script(steps)
}

impl<'a> Player<'a> {
    pub fn new(game: &'a mut Game, context: &'a mut Context) -> Self {
        Self { game, context, variables: Map::new(), told: None, held: 0, printed: false, waiting: false }
    }

    pub fn script(&mut self, steps: &[Step]) -> Result<()> {
        let alone = steps.len() == 1 && !matches!(steps[0].action, Action::Repeat { .. });
        let tick = self.steps(steps, alone)?;
        if self.held > 0 && !alone && !self.context.json {
            let many =
                if self.held == 1 { "1 expectation holds".into() } else { format!("{} expectations hold", self.held) };
            self.say(tick, &[many]);
        } else if !self.printed && !self.context.json {
            self.say(tick, &[]);
        }
        Ok(())
    }

    fn steps(&mut self, steps: &[Step], alone: bool) -> Result<u64> {
        let mut tick = 0;
        // Whoever has read the script ends the game.
        for (i, step) in steps.iter().enumerate().filter(|(_, step)| !step.quits()) {
            let done = self.step(step).map_err(|problem| place(problem, steps, i, alone))?;
            tick = done.tick;
            if self.context.json {
                let value = json!({"step": step.text, "tick": tick, "ok": done.value});
                self.context.say(&value.to_string());
            } else if !done.text.is_empty() && (alone || !done.quiet) {
                let mut text = show::cut(done.text, self.context.most, done.advice);
                text.extend((!done.note.is_empty()).then_some(done.note));
                self.say(tick, &text);
            }
        }
        Ok(tick)
    }

    /// Print, after the tick if the reader does not know it.
    fn say(&mut self, tick: u64, text: &[String]) {
        self.printed = true;
        let first = format!("tick {tick}");
        let known = self.told.replace(tick) == Some(tick) || text.first().is_some_and(|text| text.starts_with(&first));
        let mut lines: Vec<&str> = text.iter().map(String::as_str).collect();
        if !known {
            lines.insert(0, &first);
        }
        if !lines.is_empty() {
            self.context.say(&lines.join("\n"));
        }
    }

    fn call(&mut self, verb: &str, args: Value) -> Result<agentengine_remote::Answer> {
        self.game.call(self.context, verb, args)
    }

    fn step(&mut self, step: &Step) -> Result<Done> {
        self.context.go_on()?;
        match &step.action {
            Action::Step { count, watch, diff } => self.pass(*count, watch, diff.as_deref()),
            Action::Until { path, compare, value, max, watch } => {
                let value = self.filled(value)?;
                self.until(path, *compare, &value, *max, watch)
            }
            Action::State { paths, depth, full } => {
                let whole = *full || self.context.json || self.context.most == usize::MAX;
                let mut args = json!({"paths": paths, "brief": !whole});
                if let Some(depth) = depth {
                    args["depth"] = (*depth).into();
                }
                let answer = match self.call("state", args) {
                    Err(problem) if paths.len() > 1 => return Err(self.others(paths, *depth, problem)),
                    answer => answer?,
                };
                // An older game knows only the whole.
                let (values, note) = match (answer.value.get("values"), answer.value.get("left_out")) {
                    (Some(values), Some(left)) if left["defaults"].is_u64() => (values, left_out(left)),
                    _ => (&answer.value, String::new()),
                };
                let mut text = Vec::new();
                for (path, value) in values.as_object().into_iter().flatten() {
                    show::lines(path, value, &mut text);
                }
                if text.is_empty() {
                    text.push(format!("nothing is at {}", paths.join(", ")));
                }
                let advice = "name a part, use `--depth 1`, `--lines N` or `--all`";
                Ok(Done { tick: answer.tick, value: answer.value, text, advice, note, ..Done::default() })
            }
            Action::Set { path, text } => {
                let written = self.written(text)?;
                let answer = self.call("set", json!({"path": path, "text": written}))?;
                let mut text = Vec::new();
                // Nobody who makes an entity wants to read all that it has by itself.
                let given = serde_json::from_str(&written).unwrap_or(Value::Null);
                show::lines(path, &named(&given, &answer.value), &mut text);
                Ok(Done { tick: answer.tick, value: answer.value, text, quiet: true, ..Done::default() })
            }
            Action::Send { command, count } => self.send(command, *count),
            Action::Expect { path, compare, value, within } => {
                let value = self.filled(value)?;
                self.expect(path, *compare, &value, *within)
            }
            Action::Let { name, path } => {
                let (tick, parts) = self.look(std::slice::from_ref(path))?;
                let [(path, value)] = &parts[..] else {
                    return Err(Problem::no(format!("`let` needs one part, and `{path}` is {} parts", parts.len())));
                };
                let text = vec![format!("${name} = {} ({path})", show::brief(value))];
                self.variables.insert(name.clone(), value.clone());
                Ok(Done { tick, value: value.clone(), text, quiet: true, ..Done::default() })
            }
            Action::Repeat { count, steps } => {
                let mut tick = 0;
                for round in 1..=*count {
                    // The steps in it can be such that take no time by themselves.
                    self.in_time(&format!("{} of {count} rounds are done", round - 1), "")?;
                    tick = self.steps(steps, false).map_err(|mut problem| {
                        problem.place = format!("round {round} of {count}, {}", problem.place);
                        problem
                    })?;
                }
                Ok(Done { tick, ..Done::default() })
            }
            Action::Shot { file, size, view, overlays } => self.shot(file.as_deref(), size, view, overlays),
            Action::Sheet { file, views } => {
                let file = self.picture(file.as_deref(), "sheet")?;
                let answer = self.call("sheet", json!({"file": file, "views": views}))?;
                Ok(self.pictured(answer.tick, file))
            }
            Action::Press { name, count } => {
                self.call("input", json!({"kind": "key", "name": name, "down": true}))?;
                let done = self.pass(*count, &Watch::default(), None);
                // Also after a failure, or the key would stay down.
                let released = self.call("input", json!({"kind": "key", "name": name, "down": false}));
                released.and(done.map(|done| Done { quiet: true, ..done }))
            }
            Action::Click { x, y, button } => {
                self.call("input", json!({"kind": "pointer", "x": x, "y": y}))?;
                self.call("input", json!({"kind": "button", "name": button, "down": true}))?;
                let done = self.pass(1, &Watch::default(), None);
                let released = self.call("input", json!({"kind": "button", "name": button, "down": false}));
                released.and(done.map(|done| Done { quiet: true, ..done }))
            }
            Action::Save { name } => {
                let file = self.saved(name)?;
                let answer = self.call("save", json!({"file": file}))?;
                let shown = file.strip_prefix(&self.context.folder).unwrap_or(&file).display();
                let text = vec![format!("saved {shown} ({} bytes)", show::brief(&answer.value["bytes"]))];
                Ok(Done { tick: answer.tick, value: answer.value, text, quiet: true, ..Done::default() })
            }
            Action::Load { name } => {
                let file = self.saved(name)?;
                if !file.exists() {
                    let problem = Problem::no(format!("there is no save {}", file.display()));
                    return Err(problem.fix(format!("`save {name}` makes one")));
                }
                let answer = self.call("load", json!({"file": file}))?;
                let mut text = vec![format!("tick {}, loaded {name}", answer.tick)];
                // The hands of the player are not a part of the state, which is easily forgotten.
                let controls = self.call("controls", Value::Null).map_or(Value::Null, |answer| answer.value);
                text.extend(show::held(&controls));
                let quiet = text.len() == 1;
                Ok(Done { tick: answer.tick, value: answer.value, text, quiet, ..Done::default() })
            }
            Action::Record { start, file, replace } => self.record(*start, file.as_deref(), *replace),
            Action::Log { since, level } => self.log(*since, level.as_deref()),
            Action::Wait(time) => {
                let time = (*time).min(self.context.left());
                std::thread::sleep(time);
                let answer = self.call("hash", Value::Null)?;
                Ok(Done {
                    tick: answer.tick,
                    text: vec![format!("tick {}", answer.tick)],
                    quiet: true,
                    ..Done::default()
                })
            }
            Action::Reload => self.reload(),
            Action::Quit => Ok(Done::default()),
            Action::Stats { pictures, size } => {
                let frames = self.frames(*pictures, size)?;
                let answer = self.call("stats", Value::Null)?;
                let mut value = json!({"ticks": answer.value});
                let ms = |key: &str| show::brief_with(&value["ticks"][key], 3);
                let line = format!(
                    "last {} ticks: median {} ms, p99 {} ms, worst {} ms",
                    ms("ticks"),
                    ms("median"),
                    ms("p99"),
                    ms("worst")
                );
                let mut text = vec![line];
                // A game without a renderer has no frames.
                if let Some(frame) = frames {
                    text.push(format!("{pictures} pictures of this moment, in ms:"));
                    text.extend(show::table_of(&frame, 3));
                    value["frame"] = frame;
                } else if let Ok(frame) = self.optional("frame")? {
                    text.extend(show::table_of(&frame, 3));
                    value["frame"] = frame;
                }
                Ok(Done { tick: answer.tick, value, text, ..Done::default() })
            }
            Action::Call { verb, args } => {
                let answer = self.call(verb, args.clone())?;
                let show = if verb == "inspect" { show::seen } else { show::anything };
                let mut text = show(&answer.value);
                let empty = text.is_empty();
                if empty {
                    text.push(if verb == "inspect" { "nothing is there".into() } else { format!("{verb}: done") });
                } else if verb == "hash" {
                    text = vec![format!("hash {}", text.join(""))];
                } else if ["pause", "resume"].contains(&verb.as_str()) {
                    text.clear();
                }
                Ok(Done {
                    tick: answer.tick,
                    value: answer.value,
                    text,
                    quiet: empty,
                    advice: "`--lines N` or `--all`",
                    ..Done::default()
                })
            }
        }
    }

    /// One wrong path of several does not take the values of the others away.
    fn others(&mut self, paths: &[String], depth: Option<u64>, mut problem: Problem) -> Problem {
        let mut text = Vec::new();
        for path in paths {
            let mut args = json!({"paths": [path]});
            if let Some(depth) = depth {
                args["depth"] = depth.into();
            }
            if let Ok(answer) = self.call("state", args) {
                let parts = answer.value.as_object().cloned().unwrap_or_default();
                parts.iter().for_each(|(path, value)| show::lines(path, value, &mut text));
            }
        }
        text.truncate(self.context.most);
        if !text.is_empty() {
            problem.cause = format!("{}\nthe others:\n{}", problem.cause, text.join("\n"));
        }
        problem
    }

    /// Draw this moment again and again, and how long each pass took.
    fn frames(&mut self, pictures: u64, size: &Value) -> Result<Option<Value>> {
        if pictures == 0 {
            return Ok(None);
        }
        let file = folder(&self.game.root, "shots")?.join(".stats.png");
        let mut passes: Vec<(String, Vec<f64>)> = Vec::new();
        for _ in 0..pictures {
            self.call("shot", json!({"file": file, "size": size}))?;
            let frame = self.call("frame", Value::Null)?.value;
            for (i, pass) in frame.as_array().into_iter().flatten().enumerate() {
                let (name, ms) = (pass["pass"].as_str().unwrap_or_default(), pass["ms"].as_f64().unwrap_or_default());
                // Several can have one name, and not every picture has all of them.
                if i == passes.len() {
                    passes.push((name.to_owned(), Vec::new()));
                }
                if let Some((_, times)) = passes.get_mut(i).filter(|(own, _)| own == name) {
                    times.push(ms);
                }
            }
        }
        let _ = std::fs::remove_file(file);
        let row = |(name, mut times): (String, Vec<f64>)| {
            times.sort_by(f64::total_cmp);
            json!({"pass": name, "median": times[times.len() / 2], "worst": times[times.len() - 1]})
        };
        Ok(Some(passes.into_iter().map(row).collect()))
    }

    /// Ask for something that a game can lack.
    fn optional(&mut self, verb: &str) -> Result<std::result::Result<Value, Problem>> {
        match self.call(verb, Value::Null) {
            Ok(answer) => Ok(Ok(answer.value)),
            Err(problem) if problem.kind == Kind::No => Ok(Err(problem)),
            Err(problem) => Err(problem),
        }
    }

    /// The parts at some paths, and the tick they are of.
    fn look(&mut self, paths: &[String]) -> Result<(u64, Vec<(String, Value)>)> {
        let answer = self.call("state", json!({"paths": paths}))?;
        let Value::Object(parts) = answer.value else { return Ok((answer.tick, Vec::new())) };
        Ok((answer.tick, parts.into_iter().collect()))
    }

    fn leaves(&mut self, paths: &[String]) -> Result<(u64, Vec<(String, Value)>)> {
        let (tick, parts) = self.look(paths)?;
        let mut all = Vec::new();
        parts.iter().for_each(|(path, value)| show::leaves(path, value, &mut all));
        Ok((tick, all))
    }

    /// The same later in a table: what is gone by then has no value, and the others still have theirs.
    fn leaves_that_are_left(&mut self, paths: &[String]) -> Result<(u64, Vec<(String, Value)>)> {
        match self.leaves(paths) {
            Err(problem) if problem.kind == Kind::No => {}
            found => return found,
        }
        let (mut tick, mut all) = (self.call("hash", Value::Null)?.tick, Vec::new());
        for path in paths {
            match self.leaves(std::slice::from_ref(path)) {
                Ok((now, parts)) => {
                    tick = now;
                    all.extend(parts);
                }
                Err(problem) if problem.kind == Kind::No => {}
                Err(problem) => return Err(problem),
            }
        }
        Ok((tick, all))
    }

    /// Let ticks pass, and return at which one the world then is.
    fn advance(&mut self, count: u64) -> Result<u64> {
        let mut done = 0;
        self.waiting &= count == 0;
        loop {
            self.context.go_on()?;
            let answer = self.call("step", json!({"count": count - done, "ms": self.slice()}))?;
            done += answer.value["steps"].as_u64().unwrap_or(count - done);
            if done >= count {
                return Ok(answer.tick);
            }
            self.in_time(
                &format!("{done} of {count} steps are done, at tick {}", answer.tick),
                &format!("`step {}` goes on", count - done),
            )?;
        }
    }

    fn slice(&self) -> u64 {
        SLICE.min(self.context.left()).as_millis() as u64
    }

    fn in_time(&self, done: &str, next: &str) -> Result<()> {
        if !self.context.left().is_zero() {
            return Ok(());
        }
        let next = if next.is_empty() { String::new() } else { format!("{next}; ") };
        Err(Problem::new(Kind::Late, format!("the time is over: {done}"))
            .fix(format!("{next}`--timeout 600` gives more time")))
    }

    fn pass(&mut self, count: u64, watch: &Watch, diff: Option<&str>) -> Result<Done> {
        let before = diff.map(|path| self.seen(path)).transpose()?;
        let mut rows = Vec::new();
        let mut tick;
        if watch.paths.is_empty() {
            tick = self.advance(count)?;
        } else {
            rows.push(self.leaves(&watch.paths)?);
            tick = rows[0].0;
            let mut left = count;
            while left > 0 {
                let part = watch.stride(count).min(left);
                self.advance(part)?;
                left -= part;
                rows.push(self.leaves_that_are_left(&watch.paths)?);
                tick = rows[rows.len() - 1].0;
            }
        }
        let mut text = if rows.is_empty() { vec![format!("tick {tick}")] } else { self.history(&rows, watch)? };
        let mut value = json!({"steps": count});
        if !rows.is_empty() {
            let row = |(tick, parts): &(u64, Vec<(String, Value)>)| json!({"tick": tick, "values": parts.iter().cloned().collect::<Map<_, _>>()});
            value["rows"] = rows.iter().map(row).collect();
        }
        if let (Some(before), Some(path)) = (before, diff) {
            let changes = self.changes(path, &before)?;
            value["changes"] = changes.clone().into();
            text.extend(changes);
        }
        Ok(Done { tick, value, text, advice: PART, ..Done::default() })
    }

    /// What the watched values did.
    fn history(&mut self, rows: &[(u64, Vec<(String, Value)>)], watch: &Watch) -> Result<Vec<String>> {
        let all = self.context.most == usize::MAX;
        let marks = if all { None } else { self.optional("marks")?.ok() };
        let marks = marks.map(|marks| Marks::read(&marks)).unwrap_or_default();
        // Somebody who names a note wants to see it.
        let named = watch.paths.iter().any(|path| marks.is_memory(path));
        Ok(show::history(rows, |path| !named && marks.is_memory(path), all))
    }

    /// The state at a path, to ask for the [`changes`](Self::changes) since then.
    pub fn seen(&mut self, path: &str) -> Result<Before> {
        // Somebody who names a part wants all of it, and so does a program.
        let digested = path.is_empty() && !self.context.json && self.context.most != usize::MAX;
        let marks = if digested { self.optional("marks")?.ok() } else { None };
        Ok(Before { marks: marks.map(|marks| Marks::read(&marks)), state: self.whole(path)? })
    }

    pub fn changes(&mut self, path: &str, before: &Before) -> Result<Vec<String>> {
        let after = self.whole(path)?;
        Ok(match &before.marks {
            Some(marks) => digest(&before.state, &after, marks),
            None => changes(path, &before.state, &after),
        })
    }

    fn whole(&mut self, path: &str) -> Result<Value> {
        let (_, parts) = self.look(&[path.to_owned()])?;
        Ok(match <[_; 1]>::try_from(parts) {
            Ok([(only, value)]) if only == path => value,
            Ok([only]) => Value::Object([only].into_iter().collect()),
            Err(parts) => Value::Object(parts.into_iter().collect()),
        })
    }

    fn until(&mut self, path: &str, compare: Compare, value: &str, max: u64, watch: &Watch) -> Result<Done> {
        let word = sign(compare);
        let mut args = json!({"path": path, "compare": word, "value": value, "soft": true});
        let (mut rows, mut done) = (Vec::new(), 0);
        // `send jump; until on_floor` means the floor after the jump, not the one before it.
        if self.waiting && max > 0 {
            self.advance(1)?;
            done = 1;
        }
        let stride = if watch.paths.is_empty() { u64::MAX } else { watch.stride(max.min(600)) };
        let met = loop {
            self.context.go_on()?;
            if !watch.paths.is_empty() {
                let row =
                    if rows.is_empty() { self.leaves(&watch.paths) } else { self.leaves_that_are_left(&watch.paths) };
                rows.push(row?);
            }
            args["max"] = stride.min(max - done).into();
            args["ms"] = self.slice().into();
            let answer = self.call("until", args.clone())?;
            done += answer.value["steps"].as_u64().unwrap_or(0);
            if answer.value["unfinished"] != true {
                break Some(answer);
            }
            if done >= max {
                break None;
            }
            self.in_time(&format!("after {done} ticks `{path}` is not there yet"), "the same `until` goes on")?;
        };
        let wanted = format!("{path} {word} {value}").trim_end().to_owned();
        let Some(answer) = met else {
            let table = if rows.is_empty() {
                String::new()
            } else {
                format!("\n  {}", self.history(&rows, watch)?.join("\n  "))
            };
            let (_, parts) = self.look(&[path.to_owned()]).unwrap_or_default();
            return Err(Problem::no(format!(
                "`{wanted}` did not come true in {done} ticks: {}{table}",
                found(path, &parts)
            )));
        };
        let mut text = Vec::new();
        if !watch.paths.is_empty() {
            let last = self.leaves_that_are_left(&watch.paths)?;
            if rows.last().is_none_or(|(tick, _)| *tick != last.0) {
                rows.push(last);
            }
            text = self.history(&rows, watch)?;
        }
        let part = answer.value["path"].as_str().unwrap_or(path);
        let state =
            if compare == Compare::Gone { "gone".into() } else { format!("= {}", show::brief(&answer.value["value"])) };
        text.push(format!(
            "tick {} after {}: {part} {state}",
            answer.tick,
            crate::compile::many(done as usize, "step")
        ));
        let value = json!({"steps": done, "path": part, "value": answer.value["value"]});
        Ok(Done { tick: answer.tick, value, text, ..Done::default() })
    }

    fn send(&mut self, command: &Value, count: Option<u64>) -> Result<Done> {
        let command = self.replaced(command)?;
        let args = json!({"command": command});
        let Some(count) = count else {
            let answer = self.call("send", args)?;
            self.waiting = true;
            let text = vec![format!("tick {}: the next tick takes it", answer.tick)];
            return Ok(Done { tick: answer.tick, value: answer.value, text, quiet: true, ..Done::default() });
        };
        let mut tick = 0;
        for done in 0..count {
            self.context.go_on()?;
            self.in_time(&format!("sent for {done} of {count} ticks"), "")?;
            self.call("send", args.clone())?;
            tick = self.advance(1)?;
        }
        Ok(Done {
            tick,
            value: json!({"steps": count}),
            text: vec![format!("tick {tick}")],
            quiet: true,
            ..Done::default()
        })
    }

    fn expect(&mut self, path: &str, compare: Compare, value: &str, within: Option<f64>) -> Result<Done> {
        let wanted = format!("{path} {} {value}", sign(compare)).trim_end().to_owned();
        let (tick, parts) = match self.look(&[path.to_owned()]) {
            Ok(found) => found,
            // A part that is gone cannot be looked up.
            Err(problem) if problem.kind == Kind::No && compare == Compare::Gone => {
                (self.call("hash", Value::Null)?.tick, Vec::new())
            }
            Err(problem) => return Err(problem),
        };
        let mut wrong = Vec::new();
        for (path, found) in &parts {
            let fits = match within {
                Some(within) => close(found, value, within),
                None => compare.fits(found, value),
            };
            if !fits.map_err(|cause| Problem::no(format!("{path}: {cause}")))? {
                wrong.push((path.clone(), found.clone()));
            }
        }
        if !wrong.is_empty() || (parts.is_empty() && compare != Compare::Gone) {
            let within = within.map_or_else(String::new, |within| format!(" within {within}"));
            return Err(Problem::no(format!(
                "expected `{wanted}`{within}, but at tick {tick} {}",
                found(path, &wrong)
            )));
        }
        self.held += 1;
        let text = vec![format!("tick {tick}: {}, as expected", found("", &parts))];
        Ok(Done { tick, value: Value::Object(parts.into_iter().collect()), text, quiet: true, ..Done::default() })
    }

    fn shot(&mut self, file: Option<&str>, size: &Value, view: &Value, overlays: &[String]) -> Result<Done> {
        let label = view.as_str().unwrap_or(if view.is_null() { "" } else { "view" });
        let file = self.picture(file, label)?;
        let mut args = json!({"file": file, "size": size, "view": view});
        // An older game does not know overlays, and does not need to when there are none.
        if !overlays.is_empty() {
            args["overlays"] = overlays.into();
        }
        let tick = self.call("shot", args)?.tick;
        Ok(self.pictured(tick, file))
    }

    fn pictured(&mut self, tick: u64, file: PathBuf) -> Done {
        let text = vec![file.display().to_string()];
        let value = json!({"file": file});
        self.context.pictures.push(file);
        Done { tick, value, text, ..Done::default() }
    }

    /// A given name, or `.x/shots/<tick>-<label>.png` with a number if there is one already.
    fn picture(&mut self, file: Option<&str>, label: &str) -> Result<PathBuf> {
        if let Some(file) = file {
            let file = self.context.folder.join(file);
            let file = if file.extension().is_none() { file.with_extension("png") } else { file };
            if let Some(folder) = file.parent() {
                std::fs::create_dir_all(folder).map_err(|e| Problem::file(folder, &e))?;
            }
            return Ok(file);
        }
        let tick = self.call("hash", Value::Null)?.tick;
        let folder = folder(&self.game.root, "shots")?;
        prune(&folder, "png", PICTURES);
        let label: String = label.chars().filter(|c| c.is_alphanumeric() || "-_".contains(*c)).collect();
        let base = if label.is_empty() { format!("t{tick}") } else { format!("t{tick}-{label}") };
        let numbered = |i: u32| if i == 1 { format!("{base}.png") } else { format!("{base}-{i}.png") };
        let free = (1..).map(|i| folder.join(numbered(i))).find(|file| !file.exists());
        Ok(free.unwrap_or_else(|| folder.join(numbered(1))))
    }

    /// `quick` is in `.x/saves`, and `a/b.state` is a file.
    fn saved(&self, name: &str) -> Result<PathBuf> {
        let file = Path::new(name);
        if file.components().count() > 1 || file.extension().is_some() {
            return Ok(self.context.folder.join(file));
        }
        Ok(folder(&self.game.root, "saves")?.join(format!("{name}.state")))
    }

    fn record(&mut self, start: bool, file: Option<&str>, replace: bool) -> Result<Done> {
        let file = file.map(|file| self.context.folder.join(file));
        let file = match (file, start) {
            // The game wants to know the file at the latest when it stops.
            (None, true) => {
                let folder = folder(&self.game.root, "recordings")?;
                prune(&folder, "replay", 50);
                Some(folder.join(format!("{}.replay", crate::launch::stamp())))
            }
            (file, _) => file,
        };
        if let Some(file) = &file {
            if let Some(folder) = file.parent() {
                std::fs::create_dir_all(folder).map_err(|e| Problem::file(folder, &e))?;
            }
            if replace {
                for old in [file.clone(), edited(file)] {
                    // The game says so when it is still there.
                    let _ = std::fs::remove_file(old);
                }
            }
        }
        let action = if start { "start" } else { "stop" };
        let answer = self.call("record", json!({"action": action, "file": file})).map_err(|problem| {
            if problem.cause.contains("already exists") {
                problem.fix("add `--replace`, or choose another name")
            } else {
                problem
            }
        })?;
        let text = if start {
            format!("recording from tick {}", answer.tick)
        } else {
            let edited = answer.value["edited"].as_str().map_or_else(String::new, |edited| {
                format!("; it proves nothing after `{edited}`, which was no command")
            });
            let file = PathBuf::from(answer.value["file"].as_str().unwrap_or_default());
            format!("{}{edited}", file.strip_prefix(&self.context.folder).unwrap_or(&file).display())
        };
        Ok(Done { tick: answer.tick, value: answer.value, text: vec![text], quiet: start, ..Done::default() })
    }

    /// What happened in the game, and what it printed.
    fn log(&mut self, since: Option<u64>, level: Option<&str>) -> Result<Done> {
        let answer = self.call("log", json!({"since": since.unwrap_or(0), "level": level}))?;
        let events: Vec<Value> = answer.value.as_array().cloned().unwrap_or_default();
        let rank = |level: &str| ["trace", "debug", "info", "warn", "error"].iter().position(|l| level.starts_with(l));
        // Sounds are `debug`, and so many that they hide the rest.
        let least = rank(level.unwrap_or("info")).unwrap_or(0);
        let loud = |entry: &&Value| entry["event"]["level"].as_str().and_then(rank).is_none_or(|rank| rank >= least);
        let line = |entry: &Value| {
            let event = &entry["event"];
            let mut parts = event.as_object().cloned().unwrap_or_default();
            // A game can have a `level` of its own.
            let is_ours = parts.get("level").and_then(Value::as_str).and_then(rank).is_some();
            let level = if is_ours { parts.shift_remove("level") } else { None };
            let level = level.and_then(|level| level.as_str().map(|level| format!("{level}: ")));
            let text = ["text", "message"].iter().find_map(|key| parts.shift_remove(*key));
            let rest = if parts.is_empty() { String::new() } else { show::brief(&Value::Object(parts)) };
            let text =
                text.map_or_else(String::new, |text| text.as_str().map_or_else(|| text.to_string(), str::to_owned));
            let text = text.strip_prefix("warning: ").unwrap_or(&text);
            let whole = if event.is_object() { format!("{text} {rest}").trim().to_owned() } else { show::brief(event) };
            format!("{} {}{whole}", entry["tick"], level.unwrap_or_default())
        };
        let mut text: Vec<String> = events.iter().filter(loud).map(line).collect();
        let quiet = events.len() - text.len();
        // The newest count most.
        let most = self.context.most / 2;
        if text.len() > most {
            let hidden = text.len() - most;
            text.drain(..hidden);
            text.insert(0, format!("... {hidden} older events: `--since TICK`, `--lines N` or `--all`"));
        }
        if level.is_none() && quiet > 0 {
            text.push(format!("and {quiet} sounds and other details: `--level debug`"));
        }
        let mut value = json!({"events": events});
        if let Some(record) = self.game.record.as_ref().filter(|_| since.is_none()) {
            let output = record.output(if level.is_some() { 0 } else { self.context.most.min(2000) / 4 });
            // A game writes its faults there too.
            let known = |line: &String| events.iter().any(|entry| entry["event"]["text"] == line.as_str());
            let new: Vec<&String> = output.iter().filter(|line| !known(line)).collect();
            if !new.is_empty() {
                let log = record.log.strip_prefix(&self.context.folder).unwrap_or(&record.log);
                text.push(format!("output, from {}:", log.display()));
                text.extend(new.iter().map(|line| format!("  {line}")));
            }
            if !output.is_empty() {
                value["output"] = output.into();
            }
        }
        if text.is_empty() {
            text.push("nothing has happened".into());
        }
        Ok(Done { tick: answer.tick, value, text, ..Done::default() })
    }

    /// Shaders and tables, then scenes. A game can lack either.
    fn reload(&mut self) -> Result<Done> {
        let (faults, tick) = faults(self.game, self.context)?;
        if faults.is_empty() {
            return Ok(Done {
                tick,
                value: json!({"errors": []}),
                text: vec!["reloaded".into()],
                quiet: true,
                ..Done::default()
            });
        }
        let text = faults.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n");
        let who =
            if faults.len() == 1 { "1 file keeps its".into() } else { format!("{} files keep their", faults.len()) };
        Err(Problem::no(format!("{who} old contents\n{text}")))
    }

    /// A value to compare with, in which `$name` stands for what `let` has kept.
    fn filled(&self, text: &str) -> Result<String> {
        let Some(name) = text.strip_prefix('$') else { return Ok(text.to_owned()) };
        let value = self.variable(name)?;
        Ok(value.as_str().map_or_else(|| value.to_string(), str::to_owned))
    }

    fn variable(&self, name: &str) -> Result<&Value> {
        self.variables.get(name).ok_or_else(|| {
            Problem::usage(format!("nothing is kept as `${name}`")).fix(format!("`let {name} PATH` keeps a value"))
        })
    }

    /// The text for `set`, which reads strict JSON or plain text.
    fn written(&self, word: &Word) -> Result<String> {
        if word.quoted {
            return Ok(word.text.clone());
        }
        if word.text.starts_with(['{', '[']) {
            return Ok(self.replaced(&words::json(word)?)?.to_string());
        }
        self.filled(&word.text)
    }

    fn replaced(&self, value: &Value) -> Result<Value> {
        Ok(match value {
            Value::String(text) if text.starts_with('$') && text.len() > 1 => self.variable(&text[1..])?.clone(),
            Value::Array(list) => list.iter().map(|item| self.replaced(item)).collect::<Result<Vec<_>>>()?.into(),
            Value::Object(map) => {
                let pair = |(key, item): (&String, &Value)| Ok((key.clone(), self.replaced(item)?));
                Value::Object(map.iter().map(pair).collect::<Result<_>>()?)
            }
            other => other.clone(),
        })
    }
}

/// Keep a script as a recording between its first and its last step.
pub fn recorded(game: &mut Game, context: &mut Context, start: Step, steps: &[Step], stop: Step) -> Result<()> {
    let mut player = Player::new(game, context);
    player.steps(&[start], false).map_err(|problem| Problem { place: String::new(), ..problem })?;
    let played = player.script(steps);
    // Also after a failed step, or the game would go on recording.
    let stopped = player.steps(&[stop], true);
    played.and(stopped.map(drop))
}

/// Read everything again that the game can read again, and return what is wrong with it.
pub fn faults(game: &mut Game, context: &Context) -> Result<(Vec<Problem>, u64)> {
    let (mut faults, mut tick, mut known) = (Vec::new(), 0, false);
    for verb in ["reload", "reload_scenes"] {
        let answer = match game.call(context, verb, Value::Null) {
            Ok(answer) => answer,
            // Without a renderer there is no `reload`, and without scenes no `reload_scenes`.
            Err(problem)
                if problem.kind == Kind::No
                    && (problem.cause.contains("runs without") || problem.cause.contains("unknown verb")) =>
            {
                continue;
            }
            Err(problem) => return Err(problem),
        };
        (known, tick) = (true, answer.tick);
        let list = answer.value.get("errors").unwrap_or(&answer.value).as_array().cloned().unwrap_or_default();
        let fault = |value: &Value| {
            let text = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
            let line =
                value["line"].as_u64().filter(|line| *line > 0).map_or_else(String::new, |line| format!(":{line}"));
            let cause = value.as_str().map_or_else(|| text("cause"), str::to_owned);
            Problem { place: text("file") + &line, ..Problem::no(cause).fix(text("fix")) }
        };
        for fault in list.iter().map(fault) {
            if !faults.contains(&fault) {
                faults.push(fault);
            }
        }
    }
    if known { Ok((faults, tick)) } else { Err(Problem::no("this game has nothing that can be read again")) }
}

/// What a short look at the state does not show.
fn left_out(left: &Value) -> String {
    let defaults = left["defaults"].as_u64().unwrap_or(0);
    let memory: Vec<&str> = left["memory"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let settings = if defaults == 1 {
        "1 setting at its default".into()
    } else {
        format!("{defaults} settings at their defaults")
    };
    let parts = [
        (defaults > 0).then_some(settings),
        (!memory.is_empty()).then(|| format!("what the engine notes for itself in {}", memory.join(", "))),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    if parts.is_empty() { String::new() } else { format!("left out: {}. `--full` shows them", parts.join(", and ")) }
}

/// The parts of a value that somebody has named, as the state has them now.
fn named(given: &Value, value: &Value) -> Value {
    match (given, value) {
        // A name can be an older one, and then all is shown.
        (Value::Object(given), Value::Object(value)) if given.keys().all(|key| value.contains_key(key)) => {
            given.iter().map(|(key, given)| (key.clone(), named(given, &value[key]))).collect::<Map<_, _>>().into()
        }
        _ => value.clone(),
    }
}

/// Where in the script a step failed, and what has therefore not run.
fn place(problem: Problem, steps: &[Step], i: usize, alone: bool) -> Problem {
    if alone {
        return problem;
    }
    let step = &steps[i];
    let place = if problem.place.is_empty() { String::new() } else { format!(": {}", problem.place) };
    let rest = steps.len() - i - 1;
    // A step in a block has told already what comes after it.
    let after = if rest == 0 || problem.cause.contains("\n  not run: ") {
        String::new()
    } else {
        let names: Vec<&str> = steps[i + 1..].iter().take(3).map(|step| step.text.as_str()).collect();
        format!(
            "\n  not run: {}{}",
            names.join("; "),
            if rest > 3 { format!("; {} more", rest - 3) } else { String::new() }
        )
    };
    // What failed in a block names its own step.
    let line = step.text.lines().next().unwrap_or_default();
    let line = if let Action::Repeat { .. } = step.action { line.split('{').next().unwrap_or(line) } else { line };
    let text: String = line.trim_end().chars().take(100).collect();
    Problem {
        place: format!("step {} of {} (line {}) `{text}`{place}", i + 1, steps.len(), step.line),
        cause: problem.cause + &after,
        ..problem
    }
}

/// What is at the path that somebody has asked for.
fn found(asked: &str, parts: &[(String, Value)]) -> String {
    let one = |(path, value): &(String, Value)| format!("{path} is {}", show::brief(value));
    match parts {
        [] => "nothing is there".into(),
        [(path, value)] if path == asked => format!("it is {}", show::brief(value)),
        parts if parts.len() > 3 => {
            format!("{} and {} others", parts[..3].iter().map(one).collect::<Vec<_>>().join(", "), parts.len() - 3)
        }
        parts => parts.iter().map(one).collect::<Vec<_>>().join(", "),
    }
}

/// Whether two values are nearly the same: a number, or a list of them.
fn close(value: &Value, wanted: &str, within: f64) -> std::result::Result<bool, String> {
    let wanted = words::value(&wanted.into());
    let near = |a: &Value, b: &Value| Some((a.as_f64()? - b.as_f64()?).abs() <= within);
    let all = match (value.as_array(), wanted.as_array()) {
        (Some(a), Some(b)) if a.len() == b.len() => {
            a.iter().zip(b).map(|(a, b)| near(a, b)).collect::<Option<Vec<_>>>()
        }
        _ => near(value, &wanted).map(|near| vec![near]),
    };
    all.map(|all| all.into_iter().all(|near| near)).ok_or_else(|| format!("{value} and {wanted} are not both numbers"))
}

fn changes(path: &str, before: &Value, after: &Value) -> Vec<String> {
    let mut out = Vec::new();
    // The parts at a path with a star have their whole path as key.
    show::diff(if path.contains('*') { "" } else { path }, before, after, &mut out);
    if out.is_empty() {
        out.push("nothing has changed".into());
    }
    out
}

/// It tells that a recording is only true up to some step.
pub fn edited(file: &Path) -> PathBuf {
    beside(file, ".edited")
}

pub fn beside(file: &Path, ending: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// As `until` of the game reads it.
fn sign(compare: Compare) -> &'static str {
    match compare {
        Compare::Equal => "==",
        Compare::NotEqual => "!=",
        Compare::Less => "<",
        Compare::AtMost => "<=",
        Compare::Greater => ">",
        Compare::AtLeast => ">=",
        Compare::In => "in",
        Compare::There => "there",
        Compare::Gone => "gone",
    }
}

/// The game that is meant. When Ctrl-C came in the middle of a `try`, it is put back first.
pub fn find(context: &mut Context) -> Result<Game> {
    let mut game = games::find(context)?;
    let start = format!("try-{}-", game.entry.pid);
    for file in std::fs::read_dir(game.root.join(".x").join("saves")).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        let tool = name.strip_prefix(&start).and_then(|rest| rest.strip_suffix(".state")?.parse().ok());
        // The other `try` may still be at work.
        if tool.is_some_and(|tool| !process::is_tool(tool)) {
            // The game takes a moment to notice that nobody wants its steps any more.
            let mut tick = None;
            while tick.replace(game.call(context, "hash", Value::Null)?.tick) != tick && !context.left().is_zero() {
                std::thread::sleep(Duration::from_millis(150));
            }
            let back = game.call(context, "load", json!({"file": file.path()}))?;
            let _ = std::fs::remove_file(file.path());
            let text = format!("the last `try` was interrupted; it is undone now, back at tick {}", back.tick);
            context.answer(vec![text], &json!({"undone": back.tick}), "");
        }
    }
    Ok(game)
}

/// Run a script, tell what it did, and put everything back as it was.
pub fn attempt(game: &mut Game, context: &mut Context, steps: &[Step], diff: Option<&str>) -> Result<()> {
    // An older game does not know the question, and then loses its recording as before.
    let recording = game.call(context, "record", json!({"action": "ask"}));
    if recording.is_ok_and(|answer| answer.value["running"] == true) {
        let cause = "a recording is running, and it would prove nothing after a `try`: going back is no command";
        return Err(Problem::no(cause).fix("`record stop` first, or `do` instead of `try`"));
    }
    // The names say who has to put it back, see `find`.
    let name = format!("try-{}-{}.state", game.entry.pid, std::process::id());
    let file = folder(&game.root, "saves")?.join(name);
    let was_held = game.client.held;
    let before = game.call(context, "pause", Value::Null)?.tick;
    let hash = game.call(context, "hash", Value::Null)?.value;
    if let Err(problem) = game.call(context, "save", json!({"file": file})) {
        if !was_held {
            game.call(context, "resume", Value::Null)?;
        }
        return Err(problem);
    }
    // A script that asks for nothing wants to know what has changed.
    let looks = |step: &Step| {
        !matches!(
            step.action,
            Action::Send { .. }
                | Action::Set { .. }
                | Action::Step { .. }
                | Action::Press { .. }
                | Action::Click { .. }
                | Action::Repeat { .. }
        )
    };
    let diff = diff.or((!steps.iter().any(looks)).then_some(""));
    let mut player = Player::new(game, context);
    player.told = Some(before);
    // A path that is not there is no reason to stay in the middle.
    let mut play = || {
        let state = diff.map(|path| player.seen(path)).transpose()?;
        player.script(steps)?;
        let (Some(path), Some(state)) = (diff, state) else { return Ok(()) };
        let changes = player.changes(path, &state)?;
        player.context.answer(changes.clone(), &json!({"changes": changes}), PART);
        Ok(())
    };
    let result: Result<()> = play();
    if result.as_ref().is_err_and(|problem| problem.kind == Kind::Lost) {
        // There is no game left to put back. The file is a way to look at it again.
        return result.map_err(|problem| {
            let fix = format!("{}; `--state {}` starts from before it", problem.fix, file.display());
            problem.fix(fix)
        });
    }
    let back = game.call(context, "load", json!({"file": file})).map_err(|problem| {
        let fix = format!("the state before is in {}", file.display());
        problem.fix(fix)
    })?;
    let same = game.call(context, "hash", Value::Null)?.value == hash;
    // It has served its purpose.
    let _ = std::fs::remove_file(&file);
    if !was_held {
        game.call(context, "resume", Value::Null)?;
    }
    let note = if same {
        String::new()
    } else {
        ", but not all of it: the hash differs, so something of the state is not saved".into()
    };
    context.answer(vec![format!("back at tick {}{note}", back.tick)], &json!({"tick": back.tick, "same": same}), "");
    result
}
