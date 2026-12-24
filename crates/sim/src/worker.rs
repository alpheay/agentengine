//! Runs a simulation on a thread of its own.
use crate::{Driver, Replay, Simulation};
use agentengine_core::{Fault, Result, Tick};
use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

/// A [`Driver`] on its own thread, in step with the real time.
///
/// The thread takes the waiting commands before every tick, so live input
/// decides which tick carries it out. A recording holds each command with that
/// tick. Played back, it gives the same result whatever the timing was.
///
/// To record, call [`Driver::record`] before `start` and [`Driver::finish`]
/// after `stop`. Dropping the worker stops it as well.
pub struct Worker<S: Simulation> {
    shared: Arc<Shared<S::Command>>,
    thread: Option<JoinHandle<Driver<S>>>,
}

/// A simulation that has ended by itself.
pub struct Stopped<S: Simulation> {
    pub fault: Fault,
    /// The simulation as its last tick left it, if the panic came from handing that tick out.
    /// After a panic inside of a step or of the host nobody knows what the state is worth.
    pub driver: Option<Box<Driver<S>>>,
}

impl<S: Simulation> From<Stopped<S>> for Fault {
    fn from(stopped: Stopped<S>) -> Self {
        stopped.fault
    }
}

impl<S: Simulation> std::fmt::Debug for Stopped<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} at {:?}", self.fault, self.driver.as_ref().map(|driver| driver.tick()))
    }
}

/// What the thread does besides the ticks.
pub trait Host<S: Simulation>: Send + 'static {
    /// Runs before every tick, and again when an order such as a pause comes in between. It may
    /// change the simulation and compute ticks itself, and then hands out the snapshot itself.
    ///
    /// False holds the world still. This is then called again at once instead of the tick, so it
    /// has to wait a moment by itself. The time until it returns true does not count.
    fn before(&mut self, _driver: HostDriver<'_, S>) -> bool {
        true
    }
    /// Hand a snapshot of a finished tick to other threads.
    ///
    /// `due` is when the clock asked for this tick. These moments are exactly one step apart, while
    /// the thread wakes up and finishes a little later each time. So show motion by them and not by
    /// the moment of this call.
    fn publish(&mut self, sim: &S, tick: Tick, due: Instant);
}

/// The driver in the hands of a [`Host`]. Its commands and steps come after everything that
/// [`Worker::send`] has taken by then.
pub struct HostDriver<'a, S: Simulation> {
    driver: &'a mut Driver<S>,
    shared: &'a Shared<S::Command>,
}

impl<S: Simulation> HostDriver<'_, S> {
    /// Queue a command for the next step.
    pub fn send(&mut self, command: S::Command) {
        self.driver.take(&mut self.shared.lock().waiting);
        self.driver.send(command);
    }

    /// Compute exactly one tick, as the worker does. It does not come back from a fault, which
    /// ends the worker.
    pub fn step(&mut self) {
        let alive = {
            let mut state = self.shared.lock();
            self.driver.take(&mut state.waiting);
            state.fault.is_none()
        };
        // Also when the host has caught an earlier fault.
        if !alive || compute(self.driver, self.shared, |_, _| ()).is_none() {
            // The shared state has the fault, and the panic was reported when it happened.
            resume_unwind(Box::new("a step failed"));
        }
    }

    /// See [`Driver::record`].
    pub fn record(&mut self, seed: u64, every: u32) {
        self.driver.record(seed, every);
    }

    /// See [`Driver::finish`].
    pub fn finish(&mut self) -> Option<Replay> {
        self.driver.finish()
    }

    pub fn sim(&self) -> &S {
        self.driver.sim()
    }

    /// See [`Driver::sim_mut`].
    pub fn sim_mut(&mut self) -> &mut S {
        self.driver.sim_mut()
    }

    /// The last finished tick.
    pub fn tick(&self) -> Tick {
        self.driver.tick()
    }
}

struct Publish<F>(F);

impl<S: Simulation, F: FnMut(&S, Tick) + Send + 'static> Host<S> for Publish<F> {
    fn publish(&mut self, sim: &S, tick: Tick, _: Instant) {
        self.0(sim, tick);
    }
}

struct Shared<C> {
    state: Mutex<State<C>>,
    /// Wakes the thread for an order, or a caller that waits for it to rest.
    changed: Condvar,
    /// How often the mutex was taken.
    #[cfg(test)]
    locks: std::sync::atomic::AtomicU64,
}

