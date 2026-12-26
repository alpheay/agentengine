use super::*;

#[test]
fn a_scene_becomes_entities_in_the_order_of_the_file() {
    let world = load(
        r#"
        [entities.zoo]
        health = { now = 5, most = 7 }
        [entities.hero]
        prefab = "hero"
        at = [1, 2, 3]
        [entities.alone]
        "#,
    );
    assert_eq!(names(&world), "zoo hero hero.gun hero.gun.sight alone");
    assert_eq!(get::<Health>(&world, "zoo"), Health { now: 5, most: 7 });
    // The prefab gives what the scene does not say.
    assert_eq!(get::<Health>(&world, "hero"), Health { now: 80, most: 100 });
    assert_eq!(place(&world, "hero"), [1., 2., 3.]);
    let [hero, gun, sight] = ["hero", "hero.gun", "hero.gun.sight"].map(|name| world.find(name).unwrap());
    assert_eq!((world.parent(sight), world.parent(gun), world.parent(hero)), (Some(gun), Some(hero), None));
    assert_eq!(get::<Gun>(&world, "hero.gun").owner, Some(hero));
    let origin = get::<Origin>(&world, "hero.gun");
    assert_eq!((origin.file.as_str(), origin.name.as_str()), ("scenes/level.toml", "hero.gun"));
    assert_eq!(origin.prefab.as_deref(), Some("gun"));
}

#[test]
fn one_field_deep_inside_can_be_changed() {
    let world = load(
        r#"
        [entities.hero]
        prefab = "hero"
        parts.gun.gun.damage = 9
        parts.gun.parts.sight.solid = {}
        parts.gun.parts.lamp = { transform = { position = [0, 2, 0] } }
        [entities.other]
        prefab = "hero"
        "#,
    );
    let (changed, other) = (get::<Gun>(&world, "hero.gun"), get::<Gun>(&world, "other.gun"));
    assert_eq!((changed.damage, changed.paint), (9., Color::rgb(1., 0., 0.)));
    assert_eq!((other.damage, other.owner), (5., world.find("other")));
    assert_eq!(changed.owner, world.find("hero"));
    assert!(world.has::<Solid>(world.find("hero.gun.sight").unwrap()));
    assert_eq!(world.global(world.find("hero.gun.lamp").unwrap()).origin, Vec3::new(0.5, 3., 0.));
}

#[test]
fn a_prefab_can_extend_another() {
    let scenes = more(&[
        (
            "prefabs/boss.toml",
            "extends = \"hero\"\nremove = [\"parts.gun.parts.sight\"]\nhealth.most = 900\nparts.gun.gun.damage = 50",
        ),
        ("scenes/level.toml", "[entities.boss]\nprefab = \"boss\"\nhealth.now = 900"),
    ]);
    let world = loads(&scenes);
    assert_eq!(names(&world), "boss boss.gun");
    assert_eq!(get::<Health>(&world, "boss"), Health { now: 900, most: 900 });
    assert_eq!(get::<Gun>(&world, "boss.gun").damage, 50.);
    assert_eq!(get::<Origin>(&world, "boss").prefab.as_deref(), Some("boss"));
}

#[test]
fn names_lead_to_entities_from_the_inside_out_and_forward() {
    let world = load(
        r#"
        [entities.wolf]
        hunts = "sheep"
        likes = { sheep = 3, "hero.gun" = -1 }
        [entities.gun]
        gun = { owner = "hero", aims = ["wolf", "hero.gun"], mode = { guards = "sheep" } }
        [entities.hero]
        prefab = "hero"
        gun = { owner = "gun", aims = ["/gun", "."] }
        [entities.sheep]
        parent = "wolf"
        "#,
    );
    let find = |name: &str| world.find(name).unwrap();
    assert_eq!(get::<Hunts>(&world, "wolf"), Hunts(find("sheep")));
    assert_eq!(get::<Likes>(&world, "wolf").0, [(find("sheep"), 3), (find("hero.gun"), -1)].into());
    let gun = get::<Gun>(&world, "gun");
    assert_eq!((gun.owner, gun.mode), (Some(find("hero")), Mode::Guards(find("sheep"))));
    assert_eq!(gun.aims, [find("wolf"), find("hero.gun")]);
    // Its own gun comes before the one of the scene.
    let hero = get::<Gun>(&world, "hero");
    assert_eq!((hero.owner, hero.aims), (Some(find("hero.gun")), vec![find("gun"), find("hero")]));
    assert_eq!(world.parent(find("sheep")), Some(find("wolf")));
}

