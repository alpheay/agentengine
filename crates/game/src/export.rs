//! A folder for players: the program without anything for agents, and all files of the game in one pack.
use crate::base::Base;
use crate::game::Game;
use agentengine_assets::{Root, cook, write_pack};
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Value, serde_json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const FEATURES: &str = "write into Cargo.toml, under [features], `packaged = [\"agentengine-game/packaged\"]`, and let \
                        only a feature of `default` bring `agentengine-game/remote`";

/// Build into the folder `out`. Returns what is there now, as a line of text.
pub fn export<G: Game>(folder: &Path, out: &Path) -> Result<String> {
    if !folder.join("Cargo.toml").is_file() {
        return Err(Fault::new(format!("{} has no Cargo.toml", folder.display()))
            .fix("start this in the folder of the game: `cargo run -- --export dist`"));
    }
    // Mistakes in the files first: the build takes long.
    Base::open::<G>(folder)?;
    std::fs::create_dir_all(out)?;
    let pack = pack(folder, out)?;
    let program = build(folder)?;
    let name = program.file_name().unwrap_or_default();
    std::fs::copy(&program, out.join(name))
        .map_err(|e| Fault::from(e).at(out.join(name).display().to_string(), 0).fix("end the game that runs there"))?;
    let keys = folder.join("input.toml");
    if keys.is_file() {
        std::fs::copy(&keys, out.join("input.toml"))?;
    }
    let size = |file: &Path| std::fs::metadata(file).map_or(0., |data| data.len() as f64 / 1e6);
    let mut line = format!("{}: {} ({:.1} MB)", out.display(), name.to_string_lossy(), size(&out.join(name)));
    if let Some(pack) = pack {
        line += &format!(" and assets.pack ({:.1} MB)", size(&pack));
    }
    Ok(line)
}

/// Everything below `assets`, as the program for players reads it.
fn pack(folder: &Path, out: &Path) -> Result<Option<PathBuf>> {
    let assets = folder.join("assets");
    let file = out.join("assets.pack");
    if !assets.is_dir() {
        // One of an earlier export would still be read.
        let _ = std::fs::remove_file(&file);
        return Ok(None);
    }
    let cooked = folder.join(".x/assets");
    std::fs::create_dir_all(&cooked)?;
    let report = cook(&[Root::new("", assets)], &cooked)?;
    if let Some(fault) = report.faults.into_iter().next() {
        return Err(fault);
    }
    write_pack(&cooked, &file)?;
    Ok(Some(file))
}

fn build(folder: &Path) -> Result<PathBuf> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    command.args(["build", "--release", "--no-default-features", "--features", "packaged"]);
    command.arg("--message-format=json-render-diagnostics").current_dir(folder);
    let done = command
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| Fault::new(format!("cargo does not start: {e}")).fix("install Rust, see https://rustup.rs"))?;
    if !done.status.success() {
        return Err(Fault::new("cargo cannot build the program for players, see above")
            .fix(format!("if it does not know the feature: {FEATURES}")));
    }
    let own = std::env::current_exe().ok().and_then(|exe| exe.file_name().map(ToOwned::to_owned));
    let programs = programs(&String::from_utf8_lossy(&done.stdout));
    let alike = programs.iter().find(|program| program.file_name() == own.as_deref());
    alike.or(programs.first()).cloned().ok_or_else(|| {
        Fault::new("this package has no program").fix("start this in the folder of a game, with a `src/main.rs`")
    })
}

/// What cargo says it has built.
fn programs(messages: &str) -> Vec<PathBuf> {
    let all = messages.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok());
    all.filter_map(|message| message["executable"].as_str().map(PathBuf::from)).collect()
}

#[test]
fn a_pack_has_the_files_and_a_mistake_ends_it() {
    let folder = tempfile::tempdir().unwrap();
    let (root, out) = (folder.path(), folder.path().join("dist"));
    std::fs::create_dir_all(root.join("assets/scenes")).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(root.join("assets/scenes/main.toml"), "[entities.a]\n").unwrap();
    let file = pack(root, &out).unwrap().unwrap();
    let packed = agentengine_assets::Assets::open(file).unwrap();
    assert_eq!(packed.list(agentengine_assets::Kind::Text, ""), ["scenes/main.toml"]);
    std::fs::write(root.join("assets/broken.png"), "no picture").unwrap();
    assert!(pack(root, &out).unwrap_err().file.contains("broken.png"));

    let messages = "{\"executable\":null}\n{\"executable\":\"/a/hop\"}\nnoise";
    assert_eq!(programs(messages), [PathBuf::from("/a/hop")]);
}
