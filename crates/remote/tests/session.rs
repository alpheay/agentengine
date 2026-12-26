//! Every verb, through the real client, against the small game on its threads.
mod game;

use agentengine_core::{Fault, Tick};
use agentengine_remote::{Client, Failure, Flow, Lost, Options, Server, SimSide, crashes, entries};
use agentengine_sim::{Replay, check};
use game::{BURST, Game, Running, World, wait_until};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use tempfile::{TempDir, tempdir};

/// Fast ticks, so that the tests are short.
const RATE: u32 = 1000;

fn start() -> (TempDir, Running) {
    let folder = tempdir().unwrap();
    let running = Running::start(folder.path(), "ball", Game::new(RATE), true);
    (folder, running)
}

fn ask(client: &mut Client, verb: &str, args: Value) -> Value {
    client.call(verb, args).unwrap_or_else(|f| panic!("{verb}: {f}")).value
}

fn refused(client: &mut Client, verb: &str, args: Value) -> Failure {
    client.call(verb, args).expect_err(verb)
}

fn at(client: &mut Client) -> f64 {
    ask(client, "state", json!({"paths": ["at"]}))["at"].as_f64().unwrap()
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn looks_into_the_state() {
    let (_folder, running) = start();
    let mut client = running.client();
    client.call("pause", Value::Null).unwrap();
    ask(&mut client, "set", json!({"path": "pushes/blue wind", "text": "3"}));
    let found = ask(&mut client, "state", json!({"paths": ["name", "pushes/*"]}));
    assert_eq!(found, json!({"name": "red", "pushes/blue wind": 3}));
    let whole = ask(&mut client, "state", json!({"paths": [""]}));
    let keys: Vec<_> = whole[""].as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["name", "at", "speed", "pushes"]);
    assert_eq!(ask(&mut client, "state", json!({"paths": ["pushes/red*"]})), json!({}));
    let failure = refused(&mut client, "state", json!({"paths": ["nmae"]}));
    assert!(failure.cause.contains("no `nmae`") && failure.fix.contains("name, at, speed"), "{failure:?}");
    assert!(refused(&mut client, "state", json!({"paths": "name"})).cause.contains("a list of texts"));
    // A game that knows nothing to leave out says so.
    let brief = ask(&mut client, "state", json!({"paths": ["name"], "brief": true}));
    assert_eq!(brief, json!({"values": {"name": "red"}, "left_out": {"defaults": 0, "memory": []}}));
}

#[test]
fn changes_the_state() {
    let (_folder, running) = start();
    let mut client = running.client();
    client.call("pause", Value::Null).unwrap();
    let before = ask(&mut client, "hash", Value::Null);
    assert_eq!(before.as_str().unwrap().len(), 16);
    assert_eq!(ask(&mut client, "set", json!({"path": "at", "text": "2.5"})), json!(2.5));
    assert_eq!(at(&mut client), 2.5);
    assert_ne!(ask(&mut client, "hash", Value::Null), before);
    ask(&mut client, "set", json!({"path": "pushes/wind", "text": "3"}));
    assert_eq!(ask(&mut client, "set", json!({"path": "pushes/wind", "text": "null"})), Value::Null);
    let failure = refused(&mut client, "set", json!({"path": "name", "text": "much too long a name"}));
    assert!(failure.cause.starts_with("name"), "{failure:?}");
    assert_eq!(ask(&mut client, "state", json!({"paths": ["name"]})), json!({"name": "red"}));
}

#[test]
fn holds_and_steps() {
    let (_folder, running) = start();
    let mut client = running.client();
    let held = client.call("pause", Value::Null).unwrap().tick;
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(client.call("hash", Value::Null).unwrap().tick, held);
    // A new connection learns that the game stands still.
    assert!(running.client().held);
    let answer = client.call("step", json!({"count": 5})).unwrap();
    assert_eq!((answer.tick, answer.value), (held + 5, json!({"steps": 5})));
    assert_eq!(client.call("step", json!({"count": 0})).unwrap().tick, held + 5);
    assert!(refused(&mut client, "step", json!({"count": -1})).cause.contains("a whole number as `count`, found -1"));
    client.call("resume", Value::Null).unwrap();
    wait_until("the game goes on", || client.call("hash", Value::Null).unwrap().tick > held + 5);
    assert!(!running.client().held);
    // Stepping holds a running game.
    let tick = client.call("step", json!({"count": 1})).unwrap().tick;
    assert_eq!(client.call("hash", Value::Null).unwrap().tick, tick);
}

