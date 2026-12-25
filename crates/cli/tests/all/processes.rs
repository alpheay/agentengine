//! Games that crash, hang, are forgotten or belong to somebody else.
use crate::helper::{Project, says, wait_until};
use serde_json::Value;
use std::process::{Command, Stdio};

/// Whether there is a process with this number that is no zombie.
fn runs(pid: u32) -> bool {
    let list = if cfg!(windows) {
        Command::new("tasklist").args(["/NH", "/FI", &format!("PID eq {pid}")]).output()
    } else {
        Command::new("ps").args(["-o", "pid=,stat=", "-p", &pid.to_string()]).output()
    };
    let text = String::from_utf8_lossy(&list.unwrap().stdout).into_owned();
    text.contains(&pid.to_string()) && !text.contains('Z')
}

#[test]
fn a_panic_is_told_with_its_reason() {
    let game = Project::new();
    game.good(&["run", "step 30"]);
    let said = game.bad(4, &["do", "send push 1; send burst; step 5; state"]);
    says(
        &said,
        &[
            "error: step 3 of 4 (line 1) `step 5`: ball panicked after tick 30: the red ball burst\n  at src/main.rs:",
            " in burst\n",
            " in step\n",
            "last requests: step {\"count\":30}; send {\"command\":{\"push\":1}}; send {\"command\":\"burst\"}; step {\"count\":5}",
            "not run: state",
        ],
    );
    // Whoever comes later hears it too.
    says(&game.bad(3, &["state"]), &["no game runs: ball panicked after tick 30: the red ball burst", "ago"]);
    says(&game.bad(3, &["log"]), &["the last output, from ", "the red ball burst"]);
    // A new game has nothing to do with it.
    game.good(&["run"]);
    // Many call it so, and it is no mistake when the game has ended before.
    says(&game.bad(2, &["do", "stop; step 2"]), &["line 1, `stop`", "put `quit` last"]);
    says(&game.good(&["stop"]), &["ended"]);
    says(&game.good(&["kill"]), &["no game runs"]);
    says(&game.good(&["run", "step 9; quit"]), &["tick 9", "ended"]);
    assert_eq!(game.games(), [0; 0]);
    assert!(!game.bad(3, &["state"]).contains("burst"));
    // `try` leaves a way back to the state before.
    game.good(&["run", "step 9"]);
    let said = game.bad(4, &["try", "send burst; step"]);
    let state = said.split("`--state ").nth(1).unwrap().split('`').next().unwrap();
    says(&game.good(&["run", "--state", state]), &["held at tick 9"]);
}

#[test]
fn a_stuck_game_is_told_from_a_slow_one() {
    let game = Project::new();
    game.good(&["run"]);
    says(&game.bad(6, &["--timeout", "1", "do", "repeat 9 { send nap ms=300; step 1 }"]), &["the time is over: "]);
    says(&game.good(&["hash"]), &["tick "]);
    let said = game.bad(4, &["--timeout", "2", "do", "send hang; step"]);
    says(
        &said,
        &[
            "ball is stuck after tick ",
            "last requests: ",
            "send {\"command\":\"hang\"}; step",
            "`agentengine quit` ends it",
        ],
    );
    says(&game.good(&["list"]), &["stuck"]);
    let pid = game.games()[0];
    says(&game.good(&["quit"]), &["was stuck and ended by force"]);
    wait_until("it is gone", || !runs(pid));
    assert!(game.games().is_empty());
}

#[test]
fn two_games_need_a_name() {
    let game = Project::new();
    game.good(&["run"]);
    game.good(&["run", "--beside", "step 5"]);
    let games = game.games();
    says(&game.bad(3, &["state"]), &["2 games run here: ball (process ", "`--game ", "`, its process"]);
    let of =
        |tick: &str| *games.iter().find(|pid| game.good(&["--game", &pid.to_string(), "hash"]).contains(tick)).unwrap();
    let (first, second) = (of("tick 0"), of("tick 5"));
    says(&game.bad(3, &["--game", "bal", "hash"]), &["no game `bal` runs here", "there is: ball"]);
    says(&game.good(&["quit", "--game", &first.to_string()]), &["ended"]);
    // A script that ends with `quit` means the game that it has played, whoever else runs one here.
    let pid = second.to_string();
    let said = game.good(&["run", "--beside", "step 2; quit"]);
    says(&said, &["held at tick 0", "ended"]);
    assert!(!said.contains(&format!("(process {pid}) ended")), "{said}");
    // The one that is left needs no name.
    says(&game.good(&["hash"]), &["tick 5"]);
    assert_eq!(game.games(), [second]);
    says(&game.good(&["quit", "--all"]), &["ended"]);
    says(&game.good(&["quit", "--all"]), &["no game runs"]);
}

/// Such as `cp -R` to try something out: `.x` comes along, and with it the way to the game.
#[test]
fn a_copy_of_the_folder_has_no_part_in_the_game() {
    let game = Project::new();
    game.good(&["run", "step 5"]);
    let copy = Project::empty();
    crate::helper::copy(&game.root.join(".x"), &copy.root.join(".x"));
    assert_eq!(copy.root.join(".x/run").read_dir().unwrap().count(), 1);
    says(&copy.bad(3, &["step", "100"]), &["no game runs in"]);
    says(&copy.good(&["list"]), &["no game runs"]);
    says(&copy.good(&["quit", "--all"]), &["no game runs"]);
    assert_eq!(game.good(&["step"]), "tick 6\n");
    // A folder that was moved keeps its game, so that somebody can end it.
    let moved = game.root.with_file_name("moved");
    std::fs::rename(&game.root, &moved).unwrap();
    let said = copy.good(&["-C", &moved.to_string_lossy(), "quit"]);
    // The end of this test needs it again.
    std::fs::rename(&moved, &game.root).unwrap();
    says(&said, &["ended"]);
}

