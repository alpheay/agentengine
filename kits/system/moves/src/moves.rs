//! Plays the movements of a figure by the names that all figures share, and leaves out what its graph does not have.
use agentengine_game::animation::{Graph, Playing};
use agentengine_game::prelude::*;
use std::collections::BTreeMap;

/// What the graphs in `assets/animations` can do, each read when a figure first needs it. It belongs to an entity
/// without a name, which makes itself.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Moves {
    pub graphs: BTreeMap<String, Known>,
}

/// One graph.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Known {
    /// Its states, and the clips that it says something about.
    pub moves: BTreeMap<String, Move>,
    /// The parts of the body that can do something of their own, such as `arms`.
    pub layers: Vec<String>,
    /// When it was read. A name that is missing lets it be read again, but only once in a second.
    pub since: u64,
}

/// A movement that a graph has.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Move {
    /// The layer that plays it, such as `arms`, or empty for the whole body.
    pub layer: String,
    /// It ends by itself.
    pub once: bool,
    /// Whoever does it lies there afterwards, as after `die`, until [`rise`].
    pub stays: bool,
    /// What comes after it, or empty if the graph does not say that.
    pub then: String,
    /// The windows of its clip, such as `hit`, from when to when in seconds.
    pub windows: BTreeMap<String, [f64; 2]>,
}

/// On what somebody holds through whose eyes the player looks, and who is not seen himself. `move/first-person` puts it
/// there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Seen {
    /// The copy of it that the player sees. Without one he sees itself.
    pub copy: Option<Entity>,
    /// How many degrees its shots have jerked the camera up since the last step. The hands jerk too.
    pub jerk: f32,
}

/// What the player sees of a thing: the copy of it in the hands before his eyes, or itself.
pub fn seen(world: &World, thing: Entity) -> Entity {
    world.get::<Seen>(thing).and_then(|own| own.copy).filter(|copy| world.contains(*copy)).unwrap_or(thing)
}

/// Tell the hands before the eyes, if there are any, that this thing has jerked by so many degrees.
pub fn jerk(world: &mut World, thing: Entity, up: f32) {
    if let Some(own) = world.get_mut::<Seen>(thing) {
        own.jerk += up;
    }
}

/// The entity with the figure: itself, or the first of its parts that has an `animator`.
pub fn figure(world: &World, entity: Entity) -> Option<Entity> {
    std::iter::once(entity).chain(world.children(entity).iter().copied()).find(|part| world.has::<Animator>(*part))
}

/// What the graph of a figure says about a movement. `None` if it does not have it, or has no graph.
pub fn find<C>(world: &mut World, step: &Step<C>, entity: Entity, name: &str) -> Option<Move> {
    let graph = world.get::<Animator>(figure(world, entity)?)?.graph.clone();
    if graph.is_empty() {
        return None;
    }
    let all = world.first::<Moves>().map(|(all, _)| all);
    if let Some(known) = all.and_then(|all| world.get::<Moves>(all)?.graphs.get(&graph)) {
        let found = known.moves.get(name).cloned();
        if found.is_some() || step.tick.0 < known.since + 60 {
            return found;
        }
    }
    let new = Known { since: step.tick.0, ..read(step, &graph) };
    let found = new.moves.get(name).cloned();
    let all = all.unwrap_or_else(|| world.spawn_unnamed());
    if !world.has::<Moves>(all) {
        world.insert(all, Moves::default());
    }
    world.get_mut::<Moves>(all)?.graphs.insert(graph, new);
    found
}

/// Without the file, as for `person` of the engine, there is nothing. The engine tells mistakes in it.
fn read<C>(step: &Step<C>, graph: &str) -> Known {
    let path = format!("assets/animations/{graph}.toml");
    let text = step.start(0, None).read(&path).unwrap_or_default();
    let graph = Graph::parse(&path, &text).unwrap_or_default();
    let windows = |clip: &str| graph.clips.get(clip).map(|rules| rules.windows.clone()).unwrap_or_default();
    let clips = graph.clips.keys().map(|clip| (clip.clone(), Move { windows: windows(clip), ..Move::default() }));
    let states = graph.states.iter().map(|(name, state)| {
        let then = state.then.clone();
        let (layer, windows) = (state.layer.clone(), windows(&state.clip));
        (name.clone(), Move { layer, once: state.once, stays: state.stays, then, windows })
    });
    Known { moves: clips.chain(states).collect(), layers: graph.layers.keys().cloned().collect(), since: 0 }
}

/// Play the first of these movements that the figure has, once from its start, and go back to what it did before. Tells
/// which one it was: `moves::play(&mut self.world, step, hero, &["hurt_hard", "hurt"], 0.1)`.
pub fn play<'a, C>(world: &mut World, step: &Step<C>, entity: Entity, names: &[&'a str], fade: f64) -> Option<&'a str> {
    let (name, found) = names.iter().find_map(|name| Some((*name, find(world, step, entity, name)?)))?;
    let animator = world.get_mut::<Animator>(figure(world, entity)?)?;
    if found.stays {
        // Whoever falls stays on the ground, and does not go back to what it did before.
        animator.play(name, fade);
    } else if found.layer.is_empty() {
        animator.play_once(name, fade);
    } else if found.once
        && !found.then.is_empty()
        && animator.layers.get(&found.layer).is_none_or(|on| on.state != *name)
    {
        // The graph knows what the arms do afterwards.
        animator.play_on(&found.layer, name, fade);
    } else {
        animator.play_once_on(&found.layer, name, fade);
    }
    Some(name)
}

