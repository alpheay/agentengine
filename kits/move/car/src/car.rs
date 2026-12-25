//! An arcade car. Four rays carry it, and the rest is made so that it is fun to drive at once: it holds the road, and
//! drifts when it is told to.
use agentengine_game::Surface;
use agentengine_game::land::{Decal, Terrain};
use agentengine_game::math::scalar::single::{lerp, move_toward, remap, wrapf};
use agentengine_game::math::{Basis, real};
use agentengine_game::physics::{BodyKind, Filter, Shape};
use agentengine_game::prelude::*;
use std::collections::BTreeMap;

/// A car with four wheels, for the player, a driver of the computer or a script. It takes an entity with a `body` and a
/// `collider`, and turns the parts that are called `wheel-front-left`, `wheel-front-right`, `wheel-back-left`,
/// `wheel-back-right` and `body`, if there are any. Its place is on the ground between the wheels.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Car {
    /// The one that the player drives.
    pub player: bool,
    /// What whoever drives it wants in this tick.
    pub wish: Wish,

    /// The most that it reaches by itself on a good road, in metres per second. 30 are 108 km/h.
    #[reflect(min = 1, max = 100)]
    pub top: f32,
    /// How hard it starts, in metres per second squared. It becomes less until the top speed.
    #[reflect(min = 0.1, max = 100)]
    pub pull: f32,
    #[reflect(min = 0.1, max = 100)]
    pub brake: f32,
    /// The top speed backwards.
    #[reflect(min = 0, max = 50)]
    pub reverse: f32,
    /// How fast it stops when nobody does anything.
    #[reflect(min = 0, max = 50)]
    pub coast: f32,

    /// The radius of the smallest circle that it drives, in metres.
    #[reflect(min = 1, max = 50)]
    pub circle: f32,
    /// How hard the tyres hold it in a curve, in metres per second squared. With more it takes every curve faster.
    #[reflect(min = 1, max = 100)]
    pub grip: f32,
    /// Seconds until the wheels are turned all the way.
    #[reflect(min = 0.01, max = 1)]
    pub steering: f32,

    /// With steering the handbrake starts a drift. Without this it only brakes.
    pub drifts: bool,
    /// How far the car stands across its way in a drift, in degrees, steered out of the curve and into it.
    #[reflect(min = 0, max = 80)]
    pub drift_angle: [f32; 2],
    /// How long a drift takes to be worth something, in seconds, three times better. The sparks show it.
    pub drift_levels: [f32; 3],
    /// How many seconds of boost come after it.
    pub boosts: [f32; 3],
    /// How much faster than `top` it is with a boost.
    #[reflect(min = 1, max = 3)]
    pub boost: f32,
    /// How much faster than `top` it is close behind another fast car. 1 is off.
    #[reflect(min = 1, max = 2)]
    pub slipstream: f32,

    /// In metres per second squared. More than on the earth, so that jumps are short and feel quick.
    #[reflect(min = 1, max = 100)]
    pub gravity: f32,
    /// How far the wheels go up and down, in metres.
    #[reflect(min = 0.02, max = 1)]
    pub travel: f32,
    /// How often the springs swing in a second. More is harder.
    #[reflect(min = 0.5, max = 8)]
    pub springs: f32,
    /// How much the body leans in curves and dives when it brakes. 0 is not at all, 1 is what one sees well.
    #[reflect(min = 0, max = 4)]
    pub lean: f32,

    /// How much of the top speed is left on a `surface`. Terrain without a painted path is `grass`, if it has no
    /// `surface` of its own.
    pub slow: BTreeMap<String, f32>,
    /// How much of the grip is left there.
    pub slippery: BTreeMap<String, f32>,

    /// The loop of the engine and of the tyres. Empty is silent.
    pub engine: String,
    pub skid: String,
    /// Smoke, dust, sparks and marks on the road.
    pub effects: bool,

    /// How it is at the moment, to look at.
    #[reflect(memory)]
    pub now: Now,
}

impl Default for Car {
    fn default() -> Self {
        let map = |list: &[(&str, f32)]| list.iter().map(|(name, share)| (String::from(*name), *share)).collect();
        Self {
            player: false,
            wish: Wish::default(),
            top: 30.,
            pull: 15.,
            brake: 30.,
            reverse: 9.,
            coast: 5.,
            circle: 6.,
            grip: 26.,
            steering: 0.13,
            drifts: true,
            drift_angle: [14., 34.],
            drift_levels: [0.8, 1.7, 2.9],
            boosts: [0.6, 1.1, 1.8],
            boost: 1.3,
            slipstream: 1.08,
            gravity: 20.,
            travel: 0.2,
            springs: 2.4,
            lean: 1.,
            slow: map(&[
                ("grass", 0.55),
                ("hay", 0.5),
                ("leaves", 0.6),
                ("mud", 0.45),
                ("sand", 0.5),
                ("snow", 0.65),
                ("water", 0.4),
            ]),
            slippery: map(&[
                ("grass", 0.75),
                ("ice", 0.3),
                ("mud", 0.6),
                ("sand", 0.7),
                ("snow", 0.55),
                ("water", 0.6),
            ]),
            engine: "sounds/car/engine.ogg".into(),
            skid: "sounds/car/skid.ogg".into(),
            effects: true,
            now: Now::default(),
        }
    }
}

/// What somebody wants a car to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Wish {
    /// From -1 to 1. Backwards brakes, and drives backwards once it stands.
    #[reflect(min = -1, max = 1)]
    pub gas: f32,
    /// To the right, from -1 to 1.
    #[reflect(min = -1, max = 1)]
    pub steer: f32,
    /// The handbrake, which starts a drift in a curve and holds it. The boost comes when it is let go.
    pub drift: bool,
    /// Put it back on the road.
    pub back: bool,
}

/// The four wheels: front left, front right, back left, back right.
pub const WHEELS: [&str; 4] = ["wheel-front-left", "wheel-front-right", "wheel-back-left", "wheel-back-right"];

