//! What the steps of a script mean. The same words are commands of the program.
use crate::args::{Args, duration};
use crate::names;
use crate::problem::{Problem, Result, closest};
use crate::words::{self, Line, Word};
use agentengine_remote::Compare;
use serde_json::{Map, Value, json};
use std::time::Duration;

/// How many ticks `until` waits when nobody says it: a minute of the game.
const PATIENCE: u64 = 3600;
/// How often `while` goes round when nobody says it.
const ROUNDS: u64 = 1000;
/// After a mistake in one of several lines.
const NOTHING: &str = ". Nothing of the script has run";
/// So many rows a table over time has when nobody says how often to look.
const ROWS: u64 = 20;

/// Every step, for the advice after a typing mistake.
pub const NAMES: &[&str] = &[
    "step",
    "until",
    "state",
    "set",
    "send",
    "expect",
    "let",
    "repeat",
    "if",
    "while",
    "shot",
    "passes",
    "sheet",
    "film",
    "back",
    "bot",
    "motion",
    "trace",
    "press",
    "hold",
    "release",
    "axis",
    "click",
    "type",
    "input",
    "act",
    "ui",
    "inspect",
    "controls",
    "player",
    "tune",
    "scene",
    "scenes",
    "scenario",
    "scenarios",
    "reload",
    "save",
    "load",
    "record",
    "log",
    "describe",
    "hash",
    "stats",
    "pause",
    "resume",
    "wait",
    "call",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// The line in the script.
    pub line: usize,
    pub text: String,
    pub action: Action,
    /// So many lines of its answer are shown, if it says so itself.
    pub most: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// End the game after the script.
    Quit,
    Step {
        count: u64,
        watch: Watch,
        diff: Option<String>,
    },
    Until {
        path: String,
        compare: Compare,
        value: String,
        /// If one of them comes first it was in vain.
        unless: Vec<Condition>,
        max: u64,
        watch: Watch,
    },
    State {
        paths: Vec<String>,
        depth: Option<u64>,
        /// Also what has its default.
        full: bool,
    },
    Set {
        path: String,
        text: Word,
    },
    /// `count` is for how many ticks it is sent again before each.
    Send {
        command: Value,
        count: Option<u64>,
    },
    Expect {
        path: String,
        compare: Compare,
        value: String,
        within: Option<f64>,
    },
    Let {
        name: String,
        path: String,
    },
    Repeat {
        count: u64,
        steps: Vec<Step>,
    },
    If {
        wanted: Condition,
        then: Vec<Step>,
        other: Vec<Step>,
    },
    /// At most `max` rounds.
    While {
        wanted: Condition,
        max: u64,
        steps: Vec<Step>,
    },
    Shot {
        file: Option<String>,
        size: Value,
        view: Value,
        overlays: Vec<String>,
        /// Which part of it, how large and how finely: `around`, `crop`, `zoom` and `fine`.
        part: Map<String, Value>,
        /// What it is made of, instead of the picture itself.
        passes: Vec<String>,
    },
    /// Bring the game back to where it was so many ticks ago.
    Back {
        ticks: u64,
    },
    /// Let a bot play for so many ticks, as `Game::playtest` says it.
    Bot {
        count: u64,
        skill: Option<String>,
        seed: Option<u64>,
    },
    /// Show what happens while these steps run, as one strip of pictures. With `last` in the wish there are none, and it
    /// is about what has happened already.
    Film {
        steps: Vec<Step>,
        file: Option<String>,
        wish: Value,
    },
    Sheet {
        file: Option<String>,
        views: Vec<String>,
        overlays: Vec<String>,
        part: Map<String, Value>,
        passes: Vec<String>,
    },
    /// Watch how everything moves while these steps run.
    Motion {
        steps: Vec<Step>,
        /// Also as a picture, empty for one without a name.
        plot: Option<String>,
        rate: Option<u64>,
        /// Fail when something is bad.
        check: bool,
    },
    /// Tell what came of each input of these steps, or of what has happened already.
    Trace {
        steps: Vec<Step>,
        /// `ticks` or `last`. Then there are no steps.
        past: Value,
    },
    /// Hold a key for some ticks.
    Press {
        name: String,
        count: u64,
    },
    Click {
        x: f64,
        y: f64,
        button: String,
    },
    Save {
        name: String,
    },
    Load {
        name: String,
    },
    Record {
        start: bool,
        file: Option<String>,
        replace: bool,
        /// Only a game that is won is kept.
        won: bool,
    },
    Log {
        since: Option<u64>,
        level: Option<String>,
    },
    Wait(Duration),
    Reload,
    Stats {
        /// How many to draw for it, if somebody has said it.
        pictures: Option<u64>,
        size: Value,
    },
    /// The game or the engine answers, and nothing here has to know more.
    Call {
        verb: String,
        args: Value,
    },
}

/// What to look at while time passes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Watch {
    pub paths: Vec<String>,
    pub every: Option<u64>,
}

impl Watch {
    fn read(args: &mut Args) -> Result<Self> {
        let paths = args.list("--watch")?.into_iter().map(path).collect::<Result<_>>()?;
        let watch = Self { paths, every: args.number("--every")? };
        if watch.every.is_some() && watch.paths.is_empty() {
            return Err(Problem::usage("`--every` needs a `--watch PATH`"));
        }
        Ok(watch)
    }
    /// How many ticks lie between two looks.
    pub fn stride(&self, count: u64) -> u64 {
        self.every.unwrap_or(count.div_ceil(ROWS)).max(1)
    }
}

pub fn script(text: &str, first: usize) -> Result<Vec<Step>> {
    all(words::split(text, first)?)
}

pub fn all(lines: Vec<Line>) -> Result<Vec<Step>> {
    let alone = lines.len() < 2;
    let steps: Result<Vec<Step>> = lines.into_iter().map(read).collect();
    let steps = steps.map_err(|mut problem| {
        // Or somebody looks at an old picture and takes it for the new one.
        if !alone && !problem.cause.ends_with(NOTHING) {
            problem.cause += NOTHING;
        }
        problem
    })?;
    match steps.iter().rev().skip(1).find(|step| step.quits()) {
        Some(step) => Err(Problem {
            place: format!("line {}, `{}`", step.line, step.text),
            ..Problem::usage("the game has ended, and steps follow").fix("put `quit` last")
        }),
        None => Ok(steps),
    }
}

impl Step {
    pub fn quits(&self) -> bool {
        matches!(self.action, Action::Quit)
    }
}

