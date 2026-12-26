//! What `check` says about models: one that somebody asks for, inside the game or not, and all that are in it.
use crate::absent::{Page, pages};
use crate::base::Base;
use crate::look::Mesh;
use crate::places::Places;
#[cfg(feature = "physics")]
use agentengine_animation::solid;
use agentengine_animation::{Animator, Graph, Picture, Remedy, Review, review};
use agentengine_assets::{Assets, Kind, Model, Root, Rules, Texture, cook, read_gltf};
use agentengine_core::{Fault, Result, Vec3, jobs};
use agentengine_world::{Entity, Transform, World};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

/// A line for each model of the game that is hardly meant to be as it is. What a scene or a graph can put right counts
/// only where one of them shows the model as it is.
pub fn warnings(base: &Base) -> Vec<Fault> {
    let Some(assets) = base.library.assets() else { return Vec::new() };
    let rules = rules(&base.folder.join("assets"));
    let one = |path: &String| Some((path.clone(), look(&assets, &rules, path, &*assets.get::<Model>(path).ok()?)));
    let reviews: Vec<(String, Review)> = jobs::map(&assets.list(Kind::Model, ""), one).into_iter().flatten().collect();
    let is_asked = reviews.iter().flat_map(|(_, review)| &review.findings).any(|f| f.sure && f.remedy.is_some());
    let shown = if is_asked { shown(base) } else { BTreeMap::new() };
    let warning = |(path, review): &(String, Review)| {
        let places = shown.get(path).map_or(&[][..], |places| places);
        review.warning(path, |remedy| places.iter().any(|has| !has.contains(&remedy)))
    };
    let mut all: Vec<Fault> = reviews.iter().filter_map(warning).collect();
    #[cfg(feature = "physics")]
    all.extend(heavy(base));
    all
}

/// The models that are `solid` with more triangles than a game wants to pay for, each where somebody says so first.
#[cfg(feature = "physics")]
fn heavy(base: &Base) -> Vec<Fault> {
    let (mut told, mut all) = (BTreeSet::new(), Vec::new());
    for world in pages(base).iter().map(|page| &page.world) {
        for (entity, _) in world.all::<crate::Solid>() {
            let Some(Mesh::Model { file, part }) = world.get(entity) else { continue };
            let name = if part.is_empty() { file.clone() } else { format!("{file}#{part}") };
            if !told.insert(name.clone()) {
                continue;
            }
            let Some((points, triangles)) = crate::bodies::triangles(&name, &base.library) else { continue };
            let first = points.first().copied().unwrap_or_default();
            let (low, high) = points.iter().fold((first, first), |(low, high), one| (low.min(*one), high.max(*one)));
            let Some((cause, fix)) = solid(triangles.len(), low, high) else { continue };
            let source = base.scenes.where_from(world, &format!("{}/solid", world.label(entity)));
            let place = source.ok().and_then(|source| source.lines.first().cloned());
            let (file, line, _) = place.unwrap_or_default();
            all.push(crate::base::shown(Fault::new(format!("`{name}`: {cause}")).fix(fix).at(file, line)));
        }
    }
    all
}

/// By the path of each model, what every entity that shows it has done about it. A prefab counts only for a model that
/// no scene shows, since a scene can still change what a prefab says.
fn shown(base: &Base) -> BTreeMap<String, Vec<Vec<Remedy>>> {
    let texts = base.library.texts(crate::figures::FOLDER).unwrap_or_default();
    let scale =
        |(name, path, text): (String, String, String)| Some((name, Graph::parse(&path, &text).ok()?.figure.scale));
    let graphs: BTreeMap<String, f64> = texts.into_iter().filter_map(scale).collect();
    let mut paths = BTreeMap::new();
    let (scenes, prefabs): (Vec<Page>, Vec<Page>) = pages(base).into_iter().partition(|page| page.is_scene);
    let [mut all, more] = [scenes, prefabs].map(|pages| {
        let mut found = BTreeMap::<String, Vec<Vec<Remedy>>>::new();
        for world in pages.iter().map(|page| &page.world) {
            for entity in world.entities() {
                let Some((name, has)) = remedies(world, entity, &graphs) else { continue };
                let path = paths.entry(name.to_owned()).or_insert_with(|| base.library.path(Kind::Model, name));
                if let Some(path) = path {
                    found.entry(path.clone()).or_default().push(has);
                }
            }
        }
        found
    });
    for (path, places) in more {
        all.entry(path).or_insert(places);
    }
    all
}

