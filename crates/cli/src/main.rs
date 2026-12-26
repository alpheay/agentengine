//! `agentengine`: make, run, inspect and test games. `agentengine help` explains everything.
mod add;
mod again;
mod ahead;
mod args;
mod brief;
mod calls;
mod check;
mod clip;
mod closest;
mod compare;
mod compile;
mod critic;
mod digest;
mod doctor;
mod engine;
mod film;
mod first;
mod games;
mod help;
mod kept;
mod kit;
mod kits;
mod launch;
mod mcp;
mod names;
mod new;
mod out;
mod pictures;
mod play;
mod playtest;
mod problem;
mod process;
mod recipe;
mod recipes;
mod reel;
mod setup;
mod sheets;
mod show;
mod step;
mod suite;
mod told;
mod tune;
mod turn;
mod watch;
mod wish;
mod words;
mod worktree;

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
    "new", "run", "restart", "do", "try", "check", "critic", "test", "record", "replay", "compare", "playtest",
    "watch", "list", "log", "quit", "kits", "add", "recipes", "turn", "worktree", "doctor", "mcp", "help",
];

fn main() -> ExitCode {
    process::keep_pipes();
    let mut own = std::env::args_os().skip(1);
    if own.next().is_some_and(|word| word == calls::WORK) {
        return calls::work(own.next().unwrap_or_default().into());
    }
    let words: Vec<Word> = std::env::args_os().skip(1).map(|word| word.to_string_lossy().as_ref().into()).collect();
    let mut json = false;
    let result = settings(words).and_then(|(mut context, command, args)| {
        json = context.json;
        if command == "mcp" && args.is_empty() {
            return mcp::serve(context);
        }
        if command == "turn" {
            // Whatever the command answers is the answer.
            std::process::exit(turn::run(&context, args)?);
        }
        calls::execute(&mut context, &command, args)
    });
    let Err(problem) = result else { return ExitCode::SUCCESS };
    if problem.is_told() {
        // The answer is there already.
    } else if json {
        Context::new(PathBuf::new(), None, out::PATIENCE)
            .say(&serde_json::json!({"error": problem.to_value()}).to_string());
    } else {
        // With `2>&1 | head` nobody reads this either.
        let _ = writeln!(std::io::stderr(), "{problem}");
    }
    ExitCode::from(problem.kind as u8)
}

/// How many of the words are for this program. What follows `--`, or the name of a program after `turn`, belongs to that
/// one: `turn cargo fmt --all`.
fn own(words: &[Word]) -> usize {
    if let Some(dashes) = words.iter().position(|word| !word.quoted && word.text == "--") {
        return dashes;
    }
    let (mut at, mut turn) = (0, false);
    while let Some(word) = words.get(at) {
        match word.text.as_str() {
            "-C" | "--timeout" | "--lines" | "--game" => at += 2,
            option if option.starts_with('-') => at += 1,
            "turn" if !turn => (at, turn) = (at + 1, true),
            _ => break,
        }
    }
    if turn { at.min(words.len()) } else { words.len() }
}