/// Whether one of the steps takes a picture, or measures how long one takes.
pub fn draw(steps: &[Step]) -> bool {
    steps.iter().any(|step| match &step.action {
        Action::Shot { .. } | Action::Sheet { .. } | Action::Film { .. } => true,
        Action::Motion { .. } | Action::Stats { .. } => true,
        Action::Call { verb, .. } => {
            ["critic", "film", "motion", "pace", "particles", "passes", "sheet", "shot"].contains(&verb.as_str())
        }
        Action::Repeat { steps, .. } | Action::While { steps, .. } | Action::Trace { steps, .. } => draw(steps),
        Action::If { then, other, .. } => draw(then) || draw(other),
        _ => false,
    })
}

/// The meaning of one line. All of a script is read before the first step runs.
pub fn read(line: Line) -> Result<Step> {
    let mut own = line.words;
    let most = most(&mut own)
        .map_err(|problem| Problem { place: format!("line {}, `{}`", line.number, line.text), ..problem })?;
    let mut words = own.into_iter();
    let name = words.next().map(|word| word.text).unwrap_or_default();
    let action = action(&name, words.collect(), line.number);
    let action = action.map_err(|problem| Problem {
        place: if problem.place.is_empty() { format!("line {}, `{}`", line.number, line.text) } else { problem.place },
        ..problem
    })?;
    Ok(Step { line: line.number, text: line.text, action, most })
}

/// `--lines N` and `--all` of one step. Those of the whole command are taken before.
fn most(words: &mut Vec<Word>) -> Result<Option<usize>> {
    let mut args = Args::new("step", std::mem::take(words));
    let lines = args.number("--lines")?;
    let most = if args.flag("--all") { Some(usize::MAX) } else { lines };
    *words = args.left();
    Ok(most)
}

