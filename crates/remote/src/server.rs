//! The side of the game: a thread that accepts connections and one for each of
//! them. They only pass requests on; [`SimPort`] and [`RenderPort`] answer.
mod port;
mod render;
mod sim;
mod watch;

pub use render::{Input, Picture, RenderPort, RenderSide};
pub use sim::{Brief, Flow, SimPort, SimSide};

use crate::entry::{Entry, folder};
use crate::lines::{Lines, Next};
use crate::{ANSWER_LIMIT, Crash, PROTOCOL, REQUEST_LIMIT};
use agentengine_core::{Fault, Result, Tick};
use port::{Inbox, Outbox, Reply};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The first line has to arrive within this time and size.
const GREETING: Duration = Duration::from_secs(2);
const GREETING_LIMIT: usize = 1 << 12;
/// How often a waiting connection looks whether its client or the game is gone.
const PULSE: Duration = Duration::from_millis(100);
/// How long a client may leave an answer unread.
const PATIENCE: Duration = Duration::from_secs(10);
const CONNECTIONS: usize = 32;
/// Rises with every part of a long answer, see [`works`].
static WORK: AtomicU64 = AtomicU64::new(0);

/// Say that this game gets on with something that takes long, such as judging itself. Whoever waits for the answer asks
/// `alive` meanwhile, and gives it more time.
pub fn works() {
    WORK.fetch_add(1, Ordering::Relaxed);
}

/// How long `alive` watches whether the simulation gets on.
const GLANCE: Duration = Duration::from_millis(150);
/// Whoever starts a game for a while sets this variable to a number of seconds. When nobody has been
/// connected for so long, the game ends. It is no field of `Options`, since the tool decides it.
pub const KEEP: &str = "AGENTENGINE_KEEP";
/// Whoever starts a game and expects no picture sets this variable. The game may then open the graphics card only for the
/// first one. Its answers are the same.
pub const LATE_CARD: &str = "AGENTENGINE_LATE_CARD";

pub struct Options {
    /// The worktree. The file with the port and the token goes to its `.x/run`.
    pub root: PathBuf,
    /// Tells clients what they talk to, for example the commit.
    pub build: String,
}

/// Listens until it is dropped, which also removes the file. So the game has to
/// return from `main` and not call `std::process::exit` before that.
pub struct Server {
    shared: Arc<Shared>,
    address: SocketAddr,
}

struct Shared {
    root: PathBuf,
    entry: Entry,
    sim: Outbox,
    render: Outbox,
    status: Arc<Status>,
    connections: AtomicUsize,
    /// When a client last wanted something.
    heard: Mutex<Instant>,
    /// The last requests that changed something, for a crash.
    requests: Mutex<VecDeque<String>>,
}

/// What the ports and the connections know of each other.
#[derive(Default)]
struct Status {
    closing: AtomicBool,
    held: AtomicBool,
    /// The last tick that the simulation has shown.
    tick: AtomicU64,
    /// Rises whenever the simulation gets on.
    beat: AtomicU64,
    panic: Mutex<Option<Crash>>,
}

impl Status {
    /// Only the thread of the simulation calls this, so nothing is lost between the two halves.
    #[inline]
    fn note(&self, tick: Tick) {
        self.tick.store(tick.0, Ordering::Release);
        self.beat.store(self.beat.load(Ordering::Relaxed).wrapping_add(1), Ordering::Release);
    }
}

