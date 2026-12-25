//! A graph made ready for one model: every name is an index.
use crate::body::Parts;
use crate::clip::{Event, Travel};
use crate::condition::Condition;
use crate::graph::{ClipRules, Figure, Graph, NONE, Root, State};
use crate::rig::Rig;
use crate::skeleton::Mask;
use crate::value::{Amount, Beginning, Parameter};
use agentengine_core::table::Problems;
use agentengine_core::{Quat, Vec3};
use agentengine_reflect::closest;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug)]
pub(crate) struct Machine {
    pub rig: Arc<Rig>,
    pub figure: Figure,
    pub parameters: BTreeMap<String, Beginning>,
    /// Those of the graph, then one for each clip.
    pub states: Vec<Ready>,
    pub ways: Vec<Way>,
    pub layers: BTreeMap<String, ReadyLayer>,
    /// The first state of the whole body, or nothing without a graph.
    pub start: String,
    /// By clip.
    pub clips: Vec<ClipFacts>,
    pub parts: Parts,
    names: BTreeMap<String, usize>,
}

/// A state with its clips.
#[derive(Debug)]
pub(crate) struct Ready {
    pub name: String,
    /// The clips and their places in the blend space.
    pub clips: Vec<(usize, [f64; 2])>,
    pub blend: Option<String>,
    pub blend_y: Option<String>,
    pub speed: f64,
    pub pace: Vec<String>,
    pub once: bool,
    pub then: Option<String>,
    pub layer: String,
    pub walk: f64,
    pub pitch: Option<String>,
    pub stays: bool,
}

/// How a figure moves over the ground, in metres per second and in the size of its model.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Pace {
    Speed(f64),
    /// To the right and to the front.
    Way([f64; 2]),
}

#[derive(Debug)]
pub(crate) struct Way {
    pub from: Vec<usize>,
    /// Empty for no state.
    pub to: String,
    pub when: Condition,
    pub fade: f64,
    pub again: bool,
    pub layer: String,
}

