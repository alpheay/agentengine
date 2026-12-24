//! `check`: everything that can be wrong before the game is played, in one go.
use crate::compile::{self, many};
use crate::launch::{self, Start};
use crate::out::Context;
use crate::play;
use crate::problem::{Kind, Problem, Result};
use serde_json::json;
use std::path::{Path, PathBuf};

pub fn run(context: &mut Context, start: &Start, types_only: bool) -> Result<()> {
    let mut args = vec!["check", "--all-targets"];
    args.extend(start.build.iter().map(String::as_str));
    let output = compile::cargo(context, &args)?;
    let found = compile::diagnostics(&output.messages);
    let (errors, warnings): (Vec<_>, Vec<_>) = found.iter().cloned().partition(|d| d.is_error);
    // The syntax of files can be checked also when the code does not compile.
    let (files, mut faults) = tables(&context.folder);
    let mut problem = (!output.success).then(|| compile::failed(&output, &found));
    let mut scenes = "";
    if problem.is_none() && !types_only {
        // Only the game knows what its files mean.
        match read_by_the_game(context, start) {
            Ok(more) => {
                // One that does not parse is told already, and the game may name it by its whole path.
                let known: Vec<PathBuf> = faults.iter().map(file).filter(|file| file.file_name().is_some()).collect();
                let told = |fault: &Problem| known.iter().any(|known| file(fault).ends_with(known));
                faults.extend(more.into_iter().filter(|fault| !told(fault)));
                scenes = ", and the game reads its files";
            }
            Err(e) if e.kind == Kind::No || e.kind == Kind::Usage => scenes = "; no game has read them",
            Err(e) => problem = Some(e),
        }
    }
    let mut text: Vec<String> = Vec::new();
    text.extend(warnings.iter().map(|d| d.text.clone()));
    text.extend(faults.iter().map(ToString::to_string));
    let value = json!({
        "errors": errors.iter().map(|d| &d.text).collect::<Vec<_>>(),
        "warnings": warnings.iter().map(|d| &d.text).collect::<Vec<_>>(),
        "faults": faults.iter().map(Problem::to_value).collect::<Vec<_>>(),
        "files": files,
    });
    if problem.is_none() && faults.is_empty() {
        let warned = if warnings.is_empty() { String::new() } else { format!(", {}", many(warnings.len(), "warning")) };
        text.push(format!("ok: the code compiles{warned}; {} parse{scenes}", many(files, "data file")));
    }
    context.answer(text, &value, "`--all` shows all");
    match problem {
        Some(problem) => Err(problem),
        None if faults.is_empty() => Ok(()),
        None => Err(Problem::no(format!("{} in the files of the game", many(faults.len(), "mistake")))),
    }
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

/// Start the game for a moment, away from the one that may run, and let it read its files again.
fn read_by_the_game(context: &Context, start: &Start) -> Result<Vec<Problem>> {
    let built = compile::build(context, &start.build)?;
    let mut game = launch::aside(context, &built, &start.args)?;
    let found = play::faults(&mut game.game, context);
    drop(game);
    found.map(|(faults, _)| faults)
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
