//! `cargo run -p kits -- --pictures [NAME ..]`: `picture.jpg` and `cost.toml` of each piece, made as somebody would who
//! looks at it with `agentengine`.
use crate::lay::{self, KITS};
use crate::reader::closest::closest;
use crate::reader::kit::{self, Cost, Kit};
use agentengine_game::reflect::Value;
use agentengine_game::reflect::serde_json;
use image::codecs::jpeg::JpegEncoder;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// A little below the limit of the tests, in bytes.
const MOST: usize = 145_000;
const SIZE: &str = "1280x720";

pub fn take(names: &[String]) -> ExitCode {
    match all(names) {
        Ok(()) => ExitCode::SUCCESS,
        Err(cause) => {
            eprintln!("error: {cause}");
            ExitCode::FAILURE
        }
    }
}

fn all(names: &[String]) -> Result<(), String> {
    let (kits, flaws) = kit::all(Path::new(KITS));
    if let Some(flaw) = flaws.first() {
        return Err(flaw.to_string());
    }
    for name in names {
        if !kits.iter().any(|kit| fits(kit, name)) {
            let known: Vec<&str> = kits.iter().map(|kit| kit.name.as_str()).collect();
            return Err(format!("there is no piece `{name}`\n  fix: {}", closest(name, &known)));
        }
    }
    let tool = tool()?;
    let mut bad = Vec::new();
    for kit in kits.iter().filter(|kit| names.is_empty() || names.iter().any(|name| fits(kit, name))) {
        match one(&tool, kit) {
            Ok(line) => println!("{}: {line}", kit.name),
            Err(cause) => bad.push(format!("{}: {cause}", kit.name)),
        }
    }
    if bad.is_empty() { Ok(()) } else { Err(bad.join("\n")) }
}

/// Its name, with or without the group, or the group.
fn fits(kit: &Kit, name: &str) -> bool {
    kit.name == name || kit.short() == name || kit.group() == name
}

/// The program of this checkout, and not one that is installed.
pub fn tool() -> Result<PathBuf, String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    command.args(["build", "--release", "-p", "agentengine-cli", "--message-format=json-render-diagnostics"]);
    let out = command.current_dir(KITS).stderr(std::process::Stdio::inherit()).output();
    let out = out.map_err(|e| format!("cargo does not start: {e}"))?;
    let messages = String::from_utf8_lossy(&out.stdout).into_owned();
    let messages = messages.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok());
    let mut programs = messages.filter_map(|message| message["executable"].as_str().map(PathBuf::from));
    programs.next().ok_or_else(|| "cargo cannot build `agentengine`".into())
}

fn one(tool: &Path, kit: &Kit) -> Result<String, String> {
    let folder = Path::new(KITS).join(".x").join("pictures");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let shot = folder.join(format!("{}.png", kit.name.replace('/', "-")));
    let mut command = Command::new(tool);
    command.arg("-C").arg(KITS).args(["--json", "--timeout", "600", "run", "--beside", "--keep", "2m"]);
    if let Some(scene) = &kit.picture.scene {
        command.env_remove("PIECE").args(["--scene", &lay::scene_name(&kit.name, scene)]);
    } else {
        command.env("PIECE", &kit.name);
    }
    let mut script = kit.picture.script.clone();
    let _ = write!(
        script,
        "\nshot {:?} --size {SIZE} --view {:?}\nstats 24 --size {SIZE}\nquit",
        shot.to_string_lossy(),
        kit.picture.view
    );
    let out = command.arg(script).output().map_err(|e| format!("{}: {e}", tool.display()))?;
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        // A script that failed leaves its game to whoever wants to look at it, and here nobody does.
        if let Some(pid) = said.lines().find_map(process) {
            let _ = Command::new(tool).arg("-C").arg(KITS).args(["quit", "--game", &pid.to_string()]).output();
        }
        return Err(format!("{said}{}", String::from_utf8_lossy(&out.stderr)).trim().to_owned());
    }
    let (bytes, quality) = jpeg(&shot)?;
    std::fs::write(kit.picture_file(), &bytes).map_err(|e| e.to_string())?;
    let mut line = format!("picture.jpg with {} KB at quality {quality}", bytes.len().div_ceil(1000));
    let stats =
        said.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()).find_map(|value| stats(&value));
    let stats = stats.ok_or("the game tells no times")?;
    let cost = cost(&stats, kit.cost.as_ref());
    let _ = write!(line, ", {}", cost.lines().filter(|line| !line.starts_with('#')).collect::<Vec<_>>().join(", "));
    std::fs::write(kit.folder.join("cost.toml"), cost).map_err(|e| e.to_string())?;
    Ok(line)
}

/// The game that this line tells of.
fn process(line: &str) -> Option<u64> {
    let value: Value = serde_json::from_str(line).ok()?;
    value["pid"].as_u64().filter(|_| value["tick"].is_u64())
}

/// The answer to `stats`, wherever it is in what the tool says.
fn stats(value: &Value) -> Option<Value> {
    if value["drawn"].is_object() && value["frame"].is_array() {
        return Some(value.clone());
    }
    match value {
        Value::Object(parts) => parts.values().find_map(stats),
        Value::Array(parts) => parts.iter().find_map(stats),
        _ => None,
    }
}

/// `old` is what was measured before.
fn cost(stats: &Value, old: Option<&Cost>) -> String {
    let mut text = String::from(
        "# Of the picture, by `cargo run -p kits -- --pictures`. `draw` is the shortest time that was measured for so many\n\
         # triangles and draw calls, because other programs only make it longer. Delete this file to begin again.\n",
    );
    for key in ["triangles", "draws"] {
        if let Some(count) = stats["drawn"][key].as_u64() {
            let _ = writeln!(text, "{key} = {count}");
        }
    }
    let passes = stats["frame"].as_array().into_iter().flatten();
    let whole = passes.filter(|pass| pass["pass"] == "whole").find_map(|pass| pass["median"].as_f64()).unwrap_or(0.);
    let same = |old: &&Cost| {
        let drawn = &stats["drawn"];
        (old.triangles, old.draws) == (drawn["triangles"].as_u64(), drawn["draws"].as_u64()) && drawn["card"] == old.on
    };
    // Milliseconds of the graphics card.
    let _ = writeln!(text, "draw = {:.2}", old.filter(same).map_or(whole, |old| old.draw.min(whole)));
    let _ = writeln!(text, "on = {}", stats["drawn"]["card"]);
    text
}

/// As good as the limit allows.
fn jpeg(file: &Path) -> Result<(Vec<u8>, u8), String> {
    let picture = image::open(file).map_err(|e| format!("{}: {e}", file.display()))?.to_rgb8();
    for quality in (40..=90).rev().step_by(4) {
        let mut bytes = Vec::new();
        picture.write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, quality)).map_err(|e| e.to_string())?;
        if bytes.len() <= MOST {
            return Ok((bytes, quality));
        }
    }
    Err("the picture has too many details for 150 KB".into())
}
