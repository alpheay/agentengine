//! A folder for players: the program without anything for agents, and all files of the game in one pack. On a Mac it is an
//! application, on Windows a program with an icon and without a console.
use crate::base::Base;
use crate::game::{Game, Settings};
use crate::host::Host;
use crate::picture::{Pixels, Shot};
use crate::session::Session;
use agentengine_assets::{Root, cook, write_pack};
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Value, serde_json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

mod icon;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod mac;
mod notices;

/// What a game is called and looks like outside of itself.
struct Plan {
    title: String,
    /// Tells the system which program this is, for example for its permissions. It never changes.
    id: String,
    version: String,
    icon: Pixels,
}

impl Plan {
    fn of<G: Game>(folder: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(folder.join("Cargo.toml"))?;
        let cargo: toml::Table = text.parse().unwrap_or_default();
        let package = cargo.get("package");
        let find = |path: &[&str]| {
            path.iter()
                .try_fold(package?, |table, name| table.get(name))
                .and_then(|text| Some(text.as_str()?.to_owned()))
        };
        // A package can take its version from its workspace, and only cargo knows that. It has started this program.
        let here = std::env::var_os("CARGO_MANIFEST_DIR").is_some_and(|own| Path::new(&own) == folder);
        let version = std::env::var("CARGO_PKG_VERSION").ok().filter(|_| here).or_else(|| find(&["version"]));
        let title = Settings::of::<G>().title;
        // Letters, digits, dots and lines are all that such a name may have.
        let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
        Ok(Self {
            title: if title.trim().is_empty() { G::NAME.to_owned() } else { title },
            id: find(&["metadata", "bundle", "identifier"])
                .unwrap_or_else(|| format!("local.{}", G::NAME.chars().map(plain).collect::<String>())),
            version: version.unwrap_or_else(|| "1.0.0".into()),
            icon: icon::of(folder, G::NAME)?,
        })
    }
}

const FEATURES: &str = "write into Cargo.toml, under [features], `packaged = [\"agentengine-game/packaged\"]`, and let \
                        only a feature of `default` bring `agentengine-game/remote`";

/// How the program for players is built.
const PACKAGED: [&str; 3] = ["--no-default-features", "--features", "packaged"];

fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

/// Build into the folder `out`. Returns what is there now, as a line of text.
pub fn export<G: Game>(folder: &Path, out: &Path) -> Result<String> {
    if !folder.join("Cargo.toml").is_file() {
        return Err(Fault::new(format!("{} has no Cargo.toml", folder.display()))
            .fix("start this in the folder of the game: `cargo run -- --export dist`"));
    }
    // Mistakes in the files first: the build takes long.
    let base = Base::open::<G>(folder)?;
    let plan = Plan::of::<G>(folder)?;
    std::fs::create_dir_all(out)?;
    #[cfg(target_os = "macos")]
    let bundle = mac::Bundle::new(out, &plan.title)?;
    #[cfg(target_os = "macos")]
    let files = bundle.files();
    #[cfg(not(target_os = "macos"))]
    let files = out.to_owned();

    let pack = pack(folder, &files)?;
    let undrawn = light::<G>(folder, crate::probes::scenes(&base));
    let bakes = probes(folder, &files)?;
    beside(folder, &files, "input.toml")?;
    let credits = beside(folder, &files, CREDITS)?;
    let program = build(folder, &plan)?;
    let (notices, packages) = notices::of(folder, &PACKAGED)?;
    std::fs::write(files.join("NOTICES.txt"), notices)?;
    let size = |file: &Path| std::fs::metadata(file).map_or(0., |data| data.len() as f64 / 1e6);
    #[cfg(target_os = "macos")]
    let place = {
        bundle.finish(&plan, &program)?;
        bundle.folder.clone()
    };
    #[cfg(not(target_os = "macos"))]
    let place = {
        let place = out.join(program.file_name().unwrap_or_default());
        fresh(&program, &place)?;
        place
    };
    let mut line = format!("{}: the program has {:.1} MB", place.display(), size(&program));
    if let Some(pack) = pack {
        line += &format!(", its files {:.1} MB", size(&pack));
    }
    if !bakes.is_empty() {
        line += &format!(", and the light of its probes in {} files", bakes.len());
    }
    line += &format!(". NOTICES.txt names the {packages} packages of others in it, and what is built into the engine");
    if credits {
        line += &format!("; {CREDITS} names who made its files");
    }
    for (scene, boxes, fault) in undrawn {
        let got = if crate::probes::has_light(&boxes, &bakes) {
            "get the light that its probes had in its last picture"
        } else {
            "wait for the light of its probes at each start"
        };
        line += &format!(".\nPlayers {got}, as the scene `{scene}` cannot be drawn: {fault}");
    }
    Ok(line)
}

/// Who made the files of the game. `agentengine add` writes it, and people can.
const CREDITS: &str = "CREDITS.md";

/// Copy a file that players get as it is, if the game has it.
fn beside(folder: &Path, files: &Path, name: &str) -> Result<bool> {
    let (own, copy) = (folder.join(name), files.join(name));
    if own.is_file() {
        std::fs::copy(&own, &copy)?;
        return Ok(true);
    }
    // One of an earlier export would still be there.
    let _ = std::fs::remove_file(&copy);
    Ok(false)
}

