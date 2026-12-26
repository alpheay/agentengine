//! `test`: the tests of cargo, and the scripts and recordings in `tests/`.
use crate::calls;
use crate::compile::{self, Built, many, took};
use crate::launch::{self, Start};
use crate::out::{Context, LONG};
use crate::play;
use crate::problem::{Kind, Problem, Result};
use crate::step::{self, Step};
use crate::turn;
use crate::words::{self, Word};
use serde_json::{Value, json};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How a script or a recording went.
struct Case {
    name: String,
    failure: Option<String>,
    /// How the game stands at the end of a recording, if it says so.
    end: Option<String>,
}

pub fn run(context: &mut Context, start: &Start, filter: Option<&str>, jobs: Option<usize>) -> Result<()> {
    let began = Instant::now();
    let mut parts = Vec::new();
    let mut failures = Vec::new();
    // Building comes first: cargo would let two builds wait for each other anyway.
    let unit = unit_tests(context, &start.build, filter)?;
    parts.push(many(unit.passed, "test") + " of cargo");
    let said = unit.said;
    let unit_count = unit.passed + unit.failures.len();
    failures.extend(unit.failures);
    let files = files(&context.folder, filter);
    let mut ends = Vec::new();
    if !files.is_empty() {
        let built = compile::build(context, &start.build)?;
        context.is_built();
        let cases = all(context, &built, start, &files, jobs);
        for (ending, what) in [("play", "script"), ("replay", "recording")] {
            let count = cases.iter().filter(|c| c.failure.is_none() && c.name.ends_with(&format!(".{ending}"))).count();
            if files.iter().any(|file| file.extension().is_some_and(|e| e == ending)) {
                parts.push(many(count, what));
            }
        }
        ends.extend(cases.iter().filter_map(|case| Some(format!("{}: {}", case.name, case.end.as_ref()?))));
        failures.extend(cases.into_iter().filter_map(|case| Some(format!("FAILED {}: {}", case.name, case.failure?))));
    }
    if let Some(name) = filter.filter(|_| unit_count == 0 && files.is_empty()) {
        return Err(Problem::no(format!("no test, script or recording has `{name}` in its name")));
    }
    let good = format!("{} passed in {}", parts.join(", "), took(began));
    let value = json!({"passed": good, "ends": ends, "failures": failures});
    if failures.is_empty() {
        context.answer([vec![format!("ok: {good}")], ends, said].concat(), &value, "`--lines N` or `--all`");
        return Ok(());
    }
    context.answer(
        failures.join("\n").lines().map(str::to_owned).collect(),
        &value,
        "`--all` shows all, a name as argument runs only that",
    );
    let problem = Problem::no(format!("{} failed; {good}", failures.len()));
    let recording =
        failures.iter().find_map(|text| text.strip_prefix("FAILED ")?.split_once(": ")?.0.strip_suffix(".replay"));
    Err(match recording {
        Some(name) => problem.fix(accept(&format!("{name}.replay"))),
        None => problem,
    })
}

/// What to do when a recording does not agree.
pub fn accept(file: &str) -> String {
    format!("if that is wanted, `agentengine record --again {file}` tells what is different and accepts it")
}

/// So many lines that a test has printed before it failed are shown. The last ones tell most.
const PRINTED: usize = 6;

struct Unit {
    passed: usize,
    failures: Vec<String>,
    /// What the tests have printed that passed, if somebody has named them.
    said: Vec<String>,
}

fn unit_tests(context: &Context, target: &[String], filter: Option<&str>) -> Result<Unit> {
    // `cargo test` has no use for the name of an example to start.
    let mut args = vec!["test", "--no-fail-fast"];
    args.extend(target.iter().map(String::as_str));
    args.push("--");
    // Whoever names a test wants to read what it prints.
    args.extend(filter.map(|_| "--show-output"));
    args.extend(filter);
    let output = compile::cargo(context, &args)?;
    let found = compile::diagnostics(&output.messages);
    let (passed, failures, said) = results(&output.text, filter.is_some());
    if !output.success && failures.is_empty() {
        return Err(compile::failed(&output, &found));
    }
    Ok(Unit { passed, failures, said })
}

