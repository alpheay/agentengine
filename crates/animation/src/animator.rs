//! What an entity remembers about its movement, and how a step changes it.
use crate::clip::{Travel, between_times};
use crate::condition::Situation;
use crate::graph::{FADE, Root};
use crate::machine::{ClipFacts, Machine, Ready, weights};
use crate::space::By;
use crate::value::{Beginning, Parameter};
use agentengine_core::math::real;
use agentengine_core::{Quat, Transform3D, Vec3};
use agentengine_reflect::{Component, Reflect, closest};
use std::collections::BTreeMap;

/// Moves the bones of a model. The model, its clips and the graph are in a [`crate::Library`].
///
/// Write `state` to change what is shown, for example with a tool: `player/animator/state` to `run`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Animator {
    /// The name of a model in the library.
    pub model: String,
    /// The name of a graph in the library. Without one, every clip of the model is a state.
    pub graph: String,
    /// The state or clip that is shown.
    #[reflect(live)]
    pub state: String,
    /// Seconds that a change takes when `state` is written.
    #[reflect(min = 0)]
    pub fade: f64,
    /// 0 stands still, 2 is twice as fast.
    #[reflect(min = 0)]
    pub speed: f64,
    /// What the conditions of the graph look at.
    pub parameters: BTreeMap<String, Parameter>,
    /// Movements of a part of the body on top.
    pub layers: BTreeMap<String, Track>,
    /// Where hands, feet and eyes should go, by the name of the bone.
    pub goals: BTreeMap<String, Goal>,
    /// What is shown now, and what fades away below it.
    #[reflect(memory)]
    pub playing: Vec<Playing>,
    /// The events of the last step, such as `footstep`. A rule may read them before the next one, so
    /// they are saved, and so is `moved`.
    pub fired: Vec<String>,
    /// How far clips with `root = "move"` have moved the entity in the last step, in its own space.
    pub moved: Vec3,
    /// Why it does not do what it should, or empty.
    #[reflect(transient)]
    pub problem: String,
}

/// The states of one layer.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Track {
    /// The state or clip that is shown, or empty for none.
    pub state: String,
    #[reflect(memory)]
    pub playing: Vec<Playing>,
}

/// A state that is shown.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Playing {
    pub state: String,
    /// Seconds since it began.
    pub seconds: f64,
    /// Seconds in which it covers what was shown before.
    pub fade: f64,
    /// Seconds of its clip that have been played.
    pub time: f64,
    /// Where walking and running are in their cycle, from 0 to 1.
    #[reflect(max = 1)]
    pub phase: f64,
    /// It ends instead of beginning again, whatever the graph says.
    pub once: bool,
    /// Where to go when it ends.
    pub then: Option<String>,
    /// Where it is in its blend space. It follows the parameters with a short delay.
    pub at: [f64; 2],
    /// How much of it can be seen, from 0 to 1.
    pub weight: f64,
}

impl Default for Playing {
    fn default() -> Self {
        Self {
            state: String::new(),
            seconds: 0.0,
            fade: 0.0,
            time: 0.0,
            phase: 0.0,
            once: false,
            then: None,
            at: [0.0; 2],
            weight: 0.0,
        }
    }
}

/// Where a bone should go.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Goal {
    /// In the world, in metres.
    pub target: Vec3,
    pub kind: GoalKind,
    /// The rotation of the bone in the world, or as the clip has it.
    pub rotation: Option<Quat>,
    /// The direction in the world into which the elbow or knee points, or as the clip has it.
    pub bend: Option<Vec3>,
    /// How many bones above take part: 2 for an arm or a leg, more for a tail or a rope.
    #[reflect(min = 1, max = 64)]
    pub bones: u32,
    /// 1 to reach it, 0 to let go.
    #[reflect(min = 0, max = 1)]
    pub weight: f64,
    /// The part of the weight that is reached by now. It changes within `fade` seconds.
    #[reflect(memory)]
    pub now: f64,
    #[reflect(min = 0)]
    pub fade: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum GoalKind {
    /// Bring the bone to the target.
    #[default]
    Reach,
    /// Turn the front of the bone to the target, with some help of the two bones above.
    Look,
}

impl Default for Goal {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            kind: GoalKind::Reach,
            rotation: None,
            bend: None,
            bones: 2,
            weight: 1.0,
            now: 0.0,
            fade: FADE,
        }
    }
}

