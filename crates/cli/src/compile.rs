//! Calls cargo, and makes its errors short enough to read.
use crate::ahead;
use crate::args::Args;
use crate::calls;
use crate::first::Progress;
use crate::games::prune_older;
use crate::kept::{self, Kept};
use crate::out::Context;
use crate::problem::{Kind, Problem, Result};
use crate::turn;
use serde_json::Value;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// So many errors are shown with all that helps. The others are often consequences.
const ERRORS: usize = 8;
/// So many more get one line each.
const SHORT: usize = 40;

/// The program of a game, ready to start.
#[derive(Debug)]
pub struct Built {
    pub exe: PathBuf,
    /// The folder of its `Cargo.toml`.
    pub root: PathBuf,
    pub name: String,
    pub warnings: usize,
}

/// What cargo has written.
pub struct Output {
    pub success: bool,
    pub messages: Vec<Value>,
    /// Lines that are no messages, as from a test.
    pub text: String,
    pub errors: String,
}

/// Take the options that say what to build out of the others.
pub fn target(args: &mut Args) -> Result<Vec<String>> {
    let mut words = Vec::new();
    for (option, given) in [
        ("--package", args.text("--package")?.or(args.text("-p")?)),
        ("--bin", args.text("--bin")?),
        ("--example", args.text("--example")?),
        ("--features", args.text("--features")?),
        ("--profile", args.text("--profile")?),
    ] {
        words.extend(given.into_iter().flat_map(|value| [option.to_owned(), value]));
    }
    for flag in ["--release", "--no-default-features", "--all-features"] {
        if args.flag(flag) {
            words.push(flag.into());
        }
    }
    Ok(words)
}

/// Build the one program that these options name.
pub fn build(context: &Context, target: &[String]) -> Result<Built> {
    let args: Vec<&str> = ["build"].into_iter().chain(target.iter().map(String::as_str)).collect();
    let output = cargo(context, &args)?;
    let found = diagnostics(&output.messages);
    if !output.success {
        return Err(failed(&output, &found));
    }
    if let Some(kept) = Kept::here() {
        kept.keep(&context.folder, &args, &output.messages);
    }
    let programs: Vec<Built> = output.messages.iter().filter_map(program).collect();
    let names: Vec<String> = programs.iter().map(|program| program.name.clone()).collect();
    let warnings = found.iter().filter(|d| !d.is_error).count();
    match (programs.len(), programs.into_iter().next()) {
        (1, Some(program)) => Ok(Built { warnings, ..program }),
        (0, _) => Err(Problem::usage("there is no program to start here")
            .fix("go to the folder of a game, or name it with `-p PACKAGE`")),
        _ => {
            let cause = format!("there are {} programs here: {}", names.len(), names.join(", "));
            Err(Problem::usage(cause).fix(format!("name one, such as `--bin {}`", names[0])))
        }
    }
}

fn program(message: &Value) -> Option<Built> {
    let kinds = message["target"]["kind"].as_array()?;
    let starts = kinds.iter().any(|kind| kind == "bin" || kind == "example");
    let exe = message["executable"].as_str().filter(|_| starts)?;
    let root = Path::new(message["manifest_path"].as_str()?).parent()?;
    let name = message["target"]["name"].as_str()?.to_owned();
    Some(Built { exe: exe.into(), root: root.to_owned(), name, warnings: 0 })
}

/// The problem of a build that did not work.
pub fn failed(output: &Output, found: &[Diagnostic]) -> Problem {
    let errors: Vec<&Diagnostic> = found.iter().filter(|d| d.is_error).collect();
    if errors.is_empty() {
        // Such as a mistake in Cargo.toml or a crate that is not there.
        let from = output.errors.find("error").unwrap_or(0);
        let lines: Vec<&str> = output.errors[from..].lines().filter(|line| !line.trim().is_empty()).take(24).collect();
        let problem = Problem::new(Kind::Build, lines.join("\n").trim_start_matches("error: ").to_owned());
        return if output.errors.contains("could not find `Cargo.toml`") {
            problem.fix("go to the folder of a game, name it with `-C FOLDER`, or make one with `agentengine new NAME`")
        } else {
            problem
        };
    }
    Problem::new(Kind::Build, format!("{} in the build\n{}", many(errors.len(), "error"), listed(&errors)))
}

