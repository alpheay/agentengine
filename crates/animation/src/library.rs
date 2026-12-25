//! The models and graphs that animators name, and the systems that use them.
use crate::animator::{Animator, GoalKind, Mix, Playing, cover, mix};
use crate::body::Build;
use crate::feet::Feet;
use crate::graph::{Graph, Root};
use crate::machine::{Machine, Ready};
use crate::rig::{Facts, Rig, Shown};
use crate::skeleton::{Pose, Skeleton, plain};
use crate::space;
use crate::space::By;
use crate::value::Amount;
use crate::{ik, retarget};
use agentengine_assets::Model;
use agentengine_core::table::Problems;
use agentengine_core::{Fault, Quat, Result, Transform3D, Vec3};
use agentengine_reflect::closest;
use agentengine_world::{Entity, Transform, World};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Models and graphs by name. It is no part of the state: the program fills it while loading, and again when
/// a file changes.
#[derive(Debug, Default)]
pub struct Library {
    rigs: BTreeMap<String, Arc<Rig>>,
    graphs: BTreeMap<String, Source>,
    /// Files with clips for everybody, by the name that a graph gives in `clips_from`.
    shared: BTreeMap<String, Shared>,
    /// Graphs that are ready for a model.
    machines: Mutex<BTreeMap<(String, String), Arc<Machine>>>,
}

/// What is known about a state or a clip of a figure, from [`Library::movement`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Movement {
    /// The layer of the graph that shows it, such as `arms`, or empty for the whole body.
    pub layer: String,
    /// It ends by itself.
    pub once: bool,
    /// Whoever does it lies there afterwards, until [`Animator::stand_up`].
    pub stays: bool,
    /// What comes after it, or empty if the graph does not say that.
    pub then: String,
    /// In seconds, once from its start to its end.
    pub length: f64,
    /// When in its clip something can happen, such as `hit`: from and to in seconds.
    pub windows: BTreeMap<String, [f64; 2]>,
    /// When in its clip the graph or the model tells something, such as `footstep`, in seconds.
    pub events: BTreeMap<String, Vec<f64>>,
}

/// A file with clips, and what came of them for the skeletons that use them.
#[derive(Debug)]
struct Shared {
    rig: Rig,
    fitted: Mutex<Vec<Fitted>>,
}

#[derive(Clone, Debug)]
struct Fitted {
    skeleton: Arc<Skeleton>,
    /// Has the clips and what is known about them for this skeleton.
    rig: Arc<Rig>,
    /// They have keys of their own, since the bones of the file rest in other directions.
    remade: bool,
}

#[derive(Debug)]
struct Source {
    path: String,
    text: String,
    graph: Graph,
}

impl Library {
    pub fn new() -> Self {
        Self::default()
    }

    /// With the figure that comes with the engine, under the name `mannequin`.
    pub fn with_mannequin() -> Self {
        let mut library = Self::new();
        library.add("mannequin", crate::mannequin());
        library
    }

    /// Add a model under a name, usually its asset path. An earlier one with this name is replaced.
    pub fn add(&mut self, name: &str, model: &Model) -> &mut Self {
        self.rigs.insert(name.into(), Arc::new(Rig::of(model)));
        self.forget();
        self
    }

    /// Give a model the clips of another one, such as a file with nothing but a movement. Bones belong together
    /// by their names, and other proportions are allowed. `file` names clips that have no good name of
    /// their own: `run.glb` becomes `run`. Returns the names of the new clips.
    pub fn add_clips(&mut self, model: &str, file: &str, from: &Model) -> Result<Vec<String>> {
        let Some(rig) = self.rigs.get(model) else { return Err(self.no_model(model)) };
        let mut rig = Rig::clone(rig);
        let source = Rig::of(from);
        let clips = retarget::clips(&source, &rig).map_err(|fault| fault.at(file, 0))?;
        let mut names = Vec::new();
        let several = clips.len() > 1;
        for (i, mut clip) in clips.into_iter().enumerate() {
            clip.name = good_name(&clip.name, file, several.then_some(i + 1));
            names.push(clip.name.clone());
            rig.add_clip(clip);
        }
        self.rigs.insert(model.into(), Arc::new(rig));
        self.forget();
        Ok(names)
    }

