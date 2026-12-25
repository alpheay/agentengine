//! All finished pieces at once, to look at them and to test them. `README.md` tells how a piece is made.
//!
//! `build.rs` lays their files together in `assets` and lists their code in the modules `kit` and `demos` below. With
//! `PIECE=<group>/<name>` this is the small game of that piece, and otherwise [`stage::Stage`] with any demo scene.

// So much code in one program is too much for a table of the linker of a Mac, which makes panics slower and nothing else.
#![allow(linker_messages)]

mod hashes;
#[allow(dead_code)]
mod lay;
mod pictures;
mod prove;
#[allow(dead_code)]
mod reader;
mod stage;
#[cfg(test)]
mod tests;
mod third_party;

use agentengine_game::{Game, run_in};
use reader::closest::closest;
use reader::kit as file;
use stage::Stage;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::OnceLock;

/// Something that can be done with the demo of any piece.
pub trait Work {
    type Done;
    fn with<G: Game>(self, piece: &str) -> Self::Done;
}

struct Run;
impl Work for Run {
    type Done = ();
    fn with<G: Game>(self, piece: &str) {
        if is_start(piece) {
            run_in::<G>(lay::folder_of_start(piece), lay_start);
        } else {
            run_in::<G>(lay::KITS, lay_all);
        }
    }
}

fn is_start(piece: &str) -> bool {
    piece.split('/').next() == Some(file::START)
}

fn lay_all() {
    tell(lay::lay(Path::new(lay::KITS), &lay::of_all()));
}

/// The starting point that this program plays.
static START: OnceLock<(String, Vec<lay::Source>)> = OnceLock::new();

fn lay_start() {
    if let Some((name, sources)) = START.get() {
        tell(lay::lay(&lay::folder_of_start(name), sources));
    }
}

fn tell(laid: std::io::Result<()>) {
    if let Err(e) = laid {
        eprintln!("error: the files of the pieces cannot be laid together: {e}");
    }
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if let Some(names) = words.strip_prefix(&["--pictures".to_owned()]) {
        return pictures::take(names);
    }
    if let Some(files) = words.strip_prefix(&["--hashes".to_owned()]) {
        return hashes::write(files);
    }
    if let Some(folders) = words.strip_prefix(&["--prove".to_owned()]) {
        return prove::all(folders);
    }
    if words == ["--third-party"] {
        return third_party::write();
    }
    if let Some(new) = lay::pieces().iter().find(|name| !PIECES.contains(&name.as_str())) {
        // Cargo cannot be told to look for new folders alone.
        let build = Path::new(lay::KITS).join("build.rs");
        let _ = std::fs::File::options()
            .append(true)
            .open(build)
            .and_then(|file| file.set_modified(std::time::SystemTime::now()));
        eprintln!("error: `{new}` is new, and this program was built without it\n  fix: call the same again");
        return ExitCode::FAILURE;
    }
    let Some(piece) = chosen(&words) else {
        run_in::<Stage>(lay::KITS, lay_all);
        return ExitCode::SUCCESS;
    };
    if is_start(&piece) {
        let (kits, _) = file::all(Path::new(lay::KITS));
        let _ = START.set((piece.clone(), lay::of_start(&kits, &piece)));
    }
    if demo(&piece, Run).is_none() {
        let known: Vec<&str> = PIECES.iter().copied().filter(|name| demo(name, Has).is_some()).collect();
        eprintln!("error: `{piece}` has no demo/demo.rs\n  fix: {}", closest(&piece, &known));
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}

struct Has;
impl Work for Has {
    type Done = ();
    fn with<G: Game>(self, _: &str) {}
}

/// The piece in `PIECE`. `agentengine restart` starts the same game again without this variable, so it is kept beside the
/// other files of the tool for a start that goes on from a state.
fn chosen(words: &[String]) -> Option<String> {
    let after = |name: &str| words.iter().position(|word| word == name).and_then(|at| words.get(at + 1));
    let root = after("--root").map_or_else(|| PathBuf::from(lay::KITS), PathBuf::from);
    let note = root.join(".x").join("piece");
    let piece = std::env::var("PIECE").ok().filter(|piece| !piece.is_empty());
    if piece.is_none() && after("--state").is_some() {
        return std::fs::read_to_string(note).ok();
    }
    // Without it a restart shows the wrong game, and says so.
    let _ = match &piece {
        Some(piece) => std::fs::create_dir_all(root.join(".x")).and_then(|()| std::fs::write(note, piece)),
        None => std::fs::remove_file(note),
    };
    piece
}

include!(concat!(env!("OUT_DIR"), "/pieces.rs"));
