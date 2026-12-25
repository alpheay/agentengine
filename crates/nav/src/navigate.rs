//! The step of all walkers: find paths, follow them, and get past each other.
mod crowd;
mod follow;

use crate::walker::{from_map, on_map};
use crate::{Goal, Ground, NoPath, Obstacle, Stuck, Walker, WalkerState};
use agentengine_core::{Fault, Quat, Vec3, math::real};
use agentengine_world::{Entity, Transform, Transform2, World};
use crowd::Body;
use follow::Member;

/// Something that a game may want to know about a walker.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub entity: Entity,
    pub happened: Happened,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Happened {
    /// It is at its goal.
    Arrived,
    /// It stands in front of a link with this name until the game calls [`Walker::cross`].
    WaitsAtLink(String),
    /// It begins to cross a link. The time to open a door or to play a jump.
    TookLink(String),
    LeftLink(String),
    /// It does not get ahead. It keeps trying.
    Stuck(Stuck),
}

/// How [`navigate_with`] works.
#[derive(Clone, Copy)]
pub struct Options<'a> {
    /// How many places all searches for paths of one tick may look at. Walkers that get no path in this tick wait
    /// for the next one. It is never a time, because then two computers would not do the same.
    pub work: u32,
    /// Which walkers to move. The others are only in the way. For a game that has one mesh for people and another one
    /// for giants, and calls this once for each.
    pub only: Option<&'a dyn Fn(Entity, &Walker) -> bool>,
    /// What else moves around, for example the bodies of a physics engine. Without this only entities with an
    /// [`Obstacle`] are in the way.
    pub passing: &'a [Passing],
}

/// Something that is in the way of walkers for now, as a round post. Something long is a row of several posts with the
/// same entity. A walker whose goal is this entity does not go around it.
///
/// An entity with a [`Walker`] or an [`Obstacle`] is known already and is left out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passing {
    pub entity: Entity,
    /// The middle of its lower end. In a flat game its Z is not used.
    pub at: Vec3,
    pub radius: f32,
    pub height: f32,
    pub velocity: Vec3,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Self { work: 1000, only: None, passing: &[] }
    }
}

/// Let all walkers walk for `seconds`. Call it once in each step of the game, always with the same time.
///
/// Whatever has to be known in the next step is in the world, so a save in between changes nothing.
pub fn navigate(world: &mut World, ground: &dyn Ground, seconds: f64) -> Vec<Event> {
    navigate_with(world, ground, seconds, &Options::default())
}

/// The same with more to choose.
pub fn navigate_with(world: &mut World, ground: &dyn Ground, seconds: f64, options: &Options) -> Vec<Event> {
    if !(seconds > 0. && seconds.is_finite()) {
        return Vec::new();
    }
    let (mut members, mut bodies) = gather(world, ground, seconds, options);
    let mut events = Vec::new();
    let goals = goals(world, &members, &bodies, ground.is_flat());
    follow::plan(&mut members, &goals, ground, seconds, options.work, &mut events);
    follow::follow(&mut members, &goals, ground, seconds, &mut events);
    for member in &members {
        bodies[member.body].join(member);
    }
    crowd::walk(&mut members, &mut bodies, ground, seconds);
    give_back(world, members, ground.is_flat(), seconds);
    events
}

/// The place of the feet of an entity in space, as far as the ground knows heights.
fn feet(space: Option<&Transform>, map: Option<&Transform2>, lift: f32, flat: bool) -> Option<Vec3> {
    let mut at = match (space, map) {
        (Some(transform), _) => transform.position - Vec3::new(0., lift, 0.),
        (None, Some(transform)) => from_map(Vec3::new(transform.position.x, transform.position.y, 0.)),
        (None, None) => return None,
    };
    if flat {
        at.y = 0.;
    }
    at.is_finite().then_some(at)
}

/// Whether its place counts from somebody else. In a level at the origin it is a place in the world.
fn is_carried(world: &World, entity: Entity) -> bool {
    let above = std::iter::successors(world.parent(entity), |above| world.parent(*above));
    let space = |above| world.get::<Transform>(above).is_none_or(|place| *place == Transform::default());
    let flat = |above| world.get::<Transform2>(above).is_none_or(|place| *place == Transform2::default());
    above.into_iter().any(|above| !space(above) || !flat(above))
}

