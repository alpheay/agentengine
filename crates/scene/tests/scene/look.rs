use super::*;

const LEVEL: &str = r#"
[values]
strong = 90

[entities.hero]
prefab = "hero"
at = [1, 2, 3]
health = { most = "$strong" }

[entities.crate]
prefab = "box"
at = { grid = [4, 2], step = 2 }

[entities.wolf]
hunts = "hero"
transform = { rotation = [0, 90, 0], scale = [2, 2, 2] }
[entities.pup]
parent = "wolf"
"#;

#[test]
fn an_outline_shows_the_whole_scene_in_few_lines() {
    let scenes = scenes(LEVEL);
    let outline = scenes.outline(&types(), "level").unwrap();
    assert_eq!(
        outline,
        r##"scenes/level.toml: 13 entities
hero = hero at [1, 2, 3]: health
  gun = gun at [0.5, 0, 0]: gun
    sight at [0, 0.1, 0]
crate-1 to crate-8 (8) = box within [0, 0, 0] to [6, 0, 2]: solid
wolf at [0, 0, 0] turned [0, 90, 0] scaled [2, 2, 2]: hunts
  pup
"##
    );
}

#[test]
fn where_from_leads_to_the_line_that_decides() {
    let scenes = more(&[
        ("scenes/level.toml", LEVEL),
        ("prefabs/boss.toml", "extends = \"hero\"\nremove = [\"transform\"]\nhealth.now = 500"),
    ]);
    let world = loads(&scenes);
    let ask = |path: &str| scenes.where_from(&world, path).unwrap().to_string();
    let mut all = String::new();
    for path in [
        "hero/health/now",
        "hero/health/most",
        "wolf/transform/position/x",
        "hero.gun/gun/damage",
        "hero.gun/gun/owner",
        "hero.gun/gun/label",
        "crate-3/solid",
        "crate-3/transform/position/x",
        "pup/parent",
        "hero",
        "boss/health/now",
        "boss/health/most",
        "wolf/transform/scale",
    ] {
        all += &ask(path);
        all += "\n";
    }
    assert_eq!(
        all,
        r##"hero/health/now = 80
  prefabs/hero.toml:2: health = { now = 80 }
hero/health/most = 90
  scenes/level.toml:8: health = { most = "$strong" }
wolf/transform/position/x = 0.0
  no file says it, so it is the default of `transform`, which is given here:
  scenes/level.toml:16: transform = { rotation = [0, 90, 0], scale = [2, 2, 2] }
hero.gun/gun/damage = 5.0
  prefabs/gun.toml:1: gun = { damage = 5, paint = "red" }
hero.gun/gun/owner = "hero"
  prefabs/hero.toml:8: gun = { owner = ".." }
hero.gun/gun/label = null
  no file says it, so it is the default of `gun`, which is given here:
  prefabs/hero.toml:8: gun = { owner = ".." }
  instead of prefabs/gun.toml:1: gun = { damage = 5, paint = "red" }
crate-3/solid = {}
  prefabs/box.toml:1: [solid]
crate-3/transform/position/x = 4.0
  scenes/level.toml:12: at = { grid = [4, 2], step = 2 }
pup/parent = "wolf"
  scenes/level.toml:18: parent = "wolf"
hero = "hero at [1, 2, 3]"
  scenes/level.toml:5: [entities.hero]
  prefabs/hero.toml:1:
boss/health/now = 500
  prefabs/boss.toml:3: health.now = 500
boss/health/most = 100
  no file says it, so it is the default of `health`, which is given here:
  prefabs/boss.toml:3: health.now = 500
  instead of prefabs/hero.toml:2: health = { now = 80 }
wolf/transform/scale = [2.0,2.0,2.0]
  scenes/level.toml:16: transform = { rotation = [0, 90, 0], scale = [2, 2, 2] }
"##
    );
    let fault = |path: &str| scenes.where_from(&world, path).unwrap_err().to_string();
    assert!(fault("hera/health").contains("did you mean `hero`"), "{}", fault("hera/health"));
    assert!(fault("hero/helth/now").contains("did you mean `health`"));
}