impl Server {
    /// Listen on a port of this computer that the system chooses. The ports go
    /// to the simulation thread and the render thread. Requests to a port that
    /// was dropped are refused, so a game without a window drops the second.
    pub fn start(options: Options, name: &str) -> Result<(Self, SimPort, RenderPort)> {
        let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
        if name.is_empty() || name.starts_with('.') || !name.chars().all(plain) {
            return Err(Fault::new(format!("`{name}` cannot name a game")).fix("use letters, digits, - and _"));
        }
        let pid = std::process::id();
        let path = folder(&options.root).join(format!("{name}-{pid}.json"));
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        let started = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
        let (name, build, token) = (name.to_owned(), options.build, token()?);
        let entry = Entry { name, pid, port: address.port(), started, build, token, path };
        let status = Arc::new(Status::default());
        let (sim, sim_inbox) = Inbox::new();
        let (render, render_inbox) = Inbox::new();
        let shared = Arc::new(Shared {
            root: options.root,
            entry,
            sim,
            render,
            status: status.clone(),
            connections: AtomicUsize::new(0),
            heard: Mutex::new(Instant::now()),
            requests: Mutex::default(),
        });
        let own = shared.clone();
        thread::Builder::new().name("remote".into()).spawn(move || accept(&listener, &own))?;
        let server = Self { shared, address };
        let written = server.shared.entry.write();
        written.map_err(|e| Fault::new(e.to_string()).at(server.shared.entry.path.to_string_lossy(), 0))?;
        watch::panics(&server.shared);
        let keep = std::env::var(KEEP).ok().and_then(|text| text.parse().ok()).filter(|seconds| *seconds > 0);
        if let Some(seconds) = keep {
            let own = server.shared.clone();
            let end = move || watch::end_when_forgotten(own, Duration::from_secs(seconds));
            thread::Builder::new().name("remote keep".into()).spawn(end)?;
        }
        Ok((server, SimPort::new(sim_inbox, status), RenderPort::new(render_inbox)))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.entry.remove();
        self.shared.status.closing.store(true, Ordering::Release);
        // Wakes the thread that accepts, which then ends and closes the port.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_secs(1));
        // Let the answers out, such as the one to `quit`. A client that does
        // not read cannot delay the end for longer than this.
        let until = Instant::now() + Duration::from_secs(1);
        while self.shared.connections.load(Ordering::Acquire) > 0 && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

/// 128 random bits.
fn token() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|e| Fault::new(format!("no random numbers: {e}")))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    for stream in listener.incoming() {
        if shared.status.closing.load(Ordering::Acquire) {
            return;
        }
        let Ok(stream) = stream else {
            // Such as too many open files. That can pass.
            thread::sleep(Duration::from_millis(50));
            continue;
        };
        if shared.connections.load(Ordering::Acquire) >= CONNECTIONS {
            continue;
        }
        shared.connections.fetch_add(1, Ordering::AcqRel);
        let connection = Connection(shared.clone());
        // When there is no thread, the connection is dropped and so closed.
        let _ = thread::Builder::new().name("remote client".into()).spawn(move || connection.run(stream));
    }
}

/// Who says no: a side of the game, or the server because there is no such side.
enum Refusal {
    Side(Fault),
    Nobody(Fault),
}

/// Counted while it exists.
struct Connection(Arc<Shared>);

