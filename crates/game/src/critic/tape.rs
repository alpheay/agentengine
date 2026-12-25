//! What the player did, so that the same ticks can be computed again.
use crate::controls::Controls;
use crate::game::Game;
use crate::host::Host;
use crate::session::Session;
use agentengine_core::Result;

/// From a state on: what the hands did before each tick.
struct Run<G: Game> {
    start: Session<G>,
    hands: Vec<(Controls, Vec<G::Command>)>,
}

pub struct Tape<G: Game> {
    runs: Vec<Run<G>>,
    /// How often the state had been changed by somebody else when the last run began.
    edits: u32,
}

/// Where a replay is.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub tick: u64,
    /// The first tick after somebody has changed the state, or the very first.
    pub first: bool,
    /// How many ticks of the tape are still to come.
    pub left: usize,
}

impl<G: Game> Tape<G> {
    pub fn new() -> Self {
        Self { runs: Vec::new(), edits: 0 }
    }
    /// Before each tick. It costs a copy of the game only when somebody has changed that, and else nearly nothing.
    pub fn before(&mut self, session: &Session<G>) {
        if self.runs.is_empty() || self.edits != session.edits {
            self.edits = session.edits;
            let Ok(start) = session.copy() else { return };
            // Two in the same tick: nothing was played between them.
            self.runs.retain(|run| !run.hands.is_empty());
            self.runs.push(Run { start, hands: Vec::new() });
        }
        if let Some(run) = self.runs.last_mut() {
            run.hands.push((session.controls.clone(), session.waiting().to_vec()));
        }
    }
    pub fn len(&self) -> usize {
        self.runs.iter().map(|run| run.hands.len()).sum()
    }
    /// The first and the last tick. A saved game that is loaded goes back to its own.
    pub fn ticks(&self) -> Option<[u64; 2]> {
        let first = self.runs.iter().map(|run| run.start.tick.0 + 1).min()?;
        let last = self.runs.iter().map(|run| run.start.tick.0 + run.hands.len() as u64).max()?;
        Some([first.min(last), last])
    }
    /// The game before each of its runs.
    pub fn starts(&self) -> impl Iterator<Item = &Session<G>> {
        self.runs.iter().map(|run| &run.start)
    }
    /// The hands of all ticks, for who wants to know what was pressed.
    pub fn hands(&self) -> impl Iterator<Item = &(Controls, Vec<G::Command>)> {
        self.runs.iter().flat_map(|run| &run.hands)
    }
}

impl<G: Game> Host<G> {
    /// Compute the ticks of a tape once more, and look after each of them. The session of the host is the one of the
    /// replay meanwhile, and nobody sends anything to it. `visit` ends it with `false`.
    pub(super) fn replay(
        &mut self,
        tape: &Tape<G>,
        visit: &mut dyn FnMut(&mut Self, Moment) -> Result<bool>,
    ) -> Result<()> {
        let (edges, menu) = (self.size, std::mem::take(&mut self.menu));
        let done = self.look_only(|host| {
            let mut left = tape.len();
            for run in &tape.runs {
                let mut session = run.start.copy()?;
                std::mem::swap(&mut session, &mut host.session);
                let mut played = Ok(true);
                for (i, (controls, commands)) in run.hands.iter().enumerate() {
                    left -= 1;
                    host.session.take_over(controls.clone(), commands.clone());
                    host.session.step();
                    if host.session.broken.is_some() {
                        break;
                    }
                    let moment = Moment { tick: host.session.tick.0, first: i == 0, left };
                    played = visit(host, moment);
                    if !matches!(played, Ok(true)) {
                        break;
                    }
                }
                std::mem::swap(&mut session, &mut host.session);
                if !played? {
                    break;
                }
            }
            Ok(())
        });
        (self.size, self.menu) = (edges, menu);
        done
    }
}
