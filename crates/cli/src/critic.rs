//! `critic`: plays the game in several copies at once, and puts together what each of them finds wrong with it.
mod look;

use crate::args::Args;
use crate::compile::{self, Built, took};
use crate::games::{self, folder};
use crate::launch::{self, Aside, Start};
use crate::out::Context;
use crate::problem::{Kind, Problem, Result};
use crate::step::{Action, Step};
use crate::words::Word;
use crate::{calls, kits, new, play, sheets, suite, turn};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

/// Ticks that it plays by itself without a script.
const TICKS: u64 = 900;
/// Files of a new game that every finished one has changed.
const TEMPLATE: [&str; 5] = [
    "assets/scenes/main.toml",
    "assets/prefabs/coin.toml",
    "assets/prefabs/crate.toml",
    "src/state.rs",
    "assets/icon.png",
];

/// What somebody wants to be judged.
struct Wish {
    start: Start,
    how: How,
    sheet: Option<String>,
    check: bool,
    /// The scene that it is played in.
    place: Option<String>,
}

/// How the game is played.
enum How {
    /// The game tries by itself what can be done.
    Alone(u64),
    Script(Vec<Step>),
    Recording(PathBuf),
}

pub fn run(context: &mut Context, mut args: Args) -> Result<()> {
    let began = Instant::now();
    if args.flag("--look") {
        return look::run(context, args, began);
    }
    let (sheet, check) = (args.text("--sheet")?, args.flag("--check"));
    let ticks = args.number("--ticks")?;
    let mut start = Start::read(&mut args)?;
    let words = args.rest()?;
    let how =
        if words.is_empty() { How::Alone(ticks.unwrap_or(TICKS)) } else { played(context, words, &mut start.args)? };
    if ticks.is_some() && !matches!(how, How::Alone(_)) {
        return Err(Problem::usage("`--ticks` is only for a game that plays by itself").fix("let the script `step`"));
    }
    can_see(&start.args)?;
    let place = placed(context, &mut start.args, &how);
    judge(context, Wish { start, how, sheet, check, place }, began)
}

/// The file that somebody names in place of a script.
fn named(context: &Context, words: &[Word]) -> Option<PathBuf> {
    match words {
        [one] if !one.text.contains([';', '\n']) => Some(context.folder.join(&one.text)).filter(|file| file.is_file()),
        _ => None,
    }
}
fn is_recording(file: &Path) -> bool {
    file.extension().is_some_and(|ending| ending == "replay")
}

/// What somebody wants to be played: a recording, a file with a script, or its words. A script can say how the game
/// starts.
fn played(context: &Context, words: Vec<Word>, args: &mut Vec<String>) -> Result<How> {
    if let Some(file) = named(context, &words).filter(|file| is_recording(file)) {
        return Ok(How::Recording(file));
    }
    let (options, steps) = crate::with_options(context, words)?;
    args.extend(options.into_iter().map(|word| word.text));
    Ok(How::Script(steps))
}

/// Otherwise it would build and play, and only then find out that nobody gets a picture.
fn can_see(args: &[String]) -> Result<()> {
    if args.iter().any(|arg| arg == "--no-gpu") {
        let problem = Problem::usage("the critic judges pictures, so it needs the graphics card");
        return Err(problem.fix("leave out `--no-gpu`. `playtest --no-gpu` finds what is broken without a picture"));
    }
    Ok(())
}

/// The scene to begin in: what somebody has in front of him is meant, unless he says otherwise. A recording brings its
/// own.
fn placed(context: &mut Context, args: &mut Vec<String>, how: &How) -> Option<String> {
    let mut place = args.iter().skip_while(|arg| *arg != "--scene").nth(1).cloned();
    if place.is_none()
        && !matches!(how, How::Recording(_))
        && let Ok(mut game) = games::find(context)
        && let Ok(Some(scene)) = play::scene(&mut game, context)
    {
        args.extend(["--scene".into(), scene.clone()]);
        place = Some(scene);
    }
    place
}