impl Drop for Connection {
    fn drop(&mut self) {
        self.0.connections.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Connection {
    /// Every error means that the client is gone, and ends the connection.
    fn run(&self, stream: TcpStream) -> Option<()> {
        let mut lines = Lines::new(stream, GREETING_LIMIT, PATIENCE).ok()?;
        // No answer to a stranger, and no hint what was wrong.
        let hello = self.greeting(&mut lines)?;
        lines.send(&hello, ANSWER_LIMIT).ok()?;
        lines.limit = REQUEST_LIMIT;
        loop {
            let (id, request) = match lines.next(PULSE).ok()? {
                Next::Line(line) => read(&line),
                Next::Later if self.closing() => return None,
                // Whoever stays connected is still there, and has more to ask when something else is done.
                Next::Later => {
                    self.heard();
                    continue;
                }
                Next::TooLong => {
                    (Value::Null, Err(Fault::new(format!("a line can have at most {REQUEST_LIMIT} bytes"))))
                }
                Next::End => return None,
            };
            let mut answer = match request {
                Err(fault) => json!({"id": id, "error": fault}),
                Ok((verb, args)) => match self.answer(&verb, args, &mut lines)? {
                    (tick, Ok(value)) => json!({"id": id, "tick": tick.0, "ok": value}),
                    (tick, Err(Refusal::Side(fault))) => json!({"id": id, "tick": tick.0, "error": fault}),
                    // Nobody is there to answer. A panic is the likely reason.
                    (tick, Err(Refusal::Nobody(fault))) => {
                        let panic = self.0.status.panic.lock().unwrap_or_else(|e| e.into_inner());
                        let crash = panic.as_ref().map_or(Value::Null, Crash::to_value);
                        json!({"id": id, "tick": tick.0, "error": fault, "crash": crash})
                    }
                },
            };
            self.heard();
            let size = lines.send(&answer, ANSWER_LIMIT).ok()?;
            if size > ANSWER_LIMIT {
                let cause = format!("the answer has {size} bytes, at most {ANSWER_LIMIT} can be sent");
                let fault = Fault::new(cause).fix("ask for a smaller part");
                answer = json!({"id": answer["id"], "tick": answer["tick"], "error": fault});
                lines.send(&answer, ANSWER_LIMIT).ok()?;
            }
        }
    }

    fn closing(&self) -> bool {
        self.0.status.closing.load(Ordering::Acquire)
    }

    fn heard(&self) {
        *self.0.heard.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }

    /// Whether the simulation gets on. It is answered here, so also when the simulation is stuck.
    fn alive(&self) -> Value {
        let status = &self.0.status;
        let beat = || status.beat.load(Ordering::Acquire).wrapping_add(WORK.load(Ordering::Relaxed));
        let before = beat();
        let until = Instant::now() + GLANCE;
        while beat() == before && Instant::now() < until {
            thread::sleep(Duration::from_millis(1));
        }
        let now = beat();
        let moves = now != before;
        // What it does since then is the reason if it does not move.
        let requests: Vec<String> =
            self.0.requests.lock().map(|list| list.iter().cloned().collect()).unwrap_or_default();
        json!({"tick": status.tick.load(Ordering::Acquire), "moves": moves, "beat": now, "requests": requests})
    }

    /// The answer to a first line with the right token.
    fn greeting(&self, lines: &mut Lines) -> Option<Value> {
        let Next::Line(line) = lines.next(GREETING).ok()? else { return None };
        let hello: Value = serde_json::from_slice(&line).ok()?;
        let entry = &self.0.entry;
        (hello["token"] == entry.token.as_str()).then(|| {
            json!({"id": hello["id"], "ok": {
                "name": entry.name, "pid": entry.pid, "build": entry.build, "started": entry.started,
                "protocol": PROTOCOL, "held": self.0.status.held.load(Ordering::Acquire),
            }})
        })
    }

    /// Ask the side of the game that knows the verb. `None` when the client is gone.
    fn answer(&self, verb: &str, args: Value, lines: &mut Lines) -> Option<(Tick, Result<Value, Refusal>)> {
        let Shared { sim, render, .. } = &*self.0;
        self.heard();
        watch::remember(&self.0, verb, &args);
        match verb {
            "alive" => return Some((Tick(self.0.status.tick.load(Ordering::Acquire)), Ok(self.alive()))),
            // For a game that is stuck and cannot take `quit`. The end of the connection is the answer.
            "kill" => {
                self.0.entry.remove();
                std::process::exit(1);
            }
            _ => {}
        }
        // A verb that is not listed belongs to the game, and either side may know it.
        let sides: &[_] = if RenderPort::VERBS.contains(&verb) {
            &[(render, "renderer")]
        } else if SimPort::VERBS.contains(&verb) {
            &[(sim, "simulation")]
        } else {
            &[(sim, "simulation"), (render, "renderer")]
        };
        let fault = Fault::new(format!("unknown verb `{verb}`"));
        let mut refusal = Refusal::Side(fault.fix(format!("those of every game are {}", SimPort::VERBS.join(", "))));
        for (side, name) in sides {
            match self.ask(side, verb, args.clone(), lines)? {
                Reply::Here(tick, result) => return Some((tick, result.map_err(Refusal::Side))),
                Reply::Unknown => {}
                Reply::Absent if sides.len() > 1 => {}
                Reply::Absent => refusal = Refusal::Nobody(Fault::new(format!("this game runs without a {name}"))),
                Reply::Never => {
                    refusal = Refusal::Nobody(Fault::new(format!("the {name} ended before it answered `{verb}`")));
                    break;
                }
                Reply::Later => {
                    refusal = Refusal::Nobody(Fault::new("the game is ending"));
                    break;
                }
            }
        }
        Some((Tick::default(), Err(refusal)))
    }

    /// Wait for one side. `Later` means that the game ends before that.
    fn ask(&self, side: &Outbox, verb: &str, args: Value, lines: &mut Lines) -> Option<Reply> {
        let Some(waiting) = side.send(verb, args) else {
            return Some(Reply::Absent);
        };
        if std::ptr::eq(side, &self.0.render) {
            self.0.sim.nudge();
        }
        loop {
            match waiting.reply(PULSE) {
                Reply::Later if self.closing() => return Some(Reply::Later),
                Reply::Later if lines.ended() => return None,
                Reply::Later => self.heard(),
                reply => return Some(reply),
            }
        }
    }
}

/// The number of a request, null when it has none, and then its verb and arguments.
fn read(line: &[u8]) -> (Value, Result<(String, Value)>) {
    let fault =
        |cause: String| Err(Fault::new(cause).fix(r#"send lines such as {"id": 1, "verb": "hash", "args": {}}"#));
    let mut request: Value = match serde_json::from_slice(line) {
        Ok(request) => request,
        Err(error) => return (Value::Null, fault(format!("this line is not JSON: {error}"))),
    };
    if !request["id"].is_u64() {
        return (Value::Null, fault("a request needs a whole number as `id`".into()));
    }
    let id = request["id"].take();
    match request["verb"].as_str().map(str::to_owned) {
        Some(verb) => (id, Ok((verb, request["args"].take()))),
        None => (id, fault("a request needs a text as `verb`".into())),
    }
}
