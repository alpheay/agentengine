//! Flying in two ways: a ship that is always on its way, and a drone that stands in the air when nobody does anything.
//!
//! The mouse and the keys turn an aim, and the camera looks along it at once. The machine comes after it with some
//! weight, leans into the curve and pushes itself along its nose. So it is easy to fly and still looks like flying.
use agentengine_game::math::scalar::single::{lerp, move_toward, wrapf};
use agentengine_game::math::{Transform3D, real};
use agentengine_game::physics::{BodyKind, Filter, Shape};
use agentengine_game::prelude::*;

/// Lets an entity with a `body` and a `collider` fly, for the player, a script or the computer. Parts whose names begin
/// with `engine` get a flame, those with `tip` leave a line in the air, those with `rotor` turn, and the one called
/// `body` swings and rolls. All of them can be missing.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Flight {
    pub kind: FlightKind,
    /// The one that the player flies.
    pub player: bool,
    /// What whoever flies it wants in this tick.
    pub wish: Wish,

    /// The most that it reaches without a boost, in metres per second. `null` is 48 for a ship and 14 for a drone.
    #[reflect(min = 0.1, max = 1000)]
    pub top: Option<f32>,
    /// How hard it speeds up and brakes, in metres per second squared. `null` is 32 for a ship and 24 for a drone.
    #[reflect(min = 0.1, max = 1000)]
    pub pull: Option<f32>,
    /// How much faster it is with a boost.
    #[reflect(min = 1, max = 5)]
    pub boost: f32,
    /// For how many seconds it has boost. It fills again when it is not used. 0 is for ever.
    #[reflect(min = 0)]
    pub tank: f32,
    /// How many seconds of boost come back in one second. With 0 it has to be earned: `flight.refill(0.5)`.
    #[reflect(min = 0)]
    pub fill: f32,
    /// How fast the keys turn it: up and down, to the sides, and around itself, in degrees per second. The mouse is as
    /// fast as the hand.
    #[reflect(min = 0, max = 1000)]
    pub turn: [f32; 3],
    /// About how many seconds the machine is behind the aim. More makes it feel heavy.
    #[reflect(min = 0.03, max = 2)]
    pub answer: f32,
    /// How far it leans: a ship into a curve, a drone to where it flies. In degrees. `null` is 58 and 30.
    #[reflect(min = 0, max = 89)]
    pub lean: Option<f32>,

    /// Up stays up: it gets level by itself, pulls up before the ground, and `roll` is a quick roll to the side that
    /// dodges. Turned off, it can fly loops and on its back, and stays as it is. This needs the prefab `space-camera`,
    /// because a `rig` never rolls.
    pub level: bool,
    /// Of a ship. 1 flies in air: it goes where the nose points, gets faster downwards and never stands. 0 is space:
    /// it slides on for a while and can stop.
    #[reflect(min = 0, max = 1)]
    pub air: f32,
    /// Of a ship: how much of the top speed it has when nobody does anything.
    #[reflect(min = 0, max = 1)]
    pub rest: f32,

    /// The loop of the engine. `null` is the one of its kind, empty is silent.
    pub sound: Option<String>,
    /// Flames, lines in the air, dust from the ground and sparks.
    pub effects: bool,

    /// How it is at the moment, to look at.
    #[reflect(memory)]
    pub now: Now,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum FlightKind {
    /// Flies along its nose, in air or in space.
    #[default]
    Ship,
    /// Rises, goes to all sides, and brakes by itself.
    Drone,
}

impl Default for Flight {
    fn default() -> Self {
        Self {
            kind: FlightKind::Ship,
            player: false,
            wish: Wish::default(),
            top: None,
            pull: None,
            boost: 1.6,
            tank: 0.,
            fill: 0.5,
            turn: [62., 72., 150.],
            answer: 0.17,
            lean: None,
            level: true,
            air: 1.,
            rest: 0.5,
            sound: None,
            effects: true,
            now: Now::default(),
        }
    }
}

/// What somebody wants it to do. All numbers go from -1 to 1, except for `look`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Wish {
    /// Turn: `x` up, `y` to the right, `z` over to the right.
    pub turn: Vec3,
    /// Push: `x` to the right, `y` up, `z` ahead. Backwards brakes a ship.
    pub push: Vec3,
    /// Turn the aim at once by so many degrees, up and to the right, as a mouse does. With a `rig` that has a `mouse`,
    /// `Gaze` does this.
    pub look: Vec2,
    pub boost: bool,
}

/// How a [`Flight`] is at the moment. The piece writes it.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Now {
    /// Metres per second.
    pub speed: f32,
    /// How hard the engine works, from 0 to 1, and more with a boost.
    pub thrust: f32,
    /// How many seconds of boost are left, and whether it has one.
    pub tank: f32,
    pub boosting: bool,
    /// How many seconds of boost somebody has given it.
    pub push: f32,
    /// Where the player looks and the machine comes to.
    pub aim: Quat,
    /// How it turns, in degrees per second, in the world.
    pub spin: Vec3,
    /// How far the ground or water is below it, in metres, up to 30.
    pub height: Option<f32>,

    /// The same in level flight: to the left and up.
    angles: [f32; 2],
    parts: Option<Parts>,
    turn: Vec3,
    lean: f32,
    tilt: Vec2,
    /// A quick roll: which way, and how much of it is done.
    roll: f32,
    rolled: f32,
    held: bool,
    empty: bool,
    /// The velocity after the last tick here, to see what the world did to it.
    sent: Vec3,
    calm: f32,
    /// How much a hit has thrown it about, from 0 to 1.
    dazed: f32,
    rotors: f32,
    swing: f32,
    /// Of the body when the engine begins to work or stops: ahead in metres and up in degrees, how fast that changes,
    /// and what it was told last.
    jerk: Vec2,
    jerk_speed: Vec2,
    told: f32,
}

