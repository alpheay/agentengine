//! What only shows when the game is a process of its own: its end.
mod game;

use agentengine_remote::{Client, KEEP, Lost, entries};
use game::{Game, Running, wait_until};
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tempfile::tempdir;

const ROOT: &str = "ENGINE_REMOTE_PLAYS_HERE";

/// The game that the other tests start: this program again, with a folder.
#[test]
fn the_game() {
    let Some(root) = std::env::var_os(ROOT) else { return };
    let running = Running::start(Path::new(&root), "ball", Game::new(1000), false);
    drop(running.wait());
}

fn start(root: &Path, keep: &str) -> (Child, Client) {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["the_game", "--exact"]).env(ROOT, root).env(KEEP, keep);
    let child = command.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    wait_until("the game has a file", || !entries(root).is_empty());
    (child, entries(root)[0].connect().unwrap().unwrap())
}

#[test]
fn a_forgotten_game_ends() {
    let folder = tempdir().unwrap();
    let (mut child, mut client) = start(folder.path(), "1");
    // As long as somebody is there, it stays, also when he waits for something else before he goes on.
    std::thread::sleep(Duration::from_millis(1600));
    client.call("hash", Value::Null).unwrap();
    assert!(child.try_wait().unwrap().is_none());
    drop(client);
    wait_until("it ends", || child.try_wait().unwrap().is_some());
    assert!(entries(folder.path()).is_empty());
}

#[test]
fn a_stuck_game_can_be_ended() {
    let folder = tempdir().unwrap();
    let (mut child, mut client) = start(folder.path(), "");
    client.timeout = Duration::from_millis(50);
    client.call("nap", json!({"ms": 3_600_000})).unwrap_err();
    let mut second = entries(folder.path())[0].connect().unwrap().unwrap();
    second.call("kill", Value::Null).unwrap_err();
    assert_eq!((second.lost, second.crash.clone()), (Some(Lost::Ended), None));
    wait_until("it ends", || child.try_wait().unwrap().is_some());
    assert!(entries(folder.path()).is_empty());
}
