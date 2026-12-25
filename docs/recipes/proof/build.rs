//! Puts the code of every recipe into a new game, and writes a module and a test for each. A recipe that does not say
//! where its lines belong ends the build.
#[path = "../../../crates/cli/src/closest.rs"]
#[allow(dead_code)]
mod closest;
#[path = "../../../crates/cli/src/kit.rs"]
#[allow(dead_code)]
mod kit;
#[path = "src/recipes.rs"]
#[allow(dead_code)]
mod recipes;

use kit::Kit;
use recipes::{ENGINE, Parts, assemble, new_game, recipe};
use std::fmt::Write;
use std::path::{Path, PathBuf};

fn main() {
    let engine = Path::new(ENGINE);
    for path in [
        "build.rs",
        "src/recipes.rs",
        "..",
        "../../../crates/cli/templates",
        "../../../crates/cli/src/recipe.rs",
        "../../../kits",
    ] {
        println!("cargo::rerun-if-changed={path}");
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets it"));
    let (all, flaws) = recipe::all(&engine.join("docs/recipes"));
    for flaw in flaws {
        println!("cargo::error={flaw}");
    }
    let kits = kit::all(&engine.join("kits")).0;
    let mut code = pieces(&kits, &out);
    let mut tests = String::new();
    for recipe in all.iter().filter(|recipe| !recipe.is_page()) {
        let new = std::fs::read_to_string(new_game(recipe, "src/state.rs")).expect("the template of a new game");
        let made = Parts::of(recipe).and_then(|parts| assemble(&new, &recipe.name, &parts.code));
        let made = match made {
            Ok(made) => made,
            Err(cause) => {
                println!("cargo::error=docs/recipes/{}.md: {}", recipe.name, cause.replace('\n', " "));
                continue;
            }
        };
        // It knows the components of its own pieces only, as a game that has added them.
        let made = made.replace("crate::kit::types(types);", &types(&kit::with_needs(&kits, &recipe.adds)));
        // The folders of a game, so that `include_str!("../assets/loot.toml")` finds what the recipe has there.
        let module = recipe.name.replace('-', "_");
        let file = out.join(&module).join("src/state.rs");
        write(&file, &made);
        for part in
            Parts::of(recipe).iter().flat_map(|parts| &parts.files).filter(|part| !part.place.contains("/scenes/"))
        {
            write(&out.join(&module).join(&part.place), &part.text);
        }
        let _ = writeln!(code, "#[path = {file:?}]\nmod {module};");
        let _ = writeln!(
            tests,
            "#[test]\nfn {module}_works() {{\n    recipes::proof::prove::<crate::{module}::State>({:?});\n}}",
            recipe.name
        );
    }
    write(&out.join("all.rs"), &format!("{code}\n{tests}"));
}

/// The code of the finished pieces, where a game has it.
fn pieces(kits: &[Kit], out: &Path) -> String {
    // `kits` lints them.
    let mut code = String::from("#[allow(dead_code, unused_imports, clippy::all)]\nmod kit {\n");
    for kit in kits {
        let Some(file) = kit.code() else { continue };
        let mut file = file.canonicalize().unwrap_or(file);
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        // It has a file of the game in the program, and here each piece is a game of its own.
        const GAME: &str = "env!(\"CARGO_MANIFEST_DIR\")";
        if text.contains(GAME) {
            let folder = kit.folder.canonicalize().unwrap_or(kit.folder.clone());
            file = out.join("pieces").join(kit.module()).with_extension("rs");
            let credits = out.join("pieces/CREDITS.md");
            write(&credits, "# Credits\n");
            let text = text.replace(&format!("{GAME}, \"/CREDITS.md\""), &format!("{credits:?}"));
            write(&file, &text.replace(GAME, &format!("{folder:?}")));
        }
        let _ = writeln!(code, "    #[path = {file:?}]\n    pub mod {};", kit.module());
    }
    code + "}\n"
}

/// The lines that tell the world about the components of these pieces.
fn types(kits: &[&Kit]) -> String {
    let text = |kit: &Kit| kit.code().and_then(|file| std::fs::read_to_string(file).ok()).unwrap_or_default();
    let own = kits.iter().filter(|kit| kit::has_types(&text(kit)));
    own.map(|kit| format!("crate::kit::{}::types(types);", kit.module())).collect::<Vec<_>>().join("\n        ")
}

/// Only what is new, so that cargo builds nothing twice.
fn write(file: &Path, text: &str) {
    if std::fs::read_to_string(file).ok().as_deref() != Some(text) {
        std::fs::create_dir_all(file.parent().unwrap_or(file)).expect("the folder of the build can be written");
        std::fs::write(file, text).expect("the folder of the build can be written");
    }
}