struct State<C> {
    paused: bool,
    stopped: bool,
    /// How often a pause was asked for, and how many of these the thread has
    /// seen between two ticks. Every caller waits for its own, so a `resume`
    /// that comes in between leaves nobody waiting.
    pauses: u64,
    answered: u64,
    waiting: Vec<C>,
    /// The last finished tick.
    tick: Tick,
    /// Why the thread ended by itself.
    fault: Option<Fault>,
    /// The fault came after a finished tick, from handing it out.
    whole: bool,
}

impl<C> Shared<C> {
    fn lock(&self) -> MutexGuard<'_, State<C>> {
        #[cfg(test)]
        self.locks.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // No code that can panic runs while the lock is held.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// Change the orders and wake the thread.
    fn order(&self, change: impl FnOnce(&mut State<C>)) -> MutexGuard<'_, State<C>> {
        let mut state = self.lock();
        change(&mut state);
        self.changed.notify_all();
        state
    }
    /// Note where the simulation is. After a fault, wake everybody and return `None`. The first
    /// fault stays.
    fn settle<T>(&self, tick: Tick, done: Result<T>) -> Option<T> {
        let mut state = self.lock();
        state.tick = tick;
        let done = done.map_err(|fault| {
            state.fault.get_or_insert(fault);
            self.changed.notify_all();
        });
        done.ok().filter(|_| state.fault.is_none())
    }
    fn wait<'a>(&self, state: MutexGuard<'a, State<C>>) -> MutexGuard<'a, State<C>> {
        self.changed.wait(state).unwrap_or_else(PoisonError::into_inner)
    }
}

impl<C> State<C> {
    fn alive(&self) -> Result<()> {
        self.fault.clone().map_or(Ok(()), Err)
    }
    /// Whether the thread has something to do before the next tick.
    fn has_orders(&self) -> bool {
        self.paused || self.stopped || self.fault.is_some() || self.answered != self.pauses
    }
}

impl<S> Worker<S>
where
    S: Simulation + Send + 'static,
    S::Command: Send,
{
    /// Start the thread. `publish` runs on it after every tick, to hand a
    /// snapshot to other threads, for example with [`triple`](crate::triple).
    pub fn start(driver: Driver<S>, publish: impl FnMut(&S, Tick) + Send + 'static) -> Result<Self> {
        Self::start_with(driver, Publish(publish))
    }

    /// The same with work of its own before every tick.
    pub fn start_with(driver: Driver<S>, host: impl Host<S>) -> Result<Self> {
        let state = State {
            paused: false,
            stopped: false,
            pauses: 0,
            answered: 0,
            waiting: Vec::new(),
            tick: driver.tick(),
            fault: None,
            whole: false,
        };
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            changed: Condvar::new(),
            #[cfg(test)]
            locks: Default::default(),
        });
        let own = Arc::clone(&shared);
        let thread = Builder::new()
            .name("simulation".into())
            .stack_size(agentengine_core::jobs::STACK)
            .spawn(move || run(driver, host, &own))?;
        Ok(Self { shared, thread: Some(thread) })
    }
}

impl<S: Simulation> Worker<S> {
    /// Hand over a command. The next tick to start carries it out, also when
    /// that is only after a pause.
    pub fn send(&self, command: S::Command) -> Result<()> {
        let mut state = self.shared.lock();
        state.alive()?;
        state.waiting.push(command);
        Ok(())
    }

    /// Hold the world still. Waits until a tick that is being computed is done,
    /// and returns the last one. Do not call it from `publish`.
    ///
    /// All callers share one pause. If another thread resumes meanwhile, the
    /// world may already move again when this returns.
    pub fn pause(&self) -> Result<Tick> {
        let mut state = self.shared.order(|state| {
            state.paused = true;
            state.pauses += 1;
        });
        let own = state.pauses;
        while state.answered < own && state.fault.is_none() {
            state = self.shared.wait(state);
        }
        state.alive().map(|()| state.tick)
    }

    /// Go on, whoever has paused. The time of the pause does not count.
    pub fn resume(&self) -> Result<()> {
        self.shared.order(|state| state.paused = false).alive()
    }

