//! What entities say about their sounds, and how somebody without ears gets to know it.
use super::*;

/// The debug events of the log that tell a sound: its name, its volume and by whom.
fn told(host: &Host<Parts>) -> Vec<(u64, String, f64, String)> {
    let log = host.session.log(Tick(0)).into_iter().filter(|(_, event)| event["sound"].is_string());
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    log.map(|(tick, event)| (tick.0, text(&event["sound"]), event["volume"].as_f64().unwrap_or(1.), text(&event["by"])))
        .collect()
}
fn heard(host: &mut Host<Parts>) -> Vec<Value> {
    let seen = host.inspect(&Shot::new(SMALL), 40).unwrap();
    seen["sounds"].as_array().cloned().unwrap_or_default()
}

const PERSON: &str = r#"
[entities.eye]
at = [0, 2, 8]
camera = {}
[entities.ground]
at = [0, -0.5, 0]
mesh.box.size = [40, 1, 40]
solid = {}
[entities.person]
at = [0, 0, 0]
character = {}
animator = { model = "mannequin", graph = "person" }
sounds = {}
"#;

#[test]
fn a_figure_that_walks_jumps_and_lands_is_heard() {
    let (_folder, mut host) = game(PERSON);
    step(&mut host, 60);
    assert_eq!(told(&host), [], "who stands still makes no noise");

    let person = |host: &mut Host<Parts>, change: &dyn Fn(&mut Character)| {
        let world = &mut host.session.state.game.world;
        let entity = world.find("person").unwrap();
        change(world.get_mut::<Character>(entity).unwrap());
    };
    let walk = |host: &mut Host<Parts>, speed: f32, ticks: u32| {
        let from = host.session.tick.0;
        for _ in 0..ticks {
            person(host, &|one| one.walk = Vec3::new(speed, 0., 0.));
            step(host, 1);
        }
        let new: Vec<_> = told(host).into_iter().filter(|(tick, ..)| *tick > from).collect();
        assert!(new.iter().all(|(_, name, _, by)| name == "step" && by == "person"), "{new:?}");
        // Without the first ones, while the figure still changes its pace.
        let last = new.last().map_or(0., |(_, _, volume, _)| *volume);
        (new.len(), last)
    };
    let ((slow, quiet), (fast, loud)) = (walk(&mut host, 1.4, 180), walk(&mut host, -4.5, 180));
    // Two steps a second and some more, as people do.
    assert!((4..=8).contains(&slow) && (7..=12).contains(&fast), "{slow} and {fast} steps in three seconds");
    assert!(loud > quiet * 1.4, "{loud} and {quiet}");

    person(&mut host, &|one| one.walk = Vec3::ZERO);
    step(&mut host, 60);
    let mut landings = Vec::new();
    for speed in [3., 7.] {
        let from = host.session.tick.0;
        person(&mut host, &|one| one.jump = speed);
        step(&mut host, 120);
        let new: Vec<_> = told(&host).into_iter().filter(|(tick, ..)| *tick > from).collect();
        let names: Vec<_> = new.iter().map(|(_, name, ..)| name.as_str()).collect();
        assert_eq!(names, ["jump", "land"], "{new:?}");
        landings.push(new[1].2);
    }
    assert!(landings[1] > landings[0] * 1.5, "{landings:?}");
    assert_eq!(faults(&host).iter().filter(|text| *text != "null").count(), 0, "{:?}", faults(&host));
}

#[test]
fn a_body_is_heard_as_hard_as_it_hits_and_only_once() {
    let scene = r#"
        [entities.ground]
        at = [0, -0.5, 0]
        mesh.box.size = [40, 1, 40]
        solid = {}
        [entities.low]
        at = [-3, 0.7, 0]
        prefab = "box"
        [entities.high]
        at = [3, 4.5, 0]
        prefab = "box"
        [entities.heavy]
        at = [6, 4.5, 0]
        prefab = "box"
        body.density = 5000
        sounds = { hit = "", events = {} }
        [entities.gate]
        at = [3, 2, 0]
        collider = { shape.box.size = [2, 0.2, 2], sensor = true }
        sounds = { touch = "coin" }
    "#;
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "scenes/main.toml", scene);
    write(folder.path(), "prefabs/box.toml", "mesh.box.size = [1, 1, 1]\nsolid = {}\nbody = {}\nsounds = {}");
    let mut host = host(folder.path());
    step(&mut host, 240);
    let all = told(&host);
    let of = |who: &str| all.iter().filter(|(.., by)| by == who).map(|one| (one.1.as_str(), one.2)).collect::<Vec<_>>();
    let (low, high) = (of("low"), of("high"));
    assert!(low.len() == 1 && low[0].0 == "thud" && low[0].1 < 0.35, "{all:?}");
    // It may jump once more, a little.
    assert!(high[0].1 > low[0].1 * 2. && high.iter().skip(1).all(|(_, volume)| *volume < high[0].1 / 2.), "{all:?}");
    assert_eq!(of("heavy"), [], "it is told to be silent");
    assert_eq!(of("gate"), [("coin", 1.)]);
}

