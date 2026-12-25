use super::*;

const LEVEL: &str = r##"# The first level.
[values]
tall = 2   # Metres.
[entities.hero]     # Our hero.
prefab = "hero"
at = [1, "$tall", 3]  # At the door.
health = { most = 300 }  # Strong.

# They wait.
[entities.wolf]
prefab = "wolf"
at = [[1, 0, 0], [2, 0, 0], [3, 0, 0]]
health.now = 5 # Hungry.

[entities.alpha]
prefab = "wolf"
gun = { damage = "$strong" }
"##;
const WOLF: &str = r##"# Bites.
health = { now = 9, most = 10 }   # Not much.
[gun]
paint = "#ff8800"  # Rust.
damage = 1.5
[parts.tail]
gun = {}
[parts.tail.transform]
position = [0, 0, 1]
"##;

fn files() -> Scenes {
    Scenes::from_texts([
        ("scenes/level.toml", LEVEL),
        ("scenes/other.toml", "[entities.wolf]\nprefab = \"wolf\"\n"),
        ("prefabs/hero.toml", HERO),
        ("prefabs/gun.toml", GUN),
        ("prefabs/wolf.toml", WOLF),
        ("values.toml", "# For all.\nstrong = 8  # Ouch.\n"),
    ])
}

/// The lines that are other ones after it, and the number that was told.
#[track_caller]
fn put(scenes: &Scenes, home: &Home, inside: &str, value: Value) -> (Vec<String>, u32) {
    let old = scenes.text(&home.file).unwrap().to_owned();
    let (new, put) = scenes.put(&types(), home, inside, &value).unwrap_or_else(|fault| panic!("{fault}"));
    assert!(new.check(&types()).iter().all(is_warning), "{:?}\n{}", new.check(&types()), put.written);
    let text = &put.written.text;
    if put.line > 0 {
        assert_eq!(text.lines().nth(put.line as usize - 1).unwrap().trim(), put.now, "{text}");
    }
    let gone = old.lines().filter(|line| !text.lines().any(|new| new == *line));
    assert!(gone.count() <= 1, "more than one line has changed:\n{text}");
    (text.lines().filter(|line| !old.lines().any(|old| old == *line)).map(str::to_owned).collect(), put.line)
}

#[test]
fn a_value_goes_where_it_comes_from() {
    let (scenes, world) = (files(), loads(&files()));
    for (path, value, places, lines, at) in [
        // The scene has said it for this one.
        ("hero/health/most", json!(250), &["only `hero`"][..], "health = { most = 250 }  # Strong.", 7),
        // Only the prefab says it, which nobody else uses.
        ("hero/health/now", json!(70), &["every `hero`", "only `hero`"], "health = { now = 70 }", 2),
        (
            "wolf-2/health/most",
            json!(12),
            &["every `wolf`", "all copies of `wolf`", "only `wolf-2`"],
            "health = { now = 9, most = 12 }   # Not much.",
            2,
        ),
        ("wolf-2/health/now", json!(6), &["all copies of `wolf`", "only `wolf-2`"], "health.now = 6 # Hungry.", 13),
        (
            "wolf-1/gun/paint",
            json!([0., 1., 0., 1.]),
            &["every `wolf`", "all copies of `wolf`", "only `wolf-1`"],
            "paint = \"#00ff00\"  # Rust.",
            4,
        ),
        ("alpha/gun/damage", json!(9.5), &["whatever uses `$strong`", "only `alpha`"], "strong = 9.5  # Ouch.", 2),
        // Its place belongs to one alone, also in a list.
        (
            "wolf-2/transform/position",
            json!([2, 0, 7.5]),
            &["only `wolf-2`"],
            "at = [[1, 0, 0], [2, 0, 7.5], [3, 0, 0]]",
            12,
        ),
        ("hero/transform/position/x", json!(4), &["only `hero`"], "at = [4, 2, 3]  # At the door.", 6),
        (
            "wolf-3.tail/transform/position/z",
            json!(2),
            &["`tail` of every `wolf`", "only `wolf-3.tail`"],
            "position = [0, 0, 2]",
            9,
        ),
    ] {
        let homes = scenes.homes(&world, path).unwrap_or_else(|fault| panic!("{fault}"));
        let said: Vec<String> = homes.iter().map(Home::to_string).collect();
        assert_eq!(said, places, "{path}");
        let (_, inside) = path.split_once('/').unwrap();
        assert_eq!(put(&scenes, &homes[0], inside, value), (vec![lines.to_owned()], at), "{path}");
    }
    let wolf = &scenes.homes(&world, "wolf-2/health/most").unwrap()[0];
    let all = ["wolf-1", "wolf-2", "wolf-3", "alpha"];
    assert_eq!((wolf.entities.iter().filter(|name| all.contains(&name.as_str())).count(), wolf.files), (4, 2));
}

