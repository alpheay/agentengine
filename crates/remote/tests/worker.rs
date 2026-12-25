//! The port on the thread of a real `agentengine_sim::Worker`.
use agentengine_core::{Result, Tick};
use agentengine_remote::{Flow, Options, Server, SimPort, SimSide, entries};
use agentengine_sim::{Clock, Driver, Host, HostDriver, Simulation, Worker};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// Counts ticks and adds up commands.
struct Sum(u64);

impl Simulation for Sum {
    type Command = u64;
    fn restore(_: u64, _: &[u8]) -> Result<Self> {
        Ok(Self(0))
    }
    fn save(&self) -> Vec<u8> {
        Vec::new()
    }
    fn step(&mut self, _: Tick, commands: &[u64]) {
        self.0 += 1 + commands.iter().sum::<u64>();
    }
    fn state_hash(&self) -> u64 {
        self.0
    }
    fn write_command(_: &u64, _: &mut Vec<u8>) {}
    fn read_command(_: &[u8]) -> Result<u64> {
        Ok(0)
    }
}

struct Remote(SimPort);
struct View<'a>(HostDriver<'a, Sum>);

impl SimSide for View<'_> {
    fn tick(&self) -> Tick {
        self.0.tick()
    }
    fn step(&mut self) {
        self.0.step();
    }
    fn hash(&self) -> u64 {
        self.0.sim().0
    }
    fn state(&self, path: &str) -> Result<Vec<(String, Value)>> {
        Ok(vec![(path.into(), self.0.sim().0.into())])
    }
    fn set(&mut self, _: &str, text: &str) -> Result<()> {
        self.0.sim_mut().0 = text.parse().unwrap();
        Ok(())
    }
    fn send(&mut self, command: &Value) -> Result<()> {
        self.0.send(command.as_u64().unwrap());
        Ok(())
    }
    fn record(&mut self) -> Result<()> {
        self.0.record(0, 1);
        Ok(())
    }
    fn finish(&mut self) -> Result<Vec<u8>> {
        Ok(self.0.finish().unwrap().to_bytes())
    }
    fn log(&mut self, _: Tick) -> Vec<(Tick, Value)> {
        Vec::new()
    }
    fn times(&self) -> Vec<Duration> {
        Vec::new()
    }
    fn quit(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Host<Sum> for Remote {
    fn before(&mut self, driver: HostDriver<'_, Sum>) -> bool {
        self.0.serve(&mut View(driver)) == Flow::Run
    }
    fn publish(&mut self, _: &Sum, _: Tick, _: std::time::Instant) {}
}

#[test]
fn on_a_real_worker() {
    let folder = tempfile::tempdir().unwrap();
    let options = Options { root: folder.path().into(), build: String::new() };
    let (_server, port, _) = Server::start(options, "sum").unwrap();
    let worker = Worker::start_with(Driver::new(Sum(0), Tick(0), Clock::default()), Remote(port)).unwrap();
    let mut client = entries(folder.path())[0].connect().unwrap().unwrap();

    let held = client.call("pause", Value::Null).unwrap().tick;
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(worker.tick().unwrap().0, held, "a client holds the world");

    client.call("set", json!({"path": "", "text": "1000"})).unwrap();
    client.call("send", json!({"command": 5})).unwrap();
    worker.send(200).unwrap();
    // The next tick takes the command of the player, also while a client steps.
    assert_eq!(client.call("step", json!({"count": 1})).unwrap().tick, held + 1);
    assert_eq!(client.call("state", json!({"paths": [""]})).unwrap().value[""], 1206);
    client.timeout = Duration::from_secs(60);
    assert_eq!(client.call("step", json!({"count": 99_999})).unwrap().tick, held + 100_000);
    let state = client.call("state", json!({"paths": [""]})).unwrap();
    assert_eq!(state.value[""], 101_205);

    // The orders of the game itself still work, and it goes on without catching up.
    assert_eq!(worker.pause().unwrap().0, held + 100_000);
    worker.resume().unwrap();
    let began = Instant::now();
    client.call("resume", Value::Null).unwrap();
    while worker.tick().unwrap().0 < held + 100_003 {
        assert!(began.elapsed() < Duration::from_secs(30), "the world goes on");
        std::thread::sleep(Duration::from_millis(1));
    }
    let ticks = worker.tick().unwrap().0 - held - 100_000;
    let most = began.elapsed().as_millis() as u64 * 60 / 1000 + 2;
    assert!(ticks <= most, "{ticks} ticks, the time allows {most}");

    client.call("pause", Value::Null).unwrap();
    let began = Instant::now();
    worker.stop().unwrap();
    assert!(began.elapsed() < Duration::from_secs(10), "a held world can be stopped");
}
