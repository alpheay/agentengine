//! A new game builds, runs and passes its own test.
use crate::helper::{CRATES, Project, says};
use std::path::Path;

fn a_new_game_runs_at_once(kind: &str, walk: &str) {
    let place = Project::empty();
    let engine = Path::new(CRATES).join("..");
    let said = place.good(&["new", "big-ball", kind, "--engine", &engine.to_string_lossy()]);
    says(&said, &["made big-ball, a game in ", "next: cd big-ball && agentengine run"]);
    says(&place.bad(1, &["new", "big-ball"]), &["is not empty"]);
    let mut game = Project::empty();
    game.root = place.root.join("big-ball");
    game.lock();
    // The whole engine, where the other tests do not wait for it.
    game.builds = "new-games";
    // The first build takes in the whole engine: the call says so in time, and the next one waits for the rest.
    let script = format!("until world/player/*/on_ground; {walk} --for 60; state taken; shot a.png; describe commands");
    let said = game.good(&["run", &script, "--timeout", "600"]);
    let parts = ["big-ball runs without a window, held at tick 0", "taken = 1", "a.png", "Walk during this tick"];
    says(&said, &parts);
    assert!(game.root.join("a.png").metadata().unwrap().len() > 10_000);
    says(&game.good(&["restart", "hash"]), &["goes on", "held at tick "]);
    says(&game.good(&["test", "--timeout", "600"]), &["1 test of cargo, 1 script passed"]);
    says(&game.good(&["check", "--timeout", "600"]), &["ok: the code compiles"]);
    game.good(&["quit"]);

    // The build for players has no server in it, and compiles.
    let builds = Path::new(env!("CARGO_TARGET_TMPDIR")).join(game.builds);
    let cargo = |what: &[&str], features: &[&str]| {
        let mut cargo = std::process::Command::new(env!("CARGO"));
        cargo.env_remove("CARGO_TARGET_DIR").env("CARGO_BUILD_BUILD_DIR", &builds).args(what).arg("--offline");
        let out = cargo.args(features).current_dir(&game.root).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    let (tree, players) =
        (["tree", "--edges", "normal", "--prefix", "none"], ["--no-default-features", "--features", "packaged"]);
    assert!(cargo(&tree, &[]).contains("agentengine-remote"));
    let parts = cargo(&tree, &players);
    assert!(parts.contains("agentengine-game") && !parts.contains("agentengine-remote"), "{parts}");
    cargo(&["check"], &players);
}

#[test]
fn a_new_flat_game_runs_at_once() {
    a_new_game_runs_at_once("--flat", "send walk 1");
}
#[test]
fn a_new_game_in_space_runs_at_once() {
    a_new_game_runs_at_once("--space", "send walk x=0 y=1");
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
    says(&manifest, &["agentengine-game = { git = \"https://example.com/engine\", rev = \"12\", "]);
}
