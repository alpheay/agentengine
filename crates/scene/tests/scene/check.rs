use super::*;

fn lines(text: &str) -> Vec<&str> {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).collect()
}
#[track_caller]
fn same(told: &str, expected: &str) {
    let (told, expected) = (lines(told), lines(expected));
    assert_eq!(told, expected, "\n{}\n", told.join("\n"));
}

#[test]
fn every_mistake_of_every_file_is_told_at_once_with_its_place() {
    let scenes = more(&[
        ("prefabs/bad.toml", "at = [1, 2, 3]\n[gun]\ndamge = 3\npaint = \"rad\"\n\n[visor]\nwidth = 1\n"),
        (
            "scenes/level.toml",
            r#"
[entities.hero]
prefab = "heros"
health.now = "many"

[entities.wolf]
hunts = "hreo"
now = 5
health = { now = 2000, mots = 3 }
gun.mode = { brust = {} }

[entities.fox]
health = { most = 3 }
gun = { owner = "wolf", aims = ["fox", "hen"], ammo = { big = -1 } }
transform.position = [0, "x", 0]
solid = false
"#,
        ),
        ("scenes/odd.toml", "entites = {}\n[lamp.solid]\n"),
        ("scenes/torn.toml", "[entities.a]\nx = \ny = [1,\n"),
    ]);
    same(
        &told(&scenes, false),
        r##"
prefabs/bad.toml:1: a prefab file has no `at` (column 1) (fix: say it where the prefab is used)
prefabs/bad.toml:3: gun: `Gun` has no `damge` (column 1) (fix: did you mean `damage`?)
prefabs/bad.toml:4: gun/paint: expected a colour such as "#ff8800" or "orange", found "rad" (column 9)
prefabs/bad.toml:6: there is no component `visor` (column 2) (fix: an entity inside of a prefab is `[parts.visor]`; use one of: gun, health, hunts, likes, solid, transform, transform2, extends, values, needs, spawned, remove, parts)
scenes/level.toml:3: there is no prefab `heros` (column 10) (fix: did you mean `hero`?)
scenes/level.toml:7: wolf/hunts: there is no entity `hreo` (column 9) (fix: did you mean `hero`? If the program or another scene makes it, add `needs = ["hreo"]`)
scenes/level.toml:8: there is no component `now` (column 1) (fix: it is a field of health: write `health = { now = 5 }`)
scenes/level.toml:9: wolf/health/now: 2000 is out of range (column 18) (fix: use 0 to 1000)
scenes/level.toml:9: wolf/health: `Health` has no `mots` (column 24) (fix: did you mean `most`?)
scenes/level.toml:10: wolf/gun/mode: `Mode` has no `brust` (column 14) (fix: did you mean `burst`?)
scenes/level.toml:13: fox/health/now is missing (column 1) (fix: give it a value)
scenes/level.toml:14: fox/gun/ammo/big: expected a whole number from 0 to 4294967295, found -1 (column 63)
scenes/level.toml:15: fox/transform/position: expected a number, found "x" (column 22)
scenes/level.toml:16: fox/solid: expected the fields of `Solid`, found false (column 9) (fix: to take a component away, write `remove = ["solid"]`)
scenes/odd.toml:1: a scene has no `entites` (column 1) (fix: did you mean `entities`?)
scenes/odd.toml:2: a scene has no `lamp` (column 2) (fix: an entity is written as `[entities.lamp]`)
scenes/torn.toml:2: string values must be quoted, expected literal string (column 5) (fix: correct the TOML)
scenes/torn.toml:3: unclosed array, expected `]` (column 8) (fix: correct the TOML)
"##,
    );
}

#[test]
fn circles_are_told_and_do_not_hang() {
    let scenes = more(&[
        ("prefabs/a.toml", "parts.b.prefab = \"b\""),
        ("prefabs/b.toml", "extends = \"c\""),
        ("prefabs/c.toml", "parts.a.prefab = \"a\""),
        ("prefabs/self.toml", "extends = \"self\""),
        ("scenes/one.toml", "include = \"two\""),
        ("scenes/two.toml", "include = [\"one\"]"),
        (
            "scenes/level.toml",
            "[entities.x]\nparent = \"y\"\n[entities.y]\nparent = \"x\"\n[entities.z]\nparent = \"z\"",
        ),
    ]);
    let told = told(&scenes, false);
    for part in [
        "prefabs contain each other: a > b > c > a",
        "prefabs/self.toml:1: prefabs contain each other: self > self",
        "scenes/two.toml:1: scenes include each other: one > two > one",
        "scenes/level.toml:4: entities are attached to each other: x > y > x",
        "scenes/level.toml:6: entities are attached to each other: z > z",
    ] {
        assert!(told.contains(part), "{part}\n\n{told}");
    }
    let fault = scenes.load(&mut empty(), "level").unwrap_err();
    assert_eq!((fault.file.as_str(), fault.line), ("scenes/level.toml", 4));
}

