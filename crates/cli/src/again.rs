//! `record --again`: play the commands of recordings in the game as it is now, tell what comes out differently, and
//! take that as right from now on.
use crate::compile::{self, Built, many};
use crate::digest::{Marks, digest};
use crate::out::Context;
use crate::problem::{Problem, Result};
use crate::{games, play, show, suite};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub fn run(context: &mut Context, target: &[String], names: &[String]) -> Result<()> {
    let mut files: Vec<PathBuf> = names.iter().map(|name| context.folder.join(name)).collect();
    if let Some(missing) = files.iter().find(|file| !file.is_file()) {
        let cause = format!("there is no recording {}", missing.display());
        return Err(Problem::no(cause).fix("`record --again` without a name takes all in tests/"));
    }
    if files.is_empty() {
        files = suite::files(&context.folder, None);
        files.retain(|file| file.extension().is_some_and(|e| e == "replay"));
    }
    if files.is_empty() {
        let fix = "`record tests/NAME.replay \"send jump; step 60\"` makes one";
        return Err(Problem::no("there is no recording in tests/").fix(fix));
    }
    let built = compile::build(context, target)?;
    let results = suite::each(&files, None, |file| again(context, &built, file));
    let (mut text, mut values, mut problems) = (Vec::new(), Vec::new(), Vec::new());
    let (mut taken, mut old) = (Vec::new(), None);
    for (file, result) in files.iter().zip(results) {
        let name = file.strip_prefix(&context.folder).unwrap_or(file).display().to_string();
        match result {
            Ok(Done { answer, kept }) => {
                let changes = changes(&answer, context.most == usize::MAX);
                values.push(json!({"file": name, "same": answer["same"], "seen_at": answer["differs_at"],
                    "until": answer["until"], "changes": changes}));
                text.extend(told(&name, &answer, changes));
                if answer["same"] != true {
                    taken.push(name);
                    old = old.or(kept);
                }
            }
            Err(problem) => problems.push(Problem { cause: format!("{name}: {}", problem.cause), ..problem }),
        }
    }
    if !taken.is_empty() {
        let old = old.unwrap_or_default();
        let old = old.strip_prefix(&context.folder).unwrap_or(&old);
        text.push(if taken.len() == 1 {
            let old = old.display();
            format!("The recording expects this from now on. If it is wrong, put {old} back and repair the game")
        } else {
            let folder = old.parent().unwrap_or(old).display();
            format!("The recordings expect this from now on. If it is wrong, put the old ones back from {folder} and repair the game")
        });
    }
    let failed = problems.len();
    let value = json!({"recordings": values, "failures": problems.iter().map(Problem::to_value).collect::<Vec<_>>()});
    context.answer(text, &value, "`--all` shows all, a file as argument plays only that");
    match problems.pop() {
        None => Ok(()),
        Some(problem) if failed == 1 => Err(problem),
        Some(last) => {
            let all: Vec<String> = problems.iter().chain([&last]).map(|problem| problem.cause.clone()).collect();
            Err(Problem { cause: format!("{} failed\n  {}", many(failed, "recording"), all.join("\n  ")), ..last })
        }
    }
}

struct Done {
    answer: Value,
    /// Where the old file is now.
    kept: Option<PathBuf>,
}

fn again(context: &Context, built: &Built, file: &Path) -> Result<Done> {
    if let Ok(how) = std::fs::read_to_string(play::edited(file)) {
        let cause = format!("`{}` has changed the state in the middle of it, and that was no command", how.trim());
        return Err(Problem::no(cause).fix("record it anew, and steer the game only with `send`, `press` and `input`"));
    }
    // Beside it, so that it can take its place in one step.
    let new = play::beside(file, play::NEW);
    let (status, out, errors) = suite::played(context, built, file, Some(&new)).inspect_err(|_| {
        let _ = std::fs::remove_file(&new);
    })?;
    let answer = suite::said(&out).unwrap_or_default();
    if let Some(fault) = answer["fault"].as_str() {
        return Err(Problem::no(fault).fix("the recording is as it was; repair the game, or record it anew"));
    }
    if !status.success() || !answer.is_object() {
        return Err(suite::ended(status, &errors));
    }
    let mut kept = None;
    if new.is_file() {
        let problem = |e: std::io::Error| Problem::file(file, &e);
        if answer["same"] != true {
            let folder = games::folder(&built.root, "recordings")?;
            games::prune(&folder, "replay", 50);
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let old = folder.join(format!("{}-{name}", crate::launch::stamp()));
            std::fs::copy(file, &old).map_err(problem)?;
            kept = Some(old);
        }
        std::fs::rename(&new, file).map_err(problem)?;
    }
    Ok(Done { answer, kept })
}

