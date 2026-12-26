//! What a change of the code does.
use crate::helper::{Project, says, wait_until};

#[test]
fn a_restart_keeps_the_situation() {
    let game = Project::new();
    game.good(&["run", "--seed", "7", "step 30; send push 1; step 5"]);
    let first = game.games();
    game.edit("src/main.rs", "const JUMP: f64 = 3.0", "const JUMP: f64 = \"x\"");
    let said = game.bad(5, &["restart", "step 5"]);
    says(
        &said,
        &[
            "error: 1 error in the build\nerror[E0308] src/main.rs:",
            "expected `f64`, found `&str`\n  | const JUMP: f64 = \"x\";",
            "the old game goes on",
        ],
    );
    says(&game.bad(5, &["run"]), &["E0308", "the old game goes on"]);

    // It builds, but cannot read the state.
    game.edit("src/main.rs", "const JUMP: f64 = \"x\"", "const JUMP: f64 = 6.0");
    game.edit("src/main.rs", "const FORMAT: u64 = 1", "const FORMAT: u64 = 2");
    says(
        &game.bad(4, &["restart"]),
        &["a save of format 1, not 2", "the old game goes on", "`agentengine run` starts from the beginning"],
    );
    assert_eq!(game.games(), first);
    says(&game.good(&["state", "seed", "ball/at"]), &["tick 35\nseed = 7\nball/at = 0.08333333\n"]);

    // A new field gets its default, and everything else stays.
    game.edit("src/main.rs", "const FORMAT: u64 = 2", "const FORMAT: u64 = 1");
    game.edit("src/main.rs", "    pub seed: u64,", "    pub seed: u64,\n    pub wind: f64,");
    game.edit("src/main.rs", "clicks: 0, seed: 0 }", "clicks: 0, seed: 0, wind: 0.5 }");
    let said = game.good(&["restart", "send jump; step; state ball/rise seed wind"]);
    says(
        &said,
        &["ball goes on without a window, held at tick 35", "tick 36\nball/rise = 5.8365\nseed = 7\nwind = 0.5\n"],
    );
    assert!(game.games().len() == 1 && game.games() != first);
    // And again, with the options of the first start.
    says(&game.good(&["restart", "state seed"]), &["tick 36", "seed = 7"]);

    // One that never draws stays so.
    says(
        &game.good(&["run", "--no-gpu", "step 2"]),
        &["ball runs without a window and a graphics card, held at tick 0"],
    );
    says(&game.good(&["restart"]), &["goes on without a window and a graphics card, held at tick 2"]);
    says(&game.bad(2, &["run", "--no-gpu", "--window"]), &["a window needs the graphics card"]);
    game.write("blind.play", "start --no-gpu\nstep 5\n");
    for words in [&["critic", "--no-gpu"][..], &["critic", "blind.play"], &["critic", "--look", "--no-gpu"]] {
        says(&game.bad(2, words), &["the critic judges pictures", "leave out `--no-gpu`"]);
    }

    // `run` starts anew in its place.
    says(&game.good(&["run", "state seed wind"]), &["held at tick 0", "seed = 0"]);
    assert_eq!(game.games().len(), 1);
    says(&game.good(&["run", "--beside"]), &["held at tick 0"]);
    assert_eq!(game.games().len(), 2);
}

#[test]
fn a_restart_keeps_a_game_in_a_window_held_or_going() {
    let game = Project::new();
    says(&game.good(&["run", "--window"]), &["runs in a window, running from tick "]);
    says(&game.good(&["restart"]), &["goes on in a window, running from tick "]);
    game.good(&["pause"]);
    says(&game.good(&["restart"]), &["goes on in a window, held at tick "]);
}

#[test]
fn a_build_that_takes_long_goes_on_alone() {
    let game = Project::new();
    // It runs again after each change of a file.
    game.write("build.rs", "fn main() { std::thread::sleep(std::time::Duration::from_secs(3)); }\n");
    // As `new` leaves it, for a build ahead after the first `run`.
    let ahead = || std::fs::read_to_string(game.root.join(".x/tool/ahead")).ok();
    std::fs::create_dir_all(game.root.join(".x/tool")).unwrap();
    game.write(".x/tool/ahead", "");
    says(
        &game.bad(6, &["run", "--timeout", "1", "step 3; state seed"]),
        &["not done yet after ", "nothing is wrong: ", "`agentengine wait`"],
    );
    assert!(game.games().is_empty());
    // Whoever waits gets the whole answer, once.
    says(&game.good(&["wait"]), &["run \"step 3; state seed\":\nball", "runs without a window", "tick 3\nseed = 0"]);
    says(&game.good(&["wait"]), &["nothing goes on here"]);
    assert_eq!(game.games().len(), 1);
    // It has begun although the one who called `run` was gone, and the next build ends it.
    assert!(ahead().is_some_and(|number| number.parse::<u32>().is_ok()));
    // So does its end when it is none.
    game.edit("src/main.rs", "const JUMP: f64 = 3.0", "const JUMP: f64 = \"x\"");
    game.bad(6, &["restart", "--timeout", "1"]);
    says(&game.bad(5, &["wait"]), &["restart:", "E0308", "the old game goes on"]);
    assert_eq!(ahead(), None);
}

#[test]
fn a_check_finds_every_mistake_at_once() {
    let game = Project::new();
    says(&game.good(&["check"]), &["ok: the code compiles; 2 data files parse, and the game reads its files"]);
    says(&game.bad(1, &["check", "--model", "hood.glb"]), &["this game has no models", "fix: "]);
    game.write("scenes/bad.toml", "[ball]\nheight = = 3\n");
    game.write("scenes/wrong.toml", "[ball]\nheigth = 3\n");
    game.edit("src/main.rs", "fn burst(", "fn unused() {}\n\nfn burst(");
    let said = game.bad(1, &["check"]);
    says(
        &said,
        &[
            "warning[dead_code] src/main.rs:",
            "`unused` is never used",
            "scenes/bad.toml:2: ",
            "in `height = = 3`",
            "scenes/wrong.toml:1: ",
            "`heigth`",
            "did you mean `height`?",
            "in the files of the game",
        ],
    );
    assert_eq!(said.matches("bad.toml").count(), 1, "{said}");
    // Also when the code does not compile.
    game.edit("src/main.rs", "fn unused() {}", "fn unused() { 1 }");
    says(&game.bad(5, &["check"]), &["scenes/bad.toml:2: ", "error[E0308] src/main.rs:"]);
    // It ran apart, and has left nothing.
    assert!(game.games().is_empty() && !game.root.join(".x/aside").read_dir().unwrap().any(|_| true));
    wait_until("no file of it is left", || !game.root.join(".x/run").exists() || game.games().is_empty());
}

#[test]
fn a_folder_without_a_game_says_so() {
    let game = Project::empty();
    says(&game.bad(5, &["run"]), &["could not find `Cargo.toml`", "`agentengine new NAME`"]);
    game.write("Cargo.toml", "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[workspace]\n");
    std::fs::create_dir(game.root.join("src")).unwrap();
    game.write("src/lib.rs", "");
    says(&game.bad(2, &["run"]), &["there is no program to start here"]);
    game.write("src/main.rs", "fn main() { println!(\"hello\") }");
    says(
        &game.bad(4, &["run"]),
        &["the game ended before it answered", "Its last output:\n  hello", "has to serve the socket"],
    );
}