/// How a [`Car`] is at the moment. The piece writes it.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Now {
    /// Metres per second forward, below 0 backwards.
    pub speed: f32,
    /// How many wheels are on the ground.
    pub wheels: u32,
    /// For how many seconds none has been there.
    pub air: f32,
    /// -1 drifts to the left, 1 to the right, 0 not at all.
    pub drift: f32,
    /// How good the drift is, in seconds. See `drift_levels`.
    pub charge: f32,
    /// How many seconds of boost are left.
    pub boost: f32,
    /// How much another car takes the wind away, from 0 to 1.
    pub draft: f32,
    /// How far it stands across its way, in degrees to the left.
    pub slip: f32,
    /// How much of the speed the ground leaves it.
    pub road: f32,
    /// Whether the ground makes dust: earth, sand and the like.
    pub loose: bool,
    /// How far the wheels are turned, to the right from -1 to 1.
    pub steer: f32,

    parts: Option<Parts>,
    lift: [f32; 4],
    touch: [bool; 4],
    roll: [f32; 4],
    /// Of the body on its springs: to the left, back and up, in degrees and metres.
    sway: Vec3,
    sway_speed: Vec3,
    /// How it was pushed in the last tick.
    pushed: Vec3,
    /// The velocity that it had after the last tick here, to see what the world did to it.
    sent: Vec3,
    fell: f32,
    helpless: f32,
    calm: f32,
    safe: Vec<Transform>,
    until_safe: f32,
    held: bool,
    rev: f32,
    /// Whether somebody gives gas.
    gas: bool,
    marks: [Option<Mark>; 2],
}

/// The entities that belong to a car.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
struct Parts {
    body: Option<Entity>,
    wheels: [Option<Entity>; 4],
    /// The middle of each wheel when the car stands, as seen from the car.
    hubs: [Vec3; 4],
    /// How much of the weight each of them carries then.
    share: [f32; 4],
    body_at: Vec3,
    /// Emitters: smoke and dust and sparks at both back wheels, and the boost.
    smoke: [Option<Entity>; 2],
    dust: [Option<Entity>; 2],
    sparks: [Option<Entity>; 2],
    boost: Option<Entity>,
    skid: Option<Entity>,
}

/// A mark of a tyre that still becomes longer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
struct Mark {
    decal: Option<Entity>,
    from: Vec3,
    way: Vec3,
}

/// What has happened to a car in this tick.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Event {
    /// All that came down again after a jump, and how many metres per second it fell.
    Landed { car: Entity, speed: f32, seconds: f32 },
    /// It has hit something that takes away so many metres per second.
    Bumped { car: Entity, other: Option<Entity>, at: Vec3, speed: f32 },
    /// A drift has begun. 1 is to the right.
    Drifting { car: Entity, side: f32 },
    /// A drift was good for a boost: 1, 2 or 3.
    Boosted { car: Entity, level: u32 },
    /// It was put back on the road.
    Back { car: Entity },
}

/// A strip on the road that gives a boost to every car that drives over it. It needs a `collider`. The prefab `boost-pad`
/// is one.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct BoostPad {
    #[reflect(min = 0)]
    pub seconds: f32,
}

impl Default for BoostPad {
    fn default() -> Self {
        Self { seconds: 1. }
    }
}

/// Beside a `rig` of the kind `behind` that follows a car. It turns behind the car, shows more at speed, and looks along
/// hills. The prefab `car-camera` has both.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Chase {
    /// How far it looks down on level ground, in degrees.
    #[reflect(min = -89, max = 89)]
    pub pitch: f32,
    /// About how many seconds it takes to turn behind the car.
    #[reflect(min = 0.05, max = 5)]
    pub lag: f32,
    /// How much it looks where a car goes that slides, and not where its nose points, from 0 to 1.
    #[reflect(min = 0, max = 1)]
    pub ahead: f32,
    /// The `zoom` of the rig at the top speed, and with a boost. Less than 1 shows more.
    #[reflect(min = 0.3, max = 2)]
    pub wide: [f32; 2],
    #[reflect(memory)]
    pub turn: f32,
    #[reflect(memory)]
    pub slope: f32,
}

impl Default for Chase {
    fn default() -> Self {
        Self { pitch: -11., lag: 0.28, ahead: 0.6, wide: [0.86, 0.74], turn: 0., slope: 0. }
    }
}

/// Adds the keys for driving. What the game has under one of these names already stays.
pub fn keys(keys: &mut Bindings) {
    keys.group("Driving");
    if !keys.axes().contains_key("steer") {
        keys.axis("steer", ["a/d", "left/right", "pad left x"]).label("steer", "Steer left/Steer right");
    }
    if !keys.axes().contains_key("gas") {
        let sources = ["s/w", "down/up", "pad left trigger/pad right trigger"];
        keys.axis("gas", sources).label("gas", "Brake and reverse/Drive");
    }
    if !keys.actions().contains_key("drift") {
        let sources = ["space", "pad south", "pad right shoulder"];
        keys.action("drift", sources).label("drift", "Handbrake, and drift in a curve");
    }
    if !keys.actions().contains_key("back") {
        keys.action("back", ["r", "pad north"]).label("back", "Back onto the road");
    }
}

impl Wish {
    /// What the player wants now. `None` if there is no car with `player = true`.
    pub fn read(world: &World, input: &Controls) -> Option<Self> {
        world.all::<Car>().any(|(_, car)| car.player).then(|| Self {
            gas: input.axis("gas"),
            steer: input.axis("steer"),
            drift: input.held("drift"),
            back: input.held("back"),
        })
    }
    /// Tell it to every car of the player.
    pub fn give(&self, world: &mut World) {
        world.each::<&mut Car>(|_, car| {
            if car.player {
                car.wish = *self;
            }
        });
    }
}

impl Car {
    /// For a display.
    pub fn kmh(&self) -> f32 {
        self.now.speed.abs() * 3.6
    }
    /// How good the drift is that goes on: 0 for nothing yet, up to 3.
    pub fn level(&self) -> u32 {
        self.drift_levels.iter().filter(|level| self.now.charge >= **level).count() as u32
    }
    /// Push it, for example on a strip that makes cars faster.
    pub fn boost(&mut self, seconds: f32) {
        self.now.boost = self.now.boost.max(seconds);
    }
    pub fn is_flying(&self) -> bool {
        self.now.air > 0.1
    }

