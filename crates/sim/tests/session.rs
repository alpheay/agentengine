//! Loop, recording, playback and the determinism check on a small world.
use agentengine_core::{Fault, Result, Tick};
use agentengine_sim::*;
use std::time::{Duration, Instant};

/// A ball on a spring that commands push. `drift` stands for a bug: a value
/// that steps use but `save` forgets. The tick `BUG` goes wrong, and with
/// `PANIC` tick 12 does not come back.
#[derive(Clone, Debug, PartialEq)]
struct Ball<const BUG: u64> {
    seed: u64,
    at: f64,
    speed: f64,
    drift: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Push(f64);

impl<const BUG: u64> Simulation for Ball<BUG> {
    type Command = Push;

    fn restore(seed: u64, state: &[u8]) -> Result<Self> {
        let words: Vec<f64> = state.as_chunks().0.iter().map(|word| f64::from_le_bytes(*word)).collect();
        match words[..] {
            [at, speed] => Ok(Self { seed, at, speed, drift: 0.0 }),
            _ => Err(Fault::new("a ball has two numbers")),
        }
    }
    fn save(&self) -> Vec<u8> {
        [self.at, self.speed].iter().flat_map(|v| v.to_le_bytes()).collect()
    }
    fn step(&mut self, tick: Tick, commands: &[Push]) {
        assert!(BUG != PANIC || tick.0 != 12 || self.seed == HEALED, "the ball burst");
        self.speed += commands.iter().map(|p| p.0).sum::<f64>() - self.at * 0.01;
        self.speed += (self.seed.wrapping_mul(tick.0) % 7) as f64 * 1e-6;
        self.at += self.speed * Tick::DT;
        if tick.0 == BUG {
            self.at += 1e-9;
        }
    }
    fn state_hash(&self) -> u64 {
        let mut hash = StateHash::new();
        [self.at, self.speed, self.drift].iter().for_each(|v| hash.float(*v));
        hash.finish()
    }
    fn write_command(command: &Push, out: &mut Vec<u8>) {
        out.extend(command.0.to_le_bytes());
    }
    fn read_command(bytes: &[u8]) -> Result<Push> {
        bytes.try_into().map(|b| Push(f64::from_le_bytes(b))).map_err(|_| Fault::new("a push has one number"))
    }
}

type Good = Ball<0>;
const PANIC: u64 = u64::MAX;
/// With this seed tick 12 comes back all the same.
const HEALED: u64 = 77;

fn session(every: u32) -> (Replay, Good) {
    let ball = Good { seed: 41, at: 1.0, speed: 0.0, drift: 0.0 };
    let mut driver = Driver::new(ball, Tick(100), Clock::default());
    driver.record(41, every);
    // Uneven frames: commands sent while no step is due must not be lost.
    for frame in 0..600_u64 {
        if frame % 37 == 0 {
            driver.send(Push(frame as f64 * 0.001));
            driver.send(Push(-0.1));
        }
        driver.advance(Duration::from_micros(3000 + frame % 11 * 900), |_, _| ());
    }
    (driver.finish().unwrap(), driver.into_sim())
}

#[test]
fn plays_back_exactly() {
    let (replay, end) = session(10);
    assert_eq!(replay.commands.len(), 600_usize.div_ceil(37) * 2);
    assert_eq!((replay.from, replay.hashes[0].0), (Tick(100), Tick(100)));
    assert_eq!(replay.hashes.last().unwrap().0, replay.until);
    let read = Replay::from_bytes(&replay.to_bytes()).unwrap();
    assert_eq!(read, replay);
    let checked = check::<Good>(&read).unwrap();
    assert_eq!(checked, Check { compared: replay.hashes.len(), difference: None });
    let mut player = Player::<Good>::new(&read).unwrap();
    player.run_to(Tick(u64::MAX)).unwrap();
    assert_eq!((player.tick(), player.sim()), (replay.until, &end));
}

#[test]
fn finds_the_first_difference() {
    let (replay, _) = session(1);
    let found = check::<Ball<150>>(&replay).unwrap().difference.unwrap();
    assert_eq!((found.tick, found.agreed), (Tick(150), Some(Tick(149))));
    // With sparse hashes the tick is the first one that was compared.
    let (replay, _) = session(20);
    let found = check::<Ball<150>>(&replay).unwrap().difference.unwrap();
    assert_eq!((found.tick, found.agreed), (Tick(160), Some(Tick(140))));
}

#[test]
fn notices_an_incomplete_save() {
    let ball = Good { seed: 1, at: 0.0, speed: 0.0, drift: 0.5 };
    let mut driver = Driver::new(ball, Tick(0), Clock::default());
    driver.record(1, 5);
    driver.step();
    let found = check::<Good>(&driver.finish().unwrap()).unwrap().difference.unwrap();
    assert_eq!((found.tick, found.agreed), (Tick(0), None));
}

#[test]
fn compares_only_shared_ticks() {
    let run = |list: &[(u64, u64)]| list.iter().map(|(t, h)| (Tick(*t), *h)).collect::<Vec<_>>();
    let a = run(&[(0, 1), (2, 2), (4, 3), (6, 4)]);
    assert_eq!(first_difference(&a, &run(&[(0, 1), (1, 9), (4, 3)])), None);
    let found = first_difference(&a, &run(&[(0, 1), (3, 9), (4, 3), (6, 5)])).unwrap();
    assert_eq!(found, Difference { tick: Tick(6), agreed: Some(Tick(4)), expected: 4, found: 5 });
}

#[test]
fn refuses_damaged_files() {
    let bytes = session(50).0.to_bytes();
    for size in 0..bytes.len() {
        assert!(Replay::from_bytes(&bytes[..size]).is_err(), "cut to {size} bytes");
    }
    for at in (0..bytes.len()).step_by(7) {
        let mut broken = bytes.clone();
        broken[at] ^= 16;
        assert!(Replay::from_bytes(&broken).is_err(), "changed byte {at}");
    }
    let mut wrong = session(50).0;
    wrong.commands[0].1.pop();
    let fault = check::<Good>(&wrong).unwrap_err();
    assert_eq!(fault.cause, "command at tick 101: a push has one number");
}

/// Run `Good` on its own thread and send commands with the given gaps.
fn live(gaps: &[u64]) -> (Replay, Good) {
    let ball = Good { seed: 9, at: 1.0, speed: 0.0, drift: 0.0 };
    // Fast ticks, so that commands meet many of them in a short test.
    let mut driver = Driver::new(ball, Tick(0), Clock::new(2000, 8));
    driver.record(9, 7);
    let worker = Worker::start(driver, |_, _| ()).unwrap();
    for (i, gap) in gaps.iter().enumerate() {
        worker.send(Push(i as f64 * 0.01)).unwrap();
        std::thread::sleep(Duration::from_micros(*gap));
    }
    let mut driver = worker.stop().unwrap();
    (driver.finish().unwrap(), driver.into_sim())
}

/// The timing decides which tick takes a command, and nothing after that.
#[test]
fn a_live_session_plays_back_exactly() {
    for gaps in [[0; 24], [700; 24], std::array::from_fn(|i| i as u64 * 97 % 1900)] {
        let (replay, end) = live(&gaps);
        let replay = Replay::from_bytes(&replay.to_bytes()).unwrap();
        assert!(replay.commands.len() <= 24);
        assert_eq!(check::<Good>(&replay).unwrap(), Check { compared: replay.hashes.len(), difference: None });
        let mut player = Player::<Good>::new(&replay).unwrap();
        player.run_to(replay.until).unwrap();
        assert_eq!(player.sim(), &end);
    }
}

/// Far more than a slow and busy computer needs.
const PATIENCE: Duration = Duration::from_secs(30);

fn wait_for(worker: &Worker<Good>, tick: u64) {
    let began = std::time::Instant::now();
    while worker.tick().unwrap().0 < tick {
        assert!(began.elapsed() < PATIENCE, "tick {tick} does not come");
        std::thread::sleep(Duration::from_micros(200));
    }
}

#[test]
fn a_pause_holds_the_world_still() {
    let ball = Good { seed: 1, at: 0.0, speed: 0.0, drift: 0.0 };
    let (sender, published) = std::sync::mpsc::channel();
    // It would catch up at once if the pause counted.
    let mut driver = Driver::new(ball, Tick(5), Clock::new(2000, 1000));
    driver.record(1, 1);
    let worker = Worker::start(driver, move |ball, tick| sender.send((tick, ball.speed)).unwrap()).unwrap();
    wait_for(&worker, 10);
    let held = worker.pause().unwrap();
    worker.send(Push(1000.0)).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!((worker.tick().unwrap(), worker.pause().unwrap()), (held, held));
    let before: Vec<_> = published.try_iter().collect();
    assert_eq!(before.last().unwrap().0, held);
    assert!(before.iter().zip(6..).all(|((tick, _), expected)| tick.0 == expected), "every tick once, in order");

    let resumed = std::time::Instant::now();
    worker.resume().unwrap();
    wait_for(&worker, held.0 + 1);
    let mut driver = worker.stop().unwrap();
    let most = resumed.elapsed().as_micros() as u64 / 500 + 1;
    assert!(driver.tick().0 - held.0 <= most, "{:?} after {held:?}, at most {most} more", driver.tick());
    let (tick, speed) = published.iter().next().unwrap();
    assert!(tick == held.next() && speed > 900.0, "the first tick after the pause takes the command");
    let replay = driver.finish().unwrap();
    assert_eq!(replay.commands.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [held.next()]);
}

#[test]
fn the_last_tick_is_a_fault() {
    let ball = Good { seed: 1, at: 0.0, speed: 0.0, drift: 0.0 };
    let driver = Driver::new(ball, Tick(u64::MAX - 1), Clock::new(2000, 8));
    let worker = Worker::start(driver, |_, _| ()).unwrap();
    while worker.tick().is_ok() {
        std::thread::sleep(Duration::from_micros(200));
    }
    let fault = worker.tick().unwrap_err();
    assert_eq!(fault.cause, "there is no tick after 18446744073709551615");
    assert_eq!(worker.send(Push(1.0)).unwrap_err(), fault);
    assert_eq!(worker.stop().err().unwrap().fault, fault);
}

#[test]
fn a_panic_is_a_fault_with_its_tick() {
    let ball = || Ball::<PANIC> { seed: 1, at: 0.0, speed: 0.0, drift: 0.0 };
    let worker = Worker::start(Driver::new(ball(), Tick(0), Clock::new(2000, 8)), |_, _| ()).unwrap();
    let fault = loop {
        match worker.tick() {
            Ok(_) => std::thread::sleep(Duration::from_micros(200)),
            Err(fault) => break fault,
        }
    };
    assert_eq!(fault.cause, "computing tick 12 failed: the ball burst");
    assert_eq!(worker.send(Push(1.0)).unwrap_err(), fault);
    assert_eq!(worker.pause().unwrap_err(), fault);
    assert_eq!(worker.resume().unwrap_err(), fault);
    assert_eq!(worker.stop().err().unwrap().fault, fault);

    // Without a thread the panic goes to the caller, and the tick is not done.
    let mut driver = Driver::new(ball(), Tick(11), Clock::default());
    let step = std::panic::AssertUnwindSafe(|| driver.step());
    assert!(std::panic::catch_unwind(step).is_err());
    assert_eq!(driver.tick(), Tick(11));

    let ball = Good { seed: 1, at: 0.0, speed: 0.0, drift: 0.0 };
    let worker = Worker::start(Driver::new(ball, Tick(0), Clock::new(2000, 8)), |_, tick| assert_ne!(tick.0, 3));
    let worker = worker.unwrap();
    while worker.tick().is_ok() {
        std::thread::sleep(Duration::from_micros(200));
    }
    let stopped = worker.stop().err().unwrap();
    assert!(stopped.fault.cause.starts_with("publishing tick 3 failed"));
    // The tick itself is whole, so the caller can save the world.
    let mut driver = stopped.driver.unwrap();
    assert_eq!(driver.tick(), Tick(3));
    driver.step();
    assert_eq!(driver.sim().at, {
        let ball = Good { seed: 1, at: 0.0, speed: 0.0, drift: 0.0 };
        let mut other = Driver::new(ball, Tick(0), Clock::default());
        (0..4).for_each(|_| other.step());
        other.sim().at
    });
}

/// The world moves evenly only if its ticks do. A wait that ends with the clock of the system,
/// 15.6 ms apart on Windows, leaves out one picture in about fifteen.
#[test]
fn ticks_come_evenly() {
    // With the clock of Windows a wide gap has 31 ms. macOS may wake a busy program 8.3 ms late, which makes 25.
    const WIDE: Duration = Duration::from_millis(26);
    let gaps = || {
        let ball = Good { seed: 1, at: 0.0, speed: 0.0, drift: 0.0 };
        let (sender, times) = std::sync::mpsc::channel();
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        // A busy computer wakes every thread late. A wide gap counts only if this one was on time.
        let witness = std::thread::spawn(move || {
            let mut wakes = vec![Instant::now()];
            while stopped.try_recv() == Err(std::sync::mpsc::TryRecvError::Empty) {
                std::thread::sleep(Duration::from_millis(1));
                wakes.push(Instant::now());
            }
            wakes
        });
        let worker = Worker::start(Driver::new(ball, Tick(0), Clock::default()), move |_, _| {
            let _ = sender.send(Instant::now());
        })
        .unwrap();
        let times: Vec<_> = (0..40).map(|_| times.recv_timeout(PATIENCE).unwrap()).collect();
        worker.stop().unwrap();
        drop(stop);
        let wakes = witness.join().unwrap();
        let late: Vec<_> = wakes.windows(2).filter(|w| w[1] - w[0] > Duration::from_millis(5)).collect();
        let excused = |gap: &[Instant]| late.iter().any(|w| w[0] < gap[1] && w[1] > gap[0]);
        let gaps = times.windows(2).filter(|gap| gap[1] - gap[0] <= WIDE || !excused(gap));
        gaps.map(|gap| gap[1] - gap[0]).collect::<Vec<_>>()
    };
    // The clock of the system would make one gap in fifteen too wide. Ticks that make up for a
    // late one follow each other at once and say nothing.
    let mut all = vec![];
    for _ in 0..40 {
        all.extend(gaps().into_iter().filter(|gap| *gap > Duration::from_millis(9)));
        let wide = all.iter().filter(|gap| **gap > WIDE).count();
        if all.len() >= 60 && wide * 30 < all.len() {
            return;
        }
    }
    let wide = all.iter().filter(|gap| **gap > WIDE).count();
    panic!("{wide} of {} gaps between ticks are wider than {WIDE:?}, up to {:?}", all.len(), all.iter().max());
}

/// Commands that came too late for a tick wait in the driver.
#[test]
fn stopping_loses_no_command() {
    let ball = Good { seed: 1, at: 0.0, speed: 0.0, drift: 0.0 };
    let worker = Worker::start(Driver::new(ball, Tick(0), Clock::default()), |_, _| ()).unwrap();
    worker.pause().unwrap();
    worker.send(Push(5.0)).unwrap();
    let mut driver = worker.stop().unwrap();
    driver.step();
    assert!(driver.sim().speed > 4.0);
}

/// Each of these files is whole, but playing it back would prove nothing.
#[test]
fn refuses_empty_promises() {
    let refused = |change: &dyn Fn(&mut Replay), cause: &str| {
        let mut replay = session(50).0;
        change(&mut replay);
        for fault in [Replay::from_bytes(&replay.to_bytes()).unwrap_err(), check::<Good>(&replay).unwrap_err()] {
            assert!(fault.cause.contains(cause), "{fault}");
        }
    };
    refused(&|r| r.hashes.clear(), "do not reach");
    refused(&|r| r.hashes.truncate(r.hashes.len() - 1), "do not reach");
    refused(&|r| r.hashes = r.hashes[1..].to_vec(), "do not reach");
    refused(&|r| r.hashes.push((Tick(r.until.0 + 1), 0)), "do not reach");
    refused(&|r| r.hashes.swap(1, 2), "hashes are out of order");
    refused(&|r| r.hashes.insert(1, r.hashes[1]), "hashes are out of order");
    refused(&|r| r.commands.last_mut().unwrap().0 = Tick(r.until.0 + 1), "commands are out of order");
    refused(&|r| r.commands[0].0 = r.from, "commands are out of order");
    refused(&|r| r.until = Tick(0), "ends before it starts");
    refused(&|r| r.until = Tick(u64::MAX), "at most 5184000 can be played back");
}

/// The checksum is right in both files, but a list has another length than it says.
#[test]
fn a_false_count_does_not_reach_the_checksum() {
    let replay = session(50).0;
    let bytes = replay.to_bytes();
    let count = bytes.len() - 8 - replay.hashes.len() * 16 - 8;
    for change in [1, -1] {
        let mut bytes = bytes[..bytes.len() - 8].to_vec();
        let word = replay.hashes.len() as i64 + change;
        bytes[count..count + 8].copy_from_slice(&word.to_le_bytes());
        let mut sum = StateHash::new();
        sum.bytes(&bytes);
        bytes.extend(sum.finish().to_le_bytes());
        assert_eq!(Replay::from_bytes(&bytes).unwrap_err().cause, "the replay file is damaged or cut short");
    }
}

/// A host that is one function. It hands out no snapshots.
struct Drives<F>(F);

impl<S: Simulation, F: FnMut(HostDriver<'_, S>) -> bool + Send + 'static> Host<S> for Drives<F> {
    fn before(&mut self, driver: HostDriver<'_, S>) -> bool {
        self.0(driver)
    }
    fn publish(&mut self, _: &S, _: Tick, _: Instant) {}
}

/// However late the thread is, a tick stands for the moment that the clock wanted it at.
#[test]
fn ticks_are_due_one_step_apart() {
    struct Slow(std::sync::mpsc::Sender<(Instant, Instant)>);
    impl Host<Good> for Slow {
        fn publish(&mut self, _: &Good, tick: Tick, due: Instant) {
            // Some take longer than a step.
            std::thread::sleep(Duration::from_micros(tick.0 * 977 % 6000));
            let _ = self.0.send((due, Instant::now()));
        }
    }
    let ball = Good { seed: 1, at: 0.0, speed: 0.0, drift: 0.0 };
    let (sender, told) = std::sync::mpsc::channel();
    let worker = Worker::start_with(Driver::new(ball, Tick(0), Clock::new(200, 50)), Slow(sender)).unwrap();
    let ticks: Vec<_> = told.iter().take(60).collect();
    worker.stop().unwrap();
    for pair in ticks.windows(2) {
        let step = pair[1].0 - pair[0].0;
        assert!(step.abs_diff(Duration::from_millis(5)) < Duration::from_micros(1), "{step:?}");
    }
    assert!(ticks.iter().all(|(due, done)| due < done));
}

/// The player acts at moments when the host is at work, four times.
#[test]
fn a_host_keeps_the_order_of_arrival() {
    let ball = Good { seed: 1, at: 0.0, speed: 0.0, drift: 0.0 };
    let mut driver = Driver::new(ball, Tick(0), Clock::new(2000, 8));
    driver.record(1, 1);
    let (busy, at_work) = std::sync::mpsc::channel();
    let (go_on, told) = std::sync::mpsc::channel::<()>();
    let mut call = 0;
    let host = Drives(move |mut driver: HostDriver<'_, Good>| {
        let player = || {
            busy.send(()).unwrap();
            told.recv().unwrap();
        };
        call += 1;
        match call {
            1 => {
                player();
                driver.send(Push(3.0));
                driver.step();
                player();
                driver.step();
                false
            }
            // The loop goes on, and computes the tick after the next call itself.
            3 => {
                player();
                driver.send(Push(6.0));
                true
            }
            // The loop computes the tick after the one of the host.
            4 => {
                driver.step();
                player();
                true
            }
            _ => true,
        }
    });
    // `go_on` goes first, also when this test fails, and lets the host end.
    let (worker, go_on) = (Worker::start_with(driver, host).unwrap(), go_on);
    for pushes in [&[1.0, 2.0][..], &[4.0], &[5.0], &[7.0]] {
        at_work.recv_timeout(PATIENCE).unwrap();
        pushes.iter().for_each(|push| worker.send(Push(*push)).unwrap());
        go_on.send(()).unwrap();
    }
    wait_for(&worker, 5);
    let replay = worker.stop().unwrap().finish().unwrap();
    let found: Vec<_> =
        replay.commands.iter().map(|(at, bytes)| (at.0, Good::read_command(bytes).unwrap().0)).collect();
    assert_eq!(found, [(1, 1.0), (1, 2.0), (1, 3.0), (2, 4.0), (3, 5.0), (3, 6.0), (5, 7.0)]);
    assert_eq!(check::<Good>(&replay).unwrap().difference, None);
}

#[test]
fn a_step_of_the_host_counts_at_once() {
    let ball = Good { seed: 1, at: 0.0, speed: 0.0, drift: 0.0 };
    let (stepped, steps) = std::sync::mpsc::channel();
    let (go_on, told) = std::sync::mpsc::channel::<()>();
    let host = Drives(move |mut driver: HostDriver<'_, Good>| {
        driver.step();
        let _ = stepped.send(driver.tick());
        told.recv().is_err()
    });
    let worker = Worker::start_with(Driver::new(ball, Tick(7), Clock::new(2000, 8)), host).unwrap();
    // `go_on` goes first, also when this test fails, and lets the host end.
    let go_on = go_on;
    // The host is still at work and waits.
    let seen = (steps.recv_timeout(PATIENCE).unwrap(), worker.tick().unwrap());
    drop((go_on, steps));
    assert_eq!(seen, (Tick(8), Tick(8)));
}

