//! Which clips a figure plays and when it changes between them, as data in a TOML file.
use crate::condition::Condition;
use crate::value::{Amount, Beginning, Names, Spot, Times};
use agentengine_core::Fault;
use agentengine_core::table::{self, Problems};
use agentengine_reflect::{Reader, Reflect, Value, closest};
use std::collections::{BTreeMap, BTreeSet};

/// The states of a figure and the ways between them.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Graph {
    /// The first state. Without it, the first in the alphabet.
    pub start: String,
    /// What the game tells the graph: `speed = 0.0`, `grounded = true`, `jump = "trigger"`. A trigger is on
    /// for one step. What is `"told"` the step of the game writes by itself, see `describe graphs`.
    pub parameters: BTreeMap<String, Beginning>,
    pub states: BTreeMap<String, State>,
    /// In each step the first one whose condition holds is taken.
    pub transitions: Vec<Transition>,
    /// Movements for a part of the body on top of the rest.
    pub layers: BTreeMap<String, Layer>,
    /// What the files of the clips do not say.
    pub clips: BTreeMap<String, ClipRules>,
    /// Models whose clips the figure plays beside its own, such as `["person.glb"]`. The bones belong together by
    /// their names, and all figures share one copy. Nothing else is needed in a graph to play them by their names.
    pub clips_from: Names,
    pub figure: Figure,
}

/// One clip, or several that are blended by parameters.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct State {
    pub clip: String,
    /// Instead of `clip`: where each clip is on the way of `blend`, such as `{ walk = 1.4, run = 4 }`. With
    /// `blend_y` too, `{ forward = [0, 1], left = [-1, 0] }`.
    pub clips: BTreeMap<String, Spot>,
    /// The parameter that chooses between `clips`.
    pub blend: String,
    pub blend_y: String,
    #[reflect(min = 0)]
    pub speed: f64,
    /// The parameter with the speed over the ground in metres per second. The steps become quicker or
    /// slower so that the feet do not slide. Two, `["side", "ahead"]`, are the speed to the right and to the front
    /// of the figure: then the hips turn too, so that the feet are right in every direction between the clips.
    pub pace: Names,
    /// Play it once and stay at its end, or go on to `then`.
    pub once: bool,
    pub then: String,
    /// The layer it belongs to, or empty for the whole body.
    pub layer: String,
    /// What is left of the speed at which the figure walks: 0 stands still during a blow, and does not jump.
    #[reflect(min = 0, max = 1)]
    pub walk: f64,
    /// The parameter with the degrees up to which chest, arms and head bend, to aim at something higher or lower.
    pub pitch: String,
    /// Nothing leads out of it but a transition that names it in `from` and `animator.stand_up`: for death. Layers
    /// end, and whatever else the figure should play is ignored.
    pub stays: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            clip: String::new(),
            clips: BTreeMap::new(),
            blend: String::new(),
            blend_y: String::new(),
            speed: 1.0,
            pace: Names::default(),
            once: false,
            then: String::new(),
            layer: String::new(),
            walk: 1.0,
            pitch: String::new(),
            stays: false,
        }
    }
}

/// A way from one state to another.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Transition {
    /// One state, several, or none for any.
    pub from: Names,
    /// A state, or `"none"` to end a layer.
    pub to: String,
    /// Such as `speed > 0.1 and grounded`. `time` is the seconds in the state, `finished` says that its
    /// clip is through, and the name of a window of a clip that it is open: `strike and cancel`.
    pub when: String,
    /// Seconds for the change.
    #[reflect(min = 0, max = 10)]
    pub fade: f64,
    /// Also from `to` to itself, from the start.
    pub again: bool,
}

/// How long a change takes when nobody says so, in seconds.
pub const FADE: f64 = 0.2;

impl Default for Transition {
    fn default() -> Self {
        Self { from: Names::default(), to: String::new(), when: String::new(), fade: FADE, again: false }
    }
}

/// A part of the body with states of its own. They name it with `layer`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Layer {
    /// Bones that count with all below them. `!hand.l` takes a part out again. Empty for all bones.
    pub mask: Names,
    /// Add the change since the first frame of the clip instead of replacing the pose.
    pub additive: bool,
    /// A number up to 1, or a parameter.
    pub weight: Amount,
    /// The first state, or empty to begin with nothing.
    pub start: String,
    /// The part looks where its own clip looks, whatever the hips below it do: for arms that strike or aim while the
    /// legs run to the side. Without it the part hangs on the body as it is, and turns and sways with it.
    pub steady: bool,
    /// States of the whole body during which the part can be seen, or empty for always: hands that hold a rifle while
    /// somebody walks, and let it go where another movement needs them. The part goes on when the figure gets up again.
    pub during: Names,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            mask: Names::default(),
            additive: false,
            weight: Amount::Number(1.0),
            start: String::new(),
            steady: false,
            during: Names::default(),
        }
    }
}