#[test]
fn where_from_tells_what_the_game_has_changed() {
    let scenes = scenes(LEVEL);
    let mut world = loads(&scenes);
    let hero = world.find("hero").unwrap();
    world.get_mut::<Health>(hero).unwrap().now = 3;
    let source = scenes.where_from(&world, "hero/health/now").unwrap();
    assert_eq!((source.value, source.living), (80.into(), Some(3.into())));
    assert_eq!((source.lines[0].0.as_str(), source.lines[0].1), ("prefabs/hero.toml", 2));
    world.spawn("ghost");
    assert!(scenes.where_from(&world, "ghost").unwrap_err().cause.contains("comes from no file"));
}

#[test]
fn a_diff_speaks_of_entities_and_not_of_lines() {
    let old = scenes(LEVEL);
    let new = scenes(
        &LEVEL
            .replace("[4, 2]", "[5, 2]")
            .replace("strong = 90", "strong = 95 # More.")
            .replace("parent = \"wolf\"", "health.now = 1")
            .replace("[entities.wolf]", "[entities.fox]\n[entities.wolf]\nremove = []")
            .replace("prefab = \"hero\"\n", "prefab = \"hero\"\nparts.gun.gun.damage = 1\n"),
    );
    let changes = old.diff(&types(), "level", &new, "level").unwrap();
    assert_eq!(
        summary(&changes),
        r##"~ hero/health/most: 90 -> 95
~ hero.gun/gun/damage: 5.0 -> 1.0
~ crate-5/transform/position: [0.0,0.0,2.0] -> [8.0,0.0,0.0]
~ crate-6/transform/position: [2.0,0.0,2.0] -> [0.0,0.0,2.0]
~ crate-7/transform/position: [4.0,0.0,2.0] -> [2.0,0.0,2.0]
~ crate-8/transform/position: [6.0,0.0,2.0] -> [4.0,0.0,2.0]
+ crate-9 = "box at [6, 0, 2]"
+ crate-10 = "box at [8, 0, 2]"
+ fox = ""
- pup/parent
+ pup/health = {"now":1,"most":100}
"##
    );
    assert!(old.diff(&types(), "level", &old, "level").unwrap().is_empty());
    // Two prefabs can be compared too.
    let changes = old.diff(&types(), "gun", &old, "prefabs/box").unwrap();
    assert_eq!(
        summary(&changes),
        r##"- sight
+ solid = {}
- gun
"##
    );
    assert!(old.outline(&types(), "levl").unwrap_err().fix.contains("`level`"));
}

#[test]
fn all_that_a_file_can_have_is_described() {
    let types = types();
    let text = describe(&types);
    for part in ["entities.crate", "Shoots.", "scatter", "health: Health", "hunts: Entity", "0 to 1000", "extends = "] {
        assert!(text.contains(part), "{part}\n\n{text}");
    }
    assert!(!text.contains("Origin"), "{text}");
    let schema = schema(&types);
    let entity = &schema["$defs"]["entity"]["properties"];
    for word in ["prefab", "parent", "at", "remove", "parts", "health", "gun", "transform"] {
        assert!(entity[word].is_object(), "{word}");
    }
    // Every reference leads somewhere.
    fn references(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                found.extend(map.get("$ref").and_then(Value::as_str).map(str::to_owned));
                map.values().for_each(|value| references(value, found));
            }
            Value::Array(list) => list.iter().for_each(|value| references(value, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    references(&schema, &mut found);
    for reference in found {
        let name = reference.strip_prefix("#/$defs/").unwrap();
        assert!(schema["$defs"][name].is_object(), "{reference}");
    }
    assert!(!schema.to_string().contains("origin"));
}