#[test]
fn sounds_that_go_on_are_told_with_their_place_and_loudness() {
    let (folder, mut host) = game(
        r#"
        [entities.eye]
        at = [0, 1, 5]
        camera = {}
        [entities.fire]
        at = [-3, 1, 1]
        sound = { file = "fire", volume = 0.8 }
        [entities.far]
        at = [300, 1, 1]
        sound.file = "engine"
        [entities.music]
        sound = { file = "wind", range = 0, volume = 0.3 }
        [entities.bell]
        at = [2, 1, 5]
        sound = { file = "coin", repeat = false }
        [entities.typo]
        sound.file = "fier"
        [entities.gone]
        sound.file = "bark.ogg"
    "#,
    );
    step(&mut host, 1);
    let heard = |host: &mut Host<Parts>, name: &str| heard(host).into_iter().find(|one| one["sound"] == name).unwrap();
    let fire = heard(&mut host, "fire");
    assert!(fire["by"] == "fire" && fire["goes_on"] == true && fire["side"] == "left", "{fire}");
    assert_eq!(fire["distance"], 5.);
    let loud = |one: &Value| one["loud"].as_f64().unwrap();
    assert!(loud(&fire) > 0.3 && loud(&fire) <= 0.8, "{fire}");
    assert_eq!((loud(&heard(&mut host, "engine")), loud(&heard(&mut host, "wind"))), (0., 0.3));
    let bell = heard(&mut host, "coin");
    assert!(bell["ticks_ago"] == 0 && bell["side"] == "right" && bell["distance"] == 2., "{bell}");

    // Both mistakes are told once, with whose they are and what to write instead.
    let all = faults(&host).into_iter().filter(|text| text != "null").collect::<Vec<_>>();
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.iter().any(|text| text.contains("`typo`") && text.contains("`fire`")), "{all:?}");
    assert!(all.iter().any(|text| text.contains("`gone`") && text.contains("bark.ogg")), "{all:?}");

    // The log has beginnings and ends, and nothing in between. A change of the file is a new sound.
    step(&mut host, 100);
    let count = told(&host).len();
    assert_eq!(count, 6, "{:?}", told(&host));
    let world = &mut host.session.state.game.world;
    let fire = world.find("fire").unwrap();
    world.get_mut::<crate::SoundSource>(fire).unwrap().on = false;
    step(&mut host, 1);
    let last = host.session.log(Tick(101)).last().cloned().unwrap().1;
    assert!(last["sound"] == "fire" && last["ends"] == true, "{last}");
    assert!(super::sounds::heard(&mut host).iter().all(|one| one["sound"] != "fire" && one["sound"] != "coin"));

    // A state that was saved goes on without ringing the bell again. A new beginning rings it.
    let bytes = host.session.save();
    host.session.load(&bytes).unwrap();
    step(&mut host, 1);
    assert_eq!(told(&host).len(), count + 1);
    host.session.restart(None).unwrap();
    step(&mut host, 1);
    assert_eq!(told(&host).iter().filter(|(_, name, ..)| name == "coin").count(), 2);
    drop(folder);
}

#[test]
fn a_flat_world_is_heard_from_the_middle_of_the_picture() {
    let (_folder, mut host) = game(
        r#"
        [entities.camera]
        at = [10, 5]
        camera2 = { height = 10 }
        [entities.ground]
        at = [10, -0.5]
        collider2.shape.box.size = [60, 1]
        [entities.near]
        at = [10, 5]
        sound.file = "hum"
        [entities.left]
        at = [2, 5]
        sound.file = "water"
        [entities.box]
        at = [15, 3]
        shape2.form.rect.size = [1, 1]
        solid = {}
        body2 = {}
        sounds = { hit = "hit" }
    "#,
    );
    step(&mut host, 60);
    let all = heard(&mut host);
    let one = |name: &str| all.iter().find(|one| one["sound"] == name).unwrap_or_else(|| panic!("{all:?}")).clone();
    let (near, left, hit) = (one("hum"), one("water"), one("hit"));
    assert!((near["loud"].as_f64().unwrap() - 1.).abs() < 0.1 && near["side"] == "middle", "{near}");
    assert!(left["side"] == "left" && left["loud"].as_f64() < near["loud"].as_f64(), "{left}");
    assert!(hit["side"] == "right" && hit["by"] == "box" && hit["ticks_ago"].as_u64() < Some(60), "{hit}");
}