/// What to know about a clip.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct ClipRules {
    /// Times in seconds by name: `events = { footstep = [0.1, 0.6] }`. They replace those of the file.
    pub events: BTreeMap<String, Times>,
    /// Times from and to in seconds by name: `windows = { hit = [0.3, 0.45], cancel = [0.6, 1] }`. While one is open
    /// `animator.is_in("hit")` is true. It begins with the event `hit` and ends with `hit.end`, also if something else
    /// cuts the clip short.
    pub windows: BTreeMap<String, [f64; 2]>,
    /// What to do with a movement along the ground that the clip contains.
    pub root: Root,
    /// Steps of walking and running run side by side in a change. Known from the name if not given.
    pub gait: Option<bool>,
    /// Speed over the ground in metres per second at which its feet do not slide. Measured if not given.
    #[reflect(min = 0)]
    pub pace: Option<f64>,
    /// It ends instead of beginning again.
    pub once: bool,
}

/// What to do with a movement along the ground that a clip contains.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Root {
    /// `keep` for a clip whose own table says `once = true`, else `lock`. The `once` of a state does not count.
    #[default]
    Auto,
    /// Show it. The entity stays behind.
    Keep,
    /// Take it out: the game moves the entity.
    Lock,
    /// Take it out and move the entity by it.
    Move,
}

/// How the model is turned into the figure of the game.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct Figure {
    /// 0.01 for a model in centimetres.
    #[reflect(min = 0.000001)]
    pub scale: f64,
    /// Degrees to the left. 180 for a model that faces +Z.
    pub turn: f64,
}

impl Default for Figure {
    fn default() -> Self {
        Self { scale: 1.0, turn: 0.0 }
    }
}

impl Graph {
    /// Read a graph. `path` is only for the faults, which name the line, and all of them are told at once.
    ///
    /// ```
    /// let text = "[parameters]\nspeed = 0.0\n[states.go]\nclip = 'walk'\npace = 'sped'\n";
    /// let faults = agentengine_animation::Graph::parse("hero.toml", text).unwrap_err();
    /// assert_eq!(faults[0].to_string(), "hero.toml:5: there is no parameter `sped` (fix: did you mean `speed`?)");
    /// ```
    pub fn parse(path: &str, text: &str) -> Result<Self, Vec<Fault>> {
        let value: Value = table::parse(path, text)?;
        let mut reader = Reader::strict();
        let graph = Self::from_value(&value, &mut reader);
        let mut problems = Problems::default();
        for problem in reader.take_problems() {
            problems.at(problem.path.replace('/', "."), problem.cause, problem.fix);
        }
        if let Some(graph) = &graph {
            graph.check(&mut problems);
        }
        let faults = problems.faults(path, text);
        match graph {
            Some(graph) if faults.is_empty() => Ok(graph),
            _ if faults.is_empty() => Err(vec![Fault::new("this is not a graph").at(path, 1)]),
            _ => Err(faults),
        }
    }

    /// The clip, the name and the times of each window.
    fn windows(&self) -> impl Iterator<Item = (&str, &str, [f64; 2])> {
        self.clips.iter().flat_map(|(clip, rules)| {
            rules.windows.iter().map(move |(name, times)| (clip.as_str(), name.as_str(), *times))
        })
    }

    /// The parameters that the step of the game writes.
    pub fn told(&self) -> impl Iterator<Item = &str> {
        self.parameters.iter().filter(|(_, first)| **first == Beginning::Told).map(|(name, _)| name.as_str())
    }

