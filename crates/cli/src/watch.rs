//! `watch`: a bot plays one game in a scene, and tells it as a diary with pictures of its moments, or how often such
//! games are won. The game's own program does the work, see `crates/game/src/playtest/watch.rs`.
use crate::args::{Args, duration};
use crate::compile;
use crate::out::Context;
use crate::problem::{Problem, Result, closest};
use crate::{calls, suite, turn};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// How long the bot may think when nobody says it. Most games are over long before.
const USUAL: Duration = Duration::from_secs(30);
/// The same for many games. Nobody has to know how long one takes: each ends at its `--limit`.
const MANY: Duration = Duration::from_secs(600);
/// The start, the pictures, a tick that never ends.
const REST: Duration = Duration::from_secs(30);
/// The one that plays, the one that tells, and those that think ahead.
const BOTS: usize = 7;
const SKILLS: [&str; 3] = ["beginner", "average", "good"];

struct Wish {
    options: Value,
    time: Duration,
    target: Vec<String>,
}

fn read(args: &mut Args) -> Result<Wish> {
    let games = args.number::<usize>("--games")?;
    let time = args.text("--time")?.map(|text| duration(&text)).transpose()?;
    let time = time.unwrap_or(if games.is_some() { MANY } else { USUAL });
    let words = |text: Option<String>| -> Vec<String> { text.map(|text| list(&text)).unwrap_or_default() };
    let (scenes, mut skills) = (words(args.text("--scene")?), words(args.text("--skill")?));
    if skills == ["all"] {
        skills = SKILLS.map(str::to_owned).to_vec();
    }
    if let Some(name) = skills.iter().find(|name| !SKILLS.contains(&name.as_str())) {
        let problem = Problem::usage(format!("there is no skill `{name}`"));
        return Err(problem.fix(closest(name, &["beginner", "average", "good", "all"])));
    }
    let mut sets = Vec::new();
    while let Some(text) = args.text("--set")? {
        let Some((path, value)) = text.split_once('=') else {
            let problem = Problem::usage(format!("`--set {text}` has no value"));
            return Err(
                problem.fix("such as `--set choice/hero=mage`, or with --games `--set choice/hero=mage,knight`")
            );
        };
        let values = if games.is_some() { list(value) } else { vec![value.trim().to_owned()] };
        sets.push(json!([path.trim(), values]));
    }
    if games.is_none() && (scenes.len() > 1 || skills.len() > 1) {
        let problem = Problem::usage("one diary is of one game: with one scene and one skill");
        return Err(problem.fix("`--games 8` compares several of them in a table"));
    }
    // A program that knows nothing of this looks for mistakes instead, for a second.
    let mut options = json!({"time": 1, "watch": {
        "time": time.as_secs_f64(), "games": games, "scenes": scenes, "skills": skills, "set": sets,
        "state": args.text("--state")?,
    }});
    options["scene"] = json!(scenes.first());
    for (name, key) in [("--won", "won"), ("--lost", "lost")] {
        if let Some(text) = args.text(name)? {
            options[key] = text.into();
        }
    }
    if let Some(seed) = args.number::<u64>("--seed")? {
        options["seed"] = seed.into();
    }
    if let Some(limit) = args.text("--limit")? {
        options["limit"] = ((duration(&limit)?.as_secs_f64() * 60.).round() as u64).into();
    }
    if args.no_pictures() {
        options["pictures"] = false.into();
    }
    let target = compile::target(args)?;
    args.end()?;
    Ok(Wish { options, time, target })
}

/// `a, b` are two, and `[1, 2], [3, 4]` too.
fn list(text: &str) -> Vec<String> {
    let mut deep = 0;
    let parts = text.split(|c: char| {
        deep += i32::from("([{".contains(c)) - i32::from(")]}".contains(c));
        c == ',' && deep == 0
    });
    parts.map(|part| part.trim().to_owned()).filter(|part| !part.is_empty()).collect()
}