/// The entities that belong to it.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
struct Parts {
    body: Option<Entity>,
    body_at: Transform,
    /// Panels that glow, the flames in them, how large those are and how bright the panels were.
    engines: Vec<(Entity, Entity, f32, f32)>,
    tips: Vec<Entity>,
    rotors: Vec<(Entity, Quat)>,
    dust: Option<Entity>,
    specks: Option<Entity>,
    wind: Option<Entity>,
    /// Half of its width, for things below and beside it.
    half: f32,
    /// How far it reaches down.
    low: f32,
}

/// What has happened in this tick.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Event {
    /// It has hit something that takes away so many metres per second.
    Bumped { flyer: Entity, other: Option<Entity>, at: Vec3, speed: f32 },
    /// A boost has begun.
    Boosted { flyer: Entity },
    /// A quick roll has begun. 1 is to the right.
    Rolled { flyer: Entity, side: f32 },
    /// It flies through a [`FlightRing`], from either side.
    Passed { flyer: Entity, ring: Entity },
}

/// A ring to fly through. The entity looks through it, along -Z. The prefab `flight-ring` is one.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct FlightRing {
    /// Of the hole, in metres.
    #[reflect(min = 0.1)]
    pub radius: f32,
    /// How many seconds of boost it gives.
    #[reflect(min = 0)]
    pub boost: f32,
}

impl Default for FlightRing {
    fn default() -> Self {
        Self { radius: 7., boost: 0. }
    }
}

/// The camera for a [`Flight`]. Beside a `rig` of the kind `behind` it shows more at speed, as in the prefab
/// `flight-camera`. Without a `rig` it follows `target` by itself and rolls with it, as in the prefab `space-camera`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct FlightCamera {
    /// Without a `rig`: whom it follows, and how far behind and above.
    pub target: Option<Entity>,
    #[reflect(min = 0)]
    pub distance: f32,
    pub height: f32,
    /// How much of the picture is left at the top speed, and with a boost. Less than 1 shows more.
    #[reflect(min = 0.3, max = 2)]
    pub wide: [f32; 2],
    #[reflect(memory)]
    pub zoom: f32,
    #[reflect(memory)]
    pub fov: f32,
    /// The speed that it has got used to, and how near something behind the ship lets it be.
    #[reflect(memory)]
    pub pace: Vec3,
    #[reflect(memory)]
    pub room: f32,
}

impl Default for FlightCamera {
    fn default() -> Self {
        Self {
            target: None,
            distance: 11.,
            height: 2.6,
            wide: [0.88, 0.74],
            zoom: 1.,
            fov: 0.,
            pace: Vec3::ZERO,
            room: 1.,
        }
    }
}

/// Adds the keys for flying. What the game has under one of these names already stays.
pub fn keys(keys: &mut Bindings) {
    keys.group("Flying");
    let mut axis = |name: &str, sources: &[&str], label: &str| {
        if keys.axes().contains_key(name) {
            return;
        }
        match *sources {
            [a] => keys.axis(name, [a]),
            [a, b] => keys.axis(name, [a, b]),
            [a, b, c, ..] => keys.axis(name, [a, b, c]),
            [] => return,
        };
        keys.label(name, label);
    };
    axis("steer", &["a/d", "left/right", "pad left x"], "Steer left/Steer right");
    axis("climb", &["down/up", "pad left y"], "Nose down/Nose up");
    axis("throttle", &["s/w", "pad left trigger/pad right trigger"], "Slower/Faster");
    axis("roll", &["q/e", "pad left shoulder/pad right shoulder"], "Roll or turn left/Roll or turn right");
    axis("right", &["a/d", "left/right", "pad left x"], "Left/Right");
    axis("ahead", &["s/w", "down/up", "pad left y"], "Back/Ahead");
    axis("rise", &["ctrl/space", "pad left trigger/pad right trigger"], "Sink/Rise");
    if !keys.actions().contains_key("boost") {
        keys.action("boost", ["shift", "pad south"]).label("boost", "Boost");
    }
}

/// Degrees for one point of the mouse, and per second for a stick, as a `rig` has them.
const MOUSE: f32 = 0.07;
const STICK: f32 = 110.;

impl Wish {
    /// What the player wants now. `None` if nothing flies with `player = true`. Without a `rig` every motion of the mouse
    /// counts, so do not ask while a menu is open.
    pub fn read(world: &World, input: &Controls) -> Option<Self> {
        let (entity, flight) = world.all::<Flight>().find(|(_, flight)| flight.player)?;
        let (turn, push) = match flight.kind {
            FlightKind::Ship => (
                Vec3::new(input.axis("climb"), input.axis("steer"), input.axis("roll")),
                Vec3::new(0., 0., input.axis("throttle")),
            ),
            FlightKind::Drone => {
                let way = input.vector("right", "ahead");
                (Vec3::new(0., input.axis("roll"), 0.), Vec3::new(way.x, input.axis("rise"), way.y))
            }
        };
        let mut look = Vec2::ZERO;
        if rig(world, entity).is_none() {
            look = Vec2::new(-input.motion().y, input.motion().x) * f64::from(MOUSE);
            // The first half of the way is for small corrections.
            let soft = |v: f32| v * v.abs() * STICK * Tick::DT as f32;
            look += Vec2::new(soft(input.axis("pad right y")), soft(input.axis("pad right x")));
        }
        Some(Self { turn, push, look, boost: input.held("boost") })
    }
    /// Tell it to everything that the player flies.
    pub fn give(&self, world: &mut World) {
        world.each::<&mut Flight>(|_, flight| {
            if flight.player {
                flight.wish = *self;
            }
        });
    }
}

