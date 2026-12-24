use super::*;

/// What the scene says after the game has changed the world. It is loaded again, and has to give
/// the same state.
#[track_caller]
fn written(scenes: &Scenes, world: &World) -> Written {
    let written = scenes.to_text(world, "level").unwrap();
    if written.notes.is_empty() {
        let mut again = scenes.clone();
        let edits = Edits::new().write(&written.path, &written.text);
        again.reload(&mut empty(), &edits).unwrap_or_else(|faults| panic!("{faults:?}\n{written}"));
        same_content(&loads(&again), world, &written.text);
    }
    written
}
/// All entities by name, with their components, and names in place of handles.
fn content(world: &World) -> String {
    let mut lines = Vec::new();
    for (entity, origin) in world.all::<Origin>().filter(|(_, origin)| !origin.name.is_empty()) {
        for name in world.component_names(entity).into_iter().filter(|name| *name != "origin") {
            let mut text = world.component(entity, name).unwrap().to_save().to_string();
            for (other, _) in world.all::<Origin>() {
                text = text.replace(&format!("\"{other}\""), &format!("\"{}\"", world.label(other)));
            }
            // Keys that are entities are in the order of their ids, which can be others.
            let value: Value = text.parse().unwrap();
            if let Some(map) = value.as_object() {
                text = format!("{:?}", map.iter().collect::<BTreeMap<_, _>>());
            }
            lines.push(format!("{}/{name} = {text}", origin.name));
        }
        let parent = world.parent(entity).map(|parent| world.label(parent));
        lines.push(format!("{} in {parent:?}", origin.name));
    }
    lines.sort();
    lines.join("\n")
}

/// Compare them, and show only the lines that differ.
#[track_caller]
pub fn same_content(a: &World, b: &World, hint: &str) {
    let (a, b) = (content(a), content(b));
    let only = |a: &str, b: &str| a.lines().filter(|l| !b.lines().any(|o| o == *l)).collect::<Vec<_>>().join("\n");
    assert!(a == b, "{hint}\nonly in the first:\n{}\nonly in the second:\n{}", only(&a, &b), only(&b, &a));
}

#[test]
fn a_change_of_the_world_changes_only_its_place_in_the_text() {
    let level = r#"# The first level.
[values]
tall = 2   # Metres.

[entities.hero]     # Our hero.
prefab = "hero"
at = [1, "$tall", 3]  # At the door.
health = { most = 300 }

# They wait.
[entities.wolf]
gun = { paint = "orange", damage = 1.50, aims = ["hero"] }
hunts = "hero"
[entities.wolf.transform]
position = [4, 0, 0]
rotation = [0, 90, 0]
"#;
    let scenes = scenes(level);
    let mut world = loads(&scenes);
    // Nothing has happened, so nothing changes.
    assert_eq!(
        written(&scenes, &world),
        Written { path: "scenes/level.toml".into(), text: level.into(), notes: vec![] }
    );
    let [hero, wolf] = ["hero", "wolf"].map(|name| world.find(name).unwrap());
    world.get_mut::<Transform>(hero).unwrap().position.z = 4.5;
    world.get_mut::<Health>(hero).unwrap().now = 20;
    world.get_mut::<Gun>(wolf).unwrap().damage = 0.1;
    world.get_mut::<Transform>(wolf).unwrap().position.x = 5.;
    world.insert(wolf, Solid);
    let text = written(&scenes, &world).text;
    let expected = level
        .replace("[1, \"$tall\", 3]", "[1, 2, 4.5]")
        .replace("most = 300 ", "most = 300, now = 20 ")
        .replace("damage = 1.50", "damage = 0.1")
        .replace("[4, 0, 0]", "[5, 0, 0]")
        .replace("hunts = \"hero\"\n", "hunts = \"hero\"\nsolid = {}\n");
    assert_eq!(text, expected, "\n{text}");
}

#[test]
fn only_what_differs_from_prefabs_and_defaults_is_written() {
    let scenes = scenes("");
    let mut world = loads(&scenes);
    let hero = scenes.spawn(&mut world, "hero", "hero", Vec3::new(1., 2., 3.)).unwrap();
    let wolf = world.spawn("wolf");
    world.with(wolf, Health { now: 7, most: 100 }).with(wolf, Hunts(hero));
    let turn = agentengine_core::Quat::from_euler(Vec3::new(0., 0.5f32.to_radians(), 0.));
    world.with(wolf, Transform { rotation: turn, ..Transform::at(Vec3::new(0.1, 0., -2.)) });
    let gun = world.find("hero.gun").unwrap();
    world.get_mut::<Gun>(gun).unwrap().paint = Color::html("#ff8000");
    world.get_mut::<Gun>(gun).unwrap().aims = vec![wolf, gun];
    world.despawn(world.find("hero.gun.sight").unwrap());
    let hat = world.spawn("hat");
    world.with(hat, Gun { mode: Mode::Burst { count: 2, delay: 0.5 }, label: Some("$5".into()), ..Gun::default() });
    world.attach(hat, Some(hero)).unwrap();
    adopt(&mut world, hero, "level").unwrap();
    adopt(&mut world, wolf, "level").unwrap();
    let done = written(&scenes, &world);
    assert_eq!(done.notes, [""; 0]);
    assert_eq!(
        done.text,
        r##"[entities.hero]
prefab = "hero"
at = [1, 2, 3]

[entities.hero.parts.gun]
remove = ["parts.sight"]
gun = { paint = "#ff8000", aims = ["wolf", "gun"] }

[entities.hat]
parent = "hero"
gun = { mode = { burst = { count = 2 } }, label = "$$5" }

[entities.wolf]
at = [0.1, 0, -2]
transform = { rotation = [0, 0.5, 0] }
health = { now = 7 }
hunts = "hero"
"##,
        "\n{}",
        done.text
    );
}