#[test]
fn a_field_of_another_component_is_told_with_its_owner() {
    let text = "[entities.a]\nhealth = { now = 5, ammo = { big = 1 } }\ngun = { most = 3 }\nlods = false\n";
    same(
        &told(&more(&[("scenes/level.toml", text)]), false),
        "scenes/level.toml:2: a/health: `Health` has no `ammo` (column 21) (fix: it is a field of gun: write `gun = { ammo = { ... } }`)
         scenes/level.toml:3: a/gun: `Gun` has no `most` (column 9) (fix: it is a field of health: write `health = { most = 3 }`)
         scenes/level.toml:4: there is no component `lods` (column 1) (fix: coarser versions of a model are a rule in `assets/assets.toml`)",
    );
}

#[test]
fn words_of_the_format_are_checked_too() {
    let scenes = more(&[
        ("scenes/lights.toml", "[entities.sun]\n[entities.wall]"),
        ("scenes/walls.toml", "[entities.wall]"),
        (
            "scenes/level.toml",
            r##"
include = ["lights", "walls", "light"]
remove = ["moon"]
floor = "low"
[values]
size = "$other"
[entities.crate]
at = [[0, 0], [1, 0]]
health.now = "$tal"
[entities.bee]
hunts = "crate"
parent = "crate-3"
at = { grid = [2], stp = 1 }
[entities.hero]
prefab = "hero"
remove = ["solid", "health.now", "parts.hat", "parts.gun.gun.label"]
parts.gun.prefab = "box"
parts.gun.parent = "bee"
at = [1, 2]
[entities."a.b"]
[entities.sun]
prefab = "box"
at = [1, 2, 3]
transform.position = [1, 2, 3]
[entities.fly]
origin = {}
at = [1, 2, 3]
transform.position = [1, 2, 3]
"##,
        ),
        ("values.toml", "tall = 3"),
    ]);
    same(
        &told(&scenes, false),
        r##"
scenes/level.toml:2: there is no scene `light` (column 31) (fix: did you mean `lights`?)
scenes/level.toml:3: there is no entity `moon` to remove (column 11) (fix: use one of: sun, wall, crate-1, crate-2, bee-1, hero, hero.gun, hero.gun.sight, fly)
scenes/level.toml:4: expected a height, found "low" (column 9) (fix: use a number of metres)
scenes/level.toml:6: a value cannot refer to another one, such as `$other` (column 8) (fix: write the value itself, or `$$` for a text that begins with `$`)
scenes/level.toml:9: there is no value `tal` (column 14) (fix: did you mean `tall`?)
scenes/level.toml:11: bee-1/hunts: there is no entity `crate` (column 9) (fix: there are several, called `crate-1`, `crate-2` and so on)
scenes/level.toml:12: bee-1/parent: there is no entity `crate-3` (column 10) (fix: did you mean `crate-1`? If the program or another scene makes it, add `needs = ["crate-3"]`)
scenes/level.toml:13: bee/at: `Grid` has no `stp` (column 20) (fix: did you mean `step`?)
scenes/level.toml:13: bee/at: grid has 1 numbers (column 15) (fix: use [x, y, z], or [x, z] for the ground)
scenes/level.toml:16: hero/health: `health.now` cannot be removed: expected a whole number, found null (column 20) (fix: only optional fields and keys of maps can)
scenes/level.toml:16: there is no `solid` to remove (column 11) (fix: use one of: health, transform)
scenes/level.toml:16: there is no part `hero.gun.gun.label` to remove (column 47) (fix: what a part has is removed with `parts.gun.remove = ["gun.label"]`)
scenes/level.toml:16: there is no part `hero.hat` to remove (column 34) (fix: use one of: sun, wall, crate-1, crate-2, bee-1, hero, hero.gun, hero.gun.sight)
scenes/level.toml:17: there is a `hero.gun` already (column 11) (fix: without `prefab` this changes that one, or take another name)
scenes/level.toml:19: hero/at: expected 3 numbers for a place, found [1,2] (column 6) (fix: [x, y, z])
scenes/level.toml:20: `a.b` cannot be the name of an entity (column 11) (fix: a part is written as `parts.gun` inside its entity)
scenes/level.toml:22: there is a `sun` already (column 1) (fix: without `prefab` this changes that one, or take another name)
scenes/level.toml:26: `origin` is set by the engine (column 1) (fix: leave it out)
scenes/level.toml:28: the place is given twice, here and by `at` (column 11) (fix: keep one of them)
scenes/walls.toml:1: `wall` is in scenes/lights.toml too (column 11) (fix: rename one of them, or include that file here to change it)
"##,
    );
}