/// Files of a tenth of a second, which nobody has to listen to.
fn files(root: &Path, names: &[&str]) {
    names.iter().for_each(|name| write(root, name, crate::sound::wav(8000, &[900; 800])));
}
/// Which file each sound of the log has taken.
fn taken(host: &Host<Parts>) -> Vec<(String, String)> {
    let log = host.session.log(Tick(0)).into_iter().filter(|(_, event)| event["sound"].is_string());
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    log.map(|(_, event)| (text(&event["sound"]), text(&event["file"]))).collect()
}

#[test]
fn feet_sound_like_the_ground_and_files_take_turns() {
    let folder = tempfile::tempdir().unwrap();
    write(
        folder.path(),
        "scenes/main.toml",
        PERSON.replace("size = [40, 1, 40]\nsolid", "size = [40, 1, 40]\nsurface = \"wood\"\nsolid"),
    );
    files(folder.path(), &["feet/step-wood-1.wav", "feet/step-wood-2.wav", "feet/step-wood-3.wav"]);
    let mut host = host(folder.path());
    let walk = |host: &mut Host<Parts>, ticks: u32| {
        for _ in 0..ticks {
            let world = &mut host.session.state.game.world;
            let entity = world.find("person").unwrap();
            world.get_mut::<Character>(entity).unwrap().walk = Vec3::new(3., 0., 0.);
            step(host, 1);
        }
    };
    walk(&mut host, 240);
    let all = taken(&host);
    assert!(all.len() > 8 && all.iter().all(|(name, _)| name == "step-wood"), "{all:?}");
    assert!(all.windows(2).all(|pair| pair[0].1 != pair[1].1) && all[0].1.starts_with("feet/step-wood-"), "{all:?}");
    // The same game takes the same files.
    let mut again = super::host(folder.path());
    walk(&mut again, 240);
    assert_eq!(taken(&again), all);

    // The engine has a step for snow, nobody has one for cheese, and only a file has a landing on snow.
    let surface = |host: &mut Host<Parts>, name: &str| {
        let world = &mut host.session.state.game.world;
        let ground = world.find("ground").unwrap();
        world.get_mut::<crate::Surface>(ground).unwrap().0 = name.into();
        let from = taken(host).len();
        walk(host, 60);
        let new = taken(host).split_off(from);
        assert!(!new.is_empty() && new.iter().all(|one| *one == new[0]), "{new:?}");
        new[0].0.clone()
    };
    assert_eq!([surface(&mut host, "snow"), surface(&mut host, "cheese")], ["step-snow", "step"]);

    // Whoever jumps has left the ground, and still sounds like it.
    files(folder.path(), &["feet/jump-cheese-1.wav"]);
    let mut host = super::host(folder.path());
    surface(&mut host, "cheese");
    let world = &mut host.session.state.game.world;
    let person = world.find("person").unwrap();
    world.get_mut::<Character>(person).unwrap().jump = 4.;
    step(&mut host, 2);
    assert_eq!(taken(&host).last().unwrap().0, "jump-cheese");
    assert_eq!(faults(&host).iter().filter(|text| *text != "null").count(), 0, "{:?}", faults(&host));
}

/// A cellar with a door to a cave, and a bell in each. The ear is that of the player, not of the camera.
const CELLAR: &str = r#"
[entities.eye]
at = [0, 2, 30]
camera = {}
[entities.sky]
sky = { mood = "day" }
hearing = { ear = "player" }
music = { name = "deep", heat = 0.75 }
[entities.player]
at = [0, 1.5, 0]
[entities.cellar]
at = [0, 2, 0]
room = { size = [8, 4, 8], kind = "small_room", edge = 0.5 }
[entities.cave]
at = [14, 2, 0]
room = { size = [20, 4, 30], kind = "cave", edge = 0.5 }
[entities.wall]
at = [4, 2, 0]
mesh.box.size = [0.5, 20, 40]
solid = {}
[entities.near]
at = [2, 1, 0]
sound = { file = "bell", range = 60 }
[entities.far]
at = [8, 1, 0]
sound = { file = "bell", range = 60 }
"#;

