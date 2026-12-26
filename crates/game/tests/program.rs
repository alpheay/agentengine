//! The program of a game as an agent uses it: this file starts itself with the arguments of a game.
use agentengine_game::{Play, canvas::Image, prelude::*};
use agentengine_remote::{Client, entries};
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Output};
use std::time::{Duration, Instant};

/// Counts, and breaks when it is told to.
#[derive(Clone, Reflect)]
struct Trap {
    count: u32,
    armed: bool,
}

#[derive(Clone, Reflect)]
enum Command {
    Add(u32),
    Break,
    Save,
}

impl Game for Trap {
    const NAME: &str = "trap";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.bindings.action("add", ["space"]);
    }
    fn scenes() -> Vec<String> {
        vec!["armed".into()]
    }
    fn new(start: &mut Start) -> Result<Self> {
        Ok(Self { count: 0, armed: start.scene.is_some() })
    }
    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                // As if somebody has changed the rules.
                Command::Add(n) if std::env::var_os("TWICE").is_some() => self.count += 2 * n,
                Command::Add(n) => self.count += n,
                // As if somebody has repaired it.
                Command::Break if std::env::var_os("REPAIRED").is_some() => {}
                Command::Break => self.armed = true,
                Command::Save => step.save_with("one", json!({})),
            }
        }
        self.count += 1;
        assert!(!self.armed || self.count < 5, "the trap has closed");
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("add") {
            send.push(Command::Add(10));
        }
    }
    fn draw(&self, frame: &mut Frame) {
        frame.text(&format!("count {}", self.count), Vec2::new(40., 40.), 60., Color::WHITE);
    }
    fn ui(&self, ui: &mut Ui, _: &mut Vec<Command>) {
        for saved in ui.saved() {
            if !saved.picture.is_empty() {
                ui.width(160).height(90).image(&Image::new(saved.picture.as_str(), 384, 216));
            }
            let _ = ui.id(&saved.name).button(&saved.name);
        }
    }
}

fn game(root: &Path, args: &[&str]) -> Process {
    let mut process = Process::new(std::env::current_exe().unwrap());
    process.arg("--root").arg(root).args(args);
    process
}

