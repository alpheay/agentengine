//! The verb `tune`: everything that the panel can do, for an agent and for tests.
use super::rows::{Kind, Like, Row};
use super::{Report, Source, Spot, join};
use crate::game::Game;
use crate::host::{Host, known};
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Value, serde_json};
use agentengine_scene::Home;
use std::fmt::Write;

const ACTIONS: [&str; 11] =
    ["open", "close", "list", "set", "undo", "redo", "compare", "choose", "save", "changes", "forget"];

impl<G: Game> Host<G> {
    /// Files, entities and the list of changes are looked after. Whoever shows a window calls it with every picture.
    pub fn tend(&mut self) {
        self.tune.tend(&mut self.session);
        self.tend_panel();
    }

    pub fn tune_verb(&mut self, args: &Value) -> Result<Value> {
        known(args, "tune", &["do", "path", "value", "every"])?;
        let text = |key: &str| args[key].as_str().filter(|text| !text.is_empty());
        let path = text("path");
        let every = args["every"].as_bool();
        let action = args["do"].as_str().unwrap_or("open");
        let needs = |path: Option<&str>| {
            path.map(str::to_owned).ok_or_else(|| {
                Fault::new(format!("`tune` with `{action}` needs a `path`")).fix("such as `hero/health/most`")
            })
        };
        let out = match action {
            "open" => self.open_panel(path)?,
            "close" => {
                self.panel.close(&self.session);
                "the panel is closed\n".into()
            }
            "list" => self.list(path)?,
            "set" => {
                let (spot, prefab) = self.tune.find(&self.session, &needs(path)?)?;
                let value = match &args["value"] {
                    Value::Null => return Err(Fault::new("`tune` with `set` needs a `value`")),
                    // `5` can be a text in the files too, and the type decides.
                    Value::String(text) => serde_json::from_str(text).unwrap_or_else(|_| args["value"].clone()),
                    value => value.clone(),
                };
                self.tune.settle();
                let done = self.tune.set(&mut self.session, &spot, &value);
                let done = match (&args["value"], done) {
                    (Value::String(_), Err(fault)) if !value.is_string() => {
                        self.tune.set(&mut self.session, &spot, &args["value"]).map_err(|_| fault)
                    }
                    (_, done) => done,
                };
                done?;
                self.tune.settle();
                let spot = self.tune.changes.last().map_or(spot.clone(), |last| {
                    let below = spot.to_string().starts_with(&last.spot.to_string());
                    if below { last.spot.clone() } else { spot }
                });
                if let Some(every) = every.or(prefab.then_some(true)) {
                    self.choose(&spot, every)?;
                }
                self.told(&spot)
            }
            "choose" => {
                let (spot, _) = self.tune.find(&self.session, &needs(path)?)?;
                let every = every.ok_or_else(|| {
                    Fault::new("`tune` with `choose` needs `every`: true or false")
                        .fix("true means the place that several entities share")
                })?;
                self.choose(&spot, every)?;
                self.told(&spot)
            }
            "undo" => match path {
                Some(path) => {
                    let (spot, _) = self.tune.find(&self.session, path)?;
                    self.tune.revert(&mut self.session, &spot)?;
                    self.told(&spot)
                }
                None => match self.tune.undo(&mut self.session)? {
                    Some(path) => format!("took back {path}\n"),
                    None => "there is nothing to undo\n".into(),
                },
            },
            "redo" => match self.tune.redo(&mut self.session)? {
                Some(path) => format!("again: {path}\n"),
                None => "there is nothing to do again\n".into(),
            },
            "compare" => {
                let before = !self.tune.before;
                self.tune.compare(&mut self.session, before)?;
                match before {
                    _ if self.tune.changes.is_empty() => "nothing was changed\n".into(),
                    true => "the game shows how it was before the changes; `compare` again shows them\n".into(),
                    false => "the game shows the changes\n".into(),
                }
            }
            "save" => {
                let report = self.tune.save(&mut self.session, every)?;
                self.reported(&report)
            }
            "changes" => {
                let mut value = self.tune.to_value(&self.session);
                value["panel"] = if self.panel.open { "open" } else { "closed" }.into();
                return Ok(value);
            }
            "forget" => {
                for change in self.tune.changes.clone() {
                    self.tune.revert(&mut self.session, &change.spot)?;
                }
                "every value is as the files say\n".into()
            }
            other => {
                return Err(Fault::new(format!("`tune` has no `{other}`"))
                    .fix(agentengine_reflect::closest(other, ACTIONS.into_iter())));
            }
        };
        self.tune.looked = None;
        self.tend();
        Ok(out.into())
    }