pub fn action(name: &str, words: Vec<Word>, line: usize) -> Result<Action> {
    let (typed, name) = (name, names::meant(name));
    let mut args = Args::new(name, words);
    let args = &mut args;
    let plain = |verb: &str, args: Value| Action::Call { verb: verb.to_owned(), args };
    let action = match name {
        "step" => {
            let (watch, diff) = (Watch::read(args)?, optional_path(args, "--diff")?);
            Action::Step { count: args.count("a number of ticks")?.unwrap_or(1), watch, diff }
        }
        "until" => {
            let (max, watch) = (args.number("--max")?, Watch::read(args)?);
            let mut unless = Vec::new();
            while let Some(words) = args.words("--unless")? {
                let mut own = Args::new(name, words);
                unless.push(condition(&mut own)?);
                own.end()?;
            }
            let (path, compare, value) = condition(args)?;
            // `max 60` without the dashes is what many would write.
            let max = match (max, args.maybe()?) {
                (None, Some(word)) if word.text == "max" => args.count("max")?,
                (max, None) => max,
                (_, Some(word)) => return Err(args.wrong(format!("`until` does not know `{}`", word.text))),
            };
            Action::Until { path, compare, value, unless, max: max.unwrap_or(PATIENCE), watch }
        }
        "state" => {
            let depth = args.number("--depth")?;
            // Whoever wants to see the defaults guesses one of them.
            let full = args.flag("--full") | args.flag("--defaults");
            let paths: Vec<String> = args.rest()?.into_iter().map(|word| path(word.text)).collect::<Result<_>>()?;
            // All of a state is long, so without a path only its outline is shown.
            let depth = if paths.is_empty() { depth.or(Some(2)) } else { depth };
            Action::State { paths: if paths.is_empty() { vec![String::new()] } else { paths }, depth, full }
        }
        "set" => {
            let path = args.need("a path and a value")?.text;
            let mut value = args.rest()?;
            // Whoever writes `expect a == 1` also writes `set a = 1`.
            if value.first().is_some_and(|word| !word.quoted && word.text == "=") && value.len() > 1 {
                value.remove(0);
            }
            if value.is_empty() || !value[0].quoted && value[0].text == "=" {
                return Err(args.wrong("`set` needs a value".into()));
            }
            Action::Set { path, text: together(&value) }
        }
        "send" => {
            let count = args.number("--for")?;
            Action::Send { command: command(args.rest()?)?, count }
        }
        "expect" => {
            let within = args.number("--within")?;
            let (path, compare, value) = condition(args)?;
            if within.is_some() && compare != Compare::Equal {
                return Err(args.wrong("`--within` needs `==`".into()));
            }
            Action::Expect { path, compare, value, within }
        }
        "let" => {
            let name = args.need("a name and a path")?.text;
            let name = name.trim_start_matches('$').to_owned();
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err(args.wrong(format!("`{name}` cannot be a name")).fix("use letters, digits and _"));
            }
            let path = args.need("a path after the name")?.text;
            // `let x = path` is what many would write.
            let path = self::path(if path == "=" { args.need("a path after the name")?.text } else { path })?;
            Action::Let { name, path }
        }
        "repeat" => {
            let count = args.count("how often")?.ok_or_else(|| args.wrong("`repeat` needs a number".into()))?;
            Action::Repeat { count, steps: block(name, args, line)? }
        }
        "if" => {
            let (wanted, then) = (condition(args)?, block(name, args, line)?);
            let other = match args.maybe()? {
                None => Vec::new(),
                Some(word) if word.text != "else" => {
                    return Err(args.wrong(format!("`if` does not know what to do with `{}`", word.text)));
                }
                _ => match args.maybe()? {
                    Some(word) if word.text == "if" => {
                        let words = args.rest()?;
                        let text = words.iter().fold("if".to_owned(), |text, word| text + " " + &word.text);
                        vec![Step { line, text, action: action("if", words, line)?, most: None }]
                    }
                    Some(word) => {
                        args.put(word.text);
                        block(name, args, line)?
                    }
                    None => return Err(args.wrong("`else` needs steps in { }".into())),
                },
            };
            Action::If { wanted, then, other }
        }
        "else" => {
            let fix = "it stands on the line of the `}`: `if PATH { STEPS } else { STEPS }`";
            return Err(args.wrong("there is no `if` before this `else`".into()).fix(fix));
        }
        "while" => {
            let max = args.number("--max")?;
            Action::While { wanted: condition(args)?, max: max.unwrap_or(ROUNDS), steps: block(name, args, line)? }
        }
        "motion" => {
            let (plot, rate) = (optional_path(args, "--plot")?, args.number("--rate")?);
            let check = args.flag("--check");
            // As a command of its own it has a script in quotes.
            let text = joined(args)?.ok_or_else(|| {
                args.wrong("`motion` needs steps to play".into()).fix("such as `motion { hold right; step 60 }`")
            })?;
            let steps = block_of(args, inside(&text.text).unwrap_or(&text.text), line)?;
            Action::Motion { steps, plot, rate, check }
        }
        "trace" => {
            let past = crate::wish::past(args)?;
            let text = joined(args)?;
            if let (Some(text), false) = (&text, past.is_null()) {
                let cause =
                    format!("this is about what has happened already, so it has no use for `{}`", text.text.trim());
                return Err(args.wrong(cause).fix("`trace { STEPS }` plays steps and tells what came of them"));
            }
            let steps = match text {
                Some(text) => block_of(args, inside(&text.text).unwrap_or(&text.text), line)?,
                None if past.is_null() => {
                    let problem = args.wrong("`trace` needs steps to play, or `--ticks`".into());
                    return Err(problem.fix(
                        "such as `trace { press jump; step 30 }`, or `trace --ticks 120..180` for what has just happened",
                    ));
                }
                None => Vec::new(),
            };
            if crate::wish::is_in(&steps, &|action| matches!(action, Action::Trace { .. })) {
                return Err(args.wrong("a trace cannot be in another one".into()));
            }
            Action::Trace { steps, past }
        }
        "shot" | "passes" => {
            let passes = if name == "passes" { vec!["all".to_owned()] } else { passes(args)? };
            // `--size` of a camera that has to find its place is a word, and that of the picture two numbers.
            let (overlays, view, size) = (overlays(args)?, view(args)?, args.text("--size")?);
            let part = crate::wish::part(args)?;
            Action::Shot {
                file: args.maybe()?.map(|word| word.text),
                size: size.map_or(Ok(Value::Null), |s| side(&s))?,
                view,
                overlays,
                part,
                passes,
            }
        }
        "film" => {
            let (overlays, view) = (overlays(args)?, view(args)?);
            let mut wish = crate::wish::film(args, view, overlays)?;
            let last = wish["last"].is_u64();
            let (text, file, clip) = crate::wish::script(args, last)?;
            if let Some(clip) = clip {
                wish["clip"] = clip.into();
            }
            let steps = if last { Vec::new() } else { block_of(args, inside(&text).unwrap_or(&text), line)? };
            wish["ticks"] = crate::wish::ticks(&steps).into();
            if crate::wish::is_in(&steps, &|action| matches!(action, Action::Film { .. })) {
                return Err(args.wrong("a film cannot be taken in another one".into()));
            }
            Action::Film { steps, file, wish }
        }
        "back" => {
            let time = args.need("a time, such as `5s`, or a number of ticks")?.text;
            Action::Back { ticks: crate::wish::time(args, &time)? }
        }
        "bot" => {
            let (skill, seed) = (args.text("--skill")?, args.number("--seed")?);
            let time = args.need("a time, such as `10s`, or a number of ticks")?.text;
            Action::Bot { count: crate::wish::time(args, &time)?, skill, seed }
        }
        "sheet" => {
            let (overlays, part, passes) = (overlays(args)?, crate::wish::part(args)?, passes(args)?);
            // As for pictures that exist.
            let out = args.text("--out")?;
            let views = args.need("names of views, such as `front,top`")?.text;
            if crate::wish::is_picture(&views) {
                let problem =
                    args.wrong(format!("`{views}` is no view but a file, and a script only makes new pictures"));
                return Err(
                    problem.fix(format!("a command of its own puts them on one: `agentengine sheet {views} ..`"))
                );
            }
            let views = views.split(',').map(|view| view.trim().to_owned()).collect();
            let file = if out.is_some() { out } else { args.maybe()?.map(|word| word.text) };
            Action::Sheet { views, overlays, part, passes, file }
        }
        "press" => {
            let count = args.number("--for")?.unwrap_or(1);
            Action::Press { name: key(args)?, count }
        }
        "hold" | "release" => plain(name, json!({"name": key(args)?})),
        "axis" => {
            let mut words = args.rest()?;
            let last = words.last().map(|word| word.text.clone()).unwrap_or_default();
            // The stick of a pad has a name of several words, as for `press`: `axis pad left x 1`.
            let value = last.parse::<f64>().ok().filter(|_| words.len() > 1);
            if value.is_some() {
                words.pop();
            } else if words.len() > 1 && words[0].text != "pad" {
                return Err(args.wrong(format!("`{last}` is no number from -1 to 1")));
            }
            if words.is_empty() {
                return Err(args.wrong("it needs the name of an axis and a number from -1 to 1".into()));
            }
            plain(name, json!({"name": together(&words).text, "value": value}))
        }
        "click" => {
            let button = args.text("--button")?.unwrap_or_else(|| "left".into());
            let mut side = || {
                args.need("two numbers, the pixels from the left and the top")?
                    .text
                    .parse::<f64>()
                    .map_err(|_| Problem::usage("`click` needs two numbers"))
            };
            Action::Click { x: side()?, y: side()?, button }
        }
        "type" => plain("input", json!({"kind": "text", "text": args.need("a text")?.text})),
        "input" => plain("input", input(args)?),
        "act" => {
            let (path, act) =
                (args.need("a widget and an action")?.text, args.need("an action, such as `click`")?.text);
            let value = joined(args)?.map(|word| words::json(&word)).transpose()?;
            plain("act", json!({"path": path, "act": act, "value": value}))
        }
        "ui" => plain(name, args.maybe()?.map_or(Value::Null, |word| json!({"path": word.text}))),
        "inspect" => {
            let at = args.text("--at")?.map(|text| side(&text)).transpose()?;
            plain(name, json!({"view": view(args)?, "at": at}))
        }
        "controls" | "scenes" | "scenarios" | "hash" | "pause" | "resume" => plain(name, Value::Null),
        "player" => match args.maybe()? {
            None => plain(name, Value::Null),
            Some(path) => {
                let value = joined(args)?.ok_or_else(|| {
                    args.wrong(format!("`player {}` needs a value", path.text)).fix("`player` alone shows all of it")
                })?;
                plain(name, json!({"path": path.text, "value": words::json(&value)?}))
            }
        },
        "tune" => plain(name, tune(args)?),
        "describe" => {
            // `describe Step sound` is one part of it.
            let words = [args.maybe()?, args.maybe()?];
            plain(
                name,
                json!({"about": words.into_iter().flatten().map(|word| word.text).collect::<Vec<_>>().join(".")}),
            )
        }
        "scene" | "scenario" => plain(name, json!({"name": args.need("a name")?.text})),
        "reload" => Action::Reload,
        "quit" => Action::Quit,
        "stats" => {
            let size = args.text("--size")?.map_or(Ok(Value::Null), |size| side(&size))?;
            Action::Stats { pictures: args.count("a number of pictures")?.map(|count| count.min(1000)), size }
        }
        "save" | "load" => {
            let file = args.maybe()?.map_or_else(|| "quick".into(), |word| word.text);
            if name == "save" { Action::Save { name: file } } else { Action::Load { name: file } }
        }
        "record" => {
            let (replace, won) = (args.flag("--replace"), args.flag("--won"));
            let start = match args.need("start or stop")?.text.as_str() {
                "start" => true,
                "stop" => false,
                other => return Err(args.wrong(format!("`record` needs start or stop, not `{other}`"))),
            };
            if won && start {
                return Err(args.wrong("`--won` belongs to `record stop`, when it is known".into()));
            }
            Action::Record { start, file: args.maybe()?.map(|word| word.text), replace, won }
        }
        "log" => Action::Log { since: args.number("--since")?, level: args.text("--level")? },
        "wait" => Action::Wait(duration(&args.need("a time, such as 0.5s")?.text)?),
        "call" => {
            let verb = args.need("a verb of the game")?.text;
            let words = args.rest()?;
            let given = match pairs(&words)? {
                Some(given) => given,
                None => words::json(&together(&words))?,
            };
            if !given.is_object() {
                let cause =
                    format!("the arguments of `call` are `name=x` or an object such as {{name: x}}, not {given}");
                return Err(args.wrong(cause));
            }
            Action::Call { verb, args: given }
        }
        _ => {
            let near = closest(name, NAMES);
            let fix = match names::otherwise(name) {
                _ if crate::COMMANDS.contains(&name) => {
                    format!("`agentengine {name}` is a command of its own and does not go into a script")
                }
                Some(advice) => advice.to_owned(),
                None if near.starts_with("use one of") => format!(
                    "`agentengine help` has all. For a command of the game it is `send {name}`, for a verb of its own \
                     `call {name} {{...}}`"
                ),
                None => near,
            };
            return Err(Problem::usage(format!("there is no step `{typed}`")).fix(fix));
        }
    };
    args.end()?;
    Ok(action)
}

