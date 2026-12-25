//! The side of a tool that talks to a running game.
use crate::lines::{Lines, Next, deadline};
use crate::{ANSWER_LIMIT, Crash, Entry, PROTOCOL, REQUEST_LIMIT};
use serde_json::{Value, json};
use std::fmt;
use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, TcpStream};
use std::time::{Duration, Instant};

/// Windows needs two seconds to notice that nobody listens on a port.
const REACH: Duration = Duration::from_secs(4);
/// The game greets on a thread of its own, even while the simulation is busy.
const GREETING: Duration = Duration::from_secs(3);

/// Why there is no answer. It has the parts of `agentengine_core::Fault`, whose
/// crate would double the time to build a command line tool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Failure {
    pub file: String,
    pub line: u64,
    pub cause: String,
    pub fix: String,
}

impl Failure {
    fn new(cause: impl Into<String>, fix: &str) -> Self {
        Self { cause: cause.into(), fix: fix.into(), ..Self::default() }
    }

    fn read(value: &Value) -> Self {
        let text = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
        Self { file: text("file"), line: value["line"].as_u64().unwrap_or(0), cause: text("cause"), fix: text("fix") }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.cause)
    }
}

impl std::error::Error for Failure {}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// The tick that the game was at.
    pub tick: u64,
    pub value: Value,
}

/// Why a game does not answer any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// The connection is closed: the game has ended or is about to.
    Ended,
    /// No answer within [`Client::timeout`]. A later request can still get one.
    Silent,
}

/// A connection to one game.
pub struct Client {
    lines: Lines,
    entry: Entry,
    last: u64,
    /// How long to wait for an answer.
    pub timeout: Duration,
    /// A client holds the simulation still.
    pub held: bool,
    /// After a failure: whether it is the game that is gone, and not a refusal.
    pub lost: Option<Lost>,
    /// After a failure: the panic behind it.
    pub crash: Option<Crash>,
}

impl Entry {
    /// `None` when the game is gone; its file is then removed.
    pub fn connect(&self) -> Result<Option<Client>, Failure> {
        let address = (Ipv4Addr::LOCALHOST, self.port).into();
        let stream = match TcpStream::connect_timeout(&address, REACH) {
            Ok(stream) => stream,
            // A game listens until its process ends or it removes the file itself.
            Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
                self.remove();
                return Ok(None);
            }
            Err(e) => return Err(Failure::new(format!("cannot reach {} (process {}): {e}", self.name, self.pid), "")),
        };
        match self.greet(stream) {
            Ok(client) => Ok(Some(client)),
            // Another program may have been given the port since.
            Err(_) if !self.has_process() => {
                self.remove();
                Ok(None)
            }
            Err(failure) => Err(failure),
        }
    }

    fn greet(&self, stream: TcpStream) -> Result<Client, Failure> {
        let silent = |e: io::Error| Failure::new(format!("{} (process {}): {e}", self.name, self.pid), "");
        let lines = Lines::new(stream, ANSWER_LIMIT, GREETING).map_err(silent)?;
        let entry = self.clone();
        let mut client = Client { lines, entry, last: 0, timeout: GREETING, held: false, lost: None, crash: None };
        let hello = client.ask(json!({"token": self.token, "protocol": PROTOCOL}))?.value;
        if hello["protocol"] != PROTOCOL {
            let cause = format!("{} speaks protocol {}, and this tool {PROTOCOL}", self.name, hello["protocol"]);
            return Err(Failure::new(cause, "build the game and the tool from the same commit"));
        }
        client.held = hello["held"] == true;
        client.timeout = Duration::from_secs(30);
        Ok(client)
    }
}

impl Client {
    /// Ask one thing and wait for the answer. `args` is an object, or null.
    pub fn call(&mut self, verb: &str, args: Value) -> Result<Answer, Failure> {
        self.ask(json!({"verb": verb, "args": args}))
    }

    fn ask(&mut self, mut request: Value) -> Result<Answer, Failure> {
        self.last += 1;
        (self.lost, self.crash) = (None, None);
        request["id"] = self.last.into();
        let until = deadline(self.timeout);
        // When a game ends, its last words can still be read after a failed write.
        let sent = self.lines.send(&request, REQUEST_LIMIT);
        if let Ok(size) = sent
            && size > REQUEST_LIMIT
        {
            return Err(Failure::new(format!("the request has {size} bytes, at most {REQUEST_LIMIT} can be sent"), ""));
        }
        self.receive(until, sent.err())
    }

    /// Wait for the answer to the last call once more, after a [`Lost::Silent`].
    pub fn again(&mut self) -> Result<Answer, Failure> {
        (self.lost, self.crash) = (None, None);
        self.receive(deadline(self.timeout), None)
    }

    fn receive(&mut self, until: Instant, mut broken: Option<io::Error>) -> Result<Answer, Failure> {
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let line = match self.lines.next(left) {
                Ok(Next::Line(line)) => line,
                Ok(Next::Later) => {
                    self.lost = Some(Lost::Silent);
                    let cause = format!("{} did not answer within {} s", self.entry.name, self.timeout.as_secs());
                    return Err(Failure::new(cause, "it may be stuck, or the work needs more time"));
                }
                Ok(Next::TooLong) => return Err(Failure::new("the answer is too long", "ask for a smaller part")),
                Ok(Next::End) => return Err(self.ended(broken.take())),
                Err(e) => return Err(self.ended(Some(e))),
            };
            let answer: Value = serde_json::from_slice(&line)
                .map_err(|e| Failure::new(format!("{} sent a damaged line: {e}", self.entry.name), ""))?;
            let failed = answer.get("error");
            // Without a number the game could not read this request.
            if answer["id"] != self.last && !(answer["id"].is_null() && failed.is_some()) {
                continue;
            }
            return match failed {
                Some(error) => {
                    self.crash = Crash::parse(&answer["crash"]);
                    Err(Failure::read(error))
                }
                None => Ok(Answer { tick: answer["tick"].as_u64().unwrap_or(0), value: answer["ok"].clone() }),
            };
        }
    }

    fn ended(&mut self, error: Option<io::Error>) -> Failure {
        self.lost = Some(Lost::Ended);
        self.crash = self.entry.crash();
        let why = error.map(|e| format!(": {e}")).unwrap_or_default();
        Failure::new(format!("{} closed the connection{why}", self.entry.name), "")
    }

    /// Wait until the game is gone, as after `quit`. False when it is not in time.
    pub fn wait_for_end(&mut self) -> bool {
        let until = deadline(self.timeout);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.lines.next(left) {
                Ok(Next::Later) => return false,
                Ok(Next::End) | Err(_) => return true,
                Ok(_) => {}
            }
        }
    }
}