    /// The last finished tick, or the fault that ended the simulation.
    pub fn tick(&self) -> Result<Tick> {
        let state = self.shared.lock();
        state.alive().map(|()| state.tick)
    }

    /// End the thread after the present tick and take the driver back. Commands
    /// that no tick has taken yet wait in it for its next step.
    pub fn stop(mut self) -> std::result::Result<Driver<S>, Stopped<S>> {
        let lost = |fault| Stopped { fault, driver: None };
        drop(self.shared.order(|state| state.stopped = true));
        let thread = self.thread.take().ok_or_else(|| lost(Fault::new("the simulation has already stopped")))?;
        let driver = thread.join().map_err(|panic| lost(Fault::new(message(&*panic))))?;
        let state = self.shared.lock();
        match state.fault.clone() {
            None => Ok(driver),
            Some(fault) => Err(Stopped { fault, driver: state.whole.then(|| Box::new(driver)) }),
        }
    }
}

impl<S: Simulation> Drop for Worker<S> {
    fn drop(&mut self) {
        drop(self.shared.order(|state| state.stopped = true));
        if let Some(thread) = self.thread.take() {
            // `run` keeps a panic of the simulation for `tick` and `send`.
            let _ = thread.join();
        }
    }
}

/// How long an order may wait for a thread that sleeps.
const NAP: Duration = Duration::from_millis(5);

fn run<S: Simulation>(mut driver: Driver<S>, mut host: impl Host<S>, shared: &Shared<S::Command>) -> Driver<S> {
    let mut last = Instant::now();
    let mut held = false;
    loop {
        {
            let mut state = shared.lock();
            while state.has_orders() {
                if state.answered != state.pauses {
                    state.answered = state.pauses;
                    shared.changed.notify_all();
                }
                if state.stopped || state.fault.is_some() {
                    driver.take(&mut state.waiting);
                    return driver;
                }
                if state.paused {
                    state = shared.wait(state);
                    last = Instant::now();
                }
            }
            if !held {
                let wait = driver.clock().wait().saturating_sub(last.elapsed());
                if !wait.is_zero() {
                    // Whatever ends the wait, the time and the order are read again.
                    if cfg!(windows) {
                        // Other waits end there with the clock of the system, up to 15 ms late.
                        drop(state);
                        std::thread::sleep(wait.min(NAP));
                    } else {
                        drop(shared.changed.wait_timeout(state, wait));
                    }
                    continue;
                }
            }
        }
        if held {
            let Some(run) = look(&mut driver, &mut host, shared) else { return driver };
            held = !run;
            last = Instant::now();
            continue;
        }
        let now = Instant::now();
        let due = driver.clock().advance(now - last);
        last = now;
        // What is left over has passed since the last of these steps.
        let step = Duration::from_secs(1) / driver.clock().rate();
        let first = now.checked_sub(driver.clock().past() + step * due.steps.saturating_sub(1)).unwrap_or(now);
        for n in 0..due.steps {
            let Some(run) = look(&mut driver, &mut host, shared) else { return driver };
            if !run {
                held = true;
                break;
            }
            {
                // After the host, so this tick takes what has arrived meanwhile, and a fault that
                // the host has caught ends the thread.
                let mut state = shared.lock();
                if state.has_orders() {
                    break;
                }
                driver.take(&mut state.waiting);
            }
            if compute(&mut driver, shared, |sim, tick| host.publish(sim, tick, first + step * n)).is_none() {
                return driver;
            }
        }
    }
}

/// Let the host work before a tick. It notes its own steps, so without a fault
/// this needs no lock.
fn look<S: Simulation>(driver: &mut Driver<S>, host: &mut impl Host<S>, shared: &Shared<S::Command>) -> Option<bool> {
    match guard(|| host.before(HostDriver { driver, shared })) {
        Ok(run) => Some(run),
        Err(panic) => shared.settle(driver.tick(), Err(failed("the work after", driver.tick(), &panic))),
    }
}

/// The one way to compute a tick, for the loop and for the host.
fn compute<S: Simulation>(
    driver: &mut Driver<S>,
    shared: &Shared<S::Command>,
    publish: impl FnOnce(&S, Tick),
) -> Option<()> {
    let mut whole = false;
    let done = if driver.tick() == Tick(u64::MAX) {
        Err(Fault::new(format!("there is no tick after {}", u64::MAX)))
    } else {
        let tick = driver.tick().next();
        guard(|| driver.step()).map_err(|panic| failed("computing", tick, &panic)).and_then(|()| {
            whole = true;
            guard(|| publish(driver.sim(), tick)).map_err(|panic| failed("publishing", tick, &panic))
        })
    };
    let failed = done.is_err();
    let done = shared.settle(driver.tick(), done);
    if failed && whole {
        shared.lock().whole = true;
    }
    done
}