/// `tune` alone and with a path opens the panel, and with a value it changes one. The options do the rest.
fn tune(args: &mut Args) -> Result<Value> {
    let every = match (args.flag("--every"), args.flag("--only")) {
        (true, true) => return Err(args.wrong("`--every` and `--only` exclude each other".into())),
        (false, false) => Value::Null,
        (every, _) => every.into(),
    };
    let mut asked = Vec::new();
    for option in ["--list", "--changes", "--save", "--undo", "--redo", "--compare", "--close", "--forget"] {
        asked.extend(args.flag(option).then_some(option));
    }
    if let [one, other, ..] = asked[..] {
        return Err(args.wrong(format!("`{one}` and `{other}` do not go together")));
    }
    let path = args.maybe()?.map(|word| word.text);
    let value = joined(args)?;
    let what = match (asked.first(), &path, &value) {
        (Some(option), Some(_), None) if ["--list", "--undo"].contains(option) => &option[2..],
        (Some(option), None, None) => &option[2..],
        (Some(option), ..) => {
            let word = value.or(path.map(|path| path.as_str().into())).map(|word| word.text).unwrap_or_default();
            return Err(args.wrong(format!("`tune {option}` does not know what to do with `{word}`")));
        }
        (None, Some(_), Some(_)) => "set",
        (None, Some(_), None) if !every.is_null() => "choose",
        (None, ..) => "open",
    };
    // A colour such as #ffaa00 is a text without quotes.
    let value = value.map(|word| words::json(&word).unwrap_or(word.text.into()));
    Ok(json!({"do": what, "path": path, "value": value, "every": every}))
}

/// From where a picture is taken.
fn view(args: &mut Args) -> Result<Value> {
    let (view, eye, target) = (args.word("--view")?, args.text("--eye")?, args.text("--target")?);
    match (view, eye, framing(args)?) {
        (Some(view), None, None) => words::json(&view),
        (None, Some(eye), None) => {
            Ok(json!({"eye": point(&eye)?, "target": point(target.as_deref().unwrap_or("0,0,0"))?}))
        }
        (None, None, framing) => Ok(framing.unwrap_or_default()),
        _ => Err(args.wrong("only one of `--view`, `--eye` and `--frame` can say from where".into())),
    }
}
/// How much of somebody `--frame` shows.
pub const SIZES: [&str; 4] = ["close", "medium", "full", "wide"];
/// `--frame hero --size medium --thirds left --lens 35`: the game looks for a place.
fn framing(args: &mut Args) -> Result<Option<Value>> {
    let frame = args.text("--frame")?;
    let (size, thirds) = (args.one_of("--size", &SIZES), args.text("--thirds")?);
    let lens = args.number::<f64>("--lens")?;
    let Some(frame) = frame else {
        let alone = [("--size", size.is_some()), ("--thirds", thirds.is_some()), ("--lens", lens.is_some())];
        let Some((name, _)) = alone.into_iter().find(|(_, given)| *given) else { return Ok(None) };
        let problem = args.wrong(format!("`{name}` tells how to show somebody, and nobody is named"));
        return Err(problem.fix("write `--frame hero --size medium --thirds left --lens 50`"));
    };
    let mut framing = json!({"frame": frame});
    let given = [("size", size.map(Value::from)), ("thirds", thirds.map(Value::from)), ("lens", lens.map(Value::from))];
    given.into_iter().filter_map(|(name, value)| Some((name, value?))).for_each(|(name, value)| framing[name] = value);
    Ok(Some(framing))
}
fn overlays(args: &mut Args) -> Result<Vec<String>> {
    Ok([args.list("--overlay")?, args.list("--overlays")?].concat())
}

fn passes(args: &mut Args) -> Result<Vec<String>> {
    Ok([args.list("--pass")?, args.list("--passes")?].concat())
}

/// What stands in `{ }`.
fn inside(block: &str) -> Option<&str> {
    block.trim().strip_prefix('{').and_then(|block| block.strip_suffix('}'))
}

/// The next word has to be steps in `{ }`.
fn block(name: &str, args: &mut Args, line: usize) -> Result<Vec<Step>> {
    let block = args.need("steps in { }")?.text;
    let inner = inside(&block);
    let inner = inner.ok_or_else(|| args.wrong(format!("`{name}` needs steps in {{ }}, not `{block}`")))?;
    block_of(args, inner, line)
}

/// The steps in another one.
fn block_of(args: &Args, text: &str, line: usize) -> Result<Vec<Step>> {
    let steps = script(text, line)?;
    if steps.last().is_some_and(Step::quits) {
        return Err(args.wrong("a game ends only once".into()).fix("put `quit` last, after the `}`"));
    }
    Ok(steps)
}

/// `--diff` and `--plot` may stand alone or have a path.
pub fn optional_path(args: &mut Args, name: &'static str) -> Result<Option<String>> {
    match args.text(name) {
        Err(_) => Ok(Some(String::new())),
        // `step --diff 5` means five steps, and `try --diff "send jump; step"` has a script behind it.
        Ok(Some(other)) if other.parse::<u64>().is_ok() || other.contains([' ', ';', '\n']) => {
            args.put(other);
            Ok(Some(String::new()))
        }
        found => found,
    }
}

/// The name of an action, a key or a button. `pad south` needs no quotes.
fn key(args: &mut Args) -> Result<String> {
    Ok(joined(args)?.ok_or_else(|| args.wrong("the name of a key is missing".into()))?.text)
}

