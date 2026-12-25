//! One game without a window that a bot has for itself: to play a move in it, to look, and to go back.
use super::moves::{Move, Name};
use crate::base::Base;
use crate::controls::Heard;
use crate::crash::guard;
use crate::game::{Game, Settings};
use crate::host::Host;
use crate::menu::Menu;
use crate::picture::Shot;
use crate::session::{self, Session};
use agentengine_core::{Fault, Result, Vec2};
use agentengine_ui::{Role, State};
use std::time::{Duration, Instant};

/// A place in time to which every runner can go back.
pub struct Moment<G: Game> {
    pub inner: session::Moment<G>,
    hands: Move,
    /// Pixels.
    pointer: Vec2,
    loads: u32,
}
impl<G: Game> Moment<G> {
    /// Of a game that somebody else plays, with what a bot has in its hands there.
    pub fn of(host: &Host<G>, hands: Move, pointer: Vec2) -> Self {
        Self { inner: host.session.moment(), hands, pointer, loads: 0 }
    }
    pub fn game(&self) -> &G {
        &self.inner.game
    }
    pub fn tick(&self) -> u64 {
        self.inner.tick.0
    }
}

pub struct Runner<G: Game> {
    pub host: Host<G>,
    hands: Move,
    pub pointer: Vec2,
    /// So many ticks more belong to a level that has just begun: it becomes solid, and the ways in it are found.
    loads: u32,
    /// When the present tick began, for somebody who looks whether it ever ends.
    pub pulse: Option<std::sync::Arc<Pulse>>,
}

/// The first ticks of a level.
const LOADS: u32 = 3;

/// Since when a bot computes the same tick. A tick that never ends can only be seen from outside.
#[derive(Default)]
pub struct Pulse(pub std::sync::Mutex<Option<Instant>>);
impl Pulse {
    fn set(&self, since: Option<Instant>) {
        if let Ok(mut own) = self.0.lock() {
            *own = since;
        }
    }
    /// Whether the present tick has lasted for longer than this.
    pub fn lasts(&self, time: Duration) -> bool {
        self.0.lock().is_ok_and(|since| since.is_some_and(|since| since.elapsed() > time))
    }
}

/// What a move has led to, beside the new state.
#[derive(Default)]
pub struct Played {
    pub ticks: u32,
    /// The longest tick, and the how manyeth of the move it was.
    pub slowest: (Duration, u32),
    /// The longest one that has loaded a level.
    pub loading: Duration,
    /// The game cannot go on.
    pub broken: Option<Fault>,
    /// A widget was not there, or refuses.
    pub refused: bool,
    /// The game wants to end.
    pub quit: bool,
    /// Commands of the interface.
    pub sent: usize,
}

/// A widget that somebody can use.
#[derive(Clone, Debug, PartialEq)]
pub struct Usable {
    pub path: Name,
    pub role: Role,
    pub text: String,
}

impl<G: Game> Runner<G> {
    /// In the first state of the game, or of one of its scenes.
    pub fn begin(base: Base, scene: Option<&str>, seed: u64) -> Result<Self> {
        let (game, _) = guard(|| session::first::<G>(seed, scene, &base, &Default::default()))
            .map_err(|fault| Fault { cause: format!("{} in `Game::new`", fault.cause), ..fault })??;
        let mut runner = Self::around(game, base, seed)?;
        runner.host.session.begins(scene);
        Ok(runner)
    }
    /// A copy of a game that has begun.
    pub fn at(start: &Moment<G>, base: Base) -> Result<Self> {
        let mut runner = Self::around(start.game().clone(), base, start.inner.seed)?;
        runner.back_to(start);
        Ok(runner)
    }
    fn around(game: G, base: Base, seed: u64) -> Result<Self> {
        let settings = Settings::of::<G>();
        let (size, canvas) = (settings.size, settings.canvas.into());
        let mut session = Session::around(game, base, settings)?;
        session.controls.resize(size, canvas);
        session.read_bindings();
        session.seed = seed;
        session.saves = crate::saves::shared(crate::saves::Saves::memory());
        Ok(Self { host: Host::new(session), hands: Move::default(), pointer: Vec2::ZERO, loads: LOADS, pulse: None })
    }

    pub fn game(&self) -> &G {
        &self.host.session.state.game
    }
    pub fn tick(&self) -> u64 {
        self.host.session.tick.0
    }

    pub fn moment(&self) -> Moment<G> {
        Moment {
            inner: self.host.session.moment(),
            hands: self.hands.clone(),
            pointer: self.pointer,
            loads: self.loads,
        }
    }
    pub fn back_to(&mut self, moment: &Moment<G>) {
        self.host.session.back_to(&moment.inner);
        self.host.menu = Menu::default();
        self.hands.clone_from(&moment.hands);
        self.pointer = moment.pointer;
        self.loads = moment.loads;
    }

    /// What the game asks the hands for in this state.
    pub fn heard(&self) -> Heard {
        let mut controls = self.host.session.controls.clone();
        controls.end_tick();
        let mut heard = Heard::default();
        // Some questions come only after the answer to another one was yes: where is the pointer, if the button is down?
        for _ in 0..3 {
            controls.asks.get_mut().heard = Some(Heard::default());
            let asked = guard(|| self.game().controls(&controls, &mut Vec::new()));
            let new = controls.asks.get_mut().heard.take().unwrap_or_default();
            // And others only when it was no.
            if asked.is_err() || !heard.add(new) {
                break;
            }
            for name in &heard.actions {
                let _ = controls.hold(name, None);
            }
        }
        heard.actions.retain(|name| !name.is_empty());
        heard
    }

