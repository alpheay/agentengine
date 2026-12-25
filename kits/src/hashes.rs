//! `cargo run --release -p kits -- --hashes FILE [OTHER]`: plays every scene and every small game of the pieces with the
//! same keys, and writes down a number for the whole state after some ticks. Two computers that agree to the last bit
//! write the same file. With the file of another computer it tells which games differ, and from where on.
use crate::reader::kit;
use crate::stage::Stage;
use crate::{Work, lay};
use agentengine_game::prelude::{Random, Result};
use agentengine_game::{Game, Play};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::ExitCode;

const TICKS: [u64; 8] = [0, 1, 10, 60, 120, 240, 420, 600];
/// So long goes on what the player does.
const HOLD: u64 = 12;
const WAYS: [&str; 8] = ["w", "a", "s", "d", "up", "left", "down", "right"];

pub fn write(files: &[String]) -> ExitCode {
    if files.is_empty() {
        eprintln!("error: this needs the name of a file\n  fix: `cargo run --release -p kits -- --hashes mac.txt`");
        return ExitCode::from(2);
    }
    let (good, told) = compare(files);
    told.iter().for_each(|line| println!("{line}"));
    if good { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Write the first file, and compare it with the others. Whether all is well, and what there is to say.
pub fn compare(files: &[String]) -> (bool, Vec<String>) {
    let [file, others @ ..] = files else { return (false, Vec::new()) };
    let all = all();
    let bad: Vec<&str> = all.lines().filter(|line| line.contains(" error ")).collect();
    if let Err(e) = std::fs::write(file, &all) {
        return (false, vec![format!("{file}: {e}")]);
    }
    let own = games(&all);
    let mut good = bad.is_empty();
    let mut told = vec![format!("{} games, {} of them with an error", own.len(), bad.len())];
    told.extend(bad.iter().map(|line| format!("  {line}")));
    for other in others {
        let text = match std::fs::read_to_string(other) {
            Ok(text) => text,
            Err(e) => return (false, vec![format!("{other}: {e}")]),
        };
        let differ = differences(&own, &games(&text));
        good &= differ.is_empty();
        told.push(format!("{other}: {} games differ", differ.len()));
        told.extend(differ.iter().map(|line| format!("  {line}")));
    }
    (good, told)
}

fn all() -> String {
    if let Err(e) = lay::lay(Path::new(lay::KITS), &lay::of_all()) {
        return format!("- error {e}\n");
    }
    let (kits, _) = kit::all(Path::new(lay::KITS));
    let mut text = String::new();
    for piece in crate::PIECES {
        for scene in lay::scenes(piece) {
            text += &lines(&format!("scene {scene}"), || Play::<Stage>::in_folder(lay::KITS, 1, Some(&scene)));
        }
        text += &crate::demo(piece, Hash(&kits)).unwrap_or_default();
    }
    text
}

struct Hash<'a>(&'a [kit::Kit]);
impl Work for Hash<'_> {
    type Done = String;
    fn with<G: Game>(self, piece: &str) -> String {
        lines(&format!("game {piece}"), || {
            if !crate::is_start(piece) {
                return Play::<G>::in_folder(lay::KITS, 1, None);
            }
            let folder = lay::folder_of_start(piece);
            lay::lay(&folder, &lay::of_start(self.0, piece))?;
            Play::<G>::in_folder(folder, 1, None)
        })
    }
}

/// `scene level/halls 60 0123456789abcdef`, for each of the ticks.
fn lines<G: Game>(name: &str, start: impl FnOnce() -> Result<Play<G>>) -> String {
    let played = catch_unwind(AssertUnwindSafe(|| start().map(|mut play| hashes(&mut play))));
    let mut text = String::new();
    match played {
        Ok(Ok(hashes)) => {
            for (tick, hash) in hashes {
                let _ = writeln!(text, "{name} {tick} {hash:016x}");
            }
        }
        Ok(Err(fault)) => text = format!("{name} error {}\n", fault.to_string().replace('\n', " ")),
        Err(_) => text = format!("{name} error it panicked, see above\n"),
    }
    text
}

fn hashes<G: Game>(play: &mut Play<G>) -> Vec<(u64, u64)> {
    let mut random = Random::new(7);
    let mut found = vec![(0, play.hash())];
    for tick in 1..=TICKS[TICKS.len() - 1] {
        if tick % HOLD == 1 {
            act(play, &mut random);
        }
        play.step(1);
        if TICKS.contains(&tick) {
            found.push((tick, play.hash()));
        }
    }
    found
}

/// Somebody who tries all keys, and is the same person on every computer.
fn act<G: Game>(play: &mut Play<G>, random: &mut Random) {
    let ends = |name: &str| ["quit", "exit", "leave"].iter().any(|word| name.contains(word));
    let bindings = play.controls().bindings();
    let axes: Vec<String> = bindings.axes().keys().cloned().collect();
    let mut taps: Vec<String> = bindings.actions().keys().filter(|name| !ends(name)).cloned().collect();
    for axis in axes {
        play.axis(&axis, random.whole(-2, 2) as f64 / 2.);
    }
    // A small game asks for keys and names no actions.
    for way in WAYS {
        play.release(way);
    }
    if let Some(way) = random.pick(&WAYS) {
        play.hold(way);
    }
    // Titles and menus wait for `enter`.
    taps.extend(["space", "e", "f", "1", "2", "mouse left", "enter"].map(str::to_owned));
    if let Some(tap) = random.pick(&taps) {
        play.press(tap);
    }
}

/// The ticks and hashes of each game.
fn games(text: &str) -> BTreeMap<&str, Vec<&str>> {
    let mut games: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for line in text.lines() {
        let mut words = line.match_indices(' ').map(|(at, _)| at);
        let Some(end) = words.nth(1) else { continue };
        games.entry(&line[..end]).or_default().push(&line[end + 1..]);
    }
    games
}

fn differences(own: &BTreeMap<&str, Vec<&str>>, other: &BTreeMap<&str, Vec<&str>>) -> Vec<String> {
    let mut told = Vec::new();
    for (name, here) in own {
        let Some(there) = other.get(name) else {
            told.push(format!("{name}: the other file has no such game"));
            continue;
        };
        if let Some((a, b)) = here.iter().zip(there).find(|(a, b)| a != b) {
            told.push(format!("{name}: `{a}` here and `{b}` there"));
        } else if here.len() != there.len() {
            told.push(format!("{name}: {} lines here and {} there", here.len(), there.len()));
        }
    }
    let absent = other.keys().filter(|name| !own.contains_key(*name));
    told.extend(absent.map(|name| format!("{name}: only the other file has this game")));
    told
}

#[test]
fn a_difference_is_told_with_its_first_tick() {
    let own = "scene a 0 11\nscene a 1 12\nscene a 10 13\ngame b/c 0 21\n";
    assert!(differences(&games(own), &games(own)).is_empty());
    let other = "scene a 0 11\nscene a 1 99\nscene a 10 98\ngame d 0 1\n";
    let told = differences(&games(own), &games(other));
    assert_eq!(told[1], "scene a: `1 12` here and `1 99` there");
    assert_eq!((told.len(), told[0].contains("game b/c"), told[2].contains("game d")), (3, true, true));
}