/// It ends with the test, also with one that fails.
struct Running(std::process::Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn result(output: &Output) -> Value {
    let text = String::from_utf8_lossy(&output.stdout);
    agentengine_reflect::serde_json::from_str(text.lines().last().unwrap_or_default())
        .unwrap_or_else(|e| panic!("{e}: {text}\n{}", String::from_utf8_lossy(&output.stderr)))
}

fn connect(root: &Path) -> Client {
    let began = Instant::now();
    loop {
        for entry in entries(root) {
            if let Ok(Some(client)) = entry.connect() {
                return client;
            }
        }
        assert!(began.elapsed() < Duration::from_secs(20), "the game does not answer");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn agents_steer_a_game_without_a_window(root: &Path) {
    let mut child = Running(game(root, &["--headless"]).spawn().unwrap());
    let mut client = connect(root);
    let mut ask = |verb: &str, args: Value| match client.call(verb, args) {
        Ok(answer) => answer.value,
        Err(failure) => panic!("{verb}: {failure}"),
    };
    // It stands still until somebody steps.
    std::thread::sleep(Duration::from_millis(40));
    assert_eq!(ask("state", json!({"paths": ["count"]}))["count"], 0);
    ask("press", json!({"name": "add"}));
    ask("send", json!({"command": {"add": 5}}));
    ask("step", json!({"count": 3}));
    assert_eq!(ask("state", json!({"paths": ["count"]}))["count"], 18);
    for (about, part) in [
        ("assets", "sparks"),
        ("mannequin", "clips"),
        ("person", "[states"),
        ("Step", "pub fn spawn("),
        ("keys", "mouse left"),
    ] {
        let text = ask("describe", json!({"about": about})).to_string();
        assert!(text.contains(part), "{about}: {text}");
    }
    let seen = ask("inspect", json!({}));
    assert_eq!(seen["texts"][0]["text"], "count 18");
    let file = root.join("a.png");
    ask("shot", json!({"file": file, "size": [320, 180]}));
    assert_eq!(agentengine_testkit::Image::read_png(&file).unwrap().width, 320);
    assert!(ask("drawn", json!({}))["pipelines"].as_u64() > Some(0));
    assert_eq!(ask("motion", json!({"start": true}))["watching"], true);
    ask("send", json!({"command": {"add": 1}}));
    ask("step", json!({"count": 20}));
    let moved = ask("motion", json!({}));
    assert_eq!((&moved["good"], &moved["answers"][0]["first"]["ticks"]), (&json!(true), &json!(1)), "{moved}");
    let times = ask("pace", json!({"count": 2, "size": [64, 64]}));
    let known = |one: &Value| one["tick"].is_number() && one["frame"][0]["pass"] == "compose (processor)";
    assert!(times.as_array().is_some_and(|all| all.len() == 2 && all.iter().all(known)), "{times}");
    ask("restart", json!({}));
    assert_eq!(ask("state", json!({"paths": ["count"]}))["count"], 0);
    ask("quit", json!({}));
    assert!(child.0.wait().unwrap().success());
}

/// Many games at once need no graphics card, and what they answer is the same as with one.
fn without_a_graphics_card_all_else_is_the_same(root: &Path) {
    let said = |failure: agentengine_remote::Failure| format!("{} {}", failure.cause, failure.fix);
    let play = |name: &str, change: fn(&mut Process) -> &mut Process| {
        let root = root.join(name);
        std::fs::create_dir(&root).unwrap();
        let mut child = Running(change(&mut game(&root, &[])).spawn().unwrap());
        let mut client = connect(&root);
        let (tape, picture) = (root.join("a.replay"), root.join("a.png"));
        let mut told = Vec::new();
        let asked = [
            ("record", json!({"action": "start", "file": tape})),
            ("press", json!({"name": "add"})),
            ("send", json!({"command": "save"})),
            ("step", json!({"count": 70})),
            ("inspect", json!({})),
            ("ui", json!({})),
            ("state", json!({"paths": ["*"]})),
            ("critic", json!({"alone": 30})),
            ("motion", json!({"start": true})),
            ("step", json!({"count": 20})),
        ];
        for (verb, args) in asked {
            let mut value = client.call(verb, args).unwrap_or_else(|e| panic!("{name}, {verb}: {e}")).value;
            if let Some(page) = value.as_str().filter(|_| verb == "ui") {
                // The name of a saved picture has the time in it.
                assert!(page.contains("\"saved:one@") && page.contains("one button"), "{name}: {page}");
                value = page.split_whitespace().filter(|word| !word.contains("saved:")).collect();
            }
            told.push(value);
        }
        assert_eq!(client.call("motion", json!({})).unwrap().value["good"], true);
        told.push(client.call("hash", json!({})).unwrap().value);
        client.call("record", json!({"action": "stop"})).unwrap();
        let shot = client.call("shot", json!({"file": picture, "size": [64, 36]})).map_err(said);
        let refused = [
            ("sheet", json!({"file": picture, "views": ["game", "game+600"]})),
            ("film", json!({"start": true})),
            ("pace", json!({"count": 1})),
            ("particles", json!({})),
            ("critic", json!({"start": true})),
            ("drawn", json!({})),
        ];
        let refused = refused.map(|(verb, args)| client.call(verb, args).map_or_else(said, |_| "ok".into()));
        client.call("quit", json!({})).unwrap();
        assert!(child.0.wait().unwrap().success());
        let saved = root.join(".x/saves/one.png").is_file();
        ((told, std::fs::read(tape).unwrap()), saved, shot.map(|_| std::fs::read(picture).unwrap()), refused)
    };
    let usual = play("usual", |process| process.arg("--headless"));
    let late = play("late", |process| process.arg("--headless").env(agentengine_remote::LATE_CARD, "1"));
    let none = play("none", |process| process.arg("--no-gpu"));
    assert!(usual.1 && usual.2.is_ok() && usual.3.iter().all(|answer| answer == "ok"), "{:?}", usual.3);
    // Whoever wants a picture after all gets the same one.
    assert!(late == usual, "{:?} {:?}", late.0, late.3);
    assert_eq!(none.0.0, usual.0.0);
    assert!(none.0.1 == usual.0.1 && !none.1, "another recording, or a picture of the saved game");
    for refused in none.3.iter().chain(none.2.as_ref().err()) {
        assert!(refused.contains("started with `--no-gpu`") && refused.contains("`inspect`"), "{refused}");
    }
    assert!(none.2.is_err());
}

/// Whoever tests the game must not find the keys of the person who develops it, nor change them.
fn without_a_window_everybody_is_new(root: &Path) {
    let usual = root.join(".x/saves/player.profile.json");
    std::fs::create_dir_all(usual.parent().unwrap()).unwrap();
    std::fs::write(&usual, r#"{"preferences": {"music": 0.25}}"#).unwrap();
    let play = |args: &[&str]| {
        let mut child = Running(game(root, args).spawn().unwrap());
        let mut client = connect(root);
        let before = client.call("player", json!({})).unwrap().value["preferences"]["music"].clone();
        client.call("player", json!({"path": "preferences/music", "value": 0.5})).unwrap();
        client.call("quit", json!({})).unwrap();
        assert!(child.0.wait().unwrap().success());
        before
    };
    assert_eq!((play(&["--headless"]), play(&["--headless"])), (json!(1.), json!(1.)));
    assert!(std::fs::read_to_string(&usual).unwrap().contains("0.25"));
    let theirs = root.join("me.json");
    let args = ["--headless", "--player", theirs.to_str().unwrap()];
    assert_eq!((play(&args), play(&args)), (json!(1.), json!(0.5)));
}

fn a_panic_leaves_what_is_needed_to_repair_it(root: &Path) {
    // Started by an agent, who gets the fault as the answer.
    let mut child = Running(game(root, &["--headless"]).stderr(std::process::Stdio::null()).spawn().unwrap());
    let mut client = connect(root);
    client.call("step", json!({"count": 2})).unwrap();
    client.call("send", json!({"command": "break"})).unwrap();
    let failure = client.call("step", json!({"count": 60})).expect_err("the step goes on after a panic");
    assert!(failure.cause.contains("the trap has closed (in tick 5)"), "{failure}");
    assert!(failure.file.ends_with("program.rs") && failure.fix.contains("--replay"), "{failure}");
    client.call("quit", json!({})).unwrap();
    child.0.wait().unwrap();

    let find = |ending: &str| -> PathBuf {
        let all = std::fs::read_dir(root.join(".x/crash")).unwrap().map(|entry| entry.unwrap().path());
        all.into_iter().find(|path| path.to_string_lossy().ends_with(ending)).expect(ending)
    };
    let replay = find(".replay").display().to_string();
    let state = find(".state.json").display().to_string();
    // The recording leads to it.
    let output = game(root, &["--replay", &replay]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(result(&output)["fault"].as_str().unwrap().contains("the trap has closed"));
    // The state starts right before it.
    let output = game(root, &["--state", &state, "--headless", "--ticks", "9"]).output().unwrap();
    assert_eq!((output.status.code(), result(&output)["tick"].clone()), (Some(1), json!(4)));
    // And the repair is seen.
    let output = game(root, &["--headless", "--replay", &replay]).env("REPAIRED", "1").output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stdout));
}

fn a_recording_is_played_again_in_the_game_of_now(root: &Path) {
    let mut child = Running(game(root, &["--headless"]).spawn().unwrap());
    let mut client = connect(root);
    let mut ask = |verb: &str, args: Value| client.call(verb, args).unwrap_or_else(|e| panic!("{verb}: {e}")).value;
    let (old, new) = (root.join("a.replay"), root.join("b.replay"));
    ask("record", json!({"action": "start", "file": old}));
    ask("send", json!({"command": {"add": 5}}));
    ask("step", json!({"count": 70}));
    ask("record", json!({"action": "stop"}));
    ask("quit", json!({}));
    child.0.wait().unwrap();

    let (old, new) = (old.display().to_string(), new.display().to_string());
    let play = |file: &str, twice: bool| {
        let mut process = game(root, &["--headless", "--replay", file, "--again", &new]);
        if twice { process.env("TWICE", "1") } else { &mut process }.output().unwrap()
    };
    // Nothing is different, so nothing is written.
    let output = play(&old, false);
    assert!(output.status.success() && result(&output)["same"] == true, "{}", result(&output));
    assert!(!Path::new(&new).exists());
    // The game has changed, and this is what it does now.
    let output = play(&old, true);
    let answer = result(&output);
    assert!(output.status.success(), "{answer}");
    assert_eq!((&answer["same"], &answer["differs_at"], &answer["anew"]), (&json!(false), &json!(60), &json!(true)));
    assert_eq!((&answer["before"]["count"], &answer["after"]["count"]), (&json!(75), &json!(80)));
    assert_eq!(answer["marks"]["world"], Value::Null);
    let checked = |twice: bool| {
        let mut process = game(root, &["--headless", "--replay", &new]);
        if twice { process.env("TWICE", "1") } else { &mut process }.output().unwrap().status.code()
    };
    assert_eq!((checked(true), checked(false)), (Some(0), Some(1)));
}

fn arguments_decide_how_it_ends(root: &Path) {
    let output = game(root, &["--headless", "--ticks", "100"]).output().unwrap();
    assert!(output.status.success());
    assert_eq!(result(&output)["tick"], 100);
    let output = game(root, &["--headless", "--ticks", "100", "--scene", "armed"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let output = game(root, &["--headles"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--headless"));
    let output = game(root, &["--scene", "armd", "--headless"]).output().unwrap();
    assert!(String::from_utf8_lossy(&output.stderr).contains("`armed`"));
}

fn a_test_sees_a_panic_of_the_game(_: &Path) {
    let play = std::panic::catch_unwind(|| {
        std::panic::set_hook(Box::new(|_| {}));
        let mut play = Play::<Trap>::scene(1, "armed").unwrap();
        play.step(9);
    });
    drop(std::panic::take_hook());
    assert!(play.is_err());
}

/// It opens a window for some seconds, so it runs only when it is asked for by its whole name:
/// `cargo test -p agentengine-game --test program -- a_window_shows_what_a_shot_says`.
fn a_window_shows_what_a_shot_says(root: &Path) {
    let looks = root.join("looks");
    let output = game(root, &["--mute", "--ticks", "9", "--proof", looks.to_str().unwrap()]).output().unwrap();
    let told = result(&output);
    assert_eq!((output.status.code(), &told["ok"]), (Some(0), &json!(true)), "{told}");
    // The same again in a program without a window.
    let mut child = Running(game(root, &["--headless"]).spawn().unwrap());
    let mut client = connect(root);
    client.call("step", json!({"count": 9})).unwrap();
    let all = told["looks"].as_array().unwrap();
    assert_eq!(all.len(), 7, "{told}");
    for look in all {
        let file = root.join("alone.png");
        client.call("shot", json!({"file": file, "size": look["shot"]})).unwrap();
        let read = |file: &Path| agentengine_testkit::Image::read_png(file).unwrap().rgba;
        let shown = looks.join(format!("{}-window.png", look["at"].as_str().unwrap()));
        assert!(read(&file) == read(&shown), "{look}");
    }
    client.call("quit", json!({})).unwrap();
    child.0.wait().unwrap();
}

fn main() {
    if std::env::args().any(|arg| arg == "--root") {
        return agentengine_game::run::<Trap>();
    }
    let tests: [(&str, fn(&Path)); 7] = [
        ("agents_steer_a_game_without_a_window", agents_steer_a_game_without_a_window),
        ("without_a_graphics_card_all_else_is_the_same", without_a_graphics_card_all_else_is_the_same),
        ("without_a_window_everybody_is_new", without_a_window_everybody_is_new),
        ("a_panic_leaves_what_is_needed_to_repair_it", a_panic_leaves_what_is_needed_to_repair_it),
        ("a_recording_is_played_again_in_the_game_of_now", a_recording_is_played_again_in_the_game_of_now),
        ("arguments_decide_how_it_ends", arguments_decide_how_it_ends),
        ("a_test_sees_a_panic_of_the_game", a_test_sees_a_panic_of_the_game),
    ];
    // As the test programs of Rust do: a part of a name, and `-Z unstable-options --format json` for tools.
    let (mut wanted, mut json, mut args) = (String::new(), false, std::env::args().skip(1));
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-Z" | "--format" => json |= args.next().as_deref() == Some("json"),
            option if option.starts_with('-') => {}
            _ => wanted = arg,
        }
    }
    let window: (&str, fn(&Path)) = ("a_window_shows_what_a_shot_says", a_window_shows_what_a_shot_says);
    let tests = tests.into_iter().chain((wanted == window.0).then_some(window));
    let tests: Vec<_> = tests.filter(|(name, _)| name.contains(&wanted)).collect();
    let count = tests.len();
    let tell = |event: String, text: String| println!("{}", if json { event } else { text });
    tell(
        format!(r#"{{ "type": "suite", "event": "started", "test_count": {count} }}"#),
        format!("\nrunning {count} tests"),
    );
    for (name, test) in tests {
        let root = tempfile::tempdir().unwrap();
        // A test that fails ends the program.
        test(root.path());
        tell(format!(r#"{{ "type": "test", "event": "ok", "name": "{name}" }}"#), format!("test {name} ... ok"));
    }
    tell(
        format!(r#"{{ "type": "suite", "event": "ok", "passed": {count}, "failed": 0, "ignored": 0 }}"#),
        format!("\ntest result: ok. {count} passed; 0 failed; 0 ignored"),
    );
}
