//! Everybody goes where they want to, as far as the others let them.
use super::follow::Member;
use crate::avoid::{Line, Other, choose};
use crate::{Goal, Ground, Stuck, WalkerState, flat, ground};
use agentengine_core::{Vec2, Vec3, jobs};
use agentengine_world::Entity;

/// Somebody who can be in the way.
#[derive(Clone, Copy)]
pub(super) struct Body {
    pub entity: Entity,
    pub at: Vec3,
    pub radius: f32,
    /// It is no obstacle for those who want to get to it.
    pub passing: bool,
    height: f32,
    velocity: Vec2,
    /// Where it wants to go, with length 1, or zero if it stands.
    way: Vec2,
    /// The next turn of its path.
    target: Vec2,
    /// The end of its path, or where it is if it goes nowhere.
    goal: Vec2,
    /// There are walls on both sides, with no room for people who go both ways.
    tight: bool,
    /// It has just come out of such a place.
    out: bool,
    /// There is hardly any place to step aside to.
    cramped: bool,
    /// How well it gets ahead, from 0 to 1.
    pace: f32,
    /// How slim it makes itself, from 0 to 1.
    slim: f32,
    speed: f32,
    /// It does nothing to get out of the way.
    firm: bool,
    /// `navigate` cannot push it.
    fixed: bool,
}

/// How far ahead walkers look, in seconds.
const HORIZON: f64 = 0.8;
/// Walls only matter when they are this near, in seconds.
const WALL: f64 = 0.15;
/// More neighbours than this do not change much.
const MOST: usize = 12;
/// Somebody who comes out of a door goes first until it is that many times its radius away.
const NEAR_DOOR: f64 = 10.;
/// Below this pace somebody has to give way.
const SLOW: f32 = 0.35;
/// How often those who overlap are pushed apart in a tick.
const PUSHES: usize = 4;

impl Body {
    pub fn new(entity: Entity, at: Vec3, radius: f32, height: f32, velocity: Vec3) -> Self {
        let velocity = flat(velocity);
        Self {
            entity,
            at,
            radius,
            passing: false,
            height,
            velocity,
            way: Vec2::ZERO,
            target: flat(at),
            goal: flat(at),
            tight: false,
            out: false,
            cramped: false,
            pace: 1.,
            slim: 0.,
            speed: 0.,
            firm: true,
            fixed: true,
        }
    }
    pub fn passing(self) -> Self {
        Self { passing: true, ..self }
    }
    /// Take over what is known about a walker.
    pub fn join(&mut self, member: &Member) {
        self.velocity = flat(member.walker.memory.velocity);
        self.way = member.wish.normalized();
        self.target = member.walker.ahead().first().map_or(self.target, |stop| flat(stop.at));
        self.goal = member.walker.goal.map_or(self.goal, |_| flat(member.walker.memory.planned));
        self.speed = member.walker.speed;
        self.pace = member.walker.memory.pace;
        self.slim = member.walker.memory.slim;
        self.firm = member.crossing;
        self.fixed = member.crossing || !member.walker.moves;
    }
    fn is_beside(&self, other: &Self) -> bool {
        self.at.y < other.at.y + other.height && other.at.y < self.at.y + self.height
    }
}

/// How far apart two have to stay. Where nobody can get past anybody, this shrinks after a long wait.
fn room(body: &Body, other: &Body) -> f64 {
    let room = f64::from(body.radius + other.radius);
    let slim = body.slim.max(other.slim) * 2. - 1.;
    if slim > 0. && body.cramped && other.cramped && body.way.dot(other.way) < 0.5 {
        room * (1. - 0.8 * f64::from(slim))
    } else {
        room
    }
}

/// Everybody by the square of the map where they are.
struct Squares {
    size: f64,
    order: Vec<(i32, i32, u32)>,
}

impl Squares {
    fn new(bodies: &[Body], size: f64) -> Self {
        let place = |(i, body): (usize, &Body)| {
            let at = (flat(body.at) / size).floor();
            (at.y as i32, at.x as i32, i as u32)
        };
        let mut order: Vec<_> = bodies.iter().enumerate().map(place).collect();
        order.sort_unstable();
        Self { size, order }
    }
    fn around(&self, at: Vec2, mut visit: impl FnMut(usize)) {
        let at = (at / self.size).floor();
        let (x, y) = (at.x as i32, at.y as i32);
        for row in y.saturating_sub(1)..=y.saturating_add(1) {
            let first = self.order.partition_point(|place| (place.0, place.1) < (row, x.saturating_sub(1)));
            for place in &self.order[first..] {
                if (place.0, place.1) > (row, x.saturating_add(1)) {
                    break;
                }
                visit(place.2 as usize);
            }
        }
    }
}

