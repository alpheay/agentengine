//! Clients and games that misbehave.
mod game;

use agentengine_remote::{Client, REQUEST_LIMIT, SimSide, entries};
use agentengine_sim::first_difference;
use game::{BUILD, Game, Running, wait_until};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tempfile::tempdir;

const RATE: u32 = 1000;

fn start(root: &Path) -> Running {
    Running::start(root, "ball", Game::new(RATE), false)
}

fn file(root: &Path) -> (PathBuf, Value) {
    let folder = root.join(".x/run");
    let files: Vec<_> = std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()).collect();
    assert_eq!(files.len(), 1, "{files:?}");
    let value = serde_json::from_slice(&std::fs::read(&files[0]).unwrap()).unwrap();
    (files[0].clone(), value)
}

/// A connection without the help of the client.
struct Raw(BufReader<TcpStream>);

impl Raw {
    fn new(root: &Path) -> Self {
        let port = file(root).1["port"].as_u64().unwrap() as u16;
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        Self(BufReader::new(stream))
    }
    fn greeted(root: &Path) -> Self {
        let mut raw = Self::new(root);
        raw.write(format!("{}\n", json!({"id": 0, "token": file(root).1["token"], "protocol": 1})));
        assert_eq!(raw.read()["ok"]["name"], "ball");
        raw
    }
    fn write(&mut self, bytes: impl AsRef<[u8]>) {
        self.0.get_mut().write_all(bytes.as_ref()).unwrap();
    }
    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.0.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"))
    }
    /// The game closed the connection without a word.
    fn ends_in_silence(mut self) -> bool {
        // A closed connection with unread bytes is reported as reset.
        self.0.read(&mut [0; 64]).map_or_else(|e| e.kind() == std::io::ErrorKind::ConnectionReset, |size| size == 0)
    }
}

fn tick(client: &mut Client) -> u64 {
    client.call("hash", Value::Null).unwrap().tick
}

/// The game computes ticks and answers others.
fn plays_on(running: &Running) {
    let mut client = running.client();
    let before = tick(&mut client);
    wait_until("the game computes ticks", || tick(&mut client) > before);
}

#[test]
fn the_file_tells_where_the_game_is() {
    let folder = tempdir().unwrap();
    let running = start(folder.path());
    let (path, value) = file(folder.path());
    assert_eq!(path.file_name().unwrap().to_string_lossy(), format!("ball-{}.json", std::process::id()));
    assert_eq!((&value["name"], &value["build"]), (&json!("ball"), &json!(BUILD)));
    assert_eq!(value["token"].as_str().unwrap().len(), 32);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    assert!(now - value["started"].as_u64().unwrap() < 60);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
    drop(running);
    assert!(!path.exists());
}

#[test]
fn strangers_are_shut_out() {
    let folder = tempdir().unwrap();
    let running = start(folder.path());
    let token = file(folder.path()).1["token"].as_str().unwrap().to_owned();
    for line in [
        json!({"id": 0, "token": "0".repeat(32), "protocol": 1}).to_string(),
        json!({"id": 0, "protocol": 1}).to_string(),
        json!({"id": 1, "verb": "hash"}).to_string(),
        // What a web page can make a browser send.
        format!("POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n{{\"token\": \"{token}\"}}"),
        " ".repeat(1 << 13),
        String::new(),
    ] {
        let mut raw = Raw::new(folder.path());
        raw.write(format!("{line}\n"));
        assert!(raw.ends_in_silence(), "{line}");
    }
    // Without a word at all it takes the time that a greeting has.
    assert!(Raw::new(folder.path()).ends_in_silence());
    plays_on(&running);
}

#[test]
fn a_damaged_line_gives_an_error() {
    let folder = tempdir().unwrap();
    let _running = start(folder.path());
    let mut raw = Raw::greeted(folder.path());
    let deep = "[".repeat(100_000);
    for (line, id, cause) in [
        ("{\"id\": 1, \"verb\"", json!(null), "not JSON"),
        ("\u{0}\u{1}", json!(null), "not JSON"),
        (&deep, json!(null), "not JSON"),
        ("[1, 2]", json!(null), "whole number as `id`"),
        ("{\"verb\": \"hash\"}", json!(null), "whole number as `id`"),
        ("{\"id\": 7}", json!(7), "a text as `verb`"),
        ("{\"id\": 8, \"verb\": \"step\", \"args\": [3]}", json!(8), "as `count`"),
    ] {
        raw.write(format!("{line}\n"));
        let answer = raw.read();
        assert_eq!(answer["id"], id, "{answer}");
        assert!(answer["error"]["cause"].as_str().unwrap().contains(cause), "{answer}");
    }
    raw.write([&b"\xff\xfe\n"[..]].concat());
    assert!(raw.read()["error"]["cause"].as_str().unwrap().contains("not JSON"));
    raw.write("{\"id\": 9, \"verb\": \"hash\"}\n");
    assert_eq!(raw.read()["id"], 9);
}