    /// The top speed for now.
    fn limit(&self) -> f32 {
        let boost = if self.now.boost > 0. { self.boost } else { 1. };
        self.top * boost.max(lerp(1., self.slipstream, self.now.draft)) * self.now.road
    }
    /// The speed after a tick with gas or brake.
    fn drive(&self, speed: f32, seconds: f32) -> f32 {
        let gas = self.wish.gas.clamp(-1., 1.);
        let boosted = self.now.boost > 0.;
        let limit = self.limit();
        if boosted || gas > 0.05 {
            if speed < 0. {
                return (speed + self.brake * seconds).min(0.1);
            }
            if speed < limit {
                let share = speed / limit;
                let pull = if boosted { self.pull * 2.2 } else { self.pull * gas };
                return (speed + pull * (1. - share * share) * seconds).min(limit);
            }
        } else if gas < -0.05 {
            return if speed > 0.5 {
                (speed + gas * self.brake * seconds).max(0.)
            } else {
                move_toward(speed, self.reverse * gas * self.now.road, self.pull * 0.7 * seconds)
            };
        }
        // Too fast for this road or after a boost, or nobody does anything.
        let over = speed.abs() > limit;
        let rest = if over { limit } else { 0. };
        let slows = match over {
            true if self.now.road < 0.95 => 16.,
            true => 5.,
            false => self.coast * (0.4 + speed.abs() / self.top),
        };
        move_toward(speed, rest * speed.signum(), slows * seconds)
    }
}

/// Once in each `step`, before `step.physics`: every car does what it was told.
pub fn step<C>(world: &mut World, step: &mut Step<C>, physics: &Physics) -> Vec<Event> {
    let mut events = Vec::new();
    if step.is_frozen(world) {
        return events;
    }
    let all: Vec<Other> = world
        .all::<Car>()
        .filter_map(|(entity, _)| {
            let velocity = world.get::<Body>(entity)?.velocity;
            Some(Other { entity, at: world.get::<Transform>(entity)?.position, velocity })
        })
        .collect();
    let lands = step.grounds(world);
    let path = |at: Vec3| lands.at(at).map_or(0., |standing| standing.paint[0]);
    for Other { entity, .. } in &all {
        let Some(mut car) = world.get_mut::<Car>(*entity).map(std::mem::take) else { continue };
        let ride = Ride { entity: *entity, all: &all, path: &path, physics };
        ride.go(world, step, &mut car, &mut events);
        world.insert(*entity, car);
    }
    chase(world, step.seconds as f32);
    events
}

/// Every car, where it was at the beginning of the tick.
struct Other {
    entity: Entity,
    at: Vec3,
    velocity: Vec3,
}

/// What the wheels stand on.
#[derive(Clone, Copy)]
struct Road {
    speed: f32,
    grip: f32,
    loose: bool,
}

const RADIANS: f64 = std::f64::consts::PI / 180.;
/// Half the size of a usual car. It says how easily the springs turn it.
const HALF: Vec3 = Vec3::new(1., 0.45, 1.9);

struct Ride<'a> {
    entity: Entity,
    all: &'a [Other],
    /// How much of a path is painted on a terrain at a place.
    path: &'a dyn Fn(Vec3) -> f32,
    physics: &'a Physics,
}

