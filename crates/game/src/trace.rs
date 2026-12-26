//! Why did this input do nothing? What came of each key, step by step, up to the place where the way ends.
//!
//! The hands are written down while the game goes on, and nothing else. Then the same ticks are computed twice more,
//! aside: with an input and without it. What differs between the two is what came of it, however much moves by itself.
mod notes;
#[cfg(test)]
mod tests;
mod text;
mod twin;

use crate::controls::Controls;
use crate::game::Game;
use crate::host::{Host, known};
use crate::last::changed;
use crate::menu::Menu;
use crate::tape::{Stretch, Tape};
use agentengine_core::{Fault, Result};
use agentengine_reflect::{Change, Value, json};

pub(crate) use notes::{Heeded, Notes, Taken};

/// What came of each input: what [`Play::trace`](crate::Play::trace) and `agentengine trace "STEPS"` find. It prints as a
/// short report.
///
/// ```no_run
/// # use agentengine_game::prelude::*;
/// # fn test<G: Game>() -> Result<()> {
/// use agentengine_game::trace::Verdict;
/// let mut play = Play::<G>::new(1)?;
/// let trace = play.trace(|play| {
///     play.press("space").step(30);
/// })?;
/// println!("{trace}");
/// assert_eq!(trace.inputs[0].verdict, Verdict::Works { ticks: 1 });
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct Trace {
    /// The first and the last tick that was looked at.
    pub ticks: [u64; 2],
    /// In the order in which they came.
    pub inputs: Vec<Input>,
    /// What else to know.
    pub notes: Vec<String>,
    /// How long a tick took in milliseconds: usually, and the slowest with its number.
    pub time: Option<(f64, f64, u64)>,
    /// What to say when there is no input at all.
    idle: Option<String>,
}

/// One key, button, stick, click or command, and what came of it.
#[derive(Clone, Debug)]
pub struct Input {
    /// As in a script: `space`, `jump`, `axis walk 1`, `send Jump`, or `click menu/play`.
    pub name: String,
    /// The first tick that has seen it.
    pub tick: u64,
    /// The widget that has used it, and why it did.
    pub taken: Option<(String, String)>,
    /// The actions and axes that have this key.
    pub bound: Vec<String>,
    /// The names by which the game has asked for it, while it was down.
    pub asked: Vec<String>,
    /// The commands that came of it, each once, with the first tick.
    pub commands: Vec<(u64, String)>,
    /// What [`Step::refuse`](crate::Step::refuse) has said: what, and why.
    pub refused: Vec<(String, String)>,
    /// Parts of the state in the first tick in which some are others than without this input. `before` is without it.
    pub changed: Vec<Change>,
    /// The same at the end of what was looked at.
    pub left: Vec<Change>,
    /// The tick of `changed`.
    when: u64,
    /// So many at the end of the two lists are about dust, pictures of a walk and the camera.
    loose: [usize; 2],
    /// The tick of that end.
    pub until: u64,
    /// What has touched what, what was logged and heard because of it.
    pub events: Vec<(u64, String)>,
    /// What helps to find the cause.
    pub hints: Vec<String>,
    pub verdict: Verdict,
}

/// Where the way of an input ends.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// The state is another one because of it. 1 is the very tick that has seen it.
    Works { ticks: u64 },
    /// The interface has used it, and the game has not heard of it.
    Eaten { by: String },
    /// A click on a widget that is disabled.
    Disabled { by: String },
    /// No action or axis has this key, and the game does not ask for the key itself.
    Unbound,
    /// The game has not asked for it while it was down.
    NeverAsked,
    /// A press is only the moment in which a key goes down.
    DownAlready,
    /// A stick was moved too little.
    DeadZone { moved: f64, dead: f64 },
    /// The game has asked for it, and has sent nothing else than without it.
    NoCommand,
    /// The game says why, with [`Step::refuse`](crate::Step::refuse).
    Refused { why: String },
    /// A command came of it, and the state is the same as without it.
    NothingChanged,
    /// Only these parts of the state were others, for so many ticks, and nothing came of that.
    OnlyNoted { paths: Vec<String>, ticks: u64 },
    /// The game has stopped with a fault, and without the input it goes on.
    Stopped { why: String },
    /// A recording gives the commands, and nobody else.
    Played,
    /// There were too many.
    NotLookedAt,
}

