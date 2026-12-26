//! Scripts, pictures, recordings and tests.
use crate::helper::{Project, says};
use std::process::Stdio;

#[test]
fn a_round_is_one_call() {
    let game = Project::new();
    let said = game.good(&["run", "until ball/on_floor; send jump; step 20; state ball/height ball/rise; shot"]);
    says(
        &said,
        &[
            "ball runs without a window, held at tick 0 (built in ",
            "tick 27 after 27 steps: ball/on_floor = true\ntick 47\nball/height = 0.42775\nball/rise = -0.27\n",
            ".x/shots/t47.png",
        ],
    );
    // What a later call says stands for itself, and nothing is said twice.
    assert_eq!(game.good(&["step"]), "tick 48\n");
    assert_eq!(game.good(&["send", "push", "2"]), "tick 48: the next tick takes it\n");
    assert_eq!(game.good(&["step", "30", "--diff", "ball/at"]), "tick 78\nball/at: 0 -> 1\n");
    let table = [
        "tick 93",
        "tick  ball/at",
        "78    1",
        "85    1.2333",
        "92    1.4667",
        "93    1.5",
        "unchanged: ball/rise = 0",
        "",
    ];
    assert_eq!(game.good(&["step", "15", "--watch", "ball/at,ball/rise", "--every", "7"]), table.join("\n"));
    says(&game.good(&["state"]), &["coins = {far: {1}}\n"]);
    // What goes away during the steps does not take the table with it.
    let said = game.good(&["until", "coins/far", "gone", "--watch", "ball/at,coins/far/at", "--every", "60"]);
    says(&said, &["1.5      3\n", "3.0333   -\n", "coins/far gone"]);
    // A command that was just sent counts before `until` looks.
    says(&game.good(&["do", "send jump; until ball/on_floor"]), &["after 36 steps"]);
    says(
        &game.good(&["do", "repeat 3 {\n send jump # up\n until ball/on_floor }\nexpect ball/height == 0"]),
        &["1 expectation holds"],
    );
    says(
        &game.good(&["do", "let x = ball/at; step; expect ball/at > $x; set ball {name: big ball}; state ball/name"]),
        &["ball/name = big ball"],
    );
    says(&game.good(&["log", "--level", "warn"]), &["warn: a coin is gone"]);
    let log = game.good(&["log"]);
    says(&log, &["info: the ball lands", "other details: `--level debug`", "output, from ", "ball starts with seed 0"]);
    assert!(!log.contains("a thud"), "{log}");
    says(&game.good(&["log", "--level", "debug"]), &["debug: a thud"]);
    says(&game.good(&["press", "space", "--for", "3"]), &["tick "]);
    // It does not know the word, only keys that go down and up.
    says(&game.good(&["do", "hold space; step 3; release space"]), &["tick "]);
    says(&game.good(&["call", "keys"]), &["space", "down: true", "down: false"]);
    says(&game.good(&["act", "menu/start", "click"]), &["done"]);
    says(&game.good(&["ui"]), &["  start  button \"1 clicks\""]);
    says(&game.good(&["call", "where", "a=1"]), &["given = {a: 1}"]);
    says(&game.good(&["scene", "arena"]), &["done"]);
    assert!(game.good(&["state", "ball/height"]).ends_with("ball/height = 4\n"));
    says(&game.good(&["reload"]), &["reloaded"]);
    says(&game.good(&["stats"]), &["median", "8 pictures of this moment", "squares  0.25"]);
    says(&game.good(&["stats", "0"]), &["median", "the last picture alone", "squares  0.25"]);
    says(&game.good(&["stats", "3"]), &["3 pictures", "pass     median  worst", "squares  0.25"]);
    says(&game.bad(1, &["state", "ball/heigt", "ball/on_floor"]), &["the others:", "on_floor = ", "did you mean"]);
    says(&game.good(&["until", "ball/on_floor", "in", "[true, 3]"]), &["on_floor = true"]);
    let (code, said) = game.call(&["do", "-"], "step 5\nhash\n");
    assert!(code == 0 && said.contains("\nhash "), "{said}");
    // The quotes can be forgotten.
    says(&game.good(&["do", "until", "ball/on_floor", "--max", "600"]), &["on_floor = true"]);
}