/// Far more ticks than fit in one call of `serve`, faster than the clock.
#[test]
fn many_steps_do_not_wait_for_the_clock() {
    let folder = tempdir().unwrap();
    let running = Running::start(folder.path(), "ball", Game::new(1), false);
    let mut client = running.client();
    // With the clock this would take hours.
    client.timeout = Duration::from_secs(60);
    assert_eq!(ask(&mut client, "step", json!({"count": 20_000})), json!({"steps": 20_000}));
}

#[test]
fn steps_until_a_value_fits() {
    let (_folder, running) = start();
    let mut client = running.client();
    client.call("pause", Value::Null).unwrap();
    ask(&mut client, "scenario", json!({"name": "high"}));
    let until = |path: &str, compare: &str, value: &str, max: u64| json!({"path": path, "compare": compare, "value": value, "max": max});
    let before = client.call("hash", Value::Null).unwrap().tick;
    let answer = client.call("until", until("at", "lt", "99", 10_000)).unwrap();
    let steps = answer.value["steps"].as_u64().unwrap();
    assert!(steps > 0 && answer.value["path"] == "at" && answer.value["value"].as_f64().unwrap() < 99.0);
    assert_eq!(answer.tick, before + steps);
    assert_eq!(at(&mut client), answer.value["value"].as_f64().unwrap(), "it stands still at that tick");
    // It fits already.
    assert_eq!(ask(&mut client, "until", until("at", "<", "99", 0))["steps"], 0);
    // One step earlier it did not fit.
    let failure = refused(&mut client, "until", until("name", "==", "blue", 7));
    assert_eq!(failure.cause, "`name` did not get there in 7 ticks: it is \"red\"");
    assert_eq!(client.call("hash", Value::Null).unwrap().tick, answer.tick + 7);
    // A star waits for what is not there yet, a typing mistake costs nothing.
    ask(&mut client, "send", json!({"command": {"push": 1.0, "by": "wind"}}));
    assert_eq!(ask(&mut client, "until", until("pushes/w*", "ge", "1", 5))["path"], "pushes/wind");
    let tick = client.call("hash", Value::Null).unwrap().tick;
    refused(&mut client, "until", until("sped", "ge", "1", 5));
    refused(&mut client, "until", until("name", "ge", "1", 5));
    refused(&mut client, "until", until("at", "about", "1", 5));
    assert_eq!(client.call("hash", Value::Null).unwrap().tick, tick);
}

#[test]
fn waits_for_a_part_to_come_and_to_go() {
    let (_folder, running) = start();
    let mut client = running.client();
    ask(&mut client, "pause", Value::Null);
    let there = json!({"path": "pushes/wind", "compare": "there", "max": 5});
    assert!(refused(&mut client, "until", there.clone()).cause.ends_with("nothing is there"));
    ask(&mut client, "send", json!({"command": {"push": 1.0, "by": "wind"}}));
    assert_eq!(ask(&mut client, "until", there), json!({"steps": 1, "path": "pushes/wind", "value": 1}));
    let gone = |path: &str| json!({"path": path, "compare": "gone", "max": 5});
    assert!(refused(&mut client, "until", gone("pushes/wind")).cause.ends_with("it is 1"));
    assert_eq!(ask(&mut client, "until", gone("pushes/r*"))["steps"], 0);
    // Whatever comes first ends it, and the goal counts before the rest.
    let unless = |path: &str| json!({"path": "pushes/rain", "compare": "there", "max": 5, "unless": [{"path": path, "compare": "ge", "value": "1"}]});
    assert_eq!(
        ask(&mut client, "until", unless("pushes/w*")),
        json!({"steps": 0, "path": "pushes/wind", "value": 1, "unless": 0})
    );
    ask(&mut client, "send", json!({"command": {"push": 1.0, "by": "rain"}}));
    assert_eq!(ask(&mut client, "until", unless("pushes/r*")), json!({"steps": 1, "path": "pushes/rain", "value": 1}));
    // A mistake in a name is not an end.
    assert!(refused(&mut client, "until", gone("pushes/wnd")).cause.contains("no `wnd`"));
}

