//! A small complete game without a window: a ball on a spring that commands
//! push. A client can also start it as a process of its own.
#![allow(dead_code, reason = "each test program uses a part of it")]
use agentengine_core::{Fault, Result, Tick};
use agentengine_remote::*;
use agentengine_sim::{Clock, Driver, Simulation};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{JoinHandle, sleep, spawn};
use std::time::{Duration, Instant};

pub const BUILD: &str = "test build";
/// The ball bursts when it gets this name.
pub const BURST: &str = "burst";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Ball {
    pub name: String,
    pub at: f64,
    pub speed: f64,
    /// How often it was pushed, by the name of who did it.
    pub pushes: BTreeMap<String, i64>,
}

impl Default for Ball {
    fn default() -> Self {
        Self { name: "red".into(), at: 1.0, speed: 0.0, pushes: BTreeMap::new() }
    }
}

/// A game decides how it names the parts of its state. Here a path is a list of keys, and `*` stands
/// for any characters within one of them.
impl Ball {
    fn all(&self, pattern: &str) -> Vec<(String, Value)> {
        let mut found = vec![(String::new(), json!(self))];
        for step in pattern.split('/') {
            let below = |(path, value): (String, Value)| {
                let parts = value.as_object().cloned().unwrap_or_default();
                let join = move |key: String| if path.is_empty() { key } else { format!("{path}/{key}") };
                parts.into_iter().filter(|(key, _)| fits(step, key)).map(move |(key, value)| (join(key), value))
            };
            found = found.into_iter().flat_map(below).collect();
        }
        found
    }
    fn get(&self, path: &str) -> Result<Value> {
        let mut value = json!(self);
        for step in path.split('/').filter(|_| !path.is_empty()) {
            let keys = value.as_object().map(|parts| parts.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
            value = value.get(step).cloned().ok_or_else(|| {
                Fault::new(format!("there is no `{step}`")).fix(format!("use one of: {}", keys.join(", ")))
            })?;
        }
        Ok(value)
    }
    fn set_text(&mut self, path: &str, text: &str) -> Result<()> {
        let value: Value = serde_json::from_str(text).unwrap_or_else(|_| text.into());
        let mut new = json!(self);
        match path.split_once('/') {
            Some(("pushes", who)) if value.is_null() => {
                new["pushes"].as_object_mut().and_then(|all| all.remove(who));
            }
            Some(("pushes", who)) => new["pushes"][who] = value,
            _ => {
                self.get(path)?;
                new[path] = value;
            }
        }
        let new: Self = serde_json::from_value(new).map_err(|e| Fault::new(format!("{path}: {e}")))?;
        if new.name.len() > 12 {
            return Err(Fault::new("name: at most 12 characters"));
        }
        *self = new;
        Ok(())
    }
}

fn fits(pattern: &str, key: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == key,
        Some((start, rest)) => key
            .strip_prefix(start)
            .is_some_and(|key| (0..=key.len()).any(|i| key.get(i..).is_some_and(|end| fits(rest, end)))),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Push {
    by: String,
    force: f64,
}

/// `Driver` lends its simulation only for reading, so the game keeps a second
/// handle for `set`.
#[derive(Clone)]
pub struct World(Arc<Mutex<Ball>>);

impl World {
    pub fn ball(&self) -> MutexGuard<'_, Ball> {
        self.0.lock().unwrap()
    }
}

impl Simulation for World {
    type Command = Push;

    fn restore(_seed: u64, state: &[u8]) -> Result<Self> {
        Ok(Self(Arc::new(Mutex::new(serde_json::from_slice(state).map_err(|e| Fault::new(e.to_string()))?))))
    }
    fn save(&self) -> Vec<u8> {
        serde_json::to_vec(&*self.ball()).unwrap()
    }
    fn step(&mut self, _tick: Tick, commands: &[Push]) {
        let mut ball = self.0.lock().unwrap();
        assert!(ball.name != BURST, "the ball burst");
        for push in commands {
            ball.speed += push.force;
            *ball.pushes.entry(push.by.clone()).or_default() += 1;
        }
        ball.speed -= ball.at * 0.5 * Tick::DT;
        ball.at += ball.speed * Tick::DT;
    }
    fn state_hash(&self) -> u64 {
        // FNV-1a, which is the same on every computer.
        self.save()
            .iter()
            .fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3))
    }
    fn write_command(push: &Push, out: &mut Vec<u8>) {
        out.extend(push.force.to_le_bytes());
        out.extend(push.by.as_bytes());
    }
    fn read_command(bytes: &[u8]) -> Result<Push> {
        let (force, by) = bytes.split_first_chunk().ok_or_else(|| Fault::new("a push needs a force"))?;
        Ok(Push { force: f64::from_le_bytes(*force), by: String::from_utf8_lossy(by).into_owned() })
    }
}