#[derive(Debug)]
pub(crate) struct ReadyLayer {
    pub mask: Option<Mask>,
    pub additive: bool,
    pub weight: Amount,
    pub start: String,
    /// The bones where the part begins, if they keep the direction of the clip.
    pub tops: Vec<usize>,
    /// Only while the whole body is in one of these states.
    pub during: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct ClipFacts {
    pub length: f64,
    pub once: bool,
    pub gait: bool,
    pub pace: Option<f64>,
    pub root: Root,
    pub travel: Travel,
    /// The bone that travels.
    pub carrier: Option<usize>,
    pub events: Vec<Event>,
    /// Name, from and to.
    pub windows: Vec<(String, f32, f32)>,
    /// How it walks: metres per second to the right and to the front. Only known where a state asks for it.
    pub way: Option<[f64; 2]>,
    /// The part of the cycle at which the left foot carries the body, for clips that have to walk together in any mixture.
    pub shift: f64,
}

impl Machine {
    /// The problems are about names that this model does not have. What they belong to is left out.
    pub fn new(rig: Arc<Rig>, graph: Option<&Graph>, problems: &mut Problems) -> Self {
        let none = Graph::default();
        let graph = graph.unwrap_or(&none);
        let clip_names = || rig.clips.iter().map(|clip| &*clip.name);
        let no_clip = |problems: &mut Problems, key: String, name: &str| {
            problems.at(key, format!("the model has no clip `{name}`"), closest(name, clip_names()));
        };
        for name in graph.clips.keys().filter(|name| rig.find_clip(name).is_none()) {
            no_clip(problems, format!("clips.{name}"), name);
        }
        let rules: BTreeMap<usize, &ClipRules> =
            graph.clips.iter().filter_map(|(name, rules)| Some((rig.find_clip(name)?, rules))).collect();
        let scale = graph.figure.scale;
        let mut clips: Vec<ClipFacts> =
            (0..rig.clips.len()).map(|i| facts(&rig, i, rules.get(&i).copied(), scale)).collect();

        let mut states = Vec::new();
        for (name, state) in &graph.states {
            let mut own = Vec::new();
            let single = (!state.clip.is_empty()).then_some((&state.clip, [0.0; 2]));
            for (clip, spot) in single.into_iter().chain(state.clips.iter().map(|(clip, spot)| (clip, spot.0))) {
                match rig.find_clip(clip) {
                    Some(clip) => own.push((clip, spot)),
                    None => {
                        let field = if state.clip.is_empty() { "clips" } else { "clip" };
                        no_clip(problems, format!("states.{name}.{field}"), clip);
                    }
                }
            }
            own.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]).then(a.1[1].total_cmp(&b.1[1])));
            for (clip, _) in own.iter().filter(|_| state.pace.0.len() == 2) {
                clips[*clip].walk(&rig, *clip, rules.get(clip).copied(), &graph.figure);
            }
            states.push(ready(name, state, own));
        }
        let mut names: BTreeMap<String, usize> =
            states.iter().enumerate().map(|(i, state): (usize, &Ready)| (state.name.clone(), i)).collect();
        for (i, clip) in rig.clips.iter().enumerate() {
            names.entry(clip.name.clone()).or_insert_with(|| {
                let state = State { once: clips[i].once, ..State::default() };
                states.push(ready(&clip.name, &state, vec![(i, [0.0; 2])]));
                states.len() - 1
            });
        }

        let name = |name: &str| if name == NONE { String::new() } else { name.to_owned() };
        let ways = graph.transitions.iter().filter_map(|way| {
            let from: Vec<usize> = way.from.0.iter().filter_map(|from| names.get(from).copied()).collect();
            let layer = names.get(&way.to).or(from.first()).map(|state| states[*state].layer.clone())?;
            let when = Condition::parse(&way.when).ok()?;
            Some(Way { from, to: name(&way.to), when, fade: way.fade, again: way.again, layer })
        });
        let ways = ways.collect();
        let layers = graph.layers.iter().map(|(layer, rules)| {
            let mask = rig.skeleton.mask(rules.mask.0.iter().map(String::as_str)).map_err(|bone| {
                let cause = format!("the model has no bone `{bone}`");
                problems.at(format!("layers.{layer}.mask"), cause, rig.skeleton.advice(bone));
            });
            let mask = mask.ok().filter(|_| !rules.mask.0.is_empty());
            let tops = mask.as_ref().filter(|_| rules.steady && !rules.additive);
            let tops = tops.map_or(Vec::new(), |mask| rig.skeleton.tops(mask));
            let (weight, start) = (rules.weight.clone(), name(&rules.start));
            let during = rules.during.0.iter().map(|state| name(state)).collect();
            (layer.clone(), ReadyLayer { mask, additive: rules.additive, weight, start, tops, during })
        });
        let layers = layers.collect();
        let first = graph.states.iter().find(|(_, state)| state.layer.is_empty()).map(|(name, _)| name.clone());
        Self {
            figure: graph.figure,
            parameters: graph.parameters.clone(),
            ways,
            layers,
            parts: Parts::of(&rig.skeleton),
            start: if graph.start.is_empty() { first.unwrap_or_default() } else { graph.start.clone() },
            states,
            clips,
            names,
            rig,
        }
    }

    /// The state with this name, or the clip.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.names.get(name).copied().or_else(|| {
            let clip = self.rig.find_clip(name)?;
            self.names.get(&self.rig.clips[clip].name).copied()
        })
    }

    /// What to say about a name that is neither a state nor a clip.
    pub fn advice(&self, name: &str) -> String {
        closest(name, self.names.keys().map(String::as_str))
    }

    /// The part of the body for a layer. One that the graph does not know can be named after a bone.
    pub fn mask(&self, layer: &str) -> Option<Mask> {
        match self.layers.get(layer) {
            Some(layer) => layer.mask.clone(),
            None => self.rig.skeleton.mask([layer]).ok(),
        }
    }

    /// What a state is told about the ground. A figure whose steps are `size` times longer needs fewer of them.
    pub fn pace(&self, state: &Ready, given: &BTreeMap<String, Parameter>, size: f64) -> Option<Pace> {
        match &state.pace[..] {
            [] => None,
            [speed] => Some(Pace::Speed(self.parameter(speed, given) / size)),
            [side, ahead, ..] => Some(Pace::Way([side, ahead].map(|name| self.parameter(name, given) / size))),
        }
    }

    pub fn parameter(&self, name: &str, given: &BTreeMap<String, Parameter>) -> f64 {
        let first = || match self.parameters.get(name) {
            Some(Beginning::Value(value)) => value.number(),
            _ => 0.0,
        };
        given.get(name).map_or_else(first, |value| value.number())
    }
}

fn ready(name: &str, state: &State, clips: Vec<(usize, [f64; 2])>) -> Ready {
    let some = |name: &String| (!name.is_empty()).then(|| name.clone());
    Ready {
        name: name.to_owned(),
        clips,
        blend: some(&state.blend),
        blend_y: some(&state.blend_y),
        speed: state.speed,
        pace: state.pace.0.iter().filter(|name| !name.is_empty()).cloned().collect(),
        once: state.once,
        then: some(&state.then).map(|then| if then == NONE { String::new() } else { then }),
        layer: state.layer.clone(),
        walk: state.walk,
        pitch: some(&state.pitch),
        stays: state.stays,
    }
}

impl ClipFacts {
    /// Learn in which direction it walks, and when.
    fn walk(&mut self, rig: &Rig, clip: usize, rules: Option<&ClipRules>, figure: &Figure) {
        let own = &rig.clips[clip];
        let Some(way) = rig.way(own) else { return };
        let turned = Quat::from_axis_angle(Vec3::UP, figure.turn.to_radians());
        self.shift = rig.stance(own, way);
        let way = crate::space::turn(turned, way);
        let speed = rules.and_then(|rules| rules.pace).unwrap_or_else(|| way.length() * figure.scale);
        let part = speed / way.length().max(1e-6);
        self.way = Some([f64::from(way.x) * part, -f64::from(way.z) * part]);
        self.gait = rules.and_then(|rules| rules.gait).unwrap_or(true);
    }
}

