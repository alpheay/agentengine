//! `critic --look`: measures how the game looks against `assets/lookdev.toml`, and writes a first one from a picture.
use super::{How, can_see, is_recording, named, perform, placed, played, silent};
use crate::args::Args;
use crate::compile::{self, took};
use crate::launch::{self, Start};
use crate::out::Context;
use crate::problem::{Kind, Problem, Result};
use crate::words::{self, Word};
use crate::{calls, games, kits, pictures, play, sheets};
use serde_json::json;
use std::path::Path;
use std::time::Instant;

pub const FILE: &str = "assets/lookdev.toml";
/// A picture from elsewhere is kept here, so that it is there on every computer and players do not get it.
const STILLS: &str = "stills";

pub fn run(context: &mut Context, mut args: Args, began: Instant) -> Result<()> {
    let (from, sheet, check) = (args.text("--from")?, args.text("--sheet")?, args.flag("--check"));
    let start = Start::read(&mut args)?;
    let mut words = args.rest()?;
    let from = from.map(|from| sheets::find(&context.folder, &from));
    if let Some(from) = from.as_ref().filter(|from| !from.is_file()) {
        let fix = "give a .png or a .jpg that shows how the game shall look";
        return Err(Problem::usage(format!("there is no picture {}", from.display())).fix(fix));
    }
    // The file can have a script of its own, and only the game reads it.
    let is_said = !words.is_empty();
    if !is_said {
        words.push("step 60\n".into());
    }
    let mut own = Vec::new();
    let mut how = played(context, words.clone(), &mut own)?;
    // The game takes the last one, and what somebody says now is before what a script says.
    let mut options = own.clone();
    options.extend(start.args);
    can_see(&options)?;
    if from.is_some() {
        // Only what is written down can depend on the game that runs, or the same file tells one thing now and another
        // one later.
        placed(context, &mut options, &how);
    }
    let built = compile::build(context, &start.build)?;
    context.is_built();
    let file = built.root.join(FILE);
    match (&from, file.is_file()) {
        (None, false) => {
            let begin = "agentengine critic --look --from PICTURE.png";
            let text = format!("there is no {FILE} yet: `{begin}` writes one from a picture that looks right");
            context.answer(vec![text], &json!({"file": false, "begin": begin}), "");
            return if check { Err(Problem::told(Kind::No)) } else { Ok(()) };
        }
        (Some(_), true) => {
            let fix = "`agentengine critic --look` measures it. For a new one move it away first";
            return Err(Problem::no(format!("{FILE} is there already")).fix(fix));
        }
        _ => {}
    }
    let script = if from.is_some() { said(context, &built.root, &words, &own, &options)? } else { String::new() };
    calls::tell(|| "the game is looked at".into());
    let mut game = launch::aside(context, &built, &options, None)?;
    if from.is_none() {
        let limits = game.game.call(context, "critic", json!({"limits": true}))?.value;
        let faults = play::listed(&limits["errors"]);
        if !faults.is_empty() {
            let value = json!({"faults": faults.iter().map(Problem::to_value).collect::<Vec<_>>()});
            context.answer(faults.iter().map(ToString::to_string).collect(), &value, "`--all` shows all");
            let cause = format!("{} in {FILE}", compile::many(faults.len(), "mistake"));
            return Err(Problem::no(cause).fix("`agentengine describe lookdev` shows how it is written"));
        }
        if let Some(script) = limits["script"].as_str().filter(|_| !is_said) {
            // Its files are those of the game, from wherever this was called.
            let there = context.part(built.root.clone(), None);
            let mut own = Vec::new();
            let script = played(&there, vec![script.into()], &mut own);
            how = script.map_err(|e| Problem { cause: format!("`script` in {FILE}: {}", e.cause), ..e })?;
            can_see(&own)?;
            if !own.is_empty() {
                own.extend(options);
                game = launch::aside(context, &built, &own, None)?;
            }
        }
    }
    if let How::Script(steps) = how {
        how = How::Script(silent(steps));
    }
    perform(context, &built, &mut game, &how)?;
    let mut lines = Vec::new();
    if let Some(from) = &from {
        let from = std::fs::canonicalize(from).map_err(|e| Problem::file(from, &e))?;
        let name = kept(&built.root, &from);
        let args = json!({"from": from, "still": name, "script": script});
        let answer = game.game.call(context, "critic", args)?.value;
        keep(&built.root, &from, &name)?;
        std::fs::write(&file, answer["text"].as_str().unwrap_or_default()).map_err(|e| Problem::file(&file, &e))?;
        lines.push(format!("wrote {FILE} from {name}. Read it, and change the numbers to what you want"));
    }
    let sheet = match &sheet {
        Some(file) => sheets::place(&context.folder, &built.root, file)?.with_extension("png"),
        None => games::folder(&built.root, "critic")?.join("look.png"),
    };
    let mut look = game.game.call(context, "critic", json!({"look": true, "sheet": sheet}))?.value;
    drop(game);
    let text = look.as_object_mut().and_then(|all| all.shift_remove("text")).unwrap_or_default();
    lines.extend(text.as_str().unwrap_or_default().lines().map(str::to_owned));
    let good = look["good"] == true;
    let what = if look["stills"][0].is_null() { "the game" } else { "the still and the game, to judge by eye" };
    let picture = format!("{what}: {}", pictures::named(&sheet));
    match lines.last_mut().filter(|_| good) {
        // Whoever has nothing to do reads one line.
        Some(line) => *line += &format!(". {picture}"),
        None => lines.push(format!("{picture}. {}", took(began))),
    }
    look["sheet"] = json!(sheet);
    context.pictures.push(sheet);
    kits::whole(context, lines, &look);
    if check && !good {
        Err(Problem::no("the look is not as it shall be").fix("correct what says FAIL"))
    } else {
        Ok(())
    }
}

