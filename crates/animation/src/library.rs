//! The models and graphs that animators name, and the systems that use them.
use crate::animator::{Animator, GoalKind, Mix, Playing, cover, mix};
use crate::feet::Feet;
use crate::graph::{Graph, Root};
use crate::machine::{Machine, Ready};
use crate::rig::{Rig, Shown};
use crate::skeleton::{Pose, plain};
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
    /// Graphs that are ready for a model.
    machines: Mutex<BTreeMap<(String, String), Arc<Machine>>>,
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
        let stem = file.rsplit(['/', '\\']).next().unwrap_or(file);
        let stem = stem.split('.').next().unwrap_or(stem);
        let mut names = Vec::new();
        let several = clips.len() > 1;
        for (i, mut clip) in clips.into_iter().enumerate() {
            let own = plain(&clip.name);
            let generic = ["mixamocom", "layer0", "take001", "scene", "action", "armatureaction"].contains(&&*own)
                || own.starts_with("animation")
                || own.is_empty();
            if generic {
                clip.name = if several { format!("{stem}-{}", i + 1) } else { stem.to_owned() };
            }
            names.push(clip.name.clone());
            rig.add_clip(clip);
        }
        self.rigs.insert(model.into(), Arc::new(rig));
        self.forget();
        Ok(names)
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
        let rig = self.rigs.get(model).ok_or_else(|| vec![self.no_model(model)])?;
        let source = self.graphs.get(graph).ok_or_else(|| vec![self.no_graph(graph)])?;
        let mut problems = Problems::default();
        Machine::new(rig.clone(), Some(&source.graph), &mut problems);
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
        let rig = self.rigs.get(model).ok_or_else(|| self.no_model(model))?;
        let source =
            if graph.is_empty() { None } else { Some(self.graphs.get(graph).ok_or_else(|| self.no_graph(graph))?) };
        let machine = Machine::new(rig.clone(), source.map(|source| &source.graph), &mut Problems::default());
        Ok(machines.entry(key).or_insert(Arc::new(machine)).clone())
    }

    /// The pose of an entity in this step, with everything that reaches, looks and stands. `None` without an
    /// animator or its model.
    pub fn pose(&self, world: &World, entity: Entity) -> Option<Pose> {
        let animator = world.get::<Animator>(entity)?;
        let machine = self.machine(&animator.model, &animator.graph).ok()?;
        Some(machine.pose(animator, world.get::<Feet>(entity), &world.global(entity)))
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

/// Let `seconds` pass for every [`Animator`]: clips go on, states change, events fire, root motion moves the
/// [`Transform`], and what is [`crate::Attached`] follows its bone. Call it in each step, after the parameters are set.
pub fn animate(world: &mut World, library: &Library, seconds: f64) {
    // Figures of one kind usually stand side by side.
    let mut last: Option<(String, String, Arc<Machine>)> = None;
    world.each::<(&mut Animator, Option<&mut Transform>)>(|_, (animator, transform)| {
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
        let travel = animator.step(&machine, seconds);
        if let Some(transform) = transform.filter(|_| travel.distance != Vec3::ZERO || travel.turn != 0.0) {
            transform.position += space::turn(transform.rotation, space::times(travel.distance, transform.scale));
            let turn = Quat::from_axis_angle(Vec3::UP, travel.turn.into());
            transform.rotation = space::unit(transform.rotation * turn);
        }
    });
    crate::attach::follow(world, library);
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

impl Machine {
    pub fn pose(&self, animator: &Animator, feet: Option<&Feet>, place: &Transform3D) -> Pose {
        let skeleton = &self.rig.skeleton;
        let given = &animator.parameters;
        let pace = |state: &Ready| state.pace.as_ref().map(|name| self.parameter(name, given));
        let sample = |playing: &Playing| {
            let mut pose = skeleton.rest.clone();
            if let Some(state) = self.find(&playing.state).map(|state| &self.states[state]) {
                self.sample(playing, state, &mix(self, state, playing.at, pace(state)), &mut pose);
            }
            pose
        };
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
            let below = pose.clone();
            for playing in &track.playing {
                let mut target = below.clone();
                if let Some(state) = self.find(&playing.state).map(|state| &self.states[state]) {
                    let own = sample(playing);
                    let weight = weight.clamp(0.0, 1.0) as f32;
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
        if let Some(feet) = feet {
            crate::feet::stand(&self.rig, feet, place, &mut pose);
        }
        // A look turns the chest and a long chain the arms, so hands and feet come last.
        let mut goals: Vec<_> = animator.goals.iter().collect();
        goals.sort_by_key(|(_, goal)| (goal.kind == GoalKind::Reach, Reverse(goal.bones)));
        for (name, goal) in goals {
            if let Some(bone) = skeleton.find(name) {
                ik::pursue(skeleton, bone, goal, place, &mut pose);
            }
        }
        pose
    }

    /// The clips of a state, blended by weight. `pose` is the rest pose before.
    fn sample(&self, playing: &Playing, state: &Ready, mix: &Mix, pose: &mut Pose) {
        let ends = playing.once || state.once;
        let mut sum = 0.0;
        for (clip, weight) in &mix.clips {
            let facts = &self.clips[*clip];
            let second = playing.second(facts.gait, facts.length, ends) as f32;
            sum += weight;
            if sum <= *weight {
                self.sample_clip(*clip, second, pose);
            } else {
                let mut own = self.rig.skeleton.rest.clone();
                self.sample_clip(*clip, second, &mut own);
                pose.blend(&own, (weight / sum) as f32);
            }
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
