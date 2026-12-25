//! The real cargo takes what another game has built for its own.
use crate::helper::{Project, says};
use std::fs;

#[test]
fn cargo_does_not_compile_the_engine_for_a_second_game() {
    let place = Project::empty();
    // `FREE` in src/kept.rs: with less, nothing is kept.
    let disk = std::process::Command::new("df").args(["-Pk", &place.root.to_string_lossy()]).output();
    let free = disk.ok().and_then(|out| {
        String::from_utf8_lossy(&out.stdout).lines().nth(1)?.split_whitespace().nth(3)?.parse::<f64>().ok()
    });
    let free = free.map_or(f64::MAX, |kilobytes| kilobytes / 1_048_576.);
    assert!(
        free > 10.5,
        "this test needs more than 10 GB on the disk, since less is left alone, and {free:.1} are free"
    );
    let write = |file: &str, text: &str| {
        let file = place.root.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    };
    // An engine of one line, since this is only about the folders of cargo.
    let package = |name: &str| format!("[package]\nname = \"{name}\"\nedition = \"2024\"\n");
    write("engine/crates/game/Cargo.toml", &package("agentengine-game"));
    write("engine/crates/game/src/lib.rs", "pub fn hello(name: &str) { println!(\"hello {name}\") }");
    // It counts how often it is compiled.
    let count = "use std::io::Write;
        fn main() {
            println!(\"cargo::rerun-if-changed=build.rs\");
            let mut file = std::fs::File::options().create(true).append(true).open(\"../../../count\").unwrap();
            file.write_all(b\"x\").unwrap();
        }";
    write("engine/crates/game/build.rs", count);
    let games = ["one", "two"].map(|game| {
        let engine = "[dependencies]\nagentengine-game.path = \"../engine/crates/game\"\n[workspace]\n";
        write(&format!("{game}/Cargo.toml"), &(package("ball") + engine));
        write(&format!("{game}/src/main.rs"), &format!("fn main() {{ agentengine_game::hello(\"{game}\") }}"));
        place.root.join(game)
    });
    let call = |program: Option<&str>, game: &std::path::Path, words: &[&str]| {
        let mut command = place.command(words);
        if let Some(program) = program {
            let ours = std::mem::replace(&mut command, std::process::Command::new(program));
            command.args(words).envs(ours.get_envs().filter_map(|(key, value)| Some((key, value?))));
        }
        let out = command.env_remove("CARGO_BUILD_BUILD_DIR").current_dir(game).output().unwrap();
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    let [one, two] = &games;
    // It ends without an answer, which is no matter here.
    says(&call(None, one, &["run"]), &["ended"]);
    fs::remove_dir_all(one).unwrap();
    call(None, two, &["run"]);
    // Both games have the same name, and each starts its own program, also when somebody types this.
    let said = call(Some(env!("CARGO")), two, &["run", "-v"]);
    says(&said, &["hello two", "Fresh agentengine-game"]);
    assert_eq!(fs::read_to_string(place.root.join("count")).unwrap(), "x");
}
