//! Tests of everything that a game gets from the other crates by a line in a scene file.
use crate::host::Host;
use crate::physics::{Body, Character, Collider, Physics, Physics2};
use crate::picture::{Pixels, Shot};
use crate::prelude::*;
use crate::session::{Session, State};
use crate::view::Sight;
use std::path::Path;

/// What a template does: a world, both physics, and nothing of its own.
#[derive(Clone, Reflect)]
struct Parts {
    world: World,
    physics: Physics,
    physics2: Physics2,
}
impl Game for Parts {
    const NAME: &str = "parts";
    type Command = ();
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { world: start.load("main")?, physics: Physics::new(), physics2: Physics2::new() })
    }
    fn step(&mut self, _: &mut Step<()>) {
        self.physics.step(&mut self.world);
        self.physics2.step(&mut self.world);
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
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
    a.mismatches(b).unwrap() as usize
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
}

#[test]
fn a_recording_with_every_part_gives_the_same_again() {
    let (_folder, mut host) = game(&format!("{SPACE}{}", FLAT.replace("[entities.ground]", "[entities.ground2]")));
    step(&mut host, 90);
    let replay = host.session.recorded().unwrap();
    assert!(agentengine_sim::check::<State<Parts>>(&replay).unwrap().difference.is_none());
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
