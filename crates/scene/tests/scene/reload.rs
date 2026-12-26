use super::*;

fn level(text: &str) -> Edits {
    Edits::new().write("scenes/level.toml", text)
}
fn lines(changes: &[Change]) -> Vec<String> {
    changes.iter().map(Change::to_string).collect()
}

#[test]
fn only_what_the_file_has_changed_is_applied() {
    let mut scenes = scenes("[entities.hero]\nprefab = \"hero\"\nat = [1, 0, 0]\n[entities.wolf]\nhealth.now = 5");
    let mut world = loads(&scenes);
    let hero = world.find("hero").unwrap();
    // The game goes on: the hero moves and is hurt.
    world.get_mut::<Transform>(hero).unwrap().position = Vec3::new(50., 0., 0.);
    world.get_mut::<Health>(hero).unwrap().now = 1;
    let text = "[entities.hero]\nprefab = \"hero\"\nat = [1, 0, 0]\nhealth.most = 200\nparts.gun.gun.damage = 7\n[entities.wolf]\nhealth.now = 5\nsolid = {}";
    let changes = scenes.reload(&mut world, &level(text)).unwrap();
    assert_eq!(
        lines(&changes),
        ["~ hero/health/most: 100 -> 200", "~ hero.gun/gun/damage: 5.0 -> 7.0", "+ wolf/solid = {}"]
    );
    assert_eq!(get::<Health>(&world, "hero"), Health { now: 1, most: 200 });
    assert_eq!(place(&world, "hero"), [50., 0., 0.]);
    // What the file sets again wins over the game.
    let changes = scenes.reload(&mut world, &level(&text.replace("[1, 0, 0]", "[1, 0, 9]"))).unwrap();
    assert_eq!((changes.len(), place(&world, "hero")), (1, [1., 0., 9.]));
    assert_eq!(world.find("hero"), Some(hero));
    // A comment is no change, and then the state is untouched.
    let before = state_hash(&world);
    let changes = scenes.reload(&mut world, &level(&format!("# Mine.\n{}", text.replace("[1, 0, 0]", "[1.0, 0, 9]"))));
    assert_eq!((changes, state_hash(&world)), (Ok(Vec::new()), before));
}

#[test]
fn new_entities_appear_and_removed_ones_go() {
    let mut scenes = scenes("");
    let mut world = loads(&scenes);
    assert!(names(&world).is_empty());
    let text = "[entities.hero]\nprefab = \"hero\"\nhunts = \"wolf\"\n[entities.wolf]\nparent = \"hero\"";
    let changes = scenes.reload(&mut world, &level(text)).unwrap();
    assert_eq!(lines(&changes)[0], "+ hero = \"hero at [0, 1, 0]\"");
    assert_eq!(names(&world), "hero hero.gun hero.gun.sight wolf");
    let find = |world: &World, name: &str| world.find(name).unwrap();
    assert_eq!(get::<Hunts>(&world, "hero").0, find(&world, "wolf"));
    assert_eq!(world.parent(find(&world, "wolf")), world.find("hero"));

    // The game has killed one. It does not come back, and nothing fails that names it.
    world.despawn(find(&world, "wolf"));
    let text = "[entities.hero]\nprefab = \"hero\"\nhunts = \"wolf\"\nlikes = { wolf = 1 }\n[entities.wolf]\nhealth.now = 3\n[entities.fox]\nhunts = \"wolf\"";
    let changes = scenes.reload(&mut world, &level(text)).unwrap();
    assert_eq!(names(&world), "hero hero.gun hero.gun.sight fox");
    assert_eq!(changes.len(), 2, "{changes:?}");
    assert!(!world.contains(get::<Hunts>(&world, "fox").0));

    let changes = scenes.reload(&mut world, &level("[entities.fox]")).unwrap();
    assert_eq!(lines(&changes), ["- hero", "- fox/hunts"]);
    assert_eq!(names(&world), "fox");
}