/// Owns the state on the thread of the simulation.
pub struct Game {
    pub driver: Driver<World>,
    clock: Clock,
    world: World,
    /// What the renderer sees: the tick and the place of the ball.
    screen: Arc<Mutex<(Tick, f64)>>,
    log: VecDeque<(Tick, Value)>,
    times: VecDeque<Duration>,
    quit: bool,
    /// A push that the game itself makes at each of these ticks.
    pub script: Vec<u64>,
    /// How long it takes to look at the state.
    pub slow: Duration,
}

impl Game {
    pub fn new(rate: u32) -> Self {
        let world = World(Arc::new(Mutex::new(Ball::default())));
        Self {
            // `simulate` decides when to step, so the clock of the driver stands still.
            driver: Driver::new(world.clone(), Tick(0), Clock::default()),
            clock: Clock::new(rate, 8),
            world,
            screen: Arc::default(),
            log: VecDeque::new(),
            times: VecDeque::new(),
            quit: false,
            script: Vec::new(),
            slow: Duration::ZERO,
        }
    }
}

impl SimSide for Game {
    fn tick(&self) -> Tick {
        self.driver.tick()
    }
    fn step(&mut self) {
        let next = self.driver.tick().next();
        if self.script.contains(&next.0) {
            self.driver.send(Push { by: "script".into(), force: 0.25 });
        }
        let began = Instant::now();
        let before = self.world.ball().at;
        self.driver.step();
        let after = self.world.ball().at;
        if (before < 0.0) != (after < 0.0) {
            self.log.push_back((self.driver.tick(), json!({"crossed": after})));
        }
        self.times.push_back(began.elapsed());
        self.log.drain(..self.log.len().saturating_sub(1000));
        self.times.drain(..self.times.len().saturating_sub(1000));
        self.publish();
    }
    fn publish(&mut self) {
        *self.screen.lock().unwrap() = (self.driver.tick(), self.world.ball().at);
    }
    fn hash(&self) -> u64 {
        self.driver.sim().state_hash()
    }
    fn state(&self, path: &str) -> Result<Vec<(String, Value)>> {
        sleep(self.slow);
        let ball = self.world.ball();
        if path.contains('*') {
            return Ok(ball.all(path));
        }
        Ok(vec![(path.to_owned(), ball.get(path)?)])
    }
    fn set(&mut self, path: &str, text: &str) -> Result<()> {
        self.world.ball().set_text(path, text)
    }
    fn send(&mut self, command: &Value) -> Result<()> {
        let push = &command["push"];
        let force = push.as_f64().ok_or_else(|| Fault::new(format!("a push needs a number, not {push}")))?;
        let by = command["by"].as_str().unwrap_or("client").to_owned();
        self.driver.send(Push { by, force });
        Ok(())
    }
    fn record(&mut self) -> Result<()> {
        self.driver.record(0, 1);
        Ok(())
    }
    fn finish(&mut self) -> Result<Vec<u8>> {
        self.driver.finish().map(|replay| replay.to_bytes()).ok_or_else(|| Fault::new("no recording"))
    }
    fn log(&mut self, since: Tick) -> Vec<(Tick, Value)> {
        self.log.iter().filter(|(tick, _)| *tick > since).cloned().collect()
    }
    fn times(&self) -> Vec<Duration> {
        self.times.iter().copied().collect()
    }
    fn scenarios(&self) -> Vec<String> {
        vec!["rest".into(), "high".into()]
    }
    fn scenario(&mut self, name: &str) -> Result<()> {
        let at = match name {
            "rest" => 0.0,
            "high" => 100.0,
            _ => return Err(Fault::new(format!("there is no scenario `{name}`"))),
        };
        *self.world.ball() = Ball { at, ..Ball::default() };
        Ok(())
    }
    fn quit(&mut self) -> Result<()> {
        self.quit = true;
        Ok(())
    }
    fn other(&mut self, verb: &str, args: &Value) -> Option<Result<Value>> {
        match verb {
            // As if the game had ended the recording for a reason of its own.
            "lose recording" => Some(Ok(self.driver.finish().is_some().into())),
            "paint" => Some(Ok(json!({"painted": args["color"]}))),
            // Takes as long as a very slow tick.
            "nap" => {
                sleep(Duration::from_millis(args["ms"].as_u64()?));
                Some(Ok(Value::Null))
            }
            _ => None,
        }
    }
}

