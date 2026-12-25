//! Drivers of the computer for `move/car`, the line that they follow, and the laps of everybody.
use super::car::{Car, Wish};
use agentengine_game::math::real;
use agentengine_game::math::scalar::single::{lerp, move_toward};
use agentengine_game::prelude::*;

/// The middle of a road, for drivers and to count laps.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Route {
    /// Places on it as x and z, from the entity. A smooth line goes through them, the same one as that of a `path` in a
    /// `terrain`. The first is where a lap begins.
    pub points: Vec<Vec2>,
    /// How high the road is at each of them, from the entity. Without this list a road that crosses itself on a bridge
    /// has only one place for both: whoever is put below the bridge would count as being on it.
    pub heights: Vec<f32>,
    /// After the last point it goes on with the first.
    pub closed: bool,
    /// Of the road, in metres. Drivers stay on it.
    #[reflect(min = 2)]
    pub width: f32,
    #[reflect(memory)]
    pub line: Line,
}

impl Default for Route {
    fn default() -> Self {
        Self { points: Vec::new(), heights: Vec::new(), closed: true, width: 8., line: Line::default() }
    }
}

/// Drives the `car` of its entity along a `route`: fast on straights, slower in curves, and around others.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Driver {
    /// Whether it drives. If not, it brakes and waits, as before the start.
    pub on: bool,
    /// How much of what the car can do it uses. 1 is as fast as it goes, 0.8 is easy to beat.
    #[reflect(min = 0.1, max = 1.2)]
    pub skill: f32,
    /// Where it likes to drive, from -1 at the left edge to 1 at the right one.
    #[reflect(min = -1, max = 1)]
    pub lane: f32,
    /// Whether it drifts through long curves, for the boost after them.
    pub drifts: bool,
    /// Which way it takes. Without one the first of the world.
    pub route: Option<Entity>,
    #[reflect(memory)]
    pub now: Mind,
}

impl Default for Driver {
    fn default() -> Self {
        Self { on: true, skill: 0.92, lane: 0., drifts: true, route: None, now: Mind::default() }
    }
}

/// What a driver remembers.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Mind {
    /// How far to the right of the middle it wants to be, in metres.
    beside: f32,
    /// For how long it has not come forward, and for how long it still drives backwards.
    stuck: f32,
    backwards: f32,
    tries: u32,
    lost: f32,
}

/// Counts the laps of whoever has it, the player too. A driver gets one by itself.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Racer {
    /// Which way it takes. Without one the first of the world.
    pub route: Option<Entity>,
    /// Metres since the first start. Below 0 it is still in front of the line. The one with the most is ahead.
    pub way: f32,
    /// How far to the right of the middle of the road it is.
    pub beside: f32,
    /// How many laps are done, and how many seconds each has taken.
    pub times: Vec<f32>,
    /// Of the lap that goes on, in seconds.
    pub time: f32,
    /// For how many seconds it has gone the wrong way.
    pub wrong: f32,
    #[reflect(memory)]
    pub known: bool,
}

impl Racer {
    /// The lap that it is in. The first is 1.
    pub fn lap(&self) -> usize {
        self.times.len() + 1
    }
    pub fn best(&self) -> Option<f32> {
        self.times.iter().copied().reduce(f32::min)
    }
}

/// Somebody has finished a lap.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Lap {
    pub car: Entity,
    /// The first is 1.
    pub lap: usize,
    pub seconds: f32,
}

/// All who race, the first in front.
pub fn standings(world: &World) -> Vec<Entity> {
    let mut all: Vec<(Entity, f32)> = world.all::<Racer>().map(|(entity, racer)| (entity, racer.way)).collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    all.into_iter().map(|(entity, _)| entity).collect()
}

