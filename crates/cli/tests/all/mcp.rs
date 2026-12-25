//! A session as a client of the Model Context Protocol has it.
use crate::helper::{Project, says, wait_until};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

pub struct Client {
    child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<Value>,
    last: u64,
}

impl Client {
    pub fn start(game: &Project) -> Self {
        let mut child = game.command(&["mcp"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (send, lines) = channel();
        let out = BufReader::new(child.stdout.take().unwrap());
        // Every line has to be JSON, or the client would give up.
        std::thread::spawn(move || {
            out.lines().try_for_each(|line| send.send(serde_json::from_str(&line.unwrap()).unwrap()))
        });
        Self { input: child.stdin.take(), child, lines, last: 0 }
    }
    fn write(&mut self, message: &Value) {
        writeln!(self.input.as_mut().unwrap(), "{message}").unwrap();
    }
    fn send(&mut self, method: &str, params: Value) -> u64 {
        self.last += 1;
        self.write(&json!({"jsonrpc": "2.0", "id": self.last, "method": method, "params": params}));
        self.last
    }
    fn next(&self) -> Value {
        self.lines.recv_timeout(Duration::from_secs(90)).expect("an answer")
    }
    fn ask(&mut self, method: &str, params: Value) -> Value {
        let id = self.send(method, params);
        let answer = self.next();
        assert_eq!(answer["id"], id, "{answer}");
        answer
    }
    /// The text of a tool, whether it failed, and how many pictures came with it.
    pub fn tool(&mut self, name: &str, args: Value) -> (String, bool, usize) {
        let answer = self.ask("tools/call", json!({"name": name, "arguments": args}));
        let parts = answer["result"]["content"].as_array().unwrap();
        let begins = |part: &Value| match part["mimeType"].as_str() {
            Some("image/png") => "iVBOR",
            _ => "/9j/",
        };
        let pictures = parts
            .iter()
            .filter(|part| part["type"] == "image" && part["data"].as_str().unwrap().starts_with(begins(part)))
            .count();
        (parts[0]["text"].as_str().unwrap().to_owned(), answer["result"]["isError"] == true, pictures)
    }
}

/// Nothing that a client writes ends the server or stays without an answer.
#[test]
fn the_protocol_has_an_answer_for_everything() {
    let folder = Project::empty();
    let mut client = Client::start(&folder);
    let mut raw = |line: &[u8]| {
        client.input.as_mut().unwrap().write_all(line).unwrap();
        client.next()["error"]["code"].clone()
    };
    assert_eq!(raw(b"{\"id\": 1, \"method\": \"p\xffng\"}\n"), -32700);
    assert_eq!(raw(b"[{\"jsonrpc\": \"2.0\", \"id\": 1, \"method\": \"ping\"}]\n"), -32600);
    let error = client.ask("tools/call", json!({"name": "fly"}))["error"].clone();
    assert_eq!(error["code"], -32602);
    says(error["message"].as_str().unwrap(), &["no tool \"fly\"", "\"play\""]);
    assert_eq!(client.ask("server/discover", json!({}))["error"]["code"], -32601);

    // Since 2026-07-28 there is no `initialize`, and each request says its version.
    let meta = |version: &str| json!({"io.modelcontextprotocol/protocolVersion": version, "io.modelcontextprotocol/clientCapabilities": {}});
    let new = |mut params: Value| {
        params["_meta"] = meta("2026-07-28");
        params
    };
    let found = client.ask("server/discover", new(json!({})))["result"].clone();
    assert_eq!((&found["resultType"], &found["supportedVersions"]), (&json!("complete"), &json!(["2026-07-28"])));
    assert_eq!(found["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "agentengine");
    assert!(found["ttlMs"].is_u64() && found["cacheScope"].is_string() && found["capabilities"]["tools"].is_object());
    let tools = client.ask("tools/list", new(json!({})))["result"].clone();
    assert!(tools["resultType"] == "complete" && tools["ttlMs"].is_u64() && tools["tools"].is_array(), "{tools}");
    let said = client.ask("tools/call", new(json!({"name": "look", "arguments": {}})))["result"].clone();
    assert_eq!((&said["resultType"], &said["isError"]), (&json!("complete"), &json!(true)));
    let error = client.ask("tools/list", json!({"_meta": meta("1900-01-01")}))["error"].clone();
    assert_eq!((&error["code"], &error["data"]["requested"]), (&json!(-32022), &json!("1900-01-01")));
    assert!(error["data"]["supported"].as_array().unwrap().contains(&json!("2026-07-28")));
    let mut poor = meta("2026-07-28");
    poor.as_object_mut().unwrap().remove("io.modelcontextprotocol/clientCapabilities");
    assert_eq!(client.ask("tools/list", json!({"_meta": poor}))["error"]["code"], -32602);
}

#[test]
fn a_session() {
    let game = Project::new();
    let mut client = Client::start(&game);
    let hello = client.ask(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}),
    );
    assert_eq!(
        (&hello["result"]["protocolVersion"], &hello["result"]["serverInfo"]["name"]),
        (&json!("2025-06-18"), &json!("agentengine"))
    );
    client.write(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    assert_eq!(client.ask("ping", Value::Null)["result"], json!({}));
    let tools = client.ask("tools/list", json!({}))["result"]["tools"].clone();
    let names: Vec<&str> = tools.as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["game", "play", "look", "picture", "kits", "recipes", "check", "test", "watch"]);
    assert!(tools.as_array().unwrap().iter().all(|tool| tool["inputSchema"]["type"] == "object"));
    assert_eq!(client.ask("resources/list", json!({}))["error"]["code"], -32601);
    client.input.as_mut().unwrap().write_all(b"no json\n").unwrap();
    assert_eq!(client.next()["error"]["code"], -32700);

    let (said, failed, _) = client.tool("play", json!({"script": "step"}));
    assert!(failed, "{said}");
    says(&said, &["no game runs"]);
    // The commands of the game come with its start, once.
    let (mut said, mut failed, mut pictures) =
        client.tool("game", json!({"action": "run", "seed": 5, "script": "step 30; state seed; shot"}));
    // When nothing of the engine is built yet.
    while said.contains("not done yet after ") {
        (said, failed, pictures) = client.tool("game", json!({"action": "wait"}));
    }
    assert_eq!((failed, pictures), (false, 1), "{said}");
    says(
        &said,
        &["held at tick 0", "seed = 5", ".png", "commands for `send`", "// Only from the floor.\n", "\"jump\""],
    );
    let (said, ..) = client.tool("game", json!({"action": "restart"}));
    assert!(said.contains("held at tick 30") && !said.contains("commands"), "{said}");
    // And with the list of tools, for a client that asks later.
    let tools = client.ask("tools/list", json!({}));
    says(tools["result"]["tools"][1]["description"].as_str().unwrap(), &["until PATH", "Only from the floor."]);

    assert_eq!(
        client.tool("play", json!({"script": "send jump; step 5; state ball/on_floor", "try": true})).0,
        "tick 35\nball/on_floor = false\nback at tick 30"
    );
    says(
        &client.tool("play", json!({"script": "send jump; step 60", "record": "tests/a.replay"})).0,
        &["tests/a.replay"],
    );
    says(&client.tool("look", json!({"paths": ["ball/at", "coins/*"]})).0, &["ball/at = 0\ncoins/far = {at: 3}"]);
    says(&client.tool("look", json!({"what": "log", "level": "info"})).0, &["the ball lands"]);
    assert_eq!(client.tool("picture", json!({"eye": [3, 0, 0], "overlays": ["physics"]})).2, 1);
    assert_eq!(client.tool("picture", json!({"views": ["ball", "far"]})).2, 1);
    let (said, _, pictures) = client.tool("picture", json!({"files": [".x/shots/*.png"]}));
    assert!(pictures == 1 && said.contains("/.x/shots/sheet.png ("), "{said}");
    says(&client.tool("test", json!({})).0, &["ok: 1 test of cargo, 1 script, 1 recording passed"]);
    says(&client.tool("check", json!({"types": true})).0, &["ok: the code compiles"]);
    let (said, failed, _) = client.tool("play", json!({"script": "step", "try": "yes"}));
    assert!(failed && said.contains("`try` has to be a boolean"), "{said}");
    // Without `replace` a recording stays as it is.
    let again = json!({"script": "step", "record": "tests/a.replay"});
    says(&client.tool("play", again.clone()).0, &["already exists", "`--replace`"]);
    let mut again = again;
    again["replace"] = true.into();
    says(&client.tool("play", again).0, &["tests/a.replay"]);

    // A build that takes longer than the call is no failure.
    game.write("build.rs", "fn main() { std::thread::sleep(std::time::Duration::from_secs(3)); }\n");
    let (said, failed, _) =
        client.tool("game", json!({"action": "restart", "script": "repeat 5 { shot; step }", "timeout": 1}));
    assert!(!failed, "{said}");
    says(&said, &["not done yet after ", "nothing is wrong", "`game` with the action `wait`"]);
    let (said, failed, pictures) = client.tool("game", json!({"action": "wait"}));
    assert_eq!((failed, pictures), (false, 1), "{said}");
    says(&said, &["ball goes on without a window", ".png", "the 5 shots come as one sheet"]);

    // A cancelled call gets no answer, and the next one does.
    let long = client.send("tools/call", json!({"name": "play", "arguments": {"script": "step 1000000000"}}));
    std::thread::sleep(Duration::from_millis(300));
    client.write(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": long}}));
    let (said, failed, _) = client.tool("look", json!({"what": "hash"}));
    assert!(!failed && said.contains("hash "), "{said}");

    // The end of the client is the end of its games.
    let pid = game.games()[0];
    client.input = None;
    wait_until("the server ends", || client.child.try_wait().unwrap().is_some());
    assert!(!game.games().contains(&pid));
}