#[test]
fn a_star_that_finds_nothing_or_too_much_is_told() {
    let scenes = more(&[
        ("scenes/a.toml", "include = \"prop/*\""),
        ("scenes/b.toml", "include = [\"props/**\", \"lamps/*\"]"),
        ("scenes/props/one.toml", "include = \"props/*\"\n[entities.lamp]"),
    ]);
    same(
        &told(&scenes, false),
        "scenes/b.toml:1: `props/**` has two `*` side by side (column 12) (fix: one `*` is any text without a `/`: \
         `props/*` is one folder, `props/*/*` the folders in it)",
    );
    same(
        &told(&scenes, true).lines().filter(|line| line.contains('*')).collect::<Vec<_>>().join("\n"),
        r#"
scenes/a.toml:1: warning: `prop/*` finds no other scene (column 11) (fix: did you mean `props/*`?)
scenes/b.toml:1: warning: `lamps/*` finds no other scene (column 24) (fix: write a file such as scenes/lamps/one.toml, or take it out)
scenes/props/one.toml:1: warning: `props/*` finds no other scene (column 11) (fix: write a file such as scenes/props/one.toml, or take it out)
"#,
    );
    // Nothing is missing, so it is loaded.
    assert!(scenes.load(&mut empty(), "a").is_ok());

    let two = [
        ("scenes/props/one.toml", "[entities.lamp]"),
        ("scenes/props/two.toml", "[entities.lamp]"),
        ("scenes/level.toml", "include = \"props/*\""),
    ];
    same(
        &told(&more(&two), false),
        "scenes/props/two.toml:1: `lamp` is in scenes/props/one.toml too (column 11) (fix: rename one of them, or \
         include that file here to change it)",
    );
    // Many that all ask for all are no work without an end, and one line for each.
    let all: Vec<(String, &str)> =
        (10..40).map(|i| (format!("scenes/props/{i}.toml"), "include = \"props/*\"")).collect();
    let scenes = Scenes::from_texts(all);
    assert!(scenes.included().len() == 30 && scenes.load(&mut empty(), "props/10").is_err());
    let told = told(&scenes, false);
    assert!(told.contains("write the names that you mean in place of `props/*`"), "{told}");
}

#[test]
fn an_entity_cannot_remove_another_one() {
    let level = "[entities.wall]\nprefab = \"box\"\n[entities.other]\nprefab = \"box\"\nremove = [\"wall\"]";
    let told = told(&more(&[("scenes/level.toml", level)]), false);
    assert!(told.contains("there is no `wall` to remove") && told.contains("at the top of the scene"), "{told}");
}

#[test]
fn a_reference_of_a_prefab_can_be_met_by_the_scene() {
    let files = [("prefabs/wolf.toml", "hunts = \"sheep\"")];
    let lost = more(&[files[0], ("scenes/level.toml", "[entities.goat]")]);
    let told_lost = told(&lost, false);
    assert!(told_lost.starts_with("prefabs/wolf.toml:1: hunts: there is no entity `sheep` (column 9)"), "{told_lost}");
    let met = more(&[files[0], ("scenes/level.toml", "[entities.sheep]\n[entities.wolf]\nprefab = \"wolf\"")]);
    assert_eq!(told(&met, false), "");
    let world = loads(&met);
    assert_eq!(Some(get::<Hunts>(&world, "wolf").0), world.find("sheep"));
    // Spawned where there is none, nothing is made.
    let mut world = empty();
    let fault = met.spawn(&mut world, "wolf", "", ()).unwrap_err().to_string();
    assert!(fault.contains("needs an entity `sheep`") && world.is_empty(), "{fault}");
}