    /// Add a file with clips for all models. Those whose graph names it in `clips_from` play them: the bones belong
    /// together by their names, and all figures with the same bones share one copy of the keys.
    /// An earlier file with this name is replaced.
    pub fn share_clips(&mut self, file: &str, from: &Model) -> &mut Self {
        let mut rig = Rig::of(from);
        let several = rig.clips.len() > 1;
        for (i, clip) in rig.clips.iter_mut().enumerate() {
            let name = good_name(&clip.name, file, several.then_some(i + 1));
            if name != clip.name {
                Arc::make_mut(clip).name = name;
            }
        }
        self.shared.insert(file.into(), Shared { rig, fitted: Mutex::default() });
        self.forget();
        self
    }

    /// Whether [`share_clips`](Self::share_clips) has added this file.
    pub fn has_clips(&self, file: &str) -> bool {
        self.shared.contains_key(file)
    }

    /// The skeleton of a model with its own clips and those that a graph takes from files. A clip of the model itself
    /// is not replaced by one of a file with the same name.
    fn rig_for(&self, model: &str, graph: &Graph, problems: &mut Problems) -> Result<Arc<Rig>> {
        let rig = self.rigs.get(model).ok_or_else(|| self.no_model(model))?;
        if graph.clips_from.0.is_empty() {
            return Ok(rig.clone());
        }
        let mut whole = Rig::clone(rig);
        for file in &graph.clips_from.0 {
            let Some(shared) = self.shared.get(file) else {
                let fix = closest(file, self.shared.keys().map(String::as_str));
                let fix = if fix.is_empty() { "add it with `Library::share_clips`".into() } else { fix };
                problems.at("clips_from", format!("there are no clips of a file `{file}`"), fix);
                continue;
            };
            let fitted = match shared.fit(rig) {
                Ok(fitted) => fitted,
                Err(fault) => {
                    problems.at("clips_from", format!("`{file}` does not fit `{model}`: {}", fault.cause), fault.fix);
                    continue;
                }
            };
            let lost = retarget::missing(&shared.rig, &rig.skeleton);
            if let Some(first) = lost.first() {
                let bones = lost.iter().take(6).map(|bone| format!("`{bone}`")).collect::<Vec<_>>().join(", ");
                let more = if lost.len() > 6 { format!(" and {} more", lost.len() - 6) } else { String::new() };
                let cause = format!("`{file}` moves {bones}{more}, and `{model}` has no bone for that");
                let advice = rig.skeleton.advice(first);
                let fix = "give the bones of the model the names of the file, or use clips that were made for it";
                problems.at(
                    "clips_from",
                    cause,
                    if advice.is_empty() { fix.into() } else { format!("{advice} {fix}") },
                );
            }
            for (clip, facts) in fitted.clips.iter().zip(&fitted.facts) {
                if whole.find_clip(&clip.name).is_none() {
                    whole.put(clip.clone(), *facts);
                }
            }
        }
        Ok(Arc::new(whole))
    }

    /// The bytes that the keys of all clips take, each counted once, however many models play them.
    pub fn clip_memory(&self) -> usize {
        let machines = self.machines.lock().unwrap_or_else(PoisonError::into_inner);
        let mut known = BTreeMap::new();
        let mut count = |rig: &Rig| known.extend(rig.clips.iter().map(|clip| clip.memory()));
        self.rigs.values().for_each(|rig| count(rig));
        self.shared.values().for_each(|shared| count(&shared.rig));
        machines.values().for_each(|machine| count(&machine.rig));
        known.values().sum()
    }

    /// Read a graph and add it under a name. `path` is only for the faults. After a fault an earlier graph
    /// with this name stays.
    pub fn add_graph(&mut self, name: &str, path: &str, text: &str) -> Result<&mut Self, Vec<Fault>> {
        let graph = Graph::parse(path, text)?;
        self.graphs.insert(name.into(), Source { path: path.into(), text: text.into(), graph });
        self.forget();
        Ok(self)
    }

    fn forget(&mut self) {
        self.machines.get_mut().unwrap_or_else(PoisonError::into_inner).clear();
    }

    /// Whether a graph fits a model: every clip and bone that it names is there. Good for a test, since an
    /// animator only leaves out what is missing.
    pub fn check(&self, model: &str, graph: &str) -> Result<(), Vec<Fault>> {
        let source = self.graphs.get(graph).ok_or_else(|| vec![self.no_graph(graph)])?;
        let mut problems = Problems::default();
        let rig = self.rig_for(model, &source.graph, &mut problems).map_err(|fault| vec![fault])?;
        Machine::new(rig, Some(&source.graph), &mut problems);
        let faults = problems.faults(&source.path, &source.text);
        if faults.is_empty() { Ok(()) } else { Err(faults) }
    }

