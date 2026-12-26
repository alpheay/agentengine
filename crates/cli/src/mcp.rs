//! `mcp`: the commands of this program as tools of the Model Context Protocol, over stdin and stdout.
//!
//! One thread reads, so that a question about the server is answered and a call can be cancelled while
//! another thread does the work, one call after the other. A line is one JSON-RPC message.
use crate::games::{self, Record};
use crate::out::Context;
use crate::pictures::Picture;
use crate::problem::{Problem, Result, closest};
use crate::words::Word;
use crate::{help, launch, show};
use agentengine_remote::entries;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// The versions of the protocol whose messages used here are the same. The first is the newest.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// The version after them has no `initialize`: each request names its version, and each answer is complete by
/// itself. Both kinds of clients are served.
const ALONE: &str = "2026-07-28";
const META: &str = "io.modelcontextprotocol";
/// Some clients give up after a minute. It is better to say before that how far it is.
const PATIENCE: Duration = Duration::from_secs(50);
/// So many pictures come one by one, more in one sheet. And how large one of them can be, in bytes.
const PICTURES: usize = 4;
const PICTURE: usize = 3_700_000;
/// A picture of this size shows enough and costs little to look at.
const SIZE: &str = "1024x576";
/// How many lines of the commands of the game an answer or a description holds.
const COMMANDS: usize = 60;

const INSTRUCTIONS: &str = "\
Builds, runs, inspects and tests a game made with Agent Engine. One round is one call: change the code, then \
`game` with action `restart` and a script such as `until player/on_floor; send jump; step 20; state player; shot`. \
Pictures of a script come back with its answer. No single one shows a blow, a jump or an effect: \
`film` in `play` gives the script as one strip of what moves, `last` what has just happened, also when a person \
played it, and `around` in `picture` a sharp part. \
`trace` in `play` tells why a key, a click or a command does nothing. \
The game stands still between calls. `kits` has finished pieces of \
many kinds: look there before you make a character, a camera, a movement, a level or a system yourself. `recipes` \
tells how something is done, with the lines to copy, also by the words of Unity, Godot and Unreal. `check` with \
`critic` tells what players would criticise: use it before you call something finished. A person feels better than you \
whether a jump is right: name the values in `dials.toml`, and the step `tune` in `play` gives them sliders in the \
window of the game.";

/// A call on its way, by the number that the client gave it.
struct Call {
    id: Value,
    name: String,
    args: Value,
    alone: bool,
    cancelled: Arc<AtomicBool>,
}

/// What both threads know.
#[derive(Default)]
struct Shared {
    folder: Mutex<PathBuf>,
    /// The calls that are not answered yet.
    open: Mutex<VecDeque<(Value, Arc<AtomicBool>)>>,
}

pub fn serve(context: Context) -> Result<()> {
    let shared = Arc::new(Shared { folder: Mutex::new(context.folder), ..Shared::default() });
    let (calls, waiting) = channel::<Call>();
    let own = shared.clone();
    let worker = std::thread::spawn(move || {
        Session { shared: own, game: context.game, started: Vec::new(), told: String::new() }.work(&waiting)
    });
    for line in std::io::stdin().lock().split(b'\n') {
        let Ok(line) = line else { break };
        if line.trim_ascii().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_slice::<Value>(&line) else {
            refuse(&Value::Null, -32700, "this line is not JSON");
            continue;
        };
        if !message.is_object() {
            refuse(&Value::Null, -32600, "send one message in each line, and no list of them");
            continue;
        }
        let (id, params) = (message["id"].clone(), &message["params"]);
        let method = message["method"].as_str().unwrap_or_default();
        if id.is_null() {
            if method == "notifications/cancelled" {
                let open = lock(&shared.open);
                open.iter()
                    .filter(|(id, _)| *id == params["requestId"])
                    .for_each(|(_, flag)| flag.store(true, Ordering::Release));
            }
            continue;
        }
        let meta = |key: &str| &params["_meta"][format!("{META}/{key}")];
        let version = meta("protocolVersion");
        let alone = !version.is_null();
        if alone && version != ALONE {
            let known: Vec<&str> = [ALONE].into_iter().chain(VERSIONS).collect();
            let error = json!({"code": -32022, "message": "this version of the protocol is not supported",
                "data": {"supported": known, "requested": version}});
            send(&json!({"jsonrpc": "2.0", "id": id, "error": error}));
            continue;
        }
        if alone && !meta("clientCapabilities").is_object() {
            refuse(&id, -32602, &format!("`_meta` needs `{META}/clientCapabilities`"));
            continue;
        }
        let result = match method {
            "server/discover" if alone => json!({"supportedVersions": [ALONE], "capabilities": {"tools": {}},
                "instructions": INSTRUCTIONS, "ttlMs": 3_600_000, "cacheScope": "public"}),
            "initialize" => {
                let asked = params["protocolVersion"].as_str().unwrap_or_default();
                let version = VERSIONS.iter().find(|version| **version == asked).unwrap_or(&VERSIONS[0]);
                json!({"protocolVersion": version, "capabilities": {"tools": {}}, "instructions": INSTRUCTIONS,
                    "serverInfo": {"name": "agentengine", "version": env!("CARGO_PKG_VERSION")}})
            }
            "ping" => json!({}),
            // The commands in it are those of the game that runs now.
            "tools/list" => {
                let tools = tools(&commands(&lock(&shared.folder).clone()));
                if alone {
                    json!({"tools": tools, "ttlMs": 0, "cacheScope": "private"})
                } else {
                    json!({"tools": tools})
                }
            }
            "tools/call" if schema(&params["name"]).is_none() => {
                let names =
                    tools("").as_array().into_iter().flatten().map(|tool| tool["name"].to_string()).collect::<Vec<_>>();
                refuse(&id, -32602, &format!("there is no tool {}. There is: {}", params["name"], names.join(", ")));
                continue;
            }
            "tools/call" => {
                let cancelled = Arc::<AtomicBool>::default();
                lock(&shared.open).push_back((id.clone(), cancelled.clone()));
                let name = params["name"].as_str().unwrap_or_default().to_owned();
                // The other thread ends only after this one.
                let _ = calls.send(Call { id, name, args: params["arguments"].clone(), alone, cancelled });
                continue;
            }
            // An answer to something that was never asked.
            "" => continue,
            _ => {
                refuse(&id, -32601, &format!("there is no method `{method}`"));
                continue;
            }
        };
        reply(&id, result, alone);
    }
    // The client is gone, and with it whoever needs an answer.
    lock(&shared.open).iter().for_each(|(_, flag)| flag.store(true, Ordering::Release));
    drop(calls);
    drop(worker.join());
    Ok(())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn send(message: &Value) {
    let mut out = std::io::stdout().lock();
    // Without a reader the input ends too, and that ends the server.
    let _ = writeln!(out, "{message}").and_then(|()| out.flush());
}

fn reply(id: &Value, mut result: Value, alone: bool) {
    if alone {
        result["resultType"] = "complete".into();
        result["_meta"] =
            json!({format!("{META}/serverInfo"): {"name": "agentengine", "version": env!("CARGO_PKG_VERSION")}});
    }
    send(&json!({"jsonrpc": "2.0", "id": id, "result": result}));
}

fn refuse(id: &Value, code: i32, message: &str) {
    send(&json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}));
}

