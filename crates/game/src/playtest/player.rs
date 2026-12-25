//! Whom the keys move, found out by trying: what moves with a key and stands still without it.
use super::moves::Move;
use super::policy::Keys;
use super::runner::{Moment, Runner};
use crate::bot::position;
use crate::controls::Heard;
use crate::game::Game;
use crate::rig::Rig;
use crate::sprite::{Camera2, Tilemap};
use crate::{Camera, look::Mesh};
use agentengine_core::{Aabb, Vec3};
use agentengine_reflect::{Kind, Reflect, Value};
use agentengine_world::{Entity, Transform, Transform2, World};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// What the place of the player is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Who {
    /// Its name, and a component of the game that it has, for a player that is made anew under another name.
    Entity(String, Option<&'static str>),
    /// Numbers of a state without entities.
    Numbers(Vec<String>),
}

impl Who {
    pub fn entity(&self, world: &World) -> Option<Entity> {
        let Self::Entity(name, component) = self else { return None };
        world.find(name).or_else(|| {
            let mut found = None;
            world.each_named((*component)?, &mut |entity, _| found = found.or(Some(entity)));
            found
        })
    }
    pub fn place<G: Game>(&self, game: &G) -> Option<Vec3> {
        match self {
            Self::Entity(..) => {
                let world = game.world()?;
                position(world, self.entity(world)?)
            }
            Self::Numbers(paths) => {
                let mut at = [0.; 3];
                for (path, at) in paths.iter().zip(&mut at) {
                    let keys: Vec<&str> = path.split('/').collect();
                    *at = super::sense::get(game, &keys)?.as_f64()? as f32;
                }
                Some(Vec3::new(at[0], at[1], at[2]))
            }
        }
    }
    pub fn name(&self) -> String {
        match self {
            Self::Entity(name, _) => name.clone(),
            Self::Numbers(paths) => paths.join(", "),
        }
    }
}

/// How long a key is tried.
pub const TRY: u32 = 20;

/// Votes for who the player is, and how far it came in [`TRY`] ticks.
#[derive(Clone, Debug, Default)]
pub struct Votes(BTreeMap<Who, (f64, f64)>);

impl Votes {
    pub fn add(&mut self, votes: Vec<(Who, f64, f64)>) {
        for (who, weight, far) in votes {
            let entry = self.0.entry(who).or_default();
            entry.0 += weight;
            entry.1 = entry.1.max(far);
        }
    }
    pub fn count(&self) -> f64 {
        self.0.values().map(|(votes, _)| votes).sum()
    }
    /// The one that most keys have moved, and its way.
    pub fn best(&self) -> Option<(Who, f64)> {
        let best = self.0.iter().max_by(|a, b| a.1.0.total_cmp(&b.1.0))?;
        Some((best.0.clone(), best.1.1))
    }
}

/// Everything that has a place, or the numbers of a state without a world.
fn places<G: Game>(game: &G) -> Vec<(Who, Vec3, f64)> {
    let Some(world) = game.world() else {
        let mut all = Vec::new();
        numbers(game, &mut String::new(), 0, &mut all);
        return all;
    };
    let eyes = |entity| world.has::<Camera>(entity) || world.has::<Camera2>(entity) || world.has::<Rig>(entity);
    let mut all = Vec::new();
    for entity in world.entities().filter(|entity| !eyes(*entity)) {
        let at = match (world.get::<Transform>(entity), world.get::<Transform2>(entity)) {
            (Some(place), _) => place.position,
            (_, Some(place)) => Vec3::new(place.position.x, place.position.y, 0.),
            _ => continue,
        };
        all.push((Who::Entity(world.label(entity), None), at, weight(world, entity)));
    }
    all
}

/// Somebody who walks is rather the player than a thing that is only pushed.
fn weight(world: &World, entity: Entity) -> f64 {
    let mut weight = if world.parent(entity).is_some() { 0.5 } else { 1. };
    #[cfg(feature = "physics")]
    if world.has::<crate::physics::Character>(entity) {
        weight *= 3.;
    }
    #[cfg(feature = "physics-flat")]
    if world.has::<crate::physics::Character2>(entity) {
        weight *= 3.;
    }
    let name = world.name(entity).unwrap_or_default().to_lowercase();
    if ["player", "hero", "me"].iter().any(|own| name == *own) {
        weight *= 2.;
    }
    weight
}

fn numbers(item: &dyn Reflect, path: &mut String, depth: usize, all: &mut Vec<(Who, Vec3, f64)>) {
    if depth > 4 || item.as_any().is_some() || all.len() > 200 {
        return;
    }
    if item.part_kind() == Kind::Leaf
        && let Value::Number(number) = item.to_value()
    {
        // Whole numbers are counters more often than places.
        if number.is_f64() {
            let at = Vec3::new(number.as_f64().unwrap_or(0.) as f32, 0., 0.);
            all.push((Who::Numbers(vec![path.clone()]), at, 1.));
        }
        return;
    }
    item.each_part(&mut |part| {
        let length = path.len();
        if length > 0 {
            path.push('/');
        }
        path.push_str(part.key);
        numbers(part.item, path, depth + 1, all);
        path.truncate(length);
    });
}