#[test]
fn a_mistake_says_where_it_is() {
    let game = Project::new();
    says(&game.bad(3, &["state"]), &["no game runs in", "fix: `agentengine run`"]);
    game.good(&["run"]);
    let said = game.bad(1, &["do", "step 5; expect ball/height > 100; shot; state; step; step; step"]);
    says(
        &said,
        &[
            "error: step 2 of 7 (line 1) `expect ball/height > 100`: expected",
            "at tick 5 it is 0.959125\n",
            "not run: shot; state; step; 2 more",
        ],
    );
    // Nothing runs when a later line cannot be read.
    game.write("script.play", "step 5\n\nstpe 3\n");
    says(&game.bad(2, &["do", "script.play"]), &["line 3, `stpe 3`: there is no step", "did you mean `step`?"]);
    says(&game.good(&["hash"]), &["tick 5\n"]);
    let said = game.bad(1, &["do", "repeat 9 { step 2; expect ball/height > 0.9 }"]);
    says(&said, &["`repeat 9", "round 2 of 9, step 2 of 2 (line 1) `expect ball/height > 0.9`"]);
    says(&game.bad(1, &["until", "ball/at", ">", "5", "--max", "100"]), &["did not come true in 100 ticks: it is 0"]);
    // Something else comes first, and the ball lies there for whoever wants to look.
    let said = game.bad(1, &["until", "ball/at", ">", "5", "--unless", "ball/height", "<", "0.9", "--max", "100"]);
    says(&said, &["`ball/height < 0.9` came first, at tick ", "`ball/at > 5` had not come true", "the game stands at"]);
    says(&game.bad(1, &["state", "bal"]), &["did you mean `ball`?"]);
    says(&game.bad(1, &["set", "ball/height", "-3"]), &["ball/height", "at least 0"]);
    says(&game.bad(1, &["send", "jmp"]), &["did you mean `jump`?"]);
    says(&game.bad(1, &["shot", "--view", "nope"]), &["there is no view `nope`", "ball, far"]);
    says(&game.bad(1, &["call", "dance"]), &["unknown verb `dance`"]);
    says(&game.bad(2, &["satte"]), &["did you mean `state`?"]);
    says(&game.bad(2, &["step", "--wath", "ball"]), &["no option `--wath`", "did you mean `--watch`?"]);
    says(&game.bad(1, &["load", "nothing"]), &["there is no save", "`save nothing`"]);
    let said = game.bad(1, &["--json", "expect", "ball/at", "==", "3"]);
    let error: serde_json::Value = serde_json::from_str(&said).unwrap();
    assert_eq!((&error["error"]["code"], error["error"]["cause"].is_string()), (&1.into(), true));
}

#[test]
fn names_are_compared_as_people_write_them() {
    let game = Project::new();
    game.good(&["run"]);
    let said = game.good(&["do", "expect pushed_by == Nobody; send push 1; until pushed_by == You; expect pushed_by != TheWind; expect pushed_by in [YOU, theWind]"]);
    says(&said, &["tick 1 after 1 step: pushed_by = you\n", "3 expectations hold"]);
    // Nobody waits for what can never be.
    says(&game.bad(1, &["until", "pushed_by", "==", "the_wnd"]), &["is never `the_wnd`", "did you mean `the_wind`?"]);
    says(&game.bad(1, &["expect", "pushed_by", "==", "me"]), &["is never `me`", "nobody"]);
    says(&game.good(&["hash"]), &["tick 1\n"]);
    // A text is what it is.
    says(&game.bad(1, &["expect", "ball/name", "==", "Red"]), &["expected", "it is red"]);
}