struct Session {
    shared: Arc<Shared>,
    game: Option<String>,
    /// The games without a window that this server has started.
    started: Vec<(PathBuf, u32)>,
    /// The commands of the game that the client has seen.
    told: String,
}

impl Session {
    fn work(mut self, calls: &Receiver<Call>) {
        for call in calls {
            let mut context = Context::new(lock(&self.shared.folder).clone(), None, PATIENCE);
            context.cancelled = call.cancelled.clone();
            context.game = self.game.clone();
            context.collect();
            let result = self.answer(&mut context, &call.name, &call.args);
            lock(&self.shared.open).retain(|(id, _)| *id != call.id);
            if call.cancelled.load(Ordering::Acquire) {
                // The protocol wants no answer then.
                continue;
            }
            reply(&call.id, content(&mut context, result.err()), call.alone);
        }
        // A window can still be in use by a person.
        for (root, pid) in self.started {
            for entry in entries(&root).into_iter().filter(|entry| entry.pid == pid) {
                let record = Record::read(&root, pid);
                if let Ok(Some(client)) = entry.connect() {
                    // The game ends by itself later if it does not work now.
                    let _ = launch::end(games::Game { entry, client, root: root.clone(), record });
                }
            }
        }
    }

    fn answer(&mut self, context: &mut Context, name: &str, args: &Value) -> Result<()> {
        checked(name, args)?;
        if let Some(folder) = args["folder"].as_str() {
            let folder = context.folder.join(folder);
            if !folder.is_dir() {
                return Err(Problem::usage(format!("there is no folder {}", folder.display())));
            }
            // It stays for the calls after this one.
            context.folder.clone_from(&folder);
            *lock(&self.shared.folder) = folder;
        }
        if let Some(seconds) = args["timeout"].as_f64().and_then(|s| Duration::try_from_secs_f64(s).ok()) {
            context.until = std::time::Instant::now();
            *context = context.part(context.folder.clone(), Some(seconds));
            context.collect();
        }
        if args["all"] == true {
            context.most = usize::MAX;
        }
        let (command, words) = command(name, args)?;
        let before = context.folder.clone();
        let result = crate::calls::execute(context, &command, words);
        if ["run", "restart", "wait"].contains(&command.as_str()) && result.is_ok() {
            self.started(context, &before);
        }
        result
    }

    /// Remember the game, and tell what it can be told to do, unless the client knows it.
    fn started(&mut self, context: &mut Context, folder: &Path) {
        let Ok(mut game) = games::find(context) else { return };
        if game.record.as_ref().is_some_and(|record| !record.window) {
            self.started.push((game.root.clone(), game.entry.pid));
        }
        let commands = described(&mut game, context);
        if commands != self.told && !commands.is_empty() {
            let title = if self.told.is_empty() { "commands for `send`" } else { "the commands have changed" };
            context.say(&format!("{title}:\n{commands}"));
            self.told = commands;
        }
        *lock(&self.shared.folder) = folder.to_owned();
    }
}

/// The commands of a running game, or nothing.
fn commands(folder: &Path) -> String {
    let context = Context::new(folder.to_owned(), None, Duration::from_secs(2));
    games::find(&context).map(|mut game| described(&mut game, &context)).unwrap_or_default()
}

fn described(game: &mut games::Game, context: &Context) -> String {
    let answer = game.call(context, "describe", json!({"about": "commands"}));
    let text = answer.ok().and_then(|answer| answer.value.as_str().map(str::to_owned)).unwrap_or_default();
    let lines = text.trim_end().lines().map(str::to_owned).collect();
    show::cut(lines, COMMANDS, "`look` with `what: describe`").join("\n")
}

/// The arguments that a tool knows.
fn schema(name: &Value) -> Option<Value> {
    let tools = tools("");
    tools.as_array()?.iter().find(|tool| tool["name"] == *name).map(|tool| tool["inputSchema"]["properties"].clone())
}