#[test]
fn long_work_reports_how_far_it_is() {
    let (_folder, running) = start();
    let mut client = running.client();
    let began = std::time::Instant::now();
    let answer = client.call("step", json!({"count": 4_000_000_000_u64, "ms": 60})).unwrap();
    assert!(answer.value["unfinished"] == true && answer.value["steps"].as_u64().unwrap() > 0, "{answer:?}");
    assert!(began.elapsed() < Duration::from_secs(10));
    let until = json!({"path": "name", "compare": "eq", "value": "blue", "max": 4_000_000_000_u64, "ms": 60});
    assert_eq!(ask(&mut client, "until", until)["unfinished"], true);
    let until = json!({"path": "name", "compare": "eq", "value": "blue", "max": 7, "soft": true});
    assert_eq!(ask(&mut client, "until", until), json!({"steps": 7, "unfinished": true}));
    assert_eq!(ask(&mut client, "step", json!({"count": 1, "ms": 60_000})), json!({"steps": 1}));
}

/// The server knows the difference between a game that waits and one that is stuck.
#[test]
fn a_stuck_simulation_is_told_from_an_idle_one() {
    let (_folder, running) = start();
    let mut client = running.client();
    let tick = client.call("pause", Value::Null).unwrap().tick;
    let alive = |client: &mut Client| {
        let mut state = ask(client, "alive", Value::Null);
        let beat = state.as_object_mut().unwrap().remove("beat").unwrap().as_u64().unwrap();
        (state, beat)
    };
    let (state, beat) = alive(&mut client);
    assert_eq!(state, json!({"tick": tick, "moves": true, "requests": []}));
    client.timeout = Duration::from_millis(50);
    refused(&mut client, "nap", json!({"ms": 1500}));
    assert_eq!((client.lost, client.crash.clone()), (Some(Lost::Silent), None));
    let (state, stuck) = alive(&mut running.client());
    assert_eq!(state, json!({"tick": tick, "moves": false, "requests": ["nap {\"ms\":1500}"]}));
    // It says that it works, and the answer still comes to whoever waits on.
    agentengine_remote::works();
    assert!(stuck >= beat && alive(&mut running.client()).1 > stuck);
    client.timeout = Duration::from_secs(20);
    client.again().unwrap();
}

/// One look at the state takes longer than a call of `serve` should.
#[test]
fn a_slow_look_does_not_stop_the_steps() {
    let folder = tempdir().unwrap();
    let mut game = Game::new(RATE);
    game.slow = Duration::from_millis(25);
    let running = Running::start(folder.path(), "ball", game, false);
    let mut client = running.client();
    let args = json!({"path": "name", "compare": "eq", "value": "blue", "max": 3});
    assert!(refused(&mut client, "until", args).cause.contains("in 3 ticks"));
}

/// Between two calls of `serve` the state can change, here from 8 to 9. That comes
/// too late for the step before it, whose 8 was already the answer.
#[test]
fn a_step_is_looked_at_before_the_state_can_change() {
    let folder = tempdir().unwrap();
    let options = Options { root: folder.path().to_owned(), build: String::new() };
    let (_server, mut port, _) = Server::start(options, "ball").unwrap();
    let mut game = Game::new(RATE);
    // One look takes longer than a call of `serve` should.
    game.slow = Duration::from_millis(25);
    game.script = vec![1];
    game.set("pushes/script", "7").unwrap();
    let mut client = entries(folder.path())[0].connect().unwrap().unwrap();
    let args = json!({"path": "pushes/script", "compare": "eq", "value": "8", "max": 1});
    let asked = std::thread::spawn(move || client.call("until", args));
    wait_until("the game takes the step", || port.serve(&mut game) == Flow::Hold && game.tick() > Tick(0));
    game.set("pushes/script", "9").unwrap();
    wait_until("the client has its answer", || port.serve(&mut game) == Flow::Hold && asked.is_finished());
    let answer = asked.join().unwrap().unwrap();
    assert_eq!((answer.tick, &answer.value["steps"], &answer.value["value"]), (1, &json!(1), &json!(8)));
}

#[test]
fn a_game_can_begin_held() {
    let folder = tempdir().unwrap();
    let options = Options { root: folder.path().to_owned(), build: String::new() };
    let (_server, mut port, _) = Server::start(options, "ball").unwrap();
    let mut game = Game::new(RATE);
    assert_eq!(port.serve(&mut game), Flow::Run);
    port.hold();
    assert_eq!(port.serve(&mut game), Flow::Hold);
    assert!(entries(folder.path())[0].connect().unwrap().unwrap().held);
}

