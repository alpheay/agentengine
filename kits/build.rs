//! Reads every piece, lays their files together, and writes the modules with their code. A piece that is not valid ends
//! the build, with the place and the advice that `agentengine add` would give.
#[path = "src/lay.rs"]
#[allow(dead_code)]
mod lay;
#[path = "src/reader.rs"]
#[allow(dead_code)]
mod reader;

use reader::kit::{self, Kit};
use std::fmt::Write;
use std::path::{Path, PathBuf};

fn main() {
    let kits = Path::new(lay::KITS);
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/lay.rs");
    println!("cargo::rerun-if-changed=../crates/cli/src/kit.rs");
    // Somebody can delete what was laid.
    println!("cargo::rerun-if-changed=assets/.gitignore");
    let mut groups: Vec<String> =
        lay::pieces().iter().filter_map(|name| Some(name.split_once('/')?.0.to_owned())).collect();
    groups.dedup();
    groups.iter().for_each(|group| println!("cargo::rerun-if-changed={group}"));

    let (all, flaws) = kit::all(kits);
    for flaw in &flaws {
        println!("cargo::error={}", flaw.to_string().replace('\n', " "));
    }
    let mut laid = lay::lay(kits, &lay::of_all());
    for kit in all.iter().filter(|kit| kit.is_start()) {
        laid = laid.and(lay::lay(&lay::folder_of_start(&kit.name), &lay::of_start(&all, &kit.name)));
    }
    // One that is gone, as after a change of the branch, would still give its files to a demo of the same name.
    for old in std::fs::read_dir(lay::folder_of_start("start")).into_iter().flatten().flatten() {
        let name = format!("start/{}", old.file_name().to_string_lossy());
        if !all.iter().any(|kit| kit.name == name) {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    if let Err(e) = laid {
        println!("cargo::error=the files of the pieces cannot be laid together: {e}");
    }
    // As `agentengine add` writes it for a game, for a piece that shows it to the players.
    let lines = all.iter().flat_map(|kit| kit.from.iter().map(|from| kit::credit(&kit.name, from) + "\n"));
    let credits = format!("# Credits\n\n{}", lines.collect::<String>());
    let file = kits.join("CREDITS.md");
    if std::fs::read_to_string(&file).ok().as_ref() != Some(&credits)
        && let Err(e) = std::fs::write(&file, credits)
    {
        println!("cargo::error=CREDITS.md cannot be written: {e}");
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets it")).join("pieces.rs");
    let code = modules(&all);
    if std::fs::read_to_string(&out).ok().as_ref() != Some(&code) {
        std::fs::write(out, code).expect("the folder of the build can be written");
    }
}

/// `feel_transition`, for a module of all that belongs to one piece here.
fn own(kit: &Kit) -> String {
    kit.name.replace(['/', '-'], "_")
}

fn modules(all: &[Kit]) -> String {
    let mut code = String::from("/// The pieces, where a game has them.\n#[allow(dead_code)]\npub mod kit {\n");
    let mut calls = String::new();
    for kit in all {
        let Some(file) = kit.code() else { continue };
        let _ = writeln!(code, "    #[path = {file:?}]\n    pub mod {};", kit.module());
        if std::fs::read_to_string(file).is_ok_and(|text| kit::has_types(&text)) {
            let _ = writeln!(calls, "        {}::types(types);", kit.module());
        }
    }
    let _ = write!(
        code,
        "    #[allow(unused_variables)]\n    pub fn types(types: &mut agentengine_game::prelude::Types) {{\n{calls}    }}\n}}\n\n\
         /// The small games that show pieces, and the starting points.\n#[allow(dead_code)]\npub mod demos {{\n"
    );
    let (mut games, mut tests) = (String::new(), String::new());
    for kit in all {
        let (name, module) = (&kit.name, own(kit));
        let shown = match (demo(kit), start(kit)) {
            (Some(file), _) => {
                let _ = writeln!(code, "    #[path = {file:?}]\n    pub mod {module};");
                true
            }
            (None, Some(start)) => {
                let _ = writeln!(
                    code,
                    "    pub mod {module} {{\n{start}        pub use self::state::State as Demo;\n    }}"
                );
                true
            }
            _ => false,
        };
        let scenes = if kit.is_start() { Vec::new() } else { lay::scenes(name) };
        if !scenes.is_empty() {
            let _ =
                writeln!(tests, "    #[test]\n    fn {module}() {{\n        crate::tests::scenes({name:?});\n    }}");
        }
        if shown {
            let _ = writeln!(games, "        {name:?} => work.with::<demos::{module}::Demo>({name:?}),");
            let _ = writeln!(
                tests,
                "    #[test]\n    fn {module}_demo() {{\n        crate::tests::demo::<crate::demos::{module}::Demo>({name:?});\n    }}"
            );
        }
    }
    let _ = write!(
        code,
        "}}\n\n/// Do something with the demo of a piece. `None` if it has none.\n\
         pub fn demo<W: crate::Work>(piece: &str, work: W) -> Option<W::Done> {{\n    Some(match piece {{\n{games}        \
         _ => return None,\n    }})\n}}\n\n\
         /// All pieces that this program was built with.\npub const PIECES: &[&str] = &{:?};\n\n\
         #[cfg(test)]\nmod pieces {{\n{tests}}}\n",
        all.iter().map(|kit| kit.name.as_str()).collect::<Vec<_>>()
    );
    code
}

fn demo(kit: &Kit) -> Option<PathBuf> {
    Some(kit.folder.join("demo").join("demo.rs")).filter(|file| file.is_file())
}

/// The modules of a starting point, which are those of a new game without `main.rs`.
fn start(kit: &Kit) -> Option<String> {
    if !kit.folder.join("game").join("src").join("state.rs").is_file() {
        return None;
    }
    let folder = match lay::code_of_start(&kit.name) {
        Ok(folder) => folder,
        Err(e) => {
            println!("cargo::error=the code of {} cannot be laid beside its files: {e}", kit.name);
            return None;
        }
    };
    let mut code = String::new();
    for (path, file) in kit::files_in(&folder) {
        if let Some(module) = path.strip_suffix(".rs").filter(|module| !module.contains('/') && *module != "main") {
            let _ = writeln!(code, "        #[path = {file:?}]\n        pub mod {module};");
        }
    }
    Some(code)
}
