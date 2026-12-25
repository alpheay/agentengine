//! Every recipe of `docs/recipes`, built into a new game and played: `cargo test -p recipes`, or `cargo test -p recipes
//! locked_door` for one of them.
//!
//! `build.rs` puts the lines of each recipe where they say that they belong, in a copy of what `agentengine new` writes.
//! [`proof`] lays the files, plays the script of the recipe with the very parser of `agentengine`, and wants all that it
//! expects, no fault in the log, and the same once more. So nothing in a recipe is only believed.
// The parser of scripts belongs to the program `agentengine`, and not all of it is of use here.
#[allow(dead_code)]
#[path = "../../../../crates/cli/src/args.rs"]
mod args;
#[allow(dead_code)]
#[path = "../../../../crates/cli/src/closest.rs"]
mod closest;
#[allow(dead_code)]
#[path = "../../../../crates/cli/src/names.rs"]
mod names;
#[allow(dead_code)]
#[path = "../../../../crates/cli/src/problem.rs"]
mod problem;
#[allow(dead_code)]
#[path = "../../../../crates/cli/src/step.rs"]
mod step;
#[allow(dead_code)]
#[path = "../../../../crates/cli/src/wish.rs"]
mod wish;
#[allow(dead_code)]
#[path = "../../../../crates/cli/src/words.rs"]
mod words;

/// What the parser asks for, to tell a command from a step.
const COMMANDS: &[&str] = &["run", "restart", "do", "try", "check", "critic", "test"];

/// What a piece is. The modules of the pieces themselves are in `kit`, as in every game.
#[allow(dead_code)]
#[path = "../../../../crates/cli/src/kit.rs"]
mod kit_files;
pub mod proof;
#[allow(dead_code)]
pub mod recipes;