#[test]
fn at_makes_copies_that_can_be_changed_one_by_one() {
    let world = load(
        r#"
        remove = ["crate-3"]
        [entities.crate]
        prefab = "box"
        at = { grid = [2, 2], step = 2, from = [0, 0.5, 0] }
        parts.lid.gun = { owner = ".." }
        [entities.crate-2]
        health.now = 1
        [entities.post]
        at = [[1, 0, 0], [2, 0, 0]]
        "#,
    );
    assert_eq!(names(&world), "crate-1 crate-1.lid crate-2 crate-2.lid crate-4 crate-4.lid post-1 post-2");
    assert_eq!((place(&world, "crate-2"), place(&world, "crate-4")), ([2., 0.5, 0.], [2., 0.5, 2.]));
    assert!(!world.has::<Health>(world.find("crate-1").unwrap()));
    assert_eq!(get::<Health>(&world, "crate-2").now, 1);
    assert_eq!(get::<Gun>(&world, "crate-4.lid").owner, world.find("crate-4"));
    assert_eq!(place(&world, "post-2"), [2., 0., 0.]);
}

#[test]
fn a_name_without_a_number_means_all_of_a_list() {
    let gate =
        "[parts.bar]\nhealth = { now = 1, most = 2 }\nparts.lid.gun = {}\nat = [[0, 0, 0], [1, 0, 0], [2, 0, 0]]";
    let red =
        "extends = \"gate\"\nparts.bar-2.health.now = 9\nparts.bar.health.now = 7\nparts.bar.parts.lid.gun.damage = 3";
    let level = "[entities.gate]\nprefab = \"red\"\nparts.bar.health.most = 50";
    let scenes = more(&[("prefabs/gate.toml", gate), ("prefabs/red.toml", red), ("scenes/level.toml", level)]);
    let mut world = loads(&scenes);
    assert_eq!(names(&world), "gate gate.bar-1 gate.bar-1.lid gate.bar-2 gate.bar-2.lid gate.bar-3 gate.bar-3.lid");
    // One of them can still differ, wherever that stands in the file.
    let health = |world: &World, name: &str| (get::<Health>(world, name).now, get::<Health>(world, name).most);
    assert_eq!(
        ["gate.bar-1", "gate.bar-2", "gate.bar-3"].map(|name| health(&world, name)),
        [(7, 50), (9, 50), (7, 50)]
    );
    assert_eq!(get::<Gun>(&world, "gate.bar-3.lid").damage, 3.);
    let from = |path: &str| scenes.where_from(&world, path).unwrap().to_string();
    assert!(from("gate.bar-3/health/now").contains("red.toml:3"), "{}", from("gate.bar-3/health/now"));
    assert!(from("gate.bar-2/health/now").contains("red.toml:2"), "{}", from("gate.bar-2/health/now"));

    // The program says it in the same way, and takes them away in the same way.
    let changes = json!({"remove": ["parts.bar-1"], "parts": {"bar": {"health": {"now": 4}}}});
    scenes.spawn(&mut world, "red", "other", changes).unwrap();
    assert!(world.find("other.bar-1").is_none());
    assert_eq!((health(&world, "other.bar-2").0, health(&world, "other.bar-3").0), (4, 4));
    scenes.spawn(&mut world, "red", "bare", json!({"remove": ["parts.bar"]})).unwrap();
    assert!(world.find("bare.bar-3").is_none() && world.find("bare").is_some());

    // What has something of its own is a new part, and `check` says so.
    let level = "[entities.gate]\nprefab = \"gate\"\nparts.bar.solid = {}";
    let scenes = more(&[("prefabs/gate.toml", gate), ("scenes/level.toml", level)]);
    assert!(loads(&scenes).find("gate.bar").is_some());
    let told = told(&scenes, true);
    assert!(told.contains("`gate.bar` is a new one beside `gate.bar-1`"), "{told}");
}