/// A path, how to compare what is there, and with what.
pub type Condition = (String, Compare, String);

/// A path, or the distance between two things.
fn path(text: String) -> Result<String> {
    match agentengine_remote::distance(&text) {
        Some(Err(cause)) => Err(Problem::usage(cause)),
        _ => Ok(text),
    }
}

/// `PATH`, `PATH gone`, or `PATH OP VALUE`. A path alone means that it is true.
fn condition(args: &mut Args) -> Result<Condition> {
    let path = path(args.need("a path")?.text)?;
    let is_true = |path| Ok((path, Compare::Equal, "true".into()));
    let Some(word) = args.maybe()? else { return is_true(path) };
    // The steps of `if on_floor { .. }`.
    if word.text.starts_with('{') {
        args.put(word.text);
        return is_true(path);
    }
    let compare = Compare::read(&word.text).ok_or_else(|| {
        args.wrong(format!("`{}` is no comparison", word.text))
            .fix(format!("use == != < <= > >= or {}", Compare::WORDS))
    })?;
    let value = if compare.is_alone() { String::new() } else { args.need("a value to compare with")?.text };
    // The game compares with strict JSON.
    let strict = if value.starts_with(['{', '[']) { words::json(&value.as_str().into())?.to_string() } else { value };
    Ok((path, compare, strict))
}

/// All words that are left as one, because a text needs no quotes at the end of a step.
fn joined(args: &mut Args) -> Result<Option<Word>> {
    let words = args.rest()?;
    Ok((!words.is_empty()).then(|| together(&words)))
}

/// A shell can have split a text or JSON at its spaces.
fn together(words: &[Word]) -> Word {
    match words {
        [one] => one.clone(),
        _ => words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" ").as_str().into(),
    }
}

/// `x=1 name="a b"` as an object, or nothing if one of the words has another form.
fn pairs(words: &[Word]) -> Result<Option<Value>> {
    let mut map = Map::new();
    for word in words {
        let pair = word.text.split_once('=').filter(|_| !word.quoted);
        let plain = |key: &&str| !key.is_empty() && key.chars().all(|c| c.is_alphanumeric() || c == '_');
        let Some((key, text)) = pair.filter(|(key, _)| plain(key)) else { return Ok(None) };
        let quoted = text.strip_prefix('"').and_then(|text| text.strip_suffix('"'));
        let value = quoted.map_or_else(|| words::json(&text.into()), |text| Ok(text.into()))?;
        map.insert(key.to_owned(), value);
    }
    Ok(Some(map.into()))
}

/// `{jump: 1}`, or shorter: `jump`, `jump 1`, `move x=1 y=0`.
fn command(words: Vec<Word>) -> Result<Value> {
    let usage = || {
        Problem::usage("`send` needs a command")
            .fix("such as `send jump`, `send move x=1 y=0` or `send {move: {x: 1}}`")
    };
    let (first, rest) = words.split_first().ok_or_else(usage)?;
    // `{back}` is what somebody writes who has seen `{move: {x: 1}}`.
    let only = first.text.strip_prefix('{').and_then(|text| text.strip_suffix('}')).map(str::trim);
    let is_name = |text: &&str| !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '_');
    if let (Some(name), false, true) = (only.filter(is_name), first.quoted, rest.is_empty()) {
        return Ok(name.into());
    }
    if first.quoted || first.text.starts_with(['{', '[']) {
        return words::json(&Word { quoted: false, ..together(&words) });
    }
    let name = first.text.clone();
    if rest.is_empty() {
        return Ok(name.into());
    }
    let value = match pairs(rest)? {
        Some(value) => value,
        None => words::json(&together(rest))?,
    };
    Ok(json!({name: value}))
}

fn point(text: &str) -> Result<Value> {
    let numbers: Option<Vec<f64>> =
        text.trim_matches(['[', ']']).split(',').map(|part| part.trim().parse().ok()).collect();
    numbers.filter(|n| n.len() == 3).map(Value::from).ok_or_else(|| {
        Problem::usage(format!("`{text}` is no place")).fix("write three numbers with commas, such as 0,2,5")
    })
}

/// `1280x720`.
fn side(text: &str) -> Result<Value> {
    let sides = text.split_once(['x', ',']).and_then(|(w, h)| Some([w.parse::<u32>().ok()?, h.parse::<u32>().ok()?]));
    sides.map(|sides| json!(sides)).ok_or_else(|| {
        let fix = format!("write 1280x720, or with `--frame` one of {}", SIZES.join(", "));
        Problem::usage(format!("`{text}` is not two whole numbers")).fix(fix)
    })
}