pub fn run(context: &mut Context, args: &mut Args) -> Result<()> {
    let mut wish = read(args)?;
    if let Some(file) = wish.options["watch"]["state"].as_str() {
        wish.options["watch"]["state"] = json!(context.folder.join(file));
    }
    wish.options["watch"]["all"] = (context.most == usize::MAX).into();
    let built = compile::build(context, &wish.target)?;
    let began = Instant::now();
    // Whoever says how long the bot thinks has said how long to wait.
    let mut patient = context.part(context.folder.clone(), Some(wish.time + REST));
    patient.json = context.json;
    // Whoever plays one game has helpers that think ahead, and is ready in seconds. Many games are like `playtest`.
    let is_one = wish.options["watch"]["games"].is_null();
    let half = std::thread::available_parallelism().map_or(4, usize::from) / 2;
    let mut places = turn::places();
    if let Some(places) = &mut places {
        let least = if is_one { 4 } else { 2 };
        wish.options["jobs"] = places.take(if is_one { BOTS } else { half }, is_one, 0).max(least).into();
    }
    calls::tell(|| "the bot plays".into());
    let options = wish.options.to_string();
    let (status, out, errors) = suite::program(&patient, &built, &["--playtest", &options], "the bot")?;
    let mut answer = suite::said(&out).unwrap_or_default();
    if let Some(fault) = answer["fault"].as_str() {
        return Err(Problem::no(fault));
    }
    let Some(lines) = answer["text"].as_array() else { return Err(suite::ended(status, &errors)) };
    if answer["lines"].is_null() && answer["rows"].is_null() {
        let problem = Problem::no("the engine of this game is older than this tool, and its bots tell no diary");
        return Err(problem.fix("move the game to the engine of this tool, `doctor` tells which one it has"));
    }
    let mut text: Vec<String> = lines.iter().filter_map(|line| Some(line.as_str()?.to_owned())).collect();
    if let Some(file) = answer["picture"].as_str() {
        text.push(format!("               {file}"));
        context.pictures.push(built.root.join(file));
    }
    let took = began.elapsed().as_secs();
    if !is_one && took >= 30 && wish.options["limit"].is_null() {
        text.push(format!("It took {took} s. `--limit 3m` ends each game sooner, and `--time 45s` all of them"));
    }
    answer.as_object_mut().into_iter().for_each(|all| drop(all.remove("text")));
    context.answer(text, &answer, "`--all` shows all, `--json` has every number");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_become_what_the_game_reads() {
        let words = |text: &str| Args::new("watch", text.split('|').map(crate::Word::from).collect());
        let wish = |text: &str| read(&mut words(text));
        let one = wish("--scene|crypt|--set|choice/hero=mage|--set|at=[1, 2]|--limit|2m|--seed|3").unwrap();
        let watch = &one.options["watch"];
        assert_eq!(
            (&one.options["scene"], &one.options["limit"], &one.options["seed"]),
            (&json!("crypt"), &json!(7200), &json!(3))
        );
        assert_eq!(watch["set"], json!([["choice/hero", ["mage"]], ["at", ["[1, 2]"]]]));
        assert_eq!((&watch["games"], &watch["scenes"]), (&Value::Null, &json!(["crypt"])));
        assert_eq!((one.time, wish("--games|4").unwrap().time), (USUAL, MANY));
        let many = wish("--games|4|--scene|a, b|--skill|all|--set|hero=mage,knight|--time|10s").unwrap();
        let watch = &many.options["watch"];
        assert_eq!(
            (&watch["games"], &watch["skills"], &watch["scenes"]),
            (&json!(4), &json!(SKILLS), &json!(["a", "b"]))
        );
        assert_eq!((&watch["set"], many.time.as_secs()), (&json!([["hero", ["mage", "knight"]]]), 10));
        for text in ["--no-pictures", "--no-gpu", "--no-gpu|--no-pictures"] {
            assert_eq!(wish(text).unwrap().options["pictures"], false, "{text}");
        }
        for (text, told) in [("--skill|god", "good"), ("--scene|a,b", "--games"), ("--set|hero", "choice/hero=mage")] {
            let problem = wish(text).map(|_| ()).unwrap_err().to_string();
            assert!(problem.contains(told), "{problem}");
        }
    }
}
