//! What the server does by itself: note a panic, and end a game that nobody asks for any more.
use super::port::Reply;
use super::{PULSE, Shared};
use crate::Crash;
use serde_json::{Map, Value};
use std::backtrace::Backtrace;
use std::panic::PanicHookInfo;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, Once, Weak};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How many functions of the game a crash names, and how many requests it remembers.
const FRAMES: usize = 6;
pub const REQUESTS: usize = 6;
/// The longest part of a request that is remembered.
const REQUEST: usize = 120;
/// A panic that follows another so soon is a consequence of it, such as a poisoned lock.
const AFTERMATH: u64 = 2;
/// A crash file that is older than this helps nobody.
const OLD: Duration = Duration::from_secs(24 * 60 * 60);

static SERVERS: Mutex<Vec<Weak<Shared>>> = Mutex::new(Vec::new());

/// Write a file about every panic from now on. The hook that is there stays in front.
pub fn panics(shared: &Arc<Shared>) {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            before(info);
            note(info);
        }));
    });
    clean(shared);
    let mut servers = SERVERS.lock().unwrap_or_else(|e| e.into_inner());
    servers.retain(|server| server.strong_count() > 0);
    servers.push(Arc::downgrade(shared));
}

/// Nothing here may wait for a lock: the thread that panics can hold it.
fn note(info: &PanicHookInfo<'_>) {
    let Ok(servers) = SERVERS.try_lock() else { return };
    let servers: Vec<_> = servers.iter().filter_map(Weak::upgrade).collect();
    if servers.is_empty() {
        return;
    }
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
    let place = info.location().map_or_else(String::new, |at| format!("{}:{}:{}", at.file(), at.line(), at.column()));
    let here = std::env::current_dir().map(|folder| forward(&folder.to_string_lossy())).unwrap_or_default() + "/";
    let frames = frames(&Backtrace::force_capture().to_string(), &place, file!(), &here);
    for shared in servers {
        let Ok(mut panic) = shared.status.panic.try_lock() else { continue };
        if panic.as_ref().is_some_and(|first| time <= first.time + AFTERMATH) {
            continue;
        }
        let crash = Crash {
            name: shared.entry.name.clone(),
            pid: shared.entry.pid,
            tick: shared.status.tick.load(Ordering::Acquire),
            message: info.payload_as_str().unwrap_or("a panic without a message").to_owned(),
            place: place.clone(),
            thread: thread::current().name().unwrap_or_default().to_owned(),
            frames: frames.clone(),
            requests: shared.requests.try_lock().map(|list| list.iter().cloned().collect()).unwrap_or_default(),
            time,
        };
        // Without the file the panic is still in the output of the game.
        let _ = std::fs::write(crash.file(&shared.root), format!("{:#}\n", crash.to_value()));
        *panic = Some(crash);
    }
}

/// The functions of a backtrace that belong to the game, from the one that panicked on: neither those of
/// Rust and other libraries nor those of this engine. `own` is this file, as the compiler names it, and `here` the working
/// folder, with a slash.
fn frames(trace: &str, place: &str, own: &str, here: &str) -> Vec<String> {
    const FOREIGN: [&str; 6] =
        ["/rustc/", "/rustlib/", "/.cargo/", "/library/std/", "/library/core/", "/library/alloc/"];
    let (place, own) = (forward(place), forward(own));
    let mut all = Vec::new();
    let mut function = "";
    for line in trace.lines().map(str::trim) {
        let Some(at) = line.strip_prefix("at ").map(forward) else {
            function = line.split_once(": ").map_or(line, |(_, name)| name);
            continue;
        };
        let full = at.strip_prefix("./").map_or_else(|| at.clone(), |rest| format!("{here}{rest}"));
        all.push((full, short(function)));
    }
    // What comes before is the work of the panic itself.
    let start = all.iter().position(|(full, _)| full.ends_with(&place)).unwrap_or(0);
    // A program that `agentengine worktree` has copied names the folder where it was built, and a fix belongs in this one.
    // So nothing here may be compiled in that names a folder.
    let file = |full: &str| full.rsplitn(3, ':').last().unwrap_or_default().to_owned();
    let mut engine = own.clone();
    for known in [&file(&place), &own] {
        let built = all.iter().find_map(|(full, _)| Some(file(full).strip_suffix(known.as_str())?.to_owned()));
        let home = Path::new(here.trim_end_matches('/')).ancestors().find(|folder| folder.join(known).is_file());
        let home = home.map(|home| forward(&home.to_string_lossy()) + "/").filter(|_| !Path::new(known).is_absolute());
        if let (Some(built), Some(home)) = (built.as_ref().filter(|built| !built.is_empty()), &home) {
            for (full, _) in &mut all {
                *full = full.strip_prefix(built).map_or_else(|| full.clone(), |rest| format!("{home}{rest}"));
            }
        }
        if known == &own {
            engine = home.or(built).unwrap_or_default() + &own;
        }
    }
    let engine = engine.trim_end_matches("remote/src/server/watch.rs");
    let foreign = |full: &str| {
        let own = full.strip_prefix(engine).and_then(|rest| rest.split_once('/'));
        own.is_some_and(|(_, rest)| rest.starts_with("src/")) || FOREIGN.iter().any(|part| full.contains(part))
    };
    let own = all[start..].iter().filter(|(full, _)| !foreign(full));
    own.take(FRAMES).map(|(full, name)| format!("{} in {name}", full.strip_prefix(here).unwrap_or(full))).collect()
}

