//! Pieces of the folder `kits` in a game: found, copied, changed and brought up to date.
use crate::helper::{CRATES, Project, copy, says};
use crate::mcp::Client;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// An engine with nothing in it but what `new` and `add` look at, and three pieces.
const ENGINE: [(&str, &str); 19] = [
    (
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n[workspace.package]\nversion = \"0.7.0\"\n",
    ),
    ("crates/agentengine/Cargo.toml", "[package]\nname = \"agentengine\"\nversion = \"0.7.0\"\nedition = \"2024\"\n"),
    ("crates/agentengine/src/lib.rs", ""),
    (
        "crates/game/Cargo.toml",
        "[package]\nname = \"agentengine-game\"\nversion = \"0.7.0\"\nedition = \"2024\"\n\
         [features]\nphysics = []\nphysics-flat = []\nremote = []\npackaged = []\n",
    ),
    ("crates/game/src/lib.rs", ""),
    (
        "vendor/freetype-sys/Cargo.toml",
        "[package]\nname = \"freetype-sys\"\nversion = \"0.23.0\"\nedition = \"2024\"\n",
    ),
    ("vendor/freetype-sys/src/lib.rs", ""),
    ("kits/README.md", ""),
    ("docs/recipes/README.md", "# Recipes\n"),
    (
        "docs/recipes/locked-door.md",
        "# How does a door open with a key?\n<!-- words: OnTriggerEnter, gate -->\n\nThe keys are a list in the state.\n\n\
         ```rust\nkeys: Vec<String>,\n```\n",
    ),
    (
        "docs/recipes/patrol.md",
        "# How does an enemy patrol?\n<!-- world: flat -->\n\nHe walks from place to place.\n\n```rust\nround: Vec<Vec2>,\n```\n",
    ),
    (
        "kits/feel/spring/kit.toml",
        "about = \"Goes back to where it was.\"\ntags = [\"bounce\"]\nworld = \"any\"\nuse = \"spring.step()\"\n",
    ),
    ("kits/feel/spring/src/spring.rs", "pub fn types(types: &mut Types) {}\n"),
    (
        "kits/prop/barrel/kit.toml",
        "about = \"A wooden barrel that falls.\"\ntags = [\"wood\"]\nworld = \"space\"\nneeds = [\"feel/spring\"]\n\
         use = \"prefab = \\\"barrel\\\"\"\n[[from]]\nfiles = [\"assets/textures/barrel.webp\"]\ntitle = \"Woods\"\n\
         author = \"Somebody\"\nlicence = \"CC0-1.0\"\nsource = \"https://example.com/woods\"\ndate = \"2026-12-24\"\n",
    ),
    ("kits/prop/barrel/assets/prefabs/barrel.toml", "body = {}\n"),
    ("kits/prop/barrel/assets/textures/barrel.webp", "\0wood"),
    (
        "kits/start/yard/kit.toml",
        "about = \"A yard with a barrel.\"\ntags = [\"yard\"]\nworld = \"space\"\nneeds = [\"prop/barrel\"]\nuse = \"Push it.\"\n",
    ),
    (
        "kits/start/yard/game/src/state.rs",
        "//! {{title}}.\nconst NAME: &str = \"yard\";\nfn types(types: &mut Types) {\n}\n",
    ),
    ("kits/start/yard/game/AGENTS.md", "# The map\n\nThe barrel is in the middle.\n"),
];

fn engine() -> (Project, PathBuf) {
    let place = Project::empty();
    let engine = place.root.join("engine");
    for (file, text) in ENGINE {
        write(&engine.join(file), text);
    }
    let picture = "kits/feel/transition/picture.jpg";
    let picture = fs::read(Path::new(CRATES).join("..").join(picture)).unwrap();
    for piece in ["feel/spring", "prop/barrel", "start/yard"] {
        fs::write(engine.join("kits").join(piece).join("picture.jpg"), &picture).unwrap();
    }
    (place, engine)
}

