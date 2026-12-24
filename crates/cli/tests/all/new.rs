//! A new game builds, runs and passes its own test.
use crate::helper::{CRATES, Project, says};
use std::path::Path;

#[test]
fn a_new_game_runs_at_once() {
    for (kind, axes) in [("--flat", "[0.08333334, 0]"), ("--space", "[0.08333334, 0, 0]")] {
        let place = Project::empty();
        let engine = Path::new(CRATES).join("..");
        let said = place.good(&["new", "big-ball", kind, "--engine", &engine.to_string_lossy()]);
        says(&said, &["made big-ball, a game in ", "next: cd big-ball && agentengine run"]);
        let mut game = Project::empty();
        game.root = place.root.join("big-ball");
        game.lock();
        let said = game.good(&["run", "send push right; step; state player/position; describe"]);
        says(
            &said,
            &[
                "big-ball runs without a window, held at tick 0",
                &format!("player/position = {axes}"),
                "Gives the player a push.",
            ],
        );
        says(&game.good(&["restart", "hash"]), &["goes on", "held at tick 1"]);
        says(&game.good(&["test"]), &["0 tests of cargo, 1 script passed"]);
        says(&game.good(&["check"]), &["ok: the code compiles"]);
        says(&place.bad(1, &["new", "big-ball"]), &["is not empty"]);
        game.good(&["quit"]);
    }
}

#[test]
fn a_bad_name_or_engine_is_told() {
    let place = Project::empty();
    says(&place.bad(2, &["new", "4ball"]), &["cannot name a game", "start with a letter"]);
    says(&place.bad(2, &["new", "ball", "--engine", "."]), &["there is no Agent Engine in", "`git`, `submodule`"]);
    says(&place.bad(1, &["new", "ball", "--engine", "submodule=file:///nowhere"]), &["git submodule: "]);
    // The place is free for the next try.
    says(&place.good(&["new", "ball", "--engine", "https://example.com/engine#12"]), &["made ball", "at 12"]);
    let manifest = std::fs::read_to_string(place.root.join("ball/Cargo.toml")).unwrap();
    says(&manifest, &["agentengine = { git = \"https://example.com/engine\", rev = \"12\", "]);
}