#[test]
fn remove_and_values_and_flat_places() {
    let scenes = more(&[
        ("values.toml", "tall = 3\nspot = [4, 5]"),
        (
            "prefabs/target.toml",
            "[gun]\nlabel = \"$$x\"\nammo = { small = 1, big = 2 }\nmode = { burst = { count = 3 } }",
        ),
        (
            "scenes/level.toml",
            r#"
            values = { few = 2 }
            [entities.a]
            prefab = "target"
            remove = ["gun.label", "gun.ammo.big"]
            health = { now = "$few", most = "$tall" }
            [entities.b]
            prefab = "target"
            remove = "gun"
            gun.damage = 1
            transform2 = { degrees = 90 }
            at = "$spot"
            [entities.c]
            at = "$spot"
            "#,
        ),
    ]);
    let world = loads(&scenes);
    let gun = get::<Gun>(&world, "a");
    assert_eq!((gun.label, gun.ammo), (None, [("small".to_owned(), 1)].into()));
    assert_eq!(gun.mode, Mode::Burst { count: 3, delay: 0.5 });
    assert_eq!(get::<Health>(&world, "a"), Health { now: 2, most: 3 });
    assert_eq!(get::<Gun>(&world, "b"), Gun { damage: 1., ..Gun::default() });
    let flat = get::<Transform2>(&world, "b");
    assert_eq!((flat.position.x, flat.position.y, flat.degrees), (4., 5., 90.));
    assert_eq!(get::<Transform2>(&world, "c").position.y, 5.);
}

#[test]
fn a_pattern_of_flat_things_is_flat() {
    /// Only for a flat world, as its name says.
    #[derive(Clone, Debug, PartialEq, Reflect, Component)]
    struct Lamp2 {
        #[reflect(default = 1.0)]
        energy: f32,
    }
    let scenes = more(&[
        ("prefabs/spike.toml", "[lamp2]\nenergy = 2"),
        (
            "scenes/level.toml",
            r#"
            [entities]
            spike = { prefab = "spike", at = { line = 3, from = [1, 2], step = [1, 0] } }
            row.at = { grid = [2, 2], step = 3 }
            row.parts.light.lamp2 = {}
            box = { prefab = "box", at = { line = 2, from = [1, 2], step = [1, 0] } }
            "#,
        ),
    ]);
    let mut types = types();
    types.add::<Lamp2>();
    let mut world = World::with_types(types);
    scenes.load(&mut world, "level").unwrap();
    let flat = |name: &str| get::<Transform2>(&world, name).position;
    assert_eq!((flat("spike-3").x, flat("spike-3").y), (3., 2.));
    assert_eq!((flat("row-4").x, flat("row-4").y), (3., 3.));
    assert!(!world.has::<Transform>(world.find("spike-1").unwrap()));
    // On the ground of a world with three dimensions, as ever.
    assert_eq!(place(&world, "box-2"), [2., 0., 2.]);
}

#[test]
fn a_drawn_plan_says_where_things_are() {
    const LEVEL: &str = r##"
        [values]
        plan = ["#...o#",
                "#P.o.#"]
        [entities]
        coin = { prefab = "box", at = { letter = "o", rows = "$plan", center = [0, 0] } }
        me = { at = { letter = "P", rows = "$plan", center = [0, 0] } }
        eye = { parent = "me" }
    "##;
    let mut scenes = more(&[("scenes/level.toml", LEVEL)]);
    let mut world = loads(&scenes);
    // What is drawn once has its plain name, so that others can speak of it.
    assert_eq!(names(&world), "coin-1 coin-2 me eye");
    assert_eq!((place(&world, "coin-1"), place(&world, "coin-2")), ([1.5, 0., -0.5], [0.5, 0., 0.5]));
    assert_eq!(place(&world, "me"), [-1.5, 0., 0.5]);
    assert_eq!(scenes.to_text(&world, "level").unwrap().text, LEVEL);
    // Drawn elsewhere it moves, and one more is one more.
    let text = LEVEL.replace("#P.o.#", "#.Po.o");
    let changes = scenes.reload(&mut world, &Edits::new().write("scenes/level.toml", text)).unwrap();
    assert!(!changes.is_empty());
    assert_eq!((place(&world, "me"), place(&world, "coin-3")), ([-0.5, 0., 0.5], [2.5, 0., 0.5]));
}