impl Default for Animator {
    fn default() -> Self {
        Self {
            model: String::new(),
            graph: String::new(),
            state: String::new(),
            fade: FADE,
            speed: 1.0,
            parameters: BTreeMap::new(),
            layers: BTreeMap::new(),
            goals: BTreeMap::new(),
            playing: Vec::new(),
            fired: Vec::new(),
            moved: Vec3::ZERO,
            problem: String::new(),
        }
    }
}

impl Animator {
    /// For a model of the library, standing as it was made.
    pub fn new(model: impl Into<String>) -> Self {
        Self { model: model.into(), ..Self::default() }
    }

    /// Show a clip from the start.
    pub fn playing(model: impl Into<String>, clip: impl Into<String>) -> Self {
        Self { model: model.into(), state: clip.into(), ..Self::default() }
    }

    /// Move by a graph of the library.
    pub fn with_graph(model: impl Into<String>, graph: impl Into<String>) -> Self {
        Self { model: model.into(), graph: graph.into(), ..Self::default() }
    }

    /// Change to a clip or state within `fade` seconds. If it is shown already, it goes on, so this can be
    /// called in every step.
    pub fn play(&mut self, state: &str, fade: f64) -> &mut Self {
        if self.state != state {
            push(&mut self.playing, Playing { state: state.into(), fade, ..Playing::default() });
            self.state = state.into();
        }
        self
    }

    /// Play a clip from its start to its end, then go back to what was shown before.
    pub fn play_once(&mut self, state: &str, fade: f64) -> &mut Self {
        // The one before may be on its way back itself.
        let before = match self.playing.last() {
            Some(Playing { once: true, then: Some(then), .. }) => then.clone(),
            _ => self.state.clone(),
        };
        let next = Playing { state: state.into(), fade, once: true, then: Some(before), ..Playing::default() };
        push(&mut self.playing, next);
        self.state = state.into();
        self
    }

    /// The same for a part of the body. `layer` is one of the graph, or the name of a bone: that bone and
    /// all below it move.
    pub fn play_on(&mut self, layer: &str, state: &str, fade: f64) -> &mut Self {
        let track = self.layers.entry(layer.into()).or_default();
        if track.state != state {
            push(&mut track.playing, Playing { state: state.into(), fade, ..Playing::default() });
            track.state = state.into();
        }
        self
    }

    /// Play a clip once with a part of the body, such as a wave.
    pub fn play_once_on(&mut self, layer: &str, state: &str, fade: f64) -> &mut Self {
        let track = self.layers.entry(layer.into()).or_default();
        let then = Some(String::new());
        push(&mut track.playing, Playing { state: state.into(), fade, once: true, then, ..Playing::default() });
        track.state = state.into();
        self
    }

    /// End what a part of the body does.
    pub fn stop_on(&mut self, layer: &str, fade: f64) -> &mut Self {
        self.play_on(layer, "", fade)
    }

    /// Tell the graph something: `animator.set("speed", 3.0).set("grounded", true)`.
    pub fn set(&mut self, parameter: &str, value: impl Into<Parameter>) -> &mut Self {
        let value = value.into();
        match self.parameters.get_mut(parameter) {
            Some(known) => *known = value,
            None => drop(self.parameters.insert(parameter.into(), value)),
        }
        self
    }

    /// Switch a parameter on for the next step only.
    pub fn trigger(&mut self, parameter: &str) -> &mut Self {
        self.set(parameter, true)
    }

    /// Bring a hand, a foot or the end of a tail to a point in the world. Call it in each step for a target
    /// that moves.
    pub fn reach(&mut self, bone: &str, target: Vec3) -> &mut Goal {
        self.goal(bone, target, GoalKind::Reach)
    }

    /// Let a head look at a point in the world.
    pub fn look_at(&mut self, bone: &str, target: Vec3) -> &mut Goal {
        self.goal(bone, target, GoalKind::Look)
    }

    fn goal(&mut self, bone: &str, target: Vec3, kind: GoalKind) -> &mut Goal {
        let goal = self.goals.entry(bone.into()).or_default();
        (goal.target, goal.kind, goal.weight) = (target, kind, 1.0);
        goal
    }

    /// Give a bone back to the clip.
    pub fn release(&mut self, bone: &str) -> &mut Self {
        self.goals.entry(bone.into()).and_modify(|goal| goal.weight = 0.0);
        self
    }

    /// Whether an event has happened in the last step.
    pub fn has_fired(&self, event: &str) -> bool {
        self.fired.iter().any(|fired| fired == event)
    }

