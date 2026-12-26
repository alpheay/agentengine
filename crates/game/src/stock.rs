//! What a game can use by its name, from its own folder `assets` and from the engine, as text for an agent.
use crate::library::Library;
use crate::{effects, figures, ground, materials, sound};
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
    line("Decals of `step.decal`", &agentengine_land::DECALS.join(", "));
    line("Plants of a `scatter`", "tree, pine, birch, palm, dead_tree, bush, cactus, rock");
    line("Themes of a `terrain_look`", "meadow, forest, autumn, desert, snow, ash");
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
    let folders = [
        ("Effects", effects::FOLDER),
        ("Graphs", figures::FOLDER),
        ("Decals", ground::FOLDER),
        ("Materials", materials::FOLDER),
        ("Music", sound::MUSIC),
    ];
    for (what, folder) in folders {
        let names = library.texts(folder).unwrap_or_default().into_iter().map(|(name, ..)| name);
        list(what, &names.collect::<Vec<_>>());
    }
    if out.len() == before {
        out.push_str("none yet\n");
    }
    out.push_str(
        "\n`describe` with the name of a model, a graph, an effect, a decal or a material tells what is in it.\n\
        `describe sheets`, `effects`, `decals`, `materials` and `music` tell how these files are written.\n\
        `effect:NAME`, `prefab:NAME`, `model:NAME` and `material:NAME` are views of `sheet` and `shot` that show it\n\
        alone.\n\
        A sound `hit` can be several files, `hit-1.ogg`, `hit-2.ogg` and so on, which take turns.\n",
    );
    out.push_str(RULES);
    out
}

const RULES: &str = r#"
Most files need no rule. Those that do have one in `assets/assets.toml`, and a later one wins:

    [[model]]
    files = ["statues/*.glb"]
    lods = false               # No coarser versions for the distance. `true` makes them below 10,000 triangles too.
    compress = true            # Large pictures inside in blocks: a quarter of the memory.
    [[texture]]
    files = ["paint/*.png"]
    compress = "color"         # Or "normal" for bumps, or "none".
    mipmaps = true             # Smaller versions for the distance.
    alpha_border = true        # Color around what is cut out, so that no edge shows.
    scale = 2.0                # Of an svg.
    [[sound]]
    files = ["*-loop.wav"]
    loop = [0, -1]             # The first and the last frame that repeat. -1 is the end.
    compress = false

`agentengine check --model FILE` tells the triangles of a model, near and far, and what it costs.
"#;

/// What is in a model, a graph, an effect, a decal, a material or a piece of music. Nothing if there is none of this name.
pub fn one(library: &Library, name: &str) -> Option<Result<String>> {
    let particles = |name: &str| agentengine_particles::source(name).map(str::to_owned);
    let graphs = |name: &str| figures::source(name).map(str::to_owned);
    let all: [(&str, &dyn Fn(&str) -> Option<String>); 5] = [
        (effects::FOLDER, &particles),
        (figures::FOLDER, &graphs),
        (ground::FOLDER, &ground::source),
        (sound::MUSIC, &|_| None),
        (materials::FOLDER, &|_| None),
    ];
    for (folder, own) in all {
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
    let what = |file: &Model| agentengine_animation::describe(file) + &crate::dye::describe(file, library);
    if let Some(text) = figures::with_model(name, library, what) {
        return Some(Ok(text));
    }
    // It is there, and has a mistake that somebody wants to know.
    let is_model = |path: &String| path == name || path.rsplit_once('.').is_some_and(|(stem, _)| stem == name);
    let fault = library.find::<Model>(name).err().filter(|_| library.list(Kind::Model, "").iter().any(is_model));
    fault.map(Err)
}
