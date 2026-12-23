//! Parallel work whose result never depends on which thread finished first.
use rayon::prelude::*;
use std::{
    cell::Cell,
    panic::{AssertUnwindSafe, catch_unwind},
};

/// Run `work` for each item on the pool. Results come back in item order.
pub fn map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync + Send) -> Vec<R> {
    items.par_iter().map(work).collect()
}

thread_local! {
    static ATTEMPTS: Cell<u32> = const { Cell::new(0) };
}
/// Run `work`, or return `None` if it panics. The program goes on.
pub fn attempt<T>(work: impl FnOnce() -> T) -> Option<T> {
    ATTEMPTS.set(ATTEMPTS.get() + 1);
    let result = catch_unwind(AssertUnwindSafe(work));
    ATTEMPTS.set(ATTEMPTS.get() - 1);
    result.ok()
}
/// Whether a panic on this thread ends in [`attempt`]. A panic hook can ask.
pub fn attempting() -> bool {
    ATTEMPTS.get() > 0
}

/// A job started on one tick and collected on a fixed later tick, so the
/// simulation sees the result at the same moment on a fast and a slow computer.
/// What every thread of the game gets, the first one included. A Mac gives the first thread
/// this much, Windows only 1 MB and the standard library 2 MB, and a stage or a journey moved
/// a few times by value needs more in a build that is not optimised.
pub const STACK: usize = 8 << 20;

/// Gives the threads of the pool as much [`STACK`]. Call it before the first job.
pub fn prepare() {
    // Somebody was faster, for example a test: then the pool stays as it is.
    let _ = rayon::ThreadPoolBuilder::new().stack_size(STACK).build_global();
}

pub struct Pending<T> {
    receiver: std::sync::mpsc::Receiver<T>,
}

impl<T: Send + 'static> Pending<T> {
    pub fn spawn(work: impl FnOnce() -> T + Send + 'static) -> Self {
        let (sender, receiver) = std::sync::mpsc::channel();
        // A panic that leaves the closure would end the whole program.
        rayon::spawn(move || drop(attempt(move || sender.send(work()))));
        Self { receiver }
    }
    /// The same on a thread of its own, for work that waits for a disk or holds a lock. On
    /// the pool such a job could take up another one that waits for the same lock.
    pub fn apart(work: impl FnOnce() -> T + Send + 'static) -> Self {
        let (sender, receiver) = std::sync::mpsc::channel();
        let job = move || drop(attempt(move || sender.send(work())));
        // Without a thread the sender is dropped, and the owner sees a job without a result.
        let _ = std::thread::Builder::new().stack_size(STACK).spawn(job);
        Self { receiver }
    }
    /// Keep a long job and its nested parallel maps off the pool that serves each frame.
    pub fn isolated(work: impl FnOnce() -> T + Send + 'static) -> Self {
        Self::apart(move || {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(2)
                // This private pool only runs the caught job, including its stolen subtasks.
                .start_handler(|_| ATTEMPTS.set(1))
                .stack_size(STACK)
                .build()
                .expect("Cannot start background workers");
            pool.install(work)
        })
    }
    /// Poll a presentation job without waiting. A ready value is consumed.
    /// Simulation code must use collect at a predetermined tick instead.
    pub fn try_collect(&self) -> Result<T, std::sync::mpsc::TryRecvError> {
        self.receiver.try_recv()
    }
    /// The result, waiting for it if necessary. `None` if the job panicked.
    pub fn collect(self) -> Option<T> {
        self.receiver.recv().ok()
    }
}

#[test]
fn isolated_jobs_keep_nested_maps_off_the_frame_pool() {
    let task = Pending::isolated(|| map(&[0; 4], |_| rayon::current_num_threads()));
    assert_eq!(task.collect(), Some(vec![2; 4]));
    let task = Pending::isolated(|| {
        assert!(attempting());
        rayon::broadcast(|_| attempting())
    });
    assert_eq!(task.collect(), Some(vec![true; 2]));
    assert!(!attempting());
}

#[test]
fn a_panicking_job_has_no_result() {
    for start in [Pending::spawn as fn(fn() -> i32) -> _, Pending::apart] {
        assert_eq!(start(|| panic!("a job of the test")).collect(), None);
        let job = start(|| panic!("another job of the test"));
        let state = loop {
            match job.try_collect() {
                Err(std::sync::mpsc::TryRecvError::Empty) => std::thread::yield_now(),
                state => break state,
            }
        };
        assert_eq!(state, Err(std::sync::mpsc::TryRecvError::Disconnected));
        assert_eq!(start(|| 7).collect(), Some(7));
    }
    assert_eq!(attempt(attempting), Some(true));
    assert!(attempt(|| panic!("in the test")).is_none_or(|()| false) && !attempting());
}

/// `.cargo/config.toml` gives it to every test.
#[test]
fn tests_have_the_stack_of_the_game() {
    let size = std::env::var("RUST_MIN_STACK").expect("set by Cargo").parse::<usize>().expect("bytes");
    assert!(size >= STACK, "tests have {size} bytes of stack and need at least {STACK}");
}
