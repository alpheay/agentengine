//! Tests of everything that a game gets from the other crates by a line in a scene file.
use crate::host::Host;
use crate::picture::{Pixels, Shot};
use crate::prelude::*;
use crate::session::{Session, State};
use crate::view::Sight;
use std::path::Path;

mod fight;
mod land;
mod layers;
mod leaves;
mod materials;
mod models;
mod player;
mod sounds;
mod ways;

/// What a template does: a world, both physics, both grounds, and nothing of its own.
#[derive(Clone, Reflect)]
struct Parts {
    world: World,
    physics: Physics,
    physics2: Physics2,
    navigation: Navigation,
    navigation2: Navigation2,
}
impl Game for Parts {
    const NAME: &str = "parts";
    type Command = ();
    fn types(types: &mut Types) {
        types.files::<Cake>("cakes").scenes_in("cakes");
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self {
            world: start.load("main")?,
            physics: Physics::new(),
            physics2: Physics2::new(),
            navigation: Navigation::default(),
            navigation2: Navigation2::default(),
        })
    }
    fn step(&mut self, step: &mut Step<()>) {
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.navigate2(&mut self.world, &mut self.navigation2);
        step.physics(&mut self.world, &mut self.physics);
        step.physics2(&mut self.world, &mut self.physics2);
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

/// A kind of files that only this game has.
#[derive(Clone, Default, Reflect)]
#[reflect(default)]
struct Cake {
    /// How many can eat of it.
    slices: u32,
}

fn write(root: &Path, file: &str, text: impl AsRef<[u8]>) {
    let path = root.join("assets").join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}
fn host(root: &Path) -> Host<Parts> {
    let mut session = Session::new(1, None, root.into()).unwrap();
    session.loud = true;
    Host::new(session)
}
fn game(scene: &str) -> (tempfile::TempDir, Host<Parts>) {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "scenes/main.toml", scene);
    let host = host(folder.path());
    (folder, host)
}
fn step(host: &mut Host<Parts>, ticks: u32) {
    (0..ticks).for_each(|_| host.session.step());
}
fn faults(host: &Host<Parts>) -> Vec<String> {
    let log = host.session.log(Tick(0)).into_iter();
    log.filter(|(_, event)| event["level"] != "info").map(|(_, event)| event["text"].to_string()).collect()
}
fn differ(a: &Pixels, b: &Pixels) -> usize {
    a.mismatches(b).unwrap()
}
/// To look at them: `LOOK=<folder>`.
fn keep(picture: &Pixels, name: &str) {
    if let Ok(folder) = std::env::var("LOOK") {
        picture.write_png(Path::new(&folder).join(format!("{name}.png"))).unwrap();
    }
}
const SMALL: [u32; 2] = [480, 270];
fn with(overlays: &[&str]) -> Shot {
    Shot { overlays: overlays.iter().map(|name| name.to_string()).collect(), ..Shot::new(SMALL) }
}

const SPACE: &str = r#"
[entities.sky]
sky = { mood = "day" }
[entities.eye]
at = [0, 2.2, 7]
camera = {}
[entities.ground]
at = [0, -0.1, 0]
mesh.box = { size = [20, 0.2, 20] }
collider.shape.box = { size = [20, 0.2, 20] }
[entities.crate]
at = [1.5, 3, 0]
mesh.box = { size = [1, 1, 1] }
collider.shape.box = { size = [1, 1, 1] }
body = {}
[entities.walker]
at = [-1.5, 0, 0]
animator = { model = "mannequin", graph = "person", parameters = { speed = 1.5, grounded = true } }
[entities.torch]
at = [3, 1, 0]
emitter.effect = "fire"
"#;

#[test]
fn a_scene_file_alone_brings_bodies_figures_and_effects_to_life() {
    let (_folder, mut host) = game(SPACE);
    step(&mut host, 1);
    let early = host.take(&with(&[])).unwrap();
    step(&mut host, 80);
    assert_eq!(faults(&host), Vec::<String>::new());
    let late = host.take(&with(&[])).unwrap();
    keep(&late, "space");
    let world = &host.session.state.game.world;
    let y = |name: &str| world.get::<Transform>(world.find(name).unwrap()).unwrap().position.y;
    assert!((y("crate") - 0.5).abs() < 0.02, "it lies at {}", y("crate"));
    assert!(differ(&early, &late) > 2000);

    // The figure is where it is drawn, and as tall as a person.
    let seen = host.inspect(&Shot::new([1280, 720]), 40).unwrap();
    let walker = seen["entities"].as_array().unwrap().iter().find(|one| one["entity"] == "walker").unwrap().clone();
    let size = |i: usize| walker["rect"][i].as_f64().unwrap();
    assert!(size(3) > 150. && size(2) < size(3), "{walker}");
    let at = json!([size(0) + size(2) * 0.5, size(1) + size(3) * 0.35]);
    let picked = host.other("inspect", &json!({ "at": at })).unwrap().unwrap();
    assert_eq!(picked[0]["entity"], "walker", "{picked}");

    // Every overlay shows something, and a wrong name is told.
    for name in ["physics", "bones", "names", "bounds", "axes", "grid"] {
        let picture = host.take(&with(&[name])).unwrap();
        keep(&picture, &format!("space-{name}"));
        assert!(differ(&picture, &late) > 50, "{name}");
    }
    assert!(host.take(&with(&["bonse"])).unwrap_err().fix.contains("`bones`"));

    let particles = host.other("particles", &json!({})).unwrap().unwrap();
    assert!(particles[0]["entity"] == "torch" && particles[0]["alive"].as_u64().unwrap() > 5, "{particles}");
}