/// Run `work` and return what a panic said. After one the thread ends.
fn guard<T>(work: impl FnOnce() -> T) -> std::result::Result<T, String> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|panic| message(&*panic))
}

fn failed(doing: &str, tick: Tick, panic: &str) -> Fault {
    Fault::new(format!("{doing} tick {} failed: {panic}", tick.0))
}

fn message(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().copied();
    text.or_else(|| panic.downcast_ref::<String>().map(String::as_str)).unwrap_or("an unknown panic").to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::{Sender, channel};

    /// Far more than a slow and busy computer needs.
    const PATIENCE: Duration = Duration::from_secs(30);

    struct Still;

    impl Simulation for Still {
        type Command = ();
        fn restore(_: u64, _: &[u8]) -> Result<Self> {
            Ok(Self)
        }
        fn save(&self) -> Vec<u8> {
            Vec::new()
        }
        fn step(&mut self, _: Tick, _: &[()]) {}
        fn state_hash(&self) -> u64 {
            0
        }
        fn write_command(_: &(), _: &mut Vec<u8>) {}
        fn read_command(_: &[u8]) -> Result<()> {
            Ok(())
        }
    }

    /// Tells how often the mutex was taken until each of its calls.
    struct Idle(Sender<u64>);

    impl Host<Still> for Idle {
        fn before(&mut self, driver: HostDriver<'_, Still>) -> bool {
            let _ = self.0.send(driver.shared.locks.load(Ordering::Relaxed));
            true
        }
        fn publish(&mut self, _: &Still, _: Tick, _: Instant) {}
    }

    /// Between two ticks that are due at once: one for the orders, one for the finished tick.
    #[test]
    fn an_idle_host_costs_no_lock() {
        let (sender, locks) = channel();
        // So fast that ticks are always due.
        let driver = Driver::new(Still, Tick(0), crate::Clock::new(100_000_000, 8));
        let _worker = Worker::start_with(driver, Idle(sender)).unwrap();
        let locks: Vec<_> = (0..100).map(|_| locks.recv_timeout(PATIENCE).unwrap()).collect();
        assert_eq!(locks.windows(2).map(|pair| pair[1] - pair[0]).min(), Some(2));
    }

    /// The tick is held in `publish` until both orders are there, so the thread
    /// sees the pause only after it has been lifted.
    #[test]
    fn a_pause_that_is_lifted_at_once_still_returns() {
        let ((started, entered), (release, released)) = (channel(), channel::<()>());
        let worker = Worker::start(Driver::new(Still, Tick(0), crate::Clock::new(2000, 8)), move |_, tick| {
            let _ = started.send(tick);
            // Later ticks run freely, because the sender is gone by then.
            let _ = released.recv();
        });
        // `release` goes first, also when this test fails, and lets the thread end.
        let (worker, release) = (Arc::new(worker.unwrap()), release);
        assert_eq!(entered.recv_timeout(PATIENCE).unwrap(), Tick(1));
        let (sender, answers) = channel();
        for _ in 0..2 {
            let (worker, sender) = (worker.clone(), sender.clone());
            std::thread::spawn(move || sender.send(worker.pause()).unwrap());
        }
        let began = Instant::now();
        while worker.shared.lock().pauses < 2 {
            assert!(began.elapsed() < PATIENCE, "a pause does not arrive");
            std::thread::sleep(Duration::from_millis(1));
        }
        worker.resume().unwrap();
        drop(release);
        for _ in 0..2 {
            let answer = answers.recv_timeout(PATIENCE).expect("a pause got no answer");
            assert!(answer.unwrap() >= Tick(1));
        }
        let tick = worker.tick().unwrap().0;
        let began = Instant::now();
        while worker.tick().unwrap().0 < tick + 2 {
            assert!(began.elapsed() < PATIENCE, "the world does not go on");
            std::thread::sleep(Duration::from_micros(200));
        }
    }
}
