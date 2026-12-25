//! `tune`: a person tries out values in the window, and an agent reads what came of it.
use crate::launch::{self, Start};
use crate::out::Context;
use crate::problem::{Kind, Problem, Result};
use crate::step::{self, Action, Step};
use crate::words::Word;
use crate::{play, show};
use serde_json::Value;

/// Where the game writes what has changed. It is there also when the game is gone.
const CHANGES: &str = ".x/tune/changes.json";

/// As a command of its own `tune` is for a person, who needs a window. In a script it only opens the panel.
pub fn run(context: &mut Context, words: Vec<Word>) -> Result<()> {
    let text = ["tune"].into_iter().chain(words.iter().map(|word| word.text.as_str())).collect::<Vec<_>>().join(" ");
    let action = step::action("tune", words, 1)?;
    let Action::Call { args, .. } = &action else { return Ok(()) };
    let (opens, tells) = (args["do"] == "open", args["do"] == "changes");
    let script = [Step { line: 1, text, action, most: None }];
    match play::find(context) {
        Ok(game) if opens && game.record.as_ref().is_some_and(|record| !record.window) => {
            launch::restart(context, &script, true).map(drop)
        }
        Ok(mut game) => play::run(&mut game, context, &script),
        Err(problem) if problem.kind == Kind::NoGame && opens => {
            launch::run(context, &Start::for_a_person(), &script).map(drop)
        }
        Err(problem) if problem.kind == Kind::NoGame && tells => last_time(context, problem),
        Err(problem) => Err(problem),
    }
}

/// What was changed before the game ended.
fn last_time(context: &mut Context, problem: Problem) -> Result<()> {
    let text = context.folder.ancestors().find_map(|folder| std::fs::read_to_string(folder.join(CHANGES)).ok());
    let changes: Option<Value> = text.and_then(|text| serde_json::from_str(&text).ok());
    let Some(changes) = changes else { return Err(problem) };
    let mut lines = vec!["no game runs; this is from the last one:".to_owned()];
    lines.extend(show::changes(&changes));
    context.answer(lines, &changes, "`--all`");
    Ok(())
}