fn write(file: &Path, text: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

/// A game of its own with this engine.
fn game(place: &Project, words: &[&str]) -> (Project, String) {
    let said = place.good(&[&["new", "yard", "--engine"], words].concat());
    let mut game = Project::empty();
    game.root = place.root.join("yard");
    (game, said)
}

fn read(game: &Project, file: &str) -> String {
    fs::read_to_string(game.root.join(file)).unwrap()
}

#[test]
fn a_piece_belongs_to_the_game_that_added_it() {
    let (place, engine) = engine();
    let (game, _) = game(&place, &["engine", "--flat"]);
    // An older game has only what its own kind needs.
    game.edit("Cargo.toml", "[\"physics\", \"physics-flat\"]", "[\"physics-flat\"]");
    // With what it needs, and with all that is left to do.
    let said = game.good(&["add", "barrel"]);
    let parts = [
        "the game has prop/barrel, and what it needs: feel/spring",
        "copied: ",
        "CREDITS.md names 1 work of others",
        "todo: Cargo.toml: agentengine-game = { path = \"../engine/crates/game\", ",
        "features = [\"physics-flat\", \"physics\"] }",
        "use prop/barrel:\n  prefab = \"barrel\"",
        "`agentengine kits feel/spring` tells how to use what came with it",
    ];
    says(&said, &parts);
    assert!(!said.contains("spring.step()") && !said.contains("mod kit"), "{said}");
    says(&read(&game, "src/kit.rs"), &["pub mod spring;\n", "    spring::types(types);\n"]);
    let credit = "- prop/barrel: \"Woods\" by Somebody, CC0-1.0, <https://example.com/woods>, taken 2026-12-24.";
    says(&read(&game, "CREDITS.md"), &[credit]);
    let list = read(&game, "kits.toml");
    says(&list, &["[\"feel/spring\"]\nengine = \"0.7.0\"\n", "\"src/kit/spring.rs\" = \"", "[\"prop/barrel\"]"]);
    says(&game.good(&["add", "prop/barrel"]), &["the game already has prop/barrel"]);
    assert_eq!(read(&game, "kits.toml"), list);

    // The engine has something new for both files, and the game has changed one of them.
    write(&engine.join("kits/feel/spring/src/spring.rs"), "// New.\n");
    write(&engine.join("kits/prop/barrel/assets/prefabs/barrel.toml"), "body.mass = 2\n");
    game.write("assets/prefabs/barrel.toml", "body.mass = 9\n");
    let said = game.good(&["add"]);
    says(&said, &["updated: src/kit/spring.rs", "left alone, ", ": assets/prefabs/barrel.toml", "`--force`"]);
    assert_eq!(read(&game, "assets/prefabs/barrel.toml"), "body.mass = 9\n");
    // It has no components any more.
    says(&read(&game, "src/kit.rs"), &["pub mod spring;\n", "types(_types: "]);
    says(&game.bad(2, &["add", "--force"]), &["needs the names", "feel/spring, prop/barrel"]);
    says(&game.good(&["add", "barrel", "--force"]), &["replaced: assets/prefabs/barrel.toml", ".x/kits"]);
    assert_eq!(read(&game, "assets/prefabs/barrel.toml"), "body.mass = 2\n");
    assert_eq!(read(&game, ".x/kits/assets/prefabs/barrel.toml"), "body.mass = 9\n");

    // What the game deletes stays away, until somebody asks for it by name.
    fs::remove_file(game.root.join("src/kit/spring.rs")).unwrap();
    for _ in 0..2 {
        says(&game.good(&["add"]), &["not copied again, because the game has deleted them: src/kit/spring.rs"]);
        assert!(!read(&game, "src/kit.rs").contains("spring"));
    }
    says(&game.good(&["add", "spring"]), &["the game has feel/spring", "copied: src/kit/spring.rs"]);
    // Without any file of them, both are gone, and so is what the credits said.
    for file in ["src/kit/spring.rs", "assets/prefabs/barrel.toml", "assets/textures/barrel.webp"] {
        fs::remove_file(game.root.join(file)).unwrap();
    }
    game.good(&["add"]);
    assert!(!read(&game, "kits.toml").contains('[') && !read(&game, "CREDITS.md").contains("Woods"));

    says(&game.bad(1, &["add", "barrl"]), &["there is no piece `barrl`", "did you mean `barrel`?"]);
    says(&game.bad(2, &["add", "yard"]), &["the beginning of a new game", "agentengine new NAME --start yard"]);
}

#[test]
fn an_older_game_learns_what_is_missing() {
    let (place, _) = engine();
    let (game, _) = game(&place, &["engine", "--space"]);
    // As before there were pieces, and with a file that is in the way.
    fs::remove_file(game.root.join("src/kit.rs")).unwrap();
    game.edit("src/main.rs", "mod kit;\n", "");
    game.edit("src/state.rs", "        crate::kit::types(types);\n", "");
    write(&game.root.join("assets/prefabs/barrel.toml"), "mesh.box = {}\n");
    let said = game.good(&["add", "barrel"]);
    let parts = [
        "left alone, because the game has its own: assets/prefabs/barrel.toml",
        "src/main.rs has the new line `mod kit;`",
        "todo: src/state.rs:",
        "`crate::kit::types(types);` in `fn types`",
    ];
    says(&said, &parts);
    assert!(!said.contains("Cargo.toml"), "{said}");
    says(&read(&game, "src/main.rs"), &["mod kit;\nmod state;"]);
    says(&read(&game, "kits.toml"), &["\"assets/prefabs/barrel.toml\" = \"own\""]);
    says(&game.good(&["add"]), &["up to date", "left alone, "]);
    assert_eq!(read(&game, "assets/prefabs/barrel.toml"), "mesh.box = {}\n");
}

#[test]
fn a_starting_point_is_a_game_with_its_pieces() {
    let (place, engine) = engine();
    let at = engine.to_string_lossy().into_owned();
    says(&place.bad(1, &["new", "yard", "--engine", &at, "--start", "yart"]), &["`yart`", "did you mean `yard`?"]);
    says(&place.bad(2, &["new", "yard", "--engine", &at, "--start", "yard", "--flat"]), &["the world `space`"]);
    says(&place.good(&["new", "small", "--engine", "engine"]), &["--start yard", "`agentengine kits start`"]);
    let said = place.good(&["new", "my-yard", "--engine", "engine", "--start", "yard"]);
    let parts = [
        "made my-yard, a game in three dimensions from start/yard",
        " finished pieces",
        "read my-yard/AGENTS.md",
        "next: ",
    ];
    says(&said, &parts);
    let mut game = Project::empty();
    game.root = place.root.join("my-yard");
    // Its own state instead of the example, with the name of the game in it, and nothing else of the example.
    says(&read(&game, "src/state.rs"), &["//! My Yard.\nconst NAME: &str = \"my-yard\";\n"]);
    let page = read(&game, "AGENTS.md");
    says(
        &page,
        &["# My Yard\n\nThe barrel is in the middle.\n\n## One round", "`agentengine recipes ten things in space`"],
    );
    assert!(game.root.join("assets/prefabs/barrel.toml").exists() && !game.root.join("assets/scenes").exists());
    says(&read(&game, "Cargo.toml"), &["features = [\"physics\", \"physics-flat\"] }"]);
    says(&read(&game, "kits.toml"), &["feel/spring", "prop/barrel", "start/yard"]);
    says(&game.good(&["kits", "start"]), &["start/yard (space): ", "take it: agentengine new NAME --start yard"]);
}

#[test]
fn recipes_come_with_the_engine() {
    let (place, _engine) = engine();
    let (game, _) = game(&place, &["engine", "--flat"]);
    let all = game.good(&["recipes"]);
    says(&all, &["locked-door         How does a door open", "patrol       flat   How does", "2 recipes."]);
    // By its name, by what somebody asks, and by the word of another engine.
    let door = "The keys are a list in the state.";
    for words in [&["locked-door"][..], &["how do doors open"], &["OnTriggerEnter"], &["Gates"]] {
        says(&game.good(&[&["recipes"], words].concat()), &["# How does a door open with a key?", door]);
    }
    // Whoever makes the other kind of game is told that the names differ.
    let said = game.good(&["recipes", "patrolling"]);
    assert!(said.contains("He walks from place to place.") && !said.contains("In space the same names"), "{said}");
    game.write("src/state.rs", "pub physics: Physics,\n");
    says(&game.good(&["recipes", "patrolling"]), &["He walks from", "In space the same names have no 2"]);
    let none = game.bad(1, &["recipes", "lokked"]);
    says(&none, &["no recipe is about `lokked`", "`agentengine kits lokked`"]);
    says(&game.bad(1, &["kits", "gate"]), &["`agentengine recipes gate` tells how"]);
    let value: serde_json::Value = serde_json::from_str(&game.good(&["recipes", "door", "--json"])).unwrap();
    assert_eq!(value["recipes"][0]["name"], "locked-door");
    assert!(value["recipes"][0]["text"].as_str().unwrap().contains(door));
    let mut client = Client::start(&game);
    let (said, failed, _) = client.tool("recipes", json!({"words": "a key for a door"}));
    assert!(!failed && said.contains(door), "{said}");
}

#[test]
fn agents_see_the_pieces_and_their_pictures() {
    let (place, engine) = engine();
    let (game, _) = game(&place, &["engine", "--space"]);
    says(&game.good(&["kits"]), &["feel   spring", "prop   space: barrel", "3 pieces."]);
    says(
        &game.good(&["kits", "--all"]),
        &["feel/spring", "Goes back", "prop/barrel", "space", "start/yard", "3 pieces."],
    );
    let said = game.good(&["kits", "wood"]);
    assert!(said.contains("prop/barrel") && !said.contains("feel/spring"), "{said}");
    let picture = engine.join("kits/prop/barrel/picture.jpg");
    let picture = picture.to_string_lossy();
    let start = "agentengine new NAME --start yard";
    let parts = ["A wooden barrel that falls.", &picture, "feel/spring", start, "prefab = \"barrel\""];
    says(&game.good(&["kits", "prop/barrel"]), &parts);
    says(&game.good(&["kits", "prop/barrel", "--all"]), &["Woods"]);
    says(&game.bad(1, &["kits", "prop/barrl"]), &["no piece `prop/barrl`", "`prop/barrel`"]);
    says(&game.good(&["kits", "--sheet", "wood", "a.png"]), &["a.png", "1 picture"]);
    assert!(game.root.join("a.png").metadata().unwrap().len() > 10_000);

    let mut client = Client::start(&game);
    let (said, failed, pictures) = client.tool("kits", json!({"words": "barrel"}));
    assert!(!failed && pictures == 1 && said.contains("A wooden barrel"), "{said}");
    assert_eq!(client.tool("kits", json!({"sheet": true})).2, 1);
    let (said, failed, _) = client.tool("kits", json!({"add": ["barrel"]}));
    assert!(!failed && said.contains("the game has prop/barrel"), "{said}");
    let (said, failed, _) = client.tool("kits", json!({"update": true}));
    assert!(!failed && said.contains("up to date"), "{said}");
}

/// Git at an address on this computer, as the program and cargo call it.
fn local(game: &mut Project, home: &Path) {
    // Cargo keeps what it fetches from there apart from what belongs to whoever runs the tests.
    let _ = fs::remove_dir_all(home.join("git"));
    fs::create_dir_all(home).unwrap();
    let real = std::env::var_os("CARGO_HOME").map(PathBuf::from);
    let real = real.or_else(|| Some(std::env::home_dir()?.join(".cargo"))).unwrap().join("registry");
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(real, home.join("registry"));
    #[cfg(windows)]
    let _ = std::os::windows::fs::symlink_dir(real, home.join("registry"));
    for (name, value) in [
        ("CARGO_HOME", &*home.to_string_lossy()),
        // The address has to be asked once, and nothing else has to be.
        ("CARGO_NET_OFFLINE", "false"),
        ("CARGO_HTTP_PROXY", "http://127.0.0.1:1"),
        ("CARGO_NET_RETRY", "0"),
        ("GIT_CONFIG_COUNT", "1"),
        ("GIT_CONFIG_KEY_0", "protocol.file.allow"),
        ("GIT_CONFIG_VALUE_0", "always"),
    ] {
        game.more.push((name, value.to_owned()));
    }
}

/// Of a repository on this computer: `file:///games/engine`, or `file:///C:/games/engine`.
fn address(folder: &Path) -> String {
    let path = folder.to_string_lossy().replace('\\', "/");
    format!("file:///{}", path.trim_start_matches('/'))
}

/// Everything in this folder as a commit. The same files give the same one.
fn commit(folder: &Path) -> String {
    let git = |words: &[&str]| {
        let who = ["-c", "user.name=test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false"];
        let mut git = Command::new("git");
        git.env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z").env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z");
        let out = git.arg("-C").arg(folder).args(who).args(words).output().unwrap();
        assert!(out.status.success(), "{words:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-q", "--allow-empty", "-m", "All"]);
    git(&["rev-parse", "HEAD"])
}