/// The nearest ones, in order.
fn neighbours(bodies: &[Body], squares: &Squares, member: &Member) -> Vec<u32> {
    let (i, body) = (member.body, &bodies[member.body]);
    let sought = |other: &Body| other.passing && member.walker.goal == Some(Goal::Entity(other.entity));
    let mut near: Vec<(f64, u32)> = Vec::with_capacity(MOST + 1);
    squares.around(flat(body.at), |j| {
        let other = &bodies[j];
        if i == j || !body.is_beside(other) || sought(other) {
            return;
        }
        let gap = flat(body.at).distance_to(flat(other.at)) - f64::from(body.radius + other.radius);
        if gap > f64::from(body.speed.max(1.) + other.velocity.length() as f32) * HORIZON {
            return;
        }
        let place = near.partition_point(|known| (known.0, known.1) < (gap, j as u32));
        if place < MOST {
            near.insert(place, (gap, j as u32));
            near.truncate(MOST);
        }
    });
    near.into_iter().map(|(_, j)| j).collect()
}

/// The part of getting past each other that `body` does.
fn share(body: &Body, other: &Body) -> f64 {
    if other.firm {
        return 1.;
    }
    let (stands, waits) = (body.way == Vec2::ZERO, other.way == Vec2::ZERO);
    if stands != waits {
        // Who stands steps aside if there is no other way. But not for one who wants to stand there too.
        let going = if stands { other } else { body };
        let (same, slow) = (body.goal.distance_to(other.goal) < (body.radius + other.radius).into(), going.pace < SLOW);
        let part = if same {
            1.
        } else if slow {
            0.
        } else {
            0.7
        };
        return if stands { 1. - part } else { part };
    }
    if stands {
        return 0.5;
    }
    let same = body.way.dot(other.way);
    let slow = body.pace.min(other.pace) < SLOW;
    // Two who come from both sides to the same corner do not have to pass each other.
    let far = flat(body.at).distance_to(flat(other.at));
    let meet = [body, other].iter().all(|who| flat(who.at).distance_to(who.target) < far);
    let rank = |who: &Body| if who.tight { 2 } else { u8::from(who.out) };
    let (own, others) = (rank(body), rank(other));
    if same < 0.5 && (own != others || !meet && (own > 0 || slow)) {
        // In a door there is no room to pass, so one of them has to go back. That is never the one who is in it or
        // comes out of it, because those behind it could not make room. Of two in the door it is the same one for
        // all who follow them.
        let first = |rank: u8, who: &Body| (rank, who.way.x + who.way.y * 0.1);
        let part = if own + others > 0 { 1. } else { 0.8 };
        return if first(own, body) > first(others, other) { 1. - part } else { part };
    }
    if same < -0.3 && !meet {
        return 0.5;
    }
    let order = order(body, other);
    if slow && (order - 0.5).abs() < 0.3 {
        // Whoever it is, one has to be first.
        return if body.entity.index() < other.entity.index() { 0. } else { 1. };
    }
    order
}

/// Who is nearer to where both want to go is first, and the other one waits.
fn order(body: &Body, other: &Body) -> f64 {
    let (own, others) = (flat(body.at), flat(other.at));
    let behind = |who: &Body, me: Vec2, it: Vec2| who.target.distance_to(me) - who.target.distance_to(it);
    let room = f64::from(body.radius + other.radius);
    let order = (behind(body, own, others) - behind(other, others, own)) / room;
    // Two who want to go to the same spot need a clear answer.
    let strong = if body.target.distance_to(other.target) < room { 2. } else { 0.25 };
    (0.5 + order * strong).clamp(0., 1.)
}

