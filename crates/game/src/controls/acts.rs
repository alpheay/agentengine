//! Single things that the hands do, for somebody who asks what came of one of them.
use super::{Controls, Hold, Range, STICKS, Source};
use crate::trace::Notes;
use agentengine_core::Vec2;
use agentengine_platform::Input;

/// A stick closer to its middle than this is at rest.
const REST: f64 = 0.05;

/// What the game has never heard of.
#[derive(Clone, Debug, Default)]
pub(crate) struct Aside {
    /// What the interface has used.
    pub notes: Notes,
    /// Keys that somebody has pressed while they were down.
    pub again: Vec<Source>,
}

/// One thing that the hands do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    /// A key or a button goes down.
    Key(Source),
    /// It was down before all that is looked at, and comes up.
    Up(Source),
    /// It was down already.
    Again(Source),
    /// An action by its name.
    Name(String),
    NameUp(String),
    /// An axis or a stick by its name.
    Axis(String),
    /// A stick of a gamepad: left, right, and the two triggers.
    Stick(usize),
    Mouse,
    Wheel,
    Text,
}

/// The parts of `sticks` that belong to a [`Act::Stick`].
fn parts(stick: usize) -> std::ops::Range<usize> {
    if stick < 2 { stick * 2..stick * 2 + 2 } else { stick + 2..stick + 3 }
}

impl Controls {
    fn is_moved(&self, stick: usize) -> bool {
        self.sticks[parts(stick)].iter().any(|value| value.abs() >= REST)
    }

    /// What begins in the tick that these hands are for. `before` are those of the tick before.
    pub(crate) fn acts(&self, before: &Self) -> Vec<Act> {
        let mut acts: Vec<Act> = self.pressed.iter().copied().map(Act::Key).collect();
        acts.extend(self.released.difference(&self.pressed).copied().map(Act::Up));
        acts.extend(self.aside.iter().flat_map(|aside| &aside.again).copied().map(Act::Again));
        acts.extend(self.tapped.iter().cloned().map(Act::Name));
        acts.extend(self.lifted.difference(&self.tapped).cloned().map(Act::NameUp));
        let changed = self.axes.iter().filter(|(name, value)| before.axes.get(*name) != Some(*value));
        acts.extend(changed.map(|(name, _)| Act::Axis(name.clone())));
        let gone = before.axes.keys().filter(|name| !self.axes.contains_key(*name));
        acts.extend(gone.map(|name| Act::Axis(name.clone())));
        let by_name = |stick: usize| {
            let is_it = |act: &Act| match act {
                Act::Axis(name) => {
                    matches!(Range::parse(name), Ok(Range::Stick(axis, _)) if parts(stick).contains(&usize::from(axis)))
                }
                Act::Key(Source::Trigger(axis)) => parts(stick).contains(&usize::from(*axis)),
                _ => false,
            };
            acts.iter().any(is_it)
        };
        let sticks = (0..4).filter(|stick| self.is_moved(*stick) && !before.is_moved(*stick) && !by_name(*stick));
        let sticks: Vec<Act> = sticks.map(Act::Stick).collect();
        acts.extend(sticks);
        // Whoever clicks somewhere has moved the pointer only for that.
        let clicks = self.pressed.iter().any(|source| matches!(source, Source::Mouse(_)));
        acts.extend((self.motion != Vec2::ZERO && !clicks).then_some(Act::Mouse));
        acts.extend((self.wheel != Vec2::ZERO).then_some(Act::Wheel));
        acts.extend((!self.text.is_empty()).then_some(Act::Text));
        acts
    }

    /// Whether what has begun with the hands `start` still goes on with these later ones.
    pub(crate) fn goes_on(&self, act: &Act, start: &Self) -> bool {
        match act {
            Act::Key(source) => {
                !self.pressed.contains(source) && (self.down.contains(source) || self.released.contains(source))
            }
            Act::Up(source) => !self.down.contains(source) && !self.pressed.contains(source),
            Act::Name(name) => {
                !self.tapped.contains(name) && (self.held.contains_key(name) || self.lifted.contains(name))
            }
            Act::NameUp(name) => !self.held.contains_key(name) && !self.tapped.contains(name),
            Act::Axis(name) => self.axes.get(name) == start.axes.get(name),
            Act::Stick(stick) => self.is_moved(*stick),
            Act::Mouse => true,
            Act::Wheel | Act::Text | Act::Again(_) => false,
        }
    }