/// Take the options that every command knows, and the name of the command.
fn settings(mut words: Vec<Word>) -> Result<(Context, String, Vec<Word>)> {
    let others = words.split_off(own(&words));
    let mut args = Args::new("", words);
    let here = std::env::current_dir().map_err(|e| Problem::usage(format!("there is no working folder: {e}")))?;
    let timeout = args.text("--timeout")?.map(|text| duration(&text)).transpose()?;
    let folder = args.text("-C")?.map_or_else(|| here.clone(), |folder| here.join(folder));
    if !folder.is_dir() {
        return Err(Problem::usage(format!("there is no folder {}", folder.display())));
    }
    let mut context = Context::new(folder, timeout, out::PATIENCE);
    context.waits = true;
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
    rest.extend(others);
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
            let (flat, space) = (args.flag("--flat"), args.flag("--space"));
            let flat = (flat || space).then_some(flat);
            let waits = args.flag("--no-build");
            let wish = new::Wish { flat, engine: args.text("--engine")?, start: args.text("--start")?, waits };
            let name = args.need("a name")?.text;
            args.end()?;
            new::run(context, &name, &wish)
        }
        "kits" => {
            let sheet = args.flag("--sheet");
            let mut words: Vec<String> = args.rest()?.into_iter().map(|word| word.text).collect();
            if !sheet {
                return kits::run(context, &words);
            }
            let file = words.pop_if(|word| word.to_lowercase().ends_with(".png"));
            kits::sheet(context, &words, file.as_deref())
        }
        "recipes" => {
            let words: Vec<String> = args.rest()?.into_iter().map(|word| word.text).collect();
            recipes::run(context, &words)
        }
        "add" => {
            let force = args.flag("--force");
            let names: Vec<String> = args.rest()?.into_iter().map(|word| word.text).collect();
            add::run(context, &names, force)
        }
        "run" => {
            let sheet = step::optional_path(&mut args, "--sheet")?;
            let start = Start::read(&mut args)?;
            let steps = script(context, args.rest()?)?;
            let game = launch::run(context, &start, &steps)?;
            if let Some(file) = sheet {
                play::sheet(context, &game.root, &file)?;
            }
            last(context, &steps, game)?;
            // It builds what is built most often.
            if start.build.is_empty() {
                ahead::begin(&context.folder);
            }
            Ok(())
        }
        "restart" => {
            let steps = script(context, args.rest()?)?;
            let game = launch::restart(context, &steps, false)?;
            last(context, &steps, game)
        }
        "do" => {
            let sheet = step::optional_path(&mut args, "--sheet")?;
            // Without quotes the other options belong to the step.
            let steps = script(context, args.left())?;
            if steps.is_empty() {
                return Err(Problem::usage("`do` needs steps").fix("such as `agentengine do \"step 60; state\"`"));
            }
            let mut game = play::find(context)?;
            let played = play::run(&mut game, context, &steps);
            if let Some(file) = sheet.filter(|_| played.is_ok() || !context.shots.is_empty()) {
                play::sheet(context, &game.root, &file)?;
            }
            played?;
            last(context, &steps, game)
        }
        "try" => {
            let diff = step::optional_path(&mut args, "--diff")?;
            let steps = script(context, args.left())?;
            play::attempt(&mut play::find(context)?, context, &steps, diff.as_deref())
        }
        // For `calls::begin`.
        "build" => {
            let built = compile::build(context, &compile::target(&mut args)?)?;
            context.answer(vec![format!("{} is built", built.name)], &serde_json::json!({"built": built.name}), "");
            Ok(())
        }
        "check" => {
            let types_only = args.flag("--types");
            let model = args.text("--model")?;
            let start = Start::read(&mut args)?;
            args.end()?;
            match model {
                Some(_) if types_only => Err(Problem::usage("`--types` and `--model` do not go together")),
                Some(name) => check::model(context, &start, &name),
                None => check::run(context, &start, types_only),
            }
        }
        "test" => {
            let jobs = args.number("--jobs")?;
            let start = Start::read(&mut args)?;
            let filter = args.next().map(|word| word.text);
            args.end()?;
            suite::run(context, &start, filter.as_deref(), jobs)
        }
        "critic" => critic::run(context, args),
        "replay" => {
            let target = compile::target(&mut args)?;
            let file = context.folder.join(args.need("a recording")?.text);
            args.end()?;
            let built = compile::build(context, &target)?;
            let told = suite::recording(context, &built, &file)?;
            let said = told.text;
            if told.agrees {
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
        "playtest" => playtest::run(context, &mut args),
        "watch" => watch::run(context, &mut args),
        "worktree" => {
            let (gone, branch) = (args.flag("--remove"), args.text("--branch")?);
            let name = args.need("a name")?.text;
            args.end()?;
            match branch {
                Some(_) if gone => Err(Problem::usage("`--remove` keeps the branch").fix("leave out `--branch`")),
                _ if gone => worktree::remove(context, &name),
                branch => worktree::make(context, &name, branch),
            }
        }
        "list" => args.end().and_then(|()| doctor::list(context)),
        "doctor" => args.end().and_then(|()| doctor::doctor(context)),
        "quit" => {
            let all = args.flag("--all");
            args.end()?;
            launch::quit(context, all)
        }
        "mcp" => {
            // Without a word more it has begun to serve already.
            let setup = args.flag("--setup");
            args.end()?;
            if setup { setup::run(context) } else { Err(Problem::usage("the server runs in a process of its own")) }
        }
        "tune" => tune::run(context, args.left()),
        name if step::NAMES.contains(&name) => {
            let words = args.left();
            if name == "sheet" && sheets::are_pictures(&words) {
                return sheets::run(context, words);
            }
            one(context, name, words)
        }
        name => Err(unknown(name)),
    }
}