#[test]
fn particles_do_not_depend_on_the_pictures_that_were_taken() {
    let scene = r#"
        [entities.eye]
        at = [0, 0, 9]
        camera = {}
        [entities.box]
        at = [0, 2, 0]
        body = {}
        collider.shape.box = { size = [0.5, 0.5, 0.5] }
        emitter = { effect = "smoke", speed = 2 }
    "#;
    let (_a, mut often) = game(scene);
    let (_b, mut once) = game(scene);
    for _ in 0..6 {
        step(&mut often, 10);
        often.take(&with(&[])).unwrap();
    }
    step(&mut once, 60);
    let picture = once.take(&with(&[])).unwrap();
    keep(&picture, "smoke");
    assert_eq!(differ(&often.take(&with(&[])).unwrap(), &picture), 0);
    // A look ahead does not disturb it.
    often.sheet(&["game".into(), "game+20".into()]).unwrap();
    assert_eq!(differ(&often.take(&with(&[])).unwrap(), &picture), 0);
    let (_c, mut none) = game(&scene.replace("emitter = {", "emitter = { on = false,"));
    step(&mut none, 60);
    let empty = none.take(&with(&[])).unwrap();
    assert!(differ(&empty, &picture) > 200);
}

const FLAT: &str = r##"
[entities.camera]
at = [0, 2]
camera2 = { height = 10, background = "#203040" }
[entities.ground]
at = [0, -0.5]
shape2 = { form.rect = { size = [20, 1] }, fill = "#3b5d38" }
collider2.shape.box = { size = [20, 1] }
[entities.ball]
at = [2, 6]
shape2 = { form.circle = { radius = 0.5 }, fill = "#ff8844", layer = 1 }
collider2.shape.ball = { radius = 0.5 }
body2 = {}
[entities.sign]
at = [-3, 4]
text2 = { text = "HELLO", size = 1 }
[entities.fire]
at = [-6, 0]
emitter.effect = "fire"
[entities.behind]
at = [0, -0.5]
shape2 = { form.rect = { size = [1, 0.5] }, layer = -1 }
[entities.far]
at = [50, 0]
shape2 = { form.rect = { size = [1, 1] } }
"##;

#[test]
fn a_flat_scene_answers_in_the_same_words() {
    let (_folder, mut host) = game(FLAT);
    step(&mut host, 120);
    assert_eq!(faults(&host), Vec::<String>::new());
    let picture = host.take(&with(&[])).unwrap();
    keep(&picture, "flat");
    let seen = host.inspect(&Shot::new([1280, 720]), 40).unwrap();
    let find = |list: &str, name: &str| {
        seen[list].as_array().unwrap().iter().find(|one| one["entity"] == name).unwrap_or_else(|| panic!("{seen}"))
    };
    assert_eq!(find("hidden", "behind")["hidden_by"], "ground");
    assert_eq!(find("outside", "far")["where"], "right");
    // It fell on the ground: 72 pixels for each unit with a soft edge, and the middle of the picture is at 2.
    assert_eq!(find("entities", "ball")["rect"], json!([747, 431, 74, 74]));
    let picked = host.other("inspect", &json!({"at": [784, 468]})).unwrap().unwrap();
    assert_eq!(picked[0]["entity"], "ball", "{picked}");
    assert_eq!(host.other("point", &json!({"entity": "ball"})).unwrap().unwrap(), json!([784, 468]));
    assert!((host.session.controls.pointer2() - Vec2::new(2., 0.5)).length() < 1e-3);

    for name in ["physics", "names", "bounds", "axes", "grid"] {
        let other = host.take(&with(&[name])).unwrap();
        keep(&other, &format!("flat-{name}"));
        assert!(differ(&other, &picture) > 50, "{name}");
    }
    let world = host.session.world();
    let views = [json!("all"), json!("ball"), json!({"center": [50, 0], "height": 4})];
    let sights = views.map(|view| Sight::parse(&view, world).unwrap());
    for (sight, name) in sights.into_iter().zip(["far", "ball", "far"]) {
        let seen = host.inspect(&Shot { sight, ..Shot::new(SMALL) }, 40).unwrap();
        assert!(seen["entities"].as_array().unwrap().iter().any(|one| one["entity"] == name), "{seen}");
    }
    // The fire is there, and does not depend on earlier pictures.
    let (_other, mut fresh) = game(FLAT);
    step(&mut fresh, 120);
    assert_eq!(differ(&fresh.take(&with(&[])).unwrap(), &picture), 0);
    let particles = host.other("particles", &json!({})).unwrap().unwrap();
    assert!(particles[0]["in_picture"].as_u64().unwrap() > 5, "{particles}");
}

