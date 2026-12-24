//! What a game can use by its name, from its own folder `assets` and from the engine, as text for an agent.
use crate::library::Library;
use crate::{effects, figures, sound};
use agentengine_assets::{Kind, Model};
use agentengine_core::Result;
use std::fmt::Write;

/// Everything that has a name.
pub fn all(library: &Library) -> String {
    let mut out = String::from("What the engine has. A file of the same name in `assets` takes its place.\n\n");
    let mut line = |what: &str, names: &str| {
        let _ = writeln!(out, "{what}: {names}");
    };
    line("Textures of a `material`", "checker, grid, dots");
    line("Tiles, as `sets = [\"blocks\"]` of a `tilemap`", "grass, stone (both solid), water, floor");
    line("Models of an `animator`, a `mesh.model`, a `collider`", "mannequin");
    line("Graphs of an `animator`", "person (stand, walk, run, jump and fall, as its `character` moves)");
    line("Effects of an `emitter` or `step.effect`", &agentengine_particles::names().collect::<Vec<_>>().join(", "));
    let named = |all: &[(&str, &str)]| all.iter().map(|(name, what)| format!("{name} ({what})")).collect::<Vec<_>>();
    line("Sounds of `step.sound` and `sounds`", &named(&sound::SOUNDS).join(", "));
    line("Sounds that go on, for `sound`", &named(&sound::LOOPS).join(", "));
    out.push_str("\nThe files of the game, below `assets`:\n");
    let before = out.len();
    let mut list = |what: &str, names: &[String]| {
        if !names.is_empty() {
            let _ = writeln!(out, "{what}: {}", names.join(", "));
        }
    };
    for (what, kind) in
        [("Pictures", Kind::Texture), ("Models", Kind::Model), ("Sounds", Kind::Sound), ("Fonts", Kind::Font)]
    {
        list(what, &library.list(kind, ""));
    }
    for (what, folder) in [("Effects", effects::FOLDER), ("Graphs", figures::FOLDER)] {
        let names = library.texts(folder).unwrap_or_default().into_iter().map(|(name, ..)| name);
        list(what, &names.collect::<Vec<_>>());
    }
    if out.len() == before {
        out.push_str("none yet\n");
    }
    out.push_str(
        "\n`describe` with the name of a model, a graph or an effect tells what is in it.\n\
        `describe sheets` and `describe effects` tell how these files are written. `effect:NAME`, `prefab:NAME`\n\
        and `model:NAME` are views of `sheet` and `shot` that show it alone.\n",
    );
    out
}

/// What is in a model, a graph or an effect. Nothing if there is none of this name.
pub fn one(library: &Library, name: &str) -> Option<Result<String>> {
    for (folder, own) in
        [(effects::FOLDER, agentengine_particles::source as fn(&str) -> _), (figures::FOLDER, figures::source)]
    {
        let files = match library.texts(folder) {
            Ok(files) => files,
            Err(fault) => return Some(Err(fault)),
        };
        if let Some((_, path, text)) = files.into_iter().find(|(file, ..)| file == name) {
            return Some(Ok(format!("# assets/{path}\n{text}")));
        }
        if let Some(text) = own(name) {
            return Some(Ok(format!(
                "# Of the engine. To change it, begin with a copy in assets/{folder}/{name}.toml\n{text}"
            )));
        }
    }
    if let Some(text) = figures::with_model(name, library, agentengine_animation::describe) {
        return Some(Ok(text));
    }
    // It is there, and has a mistake that somebody wants to know.
    let is_model = |path: &String| path == name || path.rsplit_once('.').is_some_and(|(stem, _)| stem == name);
    let fault = library.find::<Model>(name).err().filter(|_| library.list(Kind::Model, "").iter().any(is_model));
    fault.map(Err)
}
