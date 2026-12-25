//! Finds the engine that a game uses, whether that is a folder, a submodule or an address of Git, because its pieces
//! lie beside its crates.
use crate::out::Context;
use crate::problem::{Problem, Result};
use crate::process::ask;
use crate::{compile, new};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The crate that every game depends on.
const CRATE: &str = "agentengine-game";

pub struct Engine {
    pub folder: PathBuf,
}

/// The game in whose folder somebody calls.
pub struct Game {
    pub root: PathBuf,
    /// What of the engine it has switched on.
    pub features: BTreeSet<String>,
    /// The files in `src` with which its crates begin, such as `src/main.rs`.
    pub crates: Vec<PathBuf>,
}

impl Engine {
    pub fn kits(&self) -> Result<PathBuf> {
        let kits = self.folder.join("kits");
        if kits.join("README.md").is_file() {
            return Ok(kits);
        }
        Err(Problem::no(format!("the engine in {} has no folder `kits`", self.folder.display()))
            .fix("it is older than the pieces: take a newer engine in Cargo.toml"))
    }

    pub fn recipes(&self) -> Result<PathBuf> {
        let recipes = self.folder.join("docs").join("recipes");
        if recipes.join("README.md").is_file() {
            return Ok(recipes);
        }
        Err(Problem::no(format!("the engine in {} has no folder `docs/recipes`", self.folder.display()))
            .fix("it is older than the recipes: take a newer engine in Cargo.toml"))
    }

    /// `0.1.0 a10f93612345`: the version, and the commit if Git knows it.
    pub fn version(&self) -> String {
        let manifest = fs::read_to_string(self.folder.join("Cargo.toml")).unwrap_or_default();
        let number = manifest.parse::<toml::Table>().ok().and_then(|table| {
            let number = table.get("workspace")?.get("package")?.get("version")?.as_str()?;
            Some(number.to_owned())
        });
        let git = |what: &str| ask("git", &["-C", &self.folder.to_string_lossy(), "rev-parse", what]);
        // In a copy without Git, the commit of the repository around it says nothing about the engine.
        let commit = git("--show-prefix").filter(|inside| inside.trim().is_empty()).and_then(|_| git("HEAD"));
        let commit = commit.map(|commit| commit.trim().chars().take(12).collect());
        number.into_iter().chain(commit).collect::<Vec<String>>().join(" ")
    }
}

/// The engine of the game here, or else the one that this program was built from. The game is a problem if there is
/// none, which only matters to who needs one.
pub fn find(context: &Context) -> Result<(Engine, Result<Game>)> {
    let near = context.folder.ancestors().find(|folder| folder.join("Cargo.toml").is_file());
    let mut why = "there is no game here";
    if near.is_some() {
        let all = metadata(context)?;
        if let Some(folder) = folder_of(&all) {
            return Ok((Engine { folder }, game(context, &all)));
        }
        why = "the program here does not use Agent Engine";
    }
    let none = Err(Problem::usage(why)
        .fix("go to the folder of a game, name it with `-C FOLDER`, or make one with `agentengine new NAME`"));
    match new::found(&context.folder.join("game")) {
        new::Engine::Path(folder) => Ok((Engine { folder }, none)),
        new::Engine::Git { .. } => Err(Problem::no(format!("{why}, and this program knows no other engine"))
            .fix("the pieces belong to an engine: go to the folder of a game")),
    }
}

/// The folder of an engine at an address: cargo fetches it, and keeps the whole repository.
pub fn fetch(context: &Context, dependency: &str) -> Result<Engine> {
    let folder = std::env::temp_dir().join("agentengine").join(format!("engine-{}", std::process::id()));
    let write = |path: PathBuf, text: String| {
        let folder = path.parent().unwrap_or(&path).to_owned();
        fs::create_dir_all(folder).and_then(|()| fs::write(&path, text)).map_err(|e| Problem::file(&path, &e))
    };
    let manifest = format!(
        "[package]\nname = \"engine\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[workspace]\n[dependencies]\n\
         {CRATE} = {{ {dependency}, default-features = false }}\n"
    );
    write(folder.join("src").join("lib.rs"), String::new())?;
    write(folder.join("Cargo.toml"), manifest)?;
    let found = metadata(&context.part(folder.clone(), context.timeout));
    let _ = fs::remove_dir_all(&folder);
    folder_of(&found?).map(|folder| Engine { folder }).ok_or_else(|| Problem::no("cargo does not say where it is"))
}