#[test]
fn a_path_has_a_limit() {
    let (_folder, running) = start();
    let mut client = running.client();
    let long = "x/".repeat(1600);
    for (verb, args) in [
        ("state", json!({"paths": [long]})),
        ("state", json!({"paths": ["x".repeat(5000)]})),
        ("state", json!({"paths": vec!["at"; 257]})),
        ("set", json!({"path": long, "text": "1"})),
        ("until", json!({"path": long, "compare": "eq", "value": "1", "max": 1})),
    ] {
        assert!(refused(&mut client, verb, args).cause.contains("at most"), "{verb}");
    }
    let began = std::time::Instant::now();
    let deepest = vec!["x/".repeat(63) + "x"; 256];
    assert!(refused(&mut client, "state", json!({"paths": deepest})).cause.contains("there is no"));
    assert!(began.elapsed() < Duration::from_secs(2), "{:?}", began.elapsed());
}

/// A link is replaced or refused. What it leads to stays as it is.
#[cfg(unix)]
#[test]
fn links_lead_nowhere() {
    use std::os::unix::fs::symlink;
    let (folder, running) = start();
    let mut client = running.client();
    let file = |name: &str| folder.path().join(name);
    std::fs::write(file("notes.txt"), "mine").unwrap();
    symlink(file("notes.txt"), file("a.png")).unwrap();
    ask(&mut client, "shot", json!({"file": file("a.png")}));
    assert_eq!(text(&file("notes.txt")), "mine");
    assert!(text(&file("a.png")).starts_with("ball at"));
    symlink(file("nowhere"), file("b.arcr.edited")).unwrap();
    ask(&mut client, "record", json!({"action": "start"}));
    ask(&mut client, "set", json!({"path": "at", "text": "2"}));
    let failure = refused(&mut client, "record", json!({"action": "stop", "file": file("b.arcr")}));
    assert_eq!(failure.cause, "this file already exists");
    assert!(!file("nowhere").exists() && !file("b.arcr").exists());
    // No unfinished picture stays behind.
    std::fs::create_dir(file("c.png")).unwrap();
    refused(&mut client, "shot", json!({"file": file("c.png")}));
    let hidden = |name: std::ffi::OsString| name.to_string_lossy().starts_with(".x-");
    assert!(!std::fs::read_dir(folder.path()).unwrap().any(|file| hidden(file.unwrap().file_name())));
}

#[test]
fn sends_commands_of_the_game() {
    let (_folder, running) = start();
    let mut client = running.client();
    client.call("pause", Value::Null).unwrap();
    ask(&mut client, "send", json!({"command": {"push": 2.0, "by": "blue"}}));
    assert_eq!(ask(&mut client, "state", json!({"paths": ["pushes/*"]})), json!({}), "the next tick takes it");
    ask(&mut client, "step", json!({"count": 1}));
    assert_eq!(ask(&mut client, "state", json!({"paths": ["pushes/*"]})), json!({"pushes/blue": 1}));
    assert_eq!(refused(&mut client, "send", json!({"command": 5})).cause, "a push needs a number, not null");
    assert_eq!(ask(&mut client, "scenarios", Value::Null), json!(["rest", "high"]));
    assert!(refused(&mut client, "scenario", json!({"name": "low"})).cause.contains("no scenario `low`"));
    // Verbs that the engine does not know, answered by either side of the game.
    assert_eq!(ask(&mut client, "paint", json!({"color": "blue"})), json!({"painted": "blue"}));
    assert_eq!(ask(&mut client, "inputs", Value::Null), json!("[]"));
    assert_eq!(refused(&mut client, "dance", Value::Null).cause, "unknown verb `dance`");
}

#[test]
fn tells_what_happened() {
    let (_folder, running) = start();
    let mut client = running.client();
    ask(&mut client, "step", json!({"count": 1000}));
    let log = ask(&mut client, "log", json!({"since": 0}));
    let first = &log[0];
    assert!(first["tick"].as_u64().unwrap() > 100 && first["event"]["crossed"].as_f64().unwrap() < 0.0, "{log}");
    let later = ask(&mut client, "log", json!({"since": first["tick"]}));
    assert_eq!(later.as_array().unwrap().len() + 1, log.as_array().unwrap().len());
    let stats = ask(&mut client, "stats", Value::Null);
    let ms = |key: &str| stats[key].as_f64().unwrap();
    // The clock of Windows counts in steps of 100 ns, and an empty tick can be shorter.
    assert!(stats["ticks"] == 1000 && 0.0 <= ms("median") && ms("median") <= ms("p99") && ms("p99") <= ms("worst"));
    assert!(0.0 < ms("worst"), "{stats}");
}

