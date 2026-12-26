//! `check`: everything that can be wrong before the game is played, in one go.
use crate::compile::{self, many};
use crate::launch::{self, Start};
use crate::out::Context;
use crate::play;
use crate::problem::{Kind, Problem, Result};
use serde_json::json;
use std::path::{Path, PathBuf};

pub fn run(context: &mut Context, start: &Start, types_only: bool) -> Result<()> {
    // `cargo check` shares nothing with a build: the first one goes through all crates of the engine again. So the game
    // and its tests are built, which `run` and `test` need anyway, also when only the types are asked for. With a
    // program of many named, that would be all others.
    let named = start.build.iter().any(|word| matches!(word.as_str(), "--package" | "--bin" | "--example"));
    let mut args = vec![if named { "check" } else { "build" }, "--all-targets"];
    args.extend(start.build.iter().map(String::as_str));
    let output = compile::cargo(context, &args)?;
    let found = compile::diagnostics(&output.messages);
    let (errors, warnings): (Vec<_>, Vec<_>) = found.iter().cloned().partition(|d| d.is_error);
    // The syntax of files can be checked also when the code does not compile.
    let (files, mut faults) = tables(&context.folder);
    let mut problem = (!output.success).then(|| compile::failed(&output, &found));
    let (mut scenes, mut hints) = ("", Vec::new());
    if problem.is_none() && !types_only {
        // Only the game knows what its files mean.
        match read_by_the_game(context, start) {
            Ok((more, less)) => {
                hints = less;
                // One that does not parse is told already, and the game may name it by its whole path.
                let known: Vec<PathBuf> = faults.iter().map(file).filter(|file| file.file_name().is_some()).collect();
                let told = |fault: &Problem| known.iter().any(|known| file(fault).ends_with(known));
                faults.extend(more.into_iter().filter(|fault| !told(fault)));
                scenes = ", and the game reads its files";
            }
            Err(e) if e.kind == Kind::No || e.kind == Kind::Usage => scenes = "; no game has read them",
            // It says the same once more, at the end of what it has printed.
            Err(e) if faults.iter().any(|fault| !fault.place.is_empty() && e.cause.contains(&fault.place)) => {
                hints.push(Problem::no("the game does not begin with this, so nobody knows yet what else is wrong"));
            }
            Err(e) => problem = Some(e),
        }
    }
    let mut text: Vec<String> = Vec::new();
    text.extend(warnings.iter().map(|d| d.text.clone()));
    text.extend(hints.iter().map(warning));
    text.extend(faults.iter().map(ToString::to_string));
    let value = json!({
        "errors": errors.iter().map(|d| &d.text).collect::<Vec<_>>(),
        "warnings": warnings.iter().map(|d| &d.text).collect::<Vec<_>>(),
        "faults": faults.iter().map(Problem::to_value).collect::<Vec<_>>(),
        "hints": hints.iter().map(Problem::to_value).collect::<Vec<_>>(),
        "files": files,
    });
    if problem.is_none() && faults.is_empty() {
        let count = warnings.len() + hints.len();
        let warned = if count == 0 { String::new() } else { format!(", {}", many(count, "warning")) };
        text.push(format!("ok: the code compiles{warned}; {} parse{scenes}", many(files, "data file")));
    }
    context.answer(text, &value, "`--all` shows all");
    match problem {
        Some(problem) => Err(problem),
        None if faults.is_empty() => Ok(()),
        None => Err(Problem::no(format!("{} in the files of the game", many(faults.len(), "mistake")))),
    }
}

/// What there is to know about one model before it is in a scene: a file anywhere, or the name of one in the game.
pub fn model(context: &mut Context, start: &Start, name: &str) -> Result<()> {
    let built = compile::build(context, &start.build)?;
    context.is_built();
    let mut aside = launch::aside(context, &built, &start.args, Some(&[]))?;
    // The game runs elsewhere, and `assets/hero.glb` is what a shell completes.
    let near = [context.folder.join(name), context.folder.join("assets").join(name)];
    let file = near.iter().find(|path| path.is_file()).and_then(|path| std::path::absolute(path).ok());
    let name = file.map_or_else(|| name.to_owned(), |path| path.display().to_string());
    let answer = aside.game.call(context, "check", json!({"model": name})).map_err(|problem| {
        if !problem.cause.contains("unknown verb") {
            return problem;
        }
        Problem::no("this game has no models: it is made without `agentengine-game`")
            .fix("ask in a game that `agentengine new` has made")
    })?;
    let text = answer.value["model"].as_str().unwrap_or_default();
    context.answer(text.lines().map(str::to_owned).collect(), &answer.value, "`--all` shows all");
    Ok(())
}