    /// What the whole body shows, or nothing yet.
    pub fn current(&self) -> Option<&Playing> {
        self.playing.last()
    }
}

/// So many states at once are a sign of a state that is written in every step.
const MOST: usize = 6;

fn push(playing: &mut Vec<Playing>, next: Playing) {
    playing.push(next);
    if playing.len() > MOST {
        playing.remove(0);
    }
}

/// How visible an entry is above those before it.
pub(crate) fn cover(playing: &Playing) -> f64 {
    let part = if playing.fade > 0.0 { (playing.seconds / playing.fade).min(1.0) } else { 1.0 };
    part * part * (3.0 - 2.0 * part)
}

/// What the clips of a state do at a moment.
pub(crate) struct Mix {
    /// Clips with their weights, which add up to 1.
    pub clips: Vec<(usize, f64)>,
    /// How much of the cycle passes in a second.
    pub cycles: f64,
    /// Seconds from start to end.
    pub length: f64,
}

pub(crate) fn mix(machine: &Machine, state: &Ready, at: [f64; 2], pace: Option<f64>) -> Mix {
    let mut clips = Vec::with_capacity(4);
    weights(&state.clips, at, state.blend_y.is_some(), &mut clips);
    let (mut steps, mut cycles, mut stride, mut length) = (0.0, 0.0, 0.0, 1e-3f64);
    for (clip, weight) in &clips {
        let facts = &machine.clips[*clip];
        if facts.gait {
            steps += weight;
            cycles += weight / facts.length;
        }
        stride += weight * facts.pace.unwrap_or(0.0) * facts.length;
        length = length.max(facts.length);
    }
    let mut mix = Mix { clips, cycles: if steps > 0.0 { cycles / steps } else { 1.0 / length }, length };
    let natural = stride * mix.cycles;
    if let Some(pace) = pace.filter(|_| natural > 0.05) {
        // Beyond this a figure looks hasty or asleep, and a foot that slides is the lesser evil.
        mix.cycles *= (pace.abs() / natural).clamp(0.4, 2.0);
    }
    mix
}

impl Playing {
    /// The second of a clip that is shown. `ends` is for a state that does not repeat.
    pub(crate) fn second(&self, gait: bool, length: f64, ends: bool) -> f64 {
        match (gait, ends) {
            (true, _) => self.phase * length,
            (false, true) => self.time.min(length),
            (false, false) => self.time % length,
        }
    }

    fn target(&self, machine: &Machine, state: &Ready, given: &BTreeMap<String, Parameter>) -> [f64; 2] {
        [&state.blend, &state.blend_y].map(|name| name.as_ref().map_or(0.0, |name| machine.parameter(name, given)))
    }
}

/// One layer during a step.
struct Slot<'a> {
    /// Empty for the whole body.
    layer: &'a str,
    state: &'a mut String,
    playing: &'a mut Vec<Playing>,
}

impl Animator {
    /// Let `seconds` pass. Returns how far root motion moves the entity, in its own space.
    pub(crate) fn step(&mut self, machine: &Machine, seconds: f64) -> Travel {
        self.fired.clear();
        self.problem.clear();
        let mut problem = String::new();
        for (name, first) in &machine.parameters {
            if !self.parameters.contains_key(name) {
                let value = if let Beginning::Value(value) = first { *value } else { Parameter::Switch(false) };
                self.parameters.insert(name.clone(), value);
            }
        }
        if !machine.parameters.is_empty() {
            if let Some(name) = self.parameters.keys().find(|name| !machine.parameters.contains_key(*name)) {
                let advice = closest(name, machine.parameters.keys().map(String::as_str));
                problem = format!("the graph has no parameter `{name}`: {advice}");
            }
        }
        if self.state.is_empty() && self.playing.is_empty() {
            self.state.clone_from(&machine.start);
        }
        for (name, layer) in &machine.layers {
            if !self.layers.contains_key(name) {
                self.layers.insert(name.clone(), Track { state: layer.start.clone(), playing: Vec::new() });
            }
        }

        let (fade, passed) = (self.fade, seconds * self.speed);
        let (given, fired) = (&self.parameters, &mut self.fired);
        let mut slot = Slot { layer: "", state: &mut self.state, playing: &mut self.playing };
        let travel = slot.step(machine, given, fade, seconds, passed, fired, &mut problem);
        for (name, track) in &mut self.layers {
            let mut slot = Slot { layer: name, state: &mut track.state, playing: &mut track.playing };
            slot.step(machine, given, fade, seconds, passed, fired, &mut problem);
        }
        // What nobody defined stays only while it does something.
        self.layers.retain(|name, track| {
            machine.layers.contains_key(name) || !(track.state.is_empty() && track.playing.len() <= 1)
        });
        for (name, _) in machine.parameters.iter().filter(|(_, first)| **first == Beginning::Trigger) {
            self.parameters.get_mut(name).into_iter().for_each(|trigger| *trigger = Parameter::Switch(false));
        }

        for goal in self.goals.values_mut() {
            let step = if goal.fade > 0.0 { seconds / goal.fade } else { 1.0 };
            goal.now += (goal.weight - goal.now).clamp(-step, step);
        }
        self.goals.retain(|_, goal| goal.weight > 0.0 || goal.now > 0.0);
        self.moved = travel.distance;
        self.problem = problem;
        travel
    }
}