#[test]
fn a_file_that_a_star_finds_comes_and_goes() {
    let mut scenes = scenes("include = \"props/*\"\n[entities.wolf]\nhealth.now = 5");
    let mut world = loads(&scenes);
    let wolf = world.find("wolf").unwrap();
    world.get_mut::<Health>(wolf).unwrap().now = 1;
    let new = Edits::new().write("scenes/props/crates.toml", "[entities.crate]\nprefab = \"box\"\nat = [1, 0, 0]");
    assert_eq!(lines(&scenes.reload(&mut world, &new).unwrap()), ["+ crate = \"box at [1, 0, 0]\""]);
    assert_eq!(names(&world), "wolf crate");
    let changed = Edits::new().write("scenes/props/crates.toml", "[entities.crate]\nprefab = \"box\"\nat = [2, 0, 0]");
    assert_eq!(scenes.reload(&mut world, &changed).unwrap().len(), 1);
    // The last one of the folder can go too, and what lives goes on.
    let gone = Edits::new().delete("scenes/props/crates.toml");
    assert_eq!(lines(&scenes.reload(&mut world, &gone).unwrap()), ["- crate"]);
    assert_eq!((names(&world).as_str(), get::<Health>(&world, "wolf").now), ("wolf", 1));
    // A name that another file has is a mistake, and nothing of the new file is taken.
    let twice = Edits::new().write("scenes/props/more.toml", "[entities.tree]\n[entities.bush]");
    scenes.reload(&mut world, &twice).unwrap();
    let twice = Edits::new().write("scenes/props/even.toml", "[entities.tree]\n[entities.hut]");
    let faults = scenes.reload(&mut world, &twice).unwrap_err();
    assert!(faults[0].to_string().contains("`tree` is in scenes/props/even.toml too"), "{faults:?}");
    assert_eq!(names(&world), "wolf tree bush");
}

#[test]
fn children_stay_when_the_file_takes_them_away_from_a_parent_that_goes() {
    let mut scenes = scenes("[entities.ship]\n[entities.me]\nparent = \"ship\"\n[entities.hat]\nparent = \"me\"");
    let mut world = loads(&scenes);
    let (me, hat) = (world.find("me"), world.find("hat"));
    world.insert(me.unwrap(), Health { now: 7, most: 9 });
    let edits = level("[entities.me]\n[entities.hat]\nparent = \"me\"");
    let changes = scenes.reload(&mut world, &edits).unwrap();
    assert_eq!(lines(&changes), ["- ship", "- me/parent"]);
    assert_eq!((world.find("me"), world.find("hat"), world.parent(hat.unwrap())), (me, hat, me));
    assert_eq!(get::<Health>(&world, "me").now, 7);
}

#[test]
fn a_map_of_entities_is_changed_too() {
    let level = |likes: &str| format!("[entities.wolf]\nlikes = {{ {likes} }}\n[entities.hero]\n[entities.sheep]");
    let mut scenes = scenes(&level("hero = 1, sheep = 2"));
    let mut world = loads(&scenes);
    let [hero, sheep, wolf] = ["hero", "sheep", "wolf"].map(|name| world.find(name).unwrap());
    // The game has added one.
    world.get_mut::<Likes>(wolf).unwrap().0.insert(wolf, 9);
    let edits = self::level(&level("hero = 5, sheep = 2"));
    assert_eq!(lines(&scenes.reload(&mut world, &edits).unwrap()), ["~ wolf/likes/hero: 1 -> 5"]);
    assert_eq!(get::<Likes>(&world, "wolf").0, [(hero, 5), (sheep, 2), (wolf, 9)].into());
    let edits = self::level(&level("sheep = 2"));
    assert_eq!(lines(&scenes.reload(&mut world, &edits).unwrap()), ["- wolf/likes/hero"]);
    assert_eq!(get::<Likes>(&world, "wolf").0, [(sheep, 2), (wolf, 9)].into());
}

#[test]
fn with_a_mistake_everything_stays() {
    let text = "[entities.hero]\nprefab = \"hero\"";
    let mut scenes = scenes(text);
    let mut world = loads(&scenes);
    let (before, hash) = (state_hash(&world), scenes.hash());
    let edits = level("[entities.hero]\nprefab = \"hero\"\nhealth.now = 3\n[entities.new]")
        .write("prefabs/gun.toml", "gun.damag = 1");
    let faults = scenes.reload(&mut world, &edits).unwrap_err();
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert_eq!((faults[0].file.as_str(), faults[0].line), ("prefabs/gun.toml", 1));
    assert_eq!((state_hash(&world), scenes.hash(), scenes.text("scenes/level.toml")), (before, hash, Some(text)));
    // A prefab that is still in use cannot go.
    let faults = scenes.reload(&mut world, &Edits::new().delete("prefabs/hero.toml")).unwrap_err();
    assert_eq!((faults[0].file.as_str(), faults[0].line), ("scenes/level.toml", 2));
}