impl Flight {
    pub fn top(&self) -> f32 {
        self.top.unwrap_or(match self.kind {
            FlightKind::Ship => 48.,
            FlightKind::Drone => 14.,
        })
    }
    fn pull(&self) -> f32 {
        self.pull.unwrap_or(match self.kind {
            FlightKind::Ship => 32.,
            FlightKind::Drone => 24.,
        })
    }
    fn lean(&self) -> f32 {
        self.lean.unwrap_or(match self.kind {
            FlightKind::Ship => 58.,
            FlightKind::Drone => 30.,
        })
    }
    /// For a display.
    pub fn kmh(&self) -> f32 {
        self.now.speed * 3.6
    }
    /// How full the tank for the boost is, from 0 to 1.
    pub fn fuel(&self) -> f32 {
        if self.tank > 0. { (self.now.tank / self.tank).clamp(0., 1.) } else { 1. }
    }
    /// Push it for some seconds, as a ring does.
    pub fn push(&mut self, seconds: f32) {
        self.now.push = self.now.push.max(seconds);
    }
    /// Give it some seconds of boost to use when it wants.
    pub fn refill(&mut self, seconds: f32) {
        self.now.tank = (self.now.tank + seconds).clamp(0., self.tank);
    }
    /// Which way it goes to: from the ship ahead through the middle of the picture. For a shot or a mark.
    pub fn ahead(&self) -> Vec3 {
        self.now.aim * Vec3::FORWARD
    }

    /// What it takes to get from its place to another one. A ship flies through, a drone stops there. The computer flies
    /// with it: `flight.wish = flight.toward(place, goal)`.
    pub fn toward(&self, place: &Transform, goal: Vec3) -> Wish {
        let way = goal - place.position;
        match self.kind {
            FlightKind::Ship => {
                let own = place.rotation.inverse() * way;
                // Seen from the aim, so that it does not turn on while the ship comes after.
                let seen = if self.level { self.now.aim.inverse() * way } else { own };
                let side = real::atan2f(seen.x, -seen.z).to_degrees();
                let flat = real::sqrt(seen.x() * seen.x() + seen.z() * seen.z());
                let up = real::atan2(seen.y(), flat).to_degrees() as f32;
                let soft = |angle: f32| (angle / 14.).clamp(-1., 1.);
                // A goal inside of its narrowest curve it would circle for ever. It flies on until there is room.
                let circle = 1.35 * f64::from(self.now.speed / self.turn[0].min(self.turn[1]).to_radians().max(0.1));
                let (ahead, aside) = (-own.z(), Vec2::new(own.x, own.y).length());
                if (aside - circle) * (aside - circle) + ahead * ahead < circle * circle {
                    return Wish { push: Vec3::new(0., 0., -0.5), ..Wish::default() };
                }
                // Slower where it has to turn far.
                let far = own.normalized().dot(Vec3::FORWARD) as f32;
                let push = ((far - 0.55) / 0.3).clamp(-1., 1.);
                Wish { turn: Vec3::new(soft(up), soft(side), 0.), push: Vec3::new(0., 0., push), ..Wish::default() }
            }
            FlightKind::Drone => {
                let own = turned(self.now.angles[0], 0.).inverse() * way;
                let side =
                    if way.x * way.x + way.z * way.z > 4. { real::atan2f(own.x, -own.z).to_degrees() } else { 0. };
                // So that it can brake until it is there.
                let far = f64::from(self.top() * self.top() / self.pull()).max(1.);
                let push = Vec3::new(own.x, own.y * 1.5, -own.z) * (1. / far);
                Wish {
                    turn: Vec3::new(0., (side / 25.).clamp(-1., 1.), 0.),
                    push: push.limit_length(1.),
                    ..Wish::default()
                }
            }
        }
    }
}

/// Once in each `step`, before `step.physics`: everything flies as it was told.
pub fn step<C>(world: &mut World, step: &mut Step<C>, physics: &Physics) -> Vec<Event> {
    let mut events = Vec::new();
    if step.is_frozen(world) {
        return events;
    }
    let rings: Vec<(Entity, Transform3D, FlightRing)> =
        world.all::<FlightRing>().map(|(entity, ring)| (entity, world.global(entity), ring.clone())).collect();
    let all: Vec<Entity> = world.all::<Flight>().map(|(entity, _)| entity).collect();
    for entity in all {
        let Some(mut flight) = world.get_mut::<Flight>(entity).map(std::mem::take) else { continue };
        fly(world, step, physics, entity, &mut flight, &mut events);
        let from = world.get::<Transform>(entity).map_or(Vec3::ZERO, |place| place.position);
        let to = from + flight.now.sent * step.seconds;
        for (ring, place, FlightRing { radius, boost }) in &rings {
            let own = place.affine_inverse();
            let (from, to) = (own * from, own * to);
            // On the other side of its plane after this tick, and in the hole on the way.
            let crosses = (from.z > 0.) != (to.z > 0.);
            let at = from.lerp(to, f64::from(from.z) / f64::from(from.z - to.z).abs().max(1e-6));
            if crosses && Vec2::new(at.x, at.y).length() < f64::from(*radius) {
                flight.push(*boost);
                events.push(Event::Passed { flyer: entity, ring: *ring });
            }
        }
        world.insert(entity, flight);
    }
    film(world, physics, step.seconds as f32);
    events
}