/// The fault that ends a worker whose host does this again and again.
fn fault_of<const BUG: u64>(from: u64, host: impl FnMut(HostDriver<'_, Ball<BUG>>) -> bool + Send + 'static) -> Fault {
    let ball = Ball::<BUG> { seed: 1, at: 0.0, speed: 0.0, drift: 0.0 };
    let worker = Worker::start_with(Driver::new(ball, Tick(from), Clock::new(2000, 8)), Drives(host)).unwrap();
    let began = std::time::Instant::now();
    while worker.tick().is_ok() {
        assert!(began.elapsed() < PATIENCE, "no fault");
        std::thread::sleep(Duration::from_micros(200));
    }
    let fault = worker.tick().unwrap_err();
    assert_eq!(worker.stop().err().unwrap().fault, fault);
    fault
}

#[test]
fn a_fault_of_the_host_names_the_right_tick() {
    let steps = |mut driver: HostDriver<'_, Ball<PANIC>>| {
        (0..9).for_each(|_| driver.step());
        false
    };
    assert_eq!(fault_of(7, steps).cause, "computing tick 12 failed: the ball burst");
    let last = |mut driver: HostDriver<'_, Good>| {
        driver.step();
        false
    };
    assert_eq!(fault_of(u64::MAX - 2, last).cause, "there is no tick after 18446744073709551615");
    let own = |mut driver: HostDriver<'_, Good>| {
        driver.step();
        assert_ne!(driver.tick(), Tick(9), "no room");
        false
    };
    assert!(fault_of(7, own).cause.starts_with("the work after tick 9 failed: "));
}