/// The points of a route, all equally far apart.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Line {
    /// From what it was made.
    of: Vec<Vec2>,
    closed: bool,
    places: Vec<Vec2>,
    /// How high each of them is in the world, if the route knows it.
    heights: Vec<f32>,
    /// How strongly it bends at each of them, as 1 / radius. To the right is above 0.
    bends: Vec<f32>,
    /// From one to the next.
    every: f32,
}

impl Line {
    fn new(Route { points, heights, closed, .. }: &Route, origin: Vec3) -> Self {
        let closed = *closed;
        let mut line = Self { of: points.clone(), closed, every: 2., ..Self::default() };
        let count = points.len() as isize;
        if count < 2 {
            return line;
        }
        let at = |i: isize| points[if closed { i.rem_euclid(count) } else { i.clamp(0, count - 1) } as usize];
        let mut fine: Vec<Vec2> = Vec::new();
        for i in 0..if closed { count } else { count - 1 } {
            let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
            fine.extend((0..32).map(|k| {
                let t = f64::from(k) / 32.;
                b + (c - a + (a * 2. - b * 5. + c * 4. - d + ((b - c) * 3. + d - a) * t) * t) * (0.5 * t)
            }));
        }
        fine.push(at(if closed { 0 } else { count - 1 }));
        let long: f32 = fine.windows(2).map(|two| (two[1] - two[0]).length() as f32).sum();
        let steps = (long / 2.).round().max(1.);
        line.every = long / steps;
        let mut left = 0.;
        // Straight from one height to the next is near enough to tell a bridge from the road below it.
        let high = |part: f32| {
            let of = |i: isize| heights[if closed { i.rem_euclid(count) } else { i.clamp(0, count - 1) } as usize];
            let i = part.floor() as isize;
            origin.y + lerp(of(i), of(i + 1), part - part.floor())
        };
        let knows = heights.len() == points.len();
        for (i, two) in fine.windows(2).enumerate() {
            let piece = (two[1] - two[0]).length() as f32;
            while left < piece && line.places.len() < steps as usize {
                line.places.push(two[0].lerp(two[1], f64::from(left / piece)) + Vec2::new(origin.x, origin.z));
                line.heights.extend(knows.then(|| high((i as f32 + left / piece) / 32.)));
                left += line.every;
            }
            left -= piece;
        }
        if !closed {
            line.places.push(points[points.len() - 1] + Vec2::new(origin.x, origin.z));
            line.heights.extend(knows.then(|| origin.y + heights[heights.len() - 1]));
        }
        line.bends = (0..line.places.len() as isize)
            .map(|i| {
                let (from, to) = (line.toward(i - 2, i), line.toward(i, i + 2));
                let turn = real::atan2(from.cross(to), from.dot(to)) as f32;
                turn / (2. * line.every)
            })
            .collect();
        line
    }
    fn length(&self) -> f32 {
        self.places.len() as f32 * self.every
    }
    fn index(&self, i: isize) -> usize {
        let count = self.places.len() as isize;
        if self.closed { i.rem_euclid(count) as usize } else { i.clamp(0, count - 1) as usize }
    }
    fn toward(&self, i: isize, k: isize) -> Vec2 {
        let way = self.places[self.index(k)] - self.places[self.index(i)];
        if way == Vec2::ZERO { self.places[self.index(i)] - self.places[self.index(i - 1)] } else { way }
    }
    /// The place so many metres from the start, and which way it goes there.
    fn at(&self, way: f32) -> (Vec2, Vec2) {
        let part = way / self.every;
        let i = part.floor() as isize;
        let ahead = self.toward(i, i + 1);
        (self.places[self.index(i)] + ahead * f64::from(part - part.floor()), ahead.normalized())
    }
    fn bend(&self, way: f32) -> f32 {
        self.bends[self.index((way / self.every).round() as isize)]
    }
    /// How far it is to a place: metres along the line from the one numbered `i`, and to the right of it.
    fn beside(&self, i: isize, at: Vec2) -> (f32, f32) {
        let ahead = self.toward(i - 1, i + 1).normalized();
        let to = at - self.places[self.index(i)];
        (to.dot(ahead) as f32, ahead.cross(to) as f32)
    }
    /// The nearest of the places between two numbers, on the storey of the road where somebody is.
    fn nearest(&self, from: isize, to: isize, at: Vec2, height: f32) -> isize {
        let far = |i: &isize| {
            let away = (self.places[self.index(*i)] - at).length_squared();
            away + if self.is_level(*i, height) { 0. } else { 1e8 }
        };
        (from..=to).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(from)
    }
    /// Whether the road there is as high as somebody is.
    fn is_level(&self, i: isize, height: f32) -> bool {
        self.heights.get(self.index(i)).is_none_or(|own| (own - height).abs() <= STOREY)
    }
}