fn metadata(context: &Context) -> Result<Value> {
    let ask = |more: &[&str]| compile::cargo(context, &[&["metadata", "--format-version", "1"], more].concat());
    // Without a question to the network it takes a third of a second.
    let mut output = ask(&["--offline"])?;
    if !output.success {
        output = ask(&[])?;
    }
    if !output.success {
        return Err(compile::failed(&output, &[]));
    }
    serde_json::from_str(output.text.trim()).map_err(|e| Problem::no(format!("cargo metadata: {e}")))
}

fn packages(all: &Value) -> impl Iterator<Item = &Value> {
    all["packages"].as_array().into_iter().flatten()
}

/// `crates/game/Cargo.toml` lies two folders below the engine.
fn folder_of(all: &Value) -> Option<PathBuf> {
    let manifest = packages(all).find(|package| package["name"] == CRATE)?["manifest_path"].as_str()?;
    Some(Path::new(manifest).parent()?.parent()?.parent()?.to_owned())
}

fn game(context: &Context, all: &Value) -> Result<Game> {
    let root = |package: &Value| Path::new(package["manifest_path"].as_str().unwrap_or_default()).parent().map(real);
    let engine = |package: &Value| {
        let needs = package["dependencies"].as_array().into_iter().flatten();
        needs.filter(|need| need["kind"].is_null()).find(|need| need["name"] == CRATE).cloned()
    };
    let near = context.folder.ancestors().find(|folder| folder.join("Cargo.toml").is_file()).map(real);
    let here = packages(all).find(|package| root(package) == near);
    let package = if let Some(package) = here {
        package
    } else {
        // The top of a workspace, which may have one game or many.
        let members = all["workspace_members"].as_array().into_iter().flatten();
        let members: Vec<&Value> = members.collect();
        let games: Vec<&Value> =
            packages(all).filter(|package| members.contains(&&package["id"]) && engine(package).is_some()).collect();
        match &games[..] {
            [one] => *one,
            [] => return Err(Problem::usage("there is no game here").fix("make one with `agentengine new NAME`")),
            _ => {
                let top = near.unwrap_or_default();
                let names: Vec<String> = games
                    .iter()
                    .filter_map(|game| Some(root(game)?.strip_prefix(&top).ok()?.display().to_string()))
                    .collect();
                return Err(Problem::usage(format!("there are {} games here", games.len())).fix(format!(
                    "name one, such as `-C {}`: {}",
                    names[0],
                    names.join(", ")
                )));
            }
        }
    };
    let Some(need) = engine(package) else {
        let name = package["name"].as_str().unwrap_or_default();
        return Err(Problem::usage(format!("`{name}` does not use {CRATE}")).fix("go to the folder of a game"));
    };
    let root = root(package).unwrap_or_default();
    let src = root.join("src");
    let starts = |target: &Value| {
        let kinds = target["kind"].as_array().into_iter().flatten();
        kinds.into_iter().any(|kind| kind == "bin" || kind == "lib")
    };
    let targets = package["targets"].as_array().into_iter().flatten().filter(|target| starts(target));
    let files = targets.filter_map(|target| target["src_path"].as_str()).map(PathBuf::from);
    let crates = files.filter(|file| file.parent().map(real) == Some(src.clone())).collect();
    Ok(Game { root, features: features(all, package, &need), crates })
}

/// Cargo and this program can name the same folder differently, as with a link in between.
fn real(path: &Path) -> PathBuf {
    crate::kept::real(path).unwrap_or_else(|| path.to_owned())
}

/// All that the game switches on in the engine, by itself or by one of its own features.
fn features(all: &Value, package: &Value, need: &Value) -> BTreeSet<String> {
    let texts = |value: &Value| {
        let items = value.as_array().into_iter().flatten();
        items.filter_map(|item| item.as_str().map(str::to_owned)).collect::<Vec<_>>()
    };
    let mut open = texts(&need["features"]);
    open.extend((need["uses_default_features"] == true).then(|| "default".to_owned()));
    for feature in package["features"].as_object().into_iter().flat_map(|own| own.values()) {
        open.extend(
            texts(feature).iter().filter_map(|one| Some(one.strip_prefix(CRATE)?.strip_prefix('/')?.to_owned())),
        );
    }
    let known = packages(all).find(|package| package["name"] == CRATE).map(|package| &package["features"]);
    let mut found = BTreeSet::new();
    while let Some(feature) = open.pop() {
        if let Some(more) = known.and_then(|known| known.get(&feature)) {
            open.extend(texts(more).into_iter().filter(|one| !found.contains(one)));
        }
        found.insert(feature);
    }
    found
}