fn judge(context: &mut Context, wish: Wish, began: Instant) -> Result<()> {
    let built = compile::build(context, &wish.start.build)?;
    context.be_patient();
    // Four games play at once. They play also when there is no room, for somebody waits for the answer.
    let mut places = turn::places();
    if let Some(places) = &mut places {
        places.take(4, false, 0);
    }
    calls::tell(|| "the critic plays".into());
    let mut script = String::new();
    let how = match wish.how {
        How::Alone(ticks) => {
            let mut game = launch::aside(context, &built, &wish.start.args, Some(&[]))?;
            let lines = game.game.call(context, "critic", json!({"alone": ticks}))?.value;
            let lines: Vec<&str> = lines["script"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let file = folder(&built.root, "critic")?.join("alone.play");
            let options = wish.start.args.iter().skip_while(|arg| !arg.starts_with("--se") && *arg != "--scene");
            let first = options.cloned().collect::<Vec<_>>().join(" ");
            let first = if first.is_empty() { String::new() } else { format!("start {first}\n") };
            let text = format!("# Played by `agentengine critic` itself.\n{first}{}\n", lines.join("\n"));
            std::fs::write(&file, &text).map_err(|e| Problem::file(&file, &e))?;
            script = file.display().to_string();
            How::Script(suite::read_script(&text)?.1)
        }
        How::Script(steps) => How::Script(silent(steps)),
        other => other,
    };
    let file = match &wish.sheet {
        Some(file) => sheets::place(&context.folder, &built.root, file)?.with_extension("png"),
        None => folder(&built.root, "critic")?.join("critic.png"),
    };
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|e| Problem::file(folder, &e))?;
    }
    // A script that fails is told, and what was played until then is judged all the same.
    let failed = Mutex::new(None);
    let critique = {
        let context = &*context;
        let game = || launch::aside(context, &built, &wish.start.args, None);
        let played = |verb: &str| -> Result<Aside> {
            let mut game = game()?;
            game.game.call(context, verb, json!({"start": true}))?;
            let before = game.game.call(context, "hash", Value::Null)?.tick;
            match perform(context, &built, &mut game, &how) {
                Err(problem) if problem.kind == Kind::No => {
                    if game.game.call(context, "hash", Value::Null)?.tick == before {
                        return Err(problem);
                    }
                    if let Ok(mut failed) = failed.lock() {
                        failed.get_or_insert(problem);
                    }
                }
                done => done?,
            }
            Ok(game)
        };
        let part = |name: &str| -> Result<(Aside, Value)> {
            let mut game = played("critic")?;
            let value = game.game.call(context, "critic", json!({"parts": [name]}))?.value;
            Ok((game, value))
        };
        // The same ticks lead to the same state in each of them, so every one has its own part to look at.
        std::thread::scope(|scope| -> Result<Value> {
            let moves = scope
                .spawn(|| -> Result<Value> { Ok(played("motion")?.game.call(context, "motion", json!({}))?.value) });
            let hands = scope.spawn(|| part("hands"));
            let times = scope.spawn(|| played("critic"));
            let look = part("look");
            let (moves, hands, times) = (done(moves.join())?, done(hands.join())?, done(times.join())?);
            let (mut game, mut critique) = look?;
            // Whatever else runs would only make it slower.
            let mut times = times?;
            let times = times.game.call(context, "critic", json!({"parts": ["time"]}))?.value;
            let mut flaws: Vec<Value> = Vec::new();
            for one in [&critique, &hands?.1, &times] {
                flaws.extend(one["flaws"].as_array().into_iter().flatten().cloned());
            }
            flaws.extend(moved(&moves?));
            let left = left_over(&built.root);
            if is_young(&left) {
                spare(&mut flaws);
            }
            flaws.extend(told(&left));
            let shelf = kits::Finder::new(context).ok();
            let flat = critique["flat"] == true;
            for flaw in &mut flaws {
                advise(flaw, shelf.as_ref(), flat);
            }
            critique["flaws"] = flaws.into();
            Ok(game.game.call(context, "critic", json!({"critique": critique, "sheet": file}))?.value)
        })?
    };
    let failed = failed.into_inner().ok().flatten();
    let good = critique["good"] == true;
    let place = match (&how, &wish.place) {
        (How::Recording(_), _) => "played: a recording, from where it began".into(),
        (_, Some(scene)) => format!("played in the scene `{scene}` (`--scene NAME` is for another)"),
        _ => "played from the start of the game (`--scene NAME` begins in a scene)".into(),
    };
    tell(context, critique, failed.as_ref(), (&file, place), &script, built.root.join(look::FILE).is_file(), began);
    if let Some(problem) = failed {
        return Err(Problem { cause: format!("the script did not come to its end: {}", problem.cause), ..problem });
    }
    if wish.check && !good { Err(Problem::no("the critic is not content").fix("correct what is BAD")) } else { Ok(()) }
}

