//! `agentengine`: make, run, inspect and test games. `agentengine help` explains everything.
mod again;
mod args;
mod check;
mod compare;
mod compile;
mod digest;
mod doctor;
mod games;
mod help;
mod launch;
mod mcp;
mod names;
mod new;
mod out;
mod play;
mod problem;
mod process;
mod show;
mod step;
mod suite;
mod words;

use args::{Args, duration};
use launch::Start;
use out::Context;
use problem::{Kind, Problem, Result, closest};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use step::Step;
use words::Word;

/// Every command that is not a step of a script.
const COMMANDS: &[&str] = &[
    "new", "run", "restart", "do", "try", "check", "test", "record", "replay", "compare", "list", "log", "quit",
    "doctor", "mcp", "help",
];

fn main() -> ExitCode {
    let words: Vec<Word> = std::env::args_os().skip(1).map(|word| word.to_string_lossy().as_ref().into()).collect();
    let mut json = false;
    let result = settings(words).and_then(|(mut context, command, args)| {
        json = context.json;
        if command == "mcp" {
            return mcp::serve(context);
        }
        execute(&mut context, &command, args)
    });
    let Err(problem) = result else { return ExitCode::SUCCESS };
    if json {
        Context::new(PathBuf::new(), None, out::PATIENCE)
            .say(&serde_json::json!({"error": problem.to_value()}).to_string());
    } else {
        // With `2>&1 | head` nobody reads this either.
        let _ = writeln!(std::io::stderr(), "{problem}");
    }
    ExitCode::from(problem.kind as u8)
}

/// Take the options that every command knows, and the name of the command.
fn settings(words: Vec<Word>) -> Result<(Context, String, Vec<Word>)> {
    let mut args = Args::new("", words);
    let here = std::env::current_dir().map_err(|e| Problem::usage(format!("there is no working folder: {e}")))?;
    let timeout = args.text("--timeout")?.map(|text| duration(&text)).transpose()?;
    let folder = args.text("-C")?.map_or_else(|| here.clone(), |folder| here.join(folder));
    if !folder.is_dir() {
        return Err(Problem::usage(format!("there is no folder {}", folder.display())));
    }
    let mut context = Context::new(folder, timeout, out::PATIENCE);
    context.json = args.flag("--json");
    let lines = args.number("--lines")?;
    context.most = if args.flag("--all") { usize::MAX } else { lines.unwrap_or(context.most) };
    context.game =
        args.text("--game")?.or_else(|| std::env::var("AGENTENGINE_GAME").ok().filter(|name| !name.is_empty()));
    let first = args.next();
    let mut rest = args.left();
    let command = match first {
        None => "help".to_owned(),
        // `agentengine "step 5; state"` can only be a script.
        Some(word) if word.text.contains([' ', ';', '\n']) => {
            rest.insert(0, word);
            "do".to_owned()
        }
        Some(word) => names::meant(&word.text).to_owned(),
    };
    // `quit --all` means the games, and not the lines.
    if command == "quit" && context.most == usize::MAX {
        rest.push("--all".into());
    }
    Ok((context, command, rest))
}

/// Do what one command says.
pub fn execute(context: &mut Context, command: &str, words: Vec<Word>) -> Result<()> {
    let mut args = Args::new(command, words);
    if args.flag("--help") || args.flag("-h") {
        return help(context, command);
    }
    match command {
        "help" | "--help" | "-h" => help(context, &args.next().map(|word| word.text).unwrap_or_default()),
        "--version" | "version" => {
            context.say(&format!("agentengine {} ({})", env!("CARGO_PKG_VERSION"), env!("AGENTENGINE_COMMIT")));
            Ok(())
        }
        "new" => {
            let (flat, _) = (args.flag("--flat"), args.flag("--space"));
            let engine = args.text("--engine")?;
            let name = args.need("a name")?.text;
            args.end()?;
            new::run(context, &name, flat, engine.as_deref())
        }
        "run" => {
            let start = Start::read(&mut args)?;
            let steps = script(context, args.rest()?)?;
            launch::run(context, &start, &steps)?;
            last(context, &steps)
        }
        "restart" => {
            let steps = script(context, args.rest()?)?;
            launch::restart(context, &steps)?;
            last(context, &steps)
        }
        "do" => {
            // Without quotes the options belong to the step.
            let steps = script(context, args.left())?;
            if steps.is_empty() {
                return Err(Problem::usage("`do` needs steps").fix("such as `agentengine do \"step 60; state\"`"));
            }
            play::run(&mut play::find(context)?, context, &steps)?;
            last(context, &steps)
        }
        "try" => {
            let diff = step::optional_path(&mut args, "--diff")?;
            let steps = script(context, args.left())?;
            play::attempt(&mut play::find(context)?, context, &steps, diff.as_deref())
        }
        "check" => {
            let types_only = args.flag("--types");
            let start = Start::read(&mut args)?;
            args.end()?;
            check::run(context, &start, types_only)
        }
        "test" => {
            let jobs = args.number("--jobs")?;
            let start = Start::read(&mut args)?;
            let filter = args.next().map(|word| word.text);
            args.end()?;
            suite::run(context, &start, filter.as_deref(), jobs)
        }
        "replay" => {
            let target = compile::target(&mut args)?;
            let file = context.folder.join(args.need("a recording")?.text);
            args.end()?;
            let built = compile::build(context, &target)?;
            let (same, said) = suite::recording(context, &built, &file)?;
            if same {
                context.answer(
                    vec![format!("the recording agrees: {said}")],
                    &serde_json::json!({"same": true, "said": said}),
                    "",
                );
                Ok(())
            } else {
                let fix = suite::accept(&file.strip_prefix(&context.folder).unwrap_or(&file).display().to_string());
                Err(Problem::no(format!("the recording does not agree: {said}")).fix(fix))
            }
        }
        "record" => record(context, args),
        "compare" => {
            let out = args.text("--out")?;
            let (a, b) = (args.need("two files")?.text, args.need("two files")?.text);
            args.end()?;
            compare::run(context, &a, &b, out.as_deref())
        }
        "list" => args.end().and_then(|()| doctor::list(context)),
        "doctor" => args.end().and_then(|()| doctor::doctor(context)),
        "quit" => {
            let all = args.flag("--all");
            args.end()?;
            launch::quit(context, all)
        }
        name if step::NAMES.contains(&name) => one(context, name, args.left()),
        name => Err(unknown(name)),
    }
}

