//! `critic --look`: measures how the game looks against `assets/lookdev.toml`, and writes a first one from a picture.
use super::{How, can_see, perform, placed, played, silent};
use crate::args::Args;
use crate::compile::{self, took};
use crate::launch::{self, Start};
use crate::out::Context;
use crate::problem::{Kind, Problem, Result};
use crate::words::Word;
use crate::{calls, games, kits, pictures, play, sheets};
use serde_json::json;
use std::path::Path;
use std::time::Instant;

pub const FILE: &str = "assets/lookdev.toml";
/// A picture from elsewhere is kept here, so that it is there on every computer and players do not get it.
const STILLS: &str = "stills";

pub fn run(context: &mut Context, mut args: Args, began: Instant) -> Result<()> {
    let (from, sheet, check) = (args.text("--from")?, args.text("--sheet")?, args.flag("--check"));
    let mut start = Start::read(&mut args)?;
    let words = args.rest()?;
    let from = from.map(|from| sheets::find(&context.folder, &from));
    if let Some(from) = from.as_ref().filter(|from| !from.is_file()) {
        let fix = "give a .png or a .jpg that shows how the game shall look";
        return Err(Problem::usage(format!("there is no picture {}", from.display())).fix(fix));
    }
    let script = said(&words);
    // The file can have a script of its own, and only the game reads it.
    let words = if words.is_empty() { vec!["step 60\n".into()] } else { words };
    let mut how = played(context, words, &mut start.args)?;
    can_see(&start.args)?;
    placed(context, &mut start.args, &how);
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
    calls::tell(|| "the game is looked at".into());
    let mut game = launch::aside(context, &built, &start.args, None)?;
    if from.is_none() {
        let limits = game.game.call(context, "critic", json!({"limits": true}))?.value;
        let faults = play::listed(&limits["errors"]);
        if !faults.is_empty() {
            let value = json!({"faults": faults.iter().map(Problem::to_value).collect::<Vec<_>>()});
            context.answer(faults.iter().map(ToString::to_string).collect(), &value, "`--all` shows all");
            let cause = format!("{} in {FILE}", compile::many(faults.len(), "mistake"));
            return Err(Problem::no(cause).fix("`agentengine describe lookdev` shows how it is written"));
        }
        if let Some(own) = limits["script"].as_str().filter(|_| script.is_empty()) {
            let own = played(context, vec![own.into()], &mut Vec::new());
            how = own.map_err(|e| Problem { cause: format!("`script` in {FILE}: {}", e.cause), ..e })?;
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

/// The words of a script as one line, to write them into the file.
fn said(words: &[Word]) -> String {
    let apart = words.iter().any(|word| word.text.contains([' ', ';', '\n']));
    words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(if apart { "; " } else { " " })
}

/// What a still is called in the file: its path from the folder of the game. One from elsewhere is copied there.
fn kept(root: &Path, from: &Path) -> String {
    let own = std::fs::canonicalize(root).ok().and_then(|root| from.strip_prefix(root).map(Path::to_owned).ok());
    let own = own.filter(|own| !["assets", ".x", "target"].iter().any(|folder| own.starts_with(folder)));
    let own = own.unwrap_or_else(|| Path::new(STILLS).join(from.file_name().unwrap_or_default()));
    own.iter().map(|part| part.to_string_lossy()).collect::<Vec<_>>().join("/")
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

    #[test]
    fn a_script_is_written_as_one_line() {
        let said = |words: &[&str]| said(&words.iter().map(|word| Word::from(*word)).collect::<Vec<_>>());
        assert_eq!(said(&["step", "60"]), "step 60");
        assert_eq!(said(&["click Play", "step 60"]), "click Play; step 60");
        assert_eq!(said(&["click Play; step 60"]), "click Play; step 60");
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
