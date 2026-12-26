use super::*;
use crate::host::Host;
use crate::prelude::*;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// How it moves.
#[derive(Clone, Reflect, Component)]
struct Legs {
    /// Metres per second.
    #[reflect(min = 0, max = 20)]
    speed: f32,
    #[reflect(default = 3)]
    jumps: u32,
    #[reflect(default)]
    gait: Gait,
}
#[derive(Clone, Reflect, Component)]
struct Eyes {
    on: Option<Entity>,
}
#[derive(Clone, Default, Reflect)]
enum Gait {
    #[default]
    Walks,
    /// In leaps.
    Hops { high: f32 },
}
#[derive(Reflect)]
struct Feel {
    /// Downwards.
    #[reflect(min = 0)]
    gravity: f32,
    coyote: u32,
}
static FEEL: Tuning<Feel> = Tuning::new("feel.toml", "gravity = 36\ncoyote = 6");

#[derive(Clone, Reflect)]
struct Zoo {
    world: World,
    score: u32,
}
impl Game for Zoo {
    const NAME: &str = "zoo";
    type Command = ();
    fn types(types: &mut Types) {
        types.add::<Legs>().add::<Eyes>();
    }
    fn settings(settings: &mut Settings) {
        settings.tables.push(&FEEL);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let mut world = start.load("level")?;
        let stone = world.spawn("stone");
        let on = world.find("hero");
        world.with(stone, Eyes { on });
        world.with(stone, Transform::default()).with(stone, Legs { speed: 0.5, jumps: 1, gait: Gait::Walks });
        Ok(Self { world, score: 7 })
    }
    fn step(&mut self, step: &mut Step<()>) {
        if step.tick.0 == 30 {
            let _ = step.spawn(&mut self.world, "wolf", "late", ());
        }
    }
    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
}

const LEVEL: &str = "# The first level.\n[entities.hero]\nprefab = \"hero\"\nat = [0, 0, 3]  # At the door.\n\
                     [entities.wolf]\nprefab = \"wolf\"\nat = [[1, 0, 0], [2, 0, 0]]\n";
const WOLF: &str = "legs = { speed = 4 }   # Fast enough.\n";
const HERO: &str = "legs.speed = 6.5  # Runs.\nlegs.jumps = 2\n";
const TABLE: &str = "# How it feels.\n\ngravity = 36\ncoyote = 6   # Ticks after an edge.\n";
const CODE: &str = "fn new() {\n    world.with(stone, Legs { speed: 0.5, jumps: 1, gait: Gait::Walks });\n}\n";