/// What is different at the end. Nothing when nobody knows.
fn changes(answer: &Value, all: bool) -> Vec<String> {
    let (before, after) = (&answer["before"], &answer["after"]);
    if before.is_null() || before == after {
        return Vec::new();
    }
    if !all {
        return digest(before, after, &Marks::read(&answer["marks"]));
    }
    let mut out = Vec::new();
    show::diff("", before, after, &mut out);
    out
}

/// `; lost at tick 812`, if the game says such things.
fn ends(answer: &Value) -> String {
    let until = answer["until"].as_u64().unwrap_or_default();
    suite::end(answer, until).map_or_else(String::new, |end| format!("; {end}"))
}

fn told(name: &str, answer: &Value, changes: Vec<String>) -> Vec<String> {
    if answer["same"] == true {
        return vec![format!("{name}: the same as before{}", ends(answer))];
    }
    let end = &answer["until"];
    let seen = answer["differs_at"].as_u64().map(|tick| {
        if answer["from"] == tick { ", from the start on".into() } else { format!(", first seen at tick {tick}") }
    });
    let mut out = vec![match (seen, answer["before"].is_null(), changes.is_empty()) {
        (None, ..) => format!("{name}: it had ended in a panic, and does not any more"),
        (Some(seen), true, _) => format!(
            "{name}: another way{seen}; how it had ended is not known, because an older engine has made the recording"
        ),
        (Some(seen), _, true) => format!("{name}: another way{seen}, to the same end at tick {end}"),
        (Some(seen), ..) => format!("{name}: another end at tick {end}{seen}"),
    }];
    out[0] += &ends(answer);
    out.extend(changes.into_iter().map(|line| format!("  {line}")));
    if answer["scenes_changed"] == true && answer["anew"] != true {
        out.push(
            "  the scene files have changed too, but it begins in the middle of a game, with the state from then: \
             record it anew after `run` to have them in it"
                .into(),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_told_of_a_recording() {
        let marks = json!({"world": "world", "live": ["world/*/transform"], "memory": []});
        let at = |x: f64| json!({"world": {"player": {"transform": {"position": [x, 0.0]}}}, "score": 1});
        let answer = json!({"same": false, "differs_at": 60, "until": 90, "anew": true, "marks": marks,
            "before": at(1.0), "after": at(1.5)});
        let tell = |answer: &Value| told("a.replay", answer, changes(answer, false)).join("\n");
        assert_eq!(
            tell(&answer),
            "a.replay: another end at tick 90, first seen at tick 60\n  \
             world/player/transform/position: [1, 0] -> [1.5, 0]"
        );
        let mut other = answer.clone();
        other["before"] = other["after"].clone();
        other["scenes_changed"] = true.into();
        assert_eq!(tell(&other), "a.replay: another way, first seen at tick 60, to the same end at tick 90");
        (other["before"], other["anew"]) = (Value::Null, false.into());
        assert!(tell(&other).contains("not known") && tell(&other).contains("record it anew after `run`"));
        assert_eq!(tell(&json!({"same": true})), "a.replay: the same as before");
        let lost = json!({"same": true, "until": 90, "end": "lost", "end_since": 70});
        assert_eq!(tell(&lost), "a.replay: the same as before; LOST at tick 70");
    }
}
