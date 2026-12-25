//! What happens to entities with [`Sounds`], and how that sounds.
use super::Sounds;
use super::names::on;
use super::now::place_of;
use super::space::surface_of;
use crate::game::{Place, Sound};
use crate::library::Library;
use agentengine_animation::Animator;
use agentengine_sprite::AnimationEvent;
use agentengine_world::{Entity, Random, World};

/// One with its sounds, or the closest above it that has some.
fn owner(world: &World, entity: Entity) -> Option<(Entity, &Sounds)> {
    let mut above = Some(entity);
    while let Some(one) = above {
        if let Some(sounds) = world.get::<Sounds>(one) {
            return Some((one, sounds));
        }
        above = world.parent(one);
    }
    None
}

fn make(name: &str, by: Entity, own: &Sounds, place: Place, volume: f64, tick: u64) -> Sound {
    // By chance, but the same in each run and without a number of the state.
    let chance = Random::new(tick ^ by.to_bits().rotate_left(32)).range(-1., 1.);
    Sound {
        volume: (f64::from(own.volume) * volume) as f32,
        pitch: (1. + f64::from(own.vary) * chance) as f32,
        range: own.range,
        by: Some(by),
        ..Sound::new(name, place)
    }
}

/// The events of figures and sprites in this tick.
pub fn figures(world: &World, sprites: &[AnimationEvent], tick: u64, library: &Library, out: &mut Vec<Sound>) {
    if world.first::<Sounds>().is_none() {
        return;
    }
    let fired = world.all::<Animator>().flat_map(|(entity, animator)| {
        let events = animator.fired.iter();
        events.map(move |event| (entity, event.as_str()))
    });
    for (entity, event) in fired.chain(sprites.iter().map(|event| (event.entity, event.name.as_str()))) {
        let Some((by, own)) = owner(world, entity) else { continue };
        let speed = walks(world, by).or_else(|| walks(world, entity));
        // The physics knows better when somebody jumps and lands.
        if speed.is_some() && matches!(event, "land" | "takeoff") && !own.events.contains_key(event) {
            continue;
        }
        let Some(name) = own.of(event).filter(|name| !name.is_empty()) else { continue };
        let volume = match event {
            "footstep" => speed.map_or(0.5, |speed| (0.25 + speed * 0.1).clamp(0.3, 0.9)),
            _ => 1.,
        };
        // Only a foot is on the ground.
        let ground = if event == "footstep" { ground(world, by).or_else(|| ground(world, entity)) } else { None };
        let name = on(name, ground.and_then(|ground| surface_of(world, ground)), library);
        out.push(make(&name, by, own, place_of(world, entity), volume, tick));
    }
}

/// On what a character stands.
#[allow(unused_variables)]
fn ground(world: &World, entity: Entity) -> Option<Entity> {
    #[cfg(feature = "physics")]
    if let Some(character) = world.get::<agentengine_physics::Character>(entity) {
        return character.ground;
    }
    #[cfg(feature = "physics-flat")]
    if let Some(character) = world.get::<agentengine_physics::Character2>(entity) {
        return character.ground;
    }
    None
}

/// How fast a character walks. In a flat world the size of a metre is not known here, so it is as if it walked.
#[allow(unused_variables)]
fn walks(world: &World, entity: Entity) -> Option<f64> {
    #[cfg(feature = "physics")]
    if let Some(character) = world.get::<agentengine_physics::Character>(entity) {
        return Some(character.velocity.length());
    }
    #[cfg(feature = "physics-flat")]
    if world.has::<agentengine_physics::Character2>(entity) {
        return Some(2.5);
    }
    None
}

#[cfg(any(feature = "physics", feature = "physics-flat"))]
mod physical {
    use super::*;

    /// A pile that falls down hits itself a hundred times in a tick. More than the loudest few are only noise.
    const HITS: usize = 8;

    /// A character before the physics moves it.
    pub struct Standing {
        entity: Entity,
        on_ground: bool,
        /// On what.
        ground: Option<Entity>,
        /// Upwards, in units per second.
        speed: f64,
    }

    /// Two that have begun to touch.
    pub struct Hit {
        pub a: Entity,
        pub b: Entity,
        pub sensor: bool,
        /// How hard: kilograms times units per second.
        pub impulse: f32,
        pub place: Place,
    }