/// Four pictures on one sheet, and not one side of them.
fn is_orbit(view: &str) -> bool {
    let name = view.split('+').next().unwrap_or_default();
    (name == "orbit" || name.starts_with("orbit:")) && !name.contains('@')
}

/// An argument that is wrong or not for this call must not be left out in silence: a `try` that is not one
/// changes the game.
fn checked(name: &str, args: &Value) -> Result<()> {
    let schema = schema(&name.into()).unwrap_or_default();
    let known: Vec<&str> = schema.as_object().into_iter().flatten().map(|(key, _)| key.as_str()).collect();
    if !args.is_null() && !args.is_object() {
        return Err(Problem::usage(format!("the arguments of `{name}` have to be an object, not {args}")));
    }
    let fits = |value: &Value, kind: &Value| match kind.as_str() {
        Some("boolean") => value.is_boolean(),
        Some("number") => value.is_number(),
        _ => value.is_string() || value.is_number(),
    };
    // Some clients fill in everything that they leave out.
    let given = |value: &Value| !["null", "false", "\"\"", "[]"].contains(&value.to_string().as_str());
    // What a tool does when nobody says it.
    let does =
        args["action"].as_str().or(args["what"].as_str()).unwrap_or(if name == "look" { "state" } else { "run" });
    for (key, value) in args.as_object().into_iter().flatten().filter(|(_, value)| given(value)) {
        let Some(wanted) = schema.get(key) else {
            return Err(Problem::usage(format!("`{name}` has no argument `{key}`")).fix(closest(key, &known)));
        };
        let (kind, item) = (&wanted["type"], &wanted["items"]["type"]);
        let list = kind == "array";
        let good = if list {
            value.as_array().is_some_and(|all| all.iter().all(|one| fits(one, item)))
        } else {
            fits(value, kind)
        };
        if !good {
            let kind = if list { format!("a list, each a {}", text(item)) } else { format!("a {}", text(kind)) };
            return Err(Problem::usage(format!("`{key}` has to be {kind}, not {value}")));
        }
        // The description begins with what the argument is for, such as `run: ` or `log: `.
        let about = wanted["description"].as_str().unwrap_or_default().split_once(": ").map_or("", |(what, _)| what);
        if (ACTIONS.contains(&about) || LOOKS.contains(&about)) && about != does {
            return Err(Problem::usage(format!("`{key}` is only for `{about}`, and `{does}` does not use it")));
        }
    }
    let several = args["views"].as_array().is_some_and(|views| views.len() > 1);
    let clash = |one: &str, others: &[&str]| {
        others.iter().find(|other| given(&args[**other])).map_or(Ok(()), |other| {
            Err(Problem::usage(format!("`{one}` and `{other}` do not go together")).fix("use two calls"))
        })
    };
    if given(&args["files"]) {
        clash(
            "files",
            &["views", "view", "eye", "target", "overlays", "size", "around", "crop", "zoom", "fine", "passes"],
        )?;
    }
    if several {
        clash("views", &["view", "eye", "target", "size", "fine"])?;
    }
    let mut views = args["views"].as_array().into_iter().flatten().chain([&args["view"]]).filter_map(Value::as_str);
    if name == "picture" && views.any(is_orbit) {
        clash("orbit", &["eye", "target", "size"])?;
    }
    if name == "kits" {
        for (one, others) in [("add", &["words", "sheet"][..]), ("update", &["add", "force", "words", "sheet"])] {
            if given(&args[one]) {
                clash(one, others)?;
            }
        }
    }
    if args["motion"] == true {
        clash("motion", &["try", "record"])?;
    }
    if args["trace"] == true {
        clash("trace", &["motion", "film", "clip", "try", "record"])?;
    }
    if args["film"] == true {
        clash("film", &["motion", "try", "record"])?;
    }
    if given(&args["last"]) {
        clash("last", &["script", "motion", "try", "record"])?;
    } else if args["clip"] == true && args["film"] != true {
        return Err(Problem::usage("`clip` is only for a film").fix("set `film` too, or `last`"));
    }
    if given(&args["crop"]) {
        clash("crop", &["around"])?;
    }
    if name == "check" && args["look"] == true {
        clash("look", &["types", "model"])?;
    } else if name == "check" && args["critic"] == true {
        clash("critic", &["types", "model"])?;
    } else if name == "check" && given(&args["script"]) {
        return Err(Problem::usage("`script` is only for `critic` and `look`")
            .fix("set one of them too, or use the tool `play`"));
    }
    if args["try"] == true { clash("try", &["record"]) } else { Ok(()) }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// The words of the command line that a call stands for.
fn command(name: &str, args: &Value) -> Result<(String, Vec<Word>)> {
    let mut words: Vec<Word> = Vec::new();
    let text = |key: &str| match &args[key] {
        Value::Null => None,
        Value::String(text) => (!text.is_empty()).then(|| text.clone()),
        other => Some(other.to_string()),
    };
    let list = |key: &str| {
        let items = args[key].as_array().into_iter().flatten();
        items.map(|item| item.as_str().map_or_else(|| item.to_string(), str::to_owned)).collect::<Vec<_>>()
    };
    let numbers = |key: &str| (!args[key].is_null()).then(|| list(key).join(","));
    let option = |words: &mut Vec<Word>, name: &str, value: Option<String>| {
        words.extend(value.into_iter().flat_map(|value| [name.into(), Word { text: value, quoted: true }]));
    };
    let command = match name {
        "game" => {
            let action = text("action").unwrap_or_else(|| "run".into());
            if !ACTIONS.contains(&action.as_str()) {
                return Err(Problem::usage(format!("`game` has no action `{action}`")).fix(closest(&action, &ACTIONS)));
            }
            if action == "run" {
                for key in ["scene", "seed", "state", "keep"] {
                    option(&mut words, &format!("--{key}"), text(key));
                }
                words.extend((args["window"] == true).then(|| "--window".into()));
            }
            if action == "new" {
                words.extend(text("name").map(|name| name.as_str().into()));
                words.extend((args["flat"] == true).then(|| "--flat".into()));
                option(&mut words, "--start", text("start"));
            }
            words.extend(text("options").iter().flat_map(|options| options.split_whitespace()).map(Word::from));
            if action == "run" || action == "restart" {
                words.extend(text("script").map(|script| script.as_str().into()));
            }
            action
        }
        "play" => {
            words.extend((args["clip"] == true).then(|| "--clip".into()));
            if let Some(last) = text("last") {
                option(&mut words, "--last", Some(last));
                return Ok((if args["trace"] == true { "trace" } else { "film" }.into(), words));
            }
            let script = text("script").ok_or_else(|| Problem::usage("`play` needs a `script`, or `last`"))?;
            let command = if args["film"] == true {
                "film"
            } else if args["motion"] == true {
                "motion"
            } else if args["trace"] == true {
                "trace"
            } else if args["try"] == true {
                "try"
            } else if let Some(file) = text("record") {
                words.push(file.as_str().into());
                words.extend((args["replace"] == true).then(|| "--replace".into()));
                words.extend((args["won"] == true).then(|| "--won".into()));
                "record"
            } else {
                "do"
            };
            // A single word would be taken for a file.
            words.push((script + "\n").as_str().into());
            command.into()
        }
        "look" => {
            let what = text("what").unwrap_or_else(|| "state".into());
            if !LOOKS.contains(&what.as_str()) {
                return Err(Problem::usage(format!("`look` does not know `{what}`")).fix(closest(&what, &LOOKS)));
            }
            if what == "state" {
                option(&mut words, "--depth", text("depth"));
                words.extend((args["full"] == true).then(|| "--full".into()));
                words.extend(list("paths").into_iter().map(|path| Word { text: path, quoted: true }));
            }
            if what == "log" {
                option(&mut words, "--since", text("since"));
                option(&mut words, "--level", text("level"));
            }
            words.extend(text("name").filter(|_| what == "describe").map(|name| name.as_str().into()));
            what
        }
        "picture" if !list("files").is_empty() => {
            // A name is not taken for an option, and a single one not for a view.
            words.push(Word { text: "--out=sheet".into(), quoted: false });
            words.extend(list("files").into_iter().map(|file| Word { text: file, quoted: true }));
            "sheet".into()
        }
        "picture" => {
            let mut views = list("views");
            if views.is_empty() {
                views.extend(text("view").filter(|view| is_orbit(view)));
            }
            if views.len() > 1 || views.iter().any(|view| is_orbit(view)) {
                words.push(views.join(",").as_str().into());
                for (name, value) in [
                    ("--around", text("around")),
                    ("--crop", numbers("crop")),
                    ("--zoom", text("zoom")),
                    ("--fine", text("fine")),
                    ("--overlay", numbers("overlays").filter(|names| !names.is_empty())),
                    ("--pass", numbers("passes").filter(|names| !names.is_empty())),
                ] {
                    option(&mut words, name, value);
                }
                "sheet".into()
            } else {
                option(&mut words, "--view", views.first().cloned().or_else(|| text("view")));
                option(&mut words, "--eye", numbers("eye"));
                option(&mut words, "--target", numbers("target"));
                let framing = [("--frame", text("frame")), ("--thirds", text("thirds")), ("--lens", text("lens"))];
                framing.into_iter().for_each(|(name, value)| option(&mut words, name, value));
                // How much of somebody it shows. The picture is as large as usual.
                let of = text("size").filter(|size| crate::step::SIZES.contains(&size.as_str()));
                let size = text("size").filter(|_| of.is_none());
                option(&mut words, "--size", of);
                let part = [("--around", text("around")), ("--crop", numbers("crop")), ("--zoom", text("zoom"))];
                // The pixels of a part are those that `inspect` tells, in a picture of the usual size.
                let usual = part.iter().all(|(_, value)| value.is_none()).then(|| SIZE.into());
                part.into_iter().for_each(|(name, value)| option(&mut words, name, value));
                option(&mut words, "--size", size.or(usual));
                option(&mut words, "--fine", text("fine"));
                option(&mut words, "--overlay", numbers("overlays").filter(|names| !names.is_empty()));
                option(&mut words, "--pass", numbers("passes").filter(|names| !names.is_empty()));
                "shot".into()
            }
        }
        "kits" if args["update"] == true => "add".into(),
        "kits" if !list("add").is_empty() => {
            words.extend((args["force"] == true).then(|| "--force".into()));
            words.extend(list("add").iter().map(|name| name.as_str().into()));
            "add".into()
        }
        "kits" => {
            words.extend((args["sheet"] == true).then(|| "--sheet".into()));
            words.extend(text("words").iter().flat_map(|words| words.split_whitespace()).map(Word::from));
            "kits".into()
        }
        "recipes" => {
            words.extend(text("words").iter().flat_map(|words| words.split_whitespace()).map(Word::from));
            "recipes".into()
        }
        "check" if args["critic"] == true || args["look"] == true => {
            words.extend((args["look"] == true).then(|| "--look".into()));
            // A single word would be taken for a file.
            words.extend(text("script").map(|script| (script + "\n").as_str().into()));
            "critic".into()
        }
        "check" => {
            words.extend((args["types"] == true).then(|| "--types".into()));
            words.extend(text("model").into_iter().flat_map(|file| ["--model".into(), Word::from(file.as_str())]));
            "check".into()
        }
        "test" if text("accept").is_some() => {
            words.push("--again".into());
            words.extend(text("accept").filter(|file| file != "all").map(|file| file.as_str().into()));
            "record".into()
        }
        "test" if args["playtest"].is_number() => {
            words.extend(["--time".into(), args["playtest"].to_string().as_str().into()]);
            for (key, option) in [("scene", "--scene"), ("won", "--won"), ("compare", "--compare")] {
                words.extend(text(key).into_iter().flat_map(|value| [option.into(), value.as_str().into()]));
            }
            "playtest".into()
        }
        "test" => {
            words.extend(text("name").map(|name| name.as_str().into()));
            "test".into()
        }
        "watch" => {
            for key in ["scene", "skill", "seed", "limit", "games", "time"] {
                option(&mut words, &format!("--{key}"), text(key));
            }
            list("set").into_iter().for_each(|one| option(&mut words, "--set", Some(one)));
            "watch".into()
        }
        _ => return Err(Problem::usage(format!("there is no tool `{name}`"))),
    };
    Ok((command, words))
}

const ACTIONS: [&str; 7] = ["run", "restart", "wait", "quit", "list", "doctor", "new"];
const LOOKS: [&str; 12] =
    ["state", "describe", "ui", "inspect", "log", "stats", "scenes", "scenarios", "controls", "player", "hash", "list"];

/// The answer to a call: text, then the pictures themselves.
fn content(context: &mut Context, problem: Option<Problem>) -> Value {
    let mut text = context.take();
    // What is not done yet is no failure.
    let problem = problem.filter(|problem| !problem.is_told());
    if let Some(problem) = &problem {
        text.push_str(&problem.to_string());
    }
    let mut pictures = Vec::new();
    let mut add = |bytes: Vec<u8>| {
        let kind = if bytes.starts_with(b"\xff\xd8") { "image/jpeg" } else { "image/png" };
        pictures.push(json!({"type": "image", "data": base64(&bytes), "mimeType": kind}));
    };
    let mut files = std::mem::take(&mut context.pictures);
    if files.len() > PICTURES {
        // Shots go into one sheet. Films and sheets are some already, and would be too small to read in another.
        let shots: Vec<(String, PathBuf)> = std::mem::take(&mut context.shots);
        let (one, rest): (Vec<_>, Vec<_>) =
            files.into_iter().partition(|file| shots.iter().any(|(_, shot)| shot == file));
        files = rest;
        let named: Vec<(&str, PathBuf)> = shots.iter().map(|(name, file)| (name.as_str(), file.clone())).collect();
        if !one.is_empty() {
            match crate::pictures::sheet(&named, true).and_then(|sheet| sheet.bytes(PICTURE)) {
                Ok(bytes) => {
                    add(bytes);
                    text += &format!("\nthe {} shots come as one sheet; each file is as large as it was", one.len());
                }
                Err(problem) => text += &format!("\nthe shots do not come with this answer: {}", problem.cause),
            }
        }
    }
    for file in &files {
        // One that is too large for a client gets smaller.
        let large = file.metadata().is_ok_and(|data| data.len() > PICTURE as u64);
        let bytes = if large {
            Picture::read(file).and_then(|picture| picture.bytes(PICTURE))
        } else {
            std::fs::read(file).map_err(|e| Problem::file(file, &e))
        };
        match bytes {
            Ok(bytes) => add(bytes),
            Err(problem) => text += &format!("\n{} does not come with this answer: {}", file.display(), problem.cause),
        }
        if large {
            text += &format!("\n{} is smaller here than its file, which is too large to send", file.display());
        }
    }
    let parts: Vec<Value> = [json!({"type": "text", "text": text.trim_end()})].into_iter().chain(pictures).collect();
    json!({"content": parts, "isError": problem.is_some()})
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let byte = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for i in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * i)) as usize & 63];
            out.push(if i <= chunk.len() { letter as char } else { '=' });
        }
    }
    out
}