/// The script as it is written down, so that it plays the same from the same start another time: the name of a file, if
/// that says all of it, or the steps. `own` are the options of the script, and `options` all with which the game starts.
fn said(context: &Context, root: &Path, words: &[Word], own: &[String], options: &[String]) -> Result<String> {
    let begins = |options: &[String]| {
        let all = options.iter().filter(|word| !["--headless", "--hold"].contains(&word.as_str()));
        all.map(|word| if word.contains(' ') { format!("{word:?}") } else { word.clone() }).collect::<Vec<_>>()
    };
    let (own, options, file) = (begins(own), begins(options), named(context, words));
    let is_recording = file.as_deref().is_some_and(is_recording);
    if let Some(name) = file.as_deref().and_then(|file| inside(root, file))
        && (is_recording || own == options)
    {
        return Ok(name);
    }
    if is_recording {
        let fix = "copy it into the folder `tests` of the game";
        return Err(Problem::usage(format!("{FILE} can only name a recording of the game")).fix(fix));
    }
    let mut lines = words::split(&crate::text(context, words)?, 1)?;
    lines.retain(|line| line.words[0].text != "start");
    let first = (!options.is_empty()).then(|| format!("start {}", options.join(" ")));
    Ok(first.into_iter().chain(lines.into_iter().map(|line| line.text)).collect::<Vec<_>>().join("; "))
}

/// What a still is called in the file. One from elsewhere is copied there.
fn kept(root: &Path, from: &Path) -> String {
    inside(root, from).unwrap_or_else(|| format!("{STILLS}/{}", from.file_name().unwrap_or_default().to_string_lossy()))
}

/// The path from the folder of the game, for a file that stays there and that players do not get.
fn inside(root: &Path, file: &Path) -> Option<String> {
    let (root, file) = (std::fs::canonicalize(root).ok()?, std::fs::canonicalize(file).ok()?);
    let own = file.strip_prefix(root).ok()?;
    let is_kept = !["assets", ".x", "target"].iter().any(|folder| own.starts_with(folder));
    is_kept.then(|| own.iter().map(|part| part.to_string_lossy()).collect::<Vec<_>>().join("/"))
}