/// Put it somewhere else, where it flies on along its nose with so many metres per second. The camera with a `rig` looks
/// there too. Say `step.cut(entity)` as well, so that nobody sees it fly there.
pub fn put(world: &mut World, entity: Entity, place: Transform, speed: f32) {
    let velocity = place.forward() * f64::from(speed);
    let [left, up] = angles(place.rotation);
    let Some(flight) = world.get_mut::<Flight>(entity) else { return };
    let player = flight.player;
    let now = &mut flight.now;
    (now.aim, now.angles, now.turn, now.spin) = (place.rotation, [left, up], Vec3::ZERO, Vec3::ZERO);
    (now.sent, now.speed, now.dazed, now.lean, now.roll) = (velocity, speed, 0., 0., 0.);
    if let Some(body) = world.get_mut::<Body>(entity) {
        (body.velocity, body.spin) = (velocity, Vec3::ZERO);
    }
    world.insert(entity, place);
    if let Some(rig) = player.then(|| rig(world, entity)).flatten().and_then(|camera| world.get_mut::<Rig>(camera)) {
        (rig.yaw, rig.pitch) = (Some(left), Some(up));
    }
}

const RADIANS: f64 = std::f64::consts::PI / 180.;

/// The rotation of somebody who looks so many degrees to the left and up.
fn turned(left: f32, up: f32) -> Quat {
    let left = Quat::from_axis_angle(Vec3::UP, f64::from(left) * RADIANS);
    left * Quat::from_axis_angle(Vec3::RIGHT, f64::from(up) * RADIANS)
}
/// The other way around.
fn angles(aim: Quat) -> [f32; 2] {
    let nose = aim * Vec3::FORWARD;
    [real::atan2f(-nose.x, -nose.z).to_degrees(), real::asinf(nose.y.clamp(-1., 1.)).to_degrees()]
}
/// The turn from one rotation to another as an axis with a length in degrees, the short way.
fn between(from: Quat, to: Quat) -> Vec3 {
    let turn = to * from.inverse();
    let turn = if turn.w < 0. { -turn } else { turn };
    let axis = Vec3::new(turn.x, turn.y, turn.z);
    let length = axis.length();
    if length < 1e-6 {
        axis * (2. / RADIANS)
    } else {
        axis * (2. * real::atan2(length, turn.w.into()) / RADIANS / length)
    }
}
/// How much of the way a value goes in one tick, when it needs about `lag` seconds.
fn share(seconds: f32, lag: f32) -> f32 {
    1. - real::expf(-seconds / lag.max(0.001))
}

/// The camera with a `rig` that follows somebody and is turned by the player.
fn rig(world: &World, target: Entity) -> Option<Entity> {
    let mut all = world.all::<Rig>().filter(|(_, rig)| rig.target == Some(target) && rig.kind == RigKind::Behind);
    all.next().map(|(entity, _)| entity)
}

fn fly<C>(
    world: &mut World,
    step: &mut Step<C>,
    physics: &Physics,
    entity: Entity,
    flight: &mut Flight,
    events: &mut Vec<Event>,
) {
    let seconds = step.seconds as f32;
    let (Some(place), Some(body)) = (world.get::<Transform>(entity).copied(), world.get::<Body>(entity).cloned())
    else {
        return;
    };
    let parts = match flight.now.parts.take() {
        Some(parts) => parts,
        None => begin(world, entity, flight, &place),
    };
    let mut velocity = body.velocity;
    feel_bumps(world, step, physics, (entity, &place, velocity), flight, events);
    let below = Filter::all().without(entity);
    let below = physics.ray(place.position, Vec3::DOWN, 30., &below).filter(|hit| hit.distance > 0.);
    let water = step.water(world, place.position).map(|water| water.height as f32);
    let below = below.map(|hit| hit.point.y).into_iter().chain(water).max_by(f32::total_cmp);
    let below = below.filter(|below| place.position.y - below < 30.);
    flight.now.height = below.map(|below| place.position.y - below);

    let wish = Wish { turn: flight.wish.turn.clampf(-1., 1.), push: flight.wish.push.clampf(-1., 1.), ..flight.wish };
    fill_tank(step, entity, flight, wish, events);
    let camera = flight.player.then(|| rig(world, entity)).flatten();
    aim(world, camera, flight, wish, parts.low + 0.4, seconds);

    let push = match flight.kind {
        FlightKind::Ship => {
            roll(step, (entity, &place), flight, wish, events);
            sail(flight, &place, wish, velocity, seconds)
        }
        FlightKind::Drone => hover(flight, wish, velocity, seconds),
    };
    velocity += push * step.seconds;
    if let Some(water) = water {
        // It slides over water and does not dive.
        let deep = water + parts.low + 0.4 - place.position.y;
        if deep > 0. {
            velocity.y = velocity.y.max((deep * 6.).min(12.));
        }
    }
    let goal = attitude(flight, wish, push, seconds);

    // A spring that arrives without swinging over. A hit takes its strength for a moment.
    let hold = 2. / flight.answer * (1. - 0.8 * flight.now.dazed);
    let missing = between(place.rotation, goal);
    let missing = missing.limit_length(90.);
    let hold = f64::from(hold);
    flight.now.spin += (missing * (hold * hold) - flight.now.spin * (2. * hold)) * step.seconds;
    flight.now.dazed = move_toward(flight.now.dazed, 0., seconds / 0.6);

    if let Some(body) = world.get_mut::<Body>(entity) {
        (body.velocity, body.spin) = (velocity, flight.now.spin);
    }
    flight.now.speed = velocity.length() as f32;
    flight.now.sent = velocity;
    show(world, step, (entity, &place), flight, &parts, below);
    flight.now.parts = Some(parts);
}