#[test]
fn who_cannot_hear_reads_rooms_walls_and_layers() {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "scenes/main.toml", CELLAR);
    files(folder.path(), &["bell-1.wav", "bell-2.wav", "music/low.wav", "music/drums.wav", "music/choir.wav"]);
    let piece = "tempo = 90\n[layers.low]\nfile = \"low.wav\"\n[layers.drums]\nfile = \"drums.wav\"\nheat = [0.5, 1]\n\
                 [layers.choir]\nfile = \"music/choir.wav\"\nheat = [0.9, 1]\n";
    write(folder.path(), "music/deep.toml", piece);
    let mut host = host(folder.path());
    step(&mut host, 2);
    let before = host.session.hash();
    let seen = host.inspect(&Shot::new(SMALL), 40).unwrap();
    let all = seen["sounds"].as_array().unwrap();
    let by = |name: &str| all.iter().find(|one| one["by"] == name).unwrap_or_else(|| panic!("{all:?}")).clone();
    let (near, far) = (by("near"), by("far"));
    assert!(near.get("muffled").is_none() && far["muffled"].as_f64() > Some(0.8), "{near} {far}");
    let loud = |one: &Value| one["loud"].as_f64().unwrap();
    assert!(loud(&far) < loud(&near) * 0.4, "{near} {far}");
    let music = all.iter().find(|one| one["music"] == "deep").unwrap();
    assert_eq!((&music["heat"], &music["layers"]), (&json!(0.75), &json!({"low": 1.0, "drums": 0.5, "choir": 0.0})));
    let echo = seen["echo"].as_array().unwrap();
    assert!(echo.len() == 1 && echo[0]["room"] == "cellar" && echo[0]["part"] == 1., "{echo:?}");
    // In the door both are heard.
    let world = &mut host.session.state.game.world;
    let player = world.find("player").unwrap();
    world.get_mut::<Transform>(player).unwrap().position.x = 4.;
    let echo = host.inspect(&Shot::new(SMALL), 40).unwrap()["echo"].clone();
    assert!(echo[0]["part"] == 0.5 && echo[1]["part"].as_f64() > Some(0.2) && echo[1]["room"] == "cave", "{echo}");
    host.session.state.game.world.get_mut::<Transform>(player).unwrap().position.x = 0.;
    assert_eq!(host.session.hash(), before, "to ask what is heard changes nothing");
    assert_eq!(faults(&host).iter().filter(|text| *text != "null").count(), 0, "{:?}", faults(&host));
}

#[test]
fn mistakes_in_music_are_told_with_their_line() {
    let folder = tempfile::tempdir().unwrap();
    let scene = "[entities.sky]\nmusic = { name = \"forst\" }";
    write(folder.path(), "scenes/main.toml", scene);
    files(folder.path(), &["music/calm.wav", "music/drums.wav"]);
    write(folder.path(), "music/short.wav", crate::sound::wav(8000, &[900; 400]));
    let piece = |more: &str| format!("tempo = 90\n[layers.calm]\nfile = \"calm.wav\"\n{more}");
    write(folder.path(), "music/forest.toml", piece(""));
    let mut host = host(folder.path());
    step(&mut host, 1);
    let told = |host: &Host<Parts>| faults(host).into_iter().filter(|text| text != "null").collect::<Vec<_>>();
    let all = told(&host);
    assert!(all.len() == 1 && all[0].contains("`forst`") && all[0].contains("`forest`"), "{all:?}");

    let wrong = piece(
        "[layers.drums]\nfile = \"short.wav\"\nheat = [0.6, 0.3]\n[layers.choir]\nfile = \"chior.wav\"\nvolum = 1\n",
    );
    write(folder.path(), "music/forest.toml", wrong);
    write(folder.path(), "scenes/main.toml", scene.replace("forst", "forest"));
    let faults = host.reload();
    let text = faults.iter().map(|fault| fault.to_string()).collect::<Vec<_>>().join("\n");
    for wanted in ["forest.toml:5", "drift apart", "forest.toml:6", "[0.6, 0.3]", "chior.wav", "`volum`"] {
        assert!(text.contains(wanted), "no `{wanted}` in\n{text}");
    }
}
