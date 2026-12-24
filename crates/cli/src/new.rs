//! `new`: the files of a small game that already runs.
//!
//! Everything in `templates/common` goes into every game, and `templates/flat` or `templates/space` on
//! top of it. A file whose name ends in `.template` loses that ending: it keeps cargo and git from
//! taking `Cargo.toml` and `.gitignore` for their own. In text, `{{name}}` and the others are filled in.
use crate::out::Context;
use crate::problem::{Problem, Result};
use crate::process::ask;
use serde_json::json;
use std::fs;
use std::path::{Component, Path, PathBuf};

include!(concat!(env!("OUT_DIR"), "/templates.rs"));

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
/// The commit that this program was built from.
const COMMIT: &str = env!("AGENTENGINE_COMMIT");
/// Where it was built. The engine is still there when nobody has moved it.
const HERE: &str = env!("CARGO_MANIFEST_DIR");
/// The name of the folder for the engine as a submodule.
const SUBMODULE: &str = "engine";

/// More steps up than this lead out of the project, and then the whole path is easier to read.
const FAR: usize = 4;

/// What the instructions of a new game say about its scene files.
const FLAT: &str = "\
| | |
| --- | --- |
| `shape2`, `sprite`, `sprite_animation`, `text2`, `tilemap` | what can be seen |
| `solid = {}` | a collider in the form of the shape, or of all tiles with the tag `solid` |
| `body2`, `character2`, `joint2` | what falls and rolls, what walks and jumps, what holds them together |
| `walker` with a goal | seen from above, finds its way around all that is solid, with `step.navigate2` in the code |
| `area` | ground that costs walkers more or less, or is closed to them |
| `camera2`, `light2`, `ambient2`, `parallax`, `emitter` | the view, light, the distance, effects |
| `sound`, `sounds` | a sound or music that goes on; those of jumps, landings, hits and events of a sprite sheet |
";
const SPACE: &str = "\
| | |
| --- | --- |
| `mesh`, `material`, `light`, `sky`, `camera` | what can be seen |
| `solid = {}` | a collider in the form of the mesh or model |
| `body`, `character`, `joint` | what falls and rolls, what walks and jumps, what holds them together |
| `walker` with a goal | finds its way around everything solid and whatever moves |
| `link`, `area` | a ladder, jump or door for walkers; mud, a road or a closed place |
| `animator` with a model and `graph = \"person\"` | stands, walks, runs and jumps as its `character` does |
| `emitter`, `attached`, `turns` | effects, what is held in a hand, looking where one goes |
| `sound`, `sounds` | a sound or music that goes on; those of steps, jumps, landings and hits |
";

/// Where the engine of the new game comes from.
#[derive(Clone, Debug, PartialEq)]
enum Engine {
    Path(PathBuf),
    Git { url: String, rev: String },
}

pub fn run(context: &mut Context, name: &str, flat: bool, engine: Option<&str>) -> Result<()> {
    let folder = context.folder.join(name);
    let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) || !name.chars().all(plain) {
        return Err(Problem::usage(format!("`{name}` cannot name a game"))
            .fix("start with a letter, then letters, digits, - and _"));
    }
    if fs::read_dir(&folder).is_ok_and(|mut files| files.next().is_some()) {
        return Err(Problem::no(format!("{} is not empty", folder.display())).fix("choose another name"));
    }
    let made = !folder.exists();
    fs::create_dir_all(&folder).map_err(|e| Problem::file(&folder, &e))?;
    let done = fill_in(context, &name, &folder, flat, engine);
    if done.is_err() && made {
        // Nothing is in it that somebody could miss, and the next try finds its place free.
        let _ = fs::remove_dir_all(&folder);
    }
    done
}