fn fill_tank<C>(step: &mut Step<C>, entity: Entity, flight: &mut Flight, wish: Wish, events: &mut Vec<Event>) {
    let seconds = step.seconds as f32;
    let tank = flight.tank;
    if !wish.boost {
        flight.now.empty = false;
    }
    let was = flight.now.boosting;
    let now = &mut flight.now;
    let own = wish.boost && !now.empty && (tank == 0. || now.tank > 0.);
    now.boosting = own || now.push > 0.;
    now.push = (now.push - seconds).max(0.);
    if now.boosting && !was {
        events.push(Event::Boosted { flyer: entity });
    }
    if tank > 0. {
        let rate = if own { -1. } else { flight.fill };
        now.tank = (now.tank + rate * seconds).clamp(0., tank);
        // One that is empty has to be let go first.
        now.empty |= own && now.tank == 0.;
    }
}

/// Turn the aim. A `rig` that the player turns has it already, and gets what the keys add.
fn aim(world: &mut World, camera: Option<Entity>, flight: &mut Flight, wish: Wish, low: f32, seconds: f32) {
    let now = &mut flight.now;
    now.turn = now.turn.lerp(wish.turn, share(seconds, 0.09).into());
    let [up, right, over] = flight.turn;
    let up = now.turn.x * up * seconds + wish.look.x;
    let right = now.turn.y * right * seconds + wish.look.y;
    let level = flight.level || camera.is_some() || flight.kind == FlightKind::Drone;
    if !level {
        let own =
            turned(-right, up) * Quat::from_axis_angle(Vec3::FORWARD, f64::from(now.turn.z * over * seconds) * RADIANS);
        now.aim = (now.aim * own).normalized();
        now.angles = angles(now.aim);
        return;
    }
    let held = camera.and_then(|camera| world.get::<Rig>(camera)).map(|rig| [rig.yaw, rig.pitch]);
    if let Some([Some(left), Some(up)]) = held {
        now.angles = [left, up];
    }
    let steep = if flight.kind == FlightKind::Drone { 89. } else { 80. };
    let [left, was] = now.angles;
    let mut high = (was + up).clamp(-steep, steep);
    if flight.kind == FlightKind::Ship && flight.air > 0. {
        // Near the ground it pulls up by itself and goes along it, instead of standing there on its nose.
        let lowest = now.height.map_or(-steep, |height| ((low - height) * 3.).clamp(-steep, 10.));
        if high < lowest {
            high = (high.max(was) + 90. * seconds).min(lowest);
            now.turn.x = now.turn.x.max(0.);
        }
    }
    now.angles = [wrapf(left - right, -180., 180.), high];
    if let Some(rig) = camera.and_then(|camera| world.get_mut::<Rig>(camera)) {
        (rig.yaw, rig.pitch) = (Some(now.angles[0]), Some(now.angles[1]));
    }
    now.aim = turned(now.angles[0], now.angles[1]);
}

/// With `level` the keys that roll do it once around, with a jump to the side.
fn roll<C>(
    step: &mut Step<C>,
    (entity, place): (Entity, &Transform),
    flight: &mut Flight,
    wish: Wish,
    events: &mut Vec<Event>,
) {
    const LASTS: f32 = 0.6;
    let now = &mut flight.now;
    let wants = flight.level && wish.turn.z.abs() > 0.5;
    if wants && !now.held && now.roll == 0. {
        (now.roll, now.rolled) = (wish.turn.z.signum(), 0.);
        events.push(Event::Rolled { flyer: entity, side: now.roll });
        let sound = step.sound("whoosh", place.position);
        (sound.pitch, sound.volume) = (1.25, 0.6);
    }
    now.held = wants;
    if now.roll != 0. {
        now.rolled += step.seconds as f32 / LASTS;
        if now.rolled >= 1. {
            (now.roll, now.rolled) = (0., 0.);
        }
    }
}

/// How a ship is pushed, in metres per second squared.
fn sail(flight: &mut Flight, place: &Transform, wish: Wish, velocity: Vec3, seconds: f32) -> Vec3 {
    let (top, pull, air) = (flight.top(), flight.pull(), flight.air);
    let nose = place.forward();
    let along = velocity.dot(nose) as f32;
    let least = 0.3 * air;
    let gas = wish.push.z;
    let share_of_top = match () {
        () if flight.now.boosting => flight.boost,
        () if gas >= 0. => lerp(flight.rest.max(least), 1., gas),
        () => lerp(flight.rest.max(least), least, -gas),
    };
    let want = top * share_of_top;
    let strength = if flight.now.boosting { 2.2 } else { 1. };
    let work = ((want - along) * 1.6).clamp(-pull * 1.1, pull * strength);
    let thrust = if flight.now.boosting { 1.4 } else { (want / top * 0.7 + (work / pull).max(0.) * 0.3).min(1.) };
    flight.now.thrust += (thrust - flight.now.thrust) * share(seconds, 0.08);
    // Down it gets faster, up slower.
    let work = work - 9.8 * 1.1 * air * nose.y;

    // What it flies to the side goes away: soon in air, late in space.
    let across = velocity - nose * f64::from(along);
    let mut aside = (place.right() * wish.push.x() + place.up() * wish.push.y()) * f64::from(top * 0.35);
    if flight.now.roll != 0. {
        // Seen from the aim, because the ship itself turns over.
        let right = flight.now.aim * Vec3::RIGHT;
        aside += right * f64::from(flight.now.roll * 19.);
    }
    let grip = if flight.now.roll != 0. { 0.1 } else { lerp(0.75, 0.2, air) };
    nose * f64::from(work) + (aside - across) * f64::from(share(seconds, grip) / seconds)
}

