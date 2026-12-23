//! Runs a simulation for as much time as has passed.
use crate::{Advance, Clock, Recorder, Replay, Simulation};
use agentengine_core::Tick;
use std::time::Duration;

/// Owns the simulation, so commands are the only way to change it and a
/// recording is always complete. It runs on the thread of the caller, for tests
/// and headless runs; a [`Worker`](crate::Worker) gives it a thread of its own.
pub struct Driver<S: Simulation> {
    sim: S,
    tick: Tick,
    clock: Clock,
    waiting: Vec<S::Command>,
    recorder: Option<Recorder>,
}

impl<S: Simulation> Driver<S> {
    /// `tick` is the tick that `sim` is the state of.
    pub fn new(sim: S, tick: Tick, clock: Clock) -> Self {
        Self { sim, tick, clock, waiting: Vec::new(), recorder: None }
    }

    /// Queue a command for the next step.
    pub fn send(&mut self, command: S::Command) {
        self.waiting.push(command);
    }

    /// Queue all of these for the next step, in their order.
    pub(crate) fn take(&mut self, commands: &mut Vec<S::Command>) {
        self.waiting.append(commands);
    }

    /// Run the steps that are due after `elapsed`. `publish` sees the state
    /// after each of them. Commands wait when no step is due.
    pub fn advance(&mut self, elapsed: Duration, mut publish: impl FnMut(&S, Tick)) -> Advance {
        let due = self.clock.advance(elapsed);
        for _ in 0..due.steps {
            self.step();
            publish(&self.sim, self.tick);
        }
        due
    }

    /// Run exactly one step, whatever the time. The tick counts as done, and
    /// its commands are recorded, only when the step comes back.
    pub fn step(&mut self) {
        let commands = std::mem::take(&mut self.waiting);
        let tick = self.tick.next();
        self.sim.step(tick, &commands);
        self.tick = tick;
        if let Some(recorder) = &mut self.recorder {
            recorder.record(self.tick, &commands, &self.sim);
        }
    }

    /// Start a new recording from the present state, with a hash every `every` ticks.
    pub fn record(&mut self, seed: u64, every: u32) {
        self.recorder = Some(Recorder::new(seed, self.tick, &self.sim, every));
    }

    /// End the recording, if there is one.
    pub fn finish(&mut self) -> Option<Replay> {
        self.recorder.take().map(|recorder| recorder.finish(&self.sim))
    }

    pub fn sim(&self) -> &S {
        &self.sim
    }

    /// For tools that change the state from outside. A recording that runs is true only up to here.
    pub fn sim_mut(&mut self) -> &mut S {
        &mut self.sim
    }

    /// The last finished tick.
    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub(crate) fn clock(&mut self) -> &mut Clock {
        &mut self.clock
    }

    /// See [`Clock::fraction`].
    pub fn fraction(&self) -> f64 {
        self.clock.fraction()
    }

    pub fn into_sim(self) -> S {
        self.sim
    }
}