fn keep(root: &Path, from: &Path, name: &str) -> Result<()> {
    let to = root.join(name);
    let bytes = std::fs::read(from).map_err(|e| Problem::file(from, &e))?;
    if to.is_file() {
        return match std::fs::read(&to) {
            Ok(old) if old == bytes => Ok(()),
            _ => Err(Problem::no(format!("{name} is another picture")).fix("give the new one another name")),
        };
    }
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder).map_err(|e| Problem::file(folder, &e))?;
    }
    std::fs::write(&to, bytes).map_err(|e| Problem::file(&to, &e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is written down plays the same again, from the same start.
    #[test]
    fn a_script_is_written_with_its_start() {
        let folder = tempfile::tempdir().unwrap();
        let game = folder.path().join("game");
        std::fs::create_dir_all(game.join("tests")).unwrap();
        let write = |file: &str, text: &str| std::fs::write(folder.path().join(file), text).unwrap();
        write("game/tests/a.play", "# Falls.\nstart --scene cave --seed 5\nact title/play click # Begin.\nstep 9\n");
        write("game/tests/b.play", "step 9\n");
        write("game/tests/c.replay", "{}");
        write("c.play", "start --scene cave\nstep 9\n");
        write("c.replay", "{}");
        // Called from the folder above the game, as with `-p`.
        let context = Context::new(folder.path().to_owned(), None, std::time::Duration::from_secs(60));
        let said = |words: &[&str], more: &[&str]| {
            let words: Vec<Word> = words.iter().map(|word| Word::from(*word)).collect();
            let mut own = Vec::new();
            played(&context, words.clone(), &mut own).unwrap();
            let more = ["--headless"].iter().chain(more).map(|word| (*word).to_owned());
            let options: Vec<String> = own.iter().cloned().chain(more).collect();
            super::said(&context, &game, &words, &own, &options)
        };
        let good = |words: &[&str], more: &[&str]| said(words, more).unwrap();
        assert_eq!(good(&["step", "60"], &[]), "step 60");
        assert_eq!(good(&["act title/play click", "step 60"], &[]), "act title/play click; step 60");
        assert_eq!(good(&["step 60\n"], &["--scene", "dunes"]), "start --scene dunes; step 60");
        assert_eq!(good(&["game/tests/a.play"], &[]), "tests/a.play");
        assert_eq!(good(&["game/tests/b.play"], &[]), "tests/b.play");
        assert_eq!(good(&["game/tests/c.replay"], &[]), "tests/c.replay");
        // A name alone would not say it.
        assert_eq!(good(&["game/tests/b.play"], &["--seed", "7"]), "start --seed 7; step 9");
        assert_eq!(
            good(&["game/tests/a.play"], &["--state", "a b"]),
            "start --scene cave --seed 5 --state \"a b\"; act title/play click; step 9"
        );
        // Nobody else has these files.
        assert_eq!(good(&["c.play"], &[]), "start --scene cave; step 9");
        assert!(said(&["c.replay"], &[]).unwrap_err().fix.contains("`tests`"));
    }

    /// Whoever copies the first line of a page must not get a mistake for it.
    #[test]
    fn the_scripts_that_the_docs_show_can_be_played() {
        let recipe = include_str!("../../../../docs/recipes/keep-the-look.md");
        let example = include_str!("../../../game/src/critic/lookdev.rs");
        let of = |text: &'static str, before: &str, end: &str| -> Vec<&str> {
            text.lines().filter_map(|line| Some(line.split_once(before)?.1.split_once(end)?.0)).collect()
        };
        let scripts = [of(recipe, "--from concept.png \"", "\""), of(example, "    script = \\\"", "\\\"")].concat();
        assert_eq!(scripts.len(), 2, "{scripts:?}");
        for script in scripts {
            crate::suite::read_script(script).unwrap();
        }
    }

    #[test]
    fn a_still_is_kept_once() {
        let folder = tempfile::tempdir().unwrap();
        let from = folder.path().join("a.png");
        std::fs::write(&from, "a").unwrap();
        let game = folder.path().join("game");
        std::fs::create_dir_all(game.join("art")).unwrap();
        let from = std::fs::canonicalize(from).unwrap();
        assert_eq!(kept(&game, &from), "stills/a.png");
        assert_eq!(kept(folder.path(), &from), "a.png", "it is there already");
        let keep = || keep(&game, &from, "stills/a.png");
        assert!(keep().is_ok() && keep().is_ok());
        std::fs::write(&from, "b").unwrap();
        assert!(keep().unwrap_err().fix.contains("another name"));
    }
}