fn forward(path: &str) -> String {
    path.replace('\\', "/")
}

/// Without the hash that old names of functions end with, and without type arguments.
fn short(function: &str) -> &str {
    let name = match function.rsplit_once("::h") {
        Some((name, hash)) if hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => name,
        _ => function,
    };
    name.find('<').filter(|at| *at > 0).map_or(name, |at| &name[..at])
}

/// Remove what crashed games of this name have left long ago.
fn clean(shared: &Shared) {
    let Some(oldest) = SystemTime::now().checked_sub(OLD) else { return };
    let oldest = oldest.duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
    for crash in crate::crashes(&shared.root) {
        if crash.name == shared.entry.name && crash.time < oldest {
            crash.forget(&shared.root);
        }
    }
}

/// What a crash tells about a request. One that only looks says nothing about the reason.
pub fn remember(shared: &Shared, verb: &str, args: &Value) {
    const LOOKS: [&str; 14] = [
        "state",
        "meant",
        "hash",
        "stats",
        "log",
        "describe",
        "frame",
        "alive",
        "kill",
        "scenarios",
        "save",
        "shot",
        "sheet",
        "pause",
    ];
    // The parts in which a bot goes on say nothing either.
    if LOOKS.contains(&verb) || verb == "bot" && args["ticks"].is_null() {
        return;
    }
    let args = args.as_object().filter(|args| !args.is_empty());
    let plain = |args: &Map<String, Value>| {
        let mut args = args.clone();
        if ["step", "until"].contains(&verb) {
            // They only say how often the client wants to hear something.
            args.remove("ms");
            args.remove("soft");
        }
        // Its folder says nothing, and is long.
        if let Some(name) = args.get("file").and_then(Value::as_str).and_then(|file| file.rsplit(['/', '\\']).next()) {
            args.insert("file".into(), name.into());
        }
        Value::Object(args).to_string()
    };
    let mut text = args.map_or_else(|| verb.to_owned(), |args| format!("{verb} {}", plain(args)));
    if let Some((end, _)) = text.char_indices().nth(REQUEST) {
        text.truncate(end);
        text.push_str("...");
    }
    if let Ok(mut requests) = shared.requests.lock() {
        while requests.len() >= REQUESTS {
            requests.pop_front();
        }
        requests.push_back(text);
    }
}

/// End the game when nobody has asked for anything and nobody was connected for `keep`. An agent that is gone cannot do
/// it.
pub fn end_when_forgotten(shared: Arc<Shared>, keep: Duration) {
    let since = |shared: &Shared| shared.heard.lock().map_or(Duration::ZERO, |heard| heard.elapsed());
    // Whoever starts and ends many games should not wait for this thread.
    while since(&shared) < keep {
        thread::sleep(PULSE.min(keep));
        if shared.status.closing.load(Ordering::Acquire) {
            return;
        }
    }
    eprintln!("{} ends: nobody has asked for anything for {} s", shared.entry.name, keep.as_secs());
    if let Some(waiting) = shared.sim.send("quit", Value::Null) {
        let _: Reply = waiting.reply(Duration::from_secs(5));
    }
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        thread::sleep(PULSE);
        if shared.status.closing.load(Ordering::Acquire) {
            return;
        }
    }
    // It is stuck.
    shared.entry.remove();
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backtrace_names_the_functions_of_the_game() {
        let trace = |engine: &str, game: &str| {
            format!(
                "   0: std::backtrace::Backtrace::create
             at /rustc/20ddd/library/std/src/backtrace.rs:331:13
   1: note
             at {engine}/crates/remote/src/server/watch.rs:3:3
   2: ball::ai::find_path<ball::Grid>
             at {game}/src/ai.rs:55:9
   3: <T as agentengine_remote::SimSide>::step
             at {engine}/crates/sim/src/sim.rs:3:1
   4: serde::de::read::h0123456789abcdef
             at /home/me/.cargo/registry/src/serde/lib.rs:1:1
   5: ball::main::h0123456789abcdef
             at /home/me/lib/src/main.rs:88:5
   6: start"
            )
        };
        let own = "crates/remote/src/server/watch.rs";
        let expected = ["src/ai.rs:55:9 in ball::ai::find_path", "/home/me/lib/src/main.rs:88:5 in ball::main"];
        let beside = format!("/home/me/engine/{own}");
        assert_eq!(frames(&trace("/home/me/engine", "."), "src/ai.rs:55:9", &beside, "/home/me/ball/"), expected);
        // Built in another worktree and copied to this one, with the engine in it.
        let folder = tempfile::tempdir().unwrap();
        let here = format!("{}/", forward(&folder.path().to_string_lossy()));
        for file in ["src/ai.rs", "engine/crates/remote/src/server/watch.rs"] {
            std::fs::create_dir_all(folder.path().join(file).parent().unwrap()).unwrap();
            std::fs::write(folder.path().join(file), "").unwrap();
        }
        let inside = format!("engine/{own}");
        assert_eq!(frames(&trace("/old/engine", "/old"), "src/ai.rs:55:9", &inside, &here), expected);
        // Only the game was built again.
        assert_eq!(frames(&trace("/old/engine", "."), "src/ai.rs:55:9", &inside, &here), expected);
    }
}
