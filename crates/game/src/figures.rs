//! The models and graphs that animators name, loaded when they are first seen.
use crate::library::Library;
use crate::look::Hidden;
use agentengine_animation::{self as animation, Animator, Attached, Poses, Shown, Skeleton, Spans};
use agentengine_assets::{Kind, Model};
use agentengine_core::table::Problems;
use agentengine_core::{Aabb, Fault, Tick, Vec3};
use agentengine_reflect::closest;
use agentengine_world::{Entity, World};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// Where the graphs of a game are, below `assets`.
pub const FOLDER: &str = "animations";
/// The graph of the engine for a person, `person`: `speed` in metres per second, `grounded`, and it jumps and falls
/// by itself.
const PERSON: &str = include_str!("person.toml");

/// What the step tells a graph that asks for it with `ahead = "told"`, see [`crate::bodies::tell`].
pub const TOLD: [&str; 8] = ["speed", "grounded", "ahead", "side", "turning", "rising", "crouched", "aim"];

pub struct Figures {
    pub library: animation::Library,
    models: BTreeSet<String>,
    graphs: BTreeSet<String>,
    pairs: BTreeSet<(String, String)>,
    /// Those that a picture has asked for.
    heads: RefCell<BTreeMap<String, Option<Aabb>>>,
}

impl Default for Figures {
    fn default() -> Self {
        Self {
            library: animation::Library::with_mannequin(),
            models: BTreeSet::from(["mannequin".into()]),
            graphs: BTreeSet::new(),
            pairs: BTreeSet::new(),
            heads: RefCell::default(),
        }
    }
}

impl Figures {
    pub fn prepare(&mut self, world: &World, library: &Library) {
        let mut last = None;
        for (_, animator) in world.all::<Animator>() {
            let pair = (&animator.model, &animator.graph);
            if last == Some(pair) || self.pairs.iter().any(|(model, graph)| (model, graph) == pair) {
                continue;
            }
            last = Some(pair);
            self.load(&animator.model, &animator.graph, library);
            self.pairs.insert((animator.model.clone(), animator.graph.clone()));
        }
    }

    /// Around the head of a model as it rests, with hair, horns and jaw. It does not change when somebody lifts an arm.
    pub fn head(&self, model: &str, library: &Library) -> Option<Aabb> {
        if let Some(known) = self.heads.borrow().get(model) {
            return *known;
        }
        let skeleton = &self.library.rig(model)?.skeleton;
        let bone = skeleton.find("head")?;
        let found = with_model(model, library, |file| around_bone(file, skeleton, bone)).flatten();
        self.heads.borrow_mut().insert(model.into(), found);
        found
    }

    fn load(&mut self, model: &str, graph: &str, library: &Library) {
        if !model.is_empty() && self.models.insert(model.into()) {
            match library.find::<Model>(model) {
                Ok((path, file)) => {
                    self.library.add(model, &file);
                    self.clips(model, &path, library);
                }
                Err(fault) => library.fault(fault),
            }
        }
        if graph.is_empty() {
            return;
        }
        if self.graphs.insert(graph.into()) {
            let own = library.texts(FOLDER).map(|all| all.into_iter().find(|(name, ..)| name == graph));
            let found = match own {
                Ok(Some((_, path, text))) => Some((format!("assets/{path}"), text)),
                Ok(None) => source(graph).map(|text| (format!("{graph}.toml"), text.to_owned())),
                Err(fault) => return library.fault(fault),
            };
            match found {
                Some((path, text)) => {
                    if let Err(faults) = self.library.add_graph(graph, &path, &text) {
                        faults.into_iter().for_each(|fault| library.fault(fault));
                    }
                    self.shared(graph, &path, &text, library);
                    self.told(graph, &path, &text, library);
                }
                None => library.fault(
                    Fault::new("there is no such graph")
                        .at(format!("assets/{FOLDER}/{graph}.toml"), 0)
                        .fix("write it, use `person`, or leave `graph` out to play the clips by their names"),
                ),
            }
        }
        if self.library.rig(model).is_some()
            && self.library.graph(graph).is_some()
            && let Err(faults) = self.library.check(model, graph)
        {
            faults.into_iter().for_each(|fault| library.fault(fault));
        }
    }

    /// The files that a graph names in `clips_from`. Each is read once, whoever plays its clips.
    fn shared(&mut self, graph: &str, path: &str, text: &str, library: &Library) {
        let files = self.library.graph(graph).map(|graph| graph.clips_from.0.clone()).unwrap_or_default();
        let mut problems = Problems::default();
        for file in files.iter().filter(|file| !self.library.has_clips(file)).collect::<BTreeSet<_>>() {
            if file == "mannequin" {
                self.library.share_clips(file, animation::mannequin());
                continue;
            }
            match library.find::<Model>(file) {
                Ok((_, model)) => drop(self.library.share_clips(file, &model)),
                Err(fault) => problems.at("clips_from", format!("`{file}`: {}", fault.cause), fault.fix),
            }
        }
        problems.faults(path, text).into_iter().for_each(|fault| library.fault(fault));
    }