/// Try the keys one after the other. Each votes for what it has moved most.
pub fn experiment<G: Game>(
    runner: &mut Runner<G>,
    from: &Moment<G>,
    heard: &Heard,
    own: &[&'static str],
    known: &Mutex<Keys>,
) -> Vec<(Who, f64, f64)> {
    let mut after = |one: Move| {
        // Nobody walks with a key that loads a level.
        let key = one.held.first();
        if key.is_some_and(|key| known.lock().is_ok_and(|known| known.is_slow(key))) {
            return None;
        }
        runner.back_to(from);
        let played = runner.play(&one);
        if let (Some(key), Ok(mut known)) = (key, known.lock()) {
            known.took(key, played.loading.max(played.slowest.0));
        }
        played.broken.is_none().then(|| places(runner.game()))
    };
    let Some(still) = after(Move::wait(TRY)) else { return Vec::new() };
    let still: BTreeMap<Who, Vec3> = still.into_iter().map(|(who, at, _)| (who, at)).collect();
    let axes = heard.axes.iter().map(|name| Move { axes: vec![(name.as_str().into(), 1.)], ..Move::wait(TRY) });
    let keys = heard.actions.iter().map(|name| Move { held: vec![name.as_str().into()], ..Move::wait(TRY) });
    let mut votes = Vec::new();
    for one in axes.chain(keys).take(12) {
        let Some(moved) = after(one) else { continue };
        let mut far: Vec<(Who, f64, f64)> = moved
            .into_iter()
            .filter_map(|(who, at, weight)| {
                let way = still.get(&who)?.distance_to(at);
                (way > 0.02 && way.is_finite()).then_some((who, weight, way))
            })
            .collect();
        far.sort_by(|a, b| (b.1 * b.2.min(1.)).total_cmp(&(a.1 * a.2.min(1.))));
        // Numbers of the same state belong together: the X and the Y of a ball.
        votes.extend(far.into_iter().take(1));
    }
    let game = from.game();
    let Some(world) = game.world() else { return together(votes) };
    votes.iter_mut().for_each(|(who, ..)| {
        let Who::Entity(name, component) = who else { return };
        let Some(entity) = world.find(name) else { return };
        *component = own.iter().copied().find(|own| {
            let mut count = 0;
            world.each_named(own, &mut |_, _| count += 1);
            count == 1 && world.component(entity, own).is_some()
        });
    });
    votes
}

/// The two or three numbers that keys move, as one place.
fn together(votes: Vec<(Who, f64, f64)>) -> Vec<(Who, f64, f64)> {
    let mut paths: Vec<String> =
        votes.iter().flat_map(|vote| if let Who::Numbers(all) = &vote.0 { all.clone() } else { Vec::new() }).collect();
    paths.sort();
    paths.dedup();
    paths.truncate(3);
    let far = votes.iter().map(|vote| vote.2).fold(0., f64::max);
    if paths.is_empty() { Vec::new() } else { vec![(Who::Numbers(paths), votes.len() as f64, far)] }
}

/// Half of the size of a mesh, roughly.
fn reach(mesh: &Mesh) -> Vec3 {
    let value = mesh.to_value();
    let fields = value.as_object().and_then(|kinds| kinds.values().next());
    let number = |key: &str, i: usize| {
        let field = &fields?[key];
        field.as_f64().or_else(|| field[i].as_f64()).map(|n| n as f32 * 0.5)
    };
    let radius = number("radius", 0).map_or(0., |half| half * 2.);
    let side = |i: usize| number("size", i).unwrap_or(radius);
    Vec3::new(
        side(0),
        number("height", 0).unwrap_or(side(1)),
        if number("size", 2).is_some() { side(2) } else { side(0) },
    )
}

/// Where the things of a world are. Whoever is far outside has left the level.
pub fn bounds(world: &World) -> Option<Aabb> {
    let mut all: Option<Aabb> = None;
    let mut take = |at: Vec3| {
        if at.is_finite() {
            let point = Aabb { position: at, size: Vec3::ZERO };
            all = Some(all.map_or(point, |all| all.merge(point)));
        }
    };
    for entity in world.entities() {
        if let Some(at) = position(world, entity) {
            take(at);
        }
        if let Some(mesh) = world.get::<Mesh>(entity) {
            let place = world.global(entity);
            let half = reach(mesh);
            for corner in [Vec3::splat(-1.), Vec3::splat(1.)] {
                take(place.origin + Vec3::new(corner.x * half.x, corner.y * half.y, corner.z * half.z));
            }
        }
        if let Some(map) = world.get::<Tilemap>(entity) {
            let place = agentengine_sprite::global2(world, entity);
            let cells = map.bounds().into_iter().flat_map(|[x, y, w, h]| [[x, y], [x + w, y + h]]);
            for at in cells.map(|cell| place * map.cell_rect(cell).get_center()) {
                take(Vec3::new(at.x, at.y, 0.));
            }
        }
    }
    all
}