#[test]
fn what_is_gone_leaves_the_file() {
    let scenes = more(&[
        ("scenes/lights.toml", "[entities.sun]\n[entities.moon]"),
        (
            "scenes/level.toml",
            r#"include = ["lights"]
[entities.hero]
prefab = "hero"
health.now = 3
# Two of them.
[entities.crate]
prefab = "box"
at = [[0, 0, 0], [1, 0, 0], [2, 0, 0]]
[entities.crate-2]
health.now = 4
[entities.post]
at = [[0, 0, 0], [1, 0, 0]]
[entities.wolf]
prefab = "hero"
"#,
        ),
    ]);
    let mut world = loads(&scenes);
    for name in ["hero.gun", "crate-2", "post-1", "post-2", "wolf", "moon"] {
        world.despawn(world.find(name).unwrap());
    }
    let crates = world.find("crate-3").unwrap();
    world.get_mut::<Transform>(crates).unwrap().position.y = 9.;
    let sun = world.find("sun").unwrap();
    world.insert(sun, Solid);
    let hero = world.find("hero").unwrap();
    world.remove::<Health>(hero);
    let done = written(&scenes, &world);
    assert_eq!(done.notes, [""; 0]);
    assert_eq!(
        done.text,
        r##"include = ["lights"]
remove = ["moon", "crate-2"]
[entities.hero]
prefab = "hero"
remove = ["parts.gun", "health"]
# Two of them.
[entities.crate]
prefab = "box"
at = [[0, 0, 0], [1, 0, 0], [2, 9, 0]]

[entities.sun]
solid = {}
"##,
        "\n{}",
        done.text
    );
}

#[test]
fn a_copy_of_a_pattern_gets_a_table_of_its_own() {
    let scenes = scenes("[entities.crate]\nprefab = \"box\"\nat = { grid = [3, 3], step = 2 }\n");
    let mut world = loads(&scenes);
    let one = world.find("crate-5").unwrap();
    world.get_mut::<Transform>(one).unwrap().position = Vec3::new(2., 0.25, 2.);
    let done = written(&scenes, &world);
    assert_eq!(
        done.text,
        r##"[entities.crate]
prefab = "box"
at = { grid = [3, 3], step = 2 }

[entities.crate-5]
at = [2, 0.25, 2]
"##,
        "\n{}",
        done.text
    );
}

#[test]
fn what_a_file_cannot_say_is_noted() {
    let scenes = scenes("[entities.wolf]\n[entities.hero]\nprefab = \"hero\"");
    let mut world = loads(&scenes);
    let [wolf, hero, gun] = ["wolf", "hero", "hero.gun"].map(|name| world.find(name).unwrap());
    let nameless = world.spawn_unnamed();
    let player = world.spawn("player");
    world.insert(wolf, Gun { owner: Some(nameless), aims: vec![player, hero], ..Gun::default() });
    world.insert(hero, Hunts(nameless));
    world.attach(gun, None).unwrap();
    let done = scenes.to_text(&world, "level").unwrap();
    assert_eq!(
        done.notes,
        [
            "wolf/gun/owner leads to an entity without a name, so it is left out",
            "hero/hunts leads to an entity without a name, so it is left out",
            "hero.gun is not attached to the entity that it belongs to, which a file cannot say"
        ]
    );
    assert_eq!(
        done.text,
        r##"needs = ["player"]
[entities.wolf]
gun = { aims = ["player", "hero"] }
[entities.hero]
prefab = "hero"
"##,
        "\n{}",
        done.text
    );
    assert!(scenes.to_text(&world, "menu").unwrap_err().cause.contains("not loaded"));
}

#[test]
fn an_entity_becomes_a_prefab() {
    let scenes = scenes("");
    let mut world = loads(&scenes);
    let hero = scenes.spawn(&mut world, "hero", "hero", Vec3::new(1., 2., 3.)).unwrap();
    world.get_mut::<Health>(hero).unwrap().now = 500;
    let hat = scenes.spawn(&mut world, "box", "hat", Vec3::UP).unwrap();
    world.attach(hat, Some(hero)).unwrap();
    // A new one, based on the old one.
    let done = scenes.to_prefab(&world, hero, "boss").unwrap();
    assert_eq!((done.path.as_str(), done.notes.len()), ("prefabs/boss.toml", 0));
    assert_eq!(
        done.text,
        r##"extends = "hero"
health = { now = 500 }

[parts.hat]
prefab = "box"
at = [0, 1, 0]
"##,
        "\n{}",
        done.text
    );
    // The old one, with its text.
    let done = scenes.to_prefab(&world, hero, "hero").unwrap();
    assert_eq!(
        done.text,
        r##"
health = { now = 500 }
[transform]
position = [0, 1, 0]
[parts.gun]
prefab = "gun"
at = [0.5, 0, 0]
gun = { owner = ".." }

[parts.hat]
prefab = "box"
at = [0, 1, 0]
"##,
        "\n{}",
        done.text
    );
    // Without a prefab.
    let done = scenes.to_prefab(&world, hat, "gun").unwrap_err();
    assert!(done.cause.contains("not made from it"), "{done}");
    let rock = world.spawn("rock");
    world.with(rock, Transform::at(Vec3::UP)).with(rock, Gun { owner: Some(rock), ..Gun::default() });
    let done = scenes.to_prefab(&world, rock, "rock").unwrap();
    assert_eq!(
        done.text,
        r##"transform = {}
gun = { owner = "." }
"##,
        "\n{}",
        done.text
    );
}
