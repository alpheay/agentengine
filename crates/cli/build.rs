//! Compiles every file of `templates/` into the program, so that adding one to a template is all there is to do.
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let templates = here.join("templates");
    println!("cargo::rerun-if-changed={}", templates.display());
    let mut files = Vec::new();
    collect(&templates, &mut files);
    files.sort();
    let mut code =
        String::from("/// The path in `templates/` and the content.\npub const FILES: &[(&str, &[u8])] = &[\n");
    for file in &files {
        let name = file.strip_prefix(&templates).unwrap().to_string_lossy().replace('\\', "/");
        writeln!(code, "    ({name:?}, include_bytes!({:?})),", file.to_string_lossy()).unwrap();
    }
    code.push_str("];\n");
    std::fs::write(PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("templates.rs"), code).unwrap();

    // A new game gets the version of Rust and the commit that this program was built with.
    let toolchain = here.join("../../rust-toolchain.toml");
    println!("cargo::rerun-if-changed={}", toolchain.display());
    let text = std::fs::read_to_string(toolchain).unwrap_or_default();
    let channel = text.lines().find_map(|line| line.strip_prefix("channel = ")).unwrap_or("\"stable\"");
    println!("cargo::rustc-env=AGENTENGINE_RUST={}", channel.trim_matches('"'));
    // Cargo has a setting for each target with a program that starts its tests, see `src/turn.rs`.
    println!("cargo::rustc-env=AGENTENGINE_TARGET={}", std::env::var("TARGET").unwrap());
    let git = |args: &[&str]| {
        let out = Command::new("git").args(args).current_dir(&here).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    println!("cargo::rustc-env=AGENTENGINE_COMMIT={}", git(&["rev-parse", "HEAD"]).unwrap_or_default());
    // Moves with every commit.
    if let Some(log) = git(&["rev-parse", "--git-path", "logs/HEAD"]) {
        println!("cargo::rerun-if-changed={}", here.join(log).display());
    }
}

fn collect(folder: &Path, files: &mut Vec<PathBuf>) {
    for item in std::fs::read_dir(folder).unwrap().flatten() {
        let path = item.path();
        if path.is_dir() {
            collect(&path, files);
        } else if item.file_name() != ".DS_Store" {
            files.push(path);
        }
    }
}