/// How many tests passed, what the failed ones said, and what the others did.
fn results(text: &str, all: bool) -> (usize, Vec<String>, Vec<String>) {
    let count = |line: &str| {
        line.split("ok. ").nth(1).or(line.split("FAILED. ").nth(1))?.split(' ').next()?.parse::<usize>().ok()
    };
    let passed = text.lines().filter(|line| line.starts_with("test result: ")).filter_map(count).sum();
    let (mut failures, mut told, mut good) = (Vec::new(), Vec::new(), false);
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        good = line == "successes:" || good && line != "failures:";
        let Some(name) = line.strip_prefix("---- ").and_then(|line| line.strip_suffix(" stdout ----")) else {
            continue;
        };
        let mut said = Vec::new();
        // Its last words are at the end, after all that it has printed.
        let mut panicked = None;
        let ends = |line: &str| line.starts_with("---- ") || line == "failures:" || line == "successes:";
        while let Some(line) = lines.next_if(|line| !ends(line)) {
            if line.trim().is_empty() || line.starts_with("note: run with `RUST_BACKTRACE") {
                continue;
            }
            if shortened(line) != line {
                panicked = Some(said.len());
            }
            said.push(format!("  {}", shortened(line)));
        }
        if good {
            told.push(format!("{name} says:"));
            told.append(&mut said);
            continue;
        }
        if !all {
            let words = panicked.unwrap_or(0);
            said.truncate(words + 14);
            let hidden = words.saturating_sub(PRINTED);
            if hidden > 0 {
                let more = format!("  .. {} before, `agentengine test {name}` shows all", many(hidden, "line"));
                said.splice(..hidden, [more]);
            }
        }
        failures.push(format!("FAILED {name}\n{}", said.join("\n")).trim_end().to_owned());
    }
    (passed, failures, told)
}

/// `thread 'a' (123) panicked at` tells nothing new.
fn shortened(line: &str) -> &str {
    line.strip_prefix("thread '").and_then(|rest| rest.split_once("panicked at ")).map_or(line, |(_, place)| place)
}

/// The scripts and recordings in `tests/`, by name.
pub fn files(folder: &Path, filter: Option<&str>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![folder.join("tests")];
    while let Some(folder) = folders.pop() {
        for item in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = item.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "play" || e == "replay") {
                found.push(path);
            }
        }
    }
    found.retain(|path| filter.is_none_or(|filter| path.to_string_lossy().contains(filter)));
    found.sort();
    found
}

/// Every file in a game of its own.
fn all(context: &Context, built: &Built, start: &Start, files: &[PathBuf], jobs: Option<usize>) -> Vec<Case> {
    each(files, jobs, |file| {
        let result = if file.extension().is_some_and(|e| e == "play") {
            script(context, built, start, file).map(|()| None)
        } else {
            recording(context, built, file)
                .and_then(|told| if told.agrees { Ok(told.end) } else { Err(Problem::no(told.text)) })
        };
        let name = file.strip_prefix(&context.folder).unwrap_or(file).display().to_string();
        let (end, failure) = match result {
            Ok(end) => (end, None),
            Err(problem) => (None, Some(problem.to_string().trim_start_matches("error: ").to_owned())),
        };
        Case { name, failure, end }
    })
}