/// Copy a program to a new file. A Mac remembers the signature of an old one and ends what does not fit to it.
fn fresh(from: &Path, to: &Path) -> Result<()> {
    let named = |e: std::io::Error| Fault::from(e).at(to.display().to_string(), 0).fix("end the game that runs there");
    if to.exists() {
        std::fs::remove_file(to).map_err(named)?;
    }
    std::fs::copy(from, to).map_err(named)?;
    Ok(())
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

/// Draw these scenes as they begin, so that the light of their probes is in files. With a change in the code the walls can be
/// others than when somebody last took a picture. Gives those that cannot be drawn.
pub fn light<G: Game>(folder: &Path, scenes: Vec<(String, String)>) -> Vec<(String, String, Fault)> {
    let mut host: Option<Host<G>> = None;
    let mut draw = |scene: &str| {
        let host = match &mut host {
            Some(host) => {
                host.session.restart(Some(scene))?;
                host
            }
            None => host.insert(Host::new(Session::new(1, Some(scene), folder.to_owned())?)),
        };
        // What the code puts there can come with the first step.
        for _ in 0..2 {
            host.take(&Shot::new([64, 36]))?;
            host.step();
        }
        Ok(())
    };
    scenes.into_iter().filter_map(|(scene, boxes)| draw(&scene).err().map(|fault| (scene, boxes, fault))).collect()
}

/// The light that is worked out already, so that no player waits for it.
fn probes(folder: &Path, out: &Path) -> Result<Vec<PathBuf>> {
    let to = out.join(crate::probes::FOLDER);
    // Those of an earlier export.
    let _ = std::fs::remove_dir_all(&to);
    let all = crate::probes::current(folder);
    if !all.is_empty() {
        std::fs::create_dir_all(&to)?;
    }
    for file in &all {
        std::fs::copy(file, to.join(file.file_name().unwrap_or_default()))?;
    }
    Ok(all)
}

fn build(folder: &Path, plan: &Plan) -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let mut command = cargo();
    let linked = link(folder, plan)?;
    if linked.is_empty() {
        command.args(["build", "--release"]).args(PACKAGED);
    } else {
        command.args(["rustc", "--release"]).args(PACKAGED).arg("--bin").arg(exe.file_stem().unwrap_or_default());
    }
    command.arg("--message-format=json-render-diagnostics").current_dir(folder);
    if cfg!(all(windows, target_env = "msvc")) {
        // Else it needs the runtime of Visual C++, which many computers of players do not have.
        const WHOLE: &str = "target.'cfg(target_env = \"msvc\")'.rustflags=['-Ctarget-feature=+crt-static']";
        command.args(["--config", WHOLE]);
    }
    if !linked.is_empty() {
        command.arg("--").args(linked.iter().flat_map(|argument| ["-C".into(), format!("link-arg={argument}")]));
    }
    let done = command
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| Fault::new(format!("cargo does not start: {e}")).fix("install Rust, see https://rustup.rs"))?;
    if !done.status.success() {
        return Err(Fault::new("cargo cannot build the program for players, see above")
            .fix(format!("if it does not know the feature: {FEATURES}")));
    }
    let programs = programs(&String::from_utf8_lossy(&done.stdout));
    let alike = programs.iter().find(|program| program.file_name() == exe.file_name());
    alike.or(programs.first()).cloned().ok_or_else(|| {
        Fault::new("this package has no program").fix("start this in the folder of a game, with a `src/main.rs`")
    })
}

/// What the linker has to know. On Windows the icon is a part of the program, and it says itself that it needs no console.
fn link(folder: &Path, plan: &Plan) -> Result<Vec<String>> {
    if !cfg!(all(windows, target_env = "msvc")) {
        // Other linkers for Windows take an icon only from the tool `windres`, which may not be there.
        return Ok(if cfg!(windows) { vec!["-mwindows".into()] } else { Vec::new() });
    }
    let file = folder.join(".x/icon.res");
    std::fs::create_dir_all(folder.join(".x"))?;
    std::fs::write(&file, icon::res(&plan.icon)?)?;
    Ok(vec![file.display().to_string(), "/SUBSYSTEM:WINDOWS".into(), "/ENTRY:mainCRTStartup".into()])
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
    std::fs::write(root.join("assets/look.cube"), format!("LUT_3D_SIZE 2\n{}", "1 0.5 0\n".repeat(8))).unwrap();
    let file = pack(root, &out).unwrap().unwrap();
    let packed = agentengine_assets::Assets::open(file).unwrap();
    assert_eq!(packed.list(agentengine_assets::Kind::Text, ""), ["scenes/main.toml"]);
    let (_, side) = crate::textures::lut("look.cube", &packed.get("look.cube").unwrap()).unwrap();
    assert_eq!(side, 2.);
    std::fs::write(root.join("assets/broken.png"), "no picture").unwrap();
    assert!(pack(root, &out).unwrap_err().file.contains("broken.png"));

    let bakes = crate::probes::below(root);
    std::fs::create_dir_all(&bakes).unwrap();
    std::fs::write(bakes.join("cellar-1.bake"), "light").unwrap();
    assert!(probes(root, &out).unwrap().len() == 1 && out.join("probes/cellar-1.bake").is_file());
    std::fs::remove_dir_all(bakes).unwrap();
    assert!(probes(root, &out).unwrap().is_empty() && !out.join("probes").exists());

    std::fs::write(root.join(CREDITS), "thanks").unwrap();
    assert!(beside(root, &out, CREDITS).unwrap() && out.join(CREDITS).is_file());
    std::fs::remove_file(root.join(CREDITS)).unwrap();
    assert!(!beside(root, &out, CREDITS).unwrap() && !out.join(CREDITS).exists());

    let messages = "{\"executable\":null}\n{\"executable\":\"/a/hop\"}\nnoise";
    assert_eq!(programs(messages), [PathBuf::from("/a/hop")]);
}
