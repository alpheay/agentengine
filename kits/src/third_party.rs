//! `cargo run -p kits -- --third-party`: the part of `THIRD-PARTY.md` at the top that tells who made the files of others
//! in the pieces. It comes from the `[[from]]` of each `kit.toml`, and a test wants it to be up to date.
use crate::lay::KITS;
use crate::reader::kit::{self, From, Kit};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const FIRST: &str = "<!-- <kits> `cargo run -p kits -- --third-party` writes these lines. -->";
const LAST: &str = "<!-- </kits> -->";

pub fn file() -> PathBuf {
    Path::new(KITS).join("..").join("THIRD-PARTY.md")
}

pub fn write() -> ExitCode {
    let (kits, flaws) = kit::all(Path::new(KITS));
    let done = match flaws.first() {
        Some(flaw) => Err(flaw.to_string()),
        None => std::fs::read_to_string(file())
            .map_err(|e| e.to_string())
            .and_then(|old| with(&old, &kits))
            .and_then(|new| std::fs::write(file(), new).map_err(|e| e.to_string())),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(cause) => {
            eprintln!("error: THIRD-PARTY.md: {cause}");
            ExitCode::FAILURE
        }
    }
}

/// The whole file with the lines of these pieces in it.
pub fn with(old: &str, kits: &[Kit]) -> Result<String, String> {
    let (before, rest) = old.split_once(FIRST).ok_or_else(|| format!("the line `{FIRST}` is missing"))?;
    let (_, after) = rest.split_once(LAST).ok_or_else(|| format!("the line `{LAST}` is missing"))?;
    Ok(format!("{before}{FIRST}\n{}\n{LAST}{after}", lines(kits)))
}

/// Everybody by name, their works, and what each piece took from them.
fn lines(kits: &[Kit]) -> String {
    type Works<'a> = BTreeMap<(&'a str, &'a str), Vec<(&'a Kit, &'a From)>>;
    let mut all: BTreeMap<(String, &str), Works> = BTreeMap::new();
    for kit in kits {
        for from in &kit.from {
            let by = all.entry((from.author.to_lowercase(), from.author.as_str())).or_default();
            by.entry((from.title.as_str(), from.source.as_str())).or_default().push((kit, from));
        }
    }
    let mut text = String::new();
    for ((_, author), works) in all {
        let _ = write!(text, "\n**{author}**\n\n");
        for ((title, source), taken) in works {
            let mut read: Vec<String> =
                taken.iter().map(|(_, from)| format!("{}, read on {}", from.licence, from.date)).collect();
            read.sort();
            read.dedup();
            let _ = writeln!(text, "- [{title}]({source}), {}", read.join("; "));
            for (kit, from) in taken {
                let files: Vec<String> = from.files.iter().map(|file| format!("`{}`", short(file))).collect();
                let _ = writeln!(text, "  - {}: {}. Changed: {}", kit.name, files.join(", "), from.changed);
            }
        }
    }
    text
}

/// All of them lie in `assets`.
fn short(file: &str) -> &str {
    file.strip_prefix("assets/").unwrap_or(file)
}
