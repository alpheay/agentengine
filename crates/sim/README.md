# agentengine-sim

Runs a simulation in fixed steps, hands its results to the renderer, records it
and finds the first tick where two runs differ.

## Interface

```rust
impl Simulation for World { /* restore, save, step, state_hash, write_command, read_command */ }

let mut driver = Driver::new(world, Tick(0), Clock::default()); // 60 steps per second
driver.record(seed, 60);                                        // a hash every 60 ticks
driver.send(command);
driver.advance(elapsed, |world, tick| { /* fill and publish a snapshot */ });

let worker = Worker::start(driver, publish)?;  // the same on a thread of its own
worker.send(command)?;                         // also pause, resume, tick
let mut driver = worker.stop()?;               // waits for the thread
// `Worker::start_with(driver, host)` lets a `Host` work before every tick, hold the world and step it.
// `Host::publish` also gets the moment at which the tick was due, to place pictures between ticks.

let replay = driver.finish();                  // Replay::to_bytes, Replay::from_bytes
let result = check::<World>(&replay)?;         // Check { compared, difference }
let (writer, reader) = triple(Snapshot::new);  // the newest snapshot for another thread
```

- `Player` steps through a replay by hand, to look at the state around a difference.
- `first_difference` compares two lists of hashes, for runs on two machines.
- `StateHash` is the hash behind `state_hash`. Feed it every number of the state.

## Invariants

- Only `Worker` reads a clock and starts a thread. A `step` must not do either,
  and must not use a global random state. `Driver` is told the elapsed time.
- With a `Worker`, live input decides which tick takes a command. The recording
  holds each command with that tick, and playback depends on nothing else.
- A tick counts as done, for `tick` and for the recording, when its step has
  come back. A panic ends the thread; `tick`, `send`, `pause`, `resume` and
  `stop` then return the fault, which names the tick. If only `publish` has
  failed, `Stopped::driver` still has the whole state of that tick. So does the end of the
  numbers after tick `u64::MAX`.
- The moments in `Host::publish` are exactly one step apart. The calls are not: a tick is ready a little later each
  time, and a picture that goes by the calls shows uneven motion.
- On Windows the thread sleeps in short pieces, because only `thread::sleep` has a fine
  timer there. An order waits up to 5 ms.
- Every `pause` gets an answer, also when another thread resumes at once.
- `step(tick)` computes the state *of* `tick`. The hash of tick `n` is taken
  after `n` steps.
- After a long gap at most 8 steps run. The rest of the time is dropped and
  reported in `Advance::dropped`, not caught up.
- Commands wait for the next step and keep their order. A `Host` sends and
  steps through its `HostDriver`, which first takes what the player has sent.
  Its steps count, and fail, like those of the loop.
- `StateHash` takes numbers, not memory: 64-bit words, floats by their bits, all
  NaNs alike. It gives the same result on every platform. Changing it makes
  every replay useless, so `hash::tests::never_changes` holds fixed values.
- A replay is played back only if that proves something: its commands lie inside
  the session, its hashes reach from the first tick to the last, and it has at
  most `LONGEST` ticks. A damaged file is an error, never a panic.

## Test

`cargo test -p agentengine-sim`. `tests/session.rs` has a small complete simulation that
also serves as an example.