#[test]
fn warnings_tell_of_what_is_probably_not_meant() {
    let scenes = more(&[
        ("prefabs/lost.toml", "[solid]"),
        ("prefabs/bullet.toml", "spawned = true\n[solid]"),
        ("prefabs/shell.toml", "extends = \"bullet\""),
        ("values.toml", "tall = 3\nwide = 2"),
        (
            "scenes/level.toml",
            r#"
[values]
few = 1
[entities.a]
prefab = "box"
at = [1, 0, 0]
[entities.b]
prefab = "box"
at = [1, 0, 0]
[entities.hero]
prefab = "hero"
health.now = 80
at = [0, -500, 0]
[entities.other]
prefab = "hero"
parts.gun.remove = ["gun.label"]
health.now = "$tall"
"#,
        ),
        (
            "scenes/part.toml",
            "[entities.hero]\nprefab = \"hero\"\n[entities.hero.parts]\ngum.gun.label = \"x\"\nhat = {}\nrun.gun.label = \"y\"\n[entities.two]\n\
             parts.leg.health.now = 1\nparts.lag = { health.now = 1, at = [1, 0, 0] }\nparts.eye_l.health.now = 1\n\
             parts.eye_r.health.now = 1",
        ),
        (
            "scenes/deep.toml",
            "floor = -600\n[entities.fish]\nat = [0, -500, 0]\n[entities.stone]\ntransform2.position = [0, -500]",
        ),
    ]);
    same(
        &told(&scenes, true),
        r##"
prefabs/lost.toml:1: warning: no scene or prefab uses this one (column 1) (fix: delete it, or write `spawned = true` if the program spawns it)
scenes/level.toml:3: warning: the value `few` is not used (column 1) (fix: write `"$few"`, or delete it)
scenes/level.toml:9: warning: `b` is at the same place as `a` and looks the same (column 1) (fix: move or delete one of them)
scenes/level.toml:12: warning: hero/health/now is 80 without this too (column 8) (fix: leave it out)
scenes/level.toml:13: warning: `hero` is far below the world, at a height of -500 (column 1) (fix: correct its place, or set `floor = -500` at the top of the scene)
scenes/level.toml:16: warning: other.gun/gun: `gun.label` is empty without this too (column 21) (fix: leave it out)
scenes/part.toml:4: warning: `gum` is a new part, and has only what another one has too (column 1) (fix: did you mean `gun`?)
values.toml:2: warning: the value `wide` is not used (column 1) (fix: write `"$wide"`, or delete it)
"##,
    );
    assert_eq!(told(&scenes, false), "");
}

/// It would be a world with holes, and each hole a mistake of its own.
#[test]
fn no_scene_is_made_with_a_prefab_that_cannot_be_read() {
    let scenes = Scenes::from_texts([
        ("prefabs/crate.toml", "health = { now = 1 }\nhealth.now = 2"),
        ("prefabs/large.toml", "extends = \"crate\""),
        ("scenes/level.toml", "[entities.a]\nprefab = \"large\""),
        ("scenes/other.toml", "[entities.a]\nhealth.now = 1"),
    ]);
    let mut world = World::with_types(types());
    let fault = scenes.load(&mut world, "level").map(drop).unwrap_err().to_string();
    assert!(fault.starts_with("prefabs/crate.toml:2:"), "{fault}");
    assert_eq!(told(&scenes, false).lines().count(), 1, "{}", told(&scenes, false));
    scenes.load(&mut world, "other").unwrap();
}

#[test]
fn prefabs_that_multiply_are_stopped() {
    let mut files: Vec<(String, String)> = (0..40)
        .map(|i| (format!("prefabs/p{i}.toml"), format!("parts.a.prefab = \"p{0}\"\nparts.b.prefab = \"p{0}\"", i + 1)))
        .collect();
    files.push(("prefabs/p40.toml".into(), String::new()));
    files.push(("scenes/level.toml".into(), "[entities.a]\nprefab = \"p0\"\nat = { grid = [100, 100] }".into()));
    let told = told(&Scenes::from_texts(files), false);
    assert!(told.contains("entities, and more than 250000 do not fit in one file"), "{told}");
}
