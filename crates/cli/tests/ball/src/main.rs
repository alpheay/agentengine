//! A small game for the tests of `agentengine`: a ball that jumps on a floor and takes coins. It speaks
//! the whole contract between that program and a game, and does on request what a game should not:
//! panic, hang, or never come up.
mod picture;

use agentengine_core::{Fault, Result, Tick};
use agentengine_reflect::{Reflect, Shapes, Value, find, json, load, meant, outline, parse, save, state_hash, write};
use agentengine_remote::{Compare, Flow, Meant, Options, Server, SimSide};
use agentengine_sim::{Clock, Driver, Recorder, Replay, Simulation, check, first_difference};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A save of another format is refused.
const FORMAT: u64 = 1;
const JUMP: f64 = 3.0;

#[derive(Reflect, Clone)]
#[reflect(default)]
pub struct State {
    pub ball: Ball,
    pub coins: BTreeMap<String, Coin>,
    /// How often somebody clicked on the button.
    pub clicks: i64,
    pub seed: u64,
    pub pushed_by: By,
}

#[derive(Reflect, Clone, Default)]
pub enum By {
    #[default]
    Nobody,
    You,
    TheWind,
}

#[derive(Reflect, Clone)]
#[reflect(default)]
pub struct Ball {
    pub name: String,
    /// Metres from the left.
    pub at: f64,
    pub speed: f64,
    #[reflect(min = 0)]
    pub height: f64,
    pub rise: f64,
    pub on_floor: bool,
}

#[derive(Reflect, Clone)]
pub struct Coin {
    pub at: f64,
}

impl Default for State {
    fn default() -> Self {
        let coins = [("near", 0.5), ("far", 3.0)].map(|(name, at)| (name.to_owned(), Coin { at }));
        Self { ball: Ball::default(), coins: coins.into(), pushed_by: By::Nobody, clicks: 0, seed: 0 }
    }
}

impl Default for Ball {
    fn default() -> Self {
        Self { name: "red".into(), at: 0.0, speed: 0.0, height: 1.0, rise: 0.0, on_floor: false }
    }
}

#[derive(Reflect)]
pub enum Command {
    /// Only from the floor.
    Jump,
    /// Metres per second, more to the right.
    Push(f64),
    Move {
        x: f64,
        y: f64,
    },
    /// The game panics.
    Burst,
    /// A tick that never ends.
    Hang,
    /// A tick that takes long.
    Nap {
        ms: u64,
    },
}

impl Simulation for State {
    type Command = Command;

    fn restore(_seed: u64, bytes: &[u8]) -> Result<Self> {
        let (state, notes) = load(bytes)?;
        notes.iter().for_each(|note| eprintln!("note: {note}"));
        Ok(state)
    }
    fn save(&self) -> Vec<u8> {
        save(self)
    }
    fn step(&mut self, _tick: Tick, commands: &[Command]) {
        let ball = &mut self.ball;
        for command in commands {
            match command {
                Command::Jump if ball.on_floor => ball.rise = JUMP,
                Command::Jump => {}
                Command::Push(speed) => {
                    ball.speed += speed;
                    self.pushed_by = By::You;
                }
                Command::Move { x, y } => (ball.at, ball.height) = (ball.at + x, ball.height + y),
                Command::Burst => burst(&ball.name),
                Command::Hang => search_without_end(),
                Command::Nap { ms } => std::thread::sleep(Duration::from_millis(*ms)),
            }
        }
        ball.rise -= 9.81 * Tick::DT;
        ball.height = (ball.height + ball.rise * Tick::DT).max(0.0);
        ball.on_floor = ball.height == 0.0;
        if ball.on_floor {
            ball.rise = 0.0;
        }
        ball.at += ball.speed * Tick::DT;
        self.coins.retain(|_, coin| ball.at < coin.at);
    }
    fn state_hash(&self) -> u64 {
        state_hash(self)
    }
    fn write_command(command: &Command, out: &mut Vec<u8>) {
        out.extend(command.to_save().to_string().bytes());
    }
    fn read_command(bytes: &[u8]) -> Result<Command> {
        parse(&agentengine_reflect::serde_json::from_slice(bytes).map_err(|e| Fault::new(e.to_string()))?)
    }
}

fn burst(name: &str) {
    panic!("the {name} ball burst");
}

fn search_without_end() {
    let mut steps = 0_u64;
    while std::hint::black_box(true) {
        steps = std::hint::black_box(steps.wrapping_add(1));
    }
}

struct Game {
    driver: Driver<State>,
    /// What the renderer sees.
    screen: Arc<Mutex<(Tick, State)>>,
    log: Vec<(Tick, Value)>,
    times: Vec<Duration>,
    root: PathBuf,
    over: bool,
}

impl Game {
    fn put(&mut self, state: State, tick: Tick) {
        self.driver = Driver::new(state, tick, Clock::default());
        self.publish();
    }
    fn note(&mut self, level: &str, text: &str) {
        self.log.push((self.driver.tick(), json!({"level": level, "text": text})));
    }
    fn open(&mut self, name: &str) -> Result<()> {
        if name == "endless" {
            std::thread::sleep(Duration::from_secs(3600));
        }
        let state = scene(&scenes().join(format!("{name}.toml")))?;
        self.put(state, self.driver.tick());
        Ok(())
    }
}