    /// Everything that can be wrong without knowing the model.
    fn check(&self, problems: &mut Problems) {
        let states = || self.states.keys().map(String::as_str);
        let state = |problems: &mut Problems, key: String, name: &str, layer: Option<&str>| match self.states.get(name)
        {
            None => problems.at(key, format!("there is no state `{name}`"), closest(name, states())),
            Some(state) if layer.is_some_and(|layer| layer != state.layer) => {
                let place = if state.layer.is_empty() { "the whole body" } else { &state.layer };
                problems.at(key, format!("the state `{name}` belongs to {place}"), "name a state of the same layer");
            }
            Some(_) => {}
        };
        let parameter = |problems: &mut Problems, key: String, name: &str| {
            if !self.parameters.contains_key(name) {
                let advice = closest(name, self.parameters.keys().map(String::as_str));
                let fix = if advice.is_empty() { format!("add `{name} = 0.0` to [parameters]") } else { advice };
                problems.at(key, format!("there is no parameter `{name}`"), fix);
            }
        };
        for name in self.parameters.keys().filter(|name| ["time", "finished", "and", "or", "not"].contains(&&***name)) {
            problems.at(
                format!("parameters.{name}"),
                format!("`{name}` has a meaning of its own"),
                "choose another name",
            );
        }
        let mut windows = BTreeSet::new();
        for (clip, name, [from, to]) in self.windows() {
            if from >= to {
                let fix = "write the seconds from and to, `[0.3, 0.45]`";
                problems.at(format!("clips.{clip}.windows"), format!("`{name}` ends before it begins"), fix);
            }
            if self.parameters.contains_key(name) {
                let cause = format!("`{name}` is a parameter too");
                problems.at(format!("clips.{clip}.windows"), cause, "choose another name");
            }
            windows.insert(name);
        }
        if !self.start.is_empty() {
            state(problems, "start".into(), &self.start, Some(""));
        }
        for (name, own) in &self.states {
            let key = |field: &str| format!("states.{name}.{field}");
            if name == NONE {
                problems.at(format!("states.{name}"), "`none` stands for no state", "choose another name");
            }
            if own.clip.is_empty() == own.clips.is_empty() {
                let cause = "a state needs either `clip` or `clips`";
                problems.at(format!("states.{name}"), cause, "write `clip = \"walk\"`, or `blend` with `clips`");
            }
            if own.blend.is_empty() != own.clips.is_empty() {
                problems.at(
                    format!("states.{name}"),
                    "`clips` and `blend` belong together",
                    "give the parameter that chooses",
                );
            }
            for (field, name) in [("blend", &own.blend), ("blend_y", &own.blend_y), ("pitch", &own.pitch)] {
                if !name.is_empty() {
                    parameter(problems, key(field), name);
                }
            }
            own.pace.0.iter().filter(|name| !name.is_empty()).for_each(|name| parameter(problems, key("pace"), name));
            if own.pace.0.len() > 2 {
                let fix = "write `pace = \"speed\"`, or `pace = [\"side\", \"ahead\"]` for all directions";
                problems.at(key("pace"), "`pace` takes one or two parameters", fix);
            }
            if !own.then.is_empty() && own.then != NONE {
                state(problems, key("then"), &own.then, Some(&own.layer));
            }
            if !own.then.is_empty() && !own.once {
                problems.at(key("then"), "a state that repeats never ends", "add `once = true`");
            }
            if !own.layer.is_empty() && !self.layers.contains_key(&own.layer) {
                let fix = closest(&own.layer, self.layers.keys().map(String::as_str));
                let fix = if fix.is_empty() { format!("add [layers.{}]", own.layer) } else { fix };
                problems.at(key("layer"), format!("there is no layer `{}`", own.layer), fix);
            }
        }
        for (i, way) in self.transitions.iter().enumerate() {
            let key = |field: &str| format!("transitions.{i}.{field}");
            let layer = self.states.get(&way.to).map(|to| to.layer.as_str());
            if way.to == NONE {
                if way.from.0.is_empty() {
                    problems.at(key("to"), "`none` needs a `from` that says which layer ends", "add `from`");
                }
            } else {
                state(problems, key("to"), &way.to, None);
            }
            for from in &way.from.0 {
                state(problems, key("from"), from, layer);
            }
            match Condition::parse(&way.when) {
                Err(fault) => problems.at(key("when"), fault.cause, fault.fix),
                Ok(condition) => {
                    let mut names = Vec::new();
                    condition.names(&mut names);
                    names.retain(|name| !windows.contains(*name));
                    names.into_iter().for_each(|name| parameter(problems, key("when"), name));
                    if condition == Condition::Always {
                        let fix = "add `when = \"finished\"`, or a comparison";
                        problems.at(format!("transitions.{i}"), "a transition needs a condition", fix);
                    }
                }
            }
        }
        for (name, layer) in &self.layers {
            if !layer.start.is_empty() {
                state(problems, format!("layers.{name}.start"), &layer.start, Some(name));
            }
            for whole in &layer.during.0 {
                state(problems, format!("layers.{name}.during"), whole, Some(""));
            }
            if let Amount::Parameter(weight) = &layer.weight {
                parameter(problems, format!("layers.{name}.weight"), weight);
            }
        }
    }
}

/// In a file: no state.
pub(crate) const NONE: &str = "none";