#[test]
fn a_line_has_a_limit() {
    let folder = tempdir().unwrap();
    let running = start(folder.path());
    let mut raw = Raw::greeted(folder.path());
    let request = |size: usize| {
        let empty = json!({"id": 1, "verb": "hash", "args": ""}).to_string().len();
        json!({"id": 1, "verb": "hash", "args": "x".repeat(size - empty)}).to_string() + "\n"
    };
    raw.write(request(REQUEST_LIMIT));
    assert_eq!(raw.read()["id"], 1);
    // The answer comes before the line has an end, and the next line counts.
    raw.write("x".repeat(3 * REQUEST_LIMIT));
    assert!(raw.read()["error"]["cause"].as_str().unwrap().contains("at most 1048576 bytes"));
    raw.write("x".repeat(REQUEST_LIMIT));
    raw.write("\n{\"id\": 2, \"verb\": \"hash\"}\n");
    assert_eq!(raw.read()["id"], 2);
    raw.write(request(REQUEST_LIMIT + 1));
    assert!(raw.read()["error"]["cause"].as_str().unwrap().contains("at most 1048576 bytes"));
    let mut client = running.client();
    let failure = client.call("paint", json!({"color": "x".repeat(REQUEST_LIMIT)})).unwrap_err();
    assert!(failure.cause.contains("at most 1048576"), "{failure}");
}

#[test]
fn a_line_without_an_end_blocks_nobody() {
    let folder = tempdir().unwrap();
    let running = start(folder.path());
    let mut raw = Raw::greeted(folder.path());
    raw.write("{\"id\": 1, \"verb\": \"pau");
    plays_on(&running);
    raw.write("se\"}\n");
    let tick = raw.read()["tick"].as_u64().unwrap();
    raw.write("{\"id\": 2, \"verb\": \"resume\"}");
    drop(raw);
    std::thread::sleep(Duration::from_millis(30));
    let answer = running.client().call("hash", Value::Null).unwrap();
    assert_eq!(answer.tick, tick, "half a request does nothing");
}

#[test]
fn a_client_that_never_reads_blocks_nobody() {
    let folder = tempdir().unwrap();
    let running = start(folder.path());
    let mut raw = Raw::greeted(folder.path());
    raw.0.get_mut().set_write_timeout(Some(Duration::from_millis(300))).unwrap();
    // Each answer is as long as its request. Write until nothing more goes in.
    let line = json!({"id": 1, "verb": "paint", "args": {"color": "x".repeat(100_000)}}).to_string() + "\n";
    let full = (0..2000).any(|_| raw.0.get_mut().write_all(line.as_bytes()).is_err());
    assert!(full, "the game kept reading for a client that does not");
    plays_on(&running);
    let began = Instant::now();
    drop(running);
    // Less than the time that a client has to read an answer.
    assert!(began.elapsed() < Duration::from_secs(8), "{:?}", began.elapsed());
}

/// Nobody waits for the rest of its steps, so they are not computed.
#[test]
fn a_client_that_dies_takes_its_work_along() {
    dies_after(&json!({"id": 2, "verb": "hash"}).to_string());
}

/// Its end lies behind more input than the game reads ahead.
#[test]
fn a_client_that_dies_behind_much_input_does_too() {
    let long = json!({"id": 2, "verb": "hash", "args": "x".repeat(650_000)}).to_string();
    dies_after(&format!("{long}\n{long}"));
}

fn dies_after(more: &str) {
    let folder = tempdir().unwrap();
    let running = start(folder.path());
    let mut raw = Raw::greeted(folder.path());
    raw.write(format!("{}\n", json!({"id": 1, "verb": "step", "args": {"count": 4_000_000_000_u64}})));
    // Nothing else here holds the world.
    wait_until("the steps begin", || running.client().held);
    // Others are answered while it steps.
    let mut client = running.client();
    let before = tick(&mut client);
    wait_until("the steps go on", || tick(&mut client) > before);
    assert!(client.call("log", json!({"since": 0})).is_ok());
    // Only now, since too much input ends the steps before the client does. The game may then
    // close the connection before it has taken all of it.
    let _ = raw.0.get_ref().write_all(format!("{more}\n").as_bytes());
    raw.0.get_ref().shutdown(std::net::Shutdown::Both).unwrap_or_default();
    drop(raw);
    wait_until("the steps end", || {
        let before = tick(&mut client);
        std::thread::sleep(Duration::from_millis(50));
        tick(&mut client) == before
    });
    client.call("resume", Value::Null).unwrap();
    plays_on(&running);
}

#[test]
fn two_clients_at_once() {
    let folder = tempdir().unwrap();
    let running = start(folder.path());
    let clients: Vec<_> = (0..2)
        .map(|own| {
            let mut client = running.client();
            std::thread::spawn(move || {
                for i in 0..300 {
                    let color = format!("{own}/{i}");
                    let answer = client.call("paint", json!({"color": color})).unwrap();
                    assert_eq!(answer.value, json!({"painted": color}));
                }
                client.call("step", json!({"count": 100})).unwrap().tick
            })
        })
        .collect();
    let ticks: Vec<u64> = clients.into_iter().map(|client| client.join().unwrap()).collect();
    // Both waited for all of their own steps.
    assert!(ticks[0].abs_diff(ticks[1]) >= 100, "{ticks:?}");
}