    /// A name with `"told"` that nobody tells would stay 0 for ever.
    fn told(&self, graph: &str, path: &str, text: &str, library: &Library) {
        let mut problems = Problems::default();
        for name in self.library.graph(graph).into_iter().flat_map(animation::Graph::told) {
            if !TOLD.contains(&name) {
                let advice = closest(name, TOLD.into_iter());
                let end = if advice.is_empty() { "" } else { "; " };
                let fix = format!("{advice}{end}the step tells {}", TOLD.map(|name| format!("`{name}`")).join(", "));
                problems.at(format!("parameters.{name}"), format!("nobody tells `{name}`"), fix);
            }
        }
        problems.faults(path, text).into_iter().for_each(|fault| library.fault(fault));
    }

    /// `hero@run.glb` beside `hero.glb` has nothing but a movement for it.
    fn clips(&mut self, model: &str, path: &str, library: &Library) {
        let stem = path.rsplit_once('.').map_or(path, |(stem, _)| stem);
        for file in library.list(Kind::Model, &format!("{stem}@")) {
            let name = file[stem.len() + 1..].to_owned();
            let added = library.find::<Model>(&file).and_then(|(_, from)| self.library.add_clips(model, &name, &from));
            if let Err(fault) = added {
                library.fault(if fault.file.is_empty() { fault.at(format!("assets/{file}"), 0) } else { fault });
            }
        }
    }
}

/// Around all that this bone moves more than any other, or one that hangs on it.
fn around_bone(model: &Model, skeleton: &Skeleton, bone: usize) -> Option<Aabb> {
    let rest = skeleton.rest.places(skeleton);
    let ours = |joint: agentengine_assets::Joint| {
        let node = joint.node as usize;
        skeleton.is_below(node, bone).then(|| rest[node] * joint.inverse_bind)
    };
    let joints: Vec<_> = model.joints().into_iter().map(ours).collect();
    let mut found: Option<Aabb> = None;
    for (i, node) in model.nodes.iter().enumerate().filter(|(_, node)| node.visible) {
        let (skin, whole) = model.joints_of(i as u32);
        for surface in node.mesh.iter().flat_map(|mesh| &model.meshes[*mesh as usize].surfaces) {
            let bends = if skin.is_some() { model.influences(surface) } else { Vec::new() };
            for (k, point) in model.points(surface).into_iter().enumerate() {
                let most = bends.get(k).and_then(|(own, weights)| {
                    let (_, one) =
                        weights.iter().zip(own).max_by(|a, b| a.0.total_cmp(b.0)).filter(|(w, _)| **w > 0.)?;
                    Some(skin? + u32::from(*one))
                });
                let Some(place) = joints[most.unwrap_or(whole) as usize] else { continue };
                let at = Aabb::new(place * point, Vec3::ZERO);
                found = Some(found.map_or(at, |found| found.merge(at)));
            }
        }
    }
    found
}

/// The file of a graph of the engine.
pub fn source(name: &str) -> Option<&'static str> {
    (name == "person").then_some(PERSON)
}

/// Whether something of this module has to happen in a step.
pub fn moves(world: &World) -> bool {
    world.first::<Animator>().is_some() || world.first::<Attached>().is_some()
}

/// Let one tick pass for all figures.
pub fn animate(world: &mut World, library: &Library) {
    library.prepare(world);
    #[cfg(feature = "physics")]
    crate::bodies::tell(world, &library.figures());
    animation::animate(world, &library.figures(), Tick::DT);
    // An arrow is only there while the hand holds it.
    for thing in world.having::<&Spans>() {
        let Some(own) = world.get::<Spans>(thing).filter(|own| own.rest.is_none()) else { continue };
        match (own.is_on(world, thing), world.has::<Hidden>(thing)) {
            (true, true) => drop(world.remove::<Hidden>(thing)),
            (false, false) => drop(world.insert(thing, Hidden)),
            _ => {}
        }
    }
}

/// What to draw: between the last two ticks, or exactly the last one.
pub fn shown(world: &World, library: &Library, poses: &Poses, weight: f64) -> Vec<(Entity, Shown)> {
    if world.first::<Animator>().is_none() {
        return Vec::new();
    }
    let kept = if weight < 1. { poses.figures(weight) } else { Vec::new() };
    if !kept.is_empty() {
        return kept.into_iter().filter(|(entity, _)| world.has::<Animator>(*entity)).collect();
    }
    let mut now = Poses::new();
    now.update(world, &library.figures());
    now.figures(1.)
}

/// Do something with the model of a figure, such as its mesh.
pub fn with_model<T>(name: &str, library: &Library, act: impl FnOnce(&Model) -> T) -> Option<T> {
    if name == "mannequin" {
        return Some(act(animation::mannequin()));
    }
    library.find::<Model>(name).ok().map(|(_, model)| act(&model))
}