/// A sheet of two frames, one red and one green.
fn sheet() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 32, 16);
    encoder.set_color(png::ColorType::Rgba);
    let pixel = |i: usize| if i % 32 < 16 { [255, 0, 0, 255] } else { [0, 255, 0, 255] };
    encoder.write_header().unwrap().write_image_data(&(0..512).flat_map(pixel).collect::<Vec<u8>>()).unwrap();
    bytes
}

#[test]
fn files_of_sprites_effects_and_graphs_are_found_and_read_again() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    write(root, "hero.png", sheet());
    write(root, "hero.toml", "grid = { size = [16, 16] }\nclips.blink = { frames = \"0-1\", fps = 6 }");
    write(root, "effects/mist.toml", "[emitters.a]\nrate = 60\nlifetime = 1\nsize = 0.5");
    write(root, "animations/slow.toml", "[parameters]\n[states.stand]\nclip = \"idle\"\n");
    write(
        root,
        "scenes/main.toml",
        "[entities.hero]\nat = [0, 0]\nsprite.image = \"hero.png\"\nsprite_animation.clip = \"blink\"\n\
        [entities.mist]\nat = [2, 0]\nemitter.effect = \"mist\"\n\
        [entities.wrong]\nat = [4, 0]\nemitter.effect = \"mits\"\nsprite.image = \"hreo.png\"\n\
        [entities.figure]\nat = [0, 0, 0]\nanimator = { model = \"mannequin\", graph = \"slow\" }",
    );
    let mut host = host(root);
    step(&mut host, 3);
    let told = faults(&host).join("\n");
    assert!(told.contains("`mist`") && told.contains("hreo.png"), "{told}");
    let color = |host: &mut Host<Parts>| {
        let sight = Sight::parse(&json!({"center": [0, 0], "height": 2}), host.session.world()).unwrap();
        host.take(&Shot { sight, ..Shot::new([64, 64]) }).unwrap().rgba[4 * (32 * 64 + 32)..][..3].to_vec()
    };
    assert_eq!(color(&mut host), [255, 0, 0]);
    step(&mut host, 10);
    assert_eq!(color(&mut host), [0, 255, 0]);

    // Another sheet, while the game runs. The clip stands still in it.
    write(root, "hero.toml", "grid = { size = [16, 16] }\nclips.blink = { frames = \"0\", fps = 6 }");
    write(root, "effects/mits.toml", "[emitters.a]\nrate = 60");
    let began = std::time::Instant::now();
    while color(&mut host) != [255, 0, 0] {
        assert!(began.elapsed().as_secs() < 5, "the sheet was not read again");
        std::thread::sleep(std::time::Duration::from_millis(20));
        step(&mut host, 1);
    }
    assert!(!host.reload().iter().any(|fault| fault.cause.contains("mits")));
    // A mistake in a file that nothing shows yet is told too.
    write(root, "effects/later.toml", "[emitters.a]\nrate = 60\nlifetime = 1\nsize = 0.5\ncolr = \"red\"");
    let told = host.reload();
    let wrong: Vec<_> = told.iter().filter(|fault| fault.file == "assets/effects/later.toml").collect();
    assert!(wrong.len() == 1 && wrong[0].line == 5 && wrong[0].fix.contains("color"), "{told:?}");
}

/// After a saved game is loaded the model is known, so a game that asks in the tick of the spawn must hear the same.
#[test]
fn what_somebody_can_do_is_known_in_the_tick_in_which_they_come() {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "scenes/main.toml", "[entities.table]\nat = [0, 0, 0]");
    let host = host(folder.path());
    let base = host.session.base();
    let mut world = World::new();
    let who = world.spawn("somebody");
    world.insert(who, Animator { model: "mannequin".into(), graph: "person".into(), ..Animator::default() });
    let can =
        |library: &agentengine_animation::Library| library.movement(world.get(who)?, "jump").is_some().then_some(());
    assert_eq!(can(&base.library.figures()), None);
    assert_eq!(can(&base.library.figures_of(&world)), Some(()));
}