/// How a drone is pushed: to the speed that it shall have.
fn hover(flight: &mut Flight, wish: Wish, velocity: Vec3, seconds: f32) -> Vec3 {
    let boost = if flight.now.boosting { flight.boost } else { 1. };
    let (top, pull) = (flight.top() * boost, flight.pull());
    let heading = turned(flight.now.angles[0], 0.);
    let flat = Vec2::new(wish.push.x, wish.push.z).limit_length(1.);
    let want =
        heading * Vec3::new(flat.x, 0., -flat.y) * f64::from(top) + Vec3::UP * f64::from(wish.push.y * top * 0.6);
    let missing = (want - velocity) * (1. / 0.22);
    let push = missing.limit_length((pull * boost).into());
    let work = (0.45 + 0.4 * (push.length() as f32 / pull) + 0.25 * wish.push.y).clamp(0.15, 1.);
    flight.now.thrust += (work * boost - flight.now.thrust) * share(seconds, 0.07);
    push
}

/// How it shall stand in the air.
fn attitude(flight: &mut Flight, wish: Wish, push: Vec3, seconds: f32) -> Quat {
    let most = flight.lean();
    let now = &mut flight.now;
    match flight.kind {
        FlightKind::Ship => {
            // The nose goes ahead of the aim, or it would point out of the curve.
            let [up, right, _] = flight.turn;
            let lead = flight.answer * 1.7;
            let ahead = turned(-now.turn.y * right * lead, now.turn.x * up * lead);
            let goal = now.aim * ahead;
            // How far the nose has to go to the side says how far it leans. The last tick is good enough.
            let turns = (now.aim.inverse() * now.spin).y;
            let lean = (-turns / 75.).clamp(-1., 1.) * 0.75 + now.turn.y * 0.45;
            let much = if flight.level { 1. } else { 0.45 };
            now.lean += (lean.clamp(-1., 1.) * most * much - now.lean) * share(seconds, 0.13);
            goal * Quat::from_axis_angle(Vec3::FORWARD, f64::from(now.lean) * RADIANS)
        }
        FlightKind::Drone => {
            // It tilts to where it is pushed, and a little to where it flies.
            let heading = turned(now.angles[0], 0.);
            let own = heading.inverse() * push;
            let flat = Vec2::new(wish.push.x, wish.push.z).limit_length(1.);
            let tilt = Vec2::new(own.x, -own.z) * 0.055 + flat * 0.5;
            now.tilt = now.tilt.lerp(tilt.limit_length(1.2), share(seconds, 0.05).into());
            let tilt = now.tilt * f64::from(most);
            let ahead = Quat::from_axis_angle(Vec3::RIGHT, -tilt.y() * RADIANS);
            heading * ahead * Quat::from_axis_angle(Vec3::FORWARD, tilt.x() * RADIANS)
        }
    }
}

fn feel_bumps<C>(
    world: &mut World,
    step: &mut Step<C>,
    physics: &Physics,
    (entity, place, velocity): (Entity, &Transform, Vec3),
    flight: &mut Flight,
    events: &mut Vec<Event>,
) {
    let now = &mut flight.now;
    now.calm += step.seconds as f32;
    let change = velocity - now.sent;
    let speed = change.length() as f32;
    if speed < 2.5 || now.calm < 0.3 || now.sent == Vec3::ZERO {
        return;
    }
    now.calm = 0.;
    let touching = physics.touching(entity);
    let touch = touching.iter().max_by(|a, b| a.impulse.total_cmp(&b.impulse));
    let at = touch.map_or(place.position, |touch| touch.point);
    events.push(Event::Bumped { flyer: entity, other: touch.map(|touch| touch.b), at, speed });
    let hard = (speed / 22.).min(1.);
    now.dazed = now.dazed.max(hard);
    // It turns away from where it was hit.
    let arm = (at - place.position).limit_length(1.);
    now.spin += arm.cross(change) * f64::from(9. / flight.answer.max(0.1) * 0.17);
    now.spin = now.spin.limit_length(420.);
    let sound = step.sound("thud", at);
    (sound.volume, sound.pitch) = (0.35 + 0.6 * hard, 1.2 - 0.35 * hard);
    if flight.effects && speed > 4. {
        step.effect(world, "flight/sparks", at);
    }
    if flight.player {
        step.shake(world, 0.25 + 0.45 * hard, at);
        step.rumble(0.4 + 0.6 * hard, 0.22);
    }
}