/// Few tools, because a client reads all of them at the start of every conversation.
fn tools(commands: &str) -> Value {
    let steps = help::ALL.split("\nSteps, ").nth(1).and_then(|rest| rest.split("\n\n").next()).unwrap_or_default();
    let steps = steps.split_once('\n').map_or(steps, |(_, steps)| steps);
    let known = if commands.is_empty() {
        String::new()
    } else {
        format!("\nCommands of the running game for `send`:\n{commands}")
    };
    let text = |about: &str| json!({"type": "string", "description": about});
    let flag = |about: &str| json!({"type": "boolean", "description": about});
    let number = |about: &str| json!({"type": "number", "description": about});
    let list = |kind: &str, about: &str| json!({"type": "array", "items": {"type": kind}, "description": about});
    let tool = |name: &str, about: String, only_looks: bool, required: &[&str], properties: Value| {
        let mut properties = properties;
        properties["timeout"] = number("Seconds until the call says how far it is instead of going on. 50 without it");
        properties["all"] = flag("Do not cut a long answer");
        json!({"name": name, "description": about, "annotations": {"readOnlyHint": only_looks, "openWorldHint": false},
            "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false}})
    };
    let folder = text("Folder of the game, when it is not the one of the server. It stays for later calls");
    json!([
        tool("game", "Build and start the game, held at its first tick, and play a script in it. `restart` after a change of the code: it goes on from the present state, and when the build fails the errors come back and the old game stays. An answer that is not done yet goes on by itself: `wait` brings its end.".into(), false, &["action"], json!({
            "action": {"type": "string", "enum": ACTIONS},
            "script": text("Steps to play when the game answers, as in `play`"),
            "scene": text("run: the scene to start with"),
            "seed": number("run: the seed of its random numbers"),
            "state": text("run: a file of `save` to go on from"),
            "window": flag("run: show a window, for a person"),
            "keep": text("run: when a forgotten game ends, such as 2h. 15m without it"),
            "name": text("new: the name of the game, which is also its folder"),
            "flat": flag("new: a game in two dimensions"),
            "start": text("new: begin with a finished small game, a piece of the group `start` of `kits`"),
            "options": text("More options as on the command line, such as `--release --bin NAME`, or `--no-gpu` for many games at once that take no pictures"),
            "folder": folder,
        })),
        tool("play", format!("Run steps in the game, separated by ; or lines, up to the first that fails. Pictures of `shot` come back too.\n{steps}{known}"), false, &[], json!({
            "script": text("Needed, except with `last`. Such as: send jump; step 20; expect player/on_floor == false; state player; shot"),
            "try": flag("Put everything back afterwards, and tell what the script has changed"),
            "film": flag("Show what happens meanwhile as one strip of pictures with their ticks: the moments that differ most, and only where something moves. The step `film` has options"),
            "last": text("Instead of a script: the same of what has happened already, such as 10s, also when a person has played it in the window"),
            "clip": flag("With `film` or `last`: also a video (mp4, without sound), as a path"),
            "motion": flag("Measure how it all moves meanwhile: trembling, sliding feet, jumps, late answers. No picture shows that"),
            "trace": flag("Tell what came of each key, click and command of the script (or of `last`) and where its way ends: for one that does nothing"),
            "record": text("Keep it as a recording in this file, such as tests/jump.replay"),
            "replace": flag("With `record`, when there is already such a file"),
            "won": flag("With `record`: keep it only if the game is won at the end, as `Game::playtest` tells it"),
        })),
        tool("look", "Read the game without changing it: values of the state by path, its types and commands (`describe`), widgets, what is visible, events and output (`log`), times of ticks (`stats`), settings and progress of the `player`.".into(), true, &[], json!({
            "what": {"type": "string", "enum": LOOKS, "description": "`state` without it"},
            "paths": list("string", "state: such as `player/health`. * matches within one key. Without paths an outline of all"),
            "depth": number("state: how many levels to show"),
            "full": flag("state: also the settings that have their default, which are only counted without it"),
            "name": text("describe: one type or part"),
            "since": number("log: only what happened after this tick"),
            "level": text("log: debug, info, warn or error"),
        })),
        tool("picture", "Look at the game: returns the picture itself, and its path.".into(), true, &[], json!({
            "view": text("A view of the game by its name, `orbit` for all sides, or one thing alone: `effect:fire` in moments of its life, `prefab:coin`, `model:fox`, `material:oak`"),
            "eye": list("number", "Instead: the place to look from, x y z"),
            "target": list("number", "and the place to look at"),
            "frame": text("Instead: an entity that a camera shall show well. It finds the place, and gives its lines for the scene"),
            "thirds": text("with `frame`: left or right, where it stands. In the middle without it"),
            "lens": number("with `frame`: in millimetres, such as 35"),
            "views": list("string", "Several views side by side in one picture"),
            "files": list("string", "Instead: pictures that exist on one sheet, each with its name, such as those of a test: paths, or a pattern like `shots/*.png`. No game has to run"),
            "overlays": list("string", "What to draw on top, such as `physics` or `names`"),
            "passes": list("string", "What the picture is made of, and what is wrong with it: `all`, or of beauty, albedo, normal, roughness, metallic, lighting, occlusion, depth, overdraw, wireframe"),
            "around": text("Only what is around this entity, large and sharp"),
            "crop": list("number", "Only this part, large and sharp: left, top, width and height in a picture of 1280x720, as in `rect` of `inspect`"),
            "zoom": number("So many times as large, for a part"),
            "fine": number("Smoother edges for a picture to show: the mean of so many, such as 16"),
            "size": text("1024x576 without it. With `frame`: close, medium, full or wide"),
        })),
        tool("kits", "Finished pieces for a game: characters, cameras, movements, materials, levels, sounds, systems, starting points. One line each; a name tells all about one with its picture and how to use it; `add` copies pieces into the game, where they can be changed.".into(), false, &[], json!({
            "words": text("What it should be, such as `sword fight`, a group such as `character`, or the name of one. Without it the names of all"),
            "sheet": flag("The pictures of those that fit, in one picture"),
            "add": list("string", "Instead: copy these pieces into the game, with what they need"),
            "force": flag("With `add`: also replace files that the game has changed"),
            "update": flag("Instead: bring the pieces of the game up to date with its engine"),
            "folder": folder,
        })),
        tool("recipes", "How games do what they need, such as a locked door, a dash, a boss with phases or high scores: the lines for the scene and the code with their places, tested. The best answer comes whole.".into(), true, &[], json!({
            "words": text("A question or some words, also those of other engines, such as `coroutine` or `NavMeshAgent`; the name of one; `ten things` for the lines that most games need. Without it the names of all"),
            "folder": folder,
        })),
        tool("check", "Find all mistakes at once: compiler errors and warnings, and scene and data files. With `critic` also what players would criticise. The running game is not touched.".into(), true, &[], json!({
            "types": flag("Only compile and parse, without starting the game"),
            "model": text("Instead: what a .glb file is like, also before it is in the game: size, front, origin, triangles, draws, pictures, mistakes with fixes"),
            "critic": flag("Instead: play the game in copies and judge it: placeholders, texts that cannot be read, silent actions, stiff figures, dead keys, menus, speed. With places, fixes and a picture"),
            "look": flag("Instead: measure light, colors and how the player stands out against assets/lookdev.toml, and tell what to change"),
            "script": text("What is played, as in `play`: fights, menus, the end. Without it `critic` plays by itself, and `look` as that file says"),
            "folder": folder,
        })),
        tool("test", "Run the tests of cargo, the scripts tests/*.play and the recordings tests/*.replay. Or let bots play the game.".into(), false, &[], json!({
            "name": text("Only what contains this"),
            "playtest": number("Instead, bots play the game for so many seconds and tell crashes, traps, dead ends, what nobody comes to, and how hard it is. 30 is a good start"),
            "scene": text("For playtest: begin only here"),
            "won": text("For playtest: when it is won, such as `page == Won`"),
            "compare": text("For playtest: other values of a table, such as `foe/harm=10,14`"),
            "accept": text("Instead, after a wanted change: a recording such as tests/jump.replay, or `all`. Tells what comes out differently, and takes that as right from now on"),
            "folder": folder,
        })),
        tool("watch", "A bot plays one game in seconds and tells it as a diary: who is hurt, falls or is beaten, what is taken, doors, waves, pages, the end, each with its tick, its place and the numbers that have changed. Comes with a picture of the moments that matter and a script that plays the same again. The way to see what a change of a level or a number does.".into(), false, &[], json!({
            "scene": text("Where it begins. The usual start without it"),
            "skill": text("beginner, average or good, which it is without it"),
            "seed": number("Another number is another game, and the same one is the same game again"),
            "set": list("string", "The state at the first tick, such as `choice/hero=mage`"),
            "limit": text("The longest game in game time, such as 2m. 5m without it"),
            "games": number("Instead of a diary: how so many games end, for each scene, skill and value. `scene` and `skill` can be lists then, such as `crypt,halls` and `all`, and values too: `choice/hero=mage,knight`"),
            "time": text("How long the bots may think, such as 1m. 30s without it"),
            "folder": folder,
        })),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_of_every_length() {
        for (text, expected) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg==")] {
            assert_eq!(base64(text.as_bytes()), expected);
        }
        assert_eq!(base64(&[0xff, 0xfe, 0xfd]), "//79");
    }

    #[test]
    fn an_argument_is_never_left_out() {
        let bad = |name: &str, args: Value, parts: [&str; 2]| {
            let problem = checked(name, &args).unwrap_err().to_string();
            assert!(parts.iter().all(|part| problem.contains(part)), "{problem}");
        };
        bad("play", json!({"script": "step", "try": "true"}), ["`try` has to be a boolean", "\"true\""]);
        bad("play", json!({"script": "step", "trry": true}), ["no argument `trry`", "did you mean `try`?"]);
        bad("play", json!({"script": "step", "try": true, "record": "a.replay"}), ["`try`", "`record`"]);
        bad("look", json!({"paths": "ball/at"}), ["`paths` has to be a list, each a string", "\"ball/at\""]);
        bad("look", json!({"what": "log", "paths": ["ball"]}), ["only for `state`", "`log` does not use it"]);
        bad("picture", json!({"views": ["a", "b"], "size": "9x9"}), ["`views`", "`size`"]);
        bad("picture", json!({"view": "orbit:hero", "size": "9x9"}), ["`orbit`", "`size`"]);
        bad("picture", json!({"eye": [1, "2", 3]}), ["`eye`", "each a number"]);
        bad("picture", json!({"crop": [1, 2, 3, 4], "around": "hero"}), ["`crop`", "`around`"]);
        bad("play", json!({"script": "step", "film": true, "motion": true}), ["`film`", "`motion`"]);
        bad("play", json!({"script": "step", "film": true, "trace": true}), ["`trace`", "`film`"]);
        bad("play", json!({"script": "step", "last": "5s"}), ["`last`", "`script`"]);
        bad("play", json!({"script": "step", "clip": true}), ["`clip`", "`film`"]);
        bad("game", json!({"action": "restart", "seed": 5}), ["`seed` is only for `run`", "`restart`"]);
        bad("kits", json!({"add": ["knight"], "words": "sword"}), ["`add`", "`words`"]);
        bad("kits", json!({"update": true, "add": ["knight"]}), ["`update`", "`add`"]);
        bad("game", json!(["run"]), ["have to be an object", "[\"run\"]"]);
        for (name, args) in [
            (
                "game",
                json!({"action": "restart", "seed": null, "scene": "", "window": false, "timeout": 5, "all": true}),
            ),
            ("game", json!({"action": "run", "keep": 60, "script": "step"})),
            ("look", json!({"since": 5, "what": "log", "paths": []})),
            ("test", Value::Null),
            ("kits", json!({"add": ["knight"], "force": true, "words": ""})),
        ] {
            checked(name, &args).unwrap();
        }
    }

    #[test]
    fn a_picture_that_stays_behind_is_named() {
        let folder = tempfile::tempdir().unwrap();
        let mut context = Context::new(folder.path().into(), None, PATIENCE);
        context.collect();
        let shot = Picture { width: 64, height: 36, pixels: vec![90; 64 * 36 * 3] };
        let seen = |context: &mut Context| {
            let content = content(context, None)["content"].as_array().unwrap().clone();
            (content.len() - 1, content[0]["text"].as_str().unwrap().to_owned())
        };
        for count in [PICTURES, PICTURES + 3] {
            for i in 0..count {
                let file = folder.path().join(format!("{i}.png"));
                shot.write(&file).unwrap();
                context.pictures.push(file.clone());
                context.shots.push((format!("tick {i}"), file));
            }
            // A film stays by itself, and one file is none.
            let (film, none) = (folder.path().join("film.png"), folder.path().join("none.png"));
            shot.write(&film).unwrap();
            context.pictures.extend([film, none]);
            let (pictures, text) = seen(&mut context);
            assert!(pictures == 2 && text.contains(&format!("the {count} shots come as one sheet")), "{text}");
            assert!(text.contains("none.png does not come"), "{text}");
        }
        // What no client takes gets smaller.
        let mut seed = 1_u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        };
        let large = Picture { width: 200, height: 100, pixels: (0..60_000).map(|_| noise()).collect() };
        assert!(large.bytes(20_000).unwrap().len() <= 20_000 && large.bytes(200_000).unwrap().len() > 50_000);
    }

    #[test]
    fn calls_become_commands() {
        let line = |name: &str, args: Value| {
            let (command, words) = command(name, &args).unwrap();
            [command].into_iter().chain(words.into_iter().map(|word| word.text)).collect::<Vec<_>>().join("|")
        };
        assert_eq!(
            line("game", json!({"action": "run", "seed": 5, "window": true, "script": "step 5; shot"})),
            "run|--seed|5|--window|step 5; shot"
        );
        assert_eq!(line("play", json!({"script": "step", "try": true})), "try|step\n");
        assert_eq!(line("play", json!({"script": "step", "motion": true})), "motion|step\n");
        assert_eq!(line("play", json!({"script": "press a", "trace": true})), "trace|press a\n");
        assert_eq!(line("play", json!({"last": "5s", "trace": true})), "trace|--last|5s");
        assert_eq!(line("play", json!({"script": "step", "film": true})), "film|step\n");
        assert_eq!(line("play", json!({"script": "step", "film": true, "clip": true})), "film|--clip|step\n");
        assert_eq!(line("play", json!({"last": "5s", "clip": true, "script": ""})), "film|--clip|--last|5s");
        assert!(command("play", &json!({})).unwrap_err().cause.contains("`script`"));
        assert_eq!(line("check", json!({"critic": true, "script": "step"})), "critic|step\n");
        assert_eq!(line("check", json!({"critic": true})), "critic");
        assert_eq!(line("check", json!({"look": true, "script": "step"})), "critic|--look|step\n");
        assert_eq!(line("check", json!({"look": true})), "critic|--look");
        assert!(checked("check", &json!({"look": true, "model": "a.glb"})).is_err());
        assert!(checked("check", &json!({"script": "step"})).is_err());
        assert!(checked("check", &json!({"critic": true, "types": true})).is_err());
        assert_eq!(line("look", json!({"paths": ["a", "b"], "depth": 2})), "state|--depth|2|a|b");
        assert_eq!(line("look", json!({"paths": ["a"], "full": true})), "state|--full|a");
        assert_eq!(line("test", json!({"accept": "tests/a.replay"})), "record|--again|tests/a.replay");
        assert_eq!(line("test", json!({"accept": "all"})), "record|--again");
        assert_eq!(
            line("picture", json!({"eye": [0, 2, 5.5], "overlays": ["physics"]})),
            "shot|--eye|0,2,5.5|--size|1024x576|--overlay|physics"
        );
        assert_eq!(line("picture", json!({"views": ["a", "b"]})), "sheet|a,b");
        assert_eq!(line("picture", json!({"passes": ["all"], "around": "a"})), "shot|--around|a|--pass|all");
        assert_eq!(line("picture", json!({"view": "orbit", "around": "a"})), "sheet|orbit|--around|a");
        assert_eq!(line("picture", json!({"view": "orbiter"})), "shot|--view|orbiter|--size|1024x576");
        assert_eq!(
            line("picture", json!({"frame": "hero", "size": "close", "thirds": "left", "lens": 50})),
            "shot|--frame|hero|--thirds|left|--lens|50|--size|close|--size|1024x576"
        );
        assert_eq!(line("picture", json!({"files": ["shots/*.png"]})), "sheet|--out=sheet|shots/*.png");
        assert_eq!(line("picture", json!({"around": "hero", "zoom": 2})), "shot|--around|hero|--zoom|2");
        assert_eq!(line("picture", json!({"size": "8x8", "fine": 16})), "shot|--size|8x8|--fine|16");
        assert_eq!(line("picture", json!({"crop": [4, 8, 32, 18]})), "shot|--crop|4,8,32,18");
        assert_eq!(line("kits", json!({"words": "sword fight", "sheet": true})), "kits|--sheet|sword|fight");
        assert_eq!(line("kits", json!({"add": ["a/b", "c"], "force": true})), "add|--force|a/b|c");
        assert_eq!(line("kits", json!({"update": true})), "add");
        assert_eq!(line("recipes", json!({"words": "door key"})), "recipes|door|key");
        assert_eq!(
            line("watch", json!({"scene": "crypt", "seed": 3, "set": ["choice/hero=mage", "gold=5"]})),
            "watch|--scene|crypt|--seed|3|--set|choice/hero=mage|--set|gold=5"
        );
        assert_eq!(
            line("game", json!({"action": "new", "name": "hold", "start": "shooter"})),
            "new|hold|--start|shooter"
        );
        assert!(command("game", &json!({"action": "fly"})).is_err() && command("fly", &json!({})).is_err());
    }
}