impl Slot<'_> {
    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        machine: &Machine,
        given: &BTreeMap<String, Parameter>,
        fade: f64,
        seconds: f64,
        passed: f64,
        fired: &mut Vec<String>,
        problem: &mut String,
    ) -> Travel {
        // Somebody wrote the state.
        if self.playing.last().is_none_or(|last| last.state != *self.state) {
            let fade = if self.playing.is_empty() && self.layer.is_empty() { 0.0 } else { fade };
            if !(self.playing.is_empty() && self.state.is_empty()) {
                push(self.playing, Playing { state: self.state.clone(), fade, ..Playing::default() });
            }
        }
        if let Some(name) = self.playing.iter().map(|p| &p.state).find(|n| !n.is_empty() && machine.find(n).is_none()) {
            *problem = format!("there is no state or clip `{name}`: {}", machine.advice(name));
        }
        if !self.layer.is_empty() && machine.mask(self.layer).is_none() && !machine.layers.contains_key(self.layer) {
            let advice = machine.rig.skeleton.advice(self.layer);
            *problem = format!("there is no layer or bone `{}`: {advice}", self.layer);
        }
        self.change(machine, given);
        // One foot stays before the other in a change from walking to running.
        let gaits = |playing: &Playing| {
            let state = machine.find(&playing.state).map(|state| &machine.states[state]);
            state.is_some_and(|state| state.clips.iter().any(|(clip, _)| machine.clips[*clip].gait))
        };
        for i in 1..self.playing.len() {
            let next = &self.playing[i];
            if next.seconds == 0.0 && next.phase == 0.0 && !next.once && gaits(next) && gaits(&self.playing[i - 1]) {
                self.playing[i].phase = self.playing[i - 1].phase;
            }
        }

        let count = self.playing.len();
        let mut travel = Travel::default();
        let mut visible = 1.0;
        for (i, playing) in self.playing.iter_mut().enumerate().rev() {
            let fresh = playing.seconds == 0.0;
            playing.seconds += seconds;
            let own = if i == 0 && self.layer.is_empty() { 1.0 } else { cover(playing) };
            playing.weight = visible * own;
            visible *= 1.0 - own;
            let Some(state) = machine.find(&playing.state).map(|state| &machine.states[state]) else { continue };
            let target = playing.target(machine, state, given);
            if fresh {
                playing.at = target;
            } else {
                // A jump of a parameter is no jump of the figure.
                let near = 1.0 - real::exp(-seconds / 0.08);
                playing.at = [0, 1].map(|k| playing.at[k] + (target[k] - playing.at[k]) * near);
            }
            let pace = state.pace.as_ref().map(|name| machine.parameter(name, given));
            let mix = mix(machine, state, playing.at, pace);
            let ends = playing.once || state.once;
            let (from_time, from_phase) = (playing.time, playing.phase);
            playing.time += passed * state.speed;
            playing.phase += passed * state.speed * mix.cycles;
            if ends {
                playing.phase = playing.phase.min(1.0);
            } else {
                playing.phase -= playing.phase.floor();
            }

            let now = |facts: &ClipFacts, time: f64, phase: f64| {
                let moment = Playing { time, phase, ..Playing::default() };
                moment.second(facts.gait, facts.length, ends) as f32
            };
            if i + 1 == count {
                let heaviest = mix.clips.iter().fold((usize::MAX, 0.0), |a, b| if b.1 > a.1 { *b } else { a }).0;
                if let Some(facts) = machine.clips.get(heaviest) {
                    let first = if fresh && from_time == 0.0 && from_phase == 0.0 {
                        -1.0
                    } else {
                        now(facts, from_time, from_phase)
                    };
                    let last = now(facts, playing.time, playing.phase);
                    fired.extend(between_times(&facts.events, first, last).map(|event| event.name.clone()));
                }
            }
            for (clip, weight) in &mix.clips {
                let facts = &machine.clips[*clip];
                if facts.root == Root::Move {
                    let (a, b) = (now(facts, from_time, from_phase), now(facts, playing.time, playing.phase));
                    let part = facts.travel.between(a, b, facts.length as f32);
                    let weight = (weight * playing.weight) as f32;
                    travel.distance += part.distance.by(weight * machine.figure.scale as f32);
                    travel.turn += part.turn * weight;
                }
            }
        }
        if machine.figure.turn != 0.0 {
            let turn = Quat::from_axis_angle(Vec3::UP, machine.figure.turn.to_radians());
            travel.distance = crate::space::turn(turn, travel.distance);
        }
        // What is covered completely can go.
        if let Some(last) = self.playing.iter().rposition(|playing| cover(playing) >= 1.0) {
            self.playing.drain(..last);
        }
        travel
    }

    /// Follow the ways out of the current state.
    fn change(&mut self, machine: &Machine, given: &BTreeMap<String, Parameter>) {
        let Some(current) = self.playing.last() else { return self.leave_nothing(machine, given) };
        let index = machine.find(&current.state);
        let ready = index.map(|index| &machine.states[index]);
        let (mut left, mut finished, mut once) = (f64::INFINITY, false, current.once);
        let mut then = current.then.clone();
        if let Some(state) = ready {
            let pace = state.pace.as_ref().map(|name| machine.parameter(name, given));
            let mix = mix(machine, state, current.at, pace);
            let is_gait = mix.clips.iter().any(|(clip, _)| machine.clips[*clip].gait);
            once |= state.once;
            left = if is_gait && once { (1.0 - current.phase) / mix.cycles } else { mix.length - current.time };
            finished = left <= 1e-9;
            then = then.or(state.then.clone());
        }
        let now = Situation { parameters: given, time: current.seconds, finished };
        let way = machine.ways.iter().filter(|way| way.layer == self.layer).find(|way| {
            let leaves = way.from.is_empty() || index.is_some_and(|index| way.from.contains(&index));
            leaves && (way.again || way.to != current.state) && way.when.holds(&now)
        });
        if let Some(way) = way {
            return self.go(&way.to, way.fade);
        }
        // Begin the change early, so that it is complete at the end.
        if let Some(then) = then.filter(|_| once && current.seconds > 0.0) {
            let speed = ready.map_or(1.0, |state| state.speed).max(1e-3);
            if left / speed <= FADE {
                self.go(&then, FADE);
            }
        }
    }

    /// A layer that has never shown anything can still begin.
    fn leave_nothing(&mut self, machine: &Machine, given: &BTreeMap<String, Parameter>) {
        let now = Situation { parameters: given, time: 0.0, finished: false };
        let mut ways = machine.ways.iter().filter(|way| way.layer == self.layer && way.from.is_empty());
        if let Some(way) = ways.find(|way| !way.to.is_empty() && way.when.holds(&now)) {
            self.go(&way.to, way.fade);
        }
    }

    fn go(&mut self, to: &str, fade: f64) {
        push(self.playing, Playing { state: to.to_owned(), fade, ..Playing::default() });
        *self.state = to.to_owned();
    }
}

impl Travel {
    pub fn is_still(&self) -> bool {
        *self == Self::default()
    }

    /// Where the figure is at a second of its clip.
    pub fn at(&self, second: f32, length: f32) -> Transform3D {
        let part = second / length;
        let turn = Quat::from_axis_angle(Vec3::UP, f64::from(self.turn * part));
        Transform3D { basis: turn.into(), origin: self.distance.by(part) }
    }

    /// The way between two seconds, seen from the first. The clip may have begun again in between.
    fn between(&self, from: f32, to: f32, length: f32) -> Self {
        let way = |from: f32, to: f32| {
            let back = Quat::from_axis_angle(Vec3::UP, f64::from(-self.turn * from / length));
            crate::space::turn(back, self.distance.by((to - from) / length))
        };
        if from <= to {
            return Self { distance: way(from, to), turn: self.turn * (to - from) / length };
        }
        let turned = self.turn * (length - from) / length;
        let rest = crate::space::turn(Quat::from_axis_angle(Vec3::UP, turned.into()), way(0.0, to));
        Self { distance: way(from, length) + rest, turn: turned + self.turn * to / length }
    }
}