#[test]
fn a_game_has_kinds_of_files_of_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    write(root, "scenes/main.toml", "[entities.table]\nat = [0, 0, 0]");
    write(root, "cakes/lemon.toml", "slices = 8");
    write(root, "cakes/small/plum.toml", "slice = 6");
    let mut host = host(root);
    let slices =
        |host: &Host<Parts>| host.session.world().unwrap().files::<Cake>().get("lemon").map(|cake| cake.slices);
    assert_eq!(slices(&host), Some(8));
    let told = faults(&host).join("\n");
    assert!(told.contains("assets/cakes/small/plum.toml:1") && told.contains("`slices`"), "{told}");
    let text = crate::describe::describe::<Parts>(host.session.base(), "cakes").unwrap();
    assert!(text.contains("How many can eat") && text.contains("lemon, small/plum"), "{text}");

    // Each of them is something to begin with, as `start.scene`.
    assert_eq!(host.session.base().names::<Parts>(), ["lemon", "small/plum", "main"]);
    assert!(crate::session::first::<Parts>(1, Some("lemon"), host.session.base(), &Default::default()).is_ok());

    // A change counts in the running game, also with `reload`, and a mistake keeps the last good one.
    write(root, "cakes/lemon.toml", "slices = 12");
    let began = std::time::Instant::now();
    while slices(&host) != Some(12) {
        assert!(began.elapsed().as_secs() < 5, "the file was not read again");
        std::thread::sleep(std::time::Duration::from_millis(20));
        step(&mut host, 1);
    }
    write(root, "cakes/lemon.toml", "slices = -1");
    assert!(host.reload().iter().any(|fault| fault.file == "assets/cakes/lemon.toml"));
    assert_eq!(slices(&host), Some(12));
}

#[test]
fn figures_play_the_clips_of_a_file_that_their_graph_names() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    // The mannequin as a file, under another name: a body, and a library of clips.
    write(root, "hero.glb", agentengine_animation::MANNEQUIN);
    write(root, "animations/person.glb", agentengine_animation::MANNEQUIN);
    let graph = |file: &str| format!("clips_from = [\"mannequin\", \"{file}\"]\n[states.go]\nclip = \"walk\"\n");
    write(root, "animations/shared.toml", graph("animations/preson.glb"));
    write(
        root,
        "scenes/main.toml",
        "[entities.hero]\nat = [0, 0, 0]\nanimator = { model = \"hero.glb\", graph = \"shared\" }",
    );
    let mut host = host(root);
    step(&mut host, 1);
    host.take(&with(&[])).unwrap();
    let told = faults(&host).join("\n");
    assert!(told.contains("shared.toml:1") && told.contains("person.glb"), "{told}");

    // The file is read once it is named right, while the game runs.
    write(root, "animations/shared.toml", graph("animations/person.glb"));
    assert_eq!(host.reload(), []);
    step(&mut host, 2);
    let library = &host.session.state.base.library;
    assert!(library.figures().has_clips("animations/person.glb"));
}

#[test]
fn describe_tells_how_files_are_written_and_the_component_first() {
    let (_folder, host) = game(&FLAT.replace("[entities.ground]", "[entities.ground2]"));
    let about = |about: &str| crate::describe::describe::<Parts>(&host.session.state.base, about).unwrap();
    // The lines of the examples, which have to be right.
    let example = |text: &str| -> String {
        text.lines()
            .filter_map(|line| line.strip_prefix("    "))
            .filter(|line| line.contains(" = ") || line.starts_with('['))
            .take_while(|line| !line.starts_with("//"))
            .map(|line| format!("{line}\n"))
            .collect()
    };
    // One that is only a text, and a field of the code.
    assert!(
        about("surface").starts_with("// What something is made of") && about("surface").ends_with("\nsurface: text\n")
    );
    assert!(about("quick_effects").contains("of `Settings`"));
    let (sheets, effects) = (about("sheets"), about("effects"));
    let sheet = &sheets[..sheets.find("Sheet {").unwrap()];
    let value: Value = agentengine_core::table::parse("hero.toml", &example(sheet)).unwrap();
    let mut reader = agentengine_reflect::Reader::strict();
    let read = agentengine_sprite::Sheet::from_value(&value, &mut reader).unwrap();
    assert!(read.clips.contains_key("run") && reader.take_problems().is_empty(), "{sheets}");
    let effect = &effects[..effects.find("Effect {").unwrap()];
    agentengine_particles::read("effects/dust.toml", &example(effect)).unwrap();
    assert!(effects.contains("lifetime"), "{effects}");
    let graphs = about("graphs");
    let mut library = agentengine_animation::Library::new();
    let graph = &graphs[..graphs.find("\nWhat the step tells").unwrap()];
    library.add_graph("fighter", "fighter.toml", &example(graph)).unwrap();
    assert!(crate::figures::TOLD.iter().all(|name| graphs.contains(name)), "{graphs}");
    // Both the physics and the pictures have a `Shape2`. Who asks for a component wants that one first.
    let shape = about("shape2");
    assert!(shape.find("by_y").unwrap() < shape.find("hull").unwrap(), "{shape}");
    // What a rig remembers for itself is a line, and not three types.
    let rig = about("rig");
    assert!(rig.contains("RigKind = one of") && !rig.contains("glide") && !rig.contains("Blend {"), "{rig}");
    assert!(about("Motion").contains("glide"));
}