/// A host that catches the panic of a step and carries on, in every way there is.
/// The broken state is neither computed nor published again.
#[test]
fn nothing_happens_after_a_fault() {
    struct Deaf {
        run: bool,
        computed: std::sync::mpsc::Sender<Tick>,
    }
    impl Host<Ball<PANIC>> for Deaf {
        fn before(&mut self, mut driver: HostDriver<'_, Ball<PANIC>>) -> bool {
            for _ in 0..9 {
                let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| driver.step()));
                if step.is_err() {
                    driver.sim_mut().seed = HEALED;
                }
                let _ = self.computed.send(driver.tick());
            }
            self.run
        }
        fn publish(&mut self, _: &Ball<PANIC>, tick: Tick, _: Instant) {
            panic!("published tick {}", tick.0);
        }
    }
    for run in [false, true] {
        let (computed, ticks) = std::sync::mpsc::channel();
        let ball = Ball::<PANIC> { seed: 1, at: 0.0, speed: 0.0, drift: 0.0 };
        let driver = Driver::new(ball, Tick(7), Clock::new(2000, 8));
        let worker = Worker::start_with(driver, Deaf { run, computed }).unwrap();
        // The thread ends by itself and drops its host, so there is nothing more to receive.
        let seen = |_| ticks.recv_timeout(PATIENCE).ok().map(|tick| tick.0);
        let ticks: Vec<_> = (0..20).map_while(seen).collect();
        assert_eq!(ticks, [8, 9, 10, 11, 11, 11, 11, 11, 11]);
        let stopped = worker.stop().err().unwrap();
        assert_eq!(stopped.fault.cause, "computing tick 12 failed: the ball burst");
        assert!(stopped.driver.is_none(), "nobody can use a broken world");
    }
}

