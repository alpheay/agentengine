//! A module with the game of each recipe, and its test. `build.rs` writes them.
// So many games in one program are more than the linker likes to pack, and it says so each time.
#![allow(linker_messages)]

include!(concat!(env!("OUT_DIR"), "/all.rs"));

use recipes::recipes::recipe::{Recipe, all};
use std::path::Path;

fn read() -> (Vec<Recipe>, Vec<String>) {
    let engine = Path::new(recipes::recipes::ENGINE);
    let kits = std::fs::read_dir(engine.join("kits")).unwrap().flatten().flat_map(|group| {
        let group = group.path();
        let own = |piece: std::path::PathBuf| {
            piece.join("kit.toml").is_file().then(|| {
                let name = |path: &Path| path.file_name().unwrap().to_string_lossy().into_owned();
                format!("{}/{}", name(&group), name(&piece))
            })
        };
        let pieces = std::fs::read_dir(&group).into_iter().flatten().flatten();
        pieces.filter_map(|piece| own(piece.path())).collect::<Vec<_>>()
    });
    let kits = kits.collect();
    let (recipes, flaws) = all(&engine.join("docs/recipes"));
    assert!(flaws.is_empty(), "{}", flaws.join("\n"));
    (recipes, kits)
}

/// A piece that a recipe names in passing is there too, and `light/..` is a group.
#[test]
fn pieces_have_the_names_that_recipes_use() {
    let (recipes, kits) = read();
    let groups: std::collections::BTreeSet<&str> = kits.iter().filter_map(|name| name.split('/').next()).collect();
    for recipe in &recipes {
        // What is in a code block is built and played.
        for text in recipe.text.split("```").step_by(2).flat_map(|text| text.split('`').skip(1).step_by(2)) {
            for word in text.split_whitespace() {
                if word.split_once('/').is_some_and(|(group, name)| groups.contains(group) && name != "..") {
                    assert!(kits.iter().any(|name| name == word), "docs/recipes/{}.md: no piece `{word}`", recipe.name);
                }
            }
        }
    }
}

/// Who makes a game in space has to see that a recipe is for a flat one.
#[test]
fn recipes_say_for_which_world_they_are() {
    let flat = ["Transform2", "Shape2", "Body2", "Character2", "Camera2", "transform2", "shape2", "camera2", "body2"];
    for recipe in read().0.iter().filter(|recipe| !recipe.is_page()) {
        let code: String = recipe.text.split("```").skip(1).step_by(2).filter(|code| !code.starts_with("sh")).collect();
        let named = flat.iter().find(|name| code.contains(*name));
        assert!(
            named.is_none() || recipe.world == "flat",
            "docs/recipes/{}.md has `{}`, so it needs `<!-- world: flat -->`",
            recipe.name,
            named.unwrap()
        );
    }
}