/// Look again and again until it is so. The limit is far beyond what a slow and busy computer needs.
pub fn wait_until(what: &str, mut so: impl FnMut() -> bool) {
    let began = Instant::now();
    while !so() {
        assert!(began.elapsed() < Duration::from_secs(30), "waited in vain: {what}");
        sleep(Duration::from_millis(5));
    }
}

/// Writes down what it was asked instead of drawing.
pub struct Screen {
    seen: Arc<Mutex<(Tick, f64)>>,
    pub inputs: Vec<Input>,
}

impl RenderSide for Screen {
    fn tick(&self) -> Tick {
        self.seen.lock().unwrap().0
    }
    fn shot(&mut self, file: &mut File, size: Option<[u32; 2]>) -> Result<()> {
        let at = self.seen.lock().unwrap().1;
        Ok(write!(file, "ball at {at}, size {size:?}")?)
    }
    fn sheet(&mut self, file: &mut File, views: &[String]) -> Result<()> {
        Ok(file.write_all(views.join(",").as_bytes())?)
    }
    fn reload(&mut self) -> Vec<Fault> {
        vec![Fault::new("unknown word `thurst`").at("data/ball.toml", 3)]
    }
    fn frame(&self) -> Vec<(String, Duration)> {
        vec![("sky".into(), Duration::from_micros(1500)), ("ball".into(), Duration::from_micros(250))]
    }
    fn input(&mut self, input: Input) -> Result<()> {
        if matches!(&input, Input::Key { name, .. } if name.len() > 1) {
            return Err(Fault::new("this keyboard has only letters"));
        }
        self.inputs.push(input);
        Ok(())
    }
    fn other(&mut self, verb: &str, _args: &Value) -> Option<Result<Value>> {
        (verb == "inputs").then(|| Ok(format!("{:?}", self.inputs).into()))
    }
}

/// The game on its threads, with its server.
pub struct Running {
    pub root: PathBuf,
    pub name: String,
    /// `None` when the game is over. It ends before the threads that it talks to.
    server: Option<Server>,
    stop: Arc<AtomicBool>,
    simulation: Option<JoinHandle<Game>>,
    renderer: Option<JoinHandle<()>>,
}

impl Running {
    pub fn start(root: &Path, name: &str, mut game: Game, window: bool) -> Self {
        let options = Options { root: root.to_owned(), build: BUILD.into() };
        let (server, mut sim, mut render) = Server::start(options, name).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let renderer = window.then(|| {
            let (stop, mut screen) = (stop.clone(), Screen { seen: game.screen.clone(), inputs: Vec::new() });
            spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    render.serve(&mut screen);
                    sleep(Duration::from_millis(1));
                }
            })
        });
        let own = stop.clone();
        let simulation = spawn(move || {
            simulate(&mut game, &mut sim, &own);
            game
        });
        let (root, name) = (root.to_owned(), name.to_owned());
        Self { root, name, server: Some(server), stop, simulation: Some(simulation), renderer }
    }

    pub fn entry(&self) -> Entry {
        entries(&self.root).into_iter().find(|entry| entry.name == self.name).expect("the game has a file")
    }

    pub fn client(&self) -> Client {
        self.entry().connect().unwrap().expect("the game is running")
    }

    /// Wait until a client has ended the game, and take it back.
    pub fn wait(mut self) -> std::thread::Result<Game> {
        self.simulation.take().unwrap().join()
    }

    pub fn stop(mut self) -> Game {
        self.stop.store(true, Ordering::Release);
        self.simulation.take().unwrap().join().unwrap()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        drop(self.server.take());
        let simulation = self.simulation.take().map(JoinHandle::join);
        let renderer = self.renderer.take().map(JoinHandle::join);
        if !std::thread::panicking() {
            simulation.into_iter().for_each(|end| drop(end.unwrap()));
            renderer.into_iter().for_each(|end| end.unwrap());
        }
    }
}

/// The loop of the simulation, like the one of `agentengine_sim::Worker` but with a
/// call of `serve` before every tick.
fn simulate(game: &mut Game, port: &mut SimPort, stop: &AtomicBool) {
    let mut last = Instant::now();
    while !stop.load(Ordering::Acquire) && !game.quit {
        let now = Instant::now();
        // One step at least, so that `serve` is called also while no tick is due.
        let due = game.clock.advance(now - last).steps;
        last = now;
        for tick in 0..due.max(1) {
            if port.serve(game) == Flow::Hold {
                last = Instant::now();
                break;
            }
            if tick < due {
                game.step();
            }
        }
        sleep(game.clock.wait().saturating_sub(last.elapsed()));
    }
}