/// Flames, lines, dust, rotors and sounds.
fn show<C>(
    world: &mut World,
    step: &mut Step<C>,
    (entity, place): (Entity, &Transform),
    flight: &mut Flight,
    parts: &Parts,
    ground: Option<f32>,
) {
    let seconds = step.seconds as f32;
    let drone = flight.kind == FlightKind::Drone;
    let top = flight.top();
    let now = &mut flight.now;
    let fast = now.speed / top;

    // One that stands in the air is never quite still.
    now.swing = (now.swing + seconds) % 1000.;
    let calm = (1. - fast * 1.6).clamp(0., 1.);
    let swing = real::sin(f64::from(now.swing) * 2.3) * f64::from(calm);
    let slow = real::sin(f64::from(now.swing) * 1.37) * f64::from(calm);
    // It is seen at once that the engine works, before the speed has grown.
    let told = if now.boosting { 1.8 } else { flight.wish.push.z };
    if !drone {
        now.jerk_speed += Vec2::new(1.1, 34.) * f64::from(told - now.told);
    }
    now.told = told;
    now.jerk_speed += (now.jerk * -200. - now.jerk_speed * 15.) * step.seconds;
    now.jerk += now.jerk_speed * step.seconds;
    if let Some(body) = parts.body.and_then(|body| world.get_mut::<Transform>(body)) {
        let eased = now.rolled * now.rolled * (3. - 2. * now.rolled);
        let over = f64::from(now.roll * eased * 360.) + slow * 1.6;
        let size = f64::from(parts.half) * 0.035;
        body.position = parts.body_at.position + Vec3::UP * (swing * size) + Vec3::FORWARD * now.jerk.x();
        let nose = Quat::from_axis_angle(Vec3::RIGHT, now.jerk.y() * RADIANS);
        body.rotation = nose * Quat::from_axis_angle(Vec3::FORWARD, over * RADIANS) * parts.body_at.rotation;
    }
    now.rotors = (now.rotors + (22. + 16. * now.thrust) * 60. * seconds) % 360.;
    for (i, (rotor, rest)) in parts.rotors.iter().enumerate() {
        let way = if i % 3 == 0 { 1. } else { -1. };
        if let Some(rotor) = world.get_mut::<Transform>(*rotor) {
            rotor.rotation = *rest * Quat::from_axis_angle(Vec3::UP, f64::from(now.rotors * way) * RADIANS);
        }
    }

    let loud = if flight.player { 1. } else { 0.8 };
    let file = sound(flight);
    let now = &flight.now;
    if let Some(sound) = world.get_mut::<SoundSource>(entity).filter(|sound| sound.file == file) {
        if drone {
            (sound.pitch, sound.volume) = (0.78 + 0.42 * now.thrust, (0.22 + 0.22 * now.thrust) * loud);
        } else {
            (sound.pitch, sound.volume) = (0.62 + 0.5 * now.thrust, (0.16 + 0.4 * now.thrust) * loud);
        }
    }
    if let Some(sound) = parts.wind.and_then(|wind| world.get_mut::<SoundSource>(wind)) {
        (sound.volume, sound.pitch) = ((fast * fast * 0.35).min(0.6), 0.8 + 0.5 * fast.min(1.8));
        sound.on = sound.volume > 0.01;
    }
    if !flight.effects {
        return;
    }

    for (panel, flame, size, energy) in &parts.engines {
        if let Some(material) = world.get_mut::<Material>(*panel) {
            material.energy = energy * (0.35 + 0.95 * now.thrust);
        }
        if let Some(emitter) = world.get_mut::<Emitter>(*flame) {
            let on = now.thrust > 0.05;
            if emitter.on != on {
                emitter.on = on;
            }
            emitter.scale = size * (0.45 + 0.75 * now.thrust);
        }
    }
    let turns = now.spin.length() as f32;
    let lines = fast > 0.45 && (now.boosting || turns > 45. || fast > 1.1);
    for tip in &parts.tips {
        let Some(emitter) = world.get_mut::<Emitter>(*tip).filter(|emitter| emitter.on != lines) else { continue };
        emitter.on = lines;
    }
    if let Some(specks) = parts.specks {
        let on = now.speed > 12.;
        let ahead = place.rotation.inverse() * (now.sent * 0.9);
        world.get_mut::<Transform>(specks).into_iter().for_each(|place| place.position = ahead);
        let emitter = world.get_mut::<Emitter>(specks).filter(|emitter| emitter.on != on);
        emitter.into_iter().for_each(|emitter| emitter.on = on);
    }
    if let Some(dust) = parts.dust {
        // Air that is blown down, or that comes after a fast ship.
        let reach = if drone { 4. } else { 9. };
        let near = ground.filter(|ground| place.position.y - ground < reach && (drone || now.speed > 10.));
        if let Some(ground) = near {
            let level = place.rotation.inverse();
            let at = level * (Vec3::UP * f64::from(ground + 0.1 - place.position.y));
            world.insert(dust, Transform { position: at, rotation: level, ..Transform::default() });
        }
        let near = near.is_some();
        let emitter = world.get_mut::<Emitter>(dust).filter(|emitter| emitter.on != near);
        emitter.into_iter().for_each(|emitter| emitter.on = near);
    }
}

fn sound(flight: &Flight) -> String {
    flight.sound.clone().unwrap_or_else(|| {
        let file = match flight.kind {
            FlightKind::Ship => "sounds/flight/jet.ogg",
            FlightKind::Drone => "sounds/flight/drone.ogg",
        };
        file.into()
    })
}