impl Verdict {
    pub fn is_good(&self) -> bool {
        matches!(self, Self::Works { .. })
    }
    /// In one word, for a program.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Works { .. } => "works",
            Self::Eaten { .. } => "eaten",
            Self::Disabled { .. } => "disabled",
            Self::Unbound => "unbound",
            Self::NeverAsked => "never_asked",
            Self::DownAlready => "down_already",
            Self::DeadZone { .. } => "dead_zone",
            Self::NoCommand => "no_command",
            Self::Refused { .. } => "refused",
            Self::NothingChanged => "nothing_changed",
            Self::OnlyNoted { .. } => "only_noted",
            Self::Stopped { .. } => "stopped",
            Self::Played => "played",
            Self::NotLookedAt => "not_looked_at",
        }
    }
}

/// Which of the ticks that have passed.
#[derive(Clone, Copy)]
enum Past {
    Last(u64),
    Ticks([u64; 2]),
}

/// Writes down what the hands do until somebody wants to know.
pub(crate) struct Tracing<G: Game> {
    pub tape: Tape<G>,
    /// The hands before all of it.
    before: Controls,
}

impl<G: Game> Host<G> {
    /// `trace`: begin to write down, or end that and tell. With `ticks` or `last` it is about what has happened already.
    pub(crate) fn trace_verb(&mut self, args: &Value) -> Result<Value> {
        known(args, "trace", &["start", "stop", "ticks", "last"])?;
        if args["start"] == true {
            self.begin_trace();
            return Ok(json!({"tracing": true}));
        }
        if args["stop"] == true {
            self.trace = None;
            return Ok(json!({"tracing": false}));
        }
        let trace = match (&args["ticks"], &args["last"]) {
            (Value::Null, Value::Null) => self.traced()?,
            (Value::Null, last) => {
                let ticks = last.as_u64().filter(|ticks| *ticks > 0);
                let ticks = ticks.ok_or_else(|| Fault::new("`last` is how many ticks").fix("such as 300 for 5 s"))?;
                self.trace_past(Past::Last(ticks))?
            }
            (ticks, _) => {
                let end = |i: usize| ticks[i].as_u64();
                let (Some(from), Some(to)) = (end(0), end(1)) else {
                    return Err(Fault::new("`ticks` are the first and the last tick").fix("such as [120, 180]"));
                };
                self.trace_past(Past::Ticks([from, to]))?
            }
        };
        let mut value = trace.to_value();
        value["text"] = trace.to_string().into();
        Ok(value)
    }

    /// From now on write down what the hands do.
    pub(crate) fn begin_trace(&mut self) {
        self.trace = Some(Box::new(Tracing { tape: Tape::new(), before: self.session.controls.clone() }));
    }
    /// What came of all input since then.
    pub(crate) fn traced(&mut self) -> Result<Trace> {
        let tracing = self.trace.take().ok_or_else(|| Fault::new("nobody has begun a trace"))?;
        self.note_aside();
        let stretches = tracing.tape.stretches();
        let all = self.follow(&tracing.tape, &stretches, &numbers(&stretches), Some(&tracing.before))?;
        if let (None, Some(fault)) = (&all, &self.session.broken) {
            return Err(Fault::new(format!("the game has stopped, and no input does anything: {}", fault.cause))
                .fix("`restart`, or `load` a state from before"));
        }
        let mut trace = all.ok_or_else(|| {
            Fault::new("no time has passed, so nothing came of any input").fix("let the script `step`, such as 30")
        })?;
        trace.close();
        Ok(trace)
    }