fn fill_in(context: &mut Context, name: &str, folder: &Path, flat: bool, engine: Option<&str>) -> Result<()> {
    let top = |folder: &Path| ask("git", &["-C", &folder.to_string_lossy(), "rev-parse", "--show-toplevel"]);
    if top(folder).is_none() {
        // As cargo does. Without git the game works as well.
        ask("git", &["init", "-q", &folder.to_string_lossy()]);
    }
    let engine = match engine {
        None => found(folder),
        Some("git") => Engine::Git { url: REPOSITORY.into(), rev: COMMIT.into() },
        Some("submodule") => submodule(folder, REPOSITORY)?,
        Some(from) => match from.strip_prefix("submodule=") {
            Some(url) => submodule(folder, url)?,
            None if from.contains("://") || from.starts_with("git@") => {
                let (url, rev) = from.rsplit_once('#').unwrap_or((from, ""));
                Engine::Git { url: url.into(), rev: rev.into() }
            }
            None => Engine::Path(context.folder.join(from)),
        },
    };
    if let Engine::Path(path) = &engine
        && !is_engine(path)
    {
        let problem = Problem::usage(format!("there is no Agent Engine in {}", path.display()));
        return Err(problem.fix("name its folder, `git`, `submodule` or an address with `--engine`"));
    }
    let mut values = values(name, folder, &engine);
    let kind = if flat { "flat" } else { "space" };
    values.push(("physics", if flat { "physics-flat" } else { "physics" }.to_owned()));
    values.push(("parts", if flat { FLAT } else { SPACE }.trim_end().to_owned()));
    let mut count = 0;
    // What is in the second folder replaces the first.
    for part in ["common", kind] {
        for (path, content) in FILES {
            let Some(path) = path.strip_prefix(part).and_then(|path| path.strip_prefix('/')) else { continue };
            let file = folder.join(path.strip_suffix(".template").unwrap_or(path));
            if let Some(folder) = file.parent() {
                fs::create_dir_all(folder).map_err(|e| Problem::file(folder, &e))?;
            }
            count += usize::from(!file.exists());
            let filled = std::str::from_utf8(content).map(|text| fill(text, &values));
            let content = filled.as_ref().map_or(*content, |text| text.as_bytes());
            fs::write(&file, content).map_err(|e| Problem::file(&file, &e))?;
        }
    }
    let shown = folder.strip_prefix(&context.folder).unwrap_or(folder).display().to_string();
    let source = match &engine {
        Engine::Path(path) => format!("the engine in {}", relative(folder, path)),
        Engine::Git { url, rev } => format!("{url} at {}", if rev.is_empty() { "its newest commit" } else { rev }),
    };
    let mut text = vec![
        format!(
            "made {shown}, a game in {} dimensions with {count} files and {source}",
            if flat { "two" } else { "three" }
        ),
        format!("next: cd {shown} && agentengine run \"step 60; state\"    (the first build takes some minutes)"),
    ];
    text.extend(claimed(folder).map(|(manifest, member)| {
        format!("fix: add \"{member}\" to `exclude` in {}, whose `members` would take it in", manifest.display())
    }));
    context.answer(text, &json!({"folder": folder, "files": count}), "");
    Ok(())
}

fn is_engine(folder: &Path) -> bool {
    folder.join("crates").join("agentengine").join("Cargo.toml").is_file()
}

/// The engine that is already there: in the repository of the new game, or where this program was built.
fn found(folder: &Path) -> Engine {
    for above in folder.ancestors().skip(1) {
        if is_engine(above) {
            return Engine::Path(above.to_owned());
        }
        let modules = fs::read_to_string(above.join(".gitmodules")).unwrap_or_default();
        let paths = modules.lines().filter_map(|line| line.trim().strip_prefix("path = "));
        if let Some(path) = paths.map(|path| above.join(path)).find(|path| is_engine(path)) {
            return Engine::Path(path);
        }
    }
    let built = Path::new(HERE).join("..").join("..");
    // `cargo install --git` builds in a folder that cargo can remove at any time.
    let passing = HERE.replace('\\', "/").contains("/git/checkouts/");
    match built.canonicalize() {
        Ok(built) if is_engine(&built) && !passing => Engine::Path(built),
        _ => Engine::Git { url: REPOSITORY.into(), rev: COMMIT.into() },
    }
}

fn submodule(folder: &Path, url: &str) -> Result<Engine> {
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git").arg("-C").arg(folder).args(args).output();
        let out = out.map_err(|e| Problem::no(format!("git does not start: {e}")))?;
        let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        if out.status.success() { Ok(()) } else { Err(Problem::no(format!("git submodule: {said}"))) }
    };
    git(&["submodule", "add", "--", url, SUBMODULE])?;
    Ok(Engine::Path(folder.join(SUBMODULE)))
}