    pub fn rig(&self, model: &str) -> Option<&Rig> {
        self.rigs.get(model).map(|rig| &**rig)
    }

    pub fn graph(&self, name: &str) -> Option<&Graph> {
        self.graphs.get(name).map(|source| &source.graph)
    }

    /// The names of all models.
    pub fn models(&self) -> impl Iterator<Item = &str> {
        self.rigs.keys().map(String::as_str)
    }

    fn no_model(&self, name: &str) -> Fault {
        let advice = closest(name, self.models());
        let fix = if advice.is_empty() { "add it with `Library::add`".into() } else { advice };
        Fault::new(format!("the library has no model `{name}`")).fix(fix)
    }

    fn no_graph(&self, name: &str) -> Fault {
        let advice = closest(name, self.graphs.keys().map(String::as_str));
        let fix = if advice.is_empty() { "add it with `Library::add_graph`".into() } else { advice };
        Fault::new(format!("the library has no graph `{name}`")).fix(fix)
    }

    pub(crate) fn machine(&self, model: &str, graph: &str) -> Result<Arc<Machine>> {
        let mut machines = self.machines.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (model.to_owned(), graph.to_owned());
        if let Some(known) = machines.get(&key) {
            return Ok(known.clone());
        }
        let mut problems = Problems::default();
        let machine = if graph.is_empty() {
            let rig = self.rigs.get(model).ok_or_else(|| self.no_model(model))?;
            Machine::new(rig.clone(), None, &mut problems)
        } else {
            let source = self.graphs.get(graph).ok_or_else(|| self.no_graph(graph))?;
            let rig = self.rig_for(model, &source.graph, &mut problems)?;
            Machine::new(rig, Some(&source.graph), &mut problems)
        };
        Ok(machines.entry(key).or_insert(Arc::new(machine)).clone())
    }

    /// The pose of an entity in this step, with everything that reaches, looks and stands. `None` without an
    /// animator or its model.
    pub fn pose(&self, world: &World, entity: Entity) -> Option<Pose> {
        let animator = world.get::<Animator>(entity)?;
        let machine = self.machine(&animator.model, &animator.graph).ok()?;
        Some(machine.pose(animator, &Own::of(world, entity)))
    }

    /// What the state of a figure leaves of the speed at which it walks: 1 for all of it, 0 while a state with
    /// `walk = 0` is shown, a pause goes on, or the figure is down.
    pub fn walk(&self, animator: &Animator) -> f64 {
        if animator.paused > 0 || animator.down {
            return 0.0;
        }
        let Ok(machine) = self.machine(&animator.model, &animator.graph) else { return 1.0 };
        let layers = animator.layers.values().map(|track| &track.state);
        let states = std::iter::once(&animator.state).chain(layers).filter_map(|name| machine.find(name));
        states.map(|state| machine.states[state].walk).fold(1.0, f64::min)
    }

    /// What a figure can do: the state or the clip with this name. `None` if it has neither, so that a game can choose
    /// another one.
    pub fn movement(&self, animator: &Animator, name: &str) -> Option<Movement> {
        let machine = self.machine(&animator.model, &animator.graph).ok()?;
        let state = &machine.states[machine.find(name)?];
        let speed = state.speed.max(1e-3);
        // In a mixture of several clips the first one speaks for all.
        let clip = state.clips.first().map(|(clip, _)| &machine.clips[*clip]);
        let mut all = Movement {
            layer: state.layer.clone(),
            once: state.once,
            stays: state.stays,
            then: state.then.clone().unwrap_or_default(),
            length: clip.map_or(0.0, |clip| clip.length / speed),
            ..Movement::default()
        };
        for (window, from, to) in clip.iter().flat_map(|clip| &clip.windows) {
            all.windows.insert(window.clone(), [from, to].map(|time| f64::from(*time) / speed));
        }
        for event in clip.iter().flat_map(|clip| &clip.events) {
            all.events.entry(event.name.clone()).or_default().push(f64::from(event.time) / speed);
        }
        Some(all)
    }

    /// Where a bone is in the world.
    pub fn bone(&self, world: &World, entity: Entity, bone: &str) -> Option<Transform3D> {
        let rig = self.rig(&world.get::<Animator>(entity)?.model)?;
        let bone = rig.skeleton.find(bone)?;
        Some(world.global(entity) * self.pose(world, entity)?.place(&rig.skeleton, bone))
    }