/// `key NAME down`, `button NAME up`, `pointer X Y`, `wheel X Y` or `text TEXT`.
fn input(args: &mut Args) -> Result<Value> {
    let kind = args.need("key, button, pointer, motion, wheel or text")?.text;
    let number = |args: &mut Args| {
        let word = args.need("two numbers")?.text;
        word.parse::<f64>().map_err(|_| args.wrong(format!("`{word}` is no number")))
    };
    Ok(match kind.as_str() {
        "key" | "button" => {
            let mut words = args.rest()?;
            let down = match words.pop().map(|word| word.text).as_deref() {
                Some("down" | "true") => true,
                Some("up" | "false") => false,
                other => {
                    let other = other.unwrap_or("nothing");
                    return Err(args.wrong(format!("`input {kind}` needs down or up, not `{other}`")));
                }
            };
            if words.is_empty() {
                return Err(args.wrong(format!("`input {kind}` needs a name")));
            }
            json!({"kind": kind, "name": together(&words).text, "down": down})
        }
        "pointer" | "motion" | "wheel" => json!({"kind": kind, "x": number(args)?, "y": number(args)?}),
        "text" => json!({"kind": kind, "text": args.need("a text")?.text}),
        other => {
            let problem = args.wrong(format!("there is no input `{other}`"));
            return Err(problem.fix("use key, button, pointer, motion, wheel or text"));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> Result<Action> {
        let mut steps = script(text, 1)?;
        assert_eq!(steps.len(), 1);
        Ok(steps.remove(0).action)
    }

    #[test]
    fn a_script_without_pictures_is_known() {
        let draws = |text: &str| draw(&script(text, 1).unwrap());
        assert!(!draws("step 60; press jump; repeat 3 { inspect; step 2 }; expect a/b > 5; save a; quit"));
        for text in
            ["shot", "sheet front,top", "repeat 2 { step; shot }", "motion { step 60 }", "call particles", "stats"]
        {
            assert!(draws(&format!("step 5; {text}")), "{text}");
        }
        assert!(draws("if a/b > 3 { step } else { film { step 9 } }"));
    }

    #[test]
    fn commands_of_the_game() {
        for (text, command) in [
            ("send jump", json!("jump")),
            ("send jump 1.5", json!({"jump": 1.5})),
            (
                "send move x=1 y=-0.5 name=\"a b\" id=\"5\"",
                json!({"move": {"x": 1, "y": -0.5, "name": "a b", "id": "5"}}),
            ),
            ("send move {x: 1}", json!({"move": {"x": 1}})),
            ("send {\"move\": {\"x\": 1}}", json!({"move": {"x": 1}})),
            ("send {move: {x: 1}}", json!({"move": {"x": 1}})),
            ("send say \"hello world\"", json!({"say": "hello world"})),
            ("send say hello world", json!({"say": "hello world"})),
            ("send place [1, 2]", json!({"place": [1, 2]})),
        ] {
            assert_eq!(one(text), Ok(Action::Send { command, count: None }), "{text}");
        }
        assert!(matches!(one("send walk x=1 --for 60"), Ok(Action::Send { count: Some(60), .. })));
        // As it is written for a command with values.
        assert_eq!(one("send {back}"), one("send back"));
        assert!(one("send").is_err() && one("send {a: }").is_err());
        let call = |args| Ok(Action::Call { verb: "find".into(), args });
        assert_eq!(one("call find name=x n=2"), call(json!({"name": "x", "n": 2})));
        assert_eq!((one("call find {n: 2}"), one("call find")), (call(json!({"n": 2})), call(json!({}))));
        assert!(one("call find x").is_err());
    }

    #[test]
    fn keys_and_buttons_need_no_quotes() {
        let call = |verb: &str, args| Ok(Action::Call { verb: verb.into(), args });
        let press = |name: &str, count| Ok(Action::Press { name: name.into(), count });
        assert_eq!((one("press pad south --for 3"), one("press space")), (press("pad south", 3), press("space", 1)));
        assert_eq!(one("press \"pad south\""), press("pad south", 1));
        assert_eq!(one("hold pad left shoulder"), call("hold", json!({"name": "pad left shoulder"})));
        assert_eq!(one("release jump"), call("release", json!({"name": "jump"})));
        assert_eq!(one("axis right -0.5"), call("axis", json!({"name": "right", "value": -0.5})));
        assert_eq!(one("axis right"), call("axis", json!({"name": "right", "value": null})));
        assert_eq!(one("axis pad left x 1"), call("axis", json!({"name": "pad left x", "value": 1.0})));
        assert_eq!(one("axis pad left x"), call("axis", json!({"name": "pad left x", "value": null})));
        assert!(one("axis right far").is_err() && one("axis").is_err());
        let input = json!({"kind": "key", "name": "pad right", "down": true});
        assert_eq!(one("input key pad right down"), call("input", input));
        assert!(one("press").is_err() && one("axis right much").is_err() && one("input key down").is_err());
    }

    #[test]
    fn a_step_says_itself_how_much_it_shows() {
        let most = |text: &str| script(text, 1).map(|steps| steps.iter().map(|step| step.most).collect::<Vec<_>>());
        assert_eq!(most("state a --lines 5; tick; log --all"), Ok(vec![Some(5), None, Some(usize::MAX)]));
        assert_eq!(one("state a --lines 5"), one("state a"));
    }

    #[test]
    fn a_mistake_in_a_script_says_that_nothing_has_run() {
        assert!(script("step; shott", 1).unwrap_err().cause.ends_with(NOTHING));
        assert!(!one("shott").unwrap_err().cause.contains(NOTHING));
    }

    #[test]
    fn widgets_are_shown_all_or_below_a_path() {
        let call = |args| Ok(Action::Call { verb: "ui".into(), args });
        assert_eq!((one("ui"), one("ui menu/sound")), (call(Value::Null), call(json!({"path": "menu/sound"}))));
        assert!(one("ui menu sound").is_err());
    }

    #[test]
    fn the_player_is_shown_or_changed() {
        let call = |args| Ok(Action::Call { verb: "player".into(), args });
        assert_eq!(one("player"), call(Value::Null));
        assert_eq!(one("player keys/jump [j]"), call(json!({"path": "keys/jump", "value": ["j"]})));
        assert_eq!(one("player kept/level null"), call(json!({"path": "kept/level", "value": null})));
        assert!(one("player kept/level").unwrap_err().cause.contains("needs a value"));
    }

    #[test]
    fn values_are_set() {
        let set = |path: &str, text: &str| Ok(Action::Set { path: path.into(), text: text.into() });
        for text in ["set a/b 2.5", "set a/b = 2.5"] {
            assert_eq!(one(text), set("a/b", "2.5"), "{text}");
        }
        assert_eq!(one("set a/b = [1, 2]"), set("a/b", "[1, 2]"));
        assert_eq!(
            one("set a/b \"=\""),
            Ok(Action::Set { path: "a/b".into(), text: Word { text: "=".into(), quoted: true } })
        );
        assert!(one("set a/b =").is_err() && one("set a/b").is_err());
    }

    #[test]
    fn values_are_tuned() {
        let call = |what: &str, path: Value, value: Value, every: Value| {
            let args = json!({"do": what, "path": path, "value": value, "every": every});
            Ok(Action::Call { verb: "tune".into(), args })
        };
        let none = Value::Null;
        assert_eq!(one("tune"), call("open", none.clone(), none.clone(), none.clone()));
        assert_eq!(one("tune hero/legs"), call("open", "hero/legs".into(), none.clone(), none.clone()));
        assert_eq!(one("tune a/b 2.5 --every"), call("set", "a/b".into(), json!(2.5), true.into()));
        assert_eq!(one("tune a/b #ffaa00"), call("set", "a/b".into(), "#ffaa00".into(), none.clone()));
        assert_eq!(one("tune a/b --only"), call("choose", "a/b".into(), none.clone(), false.into()));
        assert_eq!(one("tune --list tune.toml"), call("list", "tune.toml".into(), none.clone(), none.clone()));
        assert_eq!(one("tune --save --every"), call("save", none.clone(), none, true.into()));
        for bad in ["tune --save --undo", "tune --save a/b", "tune a/b 1 --every --only", "tune --sve"] {
            assert!(one(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn conditions() {
        let until = |text: &str| match one(text) {
            Ok(Action::Until { path, compare, value, max, .. }) => Ok((path, compare, value, max)),
            Ok(other) => panic!("{other:?}"),
            Err(problem) => Err(problem.cause),
        };
        let expected = |compare, value: &str, max| Ok(("a/b".to_owned(), compare, value.to_owned(), max));
        assert_eq!(until("until a/b"), expected(Compare::Equal, "true", 3600));
        assert_eq!(until("until a/b gone --max 5"), expected(Compare::Gone, "", 5));
        assert_eq!(until("until a/b < 3 max 9"), expected(Compare::Less, "3", 9));
        assert_eq!(until("until a/b == [1, two]"), expected(Compare::Equal, "[1,\"two\"]", 3600));
        assert_eq!(until("until a/b in [1, two]"), expected(Compare::In, "[1,\"two\"]", 3600));
        assert_eq!(until("until a/b == \"two words\""), expected(Compare::Equal, "two words", 3600));
        assert!(until("until a/b => 3").unwrap_err().contains("no comparison"));
        assert!(until("until a/b < 3 4").unwrap_err().contains("does not know `4`"));
        assert!(until("until").unwrap_err().contains("needs a path"));
        let unless = |text: &str| match one(text) {
            Ok(Action::Until { path, unless, max, .. }) => Ok((path, unless, max)),
            Ok(other) => panic!("{other:?}"),
            Err(problem) => Err(problem.to_string()),
        };
        let lost = || ("hero/health".to_owned(), Compare::AtMost, "0".to_owned());
        let dead = || ("dead".to_owned(), Compare::Equal, "true".to_owned());
        let all = Ok(("won".to_owned(), vec![lost(), dead()], 9));
        assert_eq!(unless("until won --unless hero/health <= 0 --max 9 --unless dead"), all);
        assert_eq!(unless("until won --max 9 --unless=hero/health <= 0 --unless dead"), all);
        assert!(unless("until won --unless").unwrap_err().contains("needs a value"));
        assert!(unless("until won --unless dead 3").unwrap_err().contains("no comparison"));
    }

    #[test]
    fn steps_with_options() {
        let step = |text: &str| match one(text) {
            Ok(Action::Step { count, watch, diff }) => (count, watch.paths.join("+"), watch.stride(count), diff),
            other => panic!("{other:?}"),
        };
        assert_eq!(step("step"), (1, String::new(), 1, None));
        assert_eq!(step("step 100 --watch a,b"), (100, "a+b".into(), 5, None));
        assert_eq!(step("step --watch a --every 7 30"), (30, "a".into(), 7, None));
        assert_eq!(step("step --diff 5"), (5, String::new(), 1, Some(String::new())));
        assert_eq!(step("step 5 --diff a/b"), (5, String::new(), 1, Some("a/b".into())));
        assert_eq!(step("step 5 --diff"), (5, String::new(), 1, Some(String::new())));
        assert!(one("step 5 --every 3").is_err());
        let full = |text: &str| matches!(one(text), Ok(Action::State { full: true, .. }));
        assert!(full("state a --full") && full("state --defaults a") && !full("state a"));
    }

    #[test]
    fn a_trace_is_of_steps_or_of_what_was() {
        let read = |text: &str| match one(text) {
            Ok(Action::Trace { steps, past }) => (steps.len(), past),
            other => panic!("{other:?}"),
        };
        assert_eq!(read("trace { press jump; step 30 }"), (2, Value::Null));
        assert_eq!(read("trace --ticks 120..180"), (0, json!({"ticks": [120, 180]})));
        assert_eq!(read("trace --ticks 120"), (0, json!({"ticks": [120, 120]})));
        assert_eq!(read("trace --last 2s"), (0, json!({"last": 120})));
        let steps = |action| if let Ok(Action::Trace { steps, .. }) = action { steps.len() } else { 0 };
        assert_eq!(steps(action("trace", vec!["press jump; step 30".into()], 1)), 2);
        let fix = |text: &str| one(text).unwrap_err().to_string();
        assert!(fix("trace").contains("trace { press jump"));
        assert!(fix("trace --ticks 9..3").contains("120..180"));
        assert!(fix("trace --ticks 3..9 { step }").contains("no use for"));
        assert!(fix("trace --ticks 3..9 --last 5s").contains("do not go together"));
        assert!(fix("trace { repeat 2 { trace { step } } }").contains("in another one"));
        assert!(one("trace { film { press jump; step 9 } }").is_ok());
    }

    #[test]
    fn a_motion_has_steps_in_it() {
        let read = |text: &str| match one(text) {
            Ok(Action::Motion { steps, plot, rate, check }) => (steps.len(), plot, rate, check),
            other => panic!("{other:?}"),
        };
        assert_eq!(read("motion { hold right; step 60 }"), (2, None, None, false));
        assert_eq!(read("motion --plot a.png --rate 120 { step }"), (1, Some("a.png".into()), Some(120), false));
        assert_eq!(read("motion { press jump; step 9 } --check --plot"), (2, Some(String::new()), None, true));
        // As a command of its own.
        let words = vec!["--plot".into(), "hold right; step 60".into()];
        let steps = |action| if let Ok(Action::Motion { steps, .. }) = action { steps.len() } else { 0 };
        assert_eq!((steps(action("motion", words, 1)), steps(one("motion step 60"))), (2, 1));
        assert!(one("motion").unwrap_err().fix.contains("motion {"));
        assert!(one("motion { step; quit }").is_err() && one("motion { stpe }").is_err());
    }

    #[test]
    fn a_film_has_steps_in_it() {
        let read = |action| match action {
            Ok(Action::Film { steps, file, wish }) => (steps.len(), file.unwrap_or_default(), wish),
            other => panic!("{other:?}"),
        };
        let (steps, file, wish) = read(one("film { press jump --for 3; step 40 }"));
        // How long it will be, as far as somebody can say it before.
        assert_eq!((steps, file.as_str(), wish), (2, "", json!({"ticks": 43})));
        let (_, file, wish) = read(one("film a.png --around hero --frames 6 { repeat 5 { step 2 } } --view top"));
        assert_eq!((file.as_str(), &wish["around"], &wish["frames"]), ("a.png", &json!("hero"), &json!(6)));
        assert_eq!((&wish["view"], &wish["ticks"]), (&json!("top"), &json!(10)));
        assert_eq!(read(one("film { step } --at 1362,+8")).2["at"], json!([1362, "+8"]));
        // As a command of its own.
        let words = |words: &[&str]| action("film", words.iter().map(|word| (*word).into()).collect(), 1);
        assert_eq!(read(words(&["press jump; step 9", "a.png", "--whole"])).1, "a.png");
        assert_eq!(read(words(&["press jump; step 9", "jump", "--whole"])).1, "jump");
        assert_eq!(read(words(&["step", "9"])).2["ticks"], 9);
        assert!(one("film").unwrap_err().fix.contains("film {"));
        for wrong in
            ["{ film { step } }", "{ step } --around a --whole", "{ step } --every 2 --frames 3", "{ step } --at x"]
        {
            assert!(one(&format!("film {wrong}")).is_err(), "{wrong}");
        }
        // What has happened already needs no steps, and a name ending in `.mp4` is that of the video.
        let (steps, file, wish) = read(one("film --last 5s --clip --around hero"));
        assert_eq!((steps, file.as_str()), (0, ""));
        assert_eq!(wish, json!({"around": "hero", "last": 300, "clip": true, "ticks": 0}));
        let (_, file, wish) = read(one("film --last 90 --clip blow.mp4 blow.png"));
        assert_eq!((file.as_str(), &wish["last"], &wish["clip"]), ("blow.png", &json!(90), &json!("blow.mp4")));
        assert_eq!(read(words(&["press jump; step 9", "--clip", "a.mp4"])).2["clip"], "a.mp4");
        assert!(one("film --last 5s { step 9 }").unwrap_err().cause.contains("`--last`"));
        assert!(one("film --last 0s").is_err() && one("film --last soon").is_err());
        assert!(matches!(one("back 5s"), Ok(Action::Back { ticks: 300 })) && one("back").is_err());
        assert_eq!(one("bot 600"), one("bot 10s"));
        let weak = Action::Bot { count: 90, skill: Some("beginner".into()), seed: Some(4) };
        assert_eq!(one("bot 1.5s --skill beginner --seed 4"), Ok(weak));
        assert!(one("bot").is_err());
    }

    #[test]
    fn pictures() {
        let shot = one("shot a.png --size 640x360 --eye 0,2,5 --overlay physics,names").unwrap();
        let view = json!({"eye": [0.0, 2.0, 5.0], "target": [0.0, 0.0, 0.0]});
        let overlays = vec!["physics".to_owned(), "names".to_owned()];
        let (file, size) = (Some("a.png".into()), json!([640, 360]));
        assert_eq!(shot, Action::Shot { file, size, view, overlays, part: Map::new(), passes: vec![] });
        let passes = |text: &str| match one(text) {
            Ok(Action::Shot { passes, part, .. } | Action::Sheet { passes, part, .. }) => {
                format!("{} {}", passes.join(","), Value::from(part))
            }
            other => format!("{other:?}"),
        };
        assert_eq!(passes("shot --pass normal,depth"), "normal,depth {}");
        assert_eq!(passes("passes a.png --around hero"), "all {\"around\":\"hero\"}");
        assert_eq!(passes("sheet orbit --pass albedo --around hero"), "albedo {\"around\":\"hero\"}");
        assert!(one("shot --size big").is_err() && one("shot --eye 1,2").is_err());
        let part =
            |text: &str| if let Ok(Action::Shot { part, .. }) = one(text) { Value::from(part) } else { json!(null) };
        assert_eq!(part("shot --around player/head --zoom 3"), json!({"around": "player/head", "zoom": 3.0}));
        assert_eq!(part("shot --crop 40,8,320,180 a.png"), json!({"crop": [40.0, 8.0, 320.0, 180.0]}));
        assert_eq!(part("shot --fine 16"), json!({"fine": 16}));
        for line in ["sheet front,top a.png", "sheet front,top --out a.png", "sheet --out a.png front,top"] {
            assert!(matches!(one(line).unwrap(), Action::Sheet { file: Some(file), .. } if file == "a.png"), "{line}");
        }
        let file = one("sheet a.png b.png").unwrap_err();
        assert!(file.fix.contains("agentengine sheet a.png"), "{file}");
        assert!(one("shot --crop 40,8,320").is_err() && one("shot --crop 1,2,3,4 --around player").is_err());
    }

    #[test]
    fn a_place_is_found_for_a_camera() {
        let read = |text: &str| match one(text) {
            Ok(Action::Shot { view, size, .. }) => (view, size),
            Ok(Action::Call { args, .. }) => (args["view"].clone(), json!(null)),
            other => panic!("{other:?}"),
        };
        assert_eq!(read("shot --frame hero"), (json!({"frame": "hero"}), json!(null)));
        let wish = json!({"frame": "hero", "size": "close", "thirds": "left", "lens": 85.0});
        assert_eq!(read("shot a.png --frame hero --size close --thirds left --lens 85"), (wish, json!(null)));
        // A size in pixels is still that of the picture.
        assert_eq!(read("shot --frame hero --size 640x360"), (json!({"frame": "hero"}), json!([640, 360])));
        assert_eq!(read("inspect --frame hero --size wide").0, json!({"frame": "hero", "size": "wide"}));
        let fix = |text: &str| one(text).unwrap_err().fix;
        assert!(fix("shot --lens 35").contains("--frame"));
        assert!(fix("shot --size close").contains("--frame"));
        assert!(fix("shot --frame hero --size closed").contains("close"));
        assert!(one("shot --frame hero --view top").is_err());
    }

    #[test]
    fn a_script_can_decide() {
        let shape = |action: &Action| match action {
            Action::If { wanted: (path, ..), then, other } => format!("if {path} {} {}", then.len(), other.len()),
            Action::While { wanted: (path, _, value), max, steps } => {
                format!("while {path} {value} {max} {}", steps.len())
            }
            other => format!("{other:?}"),
        };
        for (text, expected) in [
            ("if player/on_floor { send jump; step }", "if player/on_floor 2 0"),
            ("if door gone { step } else { step; step }", "if door 1 2"),
            (
                "if distance(player, door) < 3 { step } else if a == 1 { step } else { step }",
                "if distance(player, door) 1 1",
            ),
            ("while a/b < 3 --max 9 {\n  step 5\n  if c { step }\n}", "while a/b 3 9 2"),
            ("while a { step }", "while a true 1000 1"),
        ] {
            assert_eq!(one(text).as_ref().map(shape), Ok(expected.to_owned()), "{text}");
        }
        let wrong = |text: &str| script(text, 1).unwrap_err().to_string();
        assert!(wrong("if a { step }\nelse { step }").contains("on the line of the `}`"));
        assert!(wrong("if a == 1 { stpe }").contains("did you mean `step`?"));
        assert!(wrong("while a < 3 step").contains("needs steps in { }"));
        assert!(wrong("if a { step } { step }").contains("does not know what to do"));
        assert!(wrong("until distance(player) < 3").contains("needs two things"));
        assert!(wrong("until distance(player, door < 3").contains("`)` is missing"));
        let watched = Watch { paths: vec!["distance(a, b)".into(), "c".into()], every: None };
        assert_eq!(one("step --watch distance(a, b),c"), Ok(Action::Step { count: 1, watch: watched, diff: None }));
    }

    #[test]
    fn the_whole_script_is_read_before_it_runs() {
        let steps = script("repeat 2 { send jump; step 5 }\nset name big red ball", 1).unwrap();
        assert!(matches!(&steps[0].action, Action::Repeat { count: 2, steps } if steps.len() == 2));
        assert_eq!(steps[1].action, Action::Set { path: "name".into(), text: "big red ball".into() });
        let problem = script("step 5\nrepeat 2 {\n  step\n  stpe 3 }", 1).unwrap_err();
        assert_eq!(problem.place, "line 4, `stpe 3`");
        assert!(problem.fix.contains("did you mean `step`?"), "{problem}");
        for name in NAMES {
            let read = one(name);
            assert!(!read.is_err_and(|p| p.cause.contains("there is no step")), "{name}");
        }
    }
}