fn done<T>(joined: std::thread::Result<T>) -> Result<T> {
    joined.map_err(|_| Problem::new(Kind::Lost, "a part of the critic has ended before it was done"))
}

fn tell(
    context: &mut Context,
    mut critique: Value,
    failed: Option<&Problem>,
    (sheet, place): (&Path, String),
    script: &str,
    has_limits: bool,
    began: Instant,
) {
    let text = critique.as_object_mut().and_then(|all| all.shift_remove("text")).unwrap_or_default();
    if let Some(all) = critique.as_object_mut() {
        // Only for the sheet.
        all.shift_remove("moments");
    }
    critique["sheet"] = json!(sheet);
    if !script.is_empty() {
        critique["script"] = json!(script);
    }
    let mut lines = vec![place];
    if let Some(problem) = failed {
        critique["failed"] = problem.to_value();
        let first = problem.cause.lines().next().unwrap_or_default();
        lines.push(format!(
            "the script failed, and only what was played until then is judged: {}: {first}",
            problem.place
        ));
    }
    lines.extend(text.as_str().unwrap_or_default().trim_end().lines().map(str::to_owned));
    lines.push(format!("the numbers are on {}", crate::pictures::named(sheet)));
    if has_limits {
        lines.push(format!("whether it looks as {} wants it: agentengine critic --look", look::FILE));
    }
    if !script.is_empty() {
        lines.push(format!("it has played by itself: {script}"));
        lines.push(
            "a script of your own sees more: agentengine critic \"act title/play click; hold right; step 200\"".into(),
        );
    }
    lines.push(format!("judged in {}", took(began)));
    context.pictures.push(sheet.to_owned());
    kits::whole(context, lines, &critique);
}

/// Without what only looks at the game: all copies would write the same pictures.
fn silent(steps: Vec<Step>) -> Vec<Step> {
    let only_looks = |action: &Action| {
        matches!(action, Action::Quit | Action::Shot { .. } | Action::Sheet { .. } | Action::State { .. })
    };
    let mut all = Vec::new();
    for mut step in steps {
        step.action = match step.action {
            Action::Repeat { count, steps } => Action::Repeat { count, steps: silent(steps) },
            Action::If { wanted, then, other } => Action::If { wanted, then: silent(then), other: silent(other) },
            Action::While { wanted, max, steps } => Action::While { wanted, max, steps: silent(steps) },
            // They have their own watch.
            Action::Motion { steps, .. } | Action::Trace { steps, .. } => {
                all.extend(silent(steps));
                continue;
            }
            other => other,
        };
        if !only_looks(&step.action) {
            all.push(step);
        }
    }
    all
}

fn perform(context: &Context, built: &Built, game: &mut Aside, how: &How) -> Result<()> {
    match how {
        How::Recording(file) => {
            game.game.call(context, "critic", json!({"play": file}))?;
        }
        How::Script(steps) => {
            let mut own = context.part(context.folder.clone(), None);
            own.collect();
            game.game.root = built.root.clone();
            play::run(&mut game.game, &mut own, steps)?;
        }
        // It has become a script by now.
        How::Alone(_) => {}
    }
    Ok(())
}

