//! The files in the folder of a game that tell Claude Code, Cursor and Codex to start `agentengine mcp`.
//!
//! `new` writes them, so that nobody has to set up anything, and `mcp --setup` does it in an older game. What somebody
//! else has written into them stays.
use crate::out::Context;
use crate::problem::{Kind, Problem, Result};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// The name of the server, and of the program that it is.
const NAME: &str = "agentengine";
const CLAUDE: &str = ".mcp.json";
const CURSOR: &str = ".cursor/mcp.json";
const CODEX: &str = ".codex/config.toml";
const FIX: &str = "`agentengine mcp --setup` in the folder of these files names the program where it is now";

/// What stands in the files after `write`.
pub struct Done {
    pub text: Vec<String>,
    /// Those that could not be written, and what to do by hand.
    problems: Vec<Problem>,
}

/// `mcp --setup`.
pub fn run(context: &mut Context) -> Result<()> {
    let done = write(&context.folder);
    let value = json!({"said": done.text, "problems": done.problems.iter().map(Problem::to_value).collect::<Vec<_>>()});
    let bad = done.problems.len();
    context.answer(done.said(), &value, "");
    if bad == 0 { Ok(()) } else { Err(Problem::no("not every client will find the server")) }
}

impl Done {
    pub fn said(&self) -> Vec<String> {
        self.text.iter().cloned().chain(self.problems.iter().map(ToString::to_string)).collect()
    }
}

/// Write the three files, or add the server to those that are there.
pub fn write(folder: &Path) -> Done {
    let command = command();
    let (mut ready, mut problems) = (Vec::new(), Vec::new());
    for name in [CLAUDE, CURSOR, CODEX] {
        let file = folder.join(name);
        let old = match fs::read_to_string(&file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Ok(text) => text,
            Err(e) => {
                problems.push(Problem::file(&file, &e));
                continue;
            }
        };
        let new = if name == CODEX { codex(&old, &command) } else { client(&old, name, &command) };
        match new {
            Ok(new) => {
                let folder = file.parent().unwrap_or(folder);
                let done =
                    if new == old { Ok(()) } else { fs::create_dir_all(folder).and_then(|()| fs::write(&file, new)) };
                match done {
                    Ok(()) => ready.push(name),
                    Err(e) => problems.push(Problem::file(&file, &e)),
                }
            }
            Err(why) => {
                let lines = if name == CODEX { table(&command) } else { entry(name, &command).to_string() };
                problems.push(
                    Problem::new(Kind::No, format!("{name} stays as it is: {why}"))
                        .fix(format!("add the server `{NAME}` to it by hand: {}", lines.trim().replace('\n', "; "))),
                );
            }
        }
    }
    let mut text = Vec::new();
    if !ready.is_empty() {
        text.push(format!(
            "{} give an agent that starts here the same commands as tools (MCP); it may ask once for permission",
            ready.join(", ")
        ));
        if command != NAME {
            text.push(format!("`{NAME}` is not in the PATH, so they name {command}, which only this computer has"));
        }
    }
    Done { text, problems }
}

/// What the files here say: whether it is well, in one line, and what to do if it is not. `None` without files.
pub fn state(folder: &Path) -> Option<(String, &'static str)> {
    let near =
        folder.ancestors().find(|folder| [CLAUDE, CURSOR, CODEX].iter().any(|name| folder.join(name).is_file()))?;
    let said = [CLAUDE, CURSOR, CODEX].into_iter().filter_map(|name| {
        let text = fs::read_to_string(near.join(name)).ok()?;
        let servers = if name == CODEX {
            serde_json::to_value(text.parse::<toml::Table>().ok()?.remove("mcp_servers")?).ok()?
        } else {
            serde_json::from_str::<Value>(&text).ok()?.get("mcpServers")?.clone()
        };
        let own = &servers[own(&servers)?];
        Some((name, own["command"].as_str()?.to_owned()))
    });
    let (good, bad): (Vec<_>, Vec<_>) = said.partition(|(_, command)| works(command));
    let names = |list: &[(&str, String)]| list.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ");
    match bad.first() {
        Some((_, command)) => Some((format!("{}: `{command}` is not there", names(&bad)), FIX)),
        None if good.is_empty() => None,
        None => Some((format!("{} in {}", names(&good), near.display()), "")),
    }
}

/// The name of this program, or its whole path when nobody finds it by its name.
fn command() -> String {
    match std::env::current_exe() {
        Ok(own) if !works(NAME) => own.to_string_lossy().into_owned(),
        _ => NAME.into(),
    }
}

/// Whether a client can start this.
fn works(command: &str) -> bool {
    let is_there = |path: PathBuf| path.is_file() || path.with_extension(std::env::consts::EXE_EXTENSION).is_file();
    if command.contains(['/', '\\']) {
        return is_there(command.into());
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|folder| is_there(folder.join(command)))
}

/// The name of the entry that starts this program, whatever somebody has called it.
fn own(servers: &Value) -> Option<&str> {
    let starts = |server: &Value| {
        let command = server["command"].as_str().unwrap_or_default();
        command.rsplit(['/', '\\']).next().is_some_and(|name| name.trim_end_matches(".exe") == NAME)
    };
    servers.as_object()?.iter().find(|(name, server)| *name == NAME || starts(server)).map(|(name, _)| name.as_str())
}

fn entry(file: &str, command: &str) -> Value {
    // Cursor does not start a server in the folder of the project.
    let args = if file == CURSOR { json!(["-C", "${workspaceFolder}", "mcp"]) } else { json!(["mcp"]) };
    json!({"command": command, "args": args})
}