/// Like [`play`], but whoever walks goes on with the legs, and arms, chest and head alone show it: a light hit, a wave.
/// Without a layer `arms` in the graph it is the whole body.
pub fn play_over<'a, C>(
    world: &mut World,
    step: &Step<C>,
    entity: Entity,
    names: &[&'a str],
    fade: f64,
) -> Option<&'a str> {
    let (name, found) = names.iter().find_map(|name| Some((*name, find(world, step, entity, name)?)))?;
    let figure = figure(world, entity)?;
    let all = world.first::<Moves>().map(|(_, all)| all);
    let animator = world.get::<Animator>(figure)?;
    let has_arms =
        all.and_then(|all| all.graphs.get(&animator.graph)).is_some_and(|own| own.layers.iter().any(|on| on == "arms"));
    let walks = matches!(animator.state.as_str(), "ground" | "crouch")
        && animator.parameters.get("speed").is_some_and(|speed| speed.number() > 0.6);
    if !has_arms || !walks || found.stays || !found.layer.is_empty() {
        return play(world, step, entity, names, fade);
    }
    world.get_mut::<Animator>(figure)?.play_once_on("arms", name, fade);
    Some(name)
}

/// Stand up again after a fall, from the side on which the figure lies. Tells whether it was down.
pub fn rise<C>(world: &mut World, step: &Step<C>, entity: Entity, fade: f64) -> bool {
    let Some(figure) = figure(world, entity) else { return false };
    let state = world.get::<Animator>(figure).filter(|own| own.down).map(|own| own.state.clone());
    let Some(state) = state else { return false };
    let names =
        if matches!(state.as_str(), "die_back" | "knocked") { ["rise_back", "rise"] } else { ["rise", "rise_back"] };
    let name = names.into_iter().find(|name| find(world, step, entity, name).is_some()).unwrap_or("ground");
    if let Some(animator) = world.get_mut::<Animator>(figure) {
        animator.stand_up(name, fade);
    }
    true
}

/// Go on doing this, such as `block`, until [`stop`]. Call it once or in each step.
pub fn hold<C>(world: &mut World, step: &Step<C>, entity: Entity, name: &str, fade: f64) -> bool {
    let Some(found) = find(world, step, entity, name) else { return false };
    let Some(animator) = figure(world, entity).and_then(|figure| world.get_mut::<Animator>(figure)) else {
        return false;
    };
    if found.layer.is_empty() {
        animator.play(name, fade);
    } else {
        animator.play_on(&found.layer, name, fade);
    }
    true
}

/// End a movement if the figure still shows it: the body goes back to `ground`, and a layer to nothing.
pub fn stop(world: &mut World, entity: Entity, name: &str, fade: f64) {
    let Some(animator) = figure(world, entity).and_then(|figure| world.get_mut::<Animator>(figure)) else { return };
    if animator.state == name {
        animator.play("ground", fade);
    }
    let layers: Vec<String> =
        animator.layers.iter().filter(|(_, track)| track.state == name).map(|(layer, _)| layer.clone()).collect();
    for layer in layers {
        animator.stop_on(&layer, fade);
    }
}

/// Whether the figure does this at the moment, with its body or a part of it.
pub fn shows(world: &World, entity: Entity, name: &str) -> bool {
    let animator = figure(world, entity).and_then(|figure| world.get::<Animator>(figure));
    animator.is_some_and(|own| own.state == name || own.layers.values().any(|track| track.state == name))
}

/// Seconds since a movement began that the figure shows now.
pub fn time(world: &World, entity: Entity, name: &str) -> Option<f64> {
    let animator = world.get::<Animator>(figure(world, entity)?)?;
    let tracks = std::iter::once(&animator.playing).chain(animator.layers.values().map(|track| &track.playing));
    tracks.filter_map(|playing| playing.last()).find(|playing| playing.state == name).map(|playing| playing.time)
}

/// Whether its whole body does something once and is in the middle of it: a strike, a drink, a fall. What the window
/// `cancel` of its clip allows to be cut short does not count, and from being `hurt` one is back after a moment.
pub fn is_busy(world: &World, entity: Entity) -> bool {
    let Some(animator) = figure(world, entity).and_then(|figure| world.get::<Animator>(figure)) else { return false };
    let once = |playing: &Playing| playing.once && !(playing.state == "hurt" && playing.time > 0.25);
    animator.down || !animator.is_in("cancel") && animator.current().is_some_and(once)
}

pub fn types(types: &mut Types) {
    types.add::<Moves>().add::<Seen>();
}
