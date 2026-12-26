//! Words that somebody guesses who has not read the help. What can only mean one thing is that, and for the others
//! there is the right way to say it.

/// Another word for a command or a step.
const SAME: &[(&str, &[&str])] = &[
    ("back", &["rewind"]),
    ("quit", &["stop", "kill", "exit", "end", "close", "shutdown"]),
    ("run", &["start", "launch"]),
    ("do", &["exec", "eval", "play", "script"]),
    ("list", &["status", "ps", "ls", "games"]),
    ("new", &["init", "create"]),
    ("kits", &["kit", "pieces", "piece", "catalog", "library", "store", "templates"]),
    ("add", &["install", "import"]),
    ("worktree", &["worktrees", "wt"]),
    ("recipes", &["recipe", "how", "howto", "cookbook", "examples", "example", "tutorial", "docs", "guide"]),
    ("check", &["lint", "validate"]),
    ("critic", &["criticise", "criticize", "critique", "judge", "review", "rate"]),
    ("test", &["tests"]),
    ("compare", &["diff"]),
    ("playtest", &["bots", "fuzz", "explore", "balance", "monkey", "autoplay"]),
    ("log", &["logs", "events", "output"]),
    ("step", &["tick", "ticks", "steps", "advance"]),
    ("state", &["get", "show", "print", "read", "query"]),
    ("set", &["put", "write", "change"]),
    ("expect", &["assert"]),
    ("repeat", &["loop"]),
    ("wait", &["sleep"]),
    ("resume", &["continue", "unpause"]),
    ("shot", &["screenshot", "picture", "snap", "capture"]),
    ("passes", &["gbuffer", "g-buffer", "buffers", "aov", "albedo", "normals", "overdraw", "wireframe"]),
    ("sheet", &["montage", "collage", "contact-sheet"]),
    ("motion", &["smooth", "smoothness", "jitter", "stutter", "judder", "feel"]),
    ("trace", &["why", "explain", "cause"]),
    ("press", &["tap", "key"]),
    ("ui", &["widgets"]),
    ("controls", &["keys", "bindings"]),
    ("tune", &["tweak", "adjust", "slider", "sliders", "dials", "panel"]),
    ("player", &["preferences", "settings"]),
    ("describe", &["types", "schema", "components"]),
    ("stats", &["perf", "fps", "profile", "timings"]),
];

/// What is no command here, and what to do instead.
const OTHERWISE: &[(&[&str], &str)] = &[
    (
        &["spawn"],
        "`set world/NAME {transform: {position: [0, 1, 0]}, mesh: {ball: {}}}` makes an entity, in a flat game with \
         `transform2` and `shape2`; `describe` lists the components",
    ),
    (&["despawn", "delete", "remove", "rm"], "`set world/NAME null` takes an entity out of the world"),
    (&["reset"], "`scenario start` begins the game anew; `scene NAME` begins one scene"),
    (
        &["undo", "restore"],
        "`load` goes back to what `save` kept, `back 5s` by some seconds; `try` puts all back by itself",
    ),
    (&["snapshot"], "`save` keeps the state, and `shot` takes a picture"),
    (&["monitor", "follow"], "`step 60 --watch PATH` shows how a value changes"),
    (&["build", "compile"], "`check` shows all mistakes, and `run` and `restart` build by themselves"),
    (&["export", "package", "dist"], "`cargo run -- --export dist` builds the game for players"),
    (&["entities", "world", "tree"], "`state world --depth 1` lists the entities"),
    (&["find", "search", "grep"], "`state \"world/*crate*\"`: a * stands for any part of a name"),
    (
        &["mouse", "pointer", "move", "rotate"],
        "`click X Y`, `input pointer X Y` without a click, or `input motion 40 0` to turn a view that has captured the \
         mouse",
    ),
    (&["look", "view"], "`shot` takes a picture, `inspect` tells what is in it, `state` shows values"),
    (
        &["effect", "effects", "assets", "prefabs", "models"],
        "`describe assets` lists those of the game; `sheet effect:NAME` shows one; `kits` lists finished ones",
    ),
    (&["commands"], "`describe commands` lists what `send` can give"),
];

/// The name of the command or step that is meant.
pub fn meant(word: &str) -> &str {
    SAME.iter().find(|(_, others)| others.contains(&word)).map_or(word, |(name, _)| name)
}

/// What to do instead of something that does not exist.
pub fn otherwise(word: &str) -> Option<&'static str> {
    OTHERWISE.iter().find(|(words, _)| words.contains(&word)).map(|(_, advice)| *advice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guess_never_hides_a_name() {
        let known: Vec<&str> = crate::COMMANDS.iter().chain(crate::step::NAMES).copied().collect();
        let mut seen = std::collections::BTreeSet::new();
        for (name, others) in SAME {
            assert!(known.contains(name), "{name}");
            for other in *others {
                assert!(!known.contains(other) && seen.insert(other), "{other}");
                assert_eq!(meant(other), *name);
            }
        }
        for word in OTHERWISE.iter().flat_map(|(words, _)| *words) {
            assert!(!known.contains(word) && seen.insert(word), "{word}");
        }
        assert_eq!((meant("quit"), meant("juggle")), ("quit", "juggle"));
    }
}