    /// The widgets that can be used now, and whether there is an interface at all.
    pub fn widgets(&mut self) -> Result<(Vec<Usable>, bool)> {
        let size = self.host.size;
        self.host.look_only(|host| host.describe_ui(size, true))?;
        let tree = self.host.menu.ui()?.tree();
        let any = !tree.0.is_empty();
        let usable = |role: Role| {
            use Role::*;
            matches!(
                role,
                Button
                    | Toggle
                    | Check
                    | Radio
                    | Slider
                    | Stepper
                    | Number
                    | TextField
                    | TextArea
                    | Dropdown
                    | Tab
                    | Option
                    | Row
                    | Branch
                    | MenuItem
                    | Slot
            )
        };
        let hidden = [State::Disabled, State::Covered, State::Hidden, State::Listening];
        let found = tree.0.into_iter().filter(|one| usable(one.role) && !hidden.iter().any(|state| one.is(*state)));
        Ok((found.map(|one| Usable { path: one.path.into(), role: one.role, text: one.text }).collect(), any))
    }

    /// The hands do it, and the ticks pass.
    pub fn play(&mut self, one: &Move) -> Played {
        let mut played = Played::default();
        if let Err(fault) = guard(|| begin(&mut self.host, &mut self.hands, &mut self.pointer, one, &mut played.sent))
            .and_then(|done| done)
        {
            // A panic of the interface has its place. What a widget refuses has none.
            if fault.cause.contains("panicked") || fault.cause.contains("Game::ui") {
                played.broken = Some(fault);
                return played;
            }
            played.refused = true;
        }
        for i in 0..one.ticks.max(1) {
            let began = Instant::now();
            if let Some(pulse) = &self.pulse {
                pulse.set(Some(began));
            }
            let levels = self.host.session.base().library.began();
            self.host.session.step();
            self.host.session.forget_told();
            let took = began.elapsed();
            if self.host.session.base().library.began() != levels {
                self.loads = LOADS;
            }
            if self.loads > 0 {
                self.loads -= 1;
                played.loading = played.loading.max(took);
            } else if took > played.slowest.0 {
                played.slowest = (took, i);
            }
            if let Some(fault) = &self.host.session.broken {
                played.broken = Some(fault.clone());
                break;
            }
            played.ticks += 1;
            if self.host.session.quit {
                played.quit = true;
                break;
            }
        }
        if let Some(pulse) = &self.pulse {
            pulse.set(None);
        }
        played
    }

    /// Several moves, up to the first that breaks the game. Returns the last answer.
    pub fn play_all(&mut self, moves: &[Move]) -> Played {
        let mut last = Played::default();
        for one in moves {
            last = self.play(one);
            if last.broken.is_some() || last.quit {
                break;
            }
        }
        last
    }

    /// What the present state shows, without a graphics card. Where the pointer points to in the world is only right
    /// after this.
    pub fn look(&mut self) -> Result<()> {
        let shot = Shot::new(self.host.size);
        guard(|| self.host.look_only(|host| host.prepare(&shot).map(drop)))?
    }

    /// Mistakes that the game has told since it was brought here. The same once each.
    pub fn errors(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for (_, event) in self.host.session.log(agentengine_core::Tick(0)) {
            if event["level"] == "error"
                && let Some(text) = event["text"].as_str()
                && !all.iter().any(|known| known == text)
            {
                all.push(text.to_owned());
            }
        }
        all
    }
}

/// The hands do what a move asks for, before its first tick. `hands` is what they did before, and `sent` counts the
/// commands of the interface.
pub fn begin<G: Game>(
    host: &mut Host<G>,
    hands: &mut Move,
    pointer: &mut Vec2,
    one: &Move,
    sent: &mut usize,
) -> Result<()> {
    let before = std::mem::take(hands);
    *hands = Move { axes: one.axes.clone(), held: one.held.clone(), ..Move::default() };
    for (name, _) in before.axes.iter().filter(|(name, _)| !one.axes.iter().any(|(own, _)| own == name)) {
        host.session.controls.push(name, Some(0.))?;
    }
    for name in before.held.iter().filter(|name| !one.held.contains(name)) {
        host.key(name, false, None)?;
    }
    let mut done = Ok(());
    if let Some((path, act)) = &one.act {
        match host.act(path, act.clone()) {
            Ok(commands) => *sent += commands.len(),
            Err(fault) => done = Err(fault),
        }
    }
    if let Some(at) = one.point {
        *pointer = at;
        host.pointer(at)?;
    }
    for (name, value) in one.axes.iter().filter(|axis| !before.axes.contains(axis)) {
        host.session.controls.push(name, Some(*value))?;
    }
    for name in one.held.iter().filter(|name| !before.held.contains(name)) {
        host.key(name, true, None)?;
    }
    for name in &one.taps {
        let answer = host.key(name, true, Some(1))?;
        *sent += answer["commands"].as_array().map_or(0, Vec::len);
    }
    done
}
