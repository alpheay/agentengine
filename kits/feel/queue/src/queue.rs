//! What the player sees of a game whose state is already further: one thing after the other, at a speed that they
//! choose.
use agentengine_game::prelude::*;
use std::collections::VecDeque;

/// Things that are shown one after the other, such as an enum of the game with `Move`, `Strike`, `Number` and `Fall`.
/// Keep it in the state. The rules decide everything at once and push what there is to see.
///
/// Call one of these once in each tick: [`play`](Self::play), if a thing changes as long as it is shown, or
/// [`step`](Self::step), if it only has to begin.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Queue<T> {
    /// 2 shows everything twice as fast, and 0 holds the picture. Such as `if input.held("fast") { 3. } else { 1. }`.
    #[reflect(min = 0)]
    pub speed: f64,
    now: Option<Shown<T>>,
    next: VecDeque<Shown<T>>,
}

/// One of them. A pause has nothing to show.
#[derive(Clone, Debug, PartialEq, Reflect)]
struct Shown<T> {
    what: Option<T>,
    /// How long it is shown, and for how long it has been shown at the end of this tick and of the one before.
    seconds: f64,
    time: f64,
    before: f64,
}

/// How far something is that is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// From 0 to 1. Everything gets to 1, also when it is skipped.
    pub share: f64,
    /// It is seen for the first time: for a sound, or a clip.
    pub begins: bool,
    /// It is seen for the last time.
    pub ends: bool,
}

/// Seconds that are lost to rounding.
const CLOSE: f64 = 1e-9;

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self { speed: 1., now: None, next: VecDeque::new() }
    }
}

impl<T: Clone> Queue<T> {
    /// Show this after everything else, for so many seconds. With 0 the next one begins together with it.
    pub fn push(&mut self, what: T, seconds: f64) {
        self.next.push_back(Shown::new(Some(what), seconds));
    }
    /// Show nothing new for a while.
    pub fn pause(&mut self, seconds: f64) {
        self.next.push_back(Shown::new(None, seconds));
    }

    /// One tick. What begins to be shown in it comes back, for a game that needs no more than that:
    ///
    /// ```ignore
    /// let mut seconds = step.seconds;
    /// // More than one, if some have 0 seconds. The time passes only once.
    /// while let Some(what) = self.queue.step(std::mem::take(&mut seconds)) { .. }
    /// ```
    pub fn step(&mut self, seconds: f64) -> Option<T> {
        let mut left = seconds.max(0.) * self.speed.max(0.);
        if let Some(now) = &mut self.now {
            if !now.go_on(&mut left, seconds > 0.) {
                return None;
            }
            self.now = None;
        }
        loop {
            let mut next = self.next.pop_front()?;
            if next.what.is_some() || next.seconds > left + CLOSE {
                next.time = left.min(next.seconds);
                let what = next.what.clone();
                self.now = Some(next);
                return what;
            }
            left -= next.seconds;
        }
    }

    /// One tick. `show` is called for all that is seen in it, with how far that is: mostly for one, and at the change
    /// from one to the next for both. Everything is shown with a share of 1 at its end, so what moves arrives.
    pub fn play(&mut self, seconds: f64, mut show: impl FnMut(&T, Moment)) {
        let mut left = seconds.max(0.) * self.speed.max(0.);
        loop {
            let begins = self.now.is_none();
            if begins {
                self.now = self.next.pop_front();
            }
            let Some(now) = &mut self.now else { return };
            let ends = now.go_on(&mut left, !begins);
            let moment = Moment { share: if ends { 1. } else { now.share(1.) }, begins, ends };
            if let Some(what) = &now.what {
                show(what, moment);
            }
            if !ends {
                return;
            }
            self.now = None;
        }
    }

    /// Something is shown or waits for it. Whether the player has to wait too is up to the game:
    /// `if self.queue.is_busy() { return; }` in `controls`, or [`skip_all`](Self::skip_all) when the next move is made.
    pub fn is_busy(&self) -> bool {
        self.now.is_some() || !self.next.is_empty()
    }
    /// What is shown now. During a pause it is nothing.
    pub fn now(&self) -> Option<&T> {
        self.now.as_ref()?.what.as_ref()
    }
    /// How far it is, from 0 to 1.
    pub fn share(&self) -> f64 {
        self.share_at(1.)
    }
    /// The same between two ticks, for what `draw` places itself: `queue.share_at(frame.weight)`.
    pub fn share_at(&self, weight: f64) -> f64 {
        self.now.as_ref().map_or(0., |now| now.share(weight))
    }

    /// End what is shown now, in the next tick.
    pub fn skip(&mut self) {
        self.now.iter_mut().for_each(Shown::end);
    }
    /// End everything in the next tick. All of it is still told once, in its order, so that nothing is left halfway.
    pub fn skip_all(&mut self) {
        self.now.iter_mut().chain(&mut self.next).for_each(Shown::end);
    }
    /// Forget everything, such as for a new game.
    pub fn clear(&mut self) {
        (self.now, self.next) = (None, VecDeque::new());
    }
}

impl<T> Shown<T> {
    fn new(what: Option<T>, seconds: f64) -> Self {
        Self { what, seconds: if seconds.is_finite() { seconds.max(0.) } else { 0. }, time: 0., before: 0. }
    }
    /// Let time pass. `true` at the end, and then something may be `left`.
    fn go_on(&mut self, left: &mut f64, remember: bool) -> bool {
        if remember {
            self.before = self.time;
        }
        let needs = (self.seconds - self.time).max(0.);
        let ends = *left >= needs - CLOSE;
        self.time += left.min(needs);
        *left = (*left - needs).max(0.);
        ends
    }
    fn share(&self, weight: f64) -> f64 {
        let time = self.before + (self.time - self.before) * weight;
        if self.seconds > 0. { (time / self.seconds).clamp(0., 1.) } else { 1. }
    }
    fn end(&mut self) {
        self.seconds = self.time;
    }
}

/// Slow at both ends, for a way from here to there: `from.lerp(to, ease(at.share))`.
pub fn ease(share: f64) -> f64 {
    let share = share.clamp(0., 1.);
    share * share * (3. - 2. * share)
}
/// Up and down again, for a hop: 0 at both ends and 1 in the middle.
pub fn arc(share: f64) -> f64 {
    let share = share.clamp(0., 1.);
    4. * share * (1. - share)
}
/// A blow without a clip: a little back, hard ahead and home again. At 1 it hits, and that is after [`HIT`] of the
/// time.
pub fn lunge(share: f64) -> f64 {
    let share = share.clamp(0., 1.);
    let part = |from: f64, to: f64| ease((share - from) / (to - from));
    match share {
        ..0.3 => -0.25 * part(0., 0.3),
        0.3..HIT => -0.25 + 1.25 * part(0.3, HIT) * part(0.3, HIT),
        _ => 1. - part(HIT, 1.),
    }
}
/// When a [`lunge`] hits, as a part of its time.
pub const HIT: f64 = 0.45;
