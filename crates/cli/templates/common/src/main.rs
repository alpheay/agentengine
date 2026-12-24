//! {{title}}. It runs without a window, and `agentengine` plays it.
mod state;

use agentengine::reflect::{self, Reflect, Shapes, Value, json};
use agentengine::remote::{Flow, Options, Server, SimSide};
use agentengine::{Fault, Result, Tick};
use state::{Command, State};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Game {
    tick: Tick,
    state: State,
    commands: Vec<Command>,
    times: Vec<Duration>,
    over: bool,
}

/// What agents can ask.
impl SimSide for Game {
    fn tick(&self) -> Tick {
        self.tick
    }
    fn step(&mut self) {
        let began = Instant::now();
        self.state.step(&std::mem::take(&mut self.commands));
        self.tick = self.tick.next();
        self.times.truncate(599);
        self.times.insert(0, began.elapsed());
    }
    fn hash(&self) -> u64 {
        reflect::state_hash(&self.state)
    }
    fn state(&self, path: &str) -> Result<Vec<(String, Value)>> {
        reflect::find(&self.state, path)
    }
    fn outline(&self, path: &str, depth: usize) -> Result<Vec<(String, Value)>> {
        reflect::outline(&self.state, path, depth)
    }
    fn describe(&self, _about: &str) -> Result<String> {
        let mut shapes = Shapes::default();
        Command::describe(&mut shapes);
        State::describe(&mut shapes);
        Ok(shapes.text())
    }
    fn set(&mut self, path: &str, text: &str) -> Result<()> {
        reflect::write(&mut self.state, path, text)
    }
    fn send(&mut self, command: &Value) -> Result<()> {
        self.commands.push(reflect::parse(command)?);
        Ok(())
    }
    fn save(&self) -> Result<Vec<u8>> {
        Ok(json!({"tick": self.tick.0, "state": self.state.to_save()}).to_string().into_bytes())
    }
    fn load(&mut self, bytes: &[u8]) -> Result<()> {
        let save: Value = reflect::serde_json::from_slice(bytes).map_err(|e| Fault::new(e.to_string()))?;
        let (state, notes) = reflect::load(save["state"].to_string().as_bytes())?;
        notes.iter().for_each(|note| eprintln!("note: {note}"));
        (self.state, self.tick) = (state, Tick(save["tick"].as_u64().unwrap_or(0)));
        Ok(())
    }
    fn record(&mut self) -> Result<()> {
        Err(Fault::new("this game does not record yet").fix("run its state in an `agentengine::sim::Driver`"))
    }
    fn finish(&mut self) -> Result<Vec<u8>> {
        self.record().map(|()| Vec::new())
    }
    fn log(&self, _since: Tick) -> Vec<(Tick, Value)> {
        Vec::new()
    }
    fn times(&self) -> Vec<Duration> {
        self.times.clone()
    }
    fn quit(&mut self) -> Result<()> {
        self.over = true;
        Ok(())
    }
}

fn main() -> ExitCode {
    match play() {
        Ok(()) => ExitCode::SUCCESS,
        Err(fault) => {
            eprintln!("{fault}");
            ExitCode::FAILURE
        }
    }
}

fn play() -> Result<()> {
    let mut game = Game::default();
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut held = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| Fault::new(format!("`{arg}` needs a value")));
        match arg.as_str() {
            "--headless" | "--hold" => held = true,
            "--root" => root = value()?.into(),
            "--state" => game.load(&std::fs::read(value()?)?)?,
            _ => return Err(Fault::new(format!("this game does not know `{arg}` yet")).fix("see src/main.rs")),
        }
    }
    let options = Options { root, build: String::new() };
    let (_server, mut port, _) = Server::start(options, env!("CARGO_PKG_NAME"))?;
    if held {
        port.hold();
    }
    while !game.over {
        if port.serve(&mut game) == Flow::Run {
            game.step();
            std::thread::sleep(Duration::from_secs_f64(Tick::DT));
        }
    }
    Ok(())
}