/// A road that is so many metres above or below somebody is another one.
const STOREY: f32 = 3.;
/// How far somebody may leave out a piece of the route, in metres. Whoever cuts off more has to go back.
const CUT: f32 = 60.;

/// Once in each `step`, before `car::step`: count laps, and let drivers decide what they want. Returns the laps that
/// were finished in this tick.
pub fn step<C>(world: &mut World, step: &mut Step<C>) -> Vec<Lap> {
    let mut laps = Vec::new();
    if step.is_frozen(world) {
        return laps;
    }
    let seconds = step.seconds as f32;
    for entity in world.having::<&Route>() {
        let origin = world.global(entity).origin;
        let Some(route) = world.get_mut::<Route>(entity) else { continue };
        if route.line.of != route.points || route.line.closed != route.closed {
            route.line = Line::new(route, origin);
        }
    }
    for entity in world.having::<&Driver>() {
        if !world.has::<Racer>(entity) {
            let route = world.get::<Driver>(entity).and_then(|driver| driver.route);
            world.insert(entity, Racer { route, ..Racer::default() });
        }
    }
    let usual = world.first::<Route>().map(|(entity, _)| entity);
    for entity in world.having::<&Racer>() {
        let Some(mut racer) = world.get::<Racer>(entity).cloned() else { continue };
        let Some(route) = racer.route.or(usual).and_then(|route| world.get::<Route>(route)) else { continue };
        if route.line.places.is_empty() {
            continue;
        }
        let place = world.global(entity);
        let seconds = racer.follow(&route.line, route.width, place.origin, seconds);
        laps.extend(seconds.map(|seconds| Lap { car: entity, lap: racer.times.len(), seconds }));
        world.insert(entity, racer);
    }
    let cars: Vec<Near> = world
        .all::<Car>()
        .filter_map(|(entity, _)| {
            let place = world.get::<Transform>(entity)?;
            let velocity = world.get::<Body>(entity)?.velocity;
            Some(Near { entity, at: flat(place.position), velocity: flat(velocity) })
        })
        .collect();
    for me in &cars {
        let (Some(mut driver), Some(racer), Some(car)) =
            (world.get::<Driver>(me.entity).cloned(), world.get::<Racer>(me.entity), world.get::<Car>(me.entity))
        else {
            continue;
        };
        let route = racer.route.or(usual).and_then(|route| world.get::<Route>(route));
        let nose = world.get::<Transform>(me.entity).map_or(Vec2::ZERO, |place| flat(place.forward()));
        let wish = match route.filter(|route| driver.on && !route.line.places.is_empty()) {
            Some(route) => driver.think(car, racer, route, (me, nose), &cars, seconds),
            None => Wish { drift: car.now.speed.abs() > 0.5, ..Wish::default() },
        };
        world.insert(me.entity, driver);
        if let Some(car) = world.get_mut::<Car>(me.entity) {
            car.wish = wish;
        }
    }
    laps
}

struct Near {
    entity: Entity,
    at: Vec2,
    velocity: Vec2,
}