/// The first ones with all that helps, and the others in short, so that all of one kind are repaired at once.
fn listed(errors: &[&Diagnostic]) -> String {
    let (whole, short) = errors.split_at(errors.len().min(ERRORS));
    let mut lines: Vec<String> = whole.iter().map(|error| error.text.clone()).collect();
    lines.extend(short.iter().take(SHORT).map(|error| error.text.lines().next().unwrap_or_default().to_owned()));
    if short.len() > SHORT {
        lines.push(format!("... {} more", many(short.len() - SHORT, "error")));
    }
    lines.join("\n")
}

pub fn many(count: usize, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

/// `cargo`, also when the shell does not know it.
pub fn program_of(name: &str) -> PathBuf {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| Some(std::env::home_dir()?.join(".cargo")));
    let places = std::env::split_paths(&paths).chain(home.map(|home| home.join("bin")));
    places.map(|folder| folder.join(&file)).find(|path| path.is_file()).unwrap_or_else(|| name.into())
}

/// Run cargo until it is done or the time is over. In that case it goes on alone, and the next call
/// finds what it has built by then.
pub fn cargo(context: &Context, args: &[&str]) -> Result<Output> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    // Not `cargo`: the first versions of this program delete such files while others still need them.
    const SAID: &str = "cargo-said";
    let folder = std::env::temp_dir().join("agentengine");
    fs::create_dir_all(&folder).map_err(|e| Problem::file(&folder, &e))?;
    // Every agent on this computer builds through this folder, and a build can wait long for another one.
    prune_older(&folder, SAID, Duration::from_hours(24));
    if let Some(kept) = Kept::here() {
        kept.plant(&context.folder, args);
    }
    let first = kept::is_first(&context.folder, args);
    // `metadata` waits for no build.
    if args.first().is_some_and(|what| *what != "metadata") {
        ahead::end(&context.folder);
    }
    let base = format!("{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let files = ["out", "err"].map(|end| folder.join(format!("{base}-{end}.{SAID}")));
    let open = |path: &PathBuf| File::create(path).map_err(|e| Problem::file(path, &e));
    let mut command = Command::new(program_of("cargo"));
    let at = args.iter().position(|arg| *arg == "--").unwrap_or(args.len());
    // `metadata` says all that it has to say in JSON anyway.
    let form = args.first().filter(|what| **what != "metadata").map(|_| "--message-format=json");
    command.args(&args[..at]).args(form).args(&args[at..]);
    command.current_dir(&context.folder).stdin(Stdio::null()).stdout(open(&files[0])?).stderr(open(&files[1])?);
    // The numbers of the progress bar tell how far a long build is.
    let settings = [("COLOR", "never"), ("PROGRESS_WHEN", "always"), ("PROGRESS_WIDTH", "100")];
    command.envs(settings.map(|(key, value)| (format!("CARGO_TERM_{key}"), value)));
    if std::env::var_os("RUST_TEST_THREADS").is_none() {
        command.env("RUST_TEST_THREADS", "8");
    }
    // All who build on this computer share its processors. It is no work to ask for the names of the crates.
    let turn = form.and_then(|_| {
        turn::take(format!("cargo {}", args.join(" ")).trim_end_matches(" --"), agentengine_turns::Kind::Short)
    });
    if let Some(turn) = &turn {
        turn::equip(turn, &mut command);
    }
    let mut child = command.spawn().map_err(|e| {
        Problem::new(Kind::Build, format!("cargo does not start: {e}")).fix("install Rust from https://rustup.rs")
    })?;
    let read =
        |path: &PathBuf| fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
    let mut pause = Duration::from_millis(2);
    let (began, mut from) = (Instant::now(), None);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| Problem::new(Kind::Build, format!("cargo: {e}")))? {
            break status;
        }
        if let Err(problem) = context.go_on() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(problem);
        }
        if context.left().is_zero() {
            // Somebody has to take its end while this process lives, as in `mcp`.
            std::thread::spawn(move || (child.wait(), turn));
            let how =
                progress(&read(&files[1])).map_or_else(String::new, |(done, all)| format!(" ({done} of {all} crates)"));
            return Err(Problem::new(
                Kind::Late,
                format!("the time is over, and cargo still builds{how}. It goes on in the background"),
            )
            .fix("call the same again: it waits for the rest. `--timeout 600` waits longer"));
        }
        calls::tell_build(|| {
            let said = read(&files[1]);
            // Those that were there are done at once.
            let crates = progress(&said).map(|(done, all)| [done, *from.get_or_insert(done), all]);
            Progress { text: how_far(&said), first, crates, seconds: began.elapsed().as_secs_f64() }
        });
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(25));
    };
    drop(turn);
    // Without them a good build would look like one without a program.
    if let Some(gone) = files.iter().find(|file| !file.exists()) {
        return Err(Problem::new(Kind::Build, format!("somebody has deleted {}, what cargo said", gone.display()))
            .fix("call the same again"));
    }
    let (out, errors) = (read(&files[0]), read(&files[1]));
    files.iter().for_each(|file| drop(fs::remove_file(file)));
    let (mut messages, mut text) = (Vec::new(), String::new());
    for line in out.lines() {
        match line.starts_with("{\"reason\":").then(|| serde_json::from_str(line)) {
            Some(Ok(message)) => messages.push(message),
            _ => {
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    // What the progress bar has overwritten.
    let errors = errors.lines().map(|line| line.rsplit('\r').find(|part| !part.trim().is_empty()).unwrap_or(""));
    let errors = errors.filter(|line| !line.contains("Building [")).collect::<Vec<_>>().join("\n");
    Ok(Output { success: status.success(), messages, text, errors })
}

/// What cargo does, in words.
fn how_far(errors: &str) -> String {
    match progress(errors) {
        _ if errors.contains("Finished `") => "it is built, and its tests run".into(),
        Some((done, all)) => format!("{done} of {all} crates are built"),
        None if errors.contains("Blocking waiting for file lock") => {
            "it waits for another cargo that builds in this folder".into()
        }
        None => "the build begins".into(),
    }
}

/// The last `12/85` of the progress bar.
fn progress(errors: &str) -> Option<(u32, u32)> {
    let end = &errors[errors.rfind("Building [")?..];
    let numbers = end.split("] ").nth(1)?.split([':', ' ', '\r', '\n']).next()?;
    let (done, all) = numbers.split_once('/')?;
    Some((done.parse().ok()?, all.parse().ok()?))
}

/// An error or a warning of the compiler in a few lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub is_error: bool,
    pub text: String,
}

pub fn diagnostics(messages: &[Value]) -> Vec<Diagnostic> {
    let mut found: Vec<Diagnostic> = Vec::new();
    for message in messages.iter().filter(|message| message["reason"] == "compiler-message") {
        if let Some(diagnostic) = diagnostic(&message["message"]) {
            // A file can belong to a library and to its tests.
            if !found.contains(&diagnostic) {
                found.push(diagnostic);
            }
        }
    }
    found
}

fn diagnostic(message: &Value) -> Option<Diagnostic> {
    let level = message["level"].as_str()?;
    let cause = message["message"].as_str()?;
    let is_error = level.starts_with("error");
    // Such as `aborting due to 2 previous errors` and `3 warnings emitted`.
    let sum =
        cause.starts_with("aborting due to") || cause.ends_with("emitted") || cause.starts_with("Some errors have");
    if sum || !(is_error || level == "warning") {
        return None;
    }
    let spans: Vec<&Value> = message["spans"].as_array()?.iter().map(outermost).collect();
    let own = spans.iter().find(|span| span["is_primary"] == true);
    let code = message["code"]["code"].as_str().map_or_else(String::new, |code| format!("[{code}]"));
    let label = own.and_then(|span| span["label"].as_str()).filter(|label| !label.is_empty());
    let label = label.map_or_else(String::new, |label| format!(": {}", clip(label)));
    let place = own.map_or_else(String::new, |span| format!(" {}", at(span)));
    let mut text = format!("{}{code}{place}: {}{label}", if is_error { "error" } else { "warning" }, clip(cause));
    if let Some(line) = own.and_then(|span| span["text"][0]["text"].as_str()) {
        text += &format!("\n  | {}", clip(line.trim()));
    }
    for span in spans.iter().filter(|span| span["is_primary"] != true) {
        if let Some(label) = span["label"].as_str() {
            text += &format!("\n  {}: {}", at(span), clip(label));
        }
    }
    let mut notes = 0;
    for child in message["children"].as_array().into_iter().flatten() {
        let (level, cause) =
            (child["level"].as_str().unwrap_or_default(), child["message"].as_str().unwrap_or_default());
        let known = cause.contains("on by default")
            || cause.starts_with("for more information")
            || cause.contains("visit https://");
        if known || cause.is_empty() || !(level == "help" || level == "note") {
            continue;
        }
        notes += usize::from(level == "note");
        if level == "note" && notes > 2 {
            continue;
        }
        // The end of a long note, as from the linker, tells more than its start.
        let cause = if spans.is_empty() && level == "note" { last(cause) } else { clip(cause) };
        text += &format!("\n  {level}: {cause}{}", replacements(child));
    }
    Some(Diagnostic { is_error, text })
}

/// The place in the code of the game, for an error inside of a macro.
fn outermost(mut span: &Value) -> &Value {
    while let Some(outer) = span["expansion"].get("span") {
        let file = span["file_name"].as_str().unwrap_or_default();
        if !(Path::new(file).is_absolute() || file.starts_with('<')) {
            break;
        }
        span = outer;
    }
    span
}

fn at(span: &Value) -> String {
    format!("{}:{}:{}", span["file_name"].as_str().unwrap_or_default(), span["line_start"], span["column_start"])
}

/// What to write where, as the compiler suggests.
fn replacements(child: &Value) -> String {
    let mut all = Vec::new();
    for span in child["spans"].as_array().into_iter().flatten() {
        let Some(new) = span["suggested_replacement"].as_str() else { continue };
        let (start, end) = (span["column_start"].as_u64().unwrap_or(1), span["column_end"].as_u64().unwrap_or(1));
        let one_line = span["line_start"] == span["line_end"];
        let place = format!("{}:{start}", span["line_start"]);
        let letters = span["text"][0]["text"].as_str().unwrap_or_default().chars();
        let old: String =
            letters.skip(start.saturating_sub(1) as usize).take(end.saturating_sub(start) as usize).collect();
        let new = clip(new.trim_end_matches('\n'));
        all.push(match (one_line, old.is_empty(), new.is_empty()) {
            (true, true, _) => format!("insert `{new}` at {place}"),
            (true, false, true) => format!("remove `{old}` at {place}"),
            (true, false, false) => format!("`{old}` -> `{new}` at {place}"),
            (false, ..) => format!("`{new}` from {place} on"),
        });
    }
    if all.is_empty() { String::new() } else { format!(": {}", all[..all.len().min(4)].join(", ")) }
}

fn clip(text: &str) -> String {
    let text = text.split('\n').map(str::trim).collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(240) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text,
    }
}