/// What `motion` calls bad, as the critic tells it.
fn moved(motion: &Value) -> Vec<Value> {
    let findings = motion["findings"].as_array().into_iter().flatten();
    // Who steps off an edge trembles for some ticks, and nobody sees that.
    let short = |one: &Value| {
        let ticks = one["ticks"][1].as_f64().unwrap_or(0.) - one["ticks"][0].as_f64().unwrap_or(0.);
        one["fault"] == "trembles" && ticks < 20. && one["size"].as_f64().unwrap_or(0.) < 8.
    };
    let bad = findings.filter(|one| one["bad"] == true && one["about"] != "pictures" && !short(one));
    bad.map(|one| {
        let text = |key: &str| one[key].as_str().unwrap_or_default();
        let (about, weight) = match text("about") {
            // Often it is meant, as from the title to the game, and then only a line is missing that says so.
            "camera" if text("fault") == "leaps" => ("camera", 0.3),
            // Few people see some centimetres.
            "feet" if matches!(text("fault"), "floats" | "sinks") => {
                ("motion", (one["size"].as_f64().unwrap_or(10.) * 0.04).clamp(0.2, 0.55))
            }
            // Of some degrees only a small part of a figure tells.
            "figures" if text("fault") == "quivers" => {
                ("motion", (one["size"].as_f64().unwrap_or(10.) * 0.05).clamp(0.2, 0.55))
            }
            "camera" => ("camera", 0.6),
            "answer" | "answers" => ("keys", 0.55),
            _ => ("motion", 0.55),
        };
        let cause = text("cause");
        let entity = text("entity");
        let who =
            if entity.is_empty() || text("what").contains(entity) { String::new() } else { format!("`{entity}`: ") };
        let why = if cause.is_empty() { String::new() } else { format!(". The cause: {cause}") };
        let what = format!("{who}{}{why}", text("what"));
        json!({
            "about": about, "fault": text("fault"), "weight": weight, "sure": 0.85, "entity": text("entity"),
            "tick": one["ticks"][0], "what": what,
            "fix": format!("{}; `agentengine motion` measures it again", text("fix")),
        })
    })
    .collect()
}

/// Files that are still those of `new`.
fn left_over(root: &Path) -> Vec<&'static str> {
    let same = |path: &&&str| {
        let Ok(text) = std::fs::read_to_string(root.join(path)) else { return false };
        ["flat", "space"].iter().any(|kind| {
            let name = format!("{kind}/{path}");
            let own = new::FILES.iter().find(|(file, _)| file.trim_end_matches(".template") == name);
            own.is_some_and(|(_, bytes)| nearly(&String::from_utf8_lossy(bytes), &text))
        })
    };
    TEMPLATE.iter().filter(same).copied().collect()
}

/// Nobody has begun yet: the scene and the rules are those of `new`.
fn is_young(files: &[&str]) -> bool {
    ["assets/scenes/main.toml", "src/state.rs"].iter().all(|file| files.contains(file))
}

/// Everybody knows that the figures and the ground of a new game are stand-ins, so there they are only notes. As soon
/// as the game has a scene or rules of its own they are bad.
fn spare(flaws: &mut [Value]) {
    for flaw in flaws.iter_mut().filter(|flaw| flaw["about"] == "art") {
        flaw["weight"] = flaw["weight"].as_f64().unwrap_or_default().min(0.3).into();
    }
}

fn told(files: &[&str]) -> Option<Value> {
    let first = files.first()?;
    let names = files.iter().map(|file| format!("`{file}`")).collect::<Vec<_>>().join(", ");
    let (is, world) = (if files.len() == 1 { "is" } else { "are" }, files.iter().any(|file| file.contains("/scenes/")));
    let (weight, also) = match (is_young(files), world) {
        (true, _) => (0.35, ". Once there is more, stand-ins such as its figures count as BAD"),
        (_, true) => (0.6, ""),
        _ => (0.35, ""),
    };
    Some(json!({
        "about": "art", "fault": "template", "weight": weight, "sure": 0.95, "place": first,
        "what": format!("{names} {is} still what `agentengine new` has written{also}"),
        "fix": "make a place, things and rules of your own, and delete what the game does not need",
    }))
}

/// Whether hardly a line is different. Names of the game are filled in, and somebody may have changed a number.
fn nearly(template: &str, own: &str) -> bool {
    let lines = |text: &str| -> Vec<String> {
        let all = text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with(['#', '/']));
        all.map(str::to_owned).collect()
    };
    let (before, after) = (lines(template), lines(own));
    let known: std::collections::BTreeSet<&String> = before.iter().collect();
    let same = after.iter().filter(|line| known.contains(line)).count();
    same * 100 >= after.len() * 92 && same * 100 >= before.len() * 85
}