#[test]
fn a_prefab_changes_everything_made_from_it() {
    let mut scenes = scenes(
        "[entities.crate]\nprefab = \"box\"\nat = { grid = [10, 10] }\n[entities.hero]\nprefab = \"hero\"\nparts.gun.gun.damage = 9",
    );
    let mut world = loads(&scenes);
    let spawned = scenes.spawn(&mut world, "hero", "", Vec3::new(9., 9., 9.)).unwrap();
    let edits = Edits::new()
        .write("prefabs/box.toml", "[solid]\n[health]\nnow = 3")
        .write("prefabs/gun.toml", "gun = { damage = 6, paint = \"blue\" }")
        .write("prefabs/hero.toml", format!("{HERO}\n[parts.hat]\nprefab = \"box\"\nat = [0, 1, 0]"));
    let changes = scenes.reload(&mut world, &edits).unwrap();
    let text = summary(&changes);
    assert!(text.contains("+ crate-1/health = {\"now\":3,\"most\":100}, and the same for 99 more"), "{text}");
    // The scene says another damage for one of them.
    let guns: Vec<_> = world.all::<Gun>().map(|(_, gun)| (gun.damage, gun.paint.b)).collect();
    assert_eq!(guns, [(9., 1.), (6., 1.)]);
    assert!(world.find("hero.gun.sight").is_none());
    assert_eq!(world.children(spawned).len(), 2);
    assert_eq!(world.get::<Transform>(spawned).unwrap().position, Vec3::new(9., 9., 9.));
}

#[test]
fn a_saved_world_can_be_reloaded_too() {
    let text = "[entities.hero]\nprefab = \"hero\"\n[entities.wolf]\nhunts = \"hero\"";
    let mut scenes = scenes(text);
    let world = loads(&scenes);
    let reader = Reader::tolerant().give(std::sync::Arc::new(types()));
    let mut world: World = load_with(&save(&world), reader).unwrap().0;
    let changes = scenes.reload(&mut world, &level(&text.replace("hunts", "health.now = 4\nhunts"))).unwrap();
    assert_eq!(lines(&changes), ["+ wolf/health = {\"now\":4,\"most\":100}"]);
    // A reference to another entity.
    let changes = scenes.reload(&mut world, &level(&format!("{text}.gun\"").replace("\"hero\".gun", "\"hero.gun")));
    assert_eq!(lines(&changes.unwrap()), ["- wolf/health", "~ wolf/hunts: \"hero\" -> \"hero.gun\""]);
    assert_eq!(Some(get::<Hunts>(&world, "wolf").0), world.find("hero.gun"));
}

#[test]
fn parts_that_the_game_has_changed_in_kind_are_set_as_a_whole() {
    let gun = |mode: &str| format!("[entities.gun]\ngun = {{ damage = 1, mode = {mode}, ammo = {{ a = 1, b = 2 }} }}");
    let mut scenes = scenes(&gun("{ burst = { count = 2 } }"));
    let mut world = loads(&scenes);
    let id = world.find("gun").unwrap();
    let mut now = get::<Gun>(&world, "gun");
    (now.mode, now.damage, now.ammo) = (Mode::Single, 8., [("a".to_owned(), 0)].into());
    world.insert(id, now);
    scenes.reload(&mut world, &level(&gun("{ burst = { count = 3 } }").replace("b = 2", "c = 3"))).unwrap();
    let now = get::<Gun>(&world, "gun");
    assert_eq!((now.mode, now.damage), (Mode::Burst { count: 3, delay: 0.5 }, 8.));
    assert_eq!(now.ammo, [("a".to_owned(), 0), ("c".to_owned(), 3)].into());
}

#[test]
fn two_scenes_and_parents() {
    let mut scenes = more(&[
        ("scenes/level.toml", "[entities.ship]\n[entities.car]\n[entities.me]\nparent = \"ship\""),
        ("scenes/hud.toml", "[entities.me]"),
    ]);
    let mut world = loads(&scenes);
    scenes.load(&mut world, "hud").unwrap();
    let edits = level("[entities.ship]\n[entities.car]\n[entities.me]\nparent = \"car\"")
        .write("scenes/hud.toml", "[entities.me]\nneeds = 1")
        .write("scenes/hud.toml", "[entities.me]\nsolid = {}\n[entities.car]");
    let changes = scenes.reload(&mut world, &edits).unwrap();
    assert_eq!(world.parent(world.find("me").unwrap()), world.find("car"));
    assert_eq!(lines(&changes), ["~ me/parent: \"ship\" -> \"car\"", "+ car-2 = \"\"", "+ me-2/solid = {}"]);
}