/// A script can end with `quit`, which means the game that it has played, whoever else runs one here. After a step that
/// failed the game stays, so that somebody can look at it.
fn last(context: &mut Context, steps: &[Step], game: games::Game) -> Result<()> {
    if steps.last().is_some_and(Step::quits) { launch::finish(context, game) } else { Ok(()) }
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
        Ok(mut game) => {
            let asked = about(&action);
            let done = play::run(&mut game, context, &[Step { line: 1, text, action, most: None }]);
            // A game knows its own types and those that most games call, the source has all of them.
            match (done, asked) {
                (Err(problem), Some(name)) if problem.cause.contains("there is no type") => {
                    told::beside(context, &name)
                }
                (done, _) => done,
            }
        }
        // Then its last words are what is left of the game.
        Err(problem) if matches!(action, step::Action::Log { .. }) && problem.kind == Kind::NoGame => {
            Err(games::epilogue(&context.folder, problem))
        }
        // The source tells most of it. It is no answer to somebody who has several games.
        Err(problem) if problem.kind == Kind::NoGame && context.game.is_none() => match about(&action) {
            Some(name) if games::all(&context.folder).0.is_empty() => told::run(context, &name),
            _ => Err(problem),
        },
        Err(problem) => Err(problem),
    }
}

/// The name that a `describe` asks for.
fn about(action: &step::Action) -> Option<String> {
    match action {
        step::Action::Call { verb, args } if *verb == "describe" => args["about"].as_str().map(str::to_owned),
        _ => None,
    }
}

/// `record FILE SCRIPT`, `record --again [FILE ..]`, or one of the steps `record start` and `record stop`.
fn record(context: &mut Context, mut args: Args) -> Result<()> {
    if args.flag("--again") {
        let target = compile::target(&mut args)?;
        let files: Vec<String> = args.rest()?.into_iter().map(|word| word.text).collect();
        return again::run(context, &target, &files);
    }
    let (replace, won, scene) = (args.flag("--replace"), args.flag("--won"), args.text("--scene")?);
    let mut words = args.rest()?;
    if words.first().is_some_and(|word| word.text == "start" || word.text == "stop") {
        words.extend(replace.then(|| "--replace".into()));
        words.extend(won.then(|| "--won".into()));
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
    let stop = ["stop".into()].into_iter().chain(won.then(|| "--won".into()));
    let stop = step::action("record", stop.collect(), 1)?;
    let (options, steps) = with_options(context, words)?;
    let scene = scene.map(|name| step::action("scene", vec![name.as_str().into()], 1)).transpose()?;
    let step = |text: &str, action| Step { line: 1, text: text.into(), action, most: None };
    let (start, stop) = (step("record start", start), step("record stop", stop));
    let first = scene.map(|scene| step("scene", scene)).into_iter().chain([start]).collect::<Vec<_>>();
    if options.is_empty() {
        return play::recorded(&mut play::find(context)?, context, &first, &steps, stop);
    }
    // A script that says how its game starts gets such a game, as in `test`.
    let built = compile::build(context, &[])?;
    // Without a window it is held at its first tick.
    let options: Vec<String> =
        ["--headless".into()].into_iter().chain(options.into_iter().map(|word| word.text)).collect();
    let mut game = launch::aside(context, &built, &options, Some(&steps))?;
    // The recording belongs to the project and not to the folder of this game, which is removed.
    game.game.root = built.root.clone();
    play::recorded(&mut game.game, context, &first, &steps, stop)
}

/// The steps in some words: a script, the name of a file with one, or `-` for stdin.
pub fn script(context: &Context, words: Vec<Word>) -> Result<Vec<Step>> {
    let (options, steps) = with_options(context, words)?;
    if options.is_empty() {
        return Ok(steps);
    }
    Err(Problem::usage("`start` is only for files that `test` runs, and for `record`")
        .fix("give these options to `run`"))
}

/// The same, and what its line `start` says of the game.
fn with_options(context: &Context, words: Vec<Word>) -> Result<(Vec<Word>, Vec<Step>)> {
    suite::read_script(&text(context, &words)?)
}

fn text(context: &Context, words: &[Word]) -> Result<String> {
    Ok(match words {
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
    })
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