    pub(super) fn choose(&mut self, spot: &Spot, every: bool) -> Result<()> {
        let Some(change) = self.tune.change(spot) else { return Ok(()) };
        let homes = change.homes().len();
        if homes > 0 {
            self.tune.choose(&mut self.session, spot, if every { 0 } else { homes - 1 })?;
        }
        Ok(())
    }

    /// One change in a line, and what is left to say about it.
    fn told(&self, spot: &Spot) -> String {
        let Some(change) = self.tune.change(spot) else { return format!("{spot} is as before\n") };
        let mut out = format!("{spot}: {} -> {}\n", change.like.told(&change.before), change.like.told(&change.now));
        match &change.source {
            Source::Scene(homes) if change.is_open() => {
                let _ = writeln!(out, "  for whom: {}", choices(homes));
            }
            Source::Scene(homes) => {
                let home = &homes[change.home.unwrap_or(0).min(homes.len() - 1)];
                let _ = writeln!(out, "  goes to assets/{} ({home})", home.file);
            }
            Source::File => {
                if let Spot::File(file, _) = spot {
                    let _ = writeln!(out, "  goes to {file}");
                }
            }
            Source::Code(why) => {
                let _ = writeln!(out, "  no file to save it in: {why}");
                if let Some(line) = self.tune.code(&self.session, change) {
                    let _ = writeln!(out, "  {}:{}: {}", line.file, line.line, line.text);
                    if !line.new.is_empty() {
                        let _ = writeln!(out, "  would be: {}", line.new);
                    }
                }
            }
        }
        out
    }

    pub fn reported(&self, report: &Report) -> String {
        let mut out = String::new();
        for one in &report.saved {
            let place = if one.line == 0 { one.file.clone() } else { format!("{}:{}", one.file, one.line) };
            let reach = if one.reach.is_empty() { String::new() } else { format!(" ({})", one.reach) };
            let _ = writeln!(
                out,
                "saved {}: {} -> {}  {place}{reach}",
                one.path,
                one.like.told(&one.before),
                one.like.told(&one.now)
            );
        }
        for change in &self.tune.changes {
            match (&change.source, &change.fault) {
                (_, Some(fault)) => {
                    let _ = writeln!(out, "not saved {}: {fault}", change.spot);
                }
                (Source::Scene(homes), _) if change.is_open() => {
                    let _ = writeln!(out, "not saved {}: for whom? {}", change.spot, choices(homes));
                }
                (Source::Code(_), _) => {
                    let _ = write!(out, "not saved {}", self.told(&change.spot));
                }
                _ => {}
            }
        }
        if out.is_empty() { "nothing was changed\n".into() } else { out }
    }