fn scenes() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scenes")
}

fn scene(path: &Path) -> Result<State> {
    let file = path.display().to_string();
    let text = std::fs::read_to_string(path)
        .map_err(|e| Fault::new(format!("{e}")).at(&file, 0).fix("`scenes` lists those that there are"))?;
    let value: Value = toml::from_str(&text).map_err(|e| Fault::new(e.message().to_owned()).at(&file, 1))?;
    parse(&value).map_err(|fault| fault.at(&file, 1))
}

fn names() -> Vec<PathBuf> {
    let mut all: Vec<_> = std::fs::read_dir(scenes()).into_iter().flatten().flatten().map(|file| file.path()).collect();
    all.sort();
    all
}

impl SimSide for Game {
    fn tick(&self) -> Tick {
        self.driver.tick()
    }
    fn step(&mut self) {
        let began = Instant::now();
        let (floor, coins) = (self.driver.sim().ball.on_floor, self.driver.sim().coins.len());
        self.driver.step();
        let state = self.driver.sim();
        let (landed, taken) = (!floor && state.ball.on_floor, coins > state.coins.len());
        if landed {
            self.note("info", "the ball lands");
            self.note("debug", "a thud");
        }
        if taken {
            self.note("warn", "a coin is gone");
        }
        self.times.insert(0, began.elapsed());
        self.times.truncate(600);
        self.publish();
    }
    fn publish(&mut self) {
        *self.screen.lock().unwrap() = (self.driver.tick(), self.driver.sim().clone());
    }
    fn hash(&self) -> u64 {
        self.driver.sim().state_hash()
    }
    fn state(&self, path: &str) -> Result<Vec<(String, Value)>> {
        find(self.driver.sim(), path)
    }
    fn meant(&self, path: &str, compare: Compare, text: &str) -> Result<Meant> {
        let name = meant(self.driver.sim(), path, text, compare == Compare::In)?;
        Ok(Meant { variant: name.is_some(), text: name.unwrap_or_else(|| text.to_owned()) })
    }
    fn outline(&self, path: &str, depth: usize) -> Result<Vec<(String, Value)>> {
        outline(self.driver.sim(), path, depth)
    }
    fn describe(&self, about: &str) -> Result<String> {
        let mut shapes = Shapes::default();
        Command::describe(&mut shapes);
        if about != "commands" {
            State::describe(&mut shapes);
        }
        Ok(shapes.text())
    }
    fn save(&self) -> Result<Vec<u8>> {
        let state = self.driver.sim().to_save();
        Ok(json!({"format": FORMAT, "tick": self.driver.tick().0, "state": state}).to_string().into_bytes())
    }
    fn load(&mut self, bytes: &[u8]) -> Result<()> {
        let save: Value =
            agentengine_reflect::serde_json::from_slice(bytes).map_err(|e| Fault::new(format!("no save: {e}")))?;
        if save["format"] != FORMAT {
            return Err(Fault::new(format!("a save of format {}, not {FORMAT}", save["format"])).fix("start anew"));
        }
        let state = State::restore(0, save["state"].to_string().as_bytes())?;
        self.put(state, Tick(save["tick"].as_u64().unwrap_or(0)));
        Ok(())
    }
    fn set(&mut self, path: &str, text: &str) -> Result<()> {
        write(self.driver.sim_mut(), path, text)
    }
    fn send(&mut self, command: &Value) -> Result<()> {
        self.driver.send(parse(command)?);
        Ok(())
    }
    fn record(&mut self) -> Result<()> {
        self.driver.record(self.driver.sim().seed, 1);
        Ok(())
    }
    fn standing(&self) -> Value {
        // Whoever has all coins has won.
        let end = if self.driver.sim().coins.is_empty() { "won" } else { "running" };
        json!({"end": end, "end_since": self.driver.tick().0})
    }
    fn finish(&mut self) -> Result<Vec<u8>> {
        self.driver.finish().map(|replay| replay.to_bytes()).ok_or_else(|| Fault::new("nothing is recorded"))
    }
    fn log(&mut self, since: Tick) -> Vec<(Tick, Value)> {
        self.log.iter().filter(|(tick, _)| *tick > since || since.0 == 0).cloned().collect()
    }
    fn times(&self) -> Vec<Duration> {
        self.times.clone()
    }
    fn quit(&mut self) -> Result<()> {
        println!("goodbye");
        self.over = true;
        Ok(())
    }
    fn other(&mut self, verb: &str, args: &Value) -> Option<Result<Value>> {
        let name = args["name"].as_str().unwrap_or_default();
        Some(match verb {
            "ui" => Ok(format!("menu\n  start  button \"{} clicks\"", self.driver.sim().clicks).into()),
            "act" if args["path"] == "menu/start" && args["act"] == "click" => {
                self.driver.sim_mut().clicks += 1;
                Ok(Value::Null)
            }
            "act" => Err(Fault::new(format!("there is no widget {}", args["path"])).fix("use one of: menu/start")),
            "scenes" => Ok(names().iter().filter_map(|file| file.file_stem()?.to_str()).collect()),
            "scene" => self.open(name).map(|()| Value::Null),
            "reload_scenes" => {
                let faults = names().into_iter().filter_map(|file| scene(&file).err()).map(
                    |fault| json!({"file": fault.file, "line": fault.line, "cause": fault.cause, "fix": fault.fix}),
                );
                Ok(json!({"errors": faults.collect::<Vec<_>>()}))
            }
            "controls" => Ok(json!(["space", "left", "right"])),
            // It lets one tick pass, and then another one.
            "bot" => {
                self.step();
                let text = ["a bot that is `good` has won after 0 s", "    3   0:00  won"];
                Ok(match args["ticks"].is_null() {
                    true => json!({"steps": 2, "end": "won", "quiet": false, "text": text}),
                    false => json!({"steps": 1, "unfinished": true}),
                })
            }
            "where" => {
                let late = std::env::var_os(agentengine_remote::LATE_CARD).is_some();
                Ok(json!({"root": self.root, "given": args, "late_card": late}))
            }
            _ => return None,
        })
    }
}