    /// What to draw for an entity in this step. Use [`crate::Poses`] for pictures between two steps.
    pub fn show(&self, world: &World, entity: Entity) -> Option<Shown> {
        let pose = self.pose(world, entity)?;
        Some(self.rig(&world.get::<Animator>(entity)?.model)?.show(&pose))
    }
}

impl Shared {
    /// The clips for the skeleton of a model. Models with the same bones get the same keys.
    fn fit(&self, to: &Rig) -> Result<Arc<Rig>> {
        let mut fitted = self.fitted.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = fitted.iter().find(|f| Arc::ptr_eq(&f.skeleton, &to.skeleton) || f.skeleton == to.skeleton)
        {
            return Ok(known.rig.clone());
        }
        let sources = std::iter::once(&self.rig).chain(fitted.iter().filter(|f| f.remade).map(|f| &*f.rig));
        let seated = sources.into_iter().find_map(|source| Some((source, retarget::seat(source, &to.skeleton)?)));
        let mut rig = Rig { clips: Vec::new(), facts: Vec::new(), ..to.clone() };
        let remade = seated.is_none();
        if let Some((source, seat)) = seated {
            let seat = Arc::new(seat);
            for (clip, facts) in source.clips.iter().zip(&source.facts) {
                let clip = clip.seated(&seat);
                // Where nothing is longer or shorter, everything known about the clip holds here too.
                let facts = if seat.rests.is_empty() {
                    Facts { carrier: facts.carrier.and_then(|bone| seat.bones[bone]), ..*facts }
                } else {
                    rig.learn(&clip)
                };
                rig.put(Arc::new(clip), facts);
            }
        } else {
            retarget::clips(&self.rig, to)?.into_iter().for_each(|clip| rig.add_clip(clip));
        }
        let rig = Arc::new(rig);
        fitted.push(Fitted { skeleton: to.skeleton.clone(), rig: rig.clone(), remade });
        Ok(rig)
    }
}

/// The name of a clip, or for one that a tool has named the file: `run.glb` becomes `run`, or `run-2` if there are
/// several.
fn good_name(name: &str, file: &str, number: Option<usize>) -> String {
    let own = plain(name);
    let generic = ["mixamocom", "layer0", "take001", "scene", "action", "armatureaction"].contains(&&*own)
        || own.starts_with("animation")
        || own.is_empty();
    if !generic {
        return name.to_owned();
    }
    let stem = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let stem = stem.split('.').next().unwrap_or(stem);
    number.map_or_else(|| stem.to_owned(), |number| format!("{stem}-{number}"))
}

/// Let `seconds` pass for every [`Animator`]: clips go on, states change, events fire, root motion moves the
/// [`Transform`], and what is [`crate::Attached`] follows its bone. Call it in each step, after the parameters are set.
pub fn animate(world: &mut World, library: &Library, seconds: f64) {
    crate::attach::hold(world, library);
    // Figures of one kind usually stand side by side.
    let mut last: Option<(String, String, Arc<Machine>)> = None;
    world.each::<(&mut Animator, Option<&mut Transform>, Option<&Build>)>(|_, (animator, transform, build)| {
        let known = last.as_ref().filter(|(model, graph, _)| *model == animator.model && *graph == animator.graph);
        let machine = match known {
            Some((.., machine)) => machine.clone(),
            None => match library.machine(&animator.model, &animator.graph) {
                Ok(machine) => {
                    last = Some((animator.model.clone(), animator.graph.clone(), machine.clone()));
                    machine
                }
                Err(fault) => {
                    animator.fired.clear();
                    animator.moved = Vec3::ZERO;
                    animator.problem = fault.to_string();
                    return;
                }
            },
        };
        let size = build.map_or(1.0, Build::stride);
        let mut travel = animator.step(&machine, seconds, size);
        travel.distance = if size == 1.0 { travel.distance } else { travel.distance.by(size as f32) };
        if let Some(transform) = transform.filter(|_| travel.distance != Vec3::ZERO || travel.turn != 0.0) {
            transform.position += space::turn(transform.rotation, space::times(travel.distance, transform.scale));
            let turn = Quat::from_axis_angle(Vec3::UP, travel.turn.into());
            transform.rotation = space::unit(transform.rotation * turn);
        }
    });
    crate::attach::follow(world, library);
    crate::attach::span(world, library);
}