/// A script can end with `quit`. After a step that failed the game stays, so that somebody can look at it.
fn last(context: &mut Context, steps: &[Step]) -> Result<()> {
    if steps.last().is_some_and(Step::quits) { launch::quit(context, false) } else { Ok(()) }
}

/// There is no such command. The whole list is in `help`, so the advice has only what is near.
fn unknown(name: &str) -> Problem {
    let known: Vec<&str> = COMMANDS.iter().chain(step::NAMES).copied().collect();
    let near = closest(name, &known);
    let advice = match names::otherwise(name) {
        Some(advice) => advice.to_owned(),
        None if near.starts_with("use one of") => format!(
            "`agentengine help` shows all. For a command of the game it is `send {name}`, for a verb of its own \
             `call {name}`"
        ),
        None => near,
    };
    Problem::usage(format!("there is no command `{name}`")).fix(advice)
}

/// A step as a command of its own.
fn one(context: &mut Context, name: &str, words: Vec<Word>) -> Result<()> {
    let text = [name].into_iter().chain(words.iter().map(|word| word.text.as_str())).collect::<Vec<_>>().join(" ");
    let action = step::action(name, words, 1)?;
    match play::find(context) {
        Ok(mut game) => play::run(&mut game, context, &[Step { line: 1, text, action }]),
        // Then its last words are what is left of the game.
        Err(problem) if matches!(action, step::Action::Log { .. }) && problem.kind == Kind::NoGame => {
            Err(games::epilogue(&context.folder, problem))
        }
        Err(problem) => Err(problem),
    }
}

/// `record FILE SCRIPT`, `record --again [FILE ..]`, or one of the steps `record start` and `record stop`.
fn record(context: &mut Context, mut args: Args) -> Result<()> {
    if args.flag("--again") {
        let target = compile::target(&mut args)?;
        let files: Vec<String> = args.rest()?.into_iter().map(|word| word.text).collect();
        return again::run(context, &target, &files);
    }
    let replace = args.flag("--replace");
    let mut words = args.rest()?;
    if words.first().is_some_and(|word| word.text == "start" || word.text == "stop") {
        words.extend(replace.then(|| "--replace".into()));
        return one(context, "record", words);
    }
    if words.len() < 2 {
        return Err(
            Problem::usage("`record` needs a file and a script, or start or stop").fix("see `agentengine help record`")
        );
    }
    let file = words.remove(0);
    let start = ["start".into(), file].into_iter().chain(replace.then(|| "--replace".into()));
    let start = step::action("record", start.collect(), 1)?;
    let stop = step::action("record", vec!["stop".into()], 1)?;
    let steps = script(context, words)?;
    let step = |text: &str, action| Step { line: 1, text: text.into(), action };
    let (start, stop) = (step("record start", start), step("record stop", stop));
    play::recorded(&mut play::find(context)?, context, start, &steps, stop)
}

/// The steps in some words: a script, the name of a file with one, or `-` for stdin.
pub fn script(context: &Context, words: Vec<Word>) -> Result<Vec<Step>> {
    let text = match &words[..] {
        [] => return Ok(Vec::new()),
        [one] if one.text == "-" => {
            std::io::read_to_string(std::io::stdin()).map_err(|e| Problem::usage(format!("stdin: {e}")))?
        }
        [one] if !one.text.contains([';', '\n']) && context.folder.join(&one.text).is_file() => {
            let file = context.folder.join(&one.text);
            std::fs::read_to_string(&file).map_err(|e| Problem::file(&file, &e))?
        }
        // `do step 60` lacks its quotes, and `do "step 60" shot` has one step in each word.
        words => {
            let apart = words.iter().any(|word| word.text.contains([' ', ';', '\n']));
            words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(if apart { "\n" } else { " " })
        }
    };
    let (options, steps) = suite::read_script(&text)?;
    if options.is_empty() {
        return Ok(steps);
    }
    Err(Problem::usage("`start` is only for files that `test` runs").fix("give these options to `run`"))
}

fn help(context: &mut Context, name: &str) -> Result<()> {
    if name.is_empty() || name == "help" {
        context.say(help::ALL);
        return Ok(());
    }
    let name = names::meant(name);
    if let Some(text) = help::about(name) {
        context.say(text);
        return Ok(());
    }
    // Small ones have only their line on the page.
    let lines: Vec<&str> =
        help::ALL.lines().filter(|line| line.split([' ', ',', '|']).any(|word| word == name)).collect();
    if lines.is_empty() {
        return Err(unknown(name));
    }
    context.say(&lines.join("\n"));
    Ok(())
}
