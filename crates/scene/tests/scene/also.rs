//! A field that has a second way to write it, such as the lens of a camera.
use super::*;

const METRES: Also =
    Also { key: "feet", doc: "", min: 0., max: 900., read: |feet| feet * 0.25, show: |high| high * 4. };

/// How far something looks.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
struct Sees {
    #[reflect(also = METRES)]
    far: f32,
    wide: f32,
}
fn types() -> Types {
    let mut types = super::types();
    types.add::<Sees>();
    types
}
fn scenes(level: &str) -> Scenes {
    Scenes::from_texts([("prefabs/owl.toml", "sees = { far = 3, wide = 1 }\n"), ("scenes/level.toml", level)])
}
fn load(scenes: &Scenes) -> World {
    let mut world = World::with_types(types());
    scenes.load(&mut world, "level").unwrap();
    world
}

#[test]
fn the_scene_can_say_it_in_the_other_way_than_its_prefab() {
    let all = scenes("[entities.a]\nprefab = \"owl\"\nsees.feet = 20\n[entities.b]\nsees = { feet = 8 }\n");
    let world = load(&all);
    assert_eq!(get::<Sees>(&world, "a"), Sees { far: 5., wide: 1. });
    assert_eq!(get::<Sees>(&world, "b"), Sees { far: 2., wide: 0. });
    // Wherever it is written, it is found by the name of the field and by its own.
    for path in ["a/sees/far", "a/sees/feet"] {
        let from = all.where_from(&world, path).unwrap().to_string();
        assert!(from.contains("scenes/level.toml:3"), "{path}: {from}");
    }
    let from = all.where_from(&world, "a/sees/wide").unwrap().to_string();
    assert!(from.contains("prefabs/owl.toml:1"), "{from}");
}

#[test]
fn both_in_one_place_are_a_mistake_with_its_line() {
    let all = scenes("[entities.a]\nat = [0, 0, 0]\nsees = { feet = 8, far = 2 }\n");
    let told = all.check(&types()).iter().map(|fault| format!("{fault:?} {fault}")).collect::<String>();
    assert!(told.contains("`feet`") && told.contains("`far`") && told.contains("scenes/level.toml:3"), "{told}");
}

#[test]
fn what_is_written_keeps_the_way_of_the_file() {
    let level = "[entities.a]\nsees = { feet = 8 } # Near.\n[entities.b]\nsees = { far = 7 }\n";
    let all = scenes(level);
    let mut world = load(&all);
    assert_eq!(all.to_text(&world, "level").unwrap().text, level);
    for name in ["a", "b"] {
        let one = world.find(name).unwrap();
        world.get_mut::<Sees>(one).unwrap().far = 3.;
    }
    let written = all.to_text(&world, "level").unwrap().text;
    assert_eq!(written, level.replace("feet = 8", "feet = 12").replace("far = 7", "far = 3"));
}