fn facts(rig: &Rig, clip: usize, rules: Option<&ClipRules>, scale: f64) -> ClipFacts {
    let (own, known) = (&rig.clips[clip], rig.facts[clip]);
    let mut events = own.events.clone();
    let once = rules.is_some_and(|rules| rules.once);
    if let Some(rules) = rules.filter(|rules| !rules.events.is_empty()) {
        let times = rules.events.iter().flat_map(|(name, times)| times.0.iter().map(move |time| (name, time)));
        events = times.map(|(name, time)| Event { time: *time as f32, name: name.clone() }).collect();
        events.sort_by(|a, b| a.time.total_cmp(&b.time));
    }
    let windows = rules.iter().flat_map(|rules| &rules.windows);
    let windows: Vec<(String, f32, f32)> =
        windows.map(|(name, [from, to])| (name.clone(), *from as f32, *to as f32)).collect();
    if !windows.is_empty() {
        events.extend(windows.iter().map(|(name, from, _)| Event { time: *from, name: name.clone() }));
        events.sort_by(|a, b| a.time.total_cmp(&b.time));
    }
    let root = match rules.map_or(Root::Auto, |rules| rules.root) {
        Root::Auto if once => Root::Keep,
        Root::Auto => Root::Lock,
        given => given,
    };
    ClipFacts {
        // A clip with a single key is a pose.
        length: f64::from(own.length).max(1e-3),
        once,
        gait: rules.and_then(|rules| rules.gait).unwrap_or(known.gait),
        pace: rules.and_then(|rules| rules.pace).or(known.pace.map(|pace| f64::from(pace) * scale)),
        root,
        travel: known.travel,
        carrier: known.carrier,
        events,
        windows,
        way: None,
        shift: 0.0,
    }
}

/// How much each clip of a state counts at a place in its blend space. The weights add up to 1.
pub(crate) fn weights(clips: &[(usize, [f64; 2])], at: [f64; 2], plane: bool, out: &mut Vec<(usize, f64)>) {
    out.clear();
    if let [(clip, _)] = clips {
        return out.push((*clip, 1.0));
    }
    if !plane {
        // On a line: the two neighbours.
        let next = clips.partition_point(|(_, spot)| spot[0] <= at[0]);
        if next == 0 || next == clips.len() {
            return out.extend(clips.get(next.saturating_sub(1)).map(|(clip, _)| (*clip, 1.0)));
        }
        let (a, b) = (clips[next - 1], clips[next]);
        let part = (at[0] - a.1[0]) / (b.1[0] - a.1[0]);
        return out.extend([(a.0, 1.0 - part), (b.0, part)].into_iter().filter(|(_, weight)| *weight > 0.0));
    }
    // In a plane: a clip loses weight on the way to each of the others and has none beyond it.
    let mut sum = 0.0;
    for (i, (clip, own)) in clips.iter().enumerate() {
        let mut weight = 1.0f64;
        for (_, (_, other)) in clips.iter().enumerate().filter(|(k, _)| *k != i) {
            let way = [other[0] - own[0], other[1] - own[1]];
            let size = way[0] * way[0] + way[1] * way[1];
            if size > 0.0 {
                let gone = ((at[0] - own[0]) * way[0] + (at[1] - own[1]) * way[1]) / size;
                weight = weight.min(1.0 - gone);
            }
        }
        if weight > 0.0 {
            out.push((*clip, weight.min(1.0)));
            sum += weight.min(1.0);
        }
    }
    out.iter_mut().for_each(|(_, weight)| *weight /= sum);
}

#[test]
fn blend_spaces_meet_their_clips() {
    let mut out = Vec::new();
    let line = [(3, [0.0, 0.0]), (4, [2.0, 0.0]), (5, [6.0, 0.0])];
    for (at, expected) in
        [(-1.0, vec![(3, 1.0)]), (2.0, vec![(4, 1.0)]), (3.0, vec![(4, 0.75), (5, 0.25)]), (9.0, vec![(5, 1.0)])]
    {
        weights(&line, [at, 0.0], false, &mut out);
        assert_eq!(out, expected, "{at}");
    }
    let plane = [(0, [0.0, 0.0]), (1, [0.0, 1.0]), (2, [1.0, 0.0]), (3, [-1.0, 0.0]), (4, [0.0, -1.0])];
    for (clip, at) in plane {
        weights(&plane, at, true, &mut out);
        assert_eq!(out, [(clip, 1.0)]);
    }
    weights(&plane, [0.5, 0.5], true, &mut out);
    assert!((out.iter().map(|(_, w)| w).sum::<f64>() - 1.0).abs() < 1e-12);
    assert!(out.iter().any(|(clip, w)| *clip == 1 && *w > 0.3), "{out:?}");
}