    /// The same for ticks that have passed already.
    fn trace_past(&mut self, wish: Past) -> Result<Trace> {
        self.note_aside();
        let tape = self.history.as_ref().ok_or_else(|| {
            Fault::new("this game does not remember its last ticks")
                .fix("a game that `agentengine run` or `play` has started does; `trace { STEPS }` works in any")
        })?;
        let stretches = tape.stretches();
        let all = numbers(&stretches);
        if all.is_empty() {
            return Err(Fault::new(format!("nothing has happened yet, the game is at tick {}", self.session.tick.0))
                .fix("play first, or `trace { press space; step 30 }`"));
        }
        // From the newest on: after a `load` the same numbers come again, and those of now are meant.
        let (mut left, mut end) = match wish {
            Past::Last(ticks) => (ticks, u64::MAX),
            Past::Ticks([_, to]) => (0, to),
        };
        let mut parts: Vec<(usize, [u64; 2])> = Vec::new();
        for (k, [a, b]) in all.iter().rev().copied() {
            let part = match wish {
                Past::Last(_) => [(b + 1).saturating_sub(left).max(a), b],
                Past::Ticks([from, _]) => [from.max(a), end.min(b)],
            };
            if part[0] <= part[1] {
                parts.insert(0, (k, part));
                (left, end) = (left.saturating_sub(part[1] + 1 - part[0]), part[0] - 1);
            }
        }
        let mut trace = self.follow(tape, &stretches, &parts, None)?.ok_or_else(|| {
            let known: Vec<String> = all.iter().map(|(_, [a, b])| format!("{a}..{b}")).collect();
            let [from, to] = if let Past::Ticks(ticks) = wish { ticks } else { [0; 2] };
            Fault::new(format!("ticks {from}..{to} are not remembered"))
                .fix(format!("ask for some of {}", known.join(", ")))
        })?;
        trace.close();
        match wish {
            Past::Last(ticks) if left > 0 => {
                trace.notes.push(format!("only the last {} ticks are remembered", ticks - left));
            }
            Past::Ticks(ticks) if trace.ticks != ticks => {
                trace.notes.push(format!("only ticks {}..{} of these are remembered", trace.ticks[0], trace.ticks[1]));
            }
            _ => {}
        }
        let change = |pair: &[(usize, [u64; 2])]| {
            let (old, new) = (pair[0].1, &stretches[pair[1].0]);
            (old[1], new.start.tick.0, new.lost)
        };
        let changes: Vec<_> = parts.windows(2).map(change).collect();
        let lost = if matches!(wish, Past::Last(_)) { tape.lost() } else { 0 };
        trace.notes.extend(changed(&changes, lost));
        Ok(trace)
    }

    /// What came of all input in these ticks of some stretches, one after the other.
    fn follow(
        &self,
        tape: &Tape<G>,
        stretches: &[Stretch<G>],
        parts: &[(usize, [u64; 2])],
        before: Option<&Controls>,
    ) -> Result<Option<Trace>> {
        let mut all: Option<Trace> = None;
        for (k, ticks) in parts {
            let old = k.checked_sub(1).and_then(|k| stretches[k].hands.last());
            let is_last = k + 1 == stretches.len() && tape.is_up_to(&self.session);
            let now = is_last.then_some(&self.session);
            let trace = twin::look(&stretches[*k], *ticks, old.map(|(controls, _)| controls).or(before), now)?;
            match &mut all {
                Some(all) => all.add(trace),
                None => all = Some(trace),
            }
        }
        Ok(all)
    }
}

/// The first and the last tick of each stretch that has some.
fn numbers<G: Game>(stretches: &[Stretch<G>]) -> Vec<(usize, [u64; 2])> {
    stretches.iter().enumerate().filter_map(|(k, stretch)| Some((k, stretch.ticks()?))).collect()
}

impl<G: Game> Host<G> {
    /// Before a tick: what the interface has used goes along with the hands.
    pub(crate) fn note_aside(&mut self) {
        for notes in [&mut self.panel.menu.notes, &mut self.menu.notes] {
            if !notes.is_empty() {
                self.session.controls.aside.get_or_insert_default().notes.add(notes.take());
            }
        }
    }
    /// Somebody presses an action by its name, which goes past the interface. The key of a player does not.
    pub(crate) fn note_keys(&mut self, action: &str) -> Result<()> {
        if self.menu.waits {
            self.describe_ui(self.size, false)?;
        } else {
            // Only a look: no command shall come of it that would not have come without a trace.
            self.look_only(|host| host.describe_ui(host.size, false))?;
        }
        let Some(ui) = self.menu.shown() else { return Ok(()) };
        for key in self.session.controls.keys_of(action) {
            let taken = Menu::named(key, true).and_then(|event| Taken::of(ui, &event, key.clone()));
            if let Some(taken) = taken {
                self.session.controls.aside.get_or_insert_default().notes.keys.push((action.to_owned(), taken));
                break;
            }
        }
        Ok(())
    }
}

impl Trace {
    fn close(&mut self) {
        let idle = self.idle.take().filter(|_| self.inputs.is_empty());
        self.notes.extend(idle);
    }
    fn add(&mut self, other: Self) {
        self.ticks[1] = other.ticks[1];
        self.inputs.extend(other.inputs);
        self.notes.extend(other.notes);
        self.time = match (self.time, other.time) {
            (Some(a), Some(b)) => Some(if a.1 >= b.1 { a } else { b }),
            (a, b) => a.or(b),
        };
    }
    /// The first input of this name.
    pub fn find(&self, name: &str) -> Option<&Input> {
        self.inputs.iter().find(|input| input.name == name)
    }
}