#[test]
fn records_a_replay() {
    let (folder, running) = start();
    let mut client = running.client();
    let file = |name: &str| folder.path().join(name);
    let args = |action: &str, name: &str| json!({"action": action, "file": file(name)});
    ask(&mut client, "record", args("start", "a.arcr"));
    refused(&mut client, "record", args("start", "b.arcr"));
    ask(&mut client, "send", json!({"command": {"push": 1.0}}));
    ask(&mut client, "step", json!({"count": 50}));
    let answer = ask(&mut client, "record", json!({"action": "stop"}));
    assert_eq!((&answer["edited"], &answer["file"]), (&Value::Null, &json!(file("a.arcr"))));
    let replay = Replay::from_bytes(&std::fs::read(file("a.arcr")).unwrap()).unwrap();
    assert!(replay.commands.len() == 1 && replay.hashes.len() > 50);
    assert_eq!(check::<World>(&replay).unwrap().difference, None);
    assert!(!file("a.arcr.edited").exists());

    // An existing file stays, and the recording goes on.
    refused(&mut client, "record", args("start", "a.arcr"));
    ask(&mut client, "record", json!({"action": "start"}));
    refused(&mut client, "record", json!({"action": "stop"}));
    refused(&mut client, "record", args("stop", "a.arcr"));
    refused(&mut client, "record", args("stop", "no folder/c.arcr"));
    let tick = client.call("set", json!({"path": "at", "text": "7"})).unwrap().tick;
    ask(&mut client, "scenario", json!({"name": "high"}));
    ask(&mut client, "step", json!({"count": 5}));
    let answer = ask(&mut client, "record", args("stop", "c.arcr"));
    assert_eq!(answer["edited"], format!("set at at tick {tick}"));
    assert_eq!(text(&file("c.arcr.edited")), format!("set at at tick {tick}\n"));
    let replay = Replay::from_bytes(&std::fs::read(file("c.arcr")).unwrap()).unwrap();
    assert_eq!(check::<World>(&replay).unwrap().difference.unwrap().agreed, Some(Tick(tick)), "true up to the change");
    refused(&mut client, "record", json!({"action": "stop"}));
    refused(&mut client, "record", json!({"action": "stop", "file": "relative.arcr"}));
}

#[test]
fn a_lost_recording_does_not_block_the_next() {
    let (folder, running) = start();
    let mut client = running.client();
    let file = folder.path().join("a.arcr");
    ask(&mut client, "record", json!({"action": "start", "file": file}));
    assert_eq!(ask(&mut client, "lose recording", Value::Null), json!(true));
    assert_eq!(refused(&mut client, "record", json!({"action": "stop"})).cause, "no recording");
    ask(&mut client, "record", json!({"action": "start", "file": file}));
    ask(&mut client, "record", json!({"action": "stop"}));
    assert!(Replay::from_bytes(&std::fs::read(file).unwrap()).is_ok());
}