    /// Whether it has come up in this tick and has gone down again, as when a script presses it twice.
    fn is_anew(&self, act: &Act) -> bool {
        match act {
            Act::Key(source) => [&self.released, &self.pressed, &self.down].iter().all(|all| all.contains(source)),
            Act::Name(name) => self.lifted.contains(name) && self.tapped.contains(name) && self.held.contains_key(name),
            _ => false,
        }
    }
    /// Take out its end, if the same begins anew in this tick.
    pub(crate) fn undo_end(&mut self, act: &Act) {
        match act {
            Act::Key(source) if self.is_anew(act) => drop(self.released.remove(source)),
            Act::Name(name) if self.is_anew(act) => drop(self.lifted.remove(name)),
            _ => {}
        }
    }
    /// The keys of the keyboard that are down.
    pub(crate) fn letters(&self) -> impl Iterator<Item = Act> {
        self.down.iter().filter(|source| matches!(source, Source::Key(_))).copied().map(Act::Key)
    }

    /// Take one thing out of these hands. `before` are those of the last tick before it.
    pub(crate) fn undo(&mut self, act: &Act, before: &Self) {
        // Then the end is that of the one before.
        let ends = !self.is_anew(act);
        match act {
            Act::Key(source) => {
                self.down.remove(source);
                self.pressed.remove(source);
                if ends {
                    self.released.remove(source);
                }
                self.keys.remove(source);
                self.last = self.last.filter(|last| last != source);
                if let Source::Trigger(axis) = source {
                    self.sticks[usize::from(*axis)] = 0.;
                }
            }
            Act::Up(source) => {
                self.released.remove(source);
                self.down.insert(*source);
            }
            Act::Name(name) => {
                self.held.remove(name);
                self.tapped.remove(name);
                if ends {
                    self.lifted.remove(name);
                }
            }
            Act::NameUp(name) => {
                self.lifted.remove(name);
                self.held.insert(name.clone(), Hold { ticks: None });
            }
            Act::Axis(name) => {
                match before.axes.get(name) {
                    Some(value) => self.axes.insert(name.clone(), *value),
                    None => self.axes.remove(name),
                };
                if let Ok(Range::Stick(axis, _)) = Range::parse(name) {
                    self.input(&Input::PadAxis { axis, value: before.sticks[usize::from(axis)] as f32 });
                }
            }
            Act::Stick(stick) => self.sticks[parts(*stick)].copy_from_slice(&before.sticks[parts(*stick)]),
            Act::Mouse => (self.motion, self.turned, self.pointer) = (Vec2::ZERO, Vec2::ZERO, before.pointer),
            Act::Wheel => self.wheel = Vec2::ZERO,
            Act::Text => self.text.clear(),
            Act::Again(_) => {}
        }
    }

    /// These hands without what has just begun, for somebody who does not know those of the tick before.
    pub(crate) fn calm(&self) -> Self {
        let mut calm = self.clone();
        let nothing = self.clone();
        for act in self.acts(&nothing) {
            calm.undo(&act, &nothing);
        }
        calm
    }

    /// As in a script: `space`, `jump` or `pad left x`.
    pub(crate) fn name_of(&self, act: &Act) -> String {
        match act {
            Act::Key(source) | Act::Again(source) => source.name(),
            Act::Up(source) => format!("release {}", source.name()),
            Act::Name(name) => name.clone(),
            Act::NameUp(name) => format!("release {name}"),
            Act::Axis(name) => match self.axes.get(name) {
                Some(value) => format!("axis {name} {value}"),
                None => format!("axis {name} off"),
            },
            Act::Stick(stick) => {
                let moved = |axis: usize| self.sticks[axis].abs() >= REST;
                let named = |axis: usize| STICKS.iter().find(|(_, own, _)| usize::from(*own) == axis);
                let names = parts(*stick).filter(|axis| moved(*axis)).filter_map(named).map(|(name, ..)| *name);
                format!("pad {}", names.collect::<Vec<_>>().join(", "))
            }
            Act::Mouse => "the mouse".into(),
            Act::Wheel => "the wheel".into(),
            Act::Text => format!("text {:?}", self.text),
        }
    }