impl Ride<'_> {
    fn at(&self) -> Vec3 {
        self.all.iter().find(|other| other.entity == self.entity).map_or(Vec3::ZERO, |other| other.at)
    }
    fn go<C>(&self, world: &mut World, step: &mut Step<C>, car: &mut Car, events: &mut Vec<Event>) {
        let (entity, seconds) = (self.entity, step.seconds as f32);
        let (Some(place), Some(body)) = (world.get::<Transform>(entity).copied(), world.get::<Body>(entity).cloned())
        else {
            return;
        };
        let parts = match car.now.parts {
            Some(parts) => parts,
            None => begin(world, entity, car),
        };
        if car.now.safe.is_empty() {
            car.now.safe.push(place);
        }
        let asked = car.wish.back && !car.now.held;
        car.now.held = car.wish.back;
        if asked || self.is_helpless(car, &place, &body, seconds) {
            self.put_back(world, step, car);
            events.push(Event::Back { car: entity });
            return;
        }

        let (up, ahead) = (place.up(), place.forward());
        let middle = place.matrix() * world.get::<Collider>(entity).map_or(Vec3::UP * 0.5, |collider| collider.offset);
        let (mut velocity, mut spin) = (body.velocity, body.spin * RADIANS);
        self.feel_bumps(world, step, car, velocity, middle, events);

        // The springs. Together they carry the car when all wheels are where they were drawn.
        // Other cars are no road, or it would climb over whoever it touches.
        let filter = self.all.iter().fold(Filter::all(), |filter, other| filter.without(other.entity));
        let swing = f64::from(car.springs) * std::f64::consts::TAU;
        let mut normal = Vec3::ZERO;
        let mut roads = Road { speed: 0., grip: 0., loose: false };
        let (mut push, mut turn) = (Vec3::ZERO, Vec3::ZERO);
        let mut points = [Vec3::ZERO; 4];
        let mut wheels = 0;
        for i in 0..4 {
            let hub = place.matrix() * parts.hubs[i];
            let radius = parts.hubs[i].y;
            let reach = 0.4;
            let hit = self.physics.ray(hub + up * f64::from(reach), -up, reach + radius + car.travel, &filter);
            let hit = hit.filter(|hit| hit.normal.dot(up) > 0.4);
            car.now.touch[i] = hit.is_some();
            let Some(hit) = hit else {
                car.now.lift[i] = move_toward(car.now.lift[i], -car.travel * 0.6, 2. * seconds);
                continue;
            };
            let lift = reach + radius - hit.distance;
            let arm = hub - middle;
            let rises = -(velocity + spin.cross(arm)).dot(hit.normal);
            // Harder at the end of the way, so that it does not sit down on the road after a jump.
            let hard = 1. + 2. * f64::from((lift / car.travel).clamp(0., 1.));
            let force = f64::from(car.gravity) + swing * swing * hard * f64::from(lift) + 1.1 * swing * rises;
            let force = hit.normal * (force.clamp(0., f64::from(car.gravity) * 14.) * f64::from(parts.share[i]));
            push += force;
            turn += arm.cross(force);
            normal += hit.normal;
            points[i] = hit.point;
            if let Some(pad) = world.get::<BoostPad>(hit.entity) {
                if car.now.boost <= 0. {
                    step.sound("whoosh", hit.point).pitch = 1.1;
                }
                car.boost(pad.seconds);
            }
            wheels += 1;
            let road = self.road(world, car, hit.entity, hit.point);
            (roads.speed, roads.grip) = (roads.speed + road.speed, roads.grip + road.grip);
            roads.loose |= road.loose;
            car.now.lift[i] = lift.clamp(-car.travel, car.travel * 0.7);
        }
        let flown = car.now.air;
        car.now.wheels = wheels;
        velocity += push * step.seconds - Vec3::UP * f64::from(car.gravity) * step.seconds;
        let own = place.rotation.inverse() * turn;
        let square = HALF * HALF;
        let own = Vec3::new(
            own.x * 3. / (square.y + square.z),
            own.y * 3. / (square.x + square.z),
            own.z * 3. / (square.x + square.y),
        );
        spin += place.rotation * own * step.seconds;

        car.now.steer = move_toward(car.now.steer, car.wish.steer.clamp(-1., 1.), seconds / car.steering);
        // Whoever brakes does not want it any more.
        car.now.boost = if car.wish.gas < -0.1 { 0. } else { (car.now.boost - seconds).max(0.) };
        car.now.draft = move_toward(car.now.draft, self.draft(car, &place), seconds / 0.7);
        if wheels > 0 {
            let count = wheels as f32;
            let grip = roads.grip / count;
            car.now.road = move_toward(car.now.road, roads.speed / count, 3. * seconds);
            car.now.loose = roads.loose;
            let normal = normal.normalized();
            // Hills pull only half as much, or an arcade car would need a gearbox.
            velocity += (Vec3::UP * f64::from(car.gravity) * step.seconds).slide(normal) * 0.5;
            let hold = [0., 0.4, 0.8, 1., 1.][wheels as usize];
            self.steer(step, car, (&mut velocity, &mut spin), (ahead, normal), (grip, hold), events);
            if flown > 0.25 && wheels >= 2 {
                let speed = car.now.fell;
                events.push(Event::Landed { car: entity, speed, seconds: flown });
                self.land(world, step, car, &place, speed);
            }
            if wheels >= 2 {
                (car.now.air, car.now.fell) = (0., 0.);
            }
        } else {
            car.now.air += seconds;
            car.now.fell = car.now.fell.max(-velocity.y);
            self.fly(step, car, (&mut velocity, &mut spin), &place, middle);
        }
        self.remember(car, &place, wheels, seconds);

        car.now.sent = velocity;
        if let Some(body) = world.get_mut::<Body>(entity) {
            (body.velocity, body.spin) = (velocity, spin * (1. / RADIANS));
        }
        self.show(world, car, &parts, &place, (body.velocity, velocity), seconds);
        let points = points.map(|at| at + velocity.slide(normal.normalized()) * step.seconds);
        self.leave_marks(world, step, car, (&parts, &points), normal);
        self.play(world, step, car, &parts, seconds);
    }

    /// The way along the ground: gas, brake, and curves with or without a drift.
    fn steer<C>(
        &self,
        step: &mut Step<C>,
        car: &mut Car,
        (velocity, spin): (&mut Vec3, &mut Vec3),
        (ahead, normal): (Vec3, Vec3),
        (grip, hold): (f32, f32),
        events: &mut Vec<Event>,
    ) {
        let seconds = step.seconds as f32;
        let ahead = ahead.slide(normal).normalized();
        let right = ahead.cross(normal);
        let along = velocity.slide(normal);
        let rest = *velocity - along;
        let (speed, side) = (along.dot(ahead) as f32, along.dot(right) as f32);
        let total = along.length() as f32;
        let grip = car.grip * grip;
        car.now.slip = if total > 2. { real::atan2(side.into(), speed.into()).to_degrees() as f32 } else { 0. };

        let wish = car.wish;
        let is_curve = car.now.steer.abs() > 0.3 && car.wish.steer.abs() > 0.3;
        if car.now.drift == 0. && car.drifts && wish.drift && is_curve && speed > car.top * 0.33 && hold > 0.7 {
            (car.now.drift, car.now.charge) = (car.now.steer.signum(), 0.);
            car.now.sway_speed.y += 0.9;
            events.push(Event::Drifting { car: self.entity, side: car.now.drift });
        }
        if car.now.drift != 0. && (!wish.drift || total < car.top * 0.25 || wish.gas < -0.1) {
            let level = if wish.drift { 0 } else { car.level() };
            (car.now.drift, car.now.charge) = (0., 0.);
            if level > 0 {
                step.sound("whoosh", self.at()).pitch = 1.1;
                car.boost(car.boosts[level as usize - 1]);
                events.push(Event::Boosted { car: self.entity, level });
            }
        }

        let (along, yaw) = if car.now.drift != 0. {
            // The way bends as much as somebody steers, and the car stands across it.
            let drift = car.now.drift;
            let into = 0.5 + 0.5 * car.now.steer * drift;
            let total = car.drive(total, seconds) * (1. - 0.05 * seconds);
            let bend = -drift * lerp(0.35, 1.05, into) * grip / total.max(1.);
            let way = along.normalized().rotated(normal, f64::from(bend * seconds * hold));
            let wanted = -drift * lerp(car.drift_angle[0], car.drift_angle[1], into);
            let missing = (wanted - car.now.slip).to_radians() / 0.16;
            car.now.charge += seconds * lerp(0.75, 1.25, into);
            (way * f64::from(total), bend + missing.clamp(-4., 4.))
        } else {
            let locked = wish.drift;
            let mut speed = car.drive(speed, seconds);
            if locked {
                // Whoever gives gas is not held by it: a player with both keys down still gets going.
                let least = if wish.gas > 0.1 { (car.top * 0.3).min(speed.abs()) } else { 0. };
                speed = move_toward(speed, least * speed.signum(), 14. * seconds);
            }
            // A tight circle when it is slow, and what the tyres can hold when it is fast.
            let circle = if locked { car.circle * 0.7 } else { car.circle };
            let bend = (speed.abs() / circle).min(grip / speed.abs().max(1.)) * speed.signum();
            let left = side * real::expf(-seconds / if locked { 0.5 } else { 0.09 });
            let hold = grip * hold * if locked { 0.5 } else { 1.4 };
            let next = side + (left - side).clamp(-hold * seconds, hold * seconds);
            // Most of what slides away sideways becomes speed again.
            let lost = (speed * speed + side * side).sqrt() - (speed * speed + next * next).sqrt();
            let speed = speed + lost * 0.6 * speed.signum();
            let still = wish.gas.abs() < 0.05 && speed.abs() < 0.4;
            let way = ahead * f64::from(speed) + right * f64::from(next);
            (if still { Vec3::ZERO } else { way }, -car.now.steer * bend)
        };
        *velocity = rest + along;
        let turning = spin.dot(normal);
        let answer = f64::from(hold) * (1. - real::exp(-step.seconds / 0.05));
        *spin += normal * ((f64::from(yaw) - turning) * answer);
        car.now.speed = if car.now.drift != 0. { along.length() } else { along.dot(ahead) } as f32;
    }

    /// In the air it turns a little, looks along its way, and comes down on its wheels.
    fn fly<C>(
        &self,
        step: &mut Step<C>,
        car: &mut Car,
        (velocity, spin): (&mut Vec3, &mut Vec3),
        place: &Transform,
        middle: Vec3,
    ) {
        let (up, ahead) = (place.up(), place.forward());
        let level = velocity.slide(Vec3::UP);
        let speed = level.length();
        let side = Vec3::new(-level.z, 0., level.x).normalized();
        *velocity += side * f64::from(car.now.steer) * 5. * step.seconds;
        car.now.speed = velocity.dot(ahead) as f32;

        let filter = Filter::all().without(self.entity);
        let soon = *velocity * 0.35 - Vec3::UP * 0.6;
        let ground = self.physics.ray(middle, soon.normalized(), soon.length() as f32 + 0.5, &filter);
        let upright = match ground.filter(|hit| hit.normal.y > 0.5) {
            Some(hit) => hit.normal,
            None if speed > 3. => {
                let nose = (real::atan2(velocity.y(), speed) * 0.55).clamp(-0.45, 0.35);
                Vec3::UP * real::cos(nose) - level.normalized() * real::sin(nose)
            }
            None => Vec3::UP,
        };
        // Upside down there is no shortest way, so it rolls.
        let tilt = if up.dot(upright) < -0.9 { ahead } else { up.cross(upright) };
        let wanted = tilt * 5. - up * f64::from(car.now.steer) * 1.3;
        *spin = spin.lerp(wanted, 1. - real::exp(-step.seconds / 0.14));
    }

    /// The ground that a wheel has found.
    fn road(&self, world: &World, car: &Car, entity: Entity, at: Vec3) -> Road {
        let name = surface(world, entity);
        let of = |name: &str| Road {
            speed: car.slow.get(name).copied().unwrap_or(1.),
            grip: car.slippery.get(name).copied().unwrap_or(1.),
            loose: car.slow.contains_key(name) || ["dirt", "earth", "gravel"].contains(&name),
        };
        if !world.has::<Terrain>(entity) {
            return name.map_or(Road { speed: 1., grip: 1., loose: false }, of);
        }
        let beside = of(name.unwrap_or("grass"));
        let path = remap((self.path)(at), 0.25, 0.6, 0., 1.).clamp(0., 1.);
        Road { speed: lerp(beside.speed, 1., path), grip: lerp(beside.grip, 1., path), loose: beside.loose }
    }

    /// Whether another fast car is so close ahead that it takes the wind away: 1 or 0.
    fn draft(&self, car: &Car, place: &Transform) -> f32 {
        let fast = |speed: f64| speed > f64::from(car.top) * 0.6;
        let ahead = place.forward();
        let is_ahead = |other: &Other| {
            let to = other.at - place.position;
            let far = to.dot(ahead);
            let beside = to.slide(ahead).length();
            (3. ..15.).contains(&far) && beside < 1.2 + far * 0.08 && fast(other.velocity.dot(ahead))
        };
        let gets = car.slipstream > 1. && fast(f64::from(car.now.speed)) && car.now.wheels > 0;
        f32::from(gets && self.all.iter().any(|other| other.entity != self.entity && is_ahead(other)))
    }

    /// Whatever has changed the velocity since the last tick, and was not the car itself.
    fn feel_bumps<C>(
        &self,
        world: &mut World,
        step: &mut Step<C>,
        car: &mut Car,
        velocity: Vec3,
        middle: Vec3,
        events: &mut Vec<Event>,
    ) {
        car.now.calm += step.seconds as f32;
        let change = velocity - car.now.sent;
        let speed = change.length() as f32;
        if speed < 2.5 || car.now.calm < 0.3 || car.now.sent == Vec3::ZERO {
            return;
        }
        car.now.calm = 0.;
        let touching = self.physics.touching(self.entity);
        let touch = touching.iter().max_by(|a, b| a.impulse.total_cmp(&b.impulse));
        let at = touch.map_or(middle, |touch| touch.point);
        events.push(Event::Bumped { car: self.entity, other: touch.map(|touch| touch.b), at, speed });
        if speed > 5. {
            (car.now.drift, car.now.charge) = (0., 0.);
        }
        let hard = (speed / 15.).min(1.);
        let sound = step.sound("sounds/car/bump.ogg", at);
        (sound.volume, sound.pitch) = (0.35 + 0.65 * hard, 1.15 - 0.3 * hard);
        if car.effects && speed > 4. {
            step.effect(world, "car/sparks", at);
        }
        if car.player {
            step.shake(world, 0.25 + 0.4 * hard, at);
            step.rumble(0.4 + 0.6 * hard, 0.2);
        }
    }

    fn land<C>(&self, world: &mut World, step: &mut Step<C>, car: &mut Car, place: &Transform, speed: f32) {
        let hard = (speed / 14.).min(1.);
        car.now.sway_speed.y -= hard * 1.6;
        let sound = step.sound("sounds/car/bump.ogg", place.position);
        (sound.volume, sound.pitch) = (0.2 + 0.5 * hard, 0.75 - 0.15 * hard);
        if car.effects && speed > 3. {
            let dust = step.effect(world, "car/landing", place.position);
            if let Some(emitter) = world.get_mut::<Emitter>(dust) {
                emitter.scale = 0.7 + 0.6 * hard;
                emitter.tint = Color::hex(if car.now.loose { 0xdfc699ff } else { 0xd3d6dcff });
            }
        }
        if car.player {
            step.shake(world, 0.15 + 0.35 * hard, place.position);
            step.rumble(0.3 + 0.5 * hard, 0.18);
        }
    }

    /// On its roof, wedged in somewhere, or down a hole.
    fn is_helpless(&self, car: &mut Car, place: &Transform, body: &Body, seconds: f32) -> bool {
        let lies = place.up().y < 0.4 || car.now.wheels < 2;
        let slow = body.velocity.length() < 2.;
        car.now.helpless = if lies && slow { car.now.helpless + seconds } else { 0. };
        car.now.helpless > 1.1 || car.now.air > 4.
    }

    /// Where it was a moment ago and all was well. The place may not be taken by another car.
    fn put_back<C>(&self, world: &mut World, step: &mut Step<C>, car: &mut Car) {
        let free = |place: &&Transform| {
            let near = |other: &Other| other.entity != self.entity && (other.at - place.position).length() < 4.5;
            !self.all.iter().any(near)
        };
        // Not the last one, which may be on the way to the abyss.
        let count = car.now.safe.len();
        let good = &car.now.safe[..count.max(2) - 1];
        let at = good.iter().rev().find(free).or(good.last()).copied().unwrap_or_default();
        car.now.safe.truncate(1.max(count.saturating_sub(1)));
        // The heading stays, and the car is level.
        let ahead = at.forward().slide(Vec3::UP);
        let at = Transform::at(at.position + Vec3::UP * 0.4).look_at(at.position + Vec3::UP * 0.4 + ahead);
        world.insert(self.entity, at);
        if let Some(body) = world.get_mut::<Body>(self.entity) {
            (body.velocity, body.spin) = (Vec3::ZERO, Vec3::ZERO);
        }
        car.now = Now {
            parts: car.now.parts,
            safe: std::mem::take(&mut car.now.safe),
            road: 1.,
            held: car.now.held,
            ..Now::default()
        };
        step.cut(self.entity);
        step.sound("whoosh", at.position);
    }

    /// Note where it could be put back.
    fn remember(&self, car: &mut Car, place: &Transform, wheels: u32, seconds: f32) {
        car.now.until_safe -= seconds;
        let good = wheels == 4 && car.now.road > 0.85 && place.up().y > 0.8 && car.now.speed > 3.;
        if car.now.until_safe <= 0. && good {
            car.now.until_safe = 0.5;
            car.now.safe.push(*place);
            if car.now.safe.len() > 5 {
                car.now.safe.remove(0);
            }
        }
    }

    /// Turn the wheels, and let the body swing.
    fn show(
        &self,
        world: &mut World,
        car: &mut Car,
        parts: &Parts,
        place: &Transform,
        (before, after): (Vec3, Vec3),
        seconds: f32,
    ) {
        let now = &mut car.now;
        let fast = (now.speed.abs() / car.top).min(1.);
        let angle = match now.drift {
            0. => -now.steer * lerp(30., 13., fast),
            // It steers against the drift, along its way.
            _ => (-now.slip * 0.8 - now.steer * 8.).clamp(-32., 32.),
        };
        // With full gas the back wheels spin before the car has understood it.
        let spins = car.wish.gas.max(0.) * 5. * (1. - fast * 3.).max(0.);
        for i in 0..4 {
            let radius = parts.hubs[i].y.max(0.05);
            let locked = i > 1 && car.wish.drift && now.drift == 0.;
            if !locked {
                let speed = if i > 1 { now.speed + spins } else { now.speed };
                now.roll[i] = (now.roll[i] - speed / radius * seconds) % std::f32::consts::TAU;
            }
            let Some(wheel) = parts.wheels[i].and_then(|wheel| world.get_mut::<Transform>(wheel)) else { continue };
            wheel.position = parts.hubs[i] + Vec3::UP * f64::from(now.lift[i]);
            let turned = Quat::from_axis_angle(Vec3::RIGHT, now.roll[i].into());
            let angle = if i < 2 { f64::from(angle).to_radians() } else { 0. };
            wheel.rotation = Quat::from_axis_angle(Vec3::UP, angle) * turned;
        }

        // The engine shakes the body as soon as somebody gives gas, before the car is seen to move.
        let gas = car.wish.gas > 0.3;
        if gas && !now.gas && now.speed.abs() < 3. {
            now.sway_speed.y += 0.7;
        }
        now.gas = gas;
        let pushed = (after - before) * (1. / f64::from(seconds));
        let own = place.rotation.inverse() * pushed;
        let on_ground = now.wheels > 1;
        let (side, along) = if on_ground { (own.x / car.grip, -own.z / car.pull) } else { (0., 0.) };
        let goal = Vec3::new(side.clamp(-1.2, 1.2) * 4. * car.lean, along.clamp(-1.8, 1.3) * 1.8 * car.lean, 0.);
        // Three springs: to the side, forward, and up.
        let swing = f64::from(car.springs) * std::f64::consts::TAU * 0.8;
        let sway = Vec3::new(now.sway.x, now.sway.z, now.sway.y);
        let speed = Vec3::new(now.sway_speed.x, now.sway_speed.z, now.sway_speed.y);
        // A new push is seen at once, not when the spring has found out.
        let speed = speed + (goal - now.pushed) * (0.4 * swing);
        now.pushed = goal;
        let speed = speed + ((goal - sway) * (swing * swing) - speed * (0.9 * swing)) * f64::from(seconds);
        let sway = sway + speed * f64::from(seconds);
        now.sway = Vec3::new(sway.x, sway.z.clamp(-0.09, 0.12), sway.y);
        now.sway_speed = Vec3::new(speed.x, speed.z, speed.y);
        if let Some(body) = parts.body.and_then(|body| world.get_mut::<Transform>(body)) {
            body.position = parts.body_at + Vec3::UP * f64::from(now.sway.y);
            let lean = Quat::from_axis_angle(Vec3::BACK, f64::from(now.sway.x).to_radians());
            body.rotation = lean * Quat::from_axis_angle(Vec3::RIGHT, f64::from(now.sway.z).to_radians());
        }
    }

    /// Black lines behind tyres that slide: one long decal for each straight piece.
    fn leave_marks<C>(
        &self,
        world: &mut World,
        step: &mut Step<C>,
        car: &mut Car,
        (parts, points): (&Parts, &[Vec3; 4]),
        normal: Vec3,
    ) {
        let slides = car.effects && car.slides() && car.now.road > 0.9;
        for (i, at) in points.iter().enumerate().skip(2) {
            let mark = &mut car.now.marks[i - 2];
            if !slides || !car.now.touch[i] {
                *mark = None;
                continue;
            }
            let at = *at;
            let next = match *mark {
                None => Mark { decal: None, from: at, way: Vec3::ZERO },
                Some(old) => {
                    let way = at - old.from;
                    let long = way.length();
                    let bent = old.decal.is_some() && way.normalized().dot(old.way) < 0.995;
                    let gone = old.decal.is_some_and(|decal| !world.contains(decal));
                    match () {
                        () if long > 6. || gone => Mark { decal: None, from: at, way: Vec3::ZERO },
                        () if long < 0.5 => old,
                        () => {
                            let normal = normal.normalized();
                            let decal = old.decal.unwrap_or_else(|| {
                                let decal = step.decal(world, "car/skid", at, normal, parts.hubs[i].y * 0.55);
                                if car.now.loose
                                    && let Some(decal) = world.get_mut::<Decal>(decal)
                                {
                                    // On earth it is only a trace.
                                    decal.color = decal.color.map(|color| color.with_alpha(f64::from(color.a) * 0.5));
                                }
                                decal
                            });
                            let back = -way.slide(normal).normalized();
                            let basis = Basis::from_columns(normal.cross(back), normal, back);
                            let place = Transform {
                                position: old.from + way * 0.5,
                                rotation: basis.get_rotation_quaternion(),
                                ..Transform::default()
                            };
                            world.insert(decal, place);
                            if let Some(decal) = world.get_mut::<Decal>(decal) {
                                decal.size.y = long as f32 + 0.08;
                            }
                            if bent || long > 3. {
                                Mark { decal: None, from: at, way: Vec3::ZERO }
                            } else {
                                Mark { decal: Some(decal), from: old.from, way: way.normalized() }
                            }
                        }
                    }
                }
            };
            *mark = Some(next);
        }
    }

    /// Emitters and loops.
    fn play<C>(&self, world: &mut World, step: &mut Step<C>, car: &mut Car, parts: &Parts, seconds: f32) {
        let now = &mut car.now;
        let fast = now.speed.abs() / car.top;
        // Four gears: the engine climbs in each of them and falls back.
        let gears = [0., 0.24, 0.46, 0.7, 1.05];
        let gear = gears.windows(2).find(|gear| fast < gear[1]).unwrap_or(&[0.7, 1.05]);
        let within = ((fast - gear[0]) / (gear[1] - gear[0])).clamp(0., 1.3);
        let low = if gear[0] == 0. { 0. } else { 0.45 };
        let mut rev = lerp(low, 1., within);
        if now.wheels == 0 && car.wish.gas > 0. {
            rev = 1.15;
        }
        if now.boost > 0. {
            rev += 0.15;
        }
        now.rev += (rev - now.rev) * (1. - real::expf(-seconds / 0.08));
        if let Some(sound) = world.get_mut::<SoundSource>(self.entity).filter(|sound| sound.file == car.engine) {
            sound.pitch = 0.6 + 0.75 * now.rev;
            sound.volume = (0.28 + 0.3 * car.wish.gas.abs() + 0.1 * fast) * if car.player { 1. } else { 0.7 };
        }
        let slides = car.slides();
        let now = &car.now;
        let grounded = now.wheels > 1;
        if let Some(sound) = parts.skid.and_then(|skid| world.get_mut::<SoundSource>(skid)) {
            // On earth it is a low scraping.
            let (most, pitch) = if now.loose { (0.25, 0.5) } else { (0.6, 0.9) };
            let loud = if slides { (0.25 + now.slip.abs() / 60.).min(1.) * most } else { 0. };
            sound.volume = move_toward(sound.volume, loud, 4. * seconds);
            sound.pitch = pitch + 0.2 * fast;
            sound.on = sound.volume > 0.01;
        }
        if !car.effects {
            return;
        }
        let level = car.level();
        let mut turn = |entity: Option<Entity>, on: bool, tint: Option<Color>| {
            let Some(emitter) = entity.and_then(|entity| world.get_mut::<Emitter>(entity)) else { return };
            if emitter.on != on {
                emitter.on = on;
            }
            if let Some(tint) = tint.filter(|tint| *tint != emitter.tint) {
                emitter.tint = tint;
            }
        };
        for i in 0..2 {
            let touch = now.touch[i + 2];
            turn(parts.smoke[i], touch && slides && !now.loose, None);
            let dusty = now.loose && (slides || now.road < 0.9 && now.speed.abs() > 4.);
            turn(parts.dust[i], touch && dusty, None);
            let tint = [0xffffffff, 0x5cc8ffff, 0xffa030ff, 0xd070ffff][level as usize];
            turn(parts.sparks[i], touch && now.drift != 0. && level > 0, Some(Color::hex(tint)));
        }
        turn(parts.boost, now.boost > 0. && grounded | (now.air < 2.), None);
        if car.player && now.drift != 0. && step.tick.0.is_multiple_of(6) {
            step.rumble(0.12, 0.12);
        }
    }
}