/// Name a finished piece where the engine has one that fits.
fn advise(flaw: &mut Value, shelf: Option<&kits::Finder>, flat: bool) {
    let Some(words) = flaw["seek"].as_str().map(str::to_owned) else { return };
    let found = shelf.map(|shelf| shelf.fitting(&words, flat)).unwrap_or_default();
    if let Some(all) = flaw.as_object_mut() {
        all.shift_remove("seek");
    }
    if found.is_empty() {
        return;
    }
    let fix = flaw["fix"].as_str().unwrap_or_default();
    let names = |before: &str| found.iter().take(2).map(|name| format!("`{before}{name}`")).collect::<Vec<_>>();
    flaw["fix"] = if found.len() > 3 {
        format!("{fix}. Finished pieces, such as {}: `agentengine kits {words}`", names("").join(" and "))
    } else {
        format!("{fix}. A finished piece: {}", names("agentengine add ").join(" or "))
    }
    .into();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_play_without_what_only_looks() {
        let text =
            "hold right\nshot a.png; step 20\nrepeat 2 { step 3; sheet game,top }\nmotion { press jump; step 9 }\nquit";
        let steps = silent(suite::read_script(text).unwrap().1);
        let kinds: Vec<String> = steps
            .iter()
            .map(|step| format!("{:?}", step.action).split([' ', '(']).next().unwrap().to_owned())
            .collect();
        assert_eq!(kinds, ["Call", "Step", "Repeat", "Press", "Step"], "{steps:?}");
        assert!(matches!(&steps[2].action, Action::Repeat { steps, .. } if steps.len() == 1));
    }

    #[test]
    fn what_moves_badly_is_told_and_small_things_are_not() {
        let one = |about: &str, fault: &str, size: f64, last: u64, bad: bool| {
            json!({"about": about, "fault": fault, "size": size, "ticks": [10, last], "bad": bad, "entity": "hero",
                "what": "it moves", "cause": "a rule", "fix": "change it"})
        };
        let found = moved(&json!({"findings": [
            one("feet", "slides", 20., 90, true),
            one("figures", "trembles", 3., 15, true),
            one("camera", "leaps", 300., 10, true),
            one("pictures", "late", 9., 90, true),
            one("jump", "floats", 1., 90, false),
        ]}));
        let faults: Vec<&str> = found.iter().filter_map(|one| one["fault"].as_str()).collect();
        assert_eq!(faults, ["slides", "leaps"]);
        assert_eq!(found[0]["what"], "`hero`: it moves. The cause: a rule");
        assert!(found[1]["weight"].as_f64() < Some(0.4), "a cut that nobody has named is a note");
    }

    #[test]
    fn stand_ins_are_only_bad_once_a_game_has_something_of_its_own() {
        let (scene, rules) = ("assets/scenes/main.toml", "src/state.rs");
        let weight = |files: &[&str]| told(files).unwrap()["weight"].as_f64().unwrap();
        assert!(is_young(&[scene, rules]) && weight(&[scene, rules]) < 0.4);
        assert!(!is_young(&[scene]) && weight(&[scene]) > 0.4);
        assert!(!is_young(&[rules]) && told(&[]).is_none());
        let mut flaws = [json!({"about": "art", "weight": 0.7}), json!({"about": "menu", "weight": 0.7})];
        spare(&mut flaws);
        assert_eq!((&flaws[0]["weight"], &flaws[1]["weight"]), (&json!(0.3), &json!(0.7)));
    }

    #[test]
    fn files_of_a_new_game_are_known_again() {
        let template =
            "# {{title}}\n[player]\nspeed = 5\njump = 3\n[wall]\nsize = 4\n[a]\nb = 1\n[c]\nd = 2\n[e]\nf = 3\n[g]";
        assert!(nearly(template, &template.replace("{{title}}", "Hold").replace("# ", "# My ")));
        assert!(!nearly(template, "[hall]\nsize = 9\n[player]\nspeed = 5"));
        assert!(!nearly(template, &format!("{template}\n{}", "[tower]\nheight = 40\n[gate]\n".repeat(3))));
    }
}