    /// `after` has what [`Standing`] had before, `mass` that of a body or 0, and `metre` is how many units are one.
    pub fn bodies(
        world: &World,
        (before, after): (&[Standing], &[Standing]),
        hits: impl Iterator<Item = Hit>,
        mass: impl Fn(Entity) -> f32,
        (metre, tick, library): (f32, u64, &Library),
        out: &mut Vec<Sound>,
    ) {
        let metre = f64::from(metre.max(1e-6));
        for old in before {
            let Some(new) = after.iter().find(|new| new.entity == old.entity) else { continue };
            let Some((by, own)) = owner(world, new.entity) else { continue };
            // A jump sounds like the ground that is left, and a landing like the new one.
            let (name, volume, ground) = if old.on_ground && !new.on_ground && new.speed > metre {
                (&own.jump, 0.7, old.ground)
            } else if new.on_ground && !old.on_ground && old.speed < -1.5 * metre {
                (&own.land, (-old.speed / metre / 9.).clamp(0.2, 1.), new.ground)
            } else {
                continue;
            };
            if !name.is_empty() {
                let name = on(name, ground.and_then(|ground| surface_of(world, ground)), library);
                out.push(make(&name, by, own, place_of(world, new.entity), volume, tick));
            }
        }
        let mut all: Vec<Sound> = Vec::new();
        for hit in hits {
            // The lighter one changes its speed by this much.
            let masses = [hit.a, hit.b].map(|entity| f64::from(mass(entity))).into_iter().filter(|mass| *mass > 0.);
            let speed = f64::from(hit.impulse) / masses.fold(f64::MAX, f64::min) / metre;
            let mut last = None;
            for (entity, other) in [(hit.a, hit.b), (hit.b, hit.a)] {
                let Some((by, own)) = owner(world, entity) else { continue };
                let name = if hit.sensor { &own.touch } else { &own.hit };
                // Two boxes on each other make one noise. What belongs together makes none.
                if name.is_empty() || last == Some(name) || owner(world, other).is_some_and(|(other, _)| other == by) {
                    continue;
                }
                if hit.sensor {
                    all.push(make(name, by, own, place_of(world, entity), 1., tick));
                } else if speed >= 0.5 {
                    let special = on(name, surface_of(world, other), library);
                    all.push(make(&special, by, own, hit.place, (speed / 7.).clamp(0.08, 1.), tick));
                }
                last = Some(name);
            }
        }
        all.sort_by(|a, b| b.volume.total_cmp(&a.volume));
        out.extend(all.into_iter().take(HITS));
    }

    fn whole<T: agentengine_world::Component>(world: &World, stand: impl Fn(&T) -> (bool, f64)) -> Vec<Standing> {
        let all = world.all::<T>().filter(|(entity, _)| owner(world, *entity).is_some());
        all.map(|(entity, one)| {
            let (on_ground, speed) = stand(one);
            Standing { entity, on_ground, ground: ground(world, entity), speed }
        })
        .collect()
    }

    #[cfg(feature = "physics")]
    pub fn standing(world: &World) -> Vec<Standing> {
        whole::<agentengine_physics::Character>(world, |one| (one.on_ground, one.velocity.dot(one.up)))
    }
    #[cfg(feature = "physics-flat")]
    pub fn standing2(world: &World) -> Vec<Standing> {
        whole::<agentengine_physics::Character2>(world, |one| (one.on_ground, one.velocity.dot(one.up)))
    }

    /// The sounds of a step of the physics.
    #[cfg(feature = "physics")]
    pub fn heard(
        world: &World,
        physics: &agentengine_physics::Physics,
        before: &[Standing],
        (tick, library): (u64, &Library),
        out: &mut Vec<Sound>,
    ) {
        let hits = physics.events().iter().filter_map(|event| match event {
            agentengine_physics::Event::Enter(t) => {
                Some(Hit { a: t.a, b: t.b, sensor: t.sensor, impulse: t.impulse, place: Place::At(t.point) })
            }
            _ => None,
        });
        let after = standing(world);
        bodies(world, (before, &after), hits, |entity| physics.mass(entity), (physics.unit, tick, library), out);
    }
    #[cfg(feature = "physics-flat")]
    pub fn heard2(
        world: &World,
        physics: &agentengine_physics::Physics2,
        before: &[Standing],
        (tick, library): (u64, &Library),
        out: &mut Vec<Sound>,
    ) {
        let hits = physics.events().iter().filter_map(|event| match event {
            agentengine_physics::Event2::Enter(t) => {
                Some(Hit { a: t.a, b: t.b, sensor: t.sensor, impulse: t.impulse, place: Place::Flat(t.point) })
            }
            _ => None,
        });
        let after = standing2(world);
        bodies(world, (before, &after), hits, |entity| physics.mass(entity), (physics.unit, tick, library), out);
    }
}
#[cfg(any(feature = "physics", feature = "physics-flat"))]
pub use physical::*;
