//! The models and graphs that animators name, loaded when they are first seen.
use crate::library::Library;
use agentengine_animation::{self as animation, Animator, Attached, Poses, Shown};
use agentengine_assets::{Kind, Model};
use agentengine_core::{Fault, Tick};
use agentengine_world::{Entity, World};
use std::collections::BTreeSet;

/// Where the graphs of a game are, below `assets`.
pub const FOLDER: &str = "animations";
/// The graph of the engine for a person, `person`: `speed` in metres per second, `grounded`, and it jumps and falls
/// by itself.
const PERSON: &str = include_str!("person.toml");

pub struct Figures {
    pub library: animation::Library,
    models: BTreeSet<String>,
    graphs: BTreeSet<String>,
    pairs: BTreeSet<(String, String)>,
}

impl Default for Figures {
    fn default() -> Self {
        Self {
            library: animation::Library::with_mannequin(),
            models: BTreeSet::from(["mannequin".into()]),
            graphs: BTreeSet::new(),
            pairs: BTreeSet::new(),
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
