//! The types of a game as text, for somebody who has not read its code.
use crate::base::Base;
use crate::game::{Game, Settings};
use agentengine_core::{Fault, Reload, Result};
use agentengine_reflect::{FieldShape, Reflect, Shape, Shapes, TypeKind, TypeShape, Value, closest, json};
use agentengine_world::Types;
use std::fmt::Write;

const SHEETS: &str = "\
What is in an image: `assets/hero.toml` beside `assets/hero.png`. Without this file the whole image is frame 0.

    grid = { size = [16, 16] }                              # Frames are numbered row by row from the upper left.
    clips.run = { frames = \"0-5\", fps = 12, events = { 2 = \"step\" } }
    frames.door = [0, 48, 16, 32]                           # One with a name and a size of its own: x, y, width, height.
    pivots.door = [0.5, 0]                                  # Its point at the place of the entity, from the lower left.
    tags.solid = \"8-15\"                                     # Tiles that stop a body.
    terrains.grass = { kind = \"nine\", tiles = \"16-24\" }     # A tilemap says \"grass\", its neighbours choose the tile.
    slopes = { 30 = [0, 1] }                                # Ground that rises to the right, for a `solid` tilemap.

An entity shows it with `sprite = { image = \"hero.png\" }` and `sprite_animation = { clip = \"run\" }`.
";
const EFFECTS: &str = "\
Particles: `assets/effects/dust.toml` is the effect `dust` of an `emitter` and of `step.effect`.

    duration = 0.2
    [emitters.puff]
    burst = 12
    lifetime = [0.3, 0.6]                                 # A range: each particle has its own.
    speed = [1, 3]
    size = [[0, 0.2], [1, 0]]                             # A curve: from birth (0) to death (1).
    color = { any = [\"#ffd080\", \"#ff9040\"] }

`describe assets` lists those of the engine, and `describe fire` shows the file of one, to copy and change.
";
const GRAPHS: &str = "\
When a figure plays which clip: `assets/animations/fighter.toml` is the graph `fighter` of
`animator = { model = \"people/knight.glb\", graph = \"fighter\" }`. Without a graph every clip is a state, and
`person` is a graph of the engine for `idle`, `walk`, `run`, `jump` and `fall`.

    clips_from = [\"animations/person.glb\"]                # Clips of another file, for all models with these bones.
    start = \"ground\"
    [parameters]                                          # `animator.set(\"hurt\", true)`, `animator.trigger(\"strike\")`
    side = \"told\"                                         # The step writes it, see below.
    ahead = \"told\"
    aim = \"told\"
    strike = \"trigger\"
    dead = false
    [states.ground]                                       # A clip for each speed to the right and to the front.
    blend = \"side\"
    blend_y = \"ahead\"
    clips = { idle = [0, 0], walk = [0, 1.4], run = [0, 4], back = [0, -1.4], left = [-1.4, 0], right = [1.4, 0] }
    pace = [\"side\", \"ahead\"]                            # The feet do not slide, whatever the way.
    pitch = \"aim\"                                         # Chest and arms point up and down.
    [states.strike]
    clip = \"strike\"
    once = true
    then = \"ground\"
    walk = 0                                              # It stands meanwhile. 0.5 walks half as fast.
    [states.death]
    clip = \"death\"
    once = true
    stays = true                                          # Until `animator.stand_up(\"ground\", 0.3)`.
    [clips.strike]
    windows = { hit = [0.3, 0.45], cancel = [0.6, 1.0] }  # `animator.is_in(\"hit\")`, and the events `hit`, `hit.end`.
    [[transitions]]
    from = \"ground\"
    to = \"strike\"
    when = \"strike\"
    fade = 0.1
    [[transitions]]
    from = \"strike\"
    to = \"ground\"
    when = \"cancel and ahead > 0.5\"
    [[transitions]]
    to = \"death\"
    when = \"dead\"

What the step tells a graph with a `character`, on the figure or its parent: `speed` over the ground and `grounded` by
their names alone, and if the parameter is `\"told\"`:

    ahead, side    Metres per second to where the figure looks, and to its right. `turns` says where it looks.
    turning        Degrees per second to the right.
    rising         Metres per second up.
    aim            Degrees up to what `turns = { at = .. }` names: the camera, somebody or a point.
    crouched       The collider is lower than it was.

`describe Animator` has what the code can do with it: `play_once_on`, `is_in`, `pause`, `flinch`, `reach`, `look_at`.
";

const MUSIC: &str = "\
Music in layers: `assets/music/forest.toml` is the piece `forest` of the component `music` and of `step.music`. Its files
have the same length, run on the same sample, and come and go with the heat, from 0 (calm) to 1 (a fight).

    tempo = 96                                            # With it changes wait for the next bar.
    beats = 4
    duck = 0.5                                            # Gives way to loud sounds and to speech.
    [layers.calm]
    file = \"forest-calm.ogg\"                             # Beside this file, or below `assets`.
    [layers.drums]
    file = \"forest-drums.ogg\"
    heat = [0.3, 0.6]                                     # Begins at 0.3, and is all there from 0.6 on.
    [stingers]
    found = \"found.ogg\"                                 # `step.stinger(\"found\")` plays it on the next beat.

In a scene `music = { name = \"forest\", heat = 0.3 }` on an entity, in code `step.music(\"forest\")` and `step.heat(0.3)`.
A single file needs no piece: `music.name = \"theme.ogg\"`. `inspect` tells which layers are heard, and how loud.
";

const PROFILE: &str = "\
What belongs to the player, and to no saved game and no state: how loud and how large, the keys that they have changed,
and what the game keeps for them. It is one file in the folder of the player, `player.profile.json`, and in a window of
`cargo run` it is `.x/saves/player.profile.json`. It is read before the first tick. Without a window everybody is new,
so that a test finds the same each time; `--player FILE` takes one.

    // In `Game::ui`: a page with settings, which needs no command and no field in the state.
    ui.preferences(&Preference::ALL);
    ui.max_height(320).scroll(|ui| ui.keys());

    // In `Game::settings`: what the page shows for an action, and a heading. An empty label hides one.
    settings.bindings.group(\"Moving\").action(\"jump\", [\"space\", \"pad south\"]).label(\"jump\", \"Jump\");

    // Progress. In `Game::new` it is `start.kept::<u32>(\"level\")`, in `Game::ui` `ui.kept`, in `Game::draw` `frame.kept`.
    let best = step.kept::<u32>(\"level\").unwrap_or(0);
    step.keep(\"level\", best.max(self.level));

    // The gamepads. It is only felt, and `play.rumbles()` tells a test of it.
    step.rumble(0.5, 0.2).curve = RumbleCurve::Fade;

`agentengine player` shows it, `player preferences/music 0.5`, `player keys/jump [\"j\"]` and `player kept/level 3` change
it. A recording and a file of `save` have what was kept, and never write into the file of a player.
";

const PROBES: &str = "\
Light that goes from wall to wall: rooms without a lamp are dark, a red wall colors the white one beside it, and what
lies in the shade of a yard takes its light from the walls around. It is worked out once, when the scene is first drawn.

    [entities.light]                                    # The middle of a box that ends in the outer walls.
    at = [0, 1.5, 0]
    probes = { size = [12, 3.4, 8], spacing = 1 }       # A point in every room at least, better three.
    [entities.mill]
    movable = {}                                        # The code turns it, so the walls do not know it.

What stands still throws light and stops it: meshes, terrain, lamps, the sun and the sky. Everything takes it.
- A lamp that goes on, off or flickers, or has another color: at once, and it costs nothing. One that comes to a place
  where none was takes about a tenth of a second there, once.
- A lamp that moves, on a figure or with `movable`, shines on what it reaches, and nothing throws that on. One that the
  code moves without `movable` is worked out in every picture, and a warning names it.
- A wall that comes, goes or gets another color: all is worked out again, in half a second for 500 points. The same
  for a door that the code turns, in every tick, and then a warning names it. Give it `movable = {}`: the light goes
  through it as if it were open. Or change it in one step, `open` or `closed`: both are kept.
- Glass, water, plants of `scatter`, grass, figures and moving bodies stop none of it.
- What is rough also takes its sheen from there, and not from the sky above the roof. What is polished mirrors the sky.
- The mesh of an entity with a `light` of its own is left out. Its lamp stands for it.

Too dark: a room in which no point lies gets nothing, so make the `spacing` smaller, or move the box by half of it.
`shot --overlay probes` shows every point in its light, and red those within something solid. `stats` tells how many
there are and what they cost. The brightness of the lamps is what counts: with bounces a room needs less of `sky.ambient`,
which only comes in through windows and doors now, and more of its lamps.
Too bright: a lamp nearer to a wall or a roof than a 64th of its `range` shines through it, 15 cm with 10 m. Hang it lower.
Before an open door the ground outside has some of the light within, up to half a `spacing` far.

What was worked out lies in `.x/probes` for the next start: up to 48 files, one for each scene and for each way in which
its doors are open or shut. `--export` draws every scene with `probes` as it begins and gives the players that light, and
all that was used since the last change in `assets`. So for doors take a `shot` of each state before. A scene that cannot
be drawn is named.
The first picture with `probes` that a player ever sees comes up to a second late, as the first with `sky.air` does. If that
hurts, give the scene of the title a small box too.
";
const DECALS: &str = "\
Signs and marks on whatever is there: `assets/decals/paint.toml` is the decal `paint` of `step.decal`.

    shape = { splat = { rough = 0.6 } }                   # Or `picture = \"paint.png\"`, whose alpha is its form.
    color = \"#2f7fd6\"
    roughness = 0.3
    life = 10                                             # Seconds until it begins to fade. 0 is for ever.
    fade = 2

One that stays is the component `decal` of an entity, with the same keys. It looks down, along -Y.
`describe assets` lists those of the engine, and `describe scorch` shows the file of one, to copy and change.
";
const MATERIALS: &str = "\
A surface with a name: `assets/materials/oak.toml` is what `material = \"oak\"` stands for.

    texture = \"textures/oak/color.webp\"                  # Below `assets`. Then `color` is white if nobody says it.
    normal = \"textures/oak/normal.jpg\"                   # Bumps, with green up.
    tile = 1.8                                            # Metres that the pictures cover.
    roughness = 0.7
    mapping = \"world\"                                   # One scale on boxes of any size. `own` for what moves.
    vary = \"tone\"                                       # Hides that the pictures repeat.

    material = \"oak\"                                     # In a scene or a prefab.
    material = { like = \"oak\", color = \"#ffd9b0\" }      # With other values. In a file `like` works too.
    material = { like = \"oak\", over = \"moss\" }          # `over` lies on what faces up, or see `by`.
    terrain_look = { ground = \"meadow\", path = \"dirt\" } # Color, pictures, tile and roughness of a terrain.

In code it is `Material::like(\"oak\")`. `sheet material:oak` shows one on a ball, a box, a floor and a wall. Finished ones
are in the group `material` of `agentengine kits`. `describe surfaces` tells of layers, puddles, wind and water.
";
const LAND: &str = "\
A landscape from a few numbers. Every key has a default, `describe terrain` and the names below have all of them.

    [entities.land]
    terrain = { size = [320, 320], kind = \"hills\", height = 34, width = 150, seed = 11, flat = 10, stamps = [
      { dig = { at = [42, -44], radius = 30, depth = 4, soft = 16 } },                     # The bed of a lake.
      { path = { points = [[-150, 60], [-40, 26], [0, 6], [-20, -158]], width = 2.6, soft = 6 } },
    ] }
    terrain_look = { theme = \"meadow\" }                # Colors, patterns, and where the cliffs begin.

    [entities.meadow]                                   # Whatever grows on it is a part of it.
    parent = \"land\"
    grass = { flowers = 1.5 }
    [entities.pines]
    parent = \"land\"
    scatter = { plant = \"pine\", density = 1.4, spacing = 3, limits = { clumps = 0.85, paths = 3 } }
    [entities.camp]                                     # Nothing grows here.
    at = [20, 0, 30]
    clearing = { radius = 9 }

    [entities.player]
    at = [0, 0, 6]
    on_ground = {}                                      # The land decides how high it is.

`kind` is one of flat, hills, mountains, islands, canyon, plateaus, dunes, or `picture = \"heights/map.png\"` has the
heights. `stamps` change the land in their order: raise, dig, flatten, path, paint. A `stamp` on an entity does the
same where that entity is. Terrain is solid, walkers go around what is too steep, and so are trees and rocks.
`scatter` also works on a `mesh.plane` or a `mesh.box`. `wind` moves all plants. `step.ground` tells the code how high
the land is.
";

/// How a file is written: an example, and every key.
fn file<T: Reflect>(example: &str) -> String {
    let mut shapes = Shapes::default();
    T::describe(&mut shapes);
    format!("{example}\n{}", plain(&shapes.text()))
}

/// A kind of files that the game has made up: every key, the shortest file there is, and all names.
fn own_files(base: &Base, folder: &str) -> Result<String> {
    let ending = base.types.ending_of_files(folder);
    let texts = base.library.texts_with(folder, ending)?;
    let names: Vec<&str> = texts.iter().map(|(name, ..)| name.as_str()).collect();
    let mut out =
        format!("Each `assets/{folder}/*.{ending}` is one of these. The running game takes a change over.\n\n");
    let _ = writeln!(out, "{}", plain(&base.types.about_files(folder).unwrap_or_default()));
    if let Some((_, path, text)) = texts.iter().min_by_key(|(name, _, text)| (text.len(), name)) {
        let _ = writeln!(out, "# assets/{path}\n\n{}\n", text.trim_end());
    }
    let _ = writeln!(out, "# There are {}\n\n{}", names.len(), names.join(", "));
    Ok(out)
}

/// Everything, or what has to do with `about`: a type, a component, a command or a field.
pub fn describe<G: Game>(base: &Base, about: &str) -> Result<String> {
    // Of two with the same name one is meant by its path, as the page of both writes it.
    if let Some((_, name)) = about.rsplit_once("::") {
        return crate::api::at(about).map_or_else(|| describe::<G>(base, name), |text| Ok(plain(&text)));
    }
    let types = &*base.types;
    match about {
        "scenes" => return Ok(agentengine_scene::describe(types)),
        "assets" => return Ok(crate::stock::all(&base.library)),
        "sheets" => return Ok(file::<agentengine_sprite::Sheet>(SHEETS)),
        "effects" => return Ok(file::<agentengine_particles::Effect>(EFFECTS)),
        "graphs" => return Ok(file::<agentengine_animation::Graph>(GRAPHS)),
        "music" => {
            let mut shapes = Shapes::default();
            crate::sound::Piece::describe(&mut shapes);
            crate::Music::describe(&mut shapes);
            return Ok(format!("{MUSIC}\n{}", plain(&shapes.text())));
        }
        "profile" => {
            let mut shapes = Shapes::default();
            crate::Preferences::describe(&mut shapes);
            crate::Rumble::describe(&mut shapes);
            return Ok(format!("{PROFILE}\n{}", plain(&shapes.text())));
        }
        "probes" => {
            let mut shapes = Shapes::default();
            crate::Probes::describe(&mut shapes);
            return Ok(format!("{PROBES}\n{}", plain(&shapes.text())));
        }
        "decals" => return Ok(file::<agentengine_land::Decal>(DECALS)),
        "materials" => return Ok(file::<crate::Material>(MATERIALS)),
        #[cfg(not(feature = "packaged"))]
        "lookdev" => {
            use crate::critic::lookdev::{EXAMPLE, Limits, names};
            return Ok(format!("{}\nColors: {}.\n", file::<Limits>(EXAMPLE), names()));
        }
        "land" | "landscape" => return Ok(LAND.to_owned()),
        "keys" => return Ok(crate::controls::describe()),
        "code" => return Ok(include_str!("../../../docs/Interface.md").to_owned()),
        "playtest" => return Ok(include_str!("../../../docs/Playtest.md").to_owned()),
        "dials" => return Ok(include_str!("../../../docs/Tuning.md").to_owned()),
        "surfaces" => return Ok(include_str!("../Surfaces.md").to_owned()),
        _ => {}
    }
    if types.folders().any(|folder| folder == about) {
        return own_files(base, about);
    }
    let mut shapes = Shapes::default();
    let command = G::Command::describe(&mut shapes);
    let commands = shapes.types().count();
    let state = G::describe(&mut shapes);
    let parts = types.shapes(&mut shapes);
    // What the engine brings is only named, to keep this short.
    let mut engine = Types::default();
    crate::look::types(&mut engine);
    let mut known = Shapes::default();
    let mut brought = engine.shapes(&mut known);
    brought.retain(|name, _| types.agree(&engine, name));
    let own: Vec<&Shape> =
        parts.iter().filter(|(name, _)| !brought.contains_key(*name)).map(|(_, shape)| shape).collect();
    let is_known = |shape: &TypeShape| {
        known.get(&shape.name).is_some()
            && !own.iter().any(|own| matches!(own, Shape::Named(name) if *name == shape.name))
    };
    // One block for each type, in the same order.
    let text = plain(&shapes.text());
    let blocks: Vec<(&TypeShape, &str)> = shapes.types().zip(text.trim_end().split("\n\n")).collect();
    let mut out = String::new();
    if about.is_empty() || about == "commands" {
        let _ = writeln!(out, "# {}: commands\n", G::NAME);
        let examples = examples(&command, &shapes);
        if examples.is_empty() {
            out.push_str("There are none. Press keys instead, see the verb `controls`.\n");
        } else {
            out.push_str("`send` takes one of these:\n\n");
            examples.iter().for_each(|example| {
                let _ = writeln!(out, "    {example}");
            });
        }
        blocks[..commands].iter().for_each(|(_, block)| {
            let _ = writeln!(out, "\n{block}");
        });
        if !about.is_empty() {
            return Ok(out);
        }
        let _ = writeln!(out, "\n# State, and what it is made of\n");
        out.push_str("`state` and `set` take paths into it, such as `world/player/transform/position/y`.\n");
        blocks[commands..].iter().filter(|(shape, _)| !is_known(shape)).for_each(|(_, block)| {
            let _ = writeln!(out, "\n{block}");
        });
        let names = |of_engine: bool| {
            let names: Vec<&str> = parts.keys().copied().filter(|n| brought.contains_key(n) == of_engine).collect();
            names.join(", ")
        };
        let _ = writeln!(out, "\n# Components of the entities\n");
        if !own.is_empty() {
            let _ = writeln!(out, "Of the game: {}", names(false));
        }
        let _ = writeln!(out, "Of the engine: {}", names(true));
        out.push_str("`describe material` tells of one.\n");
        let folders: Vec<_> = types.folders().map(|folder| format!("`describe {folder}`")).collect();
        if !folders.is_empty() {
            let _ = writeln!(out, "\n# Files of a kind that only this game has\n\n{}", folders.join(", "));
        }
        let tables: Vec<_> =
            Settings::of::<G>().tables.iter().map(|table| format!("`describe {}`", table.path())).collect();
        if !tables.is_empty() {
            let _ = writeln!(out, "\n# Tables with numbers and texts\n\n{}", tables.join(", "));
        }
        let scenes = base.names::<G>();
        if !scenes.is_empty() {
            let _ = writeln!(out, "\n# Scenes\n\n{}", scenes.join(", "));
        }
        out.push_str(
            "\n`describe scenes`: how scene files are written. `describe assets`: the names of sounds, effects, models,\n\
             tiles and textures. `describe sheets`: files of images with frames and tiles. `describe effects`: of particles.\n\
             `describe graphs`: when a figure plays which clip. `describe music`: of music in layers. `describe surfaces`:\n\
             skies, materials, wind and water. `describe land`: hills, forests and meadows. `describe decals`: marks on\n\
             the ground and on walls. `describe materials`: surfaces with a name. `describe keys`: the names of keys.\n\
             `describe profile`: settings and progress of the player, a page for the keys, and rumble. `describe dials`:\n\
             sliders for a person who tries out values. `describe probes`: light that goes from wall to wall.\n\
             `describe playtest`: what a game tells the bots that play it. `describe lookdev`: limits for how the\n\
             game looks.\n",
        );
        let _ = writeln!(
            out,
            "\n# What the code can call\n\n{}\n`describe Step` lists the fields and functions of one, in this case. `describe code` shows the rarer\n\
             calls too, in one program.",
            crate::api::NAMES
        );
        return Ok(out);
    }
    let same = |name: &str| name.eq_ignore_ascii_case(about) || name.replace('_', "").eq_ignore_ascii_case(about);
    let mut wanted: Vec<&str> = Vec::new();
    let named = |shape: &Shape| if let Shape::Named(name) = shape { Some(name.clone()) } else { None };
    let of_part = parts.iter().find(|(name, _)| same(name)).and_then(|(_, shape)| named(shape));
    let root = if same("state") { named(&state) } else { None };
    // `Step` is a type of the code, and `step` can be a field of something.
    let in_code = crate::api::one(about, true).is_some();
    for (shape, _) in &blocks {
        let fields: Vec<&str> = match &shape.kind {
            TypeKind::Struct { fields, .. } => fields.iter().map(|f| f.name).collect(),
            TypeKind::Enum { variants } => variants.iter().map(|v| v.name).collect(),
        };
        let own = same(&shape.name) || [&of_part, &root].into_iter().flatten().any(|name| *name == shape.name);
        if own || !in_code && fields.iter().any(|name| same(name)) {
            wanted.push(&shape.name);
        }
    }
    // `ambient2` is the component, and `Ambient2` its type.
    let of_part_code = || of_part.as_deref().and_then(|name| crate::api::one(name, false));
    let mut code = crate::api::one(about, wanted.is_empty()).or_else(of_part_code).map(|text| plain(&text));
    let called = if about.contains(char::is_uppercase) { Vec::new() } else { crate::api::called(about) };
    if called.len() > 1 {
        let _ = writeln!(out, "// In code {} are called so: {}\n", called.len(), called.join(", "));
    }
    // An effect can have the name of a command.
    let asset = crate::stock::one(&base.library, about);
    if wanted.is_empty() {
        // One that is a text or a number by itself has no block of its own.
        if let Some((name, shape)) = parts.iter().find(|(name, _)| same(name)) {
            let comment = types.about(name).lines().map(|line| format!("// {line}").trim_end().to_owned() + "\n");
            return Ok(plain(&format!("{}{name}: {}\n", comment.collect::<String>(), shape.text())));
        }
        if let Some(found) = asset.or(code.map(Ok)) {
            return found;
        }
        if let Some(found) = crate::api::member(about) {
            return Ok(plain(&found));
        }
        // What the files of a folder are made of.
        let told = |folder: &&str| {
            types.about_files(folder).is_some_and(|text| {
                text.lines().any(|line| !line.starts_with([' ', '/']) && line.split(' ').next().is_some_and(same))
            })
        };
        if let Some(folder) = types.folders().find(told) {
            return own_files(base, folder);
        }
        // The types of a table, such as `assets/cards.toml`.
        let shape =
            |table: &&'static dyn Reload| Some((table.path(), table.shape()?.downcast::<(Shape, Shapes)>().ok()?));
        let tables: Vec<_> = Settings::of::<G>().tables.iter().filter_map(shape).collect();
        let is_of = |shapes: &Shapes| shapes.types().any(|shape| same(&shape.name));
        if let Some((path, table)) = tables.iter().find(|(path, table)| *path == about || is_of(&table.1)) {
            return Ok(format!(
                "`{path}` is made of these. The running game takes a change over.\n\n{}",
                plain(&table.1.text())
            ));
        }
        let names = blocks.iter().map(|(shape, _)| shape.name.as_str()).chain(parts.keys().copied());
        let names = names.chain(crate::api::NAMES.split(", "));
        let names = names.chain(tables.iter().flat_map(|(_, table)| table.1.types().map(|shape| shape.name.as_str())));
        return Err(Fault::new(format!("there is no type, component or field `{about}`")).fix(closest(about, names)));
    }
    // The component before other types of this name.
    wanted.sort_by_key(|name| of_part.as_deref() != Some(*name));
    // And what these refer to.
    let mut next = 0;
    while let Some(name) = wanted.get(next) {
        next += 1;
        if let Some((shape, _)) = blocks.iter().find(|(shape, _)| shape.name == *name) {
            let mut more = Vec::new();
            // What is only remembered has a name, and nobody has to know what is in it.
            each_field(shape, &mut |field| {
                if !shapes.remembers(&shape.name, field.name) {
                    refers(&field.shape, &mut more);
                }
            });
            for name in more {
                if let Some((shape, _)) = blocks.iter().find(|(shape, _)| shape.name == name)
                    && !wanted.contains(&shape.name.as_str())
                {
                    wanted.push(&shape.name);
                }
            }
        }
    }
    for name in wanted {
        if let Some((_, block)) = blocks.iter().find(|(shape, _)| shape.name == name) {
            let _ = writeln!(out, "{}{block}", if out.is_empty() || out.ends_with("\n\n") { "" } else { "\n" });
        }
        // Before the types that it refers to, which can be many.
        if let Some(code) = code.take() {
            let _ = write!(out, "\n{code}");
        }
    }
    if let Some(Ok(asset)) = asset {
        let _ = write!(out, "\n{asset}");
    }
    Ok(out)
}

/// Without the links of the documentation, "see [`Sky`](crate::Sky)" becomes "see `Sky`", and without the lines of its
/// examples that only the compiler needs.
pub fn plain(text: &str) -> String {
    let mut example = false;
    let shown = |line: &&str| {
        let comment = line.trim_start().strip_prefix("//").unwrap_or_default();
        let comment = comment.strip_prefix('/').unwrap_or(comment).trim_start();
        example ^= comment.starts_with("```");
        !(example && comment.starts_with("# "))
    };
    let text = text.split_inclusive('\n').filter(shown).collect::<String>().replace("[`crate::", "[`");
    let mut out = String::with_capacity(text.len());
    let mut rest = &*text;
    while let Some(start) = rest.find("[`") {
        // `[` alone is no link.
        if rest[..start].ends_with('`') {
            out.push_str(&rest[..start + 2]);
            rest = &rest[start + 2..];
            continue;
        }
        out.push_str(&rest[..start]);
        let link = &rest[start + 1..];
        let Some(end) = link.find("`]") else {
            out.push_str(&rest[start..]);
            return out;
        };
        out.push_str(&link[..=end]);
        rest = &link[end + 2..];
        // The address of a function has parentheses itself.
        let mut open = 0_usize;
        let end = rest.starts_with('(').then(|| {
            rest.find(|c| {
                open = (open + usize::from(c == '(')).saturating_sub(usize::from(c == ')'));
                open == 0
            })
        });
        if let Some(end) = end.flatten() {
            rest = &rest[end + 1..];
        }
    }
    out + rest
}

fn each_field(shape: &TypeShape, visit: &mut dyn FnMut(&FieldShape)) {
    match &shape.kind {
        TypeKind::Struct { fields, .. } => fields.iter().for_each(visit),
        TypeKind::Enum { variants } => variants.iter().flat_map(|v| &v.fields).for_each(visit),
    }
}

fn refers(shape: &Shape, names: &mut Vec<String>) {
    match shape {
        Shape::Named(name) => names.push(name.clone()),
        Shape::List(item) | Shape::Array(item, _) | Shape::Map(item) | Shape::Optional(item) => refers(item, names),
        Shape::Tuple(items) | Shape::Either(items) => items.iter().for_each(|item| refers(item, names)),
        Shape::Record(_, fields) => fields.iter().for_each(|(_, item)| refers(item, names)),
        _ => {}
    }
}

/// One of every kind of command, as JSON.
pub fn examples(command: &Shape, shapes: &Shapes) -> Vec<Value> {
    let named = if let Shape::Named(name) = command { shapes.get(name) } else { None };
    match named.map(|shape| &shape.kind) {
        Some(TypeKind::Enum { variants }) => variants
            .iter()
            .map(|v| {
                let field = |f: &agentengine_reflect::FieldShape| {
                    f.default.clone().filter(|v| !v.is_null()).unwrap_or_else(|| example(&f.shape, shapes, 0))
                };
                let inner = match (&v.fields[..], v.bare, v.list) {
                    ([], ..) => return v.name.into(),
                    ([only], true, _) => field(only),
                    (fields, _, true) => fields.iter().map(field).collect(),
                    (fields, ..) => fields.iter().map(|f| (f.name.to_owned(), field(f))).collect(),
                };
                json!({v.name: inner})
            })
            .collect(),
        Some(TypeKind::Struct { .. }) => vec![example(command, shapes, 0)],
        // `()`
        None if matches!(command, Shape::Any) => Vec::new(),
        None => vec![example(command, shapes, 0)],
    }
}

fn example(shape: &Shape, shapes: &Shapes, depth: usize) -> Value {
    match shape {
        Shape::Any | Shape::Optional(_) => Value::Null,
        Shape::Bool => true.into(),
        Shape::Whole(_) => 1.into(),
        Shape::Number => 1.0.into(),
        Shape::Text => "text".into(),
        // An entity by its name, or a file.
        Shape::Handle(what) => (*what).into(),
        Shape::Vector("Color", _) => "#ff8800".into(),
        Shape::Vector("Quat", _) => json!([0, 90, 0]),
        Shape::Vector(_, n) => (0..*n).map(|i| Value::from(u32::from(i == 0))).collect(),
        Shape::Record(_, fields) => {
            fields.iter().map(|(name, item)| ((*name).to_owned(), example(item, shapes, depth + 1))).collect()
        }
        Shape::List(item) => json!([example(item, shapes, depth + 1)]),
        Shape::Array(item, n) => (0..*n).map(|_| example(item, shapes, depth + 1)).collect(),
        Shape::Map(item) => json!({"name": example(item, shapes, depth + 1)}),
        Shape::Tuple(items) => items.iter().map(|item| example(item, shapes, depth + 1)).collect(),
        Shape::Either(items) => items.first().map_or(Value::Null, |item| example(item, shapes, depth + 1)),
        Shape::Named(_) if depth > 4 => "...".into(),
        Shape::Named(name) => match shapes.get(name).map(|shape| &shape.kind) {
            Some(TypeKind::Struct { list, fields }) => {
                let field = |f: &agentengine_reflect::FieldShape| {
                    f.default.clone().unwrap_or_else(|| example(&f.shape, shapes, depth + 1))
                };
                if *list {
                    fields.iter().map(field).collect()
                } else {
                    fields.iter().map(|f| (f.name.to_owned(), field(f))).collect()
                }
            }
            Some(TypeKind::Enum { .. }) => {
                examples(&Shape::Named(name.clone()), shapes).into_iter().next().unwrap_or_default()
            }
            None => Value::Null,
        },
    }
}

#[test]
fn text_has_no_links() {
    assert_eq!(plain("see [`Sky`](crate::Sky) and [`Light`], [1, 2]"), "see `Sky` and `Light`, [1, 2]");
    assert_eq!(plain("open [`Sky"), "open [`Sky");
    assert_eq!(plain("`[` is a lift to `]`, see [`Sky`]"), "`[` is a lift to `]`, see `Sky`");
}