impl Car {
    /// Whether the back tyres slide over the road.
    fn slides(&self) -> bool {
        let now = &self.now;
        let locked = self.wish.drift && now.speed.abs() > 2.;
        now.wheels > 1 && (now.drift != 0. || locked || now.slip.abs() > 13. && now.speed > 6.)
    }
}

/// The name of what an entity is made of, or the one that it belongs to.
fn surface(world: &World, entity: Entity) -> Option<&str> {
    let mut next = Some(entity);
    while let Some(entity) = next {
        if let Some(surface) = world.get::<Surface>(entity).filter(|surface| !surface.0.is_empty()) {
            return Some(&surface.0);
        }
        next = world.parent(entity);
    }
    None
}

/// Find the parts of a car, and give it what it lacks.
fn begin(world: &mut World, entity: Entity, car: &mut Car) -> Parts {
    let mut parts = Parts::default();
    let half = world.get::<Collider>(entity).map_or(HALF, half);
    for (i, name) in WHEELS.into_iter().enumerate() {
        let (side, end) = ([-1., 1.][i % 2], [-1., 1.][i / 2]);
        parts.hubs[i] = Vec3::new(half.x * 0.7 * side, 0.4, half.z * 0.62 * end);
        parts.wheels[i] = part(world, entity, name);
        if let Some(wheel) = parts.wheels[i].and_then(|wheel| world.get::<Transform>(wheel)) {
            parts.hubs[i] = wheel.position;
        }
    }
    // The closer to the middle of the mass, the more. So it stands level.
    let middle = world.get::<Collider>(entity).map_or(0., |collider| collider.offset.z);
    let [front, back] = [parts.hubs[0].z, parts.hubs[2].z].map(|z| (z - middle).abs().max(0.01));
    let ahead = back / (front + back) / 2.;
    parts.share = [ahead, ahead, 0.5 - ahead, 0.5 - ahead];
    parts.body = part(world, entity, "body");
    // A part without a place in its prefab has no transform.
    if let Some(body) = parts.body.filter(|body| !world.has::<Transform>(*body)) {
        world.insert(body, Transform::default());
    }
    parts.body_at = parts.body.and_then(|body| world.get::<Transform>(body)).map_or(Vec3::ZERO, |body| body.position);
    if let Some(body) = world.get_mut::<Body>(entity) {
        // The prefabs stand still without this code.
        (body.kind, body.can_sleep, body.spin_damping) = (BodyKind::Dynamic, false, 0.);
        // The springs know it.
        body.gravity_scale = 0.;
    }
    let child = |world: &mut World, at: Vec3| {
        let child = world.spawn_unnamed();
        world.insert(child, Transform::at(at));
        world.attach(child, Some(entity)).ok()?;
        Some(child)
    };
    if car.effects {
        for i in 0..2 {
            let hub = parts.hubs[i + 2];
            let at = Vec3::new(hub.x * 1.25, 0.08, hub.z + hub.y * 0.5);
            for (slot, effect) in
                [(&mut parts.smoke, "car/smoke"), (&mut parts.dust, "car/dust"), (&mut parts.sparks, "car/drift")]
            {
                slot[i] = child(world, at);
                if let Some(entity) = slot[i] {
                    world.insert(entity, Emitter { effect: effect.into(), on: false, ..Emitter::default() });
                }
            }
        }
        parts.boost = child(world, Vec3::new(0., 0.45, half.z));
        if let Some(entity) = parts.boost {
            world.insert(entity, Emitter { effect: "car/boost".into(), on: false, ..Emitter::default() });
        }
    }
    if !car.skid.is_empty() {
        parts.skid = child(world, Vec3::UP * 0.3);
        if let Some(entity) = parts.skid {
            world.insert(entity, SoundSource { volume: 0., on: false, ..SoundSource::new(car.skid.clone()) });
        }
    }
    if !car.engine.is_empty() && !world.has::<SoundSource>(entity) {
        world.insert(entity, SoundSource { volume: 0.3, ..SoundSource::new(car.engine.clone()) });
    }
    car.now.road = 1.;
    car.now.parts = Some(parts);
    parts
}