#[test]
fn a_part_that_glows_leaves_a_flat_game_flat() {
    let (_folder, mut host) = game(
        r#"
        [entities.camera]
        at = [0, 0]
        camera2 = { height = 4, background = "blue" }
        [entities.hero]
        at = [0, 0]
        shape2 = { form.rect.size = [2, 2], fill = "red" }
        parts.trail.emitter.effect = "dust"
        "#,
    );
    step(&mut host, 2);
    let sight = Sight::parse(&"all".into(), host.session.world()).unwrap();
    let picture = host.take(&Shot { sight, ..Shot::new([64, 64]) }).unwrap();
    let red = picture.rgba.chunks(4).filter(|pixel| pixel[0] > 200 && pixel[2] < 100).count();
    assert!(red > 200, "{red} pixels of the hero");
}

#[test]
fn a_recording_with_every_part_gives_the_same_again() {
    let (_folder, mut host) = game(&format!("{SPACE}{}", FLAT.replace("[entities.ground]", "[entities.ground2]")));
    step(&mut host, 90);
    let replay = host.session.recorded().unwrap();
    let check = agentengine_sim::check::<State<Parts>>(&replay).unwrap();
    assert!(check.difference.is_none(), "{:?}", check.difference);
    // And from a saved state in the middle.
    let saved = host.session.save();
    step(&mut host, 60);
    let hash = host.session.hash();
    host.session.load(&saved).unwrap();
    step(&mut host, 60);
    assert_eq!(host.session.hash(), hash);
}

#[test]
fn what_the_physics_refuses_is_told_once() {
    let (_folder, mut host) = game("[entities.odd]\nat = [0, 0, 0]\n");
    let world = &mut host.session.state.game.world;
    let odd = world.find("odd").unwrap();
    world.with(odd, Character::default()).with(odd, Body::dynamic()).with(odd, Collider::ball(1.));
    step(&mut host, 200);
    let told = faults(&host);
    assert!(told.len() == 1 && told[0].contains("`odd`"), "{told:?}");
}

/// A guard behind a wall who wants to get to somebody, on ground that nobody has described but by colliders.
const HUNT: &str = r##"
[entities.sky]
sky = { mood = "day" }
[entities.eye]
at = [0, 7, 9]
transform.rotation = [-38, 0, 0]
camera = {}
[entities.ground]
at = [0, -0.5, 0]
mesh.box.size = [16, 1, 16]
solid = {}
[entities.wall]
at = [0, 1, 0]
mesh.box.size = [8, 2, 0.5]
material = { color = "#c98a5a" }
solid = {}
[entities.prey]
at = [0, 0, 4]
character = {}
animator = { model = "mannequin", graph = "person" }
[entities.guard]
at = [1, 0, -4]
character = {}
walker = { goal.entity = "prey", speed = 3 }
turns = {}
animator = { model = "mannequin", graph = "person" }
"##;

#[test]
fn a_walker_finds_its_way_around_the_scenery_by_itself() {
    let (_folder, mut host) = game(HUNT);
    step(&mut host, 100);
    let place = |host: &Host<Parts>, name: &str| {
        let world = &host.session.state.game.world;
        *world.get::<Transform>(world.find(name).unwrap()).unwrap()
    };
    let guard = place(&host, "guard");
    assert!(guard.position.y.abs() < 0.05, "the feet are on the ground: {guard:?}");
    assert!(guard.position.x > 3., "it goes around the wall: {guard:?}");
    let world = &host.session.state.game.world;
    let animator = world.get::<Animator>(world.find("guard").unwrap()).unwrap();
    assert!((animator.parameters["speed"].number() - 3.).abs() < 0.1 && animator.parameters["grounded"].is_on());
    // It looks where it goes: along the way and not where it was put.
    let heading = guard.rotation * Vec3::FORWARD;
    assert!(heading.x > 0.5, "{heading:?}");
    let plain = host.take(&with(&[])).unwrap();
    let ways = host.take(&with(&["nav"])).unwrap();
    keep(&ways, "nav");
    assert!(differ(&plain, &ways) > 200);

    step(&mut host, 300);
    let (guard, prey) = (place(&host, "guard").position, place(&host, "prey").position);
    assert!((guard - prey).length() < 1.2, "{guard:?} {prey:?}");
    assert_eq!(faults(&host), Vec::<String>::new());

    let replay = host.session.recorded().unwrap();
    let check = agentengine_sim::check::<State<Parts>>(&replay).unwrap();
    assert!(check.difference.is_none(), "{:?}", check.difference);

    // Another wall while it stands there: nobody has to say so.
    let version = host.session.state.game.navigation.mesh.version();
    let world = &mut host.session.state.game.world;
    let wall = world.find("wall").unwrap();
    world.get_mut::<Transform>(wall).unwrap().position.x = 3.;
    step(&mut host, 30);
    assert!(host.session.state.game.navigation.mesh.version() > version);
}