/// The world whose steps need 4 MB of stack.
struct Deep(u64);

impl Simulation for Deep {
    type Command = ();

    fn restore(_: u64, _: &[u8]) -> Result<Self> {
        Ok(Self(0))
    }
    fn save(&self) -> Vec<u8> {
        Vec::new()
    }
    fn step(&mut self, tick: Tick, _: &[()]) {
        let room = std::hint::black_box([tick.0 as u8; 4 << 20]);
        self.0 += room.iter().map(|byte| *byte as u64).sum::<u64>();
    }
    fn state_hash(&self) -> u64 {
        self.0
    }
    fn write_command(_: &(), _: &mut Vec<u8>) {}
    fn read_command(_: &[u8]) -> Result<()> {
        Ok(())
    }
}

/// Runs in a process of its own without the setting that `.cargo/config.toml` makes for
/// every thread of a test, because the game does not have it either.
#[test]
fn a_tick_has_the_stack_of_every_thread_of_the_game() {
    const CHILD: &str = "ENGINE_SIM_DEEP";
    if std::env::var_os(CHILD).is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_tick_has_the_stack_of_every_thread_of_the_game"])
            .env(CHILD, "1")
            .env_remove("RUST_MIN_STACK")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        return;
    }
    struct Once(std::sync::mpsc::Sender<u64>);
    impl Host<Deep> for Once {
        fn publish(&mut self, world: &Deep, _: Tick, _: Instant) {
            let _ = self.0.send(world.0);
        }
    }
    let (sender, sums) = std::sync::mpsc::channel();
    let worker = Worker::start_with(Driver::new(Deep(0), Tick(0), Clock::new(2000, 8)), Once(sender)).unwrap();
    assert_eq!(sums.iter().find(|sum| *sum > 0), Some(4 << 20));
    assert!(worker.stop().is_ok());
}