#[test]
fn a_forgotten_game_ends() {
    let game = Project::new();
    game.good(&["run", "--keep", "1s"]);
    let pid = game.games()[0];
    wait_until("it ends", || !runs(pid));
    says(&game.bad(3, &["log"]), &["nobody has asked for anything for 1 s"]);
}

#[test]
fn only_own_games_are_ended_by_force() {
    let game = Project::new();
    game.good(&["run"]);
    let pid = game.games()[0];
    let file = game.root.join(format!(".x/run/ball-{pid}.json"));
    let real = std::fs::read_to_string(&file).unwrap();
    let mut entry: Value = serde_json::from_str(&real).unwrap();

    // A program that has the number and the port of a game and is none.
    let stranger = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut sleeper = Command::new(env!("CARGO_BIN_EXE_agentengine"));
    let mut sleeper = sleeper.arg("mcp").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    entry["pid"] = sleeper.id().into();
    entry["name"] = "other".into();
    entry["port"] = stranger.local_addr().unwrap().port().into();
    entry["file"] = Value::Null;
    let forged = game.root.join(format!(".x/run/other-{}.json", sleeper.id()));
    std::fs::write(&forged, entry.to_string()).unwrap();
    std::fs::copy(
        game.root.join(format!(".x/tool/{pid}.json")),
        game.root.join(format!(".x/tool/{}.json", sleeper.id())),
    )
    .unwrap();
    says(&game.good(&["list"]), &["held", "other (process ", "does not let this tool in"]);
    says(
        &game.bad(4, &["--game", "other", "quit"]).replace("no game `other`", "does not let this tool in"),
        &["does not let this tool in"],
    );
    assert!(sleeper.try_wait().unwrap().is_none());
    std::fs::remove_file(&forged).unwrap();
    sleeper.kill().unwrap();
    sleeper.wait().unwrap();

    // The own game with a wrong token.
    entry = serde_json::from_str(&real).unwrap();
    entry["token"] = "0000".into();
    std::fs::write(&file, entry.to_string()).unwrap();
    says(&game.bad(4, &["state"]), &["ball (process ", "does not let this tool in", "`agentengine quit --game "]);
    says(&game.good(&["quit"]), &["was ended by force"]);
    wait_until("it is gone", || !runs(pid));
    assert!(game.games().is_empty() || game.bad(3, &["state"]).contains("no game runs"));
}

#[cfg(unix)]
#[test]
fn ctrl_c_leaves_nothing_behind() {
    use crate::helper::finish;
    let game = Project::new();
    let interrupt = |words: &[&str], after: &mut dyn FnMut() -> bool| {
        let child = game.command(words).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        wait_until("it works", after);
        let pid = child.id().to_string();
        // It ends the program as Ctrl-C does. INT itself is ignored by all that a shell has started with `&`.
        assert!(Command::new("kill").args(["-TERM", &pid]).status().unwrap().success());
        assert_eq!(finish(child, words).status.code(), None);
    };
    game.good(&["run"]);
    let tick = || game.good(&["hash"]).split(['\n', ' ']).nth(1).unwrap().parse::<u64>().unwrap();
    interrupt(&["step", "100000000"], &mut || tick() > 0);
    // The game gives up the rest, and goes on listening.
    let mut last = tick();
    wait_until("it holds", || std::mem::replace(&mut last, tick()) == last);

    // What a `try` has done is undone by the next call.
    let before = game.good(&["hash"]);
    let saves = || game.root.join(".x/saves").read_dir().map_or(0, |files| files.count());
    interrupt(&["try", "send push 1; step 100000000"], &mut || {
        // Somebody else looks at the game in the meantime, and does not end it.
        saves() == 1 && !game.good(&["hash"]).contains("interrupted") && saves() == 1
    });
    says(&game.good(&["hash"]), &["the last `try` was interrupted; it is undone now, back at tick ", &before]);
    assert_eq!((game.good(&["hash"]), saves()), (before, 0));

    // One that never comes up ends with the call that has started it. The old one stays.
    let records = || game.root.join(".x/tool").read_dir().map_or(0, |files| files.count());
    interrupt(&["run", "--scene", "endless"], &mut || records() == 2);
    wait_until("it has ended", || records() == 1);
    says(&game.good(&["list"]), &["held"]);
    assert_eq!(game.games().len(), 1);

    // And if that call could not do it, the next one finds what is left.
    let record = game.root.join(".x/tool").read_dir().unwrap().next().unwrap().unwrap().path();
    let mut left = Command::new(env!("CARGO_BIN_EXE_agentengine"));
    let mut left = left.arg("mcp").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    let mut forged: Value = serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    (forged["pid"], forged["exe"]) = (left.id().into(), env!("CARGO_BIN_EXE_agentengine").into());
    std::fs::write(record.with_file_name(format!("{}.json", left.id())), forged.to_string()).unwrap();
    says(&game.good(&["list"]), &["held", "has never answered"]);
    says(&game.good(&["quit", "--all"]), &["had never answered, and was ended by force", "ended"]);
    left.wait().unwrap();
    assert_eq!((game.games().len(), records()), (0, 0));
}