/// Work on the files side by side, as many at once as the computer has room for. The results are in their order.
pub fn each<T: Send>(files: &[PathBuf], jobs: Option<usize>, work: impl Fn(&Path) -> T + Sync) -> Vec<T> {
    // A game has several threads of its own.
    let cores = std::thread::available_parallelism().map_or(4, |count| count.get());
    let given = jobs.is_some();
    let jobs = jobs.unwrap_or(cores.div_ceil(2)).clamp(1, files.len().max(1));
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for number in 0..jobs {
            let (next, results, work) = (&next, &results, &work);
            scope.spawn(move || {
                // One works in any case, and the others when the computer has room for them.
                let mut places = if number == 0 || given { None } else { turn::places() };
                while next.load(Ordering::Relaxed) < files.len() {
                    if places.as_mut().is_some_and(|places| places.take(1, false, 0) == 0) {
                        std::thread::sleep(Duration::from_millis(20));
                        continue;
                    }
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    calls::tell(|| {
                        format!("{} of {} scripts and recordings have begun", at.min(files.len()), files.len())
                    });
                    if let Some(file) = files.get(at) {
                        let result = work(file);
                        results.lock().unwrap_or_else(|e| e.into_inner()).push((at, result));
                    }
                    places.iter_mut().for_each(|places| places.give(1));
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap_or_else(|e| e.into_inner());
    results.sort_by_key(|(at, _)| *at);
    results.into_iter().map(|(_, result)| result).collect()
}

/// A script can say in its first line how its game starts: `start --scene arena --seed 5`.
pub fn read_script(text: &str) -> Result<(Vec<Word>, Vec<Step>)> {
    let mut lines = words::split(text, 1)?;
    let first = lines.first().is_some_and(|line| line.words[0].text == "start");
    let options = if first { lines.remove(0).words.split_off(1) } else { Vec::new() };
    Ok((options, step::all(lines)?))
}

fn script(context: &Context, built: &Built, start: &Start, file: &Path) -> Result<()> {
    let text = std::fs::read_to_string(file).map_err(|e| Problem::file(file, &e))?;
    let (options, steps) = read_script(&text)?;
    let mut args = start.args.clone();
    args.extend(options.into_iter().map(|word| word.text));
    let mut game = launch::aside(context, built, &args, Some(&steps))?;
    let mut own = context.part(context.folder.clone(), None);
    own.collect();
    // Pictures belong to the project and not to the folder of this game, which is removed.
    game.game.root = built.root.clone();
    play::run(&mut game.game, &mut own, &steps).map_err(|problem| {
        let said = own.take();
        let said: Vec<&str> = said.lines().collect();
        // What it said before the failure often explains it.
        let last = said[said.len().saturating_sub(6)..].join("\n  ");
        if last.is_empty() {
            problem
        } else {
            Problem { cause: format!("{}\n  before: {last}", problem.cause), ..problem }
        }
    })
}

/// What became of a recording.
pub struct Told {
    /// The hashes are the same, and what was won is won.
    pub agrees: bool,
    pub text: String,
    /// `won at tick 812`, if the game says such things.
    pub end: Option<String>,
}

/// Let the game play a recording and compare the hashes.
pub fn recording(context: &Context, built: &Built, file: &Path) -> Result<Told> {
    if !file.is_file() {
        let cause = format!("there is no recording {}", file.display());
        return Err(Problem::no(cause).fix("`record FILE \"send jump; step 60\"` makes one"));
    }
    let edited = std::fs::read_to_string(play::edited(file)).map_or_else(
        |_| String::new(),
        |how| format!(" (it is only true up to `{}`, which was no command)", how.trim()),
    );
    let (status, out, errors) = played(context, built, file, None)?;
    let answer = said(&out);
    let end = answer.as_ref().and_then(|answer| end(answer, answer["until"].as_u64()?));
    let text = answer.map_or_else(|| out.trim().to_owned(), |answer| outcome(&answer));
    match status.code() {
        Some(0) => Ok(Told { agrees: true, text, end }),
        Some(1) => Ok(Told { agrees: false, text: format!("{text}{edited}"), end }),
        _ => Err(ended(status, &errors)),
    }
}

/// What a game tells of a recording that it has played, in words. A game without `run` has its own way to tell it.
fn outcome(answer: &Value) -> String {
    let (Some(ticks), Some(until)) = (answer["ticks"].as_u64(), answer["until"].as_u64()) else {
        return crate::show::anything(answer).join(", ");
    };
    let text = |key: &str| answer[key].as_str().map(str::to_owned);
    let seconds = answer["seconds"].as_f64().unwrap_or_default();
    let differs = answer["differs_at"].as_u64().map(|tick| {
        let before = answer["same_until"].as_u64().map_or_else(String::new, |tick| format!(", and not at tick {tick}"));
        format!("the state differs at tick {tick} of {until}{before}")
    });
    let good = || format!("{ticks} ticks in {seconds:.2} s");
    let first = text("fault").or(differs).unwrap_or_else(good);
    let end = end(answer, until);
    let end = if answer["was_won"] == true && answer["end"] != "won" {
        Some(format!(
            "this was a game that is won, and now it is {}",
            end.unwrap_or_else(|| "none that says so".into())
        ))
    } else {
        end
    };
    [Some(first), end, text("note"), text("fix")].into_iter().flatten().collect::<Vec<_>>().join("; ")
}

/// How it stands in the game when a recording ends: `won at tick 812`. A loss is loud, for who has recorded a way
/// through a level does not expect it.
pub fn end(answer: &Value, until: u64) -> Option<String> {
    let since = answer["end_since"].as_u64().unwrap_or(until);
    Some(match answer["end"].as_str()? {
        "running" => format!("neither won nor lost at its end, tick {until}"),
        "lost" => format!("LOST at tick {since}"),
        end => format!("{end} at tick {since}"),
    })
}

/// The JSON in the output of a game.
pub fn said(out: &str) -> Option<Value> {
    out.lines().rev().find_map(|line| serde_json::from_str(line).ok()).or_else(|| serde_json::from_str(out).ok())
}

pub fn ended(status: ExitStatus, errors: &str) -> Problem {
    let lines: Vec<String> = errors.lines().map(str::to_owned).collect();
    let words = launch::words(&lines[lines.len().saturating_sub(8)..]);
    Problem::new(Kind::Lost, format!("the game ended while it played ({status}){words}"))
}

/// A game that only plays this recording, and writes it anew if there is a file for that. Returns how it ended, its
/// output and its errors.
pub fn played(
    context: &Context,
    built: &Built,
    file: &Path,
    again: Option<&Path>,
) -> Result<(ExitStatus, String, String)> {
    let mut args = vec![OsStr::new("--headless"), OsStr::new("--replay"), file.as_os_str()];
    args.extend(again.into_iter().flat_map(|new| [OsStr::new("--again"), new.as_os_str()]));
    program(context, built, &args, &file.display().to_string())
}

/// The game with these arguments, until it ends by itself. `what` still plays when the time is over.
pub fn program(
    context: &Context,
    built: &Built,
    args: &[impl AsRef<OsStr>],
    what: &str,
) -> Result<(ExitStatus, String, String)> {
    let mut command = Command::new(&built.exe);
    command.args(args).arg("--root").arg(&built.root).current_dir(&built.root);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Problem::file(&built.exe, &e))?;
    // A full pipe would stop the game, so somebody has to read all the time.
    let pipes = [child.stdout.take().map(reader), child.stderr.take().map(reader)];
    let until = Instant::now() + context.one(LONG);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| Problem::file(&built.exe, &e))? {
            break status;
        }
        if Instant::now() > until || context.go_on().is_err() {
            let _ = child.kill();
            let _ = child.wait();
            let cause = format!("the time is over, and {what} still plays");
            return Err(Problem::new(Kind::Late, cause).fix("`--timeout 600` waits longer"));
        }
        std::thread::sleep(Duration::from_millis(3));
    };
    let [out, errors] = pipes.map(|pipe| pipe.and_then(|pipe| pipe.join().ok()).unwrap_or_default());
    Ok((status, out, errors))
}

fn reader(mut pipe: impl std::io::Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        // What came until then is better than nothing.
        let _ = pipe.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_is_told_in_words() {
        let good = json!({"game": "a", "ticks": 60, "from": 10, "until": 70, "ok": true, "seconds": 0.0123});
        assert_eq!(outcome(&good), "60 ticks in 0.01 s");
        let mut bad = good.clone();
        (bad["same_until"], bad["differs_at"], bad["fix"]) = (10.into(), 70.into(), "it has changed".into());
        assert_eq!(outcome(&bad), "the state differs at tick 70 of 70, and not at tick 10; it has changed");
        (bad["end"], bad["end_since"]) = ("lost".into(), 41.into());
        let state = "the state differs at tick 70 of 70, and not at tick 10";
        assert_eq!(outcome(&bad), format!("{state}; LOST at tick 41; it has changed"));
        bad["was_won"] = true.into();
        assert_eq!(
            outcome(&bad),
            format!("{state}; this was a game that is won, and now it is LOST at tick 41; it has changed")
        );
        (bad["end"], bad["was_won"]) = (Value::Null, Value::Null);
        bad["fault"] = "it panics".into();
        assert_eq!(outcome(&bad), "it panics; it has changed");
        assert_eq!(outcome(&json!({"compared": 3})), "compared = 3");
    }

    #[test]
    fn results_of_cargo() {
        let text = "running 2 tests\ntest a ... ok\ntest b ... FAILED\n\nfailures:\n\n---- b stdout ----\n
thread 'b' (12) panicked at src/a.rs:5:9:\nassertion `left == right` failed\n  left: 1\n right: 2
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n\n\nfailures:\n    b\n
test result: FAILED. 1 passed; 1 failed; 0 ignored\n\nrunning 3 tests\ntest result: ok. 3 passed; 0 failed\n";
        let (passed, failures, said) = results(text, false);
        assert_eq!((passed, said.len()), (4, 0));
        assert_eq!(
            failures,
            ["FAILED b\n  src/a.rs:5:9:\n  assertion `left == right` failed\n    left: 1\n   right: 2"]
        );
    }

    #[test]
    fn what_a_test_prints_does_not_hide_why_it_failed() {
        let printed: String = (0..20).map(|i| format!("line {i}\n")).collect();
        let text = format!(
            "\nsuccesses:\n\n---- a stdout ----\nhello\n\n\nsuccesses:\n    a\n\nfailures:\n\n---- b stdout ----\n{printed}\n\
             thread 'b' (7) panicked at src/a.rs:5:9:\nno\n\n\nfailures:\n    b\n\n\
             test result: FAILED. 1 passed; 1 failed; 0 ignored\n"
        );
        let (passed, failures, said) = results(&text, false);
        assert_eq!((passed, said), (1, vec!["a says:".to_owned(), "  hello".to_owned()]));
        assert!(failures[0].starts_with("FAILED b\n  .. 14 lines before, `agentengine test b` shows all\n  line 14\n"));
        assert!(failures[0].ends_with("  line 19\n  src/a.rs:5:9:\n  no"), "{failures:?}");
        assert_eq!(results(&text, true).1[0].lines().count(), 23);
    }

    #[test]
    fn a_script_says_how_its_game_starts() {
        let (options, steps) = read_script("# falls\nstart --scene arena --seed 5\nstep 3\n").unwrap();
        let options: Vec<String> = options.into_iter().map(|word| word.text).collect();
        assert_eq!((options.join(" ").as_str(), steps.len(), steps[0].line), ("--scene arena --seed 5", 1, 3));
        assert!(read_script("step\nstart --seed 5").is_err());
    }
}