/// The model that an entity shows, and what has been done about it there.
fn remedies<'a>(world: &'a World, entity: Entity, graphs: &BTreeMap<String, f64>) -> Option<(&'a str, Vec<Remedy>)> {
    let (name, part, scale) = match (world.get::<Mesh>(entity), world.get::<Animator>(entity)) {
        (Some(Mesh::Model { file, part }), _) => (file.as_str(), part.as_str(), 1.),
        (_, Some(animator)) => (animator.model.as_str(), "", graphs.get(&animator.graph).copied().unwrap_or(1.)),
        _ => return None,
    };
    let basis = Places::default().global(world, entity, 1.).basis;
    let is_scaled = basis.get_scale().to_array().iter().any(|own| (f64::from(own.abs()) * scale - 1.).abs() > 1e-3);
    let up = (basis * Vec3::UP).normalized();
    let is_apart = world.get::<Transform>(entity).is_some_and(|own| own.position != Vec3::ZERO);
    let has = [
        (Remedy::Scale, is_scaled),
        (Remedy::Turn, up.dot(Vec3::UP) < 0.999),
        (Remedy::Parent, world.parent(entity).is_some() && is_apart),
        (Remedy::Part, !part.is_empty()),
    ];
    Some((name, has.into_iter().filter(|(_, done)| *done).map(|(remedy, _)| remedy).collect()))
}

/// All about one model: the name of one in the game, or any file.
pub fn one(base: &Base, name: &str) -> Result<String> {
    let folder = base.folder.join("assets");
    let inside = below(Path::new(name), &folder).unwrap_or_else(|| name.into());
    if inside.is_absolute() {
        return outside(&inside, &base.folder);
    }
    let inside = inside.to_string_lossy().replace('\\', "/");
    let inside = inside.trim_start_matches("./").trim_start_matches("assets/");
    let (path, model) = base.library.find::<Model>(inside)?;
    let assets = base.library.assets().ok_or_else(|| Fault::new("the game has no assets"))?;
    Ok(format!("assets/{path}\n{}", look(&assets, &rules(&folder), &path, &model).text()))
}

/// The path of a file below a folder, also when one of them is written with `..` or leads through a link.
fn below(file: &Path, folder: &Path) -> Option<PathBuf> {
    let is_plain = |path: &&Path| path.components().all(|part| matches!(part, Component::Normal(_)));
    if let Some(path) = file.strip_prefix(folder).ok().filter(is_plain) {
        return Some(path.to_owned());
    }
    let file = file.is_absolute().then(|| file.canonicalize().ok()).flatten()?;
    file.strip_prefix(folder.canonicalize().ok()?).ok().map(Path::to_owned)
}

/// Whoever cooks the files tells what is wrong with the rules.
fn rules(sources: &Path) -> Rules {
    Rules::read(sources).unwrap_or_default()
}

fn look(assets: &Assets, rules: &Rules, path: &str, model: &Model) -> Review {
    let asked = rules.compresses(path);
    let picture = |image: &&str| {
        let picture = Picture::from(&*assets.get::<Texture>(image).ok()?);
        Some(((*image).to_owned(), Picture { asked: asked && image.contains('#'), ..picture }))
    };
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
    // The game has rules for all of its models, such as for pictures in blocks.
    let own = sources.join("assets.toml");
    let _ = std::fs::copy(game.join("assets/assets.toml"), &own);
    let roots = [Root::new("", &sources)];
    if cook(&roots, &out).is_err() {
        // Those with a mistake in them are told by a plain `check`.
        let _ = std::fs::remove_file(own);
        cook(&roots, &out)?;
    }
    let (assets, rules) = (Assets::open(&out)?, rules(&sources));
    // Without its pictures it is not cooked, and there is still something to say.
    let review = match assets.get::<Model>(&name) {
        Ok(model) => look(&assets, &rules, &name, &model),
        Err(_) => look(&assets, &rules, &name, &gltf.model),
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

#[test]
fn an_entity_can_put_right_what_is_odd_in_its_model() {
    let mut world = World::new();
    let (table, cup, coin) = (world.spawn("table"), world.spawn("cup"), world.spawn("coin"));
    let up = |x: f64| agentengine_core::Quat::from_axis_angle(Vec3::RIGHT, x);
    world.with(table, Mesh::model("kit.glb")).with(table, Transform::at(Vec3::new(4., 0., 0.)));
    world.with(cup, Mesh::Model { file: "kit.glb".into(), part: "cup".into() });
    world.with(cup, Transform { position: Vec3::UP, rotation: up(-1.57), ..Transform::default() });
    world.attach(cup, Some(table)).unwrap();
    world.with(coin, Mesh::model("kit.glb")).with(coin, Transform { scale: Vec3::splat(0.01), ..Transform::default() });
    let has = |entity| remedies(&world, entity, &BTreeMap::new()).unwrap().1;
    assert_eq!(has(table), []);
    assert_eq!(has(cup), [Remedy::Turn, Remedy::Parent, Remedy::Part]);
    assert_eq!(has(coin), [Remedy::Scale]);
}