/// Choose a velocity for each member and move it.
pub(super) fn walk(members: &mut [Member], bodies: &mut [Body], ground: &dyn Ground, seconds: f64) {
    let fold = |by: fn(&Body) -> f32| f64::from(bodies.iter().map(by).fold(0., f32::max));
    // A fast vehicle must not make everybody a neighbour of everybody.
    let (radius, speed) = (fold(|body| body.radius), fold(|body| body.speed).max(1.));
    let squares = Squares::new(bodies, (radius * 2. + speed * 2. * HORIZON).max(0.01));
    let around = each(members, |member| {
        let near = if member.crossing { Vec::new() } else { neighbours(bodies, &squares, member) };
        let walls = if near.is_empty() { Vec::new() } else { walls(member, ground) };
        (near, walls)
    });
    for (member, (_, walls)) in members.iter_mut().zip(&around) {
        let (body, door) = (&mut bodies[member.body], &mut member.walker.memory.door);
        body.tight = is_tight(walls, body.radius);
        if body.tight {
            *door = Some(body.at);
        }
        body.cramped = body.tight;
        let since = door.map(|door| flat(body.at - door));
        *door = door.filter(|_| since.is_some_and(|since| since.length() < f64::from(body.radius) * NEAR_DOOR));
        body.out = !body.tight && door.is_some() && since.is_some_and(|since| since.dot(body.way) > 0.);
    }
    // To look for that is only worth it for somebody who has been held up for long, and for those around.
    let mut waits = vec![false; bodies.len()];
    let stuck = |member: &Member| member.walker.state == WalkerState::Stuck(Stuck::Blocked);
    for (member, (near, _)) in members.iter().zip(&around).filter(|(member, _)| stuck(member)) {
        waits[member.body] = true;
        near.iter().for_each(|j| waits[*j as usize] = true);
    }
    for member in members.iter_mut() {
        if waits[member.body] {
            bodies[member.body].cramped |= is_cramped(member, ground);
        }
        member.walker.memory.cramped = bodies[member.body].cramped;
    }
    let bodies = &*bodies;
    let numbers: Vec<usize> = (0..members.len()).collect();
    let chosen = each(&numbers, |i| velocity(&members[*i], bodies, &around[*i].0, &around[*i].1, seconds));
    // Where they come to if nobody is in the way, by the number of their body.
    let mut places: Vec<Vec3> = bodies.iter().map(|body| body.at + space(body.velocity) * seconds).collect();
    for (member, velocity) in members.iter().zip(&chosen) {
        places[member.body] = match (member.crossing, member.walker.moves) {
            (true, _) => member.to,
            (_, true) => member.at + space(*velocity) * seconds,
            _ => places[member.body],
        };
    }
    for _ in 0..PUSHES {
        let pushed = each(&numbers, |i| push(members[*i].body, bodies, &around[*i].0, &places));
        for (member, push) in members.iter().zip(pushed) {
            places[member.body] += space(push);
        }
    }
    let squeezes = each(&numbers, |i| {
        let own = members[*i].body;
        bodies[own].slim > 0.
            && around[*i].0.iter().any(|j| {
                let other = &bodies[*j as usize];
                flat(places[own] - places[*j as usize]).length() < f64::from(bodies[own].radius + other.radius) * 0.97
            })
    });
    let version = ground.version();
    let ends = each(members, |member| {
        let to = places[member.body];
        let still = to == member.at && (member.walker.memory.version == version || member.walker.goal.is_some());
        if member.crossing || !member.walker.moves || still {
            return member.to;
        }
        ground.slide(member.at, to, member.walker.radius)
    });
    for (((member, velocity), end), squeezes) in members.iter_mut().zip(chosen).zip(ends).zip(squeezes) {
        member.walker.memory.squeezes = squeezes;
        if member.walker.goal.is_none() {
            member.walker.memory.version = version;
        }
        if member.crossing {
            member.walker.memory.velocity = member.walker.wanted;
            member.heading = member.walker.wanted;
        } else {
            member.to = end;
            member.walker.wanted = space(velocity);
            if member.walker.moves {
                member.walker.memory.velocity = space(velocity);
            }
            // One who hardly moves does not turn around for that.
            if velocity.length() > f64::from(member.walker.speed) * 0.2 {
                member.heading = space(velocity);
            }
        }
    }
}

/// A few members are not worth waking other threads up for.
fn each<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync + Send) -> Vec<R> {
    if items.len() < 64 { items.iter().map(work).collect() } else { jobs::map(items, work) }
}

fn space(map: Vec2) -> Vec3 {
    ground(map, 0.)
}

/// The walls near a member: the direction away from each, and the gap.
fn walls(member: &Member, ground: &dyn Ground) -> Vec<(Vec2, f64)> {
    let mut walls = Vec::new();
    let within = (member.walker.speed * WALL as f32).max(member.walker.radius * 5.);
    ground.walls(member.at, member.walker.radius, within, &mut |away, gap| walls.push((away, f64::from(gap.max(0.)))));
    walls
}
fn is_tight(walls: &[(Vec2, f64)], radius: f32) -> bool {
    let faces = |(i, a): (usize, &(Vec2, f64))| {
        walls[..i].iter().any(|b| a.0.dot(b.0) < -0.7 && a.1 + b.1 < f64::from(radius) * 5.)
    };
    walls.iter().enumerate().any(faces)
}