#[test]
fn a_scene_includes_others_and_changes_them() {
    let scenes = more(&[
        ("scenes/lights.toml", "[entities.sun]\nhealth.now = 1\n[entities.lamp]\nat = [[0, 0, 0], [1, 0, 0]]"),
        ("scenes/deep/ground.toml", "include = \"lights\"\n[entities.floor.solid]"),
        (
            "scenes/level.toml",
            "include = [\"lights\", \"deep/ground\"]\nremove = [\"lamp-1\"]\n[entities.sun]\nhealth.now = 7\n[entities.me]",
        ),
    ]);
    let world = loads(&scenes);
    assert_eq!(names(&world), "sun lamp-2 floor me");
    assert_eq!(get::<Health>(&world, "sun").now, 7);
    // One load is one group, whatever the files.
    assert_eq!(get::<Origin>(&world, "floor").file, "scenes/level.toml");
}

#[test]
fn a_star_includes_a_folder_in_the_order_of_the_names() {
    let scenes = more(&[
        ("scenes/base.toml", "[entities.ship]"),
        ("scenes/props/b.toml", "include = \"base\"\n[entities.b]\nparent = \"ship\""),
        ("scenes/props/a.toml", "needs = [\"ship\"]\n[entities.a]\nparent = \"ship\""),
        ("scenes/props/a-2.toml", "[entities.a-2]"),
        ("scenes/props/deep/c.toml", "[entities.c]"),
        // It is one of those that it asks for.
        ("scenes/props/all.toml", "include = \"props/*\"\n[entities.last]\n[entities.a]\nhealth.now = 7"),
        ("scenes/level.toml", "include = [\"base\", \"props/b\", \"props/a*\", \"*/deep/*\"]"),
    ]);
    let world = loads(&scenes);
    // Each is there once, also if it is meant twice. `a-2.toml` comes before `a.toml` in the folder.
    assert_eq!(names(&world), "ship b a a-2 last c");
    assert_eq!(get::<Health>(&world, "a").now, 7);
    let included: Vec<&str> = scenes.included().into_iter().collect();
    assert_eq!(included, ["base", "props/a", "props/a-2", "props/all", "props/b", "props/deep/c"]);
    // What `a` needs is in another file of the same scene. Alone it lacks that.
    let fault = scenes.load(&mut empty(), "props/a").unwrap_err().to_string();
    assert!(fault.contains("it needs an entity `ship`"), "{fault}");
    let source = scenes.where_from(&world, "a/health/now").unwrap();
    assert_eq!(source.lines[0].0, "scenes/props/all.toml");
}

#[test]
fn scenes_come_and_go_on_top_of_each_other() {
    let scenes = more(&[
        ("scenes/level.toml", "[entities.hero]\nprefab = \"hero\"\n[entities.wall.solid]"),
        ("scenes/menu.toml", "needs = [\"hero\"]\n[entities.wall]\nhunts = \"hero\"\nparent = \"hero\""),
    ]);
    let mut world = empty();
    let fault = scenes.load(&mut world, "menu").unwrap_err().to_string();
    assert!(fault.contains("needs an entity `hero`") && world.is_empty(), "{fault}");
    let level = scenes.load(&mut world, "level").unwrap();
    let hero = world.find("hero").unwrap();
    assert_eq!(level.entities[0], hero);
    let menu = scenes.load(&mut world, "menu").unwrap();
    assert_eq!(menu.renamed, [("wall".to_owned(), "wall-2".to_owned())]);
    assert_eq!(get::<Hunts>(&world, "wall-2").0, hero);
    assert_eq!(world.parent(menu.entities[0]), Some(hero));
    let known: Vec<String> = loaded(&world).into_iter().map(|(name, _)| name).collect();
    assert_eq!(known, ["level", "menu"]);
    let before = world.len();
    assert_eq!((unload(&mut world, "menu"), unload(&mut world, "menu")), (1, 0));
    assert_eq!((world.len(), names(&world).as_str()), (before - 2, "hero hero.gun hero.gun.sight wall"));
    assert_eq!(unload(&mut world, "level"), 1);
    assert!(world.is_empty());
}