#[test]
fn the_pieces_are_those_of_the_engine_at_an_address() {
    let (mut place, engine) = engine();
    let (first, address) = (commit(&engine), address(&engine));
    let home = place.root.join("home");
    local(&mut place, &home);
    // Nobody has fetched it before `--start` looks for the piece.
    let from = format!("{address}#{first}");
    let said = place.good(&["new", "yard", "--engine", &from, "--start", "yard"]);
    says(&said, &["made yard", "from start/yard", "it has these pieces: ", "Push it."]);
    let mut game = Project::empty();
    game.root = place.root.join("yard");
    game.more.clone_from(&place.more);
    let checkout = home.join("git").join("checkouts").to_string_lossy().into_owned();
    says(&game.good(&["kits", "prop/barrel"]), &["picture: ", &checkout, "picture.jpg"]);
    says(&read(&game, "kits.toml"), &["[\"prop/barrel\"]\nengine = \"0.7.0 ", &first[..12]]);
    write(&engine.join("kits/feel/spring/src/spring.rs"), "// New.\n");
    let second = commit(&engine);
    says(&game.good(&["add"]), &["up to date"]);
    game.edit("Cargo.toml", &first, &second);
    says(&game.good(&["add"]), &["brought 3 pieces up to date", "updated: src/kit/spring.rs"]);
    says(&read(&game, "kits.toml"), &["[\"feel/spring\"]\nengine = \"0.7.0 ", &second[..12]]);
}