fn values(name: &str, folder: &Path, engine: &Engine) -> Vec<(&'static str, String)> {
    let source = |inside: &str| match engine {
        Engine::Path(path) => format!("path = {:?}", format!("{}/{inside}", relative(folder, path))),
        Engine::Git { url, rev } if rev.is_empty() => format!("git = {url:?}"),
        Engine::Git { url, rev } => format!("git = {url:?}, rev = {rev:?}"),
    };
    let inside = match engine {
        Engine::Path(path) => {
            path.strip_prefix(folder).ok().map(|path| format!("exclude = [{:?}]\n", path.to_string_lossy()))
        }
        Engine::Git { .. } => None,
    };
    let title: String = name
        .split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| part[..1].to_uppercase() + &part[1..] + " ")
        .collect();
    vec![
        ("name", name.to_owned()),
        ("title", title.trim_end().to_owned()),
        ("crate", name.replace('-', "_")),
        ("engine", source("crates/game")),
        ("freetype", source("vendor/freetype-sys")),
        ("exclude", inside.unwrap_or_default()),
        ("rust", env!("AGENTENGINE_RUST").to_owned()),
    ]
}

fn fill(text: &str, values: &[(&str, String)]) -> String {
    values.iter().fold(text.to_owned(), |text, (key, value)| text.replace(&format!("{{{{{key}}}}}"), value))
}

/// The way from one folder to another, as every system reads it.
fn relative(from: &Path, to: &Path) -> String {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let (from, to) = (real(from), real(to));
    let (a, b): (Vec<Component>, Vec<Component>) = (from.components().collect(), to.components().collect());
    let same = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    if same == 0 || a.len() - same > FAR {
        // Another drive of Windows, or a place that has nothing to do with this one.
        return to.to_string_lossy().replace('\\', "/");
    }
    let up = std::iter::repeat_n("..".to_owned(), a.len() - same);
    let down = b[same..].iter().map(|part| part.as_os_str().to_string_lossy().into_owned());
    up.chain(down).collect::<Vec<_>>().join("/")
}

/// The workspace above that would take the new game for one of its members, and how it would call it.
fn claimed(folder: &Path) -> Option<(PathBuf, String)> {
    for above in folder.ancestors().skip(1) {
        let manifest = above.join("Cargo.toml");
        let Ok(text) = fs::read_to_string(&manifest) else { continue };
        let Some(workspace) = text.parse::<toml::Table>().ok().and_then(|mut table| table.remove("workspace")) else {
            continue;
        };
        let own = folder.strip_prefix(above).ok()?.to_string_lossy().replace('\\', "/");
        let fits = |pattern: &str| {
            let (pattern, own): (Vec<&str>, Vec<&str>) = (pattern.split('/').collect(), own.split('/').collect());
            pattern.len() == own.len() && pattern.iter().zip(&own).all(|(p, o)| *p == "*" || p == o)
        };
        let lists = |key: &str| {
            let items = workspace.get(key).and_then(|list| list.as_array()).cloned().unwrap_or_default();
            items.iter().filter_map(|item| item.as_str()).any(|item| fits(item) || own == item)
        };
        return (lists("members") && !lists("exclude")).then_some((manifest, own));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ways_between_folders() {
        let way = |a: &str, b: &str| relative(Path::new(a), Path::new(b));
        assert_eq!(way("/no/games/ball", "/no/engine"), "../../engine");
        assert_eq!(way("/no/ball", "/no/ball/engine"), "engine");
        assert_eq!(way("/no/a/b/c/d/ball", "/no/engine"), "/no/engine");
    }

    #[test]
    fn dependencies_of_every_kind() {
        let get = |engine: Engine| {
            let values = values("big-ball", Path::new("/no/big-ball"), &engine);
            fill("{{name}} {{title}} {{crate}} {{engine}} [{{exclude}}]", &values)
        };
        assert_eq!(
            get(Engine::Path("/no/big-ball/engine".into())),
            "big-ball Big Ball big_ball path = \"engine/crates/game\" [exclude = [\"engine\"]\n]"
        );
        assert_eq!(
            get(Engine::Git { url: "https://a/b".into(), rev: "12".into() }),
            "big-ball Big Ball big_ball git = \"https://a/b\", rev = \"12\" []"
        );
    }
}