/// The file of Claude Code or Cursor with the server in it.
fn client(text: &str, file: &str, command: &str) -> std::result::Result<String, String> {
    let mut all = match text.trim() {
        "" => json!({}),
        text => serde_json::from_str(text).map_err(|e| format!("it is no JSON ({e})"))?,
    };
    let servers = all.as_object_mut().map(|all| all.entry("mcpServers").or_insert_with(|| json!({})));
    let servers = servers.filter(|servers| servers.is_object()).ok_or("its `mcpServers` is no object")?;
    match own(servers).map(str::to_owned) {
        // One with an address in place of a command is what somebody wants.
        Some(name) if servers[&name]["command"].as_str().is_none_or(works) => return Ok(text.to_owned()),
        Some(name) => servers[&name]["command"] = command.into(),
        None => servers[NAME] = entry(file, command),
    }
    Ok(format!("{all:#}\n"))
}

fn table(command: &str) -> String {
    // An answer can take 50 s, and Codex gives up after 60.
    format!("[mcp_servers.{NAME}]\ncommand = {command:?}\nargs = [\"mcp\"]\ntool_timeout_sec = 120\n")
}

/// The file of Codex with the server in it. It is changed as text, because comments are lost otherwise.
fn codex(text: &str, command: &str) -> std::result::Result<String, String> {
    let servers = |text: &str| {
        let table = text.parse::<toml::Table>().map_err(|e| format!("it is no TOML ({})", e.message()))?;
        let servers = table.get("mcp_servers").map(serde_json::to_value).transpose().map_err(|e| e.to_string())?;
        Ok::<Value, String>(servers.unwrap_or_default())
    };
    let old = servers(text)?;
    let new = match own(&old) {
        Some(name) if old[name]["command"].as_str().is_none_or(works) => return Ok(text.to_owned()),
        Some(name) => {
            let (head, line) = (format!("[mcp_servers.{name}]"), format!("command = {command:?}"));
            let mut inside = false;
            let lines = text.lines().map(|old| {
                let old = old.trim_end();
                inside = if old.starts_with('[') { old == head } else { inside };
                let is_it = inside && old.split('=').next().is_some_and(|key| key.trim() == "command");
                if is_it { line.clone() } else { old.to_owned() }
            });
            lines.collect::<Vec<_>>().join("\n") + "\n"
        }
        None if text.trim().is_empty() => table(command),
        None => format!("{}\n\n{}", text.trim_end(), table(command)),
    };
    let done = servers(&new).ok().filter(|new| own(new).is_some_and(|name| new[name]["command"] == command));
    done.map(|_| new).ok_or_else(|| "its `mcp_servers` is written in a way that this program does not change".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that is there on every computer, and one that is on none.
    fn here() -> String {
        std::env::current_exe().unwrap().to_string_lossy().into_owned()
    }
    const GONE: &str = "/no/agentengine";

    #[test]
    fn a_file_keeps_what_others_have_written() {
        let old = "{\"note\": 1, \"mcpServers\": {\"b\": {\"command\": \"x\"}, \"a\": {\"url\": \"y\"}}}";
        let new = client(old, CLAUDE, NAME).unwrap();
        let value: Value = serde_json::from_str(&new).unwrap();
        assert_eq!(value["mcpServers"][NAME], json!({"command": NAME, "args": ["mcp"]}));
        let place = |what: &str| new.find(what).unwrap();
        assert!(place("note") < place("\"b\"") && place("\"b\"") < place("\"a\"") && place("\"a\"") < place(NAME));

        let old = "# mine\nmodel = \"m\"\n\n[mcp_servers.docs]\ncommand = \"x\" # theirs\n";
        let new = codex(old, "C:\\a b\\agentengine.exe").unwrap();
        assert!(new.starts_with(old), "{new}");
        let table: toml::Table = new.parse().unwrap();
        assert_eq!(table["mcp_servers"][NAME]["command"].as_str(), Some("C:\\a b\\agentengine.exe"));
        // Once more changes nothing, whatever the server is called.
        let mine = client("", CURSOR, &here()).unwrap().replace("\"agentengine\"", "\"game\"");
        assert!(mine.contains("${workspaceFolder}"));
        let gone = mine.replace(&json!(here()).to_string(), &json!(GONE).to_string());
        assert_eq!(client(&gone, CURSOR, &here()).unwrap(), mine);
        assert_eq!(codex(&table_of(&here()), GONE).unwrap(), table_of(&here()));
    }
    fn table_of(command: &str) -> String {
        format!("# mine\n{}\n[other]\ncommand = 1\n", table(command))
    }

    #[test]
    fn a_program_that_has_moved_is_named_again() {
        assert_eq!(codex(&table_of(GONE), &here()).unwrap(), table_of(&here()));
        let folder = tempfile::tempdir().unwrap();
        assert!(state(folder.path()).is_none());
        fs::write(folder.path().join(CLAUDE), client("", CLAUDE, GONE).unwrap()).unwrap();
        let (found, fix) = state(folder.path()).unwrap();
        assert_eq!((found.as_str(), fix), (".mcp.json: `/no/agentengine` is not there", FIX));
        assert!(write(folder.path()).problems.is_empty());
        let (found, fix) = state(folder.path()).unwrap();
        assert!(found.starts_with(".mcp.json, .cursor/mcp.json, .codex/config.toml in ") && fix.is_empty(), "{found}");
    }

    #[test]
    fn a_file_that_nobody_can_read_stays() {
        assert!(client("{ // mine\n}", CLAUDE, NAME).is_err() && client("{\"mcpServers\": []}", CLAUDE, NAME).is_err());
        assert!(codex("a = = 1", NAME).is_err() && codex("mcp_servers = { a = { command = \"b\" } }", NAME).is_err());
    }
}