    /// What can be tuned: the dials, and everything below a path.
    fn list(&mut self, path: Option<&str>) -> Result<String> {
        let mut out = String::new();
        let Some(path) = path else {
            self.tune.dials.look(&self.session.base().folder.clone());
            for dial in self.tune.dials.all.clone() {
                let value = self
                    .tune
                    .find(&self.session, &dial.path)
                    .and_then(|(spot, _)| self.tune.row(&self.session, &spot).ok_or_else(|| super::gone(&spot)));
                match value {
                    Ok(row) => {
                        let value = Like::of(&row.kind).told(&row.value);
                        let line = format!("{}  {} = {value} {}", dial.name, dial.path, dial.unit.trim());
                        let _ = writeln!(out, "{}", line.trim_end());
                    }
                    Err(fault) => {
                        let _ = writeln!(out, "{}  {}: {fault}", dial.name, dial.path);
                    }
                }
            }
            for fault in &self.tune.dials.faults {
                let _ = writeln!(out, "{fault}");
            }
            if out.is_empty() {
                out += "there is no `dials.toml` yet. It offers the few values worth trying out:\n\n    [[dial]]\n    \
                        name = \"Jump height\"\n    path = \"hero/jumper/height\"\n    min = 1\n    max = 6\n\n";
            }
            let files = self.tune.files(&self.session);
            if !files.is_empty() {
                let _ = writeln!(out, "files: {}", files.join(", "));
            }
            out += "`tune --list hero` shows the values of an entity or a file\n";
            return Ok(out);
        };
        let (spot, _) = self.tune.find(&self.session, path)?;
        self.tune.value(&self.session, &spot);
        let (parts, inside): (Vec<(String, Vec<Row>)>, String) = match &spot {
            Spot::Entity(name, inside) => {
                let component = inside.split('/').next().unwrap_or_default().to_owned();
                let names = match (component.is_empty(), self.session.world().and_then(|w| Some((w, w.find(name)?)))) {
                    (true, Some((world, entity))) => world
                        .component_names(entity)
                        .into_iter()
                        .filter(|name| *name != "origin")
                        .map(str::to_owned)
                        .collect(),
                    _ => vec![component],
                };
                let rows =
                    names.into_iter().map(|one| (join(name, &one), self.tune.rows_of(&self.session, name, &one)));
                (rows.collect(), inside.split_once('/').map_or("", |(_, rest)| rest).to_owned())
            }
            Spot::File(file, inside) => {
                (vec![(file.clone(), self.tune.rows_of_file(&self.session, file))], inside.clone())
            }
            Spot::State(_) => {
                let row = self.tune.row(&self.session, &spot).into_iter().collect();
                (vec![(String::new(), row)], String::new())
            }
        };
        for (above, rows) in &parts {
            lines(&mut out, above, rows, &inside);
        }
        Ok(out)
    }
}

fn choices(homes: &[Home]) -> String {
    let one = |home: &Home| match home.entities.len() {
        0 | 1 => home.to_string(),
        count => format!("{home} ({count} now)"),
    };
    let last = homes.len() - 1;
    let named = homes.iter().enumerate().filter(|(i, _)| *i == 0 || *i == last);
    named
        .map(|(i, home)| format!("--{} {}", if i == 0 { "every" } else { "only" }, one(home)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A line for each value: path, value, limits and comment.
fn lines(out: &mut String, above: &str, rows: &[Row], inside: &str) {
    for row in rows {
        if let Kind::Group(rows) = &row.kind {
            lines(out, above, rows, inside);
            continue;
        }
        let below = |path: &str| path.strip_prefix(inside).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
        if !inside.is_empty() && !below(&row.path) {
            continue;
        }
        let value = match &row.kind {
            Kind::Choice(_) => row.value.as_str().map_or_else(
                || row.value.as_object().and_then(|map| map.keys().next().cloned()).unwrap_or_default(),
                str::to_owned,
            ),
            kind => Like::of(kind).told(&row.value),
        };
        let mut line = format!("{} = {value}", join(above, &row.path));
        match &row.kind {
            Kind::Number(limits) => match (limits.min, limits.max) {
                (Some(min), Some(max)) => {
                    line += &format!("  {} to {}", super::rows::short(min), super::rows::short(max))
                }
                (Some(min), None) => line += &format!("  from {}", super::rows::short(min)),
                (None, Some(max)) => line += &format!("  up to {}", super::rows::short(max)),
                _ => {}
            },
            Kind::Choice(options) => {
                let names: Vec<&str> = options.iter().map(|(name, ..)| name.as_str()).collect();
                line += &format!("  one of {}", names.join(", "));
            }
            _ => {}
        }
        if !row.doc.is_empty() {
            line += &format!("  # {}", row.doc.replace('\n', " "));
        }
        let _ = writeln!(out, "{line}");
    }
}