    /// Whether an action or an axis, or a key by which the game asks, has this in it.
    fn has_act(&self, name: &str, act: &Act) -> bool {
        let keys = |source: &Source| match self.parsed.actions.get(name) {
            Some(all) => all.contains(source),
            None => Source::parse(name).is_ok_and(|own| own == *source),
        };
        let axes = |is: &dyn Fn(&Range) -> bool| match self.parsed.axes.get(name) {
            Some(all) => all.iter().any(is),
            None => !self.parsed.actions.contains_key(name) && Range::parse(name).is_ok_and(|own| is(&own)),
        };
        let stick = |range: &Range, wanted: std::ops::Range<usize>| matches!(range, Range::Stick(axis, _) if wanted.contains(&usize::from(*axis)));
        match act {
            Act::Key(source) | Act::Up(source) | Act::Again(source) => {
                let trigger = |range: &Range| matches!((source, range), (Source::Trigger(own), Range::Stick(axis, _)) if own == axis);
                let pair = |range: &Range| matches!(range, Range::Pair(a, b) if [a, b].contains(&&Some(*source)));
                keys(source) || axes(&|range| pair(range) || trigger(range))
            }
            Act::Name(own) | Act::NameUp(own) => own == name,
            Act::Axis(own) => {
                let is_it = |axis: u8| usize::from(axis)..usize::from(axis) + 1;
                let named = Range::parse(own).ok().filter(|_| !self.parsed.axes.contains_key(own));
                own == name || matches!(named, Some(Range::Stick(axis, _)) if axes(&|range| stick(range, is_it(axis))))
            }
            Act::Stick(own) => axes(&|range| stick(range, parts(*own))),
            Act::Mouse | Act::Wheel | Act::Text => false,
        }
    }
    /// The actions and axes that have it.
    pub(crate) fn bound(&self, act: &Act) -> Vec<String> {
        let all = self.parsed.actions.keys().chain(self.parsed.axes.keys());
        all.filter(|name| self.has_act(name, act)).cloned().collect()
    }
    /// The names by which the game has asked for it.
    pub(crate) fn asked(&self, act: &Act, heard: &super::Heard) -> Vec<String> {
        let own = match act {
            Act::Mouse => heard.pointer || heard.motion,
            Act::Wheel => heard.wheel,
            Act::Text => heard.text,
            _ => {
                let all = heard.actions.iter().chain(&heard.axes);
                return all.filter(|name| self.has_act(name, act)).cloned().collect();
            }
        };
        own.then(|| self.name_of(act)).into_iter().collect()
    }

    /// How far a stick is moved, and how far it has to be, if that is not enough.
    pub(crate) fn too_little(&self, act: &Act) -> Option<[f64; 2]> {
        let moved = match act {
            Act::Stick(stick) => self.sticks[parts(*stick)].iter().fold(0., |most: f64, one| most.max(one.abs())),
            // The game gets that of an axis as it is, and a stick is only a name for one.
            Act::Axis(name) if !self.parsed.axes.contains_key(name) => match Range::parse(name) {
                Ok(Range::Stick(axis, _)) => self.sticks[usize::from(axis)].abs(),
                _ => return None,
            },
            _ => return None,
        };
        let dead = self.bindings.dead;
        (moved >= REST && moved <= dead).then_some([(moved * 1000.).round() / 1000., dead])
    }

    /// Each action with its keys, for whoever has pressed one that nobody has.
    pub(crate) fn all_keys(&self) -> Vec<String> {
        let all = self.bindings.actions.iter().chain(&self.bindings.axes);
        all.map(|(name, keys)| format!("{name} = {}", keys.join(" or "))).collect()
    }
    /// The keys of an action, or nothing.
    pub(crate) fn keys_of(&self, action: &str) -> &[String] {
        self.bindings.actions.get(action).map_or(&[], Vec::as_slice)
    }
}