/// Find the parts, and give it what it lacks.
fn begin(world: &mut World, entity: Entity, flight: &mut Flight, place: &Transform) -> Parts {
    let mut parts = Parts { half: 1., ..Parts::default() };
    if let Some(body) = world.get_mut::<Body>(entity) {
        // The prefabs stand still without this code.
        (body.kind, body.can_sleep, body.gravity_scale) = (BodyKind::Dynamic, false, 0.);
        body.spin_damping = 0.;
    }
    if let Some(collider) = world.get::<Collider>(entity) {
        (parts.half, parts.low) = match &collider.shape {
            Shape::Box { size } => (size.x * 0.5, size.y * 0.5),
            Shape::Hull { points } => points
                .iter()
                .fold((0.1, 0.), |(half, low): (f32, f32), point| (half.max(point.x.abs()), low.max(-point.y))),
            _ => (1., 0.5),
        };
    }
    flight.now.aim = place.rotation;
    flight.now.angles = angles(place.rotation);
    flight.now.tank = flight.tank;

    let mut below = world.children(entity).to_vec();
    let mut next = 0;
    while let Some(part) = below.get(next).copied() {
        next += 1;
        below.extend(world.children(part).iter().copied());
        let Some(name) = world.name(part).and_then(|name| name.rsplit('.').next()).map(String::from) else { continue };
        if name == "body" {
            if !world.has::<Transform>(part) {
                world.insert(part, Transform::default());
            }
            parts.body = Some(part);
            parts.body_at = world.get::<Transform>(part).copied().unwrap_or_default();
        } else if name.starts_with("rotor") {
            let rest = world.get::<Transform>(part).map_or(Quat::IDENTITY, |place| place.rotation);
            parts.rotors.push((part, rest));
        } else if name.starts_with("tip") && flight.effects {
            if !world.has::<Emitter>(part) {
                world.insert(part, Emitter { effect: "flight/line".into(), on: false, ..Emitter::default() });
            }
            parts.tips.push(part);
        } else if name.starts_with("engine") && flight.effects {
            let size = match world.get::<Mesh>(part) {
                Some(Mesh::Box { size } | Mesh::RoundedBox { size, .. }) => size.x.min(size.y) * 1.1,
                Some(Mesh::Ball { radius } | Mesh::Cylinder { radius, .. }) => radius * 2.,
                _ => 0.5,
            };
            let (tint, energy) = match world.get::<Material>(part) {
                Some(material) if material.emission != Color::BLACK => (material.emission, material.energy),
                _ => (Color::hex(0x7fd0ffff), 1.),
            };
            let flame = Emitter { effect: "flight/jet".into(), tint, scale: size, on: false, ..Emitter::default() };
            if let Some(flame) = child(world, part, Transform::default(), flame) {
                parts.engines.push((part, flame, size, energy));
            }
        }
    }
    if flight.effects {
        let emitter = |effect: &str| Emitter { effect: effect.into(), on: false, ..Emitter::default() };
        let effect = if flight.kind == FlightKind::Drone { "flight/wash" } else { "flight/wake" };
        parts.dust = child(world, entity, Transform::default(), emitter(effect));
        if flight.player && flight.kind == FlightKind::Ship {
            parts.specks = child(world, entity, Transform::default(), emitter("flight/specks"));
        }
    }
    let file = sound(flight);
    if !file.is_empty() {
        if !world.has::<SoundSource>(entity) {
            world.insert(entity, SoundSource { volume: 0.2, ..SoundSource::new(file) });
        }
        if flight.player && flight.air > 0. {
            parts.wind =
                child(world, entity, Transform::default(), SoundSource { volume: 0., ..SoundSource::new("wind") });
        }
    }
    parts
}

fn child(world: &mut World, of: Entity, place: Transform, what: impl Component) -> Option<Entity> {
    let child = world.spawn_unnamed();
    world.insert(child, place);
    world.insert(child, what);
    world.attach(child, Some(of)).ok()?;
    Some(child)
}

/// Move the cameras.
fn film(world: &mut World, physics: &Physics, seconds: f32) {
    let all: Vec<Entity> = world.all::<FlightCamera>().map(|(entity, _)| entity).collect();
    for entity in all {
        let Some(mut own) = world.get::<FlightCamera>(entity).cloned() else { continue };
        let rig = world.get::<Rig>(entity);
        let Some(target) = rig.map_or(own.target, |rig| rig.target) else { continue };
        let (Some(flight), Some(place)) = (world.get::<Flight>(target), world.get::<Transform>(target)) else {
            continue;
        };
        let fast = (flight.now.speed / flight.top()).min(1.);
        let wide = if flight.now.boosting { own.wide[1] } else { lerp(1., own.wide[0], fast * fast) };
        own.zoom += (wide - own.zoom) * share(seconds, 0.22);
        let (aim, velocity) = (flight.now.aim, flight.now.sent);
        if world.has::<Rig>(entity) {
            world.get_mut::<Rig>(entity).into_iter().for_each(|rig| rig.zoom = own.zoom);
            world.insert(entity, own);
            continue;
        }
        // Where the ship will be after this tick, or the camera would tremble against it.
        let middle = place.position + velocity * f64::from(seconds);
        if own.fov == 0. {
            own.fov = world.get::<Camera>(entity).map_or(60., |camera| camera.fov);
            own.pace = velocity;
        }
        // It stays behind a little when the ship speeds up.
        own.pace = own.pace.lerp(velocity, share(seconds, 0.3).into());
        let behind = (velocity - own.pace) * 0.1;
        let up = aim * Vec3::UP;
        let pivot = middle + up * f64::from(own.height) - behind.limit_length((own.distance * 0.5).into());
        let back = aim * Vec3::BACK * f64::from(own.distance);
        let filter = Filter::all().without(target);
        let hit = physics.cast(&Shape::Ball { radius: 0.4 }, &Transform::at(pivot), back, &filter);
        let room = hit.map_or(1., |hit| (hit.distance / own.distance).clamp(0.15, 1.));
        own.room = if room < own.room { room } else { own.room + (room - own.room) * share(seconds, 0.3) };
        let eye = Transform { position: pivot + back * f64::from(own.room), rotation: aim, ..Transform::default() };
        if let Some(camera) = world.get_mut::<Camera>(entity) {
            camera.fov = (own.fov / own.zoom).min(150.);
        }
        world.insert(entity, eye);
        world.insert(entity, own);
    }
}

pub fn types(types: &mut Types) {
    types.add::<Flight>().add::<FlightCamera>().add::<FlightRing>();
}