fn last(text: &str) -> String {
    let lines: Vec<String> = text.lines().filter(|line| !line.trim().is_empty()).map(clip).collect();
    lines[lines.len().saturating_sub(4)..].join("\n    ")
}

/// How long something took, for people.
pub fn took(since: Instant) -> String {
    format!("{:.1} s", since.elapsed().as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Many agents build at once on one computer, and all of them write into one folder.
    #[test]
    fn the_output_of_a_running_build_stays() {
        let folder = tempfile::tempdir().unwrap();
        let day = Duration::from_secs(24 * 3600);
        for i in 0..100 {
            let file = File::create(folder.path().join(format!("{i}-out.cargo"))).unwrap();
            if i < 10 {
                file.set_modified(std::time::SystemTime::now() - 2 * day).unwrap();
            }
        }
        prune_older(folder.path(), "cargo", day);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 90);
    }

    #[test]
    fn an_error_keeps_what_helps() {
        let span = |line: u32, column: u32, end: u32, primary: bool, label: &str| {
            json!({"file_name": "src/main.rs", "line_start": line, "line_end": line, "column_start": column, "column_end": end,
                "is_primary": primary, "label": label, "text": [{"text": "    let x: i32 = \"a\";"}], "expansion": null})
        };
        let mut fix = span(3, 18, 21, true, "");
        fix["suggested_replacement"] = "1".into();
        let message = json!({"reason": "compiler-message", "message": {
            "level": "error", "message": "mismatched types", "code": {"code": "E0308"},
            "spans": [span(3, 18, 21, true, "expected `i32`, found `&str`"), span(3, 12, 15, false, "expected due to this")],
            "children": [{"level": "help", "message": "write a number", "spans": [fix]},
                {"level": "note", "message": "`#[warn(x)]` on by default", "spans": []}],
        }});
        let sum = json!({"reason": "compiler-message", "message": {"level": "error", "message": "aborting due to 1 previous error", "spans": [], "children": []}});
        let found = diagnostics(&[message.clone(), message, sum]);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].text,
            "error[E0308] src/main.rs:3:18: mismatched types: expected `i32`, found `&str`
  | let x: i32 = \"a\";
  src/main.rs:3:12: expected due to this
  help: write a number: `\"a\"` -> `1` at 3:18"
        );
    }

    #[test]
    fn a_build_tells_how_far_it_is() {
        let bar = "   Compiling a\n    Building [==>    ] 12/85: a, b\r    Building [===>   ] 45/210: b\r";
        assert_eq!(how_far(bar), "45 of 210 crates are built");
        assert_eq!(how_far("Blocking waiting for file lock on build directory\n").matches("another cargo").count(), 1);
        assert!(how_far(&format!("{bar}\n    Finished `test` profile in 3 s\n")).contains("tests run"));
    }

    #[test]
    fn many_errors_are_listed_in_short() {
        let found: Vec<Diagnostic> =
            (0..60).map(|i| Diagnostic { is_error: true, text: format!("error {i}\n  | here") }).collect();
        let text = listed(&found.iter().collect::<Vec<_>>());
        assert_eq!(text.matches("| here").count(), ERRORS);
        assert!(text.contains("\nerror 8\nerror 9\n") && text.ends_with("\nerror 47\n... 12 errors more"), "{text}");
    }

    #[test]
    fn an_error_in_a_macro_is_told_where_the_game_calls_it() {
        let inner = json!({"file_name": "/lib/macros.rs", "expansion": {"span": {"file_name": "src/a.rs", "line_start": 7, "column_start": 1, "expansion": null}}});
        assert_eq!(at(outermost(&inner)), "src/a.rs:7:1");
    }

    #[test]
    fn progress_of_a_build() {
        let bar = "   Compiling a v1\n    Building [==>   ] 3/85: a, b\r    Building [===>   ] 12/85: a\r";
        assert_eq!(progress(bar), Some((12, 85)));
        assert_eq!(progress("error: no"), None);
    }
}
