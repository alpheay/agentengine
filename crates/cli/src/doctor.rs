//! `list` and `doctor`: what runs, and whether this computer has what a game needs.
use crate::compile::{many, program_of};
use crate::games::{self, Game, age, ago};
use crate::kept::Kept;
use crate::out::Context;
use crate::problem::Result;
use crate::process::ask;
use crate::{setup, show, turn};
use serde_json::{Value, json};

/// Less free space than this ends a build of the engine.
const SPACE: f64 = 5.0;

pub fn list(context: &mut Context) -> Result<()> {
    let (mut found, shut) = games::all(&context.folder);
    let problems: Vec<_> = shut.into_iter().map(|shut| shut.problem).collect();
    let mut values: Vec<Value> = found.iter_mut().map(|game| row(context, game)).collect();
    for root in games::roots(&context.folder) {
        let starting = games::unanswered(&root, true).into_iter().map(|record| {
            let name = record.exe.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            json!({"game": name, "process": record.pid, "state": "has never answered"})
        });
        values.extend(starting);
    }
    let mut text = if values.is_empty() { vec!["no game runs".into()] } else { show::anything(&values.clone().into()) };
    text.extend(problems.iter().map(ToString::to_string));
    context.answer(
        text,
        &json!({"games": values, "problems": problems.iter().map(|p| p.to_value()).collect::<Vec<_>>()}),
        "",
    );
    Ok(())
}

/// In a table a cell should have no spaces.
fn short(seconds: u64) -> String {
    ago(seconds).replace(' ', "")
}

fn row(context: &Context, game: &mut Game) -> Value {
    game.client.timeout = std::time::Duration::from_secs(1);
    // A stuck game is still worth a line.
    let alive = game.client.call("alive", Value::Null).ok();
    let state = match &alive {
        Some(answer) if answer.value["moves"] == true => {
            if game.client.held {
                "held"
            } else {
                "runs"
            }
        }
        Some(_) => "stuck",
        // One that was built before `alive` was there.
        None => "silent",
    };
    let root = game.root.strip_prefix(&context.folder).unwrap_or(&game.root).display().to_string();
    let (window, keep) = game.record.as_ref().map_or(("?", "started by somebody else".into()), |record| {
        let keep = if record.keep == 0 { "forever".into() } else { short(record.keep) };
        (if record.window { "yes" } else { "no" }, keep)
    });
    json!({
        "game": game.entry.name, "process": game.entry.pid, "tick": alive.map_or(Value::Null, |a| a.tick.into()),
        "state": state, "window": window, "age": short(age(game.entry.started)), "keep": keep,
        "folder": if root.is_empty() { "." } else { &root },
    })
}

pub fn doctor(context: &mut Context) -> Result<()> {
    // Some of these take a second, so all start at once.
    let (rust, graphics, tools, space) = std::thread::scope(|scope| {
        let folder = &context.folder;
        let rust = scope.spawn(|| rust(folder));
        let (graphics, tools) = (scope.spawn(graphics), scope.spawn(tools));
        let space = scope.spawn(|| space(folder));
        let done = |handle: std::thread::ScopedJoinHandle<'_, Vec<Check>>| handle.join().unwrap_or_default();
        (done(rust), done(graphics), done(tools), done(space))
    });
    let mut checks: Vec<Check> = [rust, tools, graphics, space].concat();
    checks.push(project(context));
    if let Some((found, fix)) = setup::state(&context.folder) {
        checks.push(check("mcp", found, fix));
    }
    let bad = checks.iter().filter(|check| !check.fix.is_empty()).count();
    let line = |check: &Check| {
        let fix = if check.fix.is_empty() { String::new() } else { format!("\n  fix: {}", check.fix) };
        format!("{} {}: {}{fix}", if fix.is_empty() { "ok  " } else { "BAD " }, check.what, check.found)
    };
    let text = checks.iter().map(line).collect::<Vec<_>>().join("\n");
    let values: Vec<Value> = checks.iter().map(|c| json!({"what": c.what, "found": c.found, "fix": c.fix})).collect();
    let mut text: Vec<String> = text.lines().map(str::to_owned).collect();
    text.push(format!("turns: {}", turn::jobs().join("\n  ")));
    context.answer(text, &json!({"checks": values, "turns": turn::jobs()}), "");
    if !context.json {
        list(context)?;
    }
    if bad == 0 { Ok(()) } else { Err(crate::problem::Problem::no(format!("{} to solve", many(bad, "problem")))) }
}

#[derive(Clone)]
struct Check {
    what: &'static str,
    found: String,
    /// Empty when all is well.
    fix: String,
}

fn check(what: &'static str, found: impl Into<String>, fix: &str) -> Check {
    Check { what, found: found.into(), fix: fix.into() }
}

fn rust(folder: &std::path::Path) -> Vec<Check> {
    let version = |name: &str| {
        // In the folder of the game, since it can ask for a version of its own.
        let out = std::process::Command::new(program_of(name)).arg("--version").current_dir(folder).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    let get = |name: &'static str| match version(name) {
        Some(found) => check(name, found, ""),
        None => check(name, "not there, or it does not start", "install Rust from https://rustup.rs"),
    };
    vec![get("rustc"), get("cargo")]
}