/// Change the clip or state of an entity within `fade` seconds: `play(&mut world, player, "run", 0.2)?`.
pub fn play(world: &mut World, entity: Entity, state: &str, fade: f64) -> Result<()> {
    let label = world.label(entity);
    let animator = world
        .get_mut::<Animator>(entity)
        .ok_or_else(|| Fault::new(format!("`{label}` has no animator")).fix("insert `Animator::new(model)` first"))?;
    animator.play(state, fade);
    Ok(())
}

/// The events of the last step with the entities they happened to.
pub fn events(world: &World) -> impl Iterator<Item = (Entity, &str)> {
    world.all::<Animator>().flat_map(|(entity, animator)| animator.fired.iter().map(move |event| (entity, &**event)))
}

/// What a figure has beside its animator.
pub(crate) struct Own<'a> {
    pub feet: Option<&'a Feet>,
    pub build: Option<&'a Build>,
    /// Where it is in the world.
    pub place: Transform3D,
}

impl<'a> Own<'a> {
    pub fn of(world: &'a World, entity: Entity) -> Self {
        Self { feet: world.get(entity), build: world.get(entity), place: world.global(entity) }
    }
}

impl Machine {
    pub fn pose(&self, animator: &Animator, own: &Own) -> Pose {
        let skeleton = &self.rig.skeleton;
        let given = &animator.parameters;
        let size = own.build.map_or(1.0, Build::stride);
        let sample = |playing: &Playing| {
            let mut pose = skeleton.rest.clone();
            if let Some(state) = self.find(&playing.state).map(|state| &self.states[state]) {
                let mix = mix(self, state, playing.at, self.pace(state, given, size));
                self.sample(playing, state, &mix, &mut pose);
                self.parts.warp(skeleton, playing.warp, &mut pose);
            }
            pose
        };
        // How far up it aims, in degrees, with everything that it plays.
        let mut pitch = 0.0;
        let mut aim = |playing: &Playing, weight: f64| {
            let state = self.find(&playing.state).map(|state| &self.states[state]);
            let name = state.and_then(|state| state.pitch.as_ref());
            pitch += name.map_or(0.0, |name| weight * playing.weight * self.parameter(name, given));
        };
        animator.playing.iter().for_each(|playing| aim(playing, 1.0));
        let mut pose = animator.playing.first().map_or_else(|| skeleton.rest.clone(), &sample);
        for playing in animator.playing.iter().skip(1) {
            pose.blend(&sample(playing), cover(playing) as f32);
        }

        for (name, track) in &animator.layers {
            if track.playing.iter().all(|playing| playing.state.is_empty()) {
                continue;
            }
            let rules = self.layers.get(name);
            let mask = self.mask(name);
            if mask.is_none() && rules.is_none() {
                continue;
            }
            let additive = rules.is_some_and(|rules| rules.additive);
            let weight = rules.map_or(1.0, |rules| match &rules.weight {
                Amount::Number(number) => *number,
                Amount::Parameter(name) => self.parameter(name, given),
            });
            let during = rules.map_or(&[][..], |rules| &rules.during);
            let seen = animator.playing.iter().filter(|playing| during.contains(&playing.state));
            let seen = if during.is_empty() { 1.0 } else { seen.map(|playing| playing.weight).sum::<f64>() };
            let weight = weight.clamp(0.0, 1.0) * seen.min(1.0);
            track.playing.iter().for_each(|playing| aim(playing, weight));
            let below = pose.clone();
            for playing in &track.playing {
                let mut target = below.clone();
                if let Some(state) = self.find(&playing.state).map(|state| &self.states[state]) {
                    let mut own = sample(playing);
                    for top in rules.iter().flat_map(|rules| &rules.tops) {
                        let above = below.heading(skeleton, skeleton.bones[*top].parent);
                        own.bones[*top].rotation =
                            space::unit(space::conjugate(above) * own.heading(skeleton, Some(*top)));
                    }
                    let weight = weight as f32;
                    if additive {
                        let start = Playing { at: playing.at, once: true, ..Playing::default() };
                        let mut first = skeleton.rest.clone();
                        self.sample(&start, state, &mix(self, state, playing.at, None), &mut first);
                        target.add(&first, &own, weight, mask.as_ref());
                    } else if let Some(mask) = &mask {
                        target.blend_masked(&own, weight, mask);
                    } else {
                        target.blend(&own, weight);
                    }
                }
                pose.blend(&target, cover(playing) as f32);
            }
        }

        let figure = self.figure;
        if figure.scale != 1.0 || figure.turn != 0.0 {
            let turn = Quat::from_axis_angle(Vec3::UP, figure.turn.to_radians());
            for (_, own) in skeleton.bones.iter().zip(&mut pose.bones).filter(|(bone, _)| bone.parent.is_none()) {
                own.position = space::turn(turn, own.position).by(figure.scale as f32);
                own.rotation = space::unit(turn * own.rotation);
                own.scale = own.scale.by(figure.scale as f32);
            }
        }
        let Own { feet, build, place } = own;
        if let Some(build) = build.filter(|build| **build != Build::default()) {
            self.parts.build(skeleton, build, &mut pose);
        }
        if pitch != 0.0 {
            let up = Quat::from_axis_angle(Vec3::RIGHT, pitch.clamp(-80.0, 80.0).to_radians());
            self.parts.bend(skeleton, up, &mut pose);
        }
        if let Some(sway) = &animator.sway {
            sway.apply(skeleton, &self.parts, place, &mut pose);
        }
        if let Some(feet) = feet {
            crate::feet::stand(&self.rig, feet, build.map_or(1.0, |build| build.legs), place, &mut pose);
        }
        // A look turns the chest and a long chain the arms, so hands and feet come last.
        let mut goals: Vec<_> = animator.goals.iter().collect();
        goals.sort_by_key(|(_, goal)| (goal.kind == GoalKind::Reach, Reverse(goal.bones)));
        for (name, goal) in goals {
            if let Some(bone) = skeleton.find(name) {
                ik::pursue(skeleton, bone, goal, place, &mut pose);
            }
        }
        for (name, grip) in &animator.grips {
            if let Some(bone) = skeleton.find(name) {
                ik::grip(skeleton, bone, grip, &mut pose);
            }
        }
        pose
    }