fn main() -> ExitCode {
    play().unwrap_or_else(|fault| {
        eprintln!("{fault}");
        ExitCode::from(2)
    })
}

fn play() -> Result<ExitCode> {
    let screen = Arc::new(Mutex::new((Tick(0), State::default())));
    let driver = Driver::new(State::default(), Tick(0), Clock::default());
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut game = Game { driver, screen: screen.clone(), log: Vec::new(), times: Vec::new(), root, over: false };
    let (mut held, mut ticks, mut speed) = (false, u64::MAX, 1.0);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| Fault::new(format!("`{arg}` needs a value")));
        let number = |text: String| text.parse::<f64>().map_err(|_| Fault::new(format!("`{text}` is no number")));
        match arg.as_str() {
            "--headless" | "--no-gpu" | "--hold" => held = true,
            "--window" => {}
            "--seed" => game.driver.sim_mut().seed = number(value()?)? as u64,
            "--ticks" => ticks = number(value()?)? as u64,
            "--speed" => speed = number(value()?)?,
            "--root" => game.root = value()?.into(),
            "--scene" => game.open(&value()?)?,
            "--state" => game.load(&std::fs::read(value()?)?)?,
            "--replay" => {
                let file = value()?;
                // `--root` comes between them.
                let new = args.skip_while(|arg| arg != "--again").nth(1);
                return new.map_or_else(|| replay(&file), |new| again(&file, &new));
            }
            _ => return Err(Fault::new(format!("there is no option `{arg}`"))),
        }
    }
    println!("ball starts with seed {}", game.driver.sim().seed);
    game.publish();
    let options = Options { root: game.root.clone(), build: String::new() };
    let (server, mut port, mut render) = Server::start(options, "ball")?;
    let mut picture = picture::Screen::new(screen);
    std::thread::spawn(move || {
        loop {
            render.serve(&mut picture);
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    if held {
        port.hold();
    }
    while !game.over && game.driver.tick().0 < ticks {
        if port.serve(&mut game) == Flow::Run {
            game.step();
            std::thread::sleep(Duration::from_secs_f64(Tick::DT / speed));
        }
    }
    drop(server);
    Ok(ExitCode::SUCCESS)
}

/// The commands of a recording in the game of now. How it had ended is only known from the hash.
fn again(file: &str, new: &str) -> Result<ExitCode> {
    let old = Replay::from_bytes(&std::fs::read(file)?)?;
    let mut state = State::restore(old.seed, &old.start)?;
    let mut recorder = Recorder::new(old.seed, old.from, &state, 1);
    for tick in old.from.0 + 1..=old.until.0 {
        let due = old.commands.iter().filter(|(at, _)| at.0 == tick);
        let commands = due.map(|(_, bytes)| State::read_command(bytes)).collect::<Result<Vec<_>>>()?;
        state.step(Tick(tick), &commands);
        recorder.record(Tick(tick), &commands, &state);
    }
    let made = recorder.finish(&state);
    let differs = first_difference(&old.hashes, &made.hashes).map(|difference| difference.tick.0);
    if differs.is_some() {
        std::fs::write(new, made.to_bytes())?;
    }
    println!("{}", json!({"same": differs.is_none(), "differs_at": differs, "until": old.until.0}));
    Ok(ExitCode::SUCCESS)
}

fn replay(file: &str) -> Result<ExitCode> {
    let found = check::<State>(&Replay::from_bytes(&std::fs::read(file)?)?)?;
    let tick = found.difference.map(|difference| difference.tick.0);
    println!("{}", json!({"compared": found.compared, "differs": tick}));
    Ok(if tick.is_none() { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_falls() {
        let mut state = State::default();
        (1..=60).for_each(|tick| state.step(Tick(tick), &[]));
        assert!(state.ball.on_floor);
    }
}
