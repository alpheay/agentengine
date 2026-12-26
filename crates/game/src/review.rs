//! What `check` says about models: one that somebody asks for, inside the game or not, and all that are in it.
use crate::base::Base;
use crate::library::Library;
use agentengine_animation::{Picture, Review, review};
use agentengine_assets::{Assets, Kind, Model, Root, Texture, cook, read_gltf};
use agentengine_core::{Fault, Result, jobs};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// A line for each model of the game that is hardly meant to be as it is.
pub fn warnings(library: &Library) -> Vec<Fault> {
    let Some(assets) = library.assets() else { return Vec::new() };
    let one = |path: &String| look(&assets, path, &*assets.get::<Model>(path).ok()?).warning(path);
    jobs::map(&assets.list(Kind::Model, ""), one).into_iter().flatten().collect()
}

/// All about one model: the name of one in the game, or any file.
pub fn one(base: &Base, name: &str) -> Result<String> {
    let folder = base.folder.join("assets");
    let inside = Path::new(name).strip_prefix(&folder).map_or(name.into(), |path| path.to_string_lossy().into_owned());
    if Path::new(&inside).is_absolute() {
        return outside(Path::new(name), &base.folder);
    }
    let inside = inside.replace('\\', "/");
    let inside = inside.trim_start_matches("./").trim_start_matches("assets/");
    let (path, model) = base.library.find::<Model>(inside)?;
    let assets = base.library.assets().ok_or_else(|| Fault::new("the game has no assets"))?;
    Ok(format!("assets/{path}\n{}", look(&assets, &path, &model).text()))
}

fn look(assets: &Assets, path: &str, model: &Model) -> Review {
    let picture = |path: &&str| Some(((*path).to_owned(), Picture::from(&*assets.get::<Texture>(path).ok()?)));
    review(path, model, &model.images().iter().filter_map(picture).collect())
}

/// A file that is not in the game yet, cooked as if it was.
fn outside(file: &Path, game: &Path) -> Result<String> {
    let shown = file.display().to_string();
    let bytes = std::fs::read(file).map_err(|e| Fault::from(e).at(&shown, 0))?;
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let folder = file.parent().unwrap_or(Path::new(""));
    let beside = RefCell::new(BTreeSet::new());
    let read = |path: &str| {
        beside.borrow_mut().insert(path.to_owned());
        std::fs::read(folder.join(path)).ok()
    };
    let gltf = read_gltf(&name, &bytes, read).map_err(|fault| fault.at(&shown, 0))?;
    let mut needed = beside.into_inner();
    needed.extend(gltf.model.images().into_iter().filter(|path| !path.contains('#')).map(str::to_owned));

    let place = Aside(game.join(format!(".x/model-{}", std::process::id())));
    let (sources, out) = (place.0.join("sources"), place.0.join("cooked"));
    std::fs::create_dir_all(&sources)?;
    std::fs::write(sources.join(&name), &bytes)?;
    for path in needed.iter().filter(|path| Path::new(path).components().all(|c| matches!(c, Component::Normal(_)))) {
        let to = sources.join(path);
        std::fs::create_dir_all(to.parent().unwrap_or(&sources))?;
        // One that is missing is told below.
        let _ = std::fs::copy(folder.join(path), to);
    }
    cook(&[Root::new("", sources)], &out)?;
    let assets = Assets::open(&out)?;
    // Without its pictures it is not cooked, and there is still something to say.
    let review = match assets.get::<Model>(&name) {
        Ok(model) => look(&assets, &name, &model),
        Err(_) => look(&assets, &name, &gltf.model),
    };
    Ok(format!("{shown}, not in the game yet\n{}", review.text()))
}

/// A folder that is gone afterwards.
struct Aside(PathBuf);
impl Drop for Aside {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