    /// The clips of a state, blended by weight. `pose` is the rest pose before.
    fn sample(&self, playing: &Playing, state: &Ready, mix: &Mix, pose: &mut Pose) {
        let ends = playing.once || state.once;
        let mut sum = 0.0;
        // Half a step to the side by half of a turn of each joint is not half as far. Where the way over the ground
        // counts, the feet go between those of the clips themselves.
        let skeleton = &self.rig.skeleton;
        let mut feet =
            self.rig.feet.filter(|_| state.pace.len() == 2 && mix.clips.len() > 1).map(|f| (f, [Vec3::ZERO; 2]));
        let mut add = |pose: &Pose, weight: f64| {
            if let Some((feet, places)) = &mut feet {
                for (foot, place) in feet.iter().zip(places) {
                    *place += pose.position(skeleton, foot.ankle).by(weight as f32);
                }
            }
        };
        for (clip, weight) in &mix.clips {
            let facts = &self.clips[*clip];
            let second = playing.second(facts, ends) as f32;
            sum += weight;
            if sum <= *weight {
                self.sample_clip(*clip, second, pose);
                add(pose, *weight);
            } else {
                let mut own = self.rig.skeleton.rest.clone();
                self.sample_clip(*clip, second, &mut own);
                add(&own, *weight);
                pose.blend(&own, (weight / sum) as f32);
            }
        }
        for (foot, place) in feet.into_iter().flat_map(|(feet, places)| feet.into_iter().zip(places)) {
            let heading = pose.heading(skeleton, Some(foot.ankle));
            ik::limb(skeleton, foot.ankle, place, None, 1.0, pose);
            let now = pose.heading(skeleton, Some(foot.ankle));
            pose.turn_bone(skeleton, foot.ankle, heading * space::conjugate(now));
        }
    }

    /// One clip, without the way along the ground if that is not to be seen.
    fn sample_clip(&self, clip: usize, second: f32, pose: &mut Pose) {
        let (skeleton, facts) = (&self.rig.skeleton, &self.clips[clip]);
        self.rig.clips[clip].sample(second, pose);
        let Some(bone) = facts.carrier.filter(|_| facts.root != Root::Keep && !facts.travel.is_still()) else { return };
        let back = facts.travel.at(second, facts.length as f32).affine_inverse();
        let above = skeleton.bones[bone].parent.map_or(Transform3D::IDENTITY, |parent| pose.place(skeleton, parent));
        let place = above.affine_inverse() * (back * (above * pose.bones[bone].position));
        pose.turn_bone(skeleton, bone, back.basis.get_rotation_quaternion());
        pose.bones[bone].position = place;
    }
}