#[test]
fn prefabs_are_spawned_with_changes() {
    let scenes = scenes("");
    let mut world = empty();
    let hero = scenes.spawn(&mut world, "hero", "hero", Vec3::new(1., 0., 0.)).unwrap();
    assert_eq!((world.name(hero), place(&world, "hero")), (Some("hero"), [1., 0., 0.]));
    let table = json!({"at": [5, 0, 0], "health": {"now": 3}, "remove": ["parts.gun.parts.sight"],
        "parts": {"gun": {"gun": {"damage": 1, "aims": ["."]}}}});
    let second = scenes.spawn(&mut world, "hero", "hero", &table).unwrap();
    assert_eq!(names(&world), "hero hero.gun hero.gun.sight hero-2 hero-2.gun");
    let gun = get::<Gun>(&world, "hero-2.gun");
    assert_eq!((gun.owner, gun.aims), (Some(second), vec![world.find("hero-2.gun").unwrap()]));
    assert_eq!((get::<Health>(&world, "hero-2").now, place(&world, "hero-2")), (3, [5., 0., 0.]));
    // Many small things need no names.
    let bullet = scenes.spawn(&mut world, "box", "", json!({"parent": "hero"})).unwrap();
    assert_eq!((world.name(bullet), world.parent(bullet)), (None, Some(hero)));
    assert_eq!(get::<Origin>(&world, "hero-2.gun").group, second);

    let before = state_hash(&world);
    let fault = scenes.spawn(&mut world, "hero", "", json!({"helth": {}, "health": {"now": "x"}})).unwrap_err();
    let text = fault.to_string();
    assert!(text.contains("did you mean `health`") && text.contains("health/now: expected"), "{text}");
    let fault = scenes.spawn(&mut world, "heros", "", ()).unwrap_err().to_string();
    assert!(fault.contains("did you mean `hero`"), "{fault}");
    assert_eq!(state_hash(&world), before);
}

#[test]
fn the_same_files_and_calls_give_the_same_world() {
    let level = "[entities.hero]\nprefab = \"hero\"\n[entities.box]\nprefab = \"box\"\nat = { scatter = 50, size = [90, 90], turn = true }";
    let run = || {
        let scenes = scenes(level);
        let mut world = loads(&scenes);
        for i in 0..20 {
            let bullet = scenes.spawn(&mut world, "gun", "", Vec3::new(i as f32, 0., 0.)).unwrap();
            if i % 3 == 0 {
                world.despawn(bullet);
            }
        }
        (state_hash(&world), scenes.hash())
    };
    assert_eq!(run(), run());
    // Only what a file means counts for its hash.
    let (a, b, c) = (scenes("floor = 1 # Low."), scenes("# High.\nfloor = 1.0"), scenes("floor = 2"));
    assert!(a.hash() == b.hash() && a.hash() != c.hash());
}

#[test]
fn a_folder_is_read_and_its_changes_are_found() {
    let folder = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    assert!(Scenes::open(folder.path().join("none")).is_err_and(|fault| !fault.fix.is_empty()));
    write("scenes/level.toml", "[entities.a]\nprefab = \"small/box\"");
    write("prefabs/small/box.toml", BOX);
    write("prefabs/readme.md", "not a prefab");
    let mut scenes = Scenes::open(folder.path()).unwrap();
    assert_eq!((told(&scenes, false), told(&scenes, true)), Default::default());
    assert_eq!(
        (scenes.scenes().collect::<Vec<_>>(), scenes.prefabs().collect::<Vec<_>>()),
        (vec!["level"], vec!["small/box"])
    );
    let mut world = loads(&scenes);
    assert!(scenes.edits().unwrap().is_empty());
    write("scenes/level.toml", "[entities.b]\nprefab = \"small/box\"");
    write("scenes/new.toml", "");
    std::fs::remove_file(folder.path().join("prefabs/readme.md")).unwrap();
    let edits = scenes.edits().unwrap();
    assert_eq!(edits.paths().collect::<Vec<_>>(), ["scenes/level.toml", "scenes/new.toml"]);
    scenes.reload(&mut world, &edits).unwrap();
    assert_eq!(names(&world), "b");
    assert!(scenes.edits().unwrap().is_empty());
}