#[test]
fn a_slow_answer_ends_the_patience_of_the_client() {
    let folder = tempdir().unwrap();
    let running = start(folder.path());
    let mut client = running.client();
    client.timeout = Duration::from_millis(20);
    let failure = client.call("nap", json!({"ms": 1000})).unwrap_err();
    assert!(failure.cause.contains("ball did not answer within"), "{failure}");
    // The late answer is not taken for that of the next request.
    client.timeout = Duration::from_secs(30);
    assert_eq!(client.call("paint", json!({"color": 1})).unwrap().value, json!({"painted": 1}));
}

#[test]
fn games_do_not_disturb_each_other() {
    let (folder, other) = (tempdir().unwrap(), tempdir().unwrap());
    let one = start(folder.path());
    let two = Running::start(folder.path(), "second", Game::new(RATE), false);
    let far = start(other.path());
    let names = |root: &Path| entries(root).into_iter().map(|entry| entry.name).collect::<Vec<_>>();
    assert_eq!(names(folder.path()), ["ball", "second"]);
    assert_eq!(names(other.path()), ["ball"]);
    let held = two.client().call("pause", Value::Null).unwrap().tick;
    plays_on(&one);
    plays_on(&far);
    assert_eq!(two.client().call("hash", Value::Null).unwrap().tick, held);
    drop(one);
    assert_eq!(names(folder.path()), ["second"]);
    assert_eq!(two.client().call("hash", Value::Null).unwrap().tick, held);
    plays_on(&far);
}

#[test]
fn a_name_belongs_to_one_server() {
    let folder = tempdir().unwrap();
    let running = start(folder.path());
    let options = || agentengine_remote::Options { root: folder.path().to_owned(), build: String::new() };
    assert!(
        agentengine_remote::Server::start(options(), "ball").is_err_and(|f| f.cause.contains("already has a server"))
    );
    for name in ["", "a/b", "..", "a b", "a\\b"] {
        assert!(agentengine_remote::Server::start(options(), name).is_err(), "{name}");
    }
    plays_on(&running);
}

/// A crash leaves the file behind. Its port may be closed, or belong to
/// another program by now.
#[test]
fn the_file_of_a_dead_game_is_removed() {
    let folder = tempdir().unwrap();
    let running = start(folder.path());
    let (path, mut value) = file(folder.path());
    drop(running);
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    let leave = |value: &Value| std::fs::write(&path, value.to_string()).unwrap();
    let connect = || entries(folder.path())[0].connect().map(|client| client.is_some()).map_err(|f| f.cause);

    // A port that is open, but does not speak. The process is this one, so the file stays.
    value["port"] = port.into();
    leave(&value);
    std::thread::spawn(move || closed.incoming().flatten().take(2).for_each(drop));
    assert!(connect().unwrap_err().contains("closed the connection"));
    assert!(path.exists());
    let mut ended = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    value["pid"] = ended.id().into();
    ended.wait().unwrap();
    leave(&value);
    assert_eq!(connect(), Ok(false));
    assert!(!path.exists());
    // Nobody listens any more.
    leave(&value);
    assert_eq!(connect(), Ok(false));
    assert!(!path.exists());
    // Not a file of a game.
    std::fs::write(&path, "{\"name\": 5}").unwrap();
    assert!(entries(folder.path()).is_empty());
}

/// A server that starts again can have the name and the process of an old one.
#[test]
fn an_old_entry_does_not_remove_a_new_file() {
    let folder = tempdir().unwrap();
    let first = start(folder.path());
    let old = first.entry();
    drop(first);
    let second = start(folder.path());
    wait_until("the old port closes", || old.connect().is_ok_and(|client| client.is_none()));
    assert_eq!(entries(folder.path()).len(), 1);
    plays_on(&second);
}

/// Looking must not change anything, however often and at whatever moment. The
/// other run has no server at all.
#[test]
fn a_reader_does_not_change_the_hashes() {
    let game = || {
        let mut game = Game::new(RATE);
        game.script = (0..400).step_by(37).collect();
        game.driver.record(0, 1);
        game
    };
    let folder = tempdir().unwrap();
    let running = Running::start(folder.path(), "ball", game(), true);
    let mut client = running.client();
    let mut asked = 0;
    while asked <= 50 || tick(&mut client) < 400 {
        for (verb, args) in [
            ("state", json!({"paths": ["", "pushes/*"]})),
            ("log", json!({"since": 0})),
            ("stats", Value::Null),
            ("scenarios", Value::Null),
            ("frame", Value::Null),
            ("dance", Value::Null),
        ] {
            let _ = client.call(verb, args);
            asked += 1;
        }
    }
    let watched = running.stop().driver.finish().unwrap();
    // As long as the other, so that every tick with a request counts.
    let mut alone = game();
    (0..watched.until.0).for_each(|_| alone.step());
    let alone = alone.driver.finish().unwrap();
    assert_eq!((alone.commands.len(), alone.hashes.len()), (10, watched.hashes.len()));
    assert_eq!(first_difference(&alone.hashes, &watched.hashes), None);
}