/// A game writes this word before the cause, and a problem has another one before all of it.
fn warning(hint: &Problem) -> String {
    let cause = hint.cause.trim_start_matches("warning: ").to_owned();
    let said = Problem { cause, ..hint.clone() }.to_string();
    format!("warning: {}", said.trim_start_matches("error: "))
}

/// The file in a place such as `scenes/arena.toml:12`.
fn file(problem: &Problem) -> PathBuf {
    let place = &problem.place;
    place
        .rsplit_once(':')
        .filter(|(_, line)| line.parse::<u32>().is_ok())
        .map_or(place.as_str(), |(file, _)| file)
        .into()
}

/// Start the game for a moment, away from the one that may run, and let it read its files again and look for what they
/// name. Returns the mistakes and the warnings.
fn read_by_the_game(context: &mut Context, start: &Start) -> Result<(Vec<Problem>, Vec<Problem>)> {
    let built = compile::build(context, &start.build)?;
    context.is_built();
    let mut aside = launch::aside(context, &built, &start.args, Some(&[]))?;
    let mut faults = play::faults(&mut aside.game, context)?.0;
    let checked = play::asked(&mut aside.game, context, "check")?;
    drop(aside);
    let Some(checked) = checked else { return Ok((faults, Vec::new())) };
    let placed = play::listed(&checked.value["errors"]);
    // The game that ran misses the same things, and does not know which line asks for them.
    let named: Vec<&str> = placed.iter().flat_map(names).collect();
    faults.retain(|fault| {
        let is_there = context.folder.join(file(fault)).is_file();
        !placed.contains(fault) && (is_there || !names(fault).any(|name| named.contains(&name)))
    });
    faults.splice(0..0, placed);
    Ok((faults, play::listed(&checked.value["warnings"])))
}

/// What a mistake is about: all that stands in quotes, and the file, each without folder and ending.
fn names(problem: &Problem) -> impl Iterator<Item = &str> {
    let quoted = problem.cause.split('`').skip(1).step_by(2);
    let all = [problem.place.as_str()].into_iter().chain(quoted);
    all.filter_map(|name| name.rsplit('/').next()?.split('.').next()).filter(|name| !name.is_empty())
}

/// Parse every TOML file of the project. Returns how many there are, and what is wrong.
fn tables(folder: &Path) -> (usize, Vec<Problem>) {
    let mut files = Vec::new();
    collect(folder, 8, &mut files);
    files.sort();
    let fault = |path: &PathBuf| {
        let text = std::fs::read_to_string(path).map_err(|e| Problem::file(path, &e)).err();
        text.or_else(|| {
            let text = std::fs::read_to_string(path).ok()?;
            let error = text.parse::<toml::Table>().err()?;
            let line = error.span().map_or(1, |span| text[..span.start].matches('\n').count() + 1);
            let name = path.strip_prefix(folder).unwrap_or(path).display();
            let shown = text.lines().nth(line - 1).unwrap_or_default().trim();
            let mut problem = Problem::no(format!("{} in `{shown}`", error.message().trim()));
            problem.place = format!("{name}:{line}");
            Some(problem)
        })
    };
    (files.len(), files.iter().filter_map(fault).collect())
}

fn collect(folder: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, name) = (item.path(), item.file_name());
        let name = name.to_string_lossy();
        let Ok(kind) = item.file_type() else { continue };
        // Another repository in a folder, such as the engine as a submodule, checks its own files.
        let foreign = name.starts_with('.') || name == "target" || path.join(".git").exists();
        if kind.is_dir() && depth > 0 && !foreign {
            collect(&path, depth - 1, files);
        } else if kind.is_file() && path.extension().is_some_and(|e| e == "toml") {
            files.push(path);
        }
    }
}