#[test]
fn a_script_decides_by_what_is_there() {
    let game = Project::new();
    game.good(&["run"]);
    // It jumps whenever it lies on the floor, until it has come far enough.
    let script = "send push 1\nwhile ball/at < 0.4 --max 50 {\n  if ball/on_floor { send jump } else { step 3 }\n  step\n}\nexpect coins/near there";
    says(&game.good(&["do", script]), &["tick 28 after 7 rounds: ball/at is 0.4666667", "1 expectation holds"]);
    // What was there and is gone ends a loop. What never was there is a mistake.
    says(
        &game.good(&["do", "while coins/near/at > 0 { step 5 }; if coins/near gone { state ball/at }"]),
        &["ball/at = 0.55"],
    );
    says(
        &game.bad(1, &["do", "step; if coins/naer/at > 0 { step }"]),
        &["`if coins/naer/at > 0`", "there is no `naer`", "asks whether"],
    );
    let said = game.bad(1, &["while ball/at > 0 --max 3 { let x = ball/at }"]);
    says(&said, &["it goes on after 3 rounds: ball/at is 0.5", "add a `step 10`"]);
    says(&game.good(&["if ball/at > 100 { step }"]), &["ball/at is 0.5", "nothing is to be done"]);
    says(
        &game.bad(2, &["do", "step 9; if ball/at { stpe }"]),
        &["there is no step `stpe`", "Nothing of the script has run"],
    );
}

/// This one has a frame of its own around the engine, and knows only how to draw one picture.
#[test]
fn a_game_that_takes_no_films_is_filmed_all_the_same() {
    let game = Project::new();
    let said = game.good(&["run", "film a.png { until ball/on_floor --max 100; step 40 }; hash"]);
    says(&said, &["/a.png (", "12 of ", "the whole picture"]);
    says(&game.good(&["film", "step 9", "--every", "4"]), &["3 of 10 ticks"]);
    let said = game.bad(1, &["film", "step 20; expect ball/height > 90"]);
    says(&said, &["ball/height", "until then:", "of 21 ticks"]);
    says(&game.bad(1, &["film", "--last", "5s"]), &["does not remember", "film { step 300 }"]);
    let said = game.bad(1, &["trace", "send jump; step 9"]);
    says(&said, &["this game cannot tell what came of an input", "`try \"press KEY; step 30\"`"]);
    let left = std::fs::read_dir(game.root.join(".x/film")).unwrap().count();
    assert_eq!(left, 0, "its pictures are only for the strip");
    if cfg!(target_os = "macos") {
        says(&game.good(&["film", "step 60", "jump", "--clip"]), &["/.x/shots/jump.mp4, ", "1.0 s, 30 a second"]);
        assert!(game.root.join(".x/shots/jump.mp4").is_file());
    }
}

#[test]
fn a_bot_plays_as_a_step_of_a_script() {
    let game = Project::new();
    game.good(&["run"]);
    // It answers in parts, and is no reason to say nothing of the others.
    let said = game.good(&["do", "repeat 2 { bot 10s --skill good }; state ball/at"]);
    says(&said, &["tick 2: a bot that is `good` has won after 0 s\n    3   0:00  won\ntick 4: a bot", "ball/at = 0"]);
    says(&game.bad(2, &["bot soon"]), &["`soon`"]);
}

/// As in `agentengine do SCRIPT | head -1`.
#[test]
fn a_script_goes_on_when_nobody_reads_it() {
    let game = Project::new();
    game.good(&["run"]);
    let unread = |script: &str| {
        let mut command = game.command(&["do", script]);
        let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        drop((child.stdout.take(), child.stderr.take()));
        child.wait().unwrap().code()
    };
    assert_eq!(unread("state; state; step 40"), Some(0));
    assert_eq!(unread("state; step 2; expect ball/at == 9; step 100"), Some(1));
    says(&game.good(&["hash"]), &["tick 42\n"]);
}

#[test]
fn a_block_without_steps_ends_too() {
    let game = Project::new();
    game.good(&["run"]);
    let said = game.bad(6, &["--timeout", "1", "do", "repeat 100000000 { let x = ball/at }; step"]);
    says(&said, &["the time is over: ", " of 100000000 rounds are done", "not run: step", "`--timeout 600`"]);
}

