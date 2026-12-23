//! The binary that compares two recordings.
use agentengine_core::Tick;
use agentengine_sim::Replay;
use std::path::PathBuf;
use std::process::Command;
use tempfile::{TempDir, tempdir};

fn file(folder: &TempDir, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
    let path = folder.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn replay(folder: &TempDir, name: &str, hashes: &[(u64, u64)]) -> PathBuf {
    let hashes: Vec<_> = hashes.iter().map(|(tick, hash)| (Tick(*tick), *hash)).collect();
    let (from, until) = (hashes[0].0, hashes[hashes.len() - 1].0);
    file(folder, name, Replay { from, until, hashes, ..Replay::default() }.to_bytes())
}

/// The exit code, and what it said.
fn hashes(a: &PathBuf, b: &PathBuf) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hashes")).args([a, b]).output().unwrap();
    (out.status.code().unwrap(), String::from_utf8([out.stdout, out.stderr].concat()).unwrap())
}

#[test]
fn replays() {
    let folder = tempdir().unwrap();
    let a = replay(&folder, "a", &[(5, 1), (10, 2), (15, 3), (20, 4)]);
    let b = replay(&folder, "b", &[(5, 1), (10, 2), (12, 9), (15, 0xbad), (20, 7)]);
    let none = "nothing before it agrees";
    assert_eq!(hashes(&a, &a), (0, "all 4 hashes agree\n".into()));
    let expected =
        "first difference at tick 15: 0000000000000003 and 0000000000000bad, tick 10 agrees\n1 of 1 lists differ\n";
    assert_eq!(hashes(&a, &b), (1, expected.into()));
    let c = replay(&folder, "c", &[(5, 2), (20, 4)]);
    assert!(hashes(&a, &c).1.contains(none));
    // Two sessions that share no tick prove nothing, and neither does a damaged file.
    let late = replay(&folder, "late", &[(100, 1), (101, 2)]);
    assert_eq!(hashes(&a, &late), (2, "no tick has a hash in both files\n".into()));
    let whole = std::fs::read(&a).unwrap();
    let cut = file(&folder, "cut", &whole[..whole.len() - 3]);
    assert_eq!(hashes(&cut, &a).0, 2);
}

#[test]
fn lists() {
    let folder = tempdir().unwrap();
    let a = file(&folder, "a", r#"{"maths": {"tick 60": "0a", "tick 120": "0b"}, "ships": {"tick 60": "1"}}"#);
    let b = file(&folder, "b", r#"{"ships": {"tick 60": "1"}, "maths": {"tick 60": "0a", "tick 120": "0c"}}"#);
    let (code, text) = hashes(&a, &b);
    assert_eq!((code, text.lines().count()), (1, 2), "{text}");
    // Nothing about the list that agrees, or a caller would show it as a problem.
    assert!(text.starts_with("maths: first difference at tick 120: ") && text.ends_with("\n1 of 2 lists differ\n"));
    for other in [r#"{"maths": {"tick 60": "0a", "tick 120": "0b"}}"#, r#"{"maths": 5}"#, "[]", "{}", "maths"] {
        assert_eq!(hashes(&a, &file(&folder, "other", other)).0, 2, "{other}");
    }
    let empty = file(&folder, "empty", "{}");
    assert_eq!(hashes(&empty, &empty).0, 2);
}