/// A level at the origin holds its floor, its walker and its goal. The door shuts nobody out: it is told to be no ground.
const HALL: &str = r##"
[entities.camera]
at = [0, 6, 6]
camera = {}
[entities.level]
transform = {}
[entities.level.parts.floor]
at = [0, -0.1, 0]
collider = { shape.box.size = [12, 0.2, 6] }
[entities.level.parts.left]
at = [0, 1, -2]
collider = { shape.box.size = [0.3, 2, 2] }
[entities.level.parts.right]
at = [0, 1, 2]
collider = { shape.box.size = [0.3, 2, 2] }
[entities.level.parts.door]
at = [0, 1, 0]
body.kind = "kinematic"
collider = { shape.box.size = [0.3, 2, 2] }
obstacle = { radius = 0, height = 0 }
[entities.level.parts.guard]
at = [-3, 0.9, 0]
character = {}
walker = { goal.point = [3, 0, 0], speed = 3 }
"##;

#[cfg(feature = "physics")]
#[test]
fn a_walker_that_is_part_of_a_level_walks_and_plans_through_a_door() {
    let (_folder, mut host) = game(HALL);
    step(&mut host, 60);
    let world = &host.session.state.game.world;
    let guard = world.find("level.guard").unwrap();
    let walker = world.get::<Walker>(guard).unwrap();
    let x = world.global(guard).origin.x;
    assert!((-0.8..-0.3).contains(&x), "it stands at the door: {x}");
    assert!(walker.path().last().unwrap().x > 2.9, "and knows a way through it");
    // Its own body is not in its way.
    let door = world.find("level.door").unwrap();
    host.session.state.game.world.despawn(door);
    step(&mut host, 120);
    assert!(host.session.state.game.world.global(guard).origin.x > 2.5);
    assert_eq!(faults(&host), Vec::<String>::new());
}

const MAZE: &str = r##"
[entities.camera]
at = [6, 4]
camera2 = { height = 9 }
[entities.level]
at = [0, 0]
solid = {}
[entities.level.tilemap]
sets = ["blocks"]
[[entities.level.tilemap.layers]]
cells.legend = { X = "stone", "~" = "water", "g" = "grass" }
cells.rows = [
    "XXXXXXXXXXXX",
    "X....X.....X",
    "X....X.....X",
    "X.gg.X.~~..X",
    "X.gg....~..X",
    "X....X.....X",
    "XXXXXXXXXXXX",
]
[entities.rat]
at = [1.5, 5.5]
shape2 = { form.circle = { radius = 0.3 }, fill = "#ffcc44", layer = 1 }
solid = {}
character2 = { gravity_scale = 0 }
walker = { goal.point = [10.5, 5.5, 0], speed = 3, radius = 0.3 }
[entities.ball]
at = [8.5, 5]
shape2 = { form.circle = { radius = 0.3 }, fill = "#ff8844", layer = 1 }
solid = {}
body2 = {}
"##;

#[test]
fn a_tile_map_is_ground_and_wall_without_code() {
    let (_folder, mut host) = game(MAZE);
    step(&mut host, 60);
    let picture = host.take(&with(&[])).unwrap();
    keep(&picture, "maze");
    let ways = host.take(&with(&["nav"])).unwrap();
    keep(&ways, "maze-nav");
    assert!(differ(&picture, &ways) > 100);
    step(&mut host, 300);
    assert_eq!(faults(&host), Vec::<String>::new());
    let place = |name: &str| {
        let world = &host.session.state.game.world;
        world.get::<Transform2>(world.find(name).unwrap()).unwrap().position
    };
    assert!((place("rat") - Vec2::new(10.5, 5.5)).length() < 0.3, "{:?}", place("rat"));
    // The ball fell onto the lowest row.
    assert!((place("ball").y - 1.3).abs() < 0.05, "{:?}", place("ball"));
}