#[test]
fn a_try_that_cannot_be_leaves_the_game_alone() {
    let game = Project::new();
    game.good(&["run", "step 30; resume"]);
    let runs = || {
        says(&game.good(&["list"]), &["runs"]);
        assert!(!game.good(&["hash"]).contains("interrupted"));
    };
    says(&game.bad(1, &["try", "step", "--diff", "bal"]), &["did you mean `ball`?"]);
    runs();
    // The folder for the state is none.
    std::fs::remove_dir_all(game.root.join(".x/saves")).unwrap();
    game.write(".x/saves", "");
    game.bad(1, &["try", "step"]);
    runs();
    std::fs::remove_file(game.root.join(".x/saves")).unwrap();
    // Going back is no command, so the recording would prove nothing.
    game.good(&["do", "pause; record start tests/a.replay; step 5"]);
    says(&game.bad(1, &["try", "step 5"]), &["a recording is running", "`record stop` first"]);
    game.good(&["do", "step 5; record stop"]);
    says(&game.good(&["replay", "tests/a.replay"]), &["the recording agrees"]);
}

#[test]
fn a_try_changes_nothing() {
    let game = Project::new();
    game.good(&["run", "step 30"]);
    let hash = game.good(&["hash"]);
    let said = game.good(&["try", "send jump; step 10"]);
    assert_eq!(
        said,
        "tick 40\nball/height: 0 -> 0.350125\nball/rise: 0 -> 1.365\nball/on_floor: true -> false\nback at tick 30\n"
    );
    let said = game.bad(1, &["try", "step 5; expect ball/height > 9"]);
    says(&said, &["back at tick 30", "error: step 2 of 2"]);
    assert_eq!(game.good(&["hash"]), hash);
    assert!(!game.root.join(".x/saves").read_dir().unwrap().any(|_| true));
}

#[test]
fn pictures_can_be_compared() {
    let game = Project::new();
    let said = game.good(&[
        "run",
        "shot a.png --size 640x360; shot b.png --size 640x360 --overlay physics; shot c --eye 3,0,0; sheet ball,far",
    ]);
    let same = "(640x360, ~299 tokens)\n";
    says(
        &said,
        &[
            &format!("/a.png {same}"),
            &format!("/b.png {same}"),
            "/.x/shots/c.png (",
            "/t0-sheet.png (320x360, ~156 tokens)\n",
        ],
    );
    says(&game.good(&["compare", "a.png", "a.png"]), &["equal"]);
    says(&game.bad(1, &["compare", "a.png", "b.png", "--out", "d.png"]), &["pixels differ", "/d.png"]);
    says(&game.bad(1, &["compare", "a.png", "c"]), &["640", "320"]);
    // Pictures that exist lie side by side, also when no game runs.
    game.good(&["quit"]);
    says(&game.good(&["sheet", "a.png", "c.png"]), &["2 pictures in ", "/.x/shots/sheet.png ("]);
    says(&game.good(&["sheet", "*.png", "--out", "all"]), &["3 pictures in ", "/shots/all.png"]);
    says(&game.bad(1, &["sheet", "a.png", "b.png", "e.png"]), &["no picture `e.png`", "`--out e.png`"]);
    let size = |name: &str| {
        png::Decoder::new(std::io::BufReader::new(std::fs::File::open(game.root.join(name)).unwrap()))
            .read_info()
            .unwrap()
            .info()
            .size()
    };
    assert_eq!((size("a.png"), size("d.png"), size(".x/shots/t0-sheet.png")), ((640, 360), (640, 360), (320, 360)));
}