#[test]
fn asks_the_renderer() {
    let (folder, running) = start();
    let mut client = running.client();
    client.call("pause", Value::Null).unwrap();
    // The picture shows a change that no tick has followed.
    ask(&mut client, "set", json!({"path": "at", "text": "4.5"}));
    let file = folder.path().join("a.png");
    let answer = client.call("shot", json!({"file": file, "size": [640, 360]})).unwrap();
    assert_eq!(answer.tick, client.call("hash", Value::Null).unwrap().tick);
    assert_eq!(text(&file), "ball at 4.5, size Some([640, 360])");
    ask(&mut client, "shot", json!({"file": file}));
    assert_eq!(text(&file), "ball at 4.5, size None");
    ask(&mut client, "sheet", json!({"file": file, "views": ["front", "top"]}));
    assert_eq!(text(&file), "front,top");
    for args in [
        json!({"file": "a.png"}),
        json!({"file": folder.path().join("save.dat")}),
        json!({"file": file, "size": [0, 5]}),
        json!({"file": file, "size": [100_000, 5]}),
        json!({"file": file, "size": "big"}),
    ] {
        refused(&mut client, "shot", args);
    }
    assert_eq!(text(&file), "front,top");
    refused(&mut client, "sheet", json!({"file": file, "views": []}));
    let errors = ask(&mut client, "reload", Value::Null);
    let fault: Fault = Fault::new("unknown word `thurst`").at("data/ball.toml", 3);
    assert_eq!(errors, json!({"errors": [fault]}));
    assert_eq!(
        ask(&mut client, "frame", Value::Null),
        json!([{"pass": "sky", "ms": 1.5}, {"pass": "ball", "ms": 0.25}])
    );
    ask(&mut client, "input", json!({"kind": "key", "name": "E", "down": true}));
    ask(&mut client, "input", json!({"kind": "button", "name": "left", "down": false}));
    ask(&mut client, "input", json!({"kind": "pointer", "x": 3, "y": 4.5}));
    ask(&mut client, "input", json!({"kind": "wheel", "x": 0, "y": -1}));
    ask(&mut client, "input", json!({"kind": "text", "text": "hi"}));
    refused(&mut client, "input", json!({"kind": "key", "name": "Enter", "down": true}));
    refused(&mut client, "input", json!({"kind": "key", "name": "E"}));
    refused(&mut client, "input", json!({"kind": "nod"}));
    let seen = r#"[Key { name: "E", down: true }, Button { name: "left", down: false }, Pointer { x: 3.0, y: 4.5 }, Wheel { x: 0.0, y: -1.0 }, Text("hi")]"#;
    assert_eq!(ask(&mut client, "inputs", Value::Null), seen);
}

#[test]
fn a_game_without_a_window_says_so() {
    let folder = tempdir().unwrap();
    let running = Running::start(folder.path(), "ball", Game::new(RATE), false);
    let mut client = running.client();
    assert_eq!(refused(&mut client, "frame", Value::Null).cause, "this game runs without a renderer");
    assert_eq!(refused(&mut client, "dance", Value::Null).cause, "unknown verb `dance`");
}

#[test]
fn quits_like_a_player() {
    let (_folder, running) = start();
    let mut client = running.client();
    client.call("pause", Value::Null).unwrap();
    client.call("quit", Value::Null).unwrap();
    let (entry, waiter) = (running.entry(), std::thread::spawn(move || client.wait_for_end()));
    assert!(running.wait().is_ok(), "also a game that stands still comes to its end");
    assert!(waiter.join().unwrap());
    wait_until("the port closes", || entry.connect().is_ok_and(|client| client.is_none()));
}

/// A tick that panics ends the thread. The client learns that and does not wait.
#[test]
fn a_simulation_that_breaks_answers() {
    let (_folder, running) = start();
    let mut client = running.client();
    client.call("pause", Value::Null).unwrap();
    ask(&mut client, "set", json!({"path": "name", "text": BURST}));
    let failure = refused(&mut client, "step", json!({"count": 3}));
    assert_eq!(failure.cause, "the simulation ended before it answered `step`");
    let crash = client.crash.clone().expect("the reason");
    assert_eq!(
        (&*crash.message, crash.tick, &*crash.name),
        ("the ball burst", client.call("frame", Value::Null).unwrap().tick, "ball")
    );
    assert!(crash.place.contains("tests/game/mod.rs:"), "{crash:?}");
    let told = crash.to_string();
    let last = format!("last requests: set {{\"path\":\"name\",\"text\":\"{BURST}\"}}; step {{\"count\":3}}");
    assert!(told.starts_with("ball panicked after tick ") && told.ends_with(&last), "{told}");
    assert!(crash.frames[0].starts_with("tests/game/mod.rs:") && crash.frames[0].ends_with(" in step"), "{told}");
    // This has the test built again in each worktree. The lines come from the objects of its own build.
    assert!(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/game/mod.rs").is_file());
    // It is also in a file, for whoever comes after the end of the process.
    assert_eq!(crashes(&running.root), std::slice::from_ref(&crash));
    assert_eq!(running.entry().crash(), Some(crash));
    assert_eq!(refused(&mut client, "hash", Value::Null).cause, "this game runs without a simulation");
    assert!(client.crash.is_some());
    // The renderer is still there.
    ask(&mut client, "frame", Value::Null);
    assert!(running.wait().is_err());
}