/// Its folder, and the right to the only `FEEL` that there is.
struct Place(tempfile::TempDir, #[allow(dead_code)] MutexGuard<'static, ()>);
impl Place {
    fn path(&self) -> &Path {
        self.0.path()
    }
}
static ONE: Mutex<()> = Mutex::new(());

fn zoo() -> (Place, Host<Zoo>) {
    let one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = Place(tempfile::tempdir().unwrap(), one);
    for (path, text) in [
        ("assets/scenes/level.toml", LEVEL),
        ("assets/prefabs/wolf.toml", WOLF),
        ("assets/prefabs/hero.toml", HERO),
        (
            "assets/effects/dust.toml",
            "[emitters.puff]\nrate = 12     # Each second.\nsize = [[0, 0.2], [1, 0]]\n\
              color = [[0, \"#fff6d8\"], [1, \"#d8493f\"]]\n",
        ),
        ("feel.toml", TABLE),
        ("src/main.rs", CODE),
    ] {
        let file = folder.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let host = open(folder.path());
    (folder, host)
}
fn open(folder: &Path) -> Host<Zoo> {
    Host::new(Session::<Zoo>::new(1, None, folder.to_owned()).unwrap())
}
fn ask(host: &mut Host<Zoo>, args: Value) -> String {
    call(host, "tune", args)
}
fn call(host: &mut Host<Zoo>, verb: &str, args: Value) -> String {
    match host.other(verb, &args).unwrap() {
        Ok(Value::String(text)) => text,
        Ok(other) => other.to_string(),
        Err(fault) => format!("fault: {fault}"),
    }
}
fn speed(host: &Host<Zoo>, name: &str) -> f32 {
    let world = &host.session.state.game.world;
    world.get::<Legs>(world.find(name).unwrap()).unwrap().speed
}
fn file(folder: &Place, path: &str) -> String {
    std::fs::read_to_string(folder.path().join(path)).unwrap()
}

#[test]
fn a_value_counts_at_once_and_is_only_written_when_somebody_saves() {
    let (folder, mut host) = zoo();
    let told = ask(&mut host, json!({"do": "set", "path": "hero.legs.speed", "value": "8.25"}));
    assert_eq!(told, "hero/legs/speed: 6.5 -> 8.25\n  goes to assets/prefabs/hero.toml (every `hero`)\n");
    assert_eq!((speed(&host, "hero"), file(&folder, "assets/prefabs/hero.toml")), (8.25, HERO.into()));
    // The names of the types count, and the limits of the code.
    let told = ask(&mut host, json!({"do": "set", "path": "hero/legs/speed", "value": 21}));
    assert!(told.contains("20") && speed(&host, "hero") == 8.25, "{told}");
    assert!(ask(&mut host, json!({"do": "set", "path": "hero/leg/speed", "value": 1})).contains("`legs`"));
    assert!(ask(&mut host, json!({"do": "set", "path": "her/legs/speed", "value": 1})).contains("`hero`"));
    // Before and after with one call.
    ask(&mut host, json!({"do": "compare"}));
    assert_eq!(speed(&host, "hero"), 6.5);
    ask(&mut host, json!({"do": "compare"}));
    assert_eq!(speed(&host, "hero"), 8.25);
    ask(&mut host, json!({"do": "undo"}));
    assert!(speed(&host, "hero") == 6.5 && host.tune.changes.is_empty());
    ask(&mut host, json!({"do": "redo"}));
    let told = ask(&mut host, json!({"do": "save"}));
    assert_eq!(told, "saved hero/legs/speed: 6.5 -> 8.25  assets/prefabs/hero.toml:1 (every `hero`)\n");
    assert_eq!(file(&folder, "assets/prefabs/hero.toml"), HERO.replace("6.5", "8.25"));
    assert_eq!((speed(&host, "hero"), host.tune.changes.len()), (8.25, 0));
    // An agent reads it later, also when the game is gone.
    let left: Value = serde_json::from_str(&file(&folder, CHANGES)).unwrap();
    let one = &left["changes"][0];
    assert_eq!(
        (&one["state"], &one["file"], &one["line"]),
        (&json!("saved"), &json!("assets/prefabs/hero.toml"), &json!(1))
    );
    // What was saved can still be taken back, and that is a change like any other.
    ask(&mut host, json!({"do": "undo"}));
    assert_eq!((speed(&host, "hero"), host.tune.changes.len()), (6.5, 1));
}

#[test]
fn a_shared_prefab_asks_whom_it_is_for() {
    let (folder, mut host) = zoo();
    let told = ask(&mut host, json!({"do": "set", "path": "wolf-2/legs/speed", "value": 7}));
    assert!(told.contains("for whom: --every every `wolf` (2 now), --only only `wolf-2`"), "{told}");
    let told = ask(&mut host, json!({"do": "save"}));
    assert!(told.starts_with("not saved wolf-2/legs/speed: for whom?"), "{told}");
    assert_eq!((speed(&host, "wolf-1"), file(&folder, "assets/prefabs/wolf.toml")), (4., WOLF.into()));
    // Once it is said, the others show it before it is saved, and so do those that come later.
    ask(&mut host, json!({"do": "choose", "path": "wolf-2/legs/speed", "every": true}));
    assert_eq!(speed(&host, "wolf-1"), 7.);
    ask(&mut host, json!({"do": "choose", "path": "wolf-2/legs/speed", "every": false}));
    assert_eq!((speed(&host, "wolf-1"), speed(&host, "wolf-2")), (4., 7.));
    ask(&mut host, json!({"do": "choose", "path": "wolf-2/legs/speed", "every": true}));
    (0..40).for_each(|_| host.step());
    assert_eq!(speed(&host, "late"), 7.);
    let told = ask(&mut host, json!({"do": "save"}));
    assert_eq!(told, "saved wolf-2/legs/speed: 4 -> 7  assets/prefabs/wolf.toml:1 (every `wolf`)\n");
    assert_eq!(file(&folder, "assets/prefabs/wolf.toml"), WOLF.replace('4', "7"));
    // Only one of them has its own line in the scene.
    ask(&mut host, json!({"do": "set", "path": "wolf-1/legs/speed", "value": 5, "every": false}));
    let told = ask(&mut host, json!({"do": "save"}));
    assert!(
        told.contains("assets/scenes/level.toml:10 (only `wolf-1`)"),
        "{told}\n{}",
        file(&folder, "assets/scenes/level.toml")
    );
    assert_eq!((speed(&host, "wolf-1"), speed(&host, "wolf-2")), (5., 7.));
    // The name of a prefab means all of them.
    ask(&mut host, json!({"do": "set", "path": "wolf/legs/jumps", "value": 9}));
    assert!(ask(&mut host, json!({"do": "save"})).contains("(every `wolf`)"));
    assert_eq!(file(&folder, "assets/prefabs/wolf.toml"), "legs = { speed = 7, jumps = 9 }   # Fast enough.\n");
}

#[test]
fn a_file_with_values_is_tuned_like_a_component() {
    let (folder, mut host) = zoo();
    let told = ask(&mut host, json!({"do": "list", "path": "feel.toml"}));
    let first = "feel.toml/gravity = 36  from 0  # Downwards.\nfeel.toml/coyote = 6  from 0  # Ticks after an edge.\n";
    assert_eq!(told, first);
    ask(&mut host, json!({"do": "set", "path": "feel.toml/gravity", "value": 20.5}));
    assert_eq!((FEEL.gravity, file(&folder, "feel.toml")), (20.5, TABLE.into()));
    assert!(ask(&mut host, json!({"do": "set", "path": "feel.toml/gravity", "value": -1})).contains("0"));
    // Somebody writes the file meanwhile. Both changes count.
    std::fs::write(folder.path().join("feel.toml"), TABLE.replace("= 6 ", "= 11 ")).unwrap();
    host.session.files.read(true);
    (host.tune.looked, host.tune.drafts.get_mut("feel.toml").unwrap().seen) = (None, None);
    host.tend();
    assert_eq!((FEEL.gravity, FEEL.coyote), (20.5, 11));
    let told = ask(&mut host, json!({"do": "save"}));
    assert_eq!(told, "saved feel.toml/gravity: 36 -> 20.5  feel.toml:3\n");
    assert_eq!(file(&folder, "feel.toml"), TABLE.replace("= 6 ", "= 11 ").replace("36", "20.5"));
    // An effect: the library has the new text, the disk the old one.
    let told = ask(&mut host, json!({"do": "set", "path": "effects/dust.toml/emitters/puff/rate", "value": 30}));
    assert_eq!(told, "assets/effects/dust.toml/emitters/puff/rate: 12 -> 30\n  goes to assets/effects/dust.toml\n");
    let texts = host.session.base().library.texts("effects").unwrap();
    assert!(texts[0].2.contains("rate = 30     # Each second."), "{texts:?}");
    assert!(file(&folder, "assets/effects/dust.toml").contains("rate = 12"));
    assert!(
        ask(&mut host, json!({"do": "set", "path": "dust.toml/emitters/puff/rate", "value": 30}))
            .contains("effects/dust.toml")
    );
    let bad =
        ask(&mut host, json!({"do": "set", "path": "effects/dust.toml/emitters/puff/rate", "value": "\"often\""}));
    assert!(bad.starts_with("fault"), "{bad}");
    assert!(ask(&mut host, json!({"do": "save"})).contains("assets/effects/dust.toml:2"));
    assert!(file(&folder, "assets/effects/dust.toml").contains("rate = 30     # Each second."));
}

#[test]
fn a_value_from_the_program_is_told_with_its_line() {
    let (folder, mut host) = zoo();
    let told = ask(&mut host, json!({"do": "set", "path": "stone/legs/speed", "value": 0.75}));
    assert!(told.contains("src/main.rs:2: world.with(stone, Legs { speed: 0.5, jumps: 1"), "{told}");
    assert!(told.contains("would be: world.with(stone, Legs { speed: 0.75, jumps: 1"), "{told}");
    assert!(ask(&mut host, json!({"do": "save"})).starts_with("not saved stone/legs/speed"));
    assert_eq!(file(&folder, "src/main.rs"), CODE);
    let one = host.tune.to_value(&host.session)["changes"][0].clone();
    assert_eq!((&one["state"], &one["file"], &one["line"]), (&json!("in the code"), &json!("src/main.rs"), &json!(2)));
    // Any other part of the state too.
    ask(&mut host, json!({"do": "set", "path": "score", "value": 9}));
    assert_eq!(host.session.state.game.score, 9);
    ask(&mut host, json!({"do": "forget"}));
    assert_eq!((host.session.state.game.score, speed(&host, "stone")), (7, 0.5));
}

/// Somebody who dies while tuning keeps the values, and a recording says that it does not lead here.
/// A handle means nothing to a person, and something else after a restart.
#[test]
fn another_entity_is_told_by_its_name() {
    let (_folder, mut host) = zoo();
    let told = ask(&mut host, json!({"do": "set", "path": "stone/eyes/on", "value": "wolf-2"}));
    assert!(told.starts_with("stone/eyes/on: hero -> wolf-2\n"), "{told}");
    let world = &host.session.state.game.world;
    let on = world.get::<Eyes>(world.find("stone").unwrap()).unwrap().on;
    assert_eq!(on, world.find("wolf-2"));
    let told = ask(&mut host, json!({"do": "set", "path": "stone/eyes/on", "value": "nobody"}));
    assert!(told.contains("expected an entity"), "{told}");
}

#[test]
fn changes_outlive_a_new_beginning() {
    let (_folder, mut host) = zoo();
    ask(&mut host, json!({"do": "set", "path": "hero/legs/speed", "value": 9}));
    ask(&mut host, json!({"do": "set", "path": "hero/transform/position/0", "value": 2}));
    let edits = host.session.edits;
    host.session.restart(None).unwrap();
    assert_eq!(speed(&host, "hero"), 6.5);
    (0..12).for_each(|_| host.step());
    assert_eq!(speed(&host, "hero"), 9.);
    assert!(host.session.edits > edits && host.tune.changes.len() == 2);
    host.session.record().unwrap();
    host.step();
    let replay = host.session.finish().unwrap();
    host.session.play(replay).unwrap();
    assert!(
        ask(&mut host, json!({"do": "set", "path": "hero/legs/speed", "value": 1})).contains("a recording is played")
    );
}

#[test]
fn components_become_lines_with_limits_choices_and_comments() {
    let (_folder, mut host) = zoo();
    let rows = host.tune.rows_of(&host.session, "hero", "legs");
    let names: Vec<_> = rows.iter().map(|row| (row.path.as_str(), row.name.as_str(), row.doc.as_str())).collect();
    let docs = [("speed", "Speed", "Metres per second."), ("jumps", "Jumps", ""), ("gait", "Gait", "")];
    assert_eq!(names, docs);
    let rows::Kind::Number(limits) = rows[0].kind else { panic!("{rows:?}") };
    assert_eq!((limits.range(6.5, 6.5), limits.clamp(30.)), ((0., 20.), 20.));
    let rows::Kind::Choice(options) = &rows[2].kind else { panic!("{rows:?}") };
    assert_eq!(options[1], ("hops".into(), "In leaps.".into(), json!({"hops": {"high": 1.0}})), "{options:?}");
    let to = options[1].2.clone();
    host.tune.set(&mut host.session, &Spot::Entity("hero".into(), "legs/gait".into()), &to).unwrap();
    let rows = host.tune.rows_of(&host.session, "hero", "legs");
    let rows::Kind::Group(inside) = &rows[2].kind else { panic!("{rows:?}") };
    assert_eq!(inside[1].path, "gait/hops/high");
    // Without limits the slider begins with something sensible.
    let free = rows::Limits::default();
    assert_eq!(
        (free.range(6.5, 6.5), free.range(-20., -20.), free.range(0., 0.)),
        ((0., 20.), (-100., 100.), (-1., 1.))
    );
    assert_eq!(
        (rows::step(0., 20., false), rows::short(0.300_000_012), rows::short(1234.5678)),
        (0.1, "0.3".into(), "1234.6".into())
    );
    // What is a number or a name can be switched on.
    let world = &mut host.session.state.game.world;
    let stone = world.find("stone").unwrap();
    world.with(stone, Camera::default());
    let focus = |host: &Host<Zoo>| {
        let rows = host.tune.rows_of(&host.session, "stone", "camera");
        rows.into_iter().find(|row| row.path == "focus").unwrap().kind
    };
    let spot = Spot::Entity("stone".into(), "camera/focus".into());
    let rows::Kind::Empty(first) = focus(&host) else { panic!("{:?}", focus(&host)) };
    host.tune.set(&mut host.session, &spot, &first).unwrap();
    let rows::Kind::Number(limits) = focus(&host) else { panic!("{:?}", focus(&host)) };
    assert_eq!((limits.min, limits.whole), (Some(0.01), false));
    assert!(host.tune.set(&mut host.session, &spot, &json!(0)).is_err());
    host.tune.set(&mut host.session, &spot, &json!("hero")).unwrap();
    assert_eq!(focus(&host), rows::Kind::Entity);
    // Files too, from what is in them.
    let puff = Spot::File("assets/effects/dust.toml".into(), "emitters/puff/size".into());
    assert_eq!(host.tune.row(&host.session, &puff).unwrap().kind, rows::Kind::Curve);
    let last =
        host.tune.row(&host.session, &Spot::File("assets/effects/dust.toml".into(), "emitters/puff/color/1/1".into()));
    assert_eq!(last.map(|row| (row.name, row.kind)), Some(("Colour 2".into(), rows::Kind::Color)));
}

/// A click or another act on a widget of the panel.
fn act(host: &mut Host<Zoo>, path: &str, act: Value) {
    let (act, value) = match &act {
        Value::String(name) => (name.clone(), Value::Null),
        other => ("set".into(), other["set"].clone()),
    };
    let told = call(host, "act", json!({"path": path, "act": act, "value": value}));
    assert!(!told.starts_with("fault"), "{path}: {told}");
}
fn page(host: &mut Host<Zoo>) -> String {
    call(host, "ui", json!({"path": "tune"}))
}
const DIALS: &str = "ask = \"Is it fast?\"\n[[dial]]\nname = \"Run\"\npath = \"hero/legs/speed\"\nmax = 9\n\
                     [[dial]]\nname = \"Pull\"\npath = \"feel.toml/gravity\"\nunit = \"m/s\"\n\
                     [[dial]]\nname = \"Pack\"\npath = \"wolf/legs/speed\"\n\
                     [[dial]]\nname = \"Ghost\"\npath = \"ghost/legs/speed\"\n";

#[test]
fn a_person_turns_the_dials_and_saves() {
    let (folder, mut host) = zoo();
    std::fs::write(folder.path().join("dials.toml"), DIALS).unwrap();
    call(&mut host, "press", json!({"name": "f1"}));
    let seen = page(&mut host);
    assert!(seen.contains("Is it fast?") && seen.contains("Run") && seen.contains("not there now"), "{seen}");
    act(&mut host, "tune/values/hero-legs-speed/line/bar", json!({"set": 8}));
    assert_eq!((speed(&host, "hero"), file(&folder, "assets/prefabs/hero.toml")), (8., HERO.into()));
    // The limit of a dial, and all of a prefab.
    act(&mut host, "tune/values/hero-legs-speed/line/value", json!({"set": 9}));
    act(&mut host, "tune/values/wolf-1-legs-speed/line/bar", json!({"set": 5}));
    assert_eq!((speed(&host, "hero"), speed(&host, "wolf-1"), speed(&host, "wolf-2")), (9., 5., 5.));
    call(&mut host, "press", json!({"name": "f4"}));
    assert_eq!((speed(&host, "hero"), speed(&host, "wolf-2")), (6.5, 4.));
    act(&mut host, "tune/foot/compare", json!("click"));
    act(&mut host, "tune/values/feel.toml-gravity/line/bar", json!({"set": 20}));
    act(&mut host, "tune/values/feel.toml-gravity/line/back", json!("click"));
    assert_eq!((speed(&host, "hero"), FEEL.gravity), (9., 36.));
    act(&mut host, "tune/foot/save", json!("click"));
    assert_eq!(file(&folder, "assets/prefabs/hero.toml"), HERO.replace("6.5", "9"));
    assert_eq!(file(&folder, "assets/prefabs/wolf.toml"), WOLF.replace('4', "5"));
    act(&mut host, "tune/foot/changes", json!("click"));
    assert!(page(&mut host).contains("assets/prefabs/hero.toml:1"));
    // The same panel is there the next time, at the same place.
    act(&mut host, "tune/head/entities", json!("click"));
    act(&mut host, "tune/values/wolf-2", json!("click"));
    call(&mut host, "press", json!({"name": "f1"}));
    assert!(!host.panel.open);
    let mut host = open(folder.path());
    call(&mut host, "press", json!({"name": "f1"}));
    assert!(page(&mut host).contains("a wolf"));
}

#[test]
fn the_panel_asks_and_edits_every_kind() {
    let (folder, mut host) = zoo();
    ask(&mut host, json!({"do": "open", "path": "wolf-1/legs"}));
    act(&mut host, "tune/values/in-legs/wolf-1-legs-speed/line/bar", json!({"set": 6}));
    act(&mut host, "tune/foot/save", json!("click"));
    assert_eq!(file(&folder, "assets/prefabs/wolf.toml"), WOLF);
    let seen = page(&mut host);
    assert!(seen.contains("Say who is meant") && seen.contains("every wolf (2)"), "{seen}");
    act(&mut host, "tune/values/wolf-1-legs-speed/whom/home-0", json!("click"));
    assert_eq!(speed(&host, "wolf-2"), 6.);
    act(&mut host, "tune/foot/save", json!("click"));
    assert_eq!(file(&folder, "assets/prefabs/wolf.toml"), WOLF.replace('4', "6"));
    // An enum, a vector, a rotation and a curve.
    ask(&mut host, json!({"do": "open", "path": "hero/transform/position"}));
    act(&mut host, "tune/values/in-legs/hero-legs-gait/line/choice", json!({"set": "Hops"}));
    let world = |host: &Host<Zoo>| host.session.state.game.world.clone();
    let gait = |host: &Host<Zoo>| world(host).get::<Legs>(world(host).find("hero").unwrap()).unwrap().gait.clone();
    assert!(matches!(gait(&host), Gait::Hops { .. }));
    act(&mut host, "tune/values/in-transform/hero-transform-position/line/1", json!({"set": 2.5}));
    act(&mut host, "tune/values/in-transform/hero-transform-rotation/line/1", json!({"set": 90}));
    let place = *world(&host).get::<Transform>(world(&host).find("hero").unwrap()).unwrap();
    assert!(place.position.y == 2.5 && (place.rotation.get_euler().y - 1.5708).abs() < 1e-3, "{place:?}");
    ask(&mut host, json!({"do": "open", "path": "effects/dust.toml/emitters/puff"}));
    let seen = page(&mut host);
    let line = seen.lines().find(|line| line.contains(" curve ")).unwrap_or_else(|| panic!("{seen}")).to_owned();
    let numbers: Vec<f32> =
        line.split(['@', ',', ' ', 'x']).filter_map(|word| word.parse().ok()).skip_while(|n| *n < 2.).collect();
    let [x, y, w, h] = numbers[..4] else { panic!("{line}") };
    // A press beside the points makes another one.
    host.pointer(Vec2::new(x + w * 0.5, y + h * 0.2)).unwrap();
    for down in [true, false] {
        host.event(agentengine_ui::Event::Button { button: agentengine_ui::Button::Left, down }).unwrap();
    }
    let size = Spot::File("assets/effects/dust.toml".into(), "emitters/puff/size".into());
    assert_eq!(host.tune.change(&size).unwrap().now.as_array().unwrap().len(), 3);
}

/// Whoever plays and tunes at the same time has one mouse and one keyboard for both.
#[test]
fn mouse_and_keys_go_to_whom_they_are_meant_for() {
    use crate::controls::Source;
    use agentengine_platform::Input;
    let (_folder, mut host) = zoo();
    let key = |host: &mut Host<Zoo>, name: &str| {
        let Ok(Source::Key(code)) = Source::parse(name) else { panic!("{name}") };
        host.panel_window(&Input::Key { code, label: code, down: true, repeat: false })
    };
    let press = |host: &mut Host<Zoo>, at: Vec2| {
        let used = [true, false].map(|down| host.panel_window(&Input::Button { button: 0, down, at, double: false }));
        host.describe_panel(host.size, true).unwrap();
        used[0]
    };
    let wide = host.size[0] as f32;
    assert!(!key(&mut host, "w") && !press(&mut host, Vec2::new(wide - 60., 40.)) && key(&mut host, "f1"));
    host.describe_panel(host.size, true).unwrap();
    // The picture and the keys are for the game, and what is on the panel is not.
    assert!(
        !key(&mut host, "w") && !press(&mut host, Vec2::new(60., 200.)) && press(&mut host, Vec2::new(wide - 60., 80.))
    );
    // While somebody writes, all keys are letters, until Enter.
    act(&mut host, "tune/head/entities", json!("click"));
    act(&mut host, "tune/values/find/search", json!("focus"));
    assert!(host.panel.is_used() && key(&mut host, "w") && host.panel_window(&Input::Text("w".into())));
    assert!(key(&mut host, "enter"));
    host.describe_panel(host.size, true).unwrap();
    assert!(!key(&mut host, "w") && host.panel.menu.caret().is_none());
    // With F2 everything is for the panel, and Escape gives it back.
    assert!(key(&mut host, "f2") && key(&mut host, "down") && key(&mut host, "w"));
    assert!(host.panel_window(&Input::PadButton { button: 0, down: true }));
    host.describe_panel(host.size, true).unwrap();
    assert!(key(&mut host, "escape"));
    (0..2).for_each(|_| host.describe_panel(host.size, true).unwrap());
    assert!(!key(&mut host, "w") && host.panel.open);
    // Both sticks of a gamepad open and close it.
    for open in [false, true] {
        for button in [7, 8] {
            host.panel_window(&Input::PadButton { button, down: true });
        }
        assert_eq!(host.panel.open, open);
    }
    // A game can have the key for itself, or want none of this.
    host.panel.close(&host.session);
    host.session.settings.tune_key.clear();
    assert!(!key(&mut host, "f1") && !host.panel.open);
}

#[test]
fn the_panel_goes_to_what_somebody_asks_for() {
    let (_folder, mut host) = zoo();
    host.size = [640, 320];
    ask(&mut host, json!({"do": "open", "path": "effects/dust.toml/emitters/puff/color/1/1"}));
    page(&mut host);
    let puff = "tune/values/in-emitters/in-emitters-puff/in-emitters-puff-color";
    let line = format!("{puff}/assets-effects-dust.toml-emitters-puff-color-1-1");
    let [all, line] = ["tune/values", &line].map(|path| host.panel.menu.ui().unwrap().get(path).unwrap().rect);
    assert!(all.encloses(line), "{line:?} in {all:?}");
}

#[test]
fn an_entity_is_chosen_in_the_picture() {
    let (_folder, mut host) = zoo();
    ask(&mut host, json!({"do": "open"}));
    act(&mut host, "tune/head/entities", json!("click"));
    act(&mut host, "tune/values/find/pick", json!("click"));
    assert!(host.panel.view.picks);
    host.pointer(Vec2::new(100., 100.)).unwrap();
    host.event(agentengine_ui::Event::Button { button: agentengine_ui::Button::Left, down: true }).unwrap();
    host.tend();
    // Nothing of this game can be seen, and the panel says so.
    assert!(!host.panel.view.picks && call(&mut host, "ui", Value::Null).contains("no entity at this place"));
}

#[test]
fn nothing_is_cut_off_in_any_window() {
    let (folder, mut host) = zoo();
    std::fs::write(folder.path().join("dials.toml"), DIALS).unwrap();
    for size in [[1280, 720], [640, 400], [800, 1200], [2560, 1080], [3840, 2160]] {
        host.size = size;
        for path in ["", "hero/legs", "feel.toml/gravity", "effects/dust.toml/emitters/puff"] {
            let path = if path.is_empty() { Value::Null } else { path.into() };
            ask(&mut host, json!({"do": "open", "path": path}));
            page(&mut host);
            let problems = host.panel.menu.ui().unwrap().problems();
            // Left and right change a slider, so the field beside it is for the mouse and Tab.
            let real: Vec<_> = problems.iter().filter(|problem| !problem.cause.contains("arrow keys")).collect();
            assert!(real.is_empty(), "{size:?} {path}: {}", real[0]);
            host.panel.close(&host.session);
        }
        host.panel.view.kept.page = None;
    }
}

#[test]
fn a_recording_says_that_somebody_has_tuned() {
    use agentengine_remote::SimSide;
    let (_folder, mut host) = zoo();
    host.record().unwrap();
    host.step();
    assert_eq!(host.astray(), None);
    ask(&mut host, json!({"do": "set", "path": "feel.toml/gravity", "value": 30}));
    assert_eq!(host.astray().unwrap(), "tune feel.toml/gravity at tick 1");
    host.finish().unwrap();
    // What only counts here and is in no file is not in the next one either.
    host.record().unwrap();
    assert!(host.astray().unwrap().contains("is not saved"));
}

#[test]
fn a_type_of_a_table_is_told_by_its_name() {
    let (_folder, host) = zoo();
    let about = |about: &str| crate::describe::describe::<Zoo>(&host.session.state.base, about).unwrap();
    assert!(about("feel").contains("// Downwards.") && about("feel.toml") == about("Feel"));
    assert!(about("").contains("`describe feel.toml`"));
}