fn flat(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

impl Racer {
    /// Find out how far it is now. The seconds of a lap come back when it has just ended.
    fn follow(&mut self, line: &Line, width: f32, place: Vec3, seconds: f32) -> Option<f32> {
        let at = flat(place);
        let (count, length) = (line.places.len() as isize, line.length());
        let before = self.way;
        let near = (self.way / line.every).round() as isize;
        let mut i = line.nearest(near - 8, near + 12, at, place.y);
        // Whoever is far away from there was put back, or takes another way.
        if !self.known || (line.places[line.index(i)] - at).length() > f64::from(width * 1.5) {
            let any = line.nearest(0, count - 1, at, place.y);
            // In the lap in which it is closest to where it was.
            let laps = if line.closed { ((near - any) as f32 / count as f32).round() as isize } else { 0 };
            let there = any + laps * count;
            // In the air beside a curve another road can be the only one that is as high. Whoever is far back stands on it.
            let on_it =
                || line.is_level(any, place.y) && (line.places[line.index(any)] - at).length() < f64::from(width);
            let far = (there - near) as f32 * line.every;
            if !self.known || far < CUT && (far > -CUT || on_it()) {
                i = there;
            }
        }
        let (along, beside) = line.beside(i, at);
        let way = i as f32 * line.every + along.clamp(-line.every, line.every);
        self.beside = beside;
        if !self.known {
            // On the grid behind the line it is not a whole lap ahead.
            self.way = if line.closed && way > length / 2. { way - length } else { way };
            self.known = true;
            return None;
        }
        self.way = way;
        self.time += seconds;
        self.wrong = if way < before - 0.02 { self.wrong + seconds } else { (self.wrong - 3. * seconds).max(0.) };
        let goal = if line.closed { self.lap() as f32 * length } else { length - line.every };
        if before < 0. && way >= 0. && self.times.is_empty() {
            self.time = 0.;
        }
        let done = way >= goal && (line.closed || self.times.is_empty());
        done.then(|| {
            let time = std::mem::replace(&mut self.time, 0.);
            self.times.push(time);
            time
        })
    }
}

impl Driver {
    fn think(
        &mut self,
        car: &Car,
        racer: &Racer,
        route: &Route,
        (me, nose): (&Near, Vec2),
        cars: &[Near],
        seconds: f32,
    ) -> Wish {
        let line = &route.line;
        let speed = car.now.speed;
        let end = !line.closed && racer.way > line.length() - 6.;
        if end {
            return Wish { gas: if speed > 1. { -1. } else { 0. }, ..Wish::default() };
        }
        if let Some(wish) = self.get_free(car, racer, route, seconds) {
            return wish;
        }

        // Where on the road: at the inner side of a curve, but not all at the same place.
        let room = (route.width / 2. - 1.3).max(0.);
        let curve = (0..4).map(|k| line.bend(racer.way + 4. + k as f32 * 5.)).sum::<f32>() / 4.;
        let mut beside = (self.lane * room * 0.7 + curve * 45.).clamp(-room, room);
        let mut most = f32::MAX;
        let ahead = line.at(racer.way).1;
        for other in cars.iter().filter(|other| other.entity != me.entity) {
            let to = other.at - me.at;
            let (far, side) = (to.dot(ahead) as f32, ahead.cross(to) as f32);
            let slower = speed - other.velocity.dot(ahead) as f32;
            if (-3.5..4.5).contains(&far) && side.abs() < 2.8 {
                // Next to each other they keep apart.
                beside = racer.beside - side.signum() * (2.8 - side.abs());
            } else if far > 0. && far < 6. + slower.max(0.) * 1.3 && slower > -1. {
                let there = racer.beside + side;
                if (there - beside).abs() < 2.4 {
                    // Past it where there is more room, and behind it if there is none.
                    let right = there < 0.;
                    beside = there + if right { 2.6 } else { -2.6 };
                    if beside.abs() > room + 0.4 || far < 5.5 && (racer.beside - there).abs() < 1.8 {
                        most = most.min((speed - slower + (far - 5.) * 0.8).max(3.));
                    }
                }
            }
        }
        self.now.beside = move_toward(self.now.beside, beside.clamp(-room, room), 5. * seconds);

        // As fast as the next curves allow, and early enough on the brake for them.
        let grip = car.grip * car.now.road.max(0.4);
        let hold = grip * 0.92 * self.skill * self.skill;
        let brake = car.brake * 0.6 * self.skill;
        let reach = speed * speed / (2. * brake) + 12.;
        let mut far = 0.;
        while far < reach {
            let bend = line.bend(racer.way + far).abs().max(1e-4);
            // The inner side of a curve is tighter.
            let curve = (hold / bend).sqrt();
            most = most.min((curve * curve + 2. * brake * far).sqrt());
            far += line.every;
        }
        most = most.min(car.top * car.boost * lerp(0.8, 1., self.skill));
        let gas = if car.now.speed < most { 1. } else { ((most - speed) * 0.35).max(-1.) };

        // Toward a place some way ahead, along the circle that leads there.
        let look = 4.5 + speed.abs() * 0.32;
        let (place, along) = line.at(racer.way + look);
        let goal = place + Vec2::new(-along.y, along.x) * f64::from(self.now.beside);
        let to = goal - me.at;
        let way = if speed > 3. { me.velocity.normalized() } else { nose };
        let angle = real::atan2(way.cross(to), way.dot(to));
        let bend = 2. * real::sin(angle.clamp(-1.4, 1.4)) as f32 / (to.length() as f32).max(2.);
        let can = (1. / car.circle).min(car.grip / (speed * speed).max(1.));
        let steer = bend / can;

        // A drift needs a long curve, and a way out of it.
        let long = |far: f32| line.bend(racer.way + far) * bend.signum() > 0.018;
        let drift = if car.now.drift != 0. {
            bend * car.now.drift > 0. && long(3.) && self.drifts && speed < most * 1.2
        } else {
            self.drifts
                && speed > car.top * 0.4
                && speed < most * 1.05
                && steer.abs() > 0.45
                && (0..8).all(|k| long(k as f32 * 4.))
        };
        let steer = if car.now.drift != 0. {
            // The same the other way round: how much to steer for this circle.
            let into = (bend.abs() / can * 1.02 - 0.35) / 0.7;
            (into * 2. - 1.) * car.now.drift
        } else {
            steer
        };
        Wish { gas: if drift { gas.max(0.) } else { gas }, steer: steer.clamp(-1., 1.), drift, back: false }
    }

    /// Back from a wall, and back onto the road when that does not help.
    fn get_free(&mut self, car: &Car, racer: &Racer, route: &Route, seconds: f32) -> Option<Wish> {
        let now = &mut self.now;
        now.lost = if racer.beside.abs() > route.width * 1.5 || racer.wrong > 1.5 { now.lost + seconds } else { 0. };
        now.stuck = if car.now.speed.abs() < 1.5 && !car.is_flying() { now.stuck + seconds } else { 0. };
        if car.now.speed > car.top * 0.5 {
            now.tries = 0;
        }
        if now.lost > 3. || now.tries > 1 && now.stuck > 1. {
            (now.lost, now.stuck, now.tries, now.backwards) = (0., 0., 0, 0.);
            return Some(Wish { back: true, ..Wish::default() });
        }
        if now.stuck > 1. && now.backwards <= 0. {
            (now.backwards, now.stuck) = (1.1, 0.);
            now.tries += 1;
        }
        if now.backwards > 0. {
            now.backwards -= seconds;
            let steer = if racer.beside > 0. { 0.7 } else { -0.7 };
            return Some(Wish { gas: -1., steer, ..Wish::default() });
        }
        None
    }
}

pub fn types(types: &mut Types) {
    types.add::<Route>().add::<Driver>().add::<Racer>();
}