const HILL: &str = r##"
[entities.camera]
at = [4, 2]
camera2 = { height = 5 }
[entities.level]
at = [0, 0]
solid = {}
[entities.level.tilemap]
sets = ["hill.png"]
[[entities.level.tilemap.layers]]
cells.legend = { X = "0", S = "1" }
cells.rows = [
    "XS......",
    "XXS....X",
    "XXXXXXXX",
]
[entities.ball]
at = [1.2, 3.3]
body2 = {}
collider2 = { shape.ball.radius = 0.3, friction = 1 }
"##;

#[test]
fn a_ball_rolls_down_the_slopes_of_a_map() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    write(root, "scenes/main.toml", HILL);
    write(root, "hill.png", sheet());
    write(root, "hill.toml", "grid = { size = [16, 16] }\ntags.solid = [0]\nslopes = { 1 = [1, 0] }");
    let mut host = host(root);
    step(&mut host, 240);
    assert_eq!(faults(&host), Vec::<String>::new());
    let world = &host.session.state.game.world;
    let ball = world.get::<Transform2>(world.find("ball").unwrap()).unwrap().position;
    assert!(ball.x > 3.5 && (ball.y - 1.3).abs() < 0.05, "{ball:?}");
}

#[test]
fn a_collider_takes_the_triangles_of_a_model_file() {
    let folder = tempfile::tempdir().unwrap();
    // A ramp of two triangles and nothing else, as an OBJ would have it.
    write(folder.path(), "ramp.glb", ramp());
    write(
        folder.path(),
        "scenes/main.toml",
        "[entities.ramp]\nat = [0, 0, 0]\nmesh.model.file = \"ramp.glb\"\nsolid = {}\n\
        [entities.ball]\nat = [0, 3, 0]\nbody = {}\ncollider.shape.ball.radius = 0.2\n\
        [entities.walker]\nat = [0, 0, 0]\nwalker = {}",
    );
    let mut host = host(folder.path());
    step(&mut host, 45);
    assert_eq!(faults(&host), Vec::<String>::new());
    let world = &host.session.state.game.world;
    let ball = world.get::<Transform>(world.find("ball").unwrap()).unwrap().position;
    assert!(ball.y > 0. && ball.x.abs() < 1.9 && ball.z > 0.05, "it rolls down the ramp: {ball:?}");
    assert!(host.session.state.game.navigation.mesh.polygon_count() > 0, "one can walk on it");
}

/// 4 x 4 metres that rise by 1 metre towards -Z.
fn ramp() -> Vec<u8> {
    glb(&[[-2., 0., 2.], [2., 0., 2.], [2., 1., -2.], [-2., 1., -2.]], &[], &[0, 1, 2, 0, 2, 3])
}

/// A `.glb` file with one mesh.
fn glb(points: &[[f32; 3]], normals: &[[f32; 3]], corners: &[u32]) -> Vec<u8> {
    let floats = |list: &[[f32; 3]]| list.iter().flatten().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
    let lists = [
        (floats(points), json!({"componentType": 5126, "count": points.len(), "type": "VEC3"})),
        (
            corners.iter().flat_map(|corner| corner.to_le_bytes()).collect(),
            json!({"componentType": 5125, "count": corners.len(), "type": "SCALAR"}),
        ),
        (floats(normals), json!({"componentType": 5126, "count": normals.len(), "type": "VEC3"})),
    ];
    let mut attributes = json!({"POSITION": 0});
    if !normals.is_empty() {
        attributes["NORMAL"] = 2.into();
    }
    let (mut data, mut views, mut accessors) = (Vec::new(), Vec::new(), Vec::new());
    for (bytes, mut accessor) in lists.into_iter().filter(|(bytes, _)| !bytes.is_empty()) {
        accessor["bufferView"] = views.len().into();
        accessors.push(accessor);
        views.push(json!({"buffer": 0, "byteOffset": data.len(), "byteLength": bytes.len()}));
        data.extend(bytes);
    }
    let text = json!({
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"name": "thing", "mesh": 0}],
        "meshes": [{"primitives": [{"attributes": attributes, "indices": 1}]}],
        "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": data.len()}],
    });
    container(&text, &data)
}

/// A `.glb` file from its two parts.
fn container(text: &serde_json::Value, data: &[u8]) -> Vec<u8> {
    let mut text = text.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut file = b"glTF".to_vec();
    let mut word = |number: usize| file.extend((number as u32).to_le_bytes());
    word(2);
    word(12 + 8 + text.len() + 8 + data.len());
    word(text.len());
    file.extend(b"JSON");
    file.extend(&text);
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(b"BIN\0");
    file.extend(data);
    file
}