/// The table of an extended prefab that speaks of all of its list.
#[test]
fn a_value_of_a_whole_list_goes_where_all_of_it_are_named() {
    let scenes = Scenes::from_texts([
        ("prefabs/gate.toml", "[parts.bar]\nat = [[0, 0, 0], [1, 0, 0]]\nhealth = { now = 1, most = 2 }"),
        ("prefabs/red.toml", "extends = \"gate\"\n[parts.bar.health]\nmost = 7"),
        ("scenes/level.toml", "[entities.gate]\nprefab = \"red\"\n[entities.other]\nprefab = \"gate\""),
    ]);
    let mut world = loads(&scenes);
    let homes = scenes.homes(&world, "gate.bar-2/health/most").unwrap();
    assert_eq!(homes[0].entities, ["gate.bar-1", "gate.bar-2"]);
    assert_eq!(put(&scenes, &homes[0], "health/most", json!(8)), (vec!["most = 8".to_owned()], 3));
    // A change of the world is written beside it, for one alone.
    let bar = world.find("gate.bar-2").unwrap();
    world.get_mut::<Health>(bar).unwrap().most = 9;
    let text = scenes.to_text(&world, "level").unwrap().text;
    assert!(text.contains("bar-2") && !text.contains("bar-1"), "{text}");
}

#[test]
fn a_narrower_place_gets_a_table_of_its_own() {
    let (scenes, world) = (files(), loads(&files()));
    let homes = scenes.homes(&world, "wolf-2/health/most").unwrap();
    assert_eq!(put(&scenes, &homes[1], "health/most", json!(12)).0, ["health.most = 12"]);
    assert_eq!(put(&scenes, &homes[2], "health/most", json!(12)).0, ["[entities.wolf-2]", "health = { most = 12 }"]);
    // One after the other, and back to what the prefab says anyway.
    let (new, first) = scenes.put(&types(), &homes[2], "health/most", &json!(12)).unwrap();
    let (new, second) = new.put(&types(), &homes[2], "gun/damage", &json!(3)).unwrap();
    assert!(first.line > 0 && second.now.contains("damage = 3"), "{second:?}");
    let (new, _) = new.put(&types(), &homes[2], "gun/damage", &json!(1.5)).unwrap();
    let (new, gone) = new.put(&types(), &homes[2], "health/most", &json!(10)).unwrap();
    assert_eq!((gone.line, new.text("scenes/level.toml")), (0, Some(LEVEL)));
}

/// Whoever writes `most = 100` means it, also where that is the default.
#[test]
fn what_would_be_the_same_without_stays() {
    let level = |health: &str| format!("[entities.hero]\nhealth = {{ {health} }}  # Strong.\n");
    let scenes = |text: &str| Scenes::from_texts([("scenes/level.toml", text)]);
    let text = level("most = 100, now = 80");
    let home = scenes(&text).homes(&loads(&scenes(&text)), "hero/health/now").unwrap().remove(0);
    for (path, value, now) in [("now", 9, "most = 100, now = 9"), ("most", 7, "most = 7, now = 80")] {
        let (new, _) = scenes(&text).put(&types(), &home, &format!("health/{path}"), &json!(value)).unwrap();
        assert_eq!(new.text("scenes/level.toml"), Some(&*level(now)));
    }
    let (new, _) = scenes(&level("most = 7, now = 1")).put(&types(), &home, "health/most", &json!(100)).unwrap();
    assert_eq!(new.text("scenes/level.toml"), Some(&*level("most = 100, now = 1")));
}

#[test]
fn what_cannot_be_written_is_told() {
    let (scenes, mut world) = (files(), loads(&files()));
    let free = world.spawn("free");
    world.insert(free, Health { now: 1, most: 2 });
    let hero = world.find("hero").unwrap();
    world.insert(hero, Gun::default());
    let bullet = scenes.spawn(&mut world, "wolf", "late", ()).unwrap();
    assert!(world.contains(bullet));
    scenes.spawn(&mut world, "hero", "second", ()).unwrap();
    let cause = |path: &str| scenes.homes(&world, path).unwrap_err().cause;
    assert!(cause("free/health/now").contains("the program has made it"));
    assert!(cause("hero/gun/damage").contains("the program has"));
    assert!(cause("late/transform/position").contains("the program has"));
    assert!(cause("second/transform/position").contains("the program says where"));
    assert!(cause("nobody/health").contains("no entity"));
    let late = scenes.homes(&world, "late/health/most").unwrap();
    assert_eq!((late.len(), late[0].to_string()), (1, "every `wolf`".to_owned()));
    let home = &scenes.homes(&world, "hero/health/now").unwrap()[0];
    assert!(scenes.put(&types(), home, "health/now", &json!(5000)).err().unwrap().to_string().contains("1000"));
    assert!(scenes.put(&types(), home, "health/now", &json!("many")).is_err());
}