fn tools() -> Vec<Check> {
    if !cfg!(target_os = "macos") {
        // The build itself says when the linker is missing.
        return Vec::new();
    }
    vec![match ask("xcode-select", &["-p"]) {
        Some(path) => check("linker", path.trim(), ""),
        None => check("linker", "no command line tools", "xcode-select --install"),
    }]
}

fn graphics() -> Vec<Check> {
    let (found, api) = if cfg!(target_os = "macos") {
        let text = ask("system_profiler", &["SPDisplaysDataType", "-detailLevel", "mini"]).unwrap_or_default();
        let names = text.lines().filter_map(|line| line.trim().strip_prefix("Chipset Model: ")).map(str::to_owned);
        (names.collect::<Vec<_>>(), "Metal")
    } else if cfg!(windows) {
        let query = "Get-CimInstance Win32_VideoController | ForEach-Object Name";
        let text = ask("powershell", &["-NoProfile", "-Command", query]).unwrap_or_default();
        (text.lines().map(|line| line.trim().to_owned()).filter(|line| !line.is_empty()).collect(), "Direct3D 12")
    } else {
        return vec![check("graphics", "this system is not supported", "use macOS or Windows")];
    };
    if found.is_empty() {
        let fix = "pictures need a card; on Windows `AGENTENGINE_GPU=software` draws without one";
        return vec![check("graphics", "no card found", fix)];
    }
    vec![check("graphics", format!("{} with {api}", found.join(", ")), "")]
}

/// Gigabytes on the disk of a folder.
pub fn free(folder: &std::path::Path) -> Option<f64> {
    let free = if cfg!(windows) {
        let drive = folder.to_string_lossy().chars().next().unwrap_or('C');
        ask("powershell", &["-NoProfile", "-Command", &format!("(Get-PSDrive {drive}).Free / 1KB")])
            .and_then(|text| text.trim().replace(',', ".").parse::<f64>().ok())
    } else {
        let table = ask("df", &["-Pk", &folder.to_string_lossy()]);
        table.and_then(|text| text.lines().nth(1)?.split_whitespace().nth(3)?.parse::<f64>().ok())
    };
    free.map(|kilobytes| kilobytes / 1_048_576.0)
}

fn space(folder: &std::path::Path) -> Vec<Check> {
    let Some(free) = free(folder) else { return Vec::new() };
    let fix = if free < SPACE { "`cargo clean` in projects that rest gives space back" } else { "" };
    let mut checks = vec![check("disk", format!("{free:.0} GB free"), fix)];
    checks.extend(Kept::place().map(|place| check("kept builds", Kept::told(&place), "")));
    checks
}

fn project(context: &Context) -> Check {
    let manifest = context.folder.ancestors().map(|folder| folder.join("Cargo.toml")).find(|file| file.is_file());
    let Some(manifest) = manifest else {
        let fix = "`agentengine new NAME` makes a game, `-C FOLDER` names the folder of one";
        return check("project", format!("no Cargo.toml in {} or above", context.folder.display()), fix);
    };
    let text = std::fs::read_to_string(&manifest).unwrap_or_default();
    let place = manifest.display().to_string();
    match text.parse::<toml::Table>() {
        Err(e) => check("project", format!("{place}: {}", e.message()), "correct the file"),
        Ok(_) if !text.contains("agentengine") => check("project", format!("{place} does not name agentengine"), ""),
        Ok(table) if lacks_patch(&table) => {
            let fix = "repeat the `[patch.crates-io]` of the engine for freetype-sys, as `agentengine new` writes it";
            check("project", format!("{place} has no patch for freetype-sys, which text on the screen needs"), fix)
        }
        Ok(_) => check("project", place, ""),
    }
}

/// Whether this file is the top of a game that uses the whole engine, but not its build of FreeType.
fn lacks_patch(table: &toml::Table) -> bool {
    let at = |path: &[&str]| {
        path.iter().try_fold(None, |found: Option<&toml::Value>, key| {
            Some(Some(found.map_or_else(|| table.get(*key), |value| value.get(*key))?))
        })
    };
    let whole = at(&["dependencies", "agentengine"]).flatten();
    let whole =
        whole.is_some_and(|engine| engine.get("default-features").and_then(toml::Value::as_bool) != Some(false));
    // The framework writes texts whatever its features are.
    let whole = whole || at(&["dependencies", "agentengine-game"]).flatten().is_some();
    whole && table.contains_key("workspace") && at(&["patch", "crates-io", "freetype-sys"]).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_needs_the_patch_when_it_draws_text() {
        let lacks = |text: &str| lacks_patch(&text.parse().unwrap());
        let game = "[workspace]\n[dependencies]\nagentengine = { path = \"a\"";
        assert!(lacks(&format!("{game} }}")));
        assert!(lacks(&format!("{game}, default-features = false }}").replace("agentengine", "agentengine-game")));
        assert!(!lacks(&format!("{game}, default-features = false }}")));
        assert!(!lacks(&format!("{game} }}\n[patch.crates-io]\nfreetype-sys = {{ path = \"b\" }}")));
        assert!(!lacks("[dependencies]\nagentengine = \"1\""));
    }
}