/// Loads a scene and forgets the lines that make it live.
#[derive(Clone, Reflect)]
struct Forgetful<const SHOWS: bool> {
    world: World,
}
impl<const SHOWS: bool> Game for Forgetful<SHOWS> {
    const NAME: &str = "forgetful";
    type Command = ();
    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.world();
        let hero = world.spawn("hero");
        world.insert(hero, Transform::default());
        world.insert(hero, Character::default());
        world.insert(hero, Walker::default());
        let ball = world.spawn("ball");
        world.insert(ball, Transform2::default());
        world.insert(ball, Body2::default());
        world.insert(ball, Camera2::default());
        Ok(Self { world })
    }
    fn step(&mut self, _: &mut Step<()>) {}
    fn world(&self) -> Option<&World> {
        SHOWS.then_some(&self.world)
    }
}

/// Moves its body between a title and a menu that opens later.
#[derive(Clone, Reflect)]
struct Waits {
    world: World,
    physics: Physics2,
}
impl Game for Waits {
    const NAME: &str = "waits";
    type Command = ();
    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.world();
        let ball = world.spawn("ball");
        world.insert(ball, Transform2::default());
        world.insert(ball, Body2::default());
        Ok(Self { world, physics: Physics2::new() })
    }
    fn step(&mut self, step: &mut Step<()>) {
        match step.tick.0 {
            0..10 => step.waits(),
            10..100 => step.physics2(&mut self.world, &mut self.physics),
            _ => {}
        }
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

#[test]
fn a_forgotten_line_is_told() {
    fn hints<G: Game>() -> Vec<String> {
        let mut session = Session::<G>::new(1, None, std::env::temp_dir()).unwrap();
        (0..300).for_each(|_| session.step());
        let log = session.log(Tick(0)).into_iter();
        log.filter(|(_, event)| event["level"] == "warn").map(|(_, event)| event["text"].to_string()).collect()
    }
    let told = hints::<Forgetful<true>>();
    for (part, line) in ["step.physics(", "step.navigate(", "step.physics2(", "fn world_mut"].iter().zip(&told) {
        assert!(line.contains(part), "{line}");
    }
    assert_eq!(told.len(), 4, "each only once: {told:?}");
    let told = hints::<Waits>();
    assert!(told.is_empty(), "a game behind a menu: {told:?}");
    let told = hints::<Forgetful<false>>();
    assert!(told.len() == 1 && told[0].contains("fn world("), "{told:?}");
}

/// Its first tick is about the title alone, and later it can be paused.
#[derive(Clone, Reflect)]
struct Late {
    world: World,
    physics: Physics,
}

impl Game for Late {
    const NAME: &str = "late";
    type Command = ();
    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.world();
        let hero = world.spawn("hero");
        world.with(hero, Transform::default()).with(hero, Character::default());
        Ok(Self { world, physics: Physics::new() })
    }
    fn step(&mut self, step: &mut Step<()>) {
        if (2..100).contains(&step.tick.0) {
            step.physics(&mut self.world, &mut self.physics);
        }
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
}

#[test]
fn a_tick_without_physics_is_no_mistake() {
    let mut session = Session::<Late>::new(1, None, std::env::temp_dir()).unwrap();
    (0..300).for_each(|_| session.step());
    let log = session.log(Tick(0));
    assert!(!log.iter().any(|(_, event)| event["level"] == "warn"), "{log:?}");
}

#[test]
fn a_test_names_the_line_that_waited() {
    let mut play = Play::<Waits>::new(1).unwrap();
    let (line, fault) = (line!(), play.until(5, |_| false).unwrap_err());
    assert!(fault.file.ends_with("parts.rs") && fault.line == line, "{fault}");
    assert!(fault.cause.contains("5 ticks") && fault.cause.contains("at tick 5"), "{fault}");
}

#[test]
fn what_a_hand_holds_needs_no_place_and_a_wrong_bone_is_told() {
    let (_folder, mut host) = game(
        r#"
        [entities.hero]
        animator = { model = "mannequin", graph = "person" }
        at = [2, 0, 0]
        parts.torch.attached.bone = "hand.r"
        parts.lamp.attached.bone = "hand.rigth"
        parts.sword = { attached.bone = "hand.l", solid = {}, body = {}, mesh.box.size = [0.1, 0.1, 0.8] }
        "#,
    );
    step(&mut host, 60);
    let world = &host.session.state.game.world;
    let place = world.global(world.find("hero.torch").unwrap()).origin;
    assert!(place.y > 0.5 && (place.x - 2.).abs() < 1., "{place:?}");
    let sword = world.get::<Body>(world.find("hero.sword").unwrap()).unwrap();
    assert!(sword.velocity == Vec3::ZERO, "it falls faster and faster: {sword:?}");
    let told = faults(&host);
    assert!(told.len() == 2 && told[0].contains("hero.lamp") && told[0].contains("hand.r"), "{told:?}");
    assert!(told[1].contains("hero.sword") && told[1].contains("let go"), "{told:?}");
}