#[test]
fn recordings_and_scripts_are_tests() {
    let game = Project::new();
    let said = game.good(&["run", "until ball/on_floor"]);
    says(&said, &["tick 27"]);
    let said = game.good(&["record", "tests/jump.replay", "send jump; step 60"]);
    says(&said, &["tick 87\n", "tests/jump.replay: neither won nor lost at its end, tick 87\n"]);
    // What is no win is not written, and the old file stays.
    game.good(&["do", "save first"]);
    let said = game.bad(1, &["record", "tests/jump.replay", "step 5", "--won", "--replace"]);
    says(&said, &["the game is not won at tick 92, so nothing was recorded"]);
    assert!(game.root.join("tests/jump.replay").is_file() && !game.root.join("tests/jump.replay.new").exists());
    let said = game.good(&["record", "won.replay", "send push 9; step 60", "--won"]);
    says(&said, &["won.replay: won at tick 152"]);
    game.good(&["record", "won.replay", "step 5", "--won", "--replace"]);
    assert!(!game.root.join("won.replay.new").exists());
    game.good(&["do", "load first"]);
    says(&game.bad(1, &["record", "tests/jump.replay", "step"]), &["already exists", "`--replace`"]);
    says(&game.good(&["replay", "tests/jump.replay"]), &["the recording agrees", "61"]);
    // Its first line is `start --scene arena`, so it gets a game of its own and the one that runs stays where it is.
    let said = game.good(&["record", "falls.replay", "tests/falls.play"]);
    says(&said, &["tick 54 after 54 steps", "3 expectations hold", "neither won nor lost at its end, tick 84"]);
    says(&game.good(&["replay", "falls.replay"]), &["the recording agrees"]);
    game.good(&["step"]);
    game.good(&["record", "other.replay", "send push 1; step 5"]);
    says(&game.bad(1, &["compare", "tests/jump.replay", "other.replay"]), &["no tick has a hash in both"]);
    game.good(&["do", "save once; step 5; record start x.replay; step 5; record stop; load once; step 5; send push 1; record start y.replay; step 5; record stop"]);
    says(&game.bad(1, &["compare", "x.replay", "y.replay"]), &["differ from tick 99 on; tick 98 still agrees"]);
    says(&game.good(&["test"]), &["ok: 1 test of cargo, 1 script, 1 recording passed in"]);
    says(&game.good(&["test", "falls"]), &["1 script passed"]);

    says(&game.bad(1, &["test", "flies"]), &["no test, script or recording has `flies` in its name"]);
    // One without a picture leaves the graphics card closed. What it was told is only seen when it fails.
    for (picture, late) in [("", "late_card = true"), ("; shot", "late_card = false")] {
        game.write("tests/told.play", &format!("call where; expect clicks == 9{picture}\n"));
        says(&game.bad(1, &["test", "told"]), &["FAILED tests/told.play", late]);
    }
    std::fs::remove_file(game.root.join("tests/told.play")).unwrap();

    // A change of the behaviour makes all three fail, and each says how.
    game.edit("src/main.rs", "9.81", "0.81");
    game.edit("tests/falls.play", "until ball/on_floor", "until ball/on_floor --max 60");
    let said = game.bad(1, &["test"]);
    says(
        &said,
        &[
            "FAILED tests::it_falls\n  src/main.rs:",
            "FAILED tests/falls.play: step 2 of ",
            "`until ball/on_floor --max 60`",
            "FAILED tests/jump.replay: ",
            "differs = 28",
            "error: 3 failed",
            "`agentengine record --again tests/jump.replay`",
        ],
    );
    // Then that is what it does. Nothing proves a recording that something else than a command has changed.
    std::fs::copy(game.root.join("x.replay"), game.root.join("tests/x.replay")).unwrap();
    std::fs::write(game.root.join("tests/x.replay.edited"), "set ball/at 2").unwrap();
    let old = std::fs::read(game.root.join("tests/jump.replay")).unwrap();
    let said = game.bad(1, &["record", "--again"]);
    says(
        &said,
        &[
            "tests/jump.replay: another way, first seen at tick 28",
            "The recording expects this from now on. If it is wrong, put .x/recordings/",
            "-jump.replay back",
            "error: tests/x.replay: `set ball/at 2` has changed the state",
        ],
    );
    assert_ne!(std::fs::read(game.root.join("tests/jump.replay")).unwrap(), old);
    assert!(!game.root.join("tests/jump.replay.new").exists());
    says(&game.good(&["record", "--again", "tests/jump.replay"]), &["tests/jump.replay: the same as before\n"]);
    says(&game.good(&["replay", "tests/jump.replay"]), &["agrees"]);
    says(&game.bad(1, &["record", "--again", "tests/jmp.replay"]), &["there is no recording"]);
    // The game that is played had no part in it.
    says(&game.good(&["list"]), &["held"]);
    assert_eq!(game.games().len(), 1);
    assert!(!game.root.join(".x/aside").read_dir().unwrap().any(|_| true));
}