/// Take all walkers out of the world, and look where everybody is.
fn gather(world: &mut World, ground: &dyn Ground, seconds: f64, options: &Options) -> (Vec<Member>, Vec<Body>) {
    let flat = ground.is_flat();
    let children: Vec<Entity> =
        world.all::<Walker>().map(|(entity, _)| entity).filter(|entity| is_carried(world, *entity)).collect();
    let (mut members, mut bodies) = (Vec::new(), Vec::new());
    world.each::<(&mut Walker, Option<&Transform>, Option<&Transform2>)>(|entity, (walker, space, map)| {
        let Some(at) = feet(space, map, walker.lift, flat) else { return };
        let ours = children.binary_search_by_key(&entity.index(), |child| child.index()).is_err()
            && options.only.is_none_or(|only| only(entity, walker));
        bodies.push(Body::new(entity, at, walker.radius, walker.height, walker.memory.velocity));
        if !ours {
            return;
        }
        let mut walker = std::mem::take(walker);
        walker.memory.flat = space.is_none();
        if !walker.moves
            && let Some(seen) = walker.memory.seen
        {
            walker.memory.velocity = (at - seen) / seconds;
        }
        members.push(Member::new(entity, bodies.len() - 1, walker, at));
    });
    let obstacles = world.having::<(&Obstacle,)>();
    for entity in obstacles {
        if world.has::<Walker>(entity) {
            continue;
        }
        let map = world.get::<Transform2>(entity).copied();
        // Only a place in space can be told for the child of something.
        let space = world.get::<Transform>(entity).map(|_| Transform::at(world.global(entity).origin));
        let Some(obstacle) = world.get_mut::<Obstacle>(entity) else { continue };
        let Some(at) = feet(space.as_ref(), map.as_ref(), obstacle.lift, flat) else { continue };
        let velocity = obstacle.seen.map_or(Vec3::ZERO, |seen| (at - seen) / seconds);
        obstacle.seen = Some(at);
        bodies.push(Body::new(entity, at, obstacle.radius, obstacle.height, velocity));
    }
    for other in options.passing {
        let entity = other.entity;
        if !(other.at.is_finite() && other.velocity.is_finite() && other.radius.is_finite() && other.radius >= 0.)
            || world.has::<Walker>(entity)
            || world.has::<Obstacle>(entity)
        {
            continue;
        }
        let (mut at, mut velocity) = (other.at, other.velocity);
        if world.has::<Transform2>(entity) && !world.has::<Transform>(entity) {
            (at, velocity) = (from_map(at), from_map(velocity));
        }
        if flat {
            at.y = 0.;
        }
        bodies.push(Body::new(entity, at, other.radius, other.height, velocity).passing());
    }
    (members, bodies)
}

/// Where each walker wants to go, and how wide what stands there is. `None` if its goal is gone.
fn goals(world: &World, members: &[Member], bodies: &[Body], flat: bool) -> Vec<Option<(Vec3, f32)>> {
    let known = bodies.iter().enumerate().filter(|(_, body)| !body.passing);
    let mut places: Vec<(usize, usize)> = known.map(|(i, body)| (body.entity.index(), i)).collect();
    places.sort_unstable();
    let find = |entity: Entity| {
        if !world.contains(entity) {
            return None;
        }
        if let Ok(found) = places.binary_search_by_key(&entity.index(), |place| place.0) {
            let body = &bodies[places[found].1];
            return Some((body.at, body.radius));
        }
        let space = world.get::<Transform>(entity).map(|_| Transform::at(world.global(entity).origin));
        feet(space.as_ref(), world.get::<Transform2>(entity), 0., flat).map(|at| (at, 0.))
    };
    let goal = |member: &Member| match member.walker.goal? {
        Goal::Entity(entity) => find(entity).filter(|_| entity != member.entity),
        Goal::Point(point) => {
            let mut at = if member.walker.memory.flat { from_map(point) } else { point };
            if flat {
                at.y = 0.;
            }
            at.is_finite().then_some((at, 0.))
        }
    };
    members.iter().map(goal).collect()
}

