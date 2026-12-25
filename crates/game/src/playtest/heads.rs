//! Several copies of a bot that try its moves at the same time. What comes out is the same as if it had tried one after
//! the other, on every computer: it takes the answers in its own order, and forgets those that it does not need.
use super::archive::Seen;
use super::explore::Explorer;
use super::moves::Move;
use super::runner::Moment;
use crate::crash::guard;
use crate::game::Game;
use agentengine_core::{Fault, Result};
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

/// The state after some moves and what is seen there, or nothing if they cannot be done.
pub type End<G> = Option<(Seen, Moment<G>)>;

/// Something to try.
pub struct Task<G: Game> {
    pub from: Arc<Moment<G>>,
    pub moves: Vec<Move>,
    /// Look at all that is there, and not only where the player is.
    pub well: bool,
}

struct Desk<G: Game> {
    /// The answers to an older round come too late.
    round: u64,
    open: BTreeMap<usize, Task<G>>,
    done: BTreeMap<usize, Result<End<G>>>,
    closed: bool,
}

/// Where the bot and its copies meet.
pub struct Heads<G: Game>(Mutex<Desk<G>>, Condvar);

impl<G: Game> Default for Heads<G> {
    fn default() -> Self {
        Self(Mutex::new(Desk { round: 0, open: BTreeMap::new(), done: BTreeMap::new(), closed: false }), Condvar::new())
    }
}

impl<G: Game> Heads<G> {
    fn desk(&self) -> MutexGuard<'_, Desk<G>> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    fn wait<'a>(&self, desk: MutexGuard<'a, Desk<G>>) -> MutexGuard<'a, Desk<G>> {
        self.1.wait(desk).unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// What a copy does until the bot has played.
    pub fn help(&self, bot: &mut Explorer<G>) {
        let mut desk = self.desk();
        while !desk.closed {
            let round = desk.round;
            let Some((i, task)) = desk.open.pop_first() else {
                desk = self.wait(desk);
                continue;
            };
            drop(desk);
            let end = attempt(bot, &task);
            desk = self.desk();
            if desk.round == round {
                desk.done.insert(i, end);
                self.1.notify_all();
            }
        }
    }

    /// Put new tasks on the desk, and take away what is left of the others.
    pub fn ask(&self, tasks: impl Iterator<Item = Task<G>>) {
        let mut desk = self.desk();
        desk.round += 1;
        desk.done.clear();
        desk.open = tasks.enumerate().collect();
        self.1.notify_all();
    }

    /// The answer to one of them. Until it is there the bot does one itself.
    pub fn answer(&self, bot: &mut Explorer<G>, i: usize) -> Result<End<G>> {
        let mut desk = self.desk();
        loop {
            if let Some(end) = desk.done.remove(&i) {
                return end;
            }
            let Some((other, task)) = desk.open.pop_first() else {
                if desk.closed {
                    return Err(Fault::new("the bot has ended before its time"));
                }
                desk = self.wait(desk);
                continue;
            };
            drop(desk);
            let end = attempt(bot, &task);
            if other == i {
                return end;
            }
            desk = self.desk();
            desk.done.insert(other, end);
        }
    }

    pub fn close(&self) {
        self.desk().closed = true;
        self.1.notify_all();
    }
}

fn attempt<G: Game>(bot: &mut Explorer<G>, task: &Task<G>) -> Result<End<G>> {
    guard(|| {
        bot.runner.back_to(&task.from);
        let played = bot.runner.play_all(&task.moves);
        if played.broken.is_some() || played.refused || played.quit {
            return Ok(None);
        }
        let seen = if task.well { bot.look_well()? } else { bot.glance() };
        Ok(Some((seen, bot.runner.moment())))
    })?
}

/// Nobody waits for a bot that has played, or cannot any more.
pub struct Closing<'a, G: Game>(pub &'a Heads<G>);
impl<G: Game> Drop for Closing<'_, G> {
    fn drop(&mut self) {
        self.0.close();
    }
}