/// The whole engine, once more for each way to have it: a folder, a submodule and an address of Git.
#[test]
fn a_piece_compiles_however_a_game_has_the_engine() {
    let place = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kits");
    // Always at the same place, because cargo tells builds apart by it.
    let (engine, here) = (place.join("engine"), Path::new(CRATES).join(".."));
    let _ = fs::remove_dir_all(&engine);
    for part in ["crates", "docs", "kits", "vendor"] {
        copy(&here.join(part), &engine.join(part));
    }
    let _ = fs::remove_dir_all(engine.join("kits/assets"));
    for file in ["Cargo.toml", "LICENSE-APACHE", "LICENSE-MIT"] {
        fs::copy(here.join(file), engine.join(file)).unwrap();
    }
    let rev = commit(&engine);
    // Each commit of the engine has builds of its own, and nobody needs those of older ones.
    let revs = place.join("revs");
    let mut known = fs::read_to_string(&revs).unwrap_or_default();
    if !known.contains(&rev) {
        if known.lines().count() >= 3 {
            fs::remove_dir_all(place.join("builds")).unwrap();
            known.clear();
        }
        fs::write(revs, known + &rev + "\n").unwrap();
    }
    let address = address(&engine);
    let here = here.to_string_lossy().into_owned();
    for (name, from, builds) in [
        ("by-folder", here, "new-games"),
        ("by-submodule", format!("submodule={address}"), "kits/builds"),
        ("by-address", format!("{address}#{rev}"), "kits/builds"),
    ] {
        let mut game = Project::empty();
        game.root.clone_from(&place);
        // The repository of this engine is not that of the game.
        game.more.push(("GIT_CEILING_DIRECTORIES", place.to_string_lossy().into_owned()));
        if name != "by-folder" {
            local(&mut game, &place.join("home"));
        }
        let _ = fs::remove_dir_all(place.join(name));
        game.good(&["new", name, "--engine", &from]);
        game.root.push(name);
        game.builds = builds;
        game.lock();
        says(&game.good(&["add", "transition"]), &["the game has feel/transition", "copied: src/kit/transition.rs"]);
        let commit = if name == "by-folder" { "engine = \"0.1.0" } else { &rev[..12] };
        says(&read(&game, "kits.toml"), &[commit, "\"src/kit/transition.rs\" = "]);
        // As its text tells, in short.
        game.edit("src/state.rs", "    pub taken: u32,\n", "    pub taken: u32,\n    pub change: Transition,\n");
        game.edit("src/state.rs", "taken: 0, menu", "taken: 0, change: Transition::new(Cover::Circle), menu");
        game.edit("src/state.rs", "//! The state", "use crate::kit::transition::{Cover, Transition};\n//! The state");
        let state = read(&game, "src/state.rs");
        let (first, rest) = state.split_once('\n').unwrap();
        let (second, rest) = rest.split_once('\n').unwrap();
        game.write("src/state.rs", &format!("{second}\n{first}\n{rest}"));
        says(&game.good(&["check", "--timeout", "600"]), &["ok: the code compiles"]);
        let own = read(&game, "src/kit/transition.rs") + "// Mine.\n";
        game.write("src/kit/transition.rs", &own);
        says(&game.good(&["add"]), &["left alone, ", "src/kit/transition.rs"]);
        assert_eq!(read(&game, "src/kit/transition.rs"), own);
    }
}