/// In front of a door five of eight ways are free, and where two alleys cross only four.
fn is_cramped(member: &Member, ground: &dyn Ground) -> bool {
    let far = f64::from(member.walker.radius) * 2.;
    let (one, half) = (far as f32, (far * std::f64::consts::FRAC_1_SQRT_2) as f32);
    let ways =
        [(one, 0.), (half, half), (0., one), (-half, half), (-one, 0.), (-half, -half), (0., -one), (half, -half)];
    let free =
        |(x, y): &(f32, f32)| ground.is_clear(member.at, member.at + space(Vec2::new(*x, *y)), member.walker.radius);
    ways.iter().filter(|way| free(way)).count() <= 4
}

/// Two who meet face to face would both stop, because neither knows on which side to pass. So each keeps to the side
/// where it is, and to the right if it is on none. Positive is right. The same for one that does not give way, such as an
/// obstacle, but only straight ahead: anywhere else one side is shorter anyway.
fn beside(body: &Body, other: &Body, already: f64) -> f64 {
    let way = flat(other.at - body.at);
    let far = way.length();
    let (left, room) = (body.way.x() * way.y() - body.way.y() * way.x(), f64::from(body.radius + other.radius));
    let meets = way.dot(other.way) <= far * -0.7 || (other.firm && left.abs() < room * 0.3);
    if already != 0. || far < 1e-4 || way.dot(body.way) < far * 0.7 || !meets {
        return already;
    }
    if left > room * -0.25 { 0.35 } else { -0.35 }
}

/// The velocity that a member takes in this tick.
fn velocity(member: &Member, bodies: &[Body], near: &[u32], walls: &[(Vec2, f64)], seconds: f64) -> Vec2 {
    let (walker, body) = (&member.walker, &bodies[member.body]);
    if member.crossing {
        return Vec2::ZERO;
    }
    let speed = f64::from(walker.speed);
    let own = body.velocity;
    let mut best = member.wish;
    if !near.is_empty() {
        let mut lines = Vec::with_capacity(near.len() + 8);
        lines.extend(walls.iter().map(|(away, gap)| Line::wall(*away, *gap, WALL)));
        let (mut aside, mut queue) = (0f64, false);
        for other in near.iter().map(|j| &bodies[*j as usize]) {
            aside = beside(body, other, aside);
            let share = share(body, other);
            queue |= share > 0.8;
            // Who need not get out of the way still does not run into somebody.
            let horizon = HORIZON * (share * 2.).clamp(0.1, 1.);
            // Make room for one who goes first, even if it cannot go yet.
            let others = if share > 0.99 && !other.firm && body.way.dot(other.way) < 0.5 {
                other.way * f64::from(other.speed)
            } else {
                other.velocity
            };
            let seen = Other {
                way: flat(other.at - body.at),
                closing: own - others,
                radius: room(body, other),
                share: share.max(0.3),
            };
            lines.push(Line::other(&seen, own, horizon, seconds.max(0.05)));
            if others != other.velocity {
                let seen = Other { closing: own - other.velocity, share: 0.5, ..seen };
                lines.push(Line::other(&seen, own, 0.1, seconds.max(0.05)));
            }
        }
        // When nothing goes any more, a turn to the right makes all go around in a circle.
        let aside = if aside == 0. && !queue { 0.8 * (1. - f64::from(walker.memory.pace)) } else { aside };
        let wish = member.wish + Vec2::new(body.way.y, -body.way.x) * (aside * member.wish.length());
        best = choose(&lines, walls.len(), wish, speed);
    }
    // How fast a physics engine lets it go is not up to its legs.
    let from = if walker.moves { own } else { member.wanted };
    let change = best - from;
    let most = f64::from(walker.acceleration) * seconds;
    if walker.state == WalkerState::Idle && best == Vec2::ZERO && from.length() <= most {
        return Vec2::ZERO;
    }
    from + change.limit_length(most)
}

/// How far somebody has to move so that it overlaps nobody.
fn push(own: usize, bodies: &[Body], near: &[u32], places: &[Vec3]) -> Vec2 {
    let body = &bodies[own];
    if body.fixed {
        return Vec2::ZERO;
    }
    let (mut push, mut count) = (Vec2::ZERO, 0);
    for j in near.iter().map(|j| *j as usize) {
        let way = flat(places[own] - places[j]);
        let (far, room) = (way.length(), room(body, &bodies[j]));
        if far >= room {
            continue;
        }
        // On the same spot, the first one goes to the right.
        let side = if own < j { 1. } else { -1. };
        let out = if far > 1e-4 { way / far } else { Vec2::new(side, 0.) };
        push += out * ((room - far) * if bodies[j].fixed { 1. } else { 0.5 });
        count += 1;
    }
    // Pushed from many sides at once, all of it would be too much.
    if count > 1 { push / f64::from(count).sqrt() } else { push }
}
