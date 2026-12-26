//! A new game builds, runs and passes its own test.
use crate::helper::{CRATES, Project, says};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

fn a_new_game_runs_at_once(kind: &str, walk: &str) {
    let place = Project::empty();
    // Both are built in one folder, where cargo tells programs apart by the name of their package.
    let name = format!("big{}-ball", kind.trim_start_matches('-'));
    let engine = Path::new(CRATES).join("..");
    let said = place.good(&["new", &name, kind, "--engine", &engine.to_string_lossy()]);
    says(&said, &[&format!("made {name}, a game in "), &format!("next: cd {name} && agentengine run")]);
    says(&place.bad(1, &["new", &name]), &["is not empty: `"]);
    let mut game = Project::empty();
    game.root = place.root.join(&name);
    game.lock();
    // The whole engine, where the other tests do not wait for it.
    game.builds = "new-games";
    // The first build takes in the whole engine: the call says so in time, and the next one waits for the rest.
    let script = format!("until world/player/*/on_ground; {walk} --for 60; state taken; shot a.png; describe commands");
    let said = game.good(&["run", &script, "--timeout", "600"]);
    let runs = format!("{name} runs without a window, held at tick 0");
    let parts = [&*runs, "taken = 1", "a.png", "Walk during this tick"];
    says(&said, &parts);
    assert!(game.root.join("a.png").metadata().unwrap().len() > 10_000);
    says(&game.good(&["restart", "hash"]), &["goes on", "held at tick "]);
    // It moves well, and the curves of that can be seen.
    let script = format!("motion {{ {walk} --for 60; step 30 }} --check --plot b.png");
    says(&game.good(&["do", &script]), &["camera   ok   it follows `player` evenly", "figures  ok", "b.png"]);
    assert!(game.root.join("b.png").metadata().unwrap().len() > 10_000);
    let said = game.bad(1, &["motion", "expect 1 == 2"]);
    says(&said, &["expect 1 == 2"]);
    // Each input tells its way, also afterwards, and asking changes nothing.
    let hash = game.good(&["hash"]);
    let said = game.good(&["try", "trace { press space; step 30; press k; step 5 }"]);
    says(&said, &["space, tick ", "free -> jump -> asked for -> command jump", "works after 1 tick"]);
    says(&said, &["k, tick ", "no action has this key", "jump = space"]);
    assert_eq!(game.good(&["hash"]), hash);
    game.good(&["do", "press space; step 20"]);
    says(&game.good(&["trace", "--last", "30"]), &["space, tick ", "command jump", "works after 1 tick"]);
    // What a picture is made of, and nothing is wrong in a new game.
    let made = game.good(&["passes", "c.png"]);
    match kind {
        "--space" => {
            says(&made, &["c.png (", "nothing wrong was found in albedo, normal, roughness, lighting, depth, overdraw"])
        }
        _ => says(&made, &["c.png (", "a flat game has no light"]),
    }
    // The critic knows what every new game has, and plays in games of its own.
    let hash = game.good(&["hash"]);
    let said = game.good(&["critic", &format!("{walk} --for 60; step 60"), "--timeout", "600"]);
    let new = "still what `agentengine new` has written";
    says(&said, &["nothing bad", new, "assets/scenes/main.toml", "critic.png"]);
    assert_eq!(game.good(&["hash"]), hash);
    says(&game.good(&["test", "--timeout", "600"]), &["1 test of cargo, 1 script passed"]);
    says(&game.good(&["check", "--timeout", "600"]), &["ok: the code compiles"]);
    // A model before it is in the game, and one that is not there.
    let hood = Path::new(CRATES).join("../kits/character/skeleton/assets/models/skeleton-hood.glb");
    let said = game.good(&["check", "--model", &hood.to_string_lossy(), "--timeout", "600"]);
    says(&said, &["skeleton-hood.glb, not in the game yet\nsize: ", "\ntriangles: ", "\ndraws: 1 for each copy"]);
    says(
        &game.bad(1, &["check", "--model", "hood", "--timeout", "600"]),
        &["assets/hood: there is no such file", "fix: "],
    );
    if kind == "--space" {
        the_look_is_measured_where_the_file_says(&game);
    }
    // Also a scene that nobody has played.
    game.write("assets/scenes/cave.toml", "[entities.wall]\nmesh = { box = {} }\nmaterial = \"roock\"\n");
    let said = game.bad(1, &["check", "--timeout", "600"]);
    says(&said, &["assets/scenes/cave.toml:3: ", "there is no material `roock`"]);
    game.good(&["quit"]);

    // The build for players has no server in it, and compiles.
    let builds = Path::new(env!("CARGO_TARGET_TMPDIR")).join(game.builds);
    let cargo = |what: &[&str], features: &[&str]| {
        // Not the path of the one that built this test: without `rustup` in front, a package of another author chooses
        // the version of Rust that lies beside it.
        let mut cargo = std::process::Command::new("cargo");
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

/// The same file tells the same another day, whatever game runs then.
fn the_look_is_measured_where_the_file_says(game: &Project) {
    let look = |more: &[&str]| game.good(&[&["critic", "--look"], more, &["--timeout", "600"]].concat());
    std::fs::copy(game.root.join("assets/scenes/main.toml"), game.root.join("assets/scenes/dunes.toml")).unwrap();
    game.write("tests/look.play", "start --scene dunes --seed 5\nstep 5\n");
    says(&look(&["--from", "a.png", "tests/look.play"]), &["wrote assets/lookdev.toml", "`dunes` at tick 5"]);
    says(&look(&[]), &["`dunes` at tick 5"]);
    says(&look(&["--scene", "main"]), &["`main` at tick 5"]);
    // A new file takes over where the game is that runs, and from then on that is no matter.
    std::fs::remove_file(game.root.join("assets/lookdev.toml")).unwrap();
    game.good(&["do", "scene dunes"]);
    says(&look(&["--from", "a.png", "step 3"]), &["`dunes` at tick 3"]);
    game.edit("assets/lookdev.toml", "start --scene dunes; ", "");
    says(&look(&[]), &["`main` at tick 3"]);
}

#[test]
fn a_new_flat_game_runs_at_once() {
    a_new_game_runs_at_once("--flat", "send walk 1");
}
#[test]
fn a_new_game_in_space_runs_at_once() {
    a_new_game_runs_at_once("--space", "send walk x=0 y=1");
}

/// What `agentengine new --start` makes is a game of its own, that builds, runs and passes its tests.
fn a_start_is_a_whole_game(place: &Project, start: &str, builds: &'static str) {
    let name = format!("my-{start}");
    let engine = Path::new(CRATES).join("..");
    place.good(&["new", &name, "--engine", &engine.to_string_lossy(), "--start", start]);
    let mut game = Project::empty();
    game.root = place.root.join(&name);
    game.lock();
    game.builds = builds;
    says(&game.good(&["run", "step 60", "--timeout", "600"]), &[&name, " runs without a window", "tick 60"]);
    says(&game.good(&["test", "--timeout", "600"]), &["ok: "]);
    says(&game.good(&["check", "--timeout", "600"]), &["ok: the code compiles"]);
}

/// The smallest of them. The tests of the package `kits` hold the code of all of them.
#[test]
fn a_new_game_from_a_starting_point_passes_its_own_tests() {
    a_start_is_a_whole_game(&Project::empty(), "puzzle", "new-games");
}

#[test]
#[ignore = "builds a game from every starting point, for minutes: see `Before a commit` in AGENTS.md"]
fn a_new_game_from_each_starting_point_passes_its_own_tests() {
    let place = Project::empty();
    let names = std::fs::read_dir(Path::new(CRATES).join("../kits/start")).unwrap().flatten();
    let names: Vec<String> = names.map(|start| start.file_name().to_string_lossy().into_owned()).collect();
    // The first one builds the engine, and the others go on from copies of that: one build at a time is in a folder.
    a_start_is_a_whole_game(&place, &names[0], "new-games");
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let copy = |lane: &str| {
        let _ = std::fs::remove_dir_all(folder.join(lane));
        // Where a copy costs time and space there is one lane.
        let mut cp = std::process::Command::new("cp");
        cp.arg("-cRp").arg(folder.join("new-games")).arg(folder.join(lane));
        cfg!(target_os = "macos") && cp.status().is_ok_and(|status| status.success())
    };
    let next = AtomicUsize::new(1);
    let work = |lane| {
        while let Some(start) = names.get(next.fetch_add(1, Relaxed)) {
            a_start_is_a_whole_game(&place, start, lane);
        }
    };
    std::thread::scope(|scope| {
        for lane in ["new-games-2", "new-games-3", "new-games-4"].into_iter().filter(|lane| copy(lane)) {
            scope.spawn(move || {
                work(lane);
                std::fs::remove_dir_all(folder.join(lane)).unwrap();
            });
        }
        work("new-games");
    });
}

/// A repository with a page and the tools of an agent is a good place, and keeps both.
#[test]
fn a_game_in_a_repository_gives_agents_its_tools() {
    let place = Project::empty();
    place.write("README.md", "Mine.\n");
    place.write(".mcp.json", "{\"mcpServers\": {\"docs\": {\"url\": \"https://example.com\"}}}");
    let said = place.good(&["new", ".", "--engine", "https://example.com/engine#12"]);
    says(&said, &["made ball, ", ".mcp.json, .cursor/mcp.json, .codex/config.toml", "next: agentengine run"]);
    let read = |file: &str| std::fs::read_to_string(place.root.join(file)).unwrap();
    assert_eq!(read("README.md"), "Mine.\n");
    let servers: serde_json::Value = serde_json::from_str(&read(".mcp.json")).unwrap();
    assert_eq!(servers["mcpServers"]["docs"]["url"], "https://example.com");
    // By its name, because these tests have it in the PATH.
    assert_eq!(servers["mcpServers"]["agentengine"]["command"], "agentengine");

    // One that is gone is told, and named again.
    place.edit(".mcp.json", "\"agentengine\",", "\"/no/agentengine\",");
    says(&place.call(&["doctor"], "").1, &["BAD  mcp: .mcp.json: `/no/agentengine` is not there", "mcp --setup"]);
    says(&place.good(&["mcp", "--setup"]), &[".mcp.json, "]);
    says(&place.call(&["doctor"], "").1, &["ok   mcp: .mcp.json, .cursor/mcp.json, .codex/config.toml"]);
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