/// Put the walkers back into the world and move them.
fn give_back(world: &mut World, members: Vec<Member>, flat: bool, seconds: f64) {
    let mut members = members.into_iter().peekable();
    world.each::<(&mut Walker, Option<&mut Transform>, Option<&mut Transform2>)>(|entity, (walker, space, map)| {
        let Some(member) = members.next_if(|member| member.entity == entity) else { return };
        *walker = member.walker;
        let moved = member.to != member.at;
        // Where it was when this tick began. What is between that and its place in the next one is how far it got.
        walker.memory.seen = Some(member.at);
        if let Some(transform) = space {
            if walker.moves && moved {
                transform.position.x = member.to.x;
                transform.position.z = member.to.z;
                if !flat {
                    transform.position.y = member.to.y + walker.lift;
                }
            }
            if walker.moves {
                turn(transform, member.heading, f64::from(walker.turn) * seconds);
            }
        } else if let Some(transform) = map {
            if walker.moves && moved {
                let at = on_map(member.to);
                (transform.position.x, transform.position.y) = (at.x, at.y);
            }
            walker.wanted = on_map(walker.wanted);
        }
    });
}

/// Turn around the upright axis to where it goes, by not more than `most` degrees.
fn turn(transform: &mut Transform, heading: Vec3, most: f64) {
    if heading == Vec3::ZERO || most.is_nan() || most <= 0. {
        return;
    }
    let forward = transform.forward();
    let (sin, cos) =
        (forward.z() * heading.x() - forward.x() * heading.z(), forward.x() * heading.x() + forward.z() * heading.z());
    let most = most.to_radians();
    let angle = real::atan2(sin, cos).clamp(-most, most);
    if angle.abs() > 1e-4 {
        transform.rotation = (Quat::from_axis_angle(Vec3::UP, angle) * transform.rotation).normalized();
    }
}

/// Why walkers with a goal do not get there: one problem for each, with what to do about it. For an agent that
/// wonders why nobody moves. Also finds what `navigate` cannot tell, such as a walker without a transform.
pub fn explain(world: &World, ground: &dyn Ground) -> Vec<Fault> {
    let mut faults = Vec::new();
    for (entity, walker) in world.all::<Walker>() {
        let mut tell = |why: Fault| {
            faults.push(Fault { cause: format!("walker `{}`: {}", world.label(entity), why.cause), ..why });
        };
        let space = world.get::<Transform>(entity);
        let Some(at) = feet(space, world.get::<Transform2>(entity), walker.lift, ground.is_flat()) else {
            tell(Fault::new("it has no place").fix("add a `transform` or a `transform2` with finite numbers"));
            continue;
        };
        if is_carried(world, entity) {
            tell(
                Fault::new("it is attached to an entity that is not at the origin, so nobody moves it")
                    .fix("detach it, let the parent walk, or put the parent at [0, 0, 0] without a turn"),
            );
            continue;
        }
        if walker.radius > ground.radius() * 1.01 {
            let cause = format!("its radius is {}, but the ground is made for {}", walker.radius, ground.radius());
            tell(Fault::new(cause).fix("build a mesh or grid with a larger radius, or make the walker smaller"));
        }
        if walker.goal.is_none() {
            continue;
        }
        if walker.speed <= 0. || walker.acceleration <= 0. {
            tell(Fault::new("its speed or its acceleration is 0").fix("set `speed` and `acceleration`"));
        }
        match &walker.state {
            WalkerState::Stuck(why) => tell(match (why, ground.nearest(at)) {
                // It may have been moved meanwhile.
                (Stuck::NoPath(NoPath::NoStart), Some(_)) => continue,
                (Stuck::NoPath(why), _) if !walker.approach => Fault::new(why.to_string())
                    .fix(format!("{}. With `approach = true` it goes as near as it can meanwhile", why.fix())),
                _ => (*why).into(),
            }),
            WalkerState::Approaching(why) => {
                tell(Fault::new(format!("{why}, so it goes as near as it can")).fix(why.fix()));
            }
            WalkerState::Link { name, waiting: true } => tell(
                Fault::new(format!("it waits in front of the link `{name}`"))
                    .fix("call `cross` on the walker, or take `wait` from the link"),
            ),
            _ => {}
        }
    }
    faults
}