/// Half the size of a collider.
fn half(collider: &Collider) -> Vec3 {
    match &collider.shape {
        Shape::Box { size } => *size * 0.5,
        Shape::Hull { points } => points.iter().fold(Vec3::ZERO, |most, point| most.max(point.abs())),
        _ => HALF,
    }
}

/// The part of a prefab with this name: `player.body` for `player`. One without a name is known by its model.
fn part(world: &World, entity: Entity, name: &str) -> Option<Entity> {
    world.children(entity).iter().copied().find(|child| {
        let named = world.name(*child).is_some_and(|own| own.rsplit('.').next() == Some(name));
        named || matches!(world.get::<Mesh>(*child), Some(Mesh::Model { part, .. }) if part == name)
    })
}

/// Cameras turn behind their cars.
fn chase(world: &mut World, seconds: f32) {
    let rigs: Vec<(Entity, Entity)> =
        world.all::<Chase>().filter_map(|(camera, _)| Some((camera, world.get::<Rig>(camera)?.target?))).collect();
    for (camera, target) in rigs {
        let (Some(car), Some(place), Some(mut chase), Some(rig)) = (
            world.get::<Car>(target),
            world.get::<Transform>(target),
            world.get::<Chase>(camera).cloned(),
            world.get::<Rig>(camera),
        ) else {
            continue;
        };
        let nose = place.forward();
        let nose = real::atan2(-nose.x(), -nose.z()).to_degrees() as f32;
        // `slip` is how far the nose is to the left of the way.
        let away = if car.now.speed > 4. { car.now.slip.clamp(-60., 60.) * chase.ahead } else { 0. };
        let yaw = rig.yaw.unwrap_or(nose);
        let missing = wrapf(nose - away - yaw, -180., 180.);
        // A spring that arrives without swinging over.
        let swing = 2. / chase.lag;
        chase.turn += (missing * swing * swing - 2. * swing * chase.turn) * seconds;
        let slope = if car.now.wheels > 1 { real::asinf(place.forward().y).to_degrees() } else { 0. };
        chase.slope += (slope.clamp(-25., 25.) * 0.7 - chase.slope) * (1. - real::expf(-seconds / 0.4));
        let fast = (car.now.speed.abs() / car.top).min(1.);
        let wide = if car.now.boost > 0. { chase.wide[1] } else { lerp(1., chase.wide[0], fast * fast) };
        let (yaw, pitch) = (yaw + chase.turn * seconds, chase.pitch + chase.slope);
        if let Some(rig) = world.get_mut::<Rig>(camera) {
            (rig.yaw, rig.pitch) = (Some(yaw), Some(pitch));
            rig.zoom += (wide - rig.zoom) * (1. - real::expf(-seconds / 0.25));
        }
        world.insert(camera, chase);
    }
}

pub fn types(types: &mut Types) {
    types.add::<Car>().add::<Chase>().add::<BoostPad>();
}
