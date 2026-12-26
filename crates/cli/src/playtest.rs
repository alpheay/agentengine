//! `playtest`: bots play the game much faster than people do, and tell what is broken and how hard it is. The game's
//! own program does the work, see `crates/game/src/playtest.rs`. Here are its options and its answer.
use crate::args::{Args, duration};
use crate::compile::{self, many};
use crate::out::Context;
use crate::problem::{Kind, Problem, Result};
use crate::{calls, suite, turn};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

/// How long the bots play when nobody says it.
const USUAL: Duration = Duration::from_secs(30);
/// What a run takes beside that: the start, the last games, the pictures, a tick that never ends.
const REST: Duration = Duration::from_secs(45);

struct Wish {
    options: Value,
    time: Duration,
    /// Where the best game goes.
    keep: Option<String>,
    /// Whether a finding is a failure.
    check: bool,
    target: Vec<String>,
}

fn read(args: &mut Args) -> Result<Wish> {
    let time = args.text("--time")?.map(|text| duration(&text)).transpose()?.unwrap_or(USUAL);
    let mut options = json!({"time": time.as_secs_f64()});
    for (name, key) in [
        ("--scene", "scene"),
        ("--won", "won"),
        ("--lost", "lost"),
        ("--deaths", "deaths"),
        ("--score", "score"),
        ("--progress", "progress"),
    ] {
        if let Some(text) = args.text(name)? {
            options[key] = text.into();
        }
    }
    if let Some(jobs) = args.number::<usize>("--jobs")? {
        options["jobs"] = jobs.into();
    }
    if let Some(games) = args.number::<usize>("--games")? {
        options["games"] = games.into();
    }
    if let Some(seed) = args.number::<u64>("--seed")? {
        options["seed"] = seed.into();
    }
    if let Some(limit) = args.text("--limit")? {
        options["limit"] = ((duration(&limit)?.as_secs_f64() * 60.).round() as u64).into();
    }
    if let Some(text) = args.text("--compare")? {
        let (key, values) = compared(&text)?;
        (options["compare"], options["with"]) = (key.into(), values.into());
    }
    if args.flag("--values") {
        options["values"] = true.into();
    }
    if args.no_pictures() {
        options["pictures"] = false.into();
    }
    let keep = args.text("--keep")?;
    if let Some(file) = &keep
        && !Path::new(file).extension().is_some_and(|ending| ending == "replay" || ending == "play")
    {
        let problem = Problem::usage(format!("`--keep {file}` is neither a recording nor a script"));
        return Err(
            problem.fix("such as `--keep tests/win.replay`, which is exact, or `tests/win.play`, which can be read")
        );
    }
    let check = args.flag("--check");
    let target = compile::target(args)?;
    args.end()?;
    Ok(Wish { options, time, keep, check, target })
}

/// `tune.toml:foe/harm=10,14`: a value of the game's tables, and what it shall be.
fn compared(text: &str) -> Result<(&str, Vec<String>)> {
    let wrong = |cause: String| Problem::usage(cause).fix("such as `--compare foe/harm=10,14`");
    let (key, values) = text.split_once('=').ok_or_else(|| wrong(format!("`{text}` has no values")))?;
    let values: Vec<String> = values.split(',').map(|value| value.trim().to_owned()).collect();
    if values.len() < 2 || values.iter().any(String::is_empty) {
        return Err(wrong(format!("`{key}` needs two values or more to compare")));
    }
    Ok((key.trim(), values))
}

pub fn run(context: &mut Context, args: &mut Args) -> Result<()> {
    let mut wish = read(args)?;
    if let Some(file) = &wish.keep {
        let file = context.folder.join(file);
        if file.exists() {
            let problem = Problem::no(format!("{} is there already", file.display()));
            return Err(problem.fix("remove it, or choose another name"));
        }
        wish.options["keep"] = json!(file);
    }
    if let Some(given) = context.timeout
        && given < wish.time
    {
        let cause =
            format!("the bots play for {} s, and the call may take only {}", wish.time.as_secs(), given.as_secs());
        return Err(Problem::usage(cause).fix("`--time` says how long they play. Leave out `--timeout`"));
    }
    let built = compile::build(context, &wish.target)?;
    // Whoever says how long they play has said how long to wait.
    let mut patient = context.part(context.folder.clone(), Some(wish.time + REST + wish.time / 2));
    patient.json = context.json;
    // Half of the processors, and less when others work.
    let mut places = turn::places().filter(|_| wish.options["jobs"].is_null());
    if let Some(places) = &mut places {
        let half = std::thread::available_parallelism().map_or(4, usize::from) / 2;
        wish.options["jobs"] = places.take(half, false, 0).max(2).into();
    }
    calls::tell(|| format!("the bots play for {} s", wish.time.as_secs()));
    let options = wish.options.to_string();
    let (status, out, errors) = suite::program(&patient, &built, &["--playtest", &options], "the bots")?;
    let answer = suite::said(&out).unwrap_or_default();
    if let Some(fault) = answer["fault"].as_str() {
        return Err(Problem::no(fault));
    }
    let Some(lines) = answer["text"].as_array() else {
        let problem = suite::ended(status, &errors);
        return Err(problem.fix(
            "a panic would only be a finding, so this was the end of the whole program: memory that is used up, or a \
             function that calls itself forever. `playtest --jobs 1 --seed 2` can tell more, and `check`",
        ));
    };
    let mut text: Vec<String> = lines.iter().filter_map(|line| Some(line.as_str()?.to_owned())).collect();
    let mut value = answer.clone();
    value.as_object_mut().into_iter().for_each(|all| drop(all.remove("text")));
    for map in answer["maps"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        context.pictures.push(built.root.join(map));
    }
    let findings = answer["findings"].as_array().map_or(0, Vec::len);
    if wish.check && findings > 0 && !context.json {
        text.push(String::new());
    }
    context.answer(text, &value, "`--all` shows all, `--json` has every number");
    if wish.check && findings > 0 {
        let cause = format!("the bots have found {}", many(findings, "mistake"));
        return Err(
            Problem::new(Kind::No, cause).fix("each has a script that repeats it: `agentengine run` it and look")
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_become_what_the_game_reads() {
        let words = |text: &str| Args::new("playtest", text.split('|').map(crate::Word::from).collect());
        let wish =
            read(&mut words("--time|2m|--won|page == Won|--compare|foe/harm=10, 14|--limit|90s|--check|--release"));
        let wish = wish.unwrap();
        assert_eq!((wish.time.as_secs(), wish.check, &wish.target[..]), (120, true, &["--release".to_owned()][..]));
        let expected =
            json!({"time": 120., "won": "page == Won", "compare": "foe/harm", "with": ["10", "14"], "limit": 5400});
        assert_eq!(wish.options, expected);
        assert_eq!(read(&mut words("--no-gpu")).unwrap().options, read(&mut words("--no-pictures")).unwrap().options);
        assert!(compared("harm").is_err() && compared("harm=10").is_err() && read(&mut words("--wn|x")).is_err());
    }
}
