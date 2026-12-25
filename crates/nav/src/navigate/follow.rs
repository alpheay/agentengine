//! Which way each walker wants to go, without a thought about the others.
use super::{Event, Happened};
use crate::walker::from_map;
use crate::{Goal, Ground, NoPath, Path, Stuck, Walker, WalkerState, flat};
use agentengine_core::{Vec2, Vec3};
use agentengine_world::Entity;
use std::collections::BTreeMap;

/// A walker while it is out of the world.
pub(super) struct Member {
    pub entity: Entity,
    /// Its number among all who can be in the way.
    pub body: usize,
    pub walker: Walker,
    /// Its place before and after this tick.
    pub at: Vec3,
    pub to: Vec3,
    /// The velocity that it would have if it was alone, seen from above.
    pub wish: Vec2,
    /// What it wanted in the last tick.
    pub wanted: Vec2,
    /// It is on a link, where the ground does not matter and nobody is in the way.
    pub crossing: bool,
    /// Where it looks, or zero.
    pub heading: Vec3,
}

/// After so many seconds without a path it looks for one again.
const RETRY: f32 = 1.;
/// How long it takes to believe that a walker is held up, in seconds.
const PACE: f64 = 0.5;
/// Whoever is so near to the place nearest to its goal is there, in metres.
const NEARLY: f64 = 0.05;
/// So many ticks pass between two looks at whether the way is still free.
const LOOK: u32 = 8;
/// After so many seconds without getting nearer, being one step beside a corner is being there.
const TURNS_BACK: f32 = 0.5;

impl Member {
    pub fn new(entity: Entity, body: usize, walker: Walker, at: Vec3) -> Self {
        let wanted = flat(if walker.memory.flat { from_map(walker.wanted) } else { walker.wanted });
        Self { entity, body, walker, at, to: at, wish: Vec2::ZERO, wanted, crossing: false, heading: Vec3::ZERO }
    }
    fn is_crossing(&self) -> bool {
        matches!(self.walker.state, WalkerState::Link { waiting: false, .. })
    }
    fn tell(&self, happened: Happened, events: &mut Vec<Event>) {
        events.push(Event { entity: self.entity, happened });
    }
    fn give_up(&mut self, why: Stuck, events: &mut Vec<Event>) {
        if self.walker.state != WalkerState::Stuck(why) {
            self.walker.state = WalkerState::Stuck(why);
            self.tell(Happened::Stuck(why), events);
        }
    }
    /// Forget the way.
    fn lose(&mut self) {
        self.walker.memory.stops.clear();
        self.walker.memory.next = 0;
    }

    /// Look at the goal, and whether a new path is needed.
    fn look(&mut self, goal: Option<(Vec3, f32)>, version: u64, seconds: f64, events: &mut Vec<Event>) {
        if self.is_crossing() {
            return;
        }
        let Some(wanted) = self.walker.goal else {
            self.lose();
            self.walker.state = WalkerState::Idle;
            (self.walker.memory.goal, self.walker.memory.near) = (None, None);
            self.walker.memory.queued = 0;
            return;
        };
        let Some((goal, _)) = goal else {
            self.lose();
            (self.walker.memory.queued, self.walker.memory.near) = (0, None);
            self.give_up(Stuck::GoalGone, events);
            return;
        };
        let far = self.far(goal);
        let memory = &mut self.walker.memory;
        let begin = memory.goal != Some(wanted) || self.walker.state == WalkerState::Idle;
        // A goal that is far away can move more before that matters.
        let slack = if matches!(wanted, Goal::Entity(_)) { 0.1 + far * 0.1 } else { 0. };
        let moved = memory.planned.distance_to(goal) > slack;
        let again = match self.walker.state {
            // It stays until it is pushed away, or until the goal goes on.
            WalkerState::Arrived => far > f64::from(memory.hold + self.walker.radius.max(0.2) * 1.5),
            WalkerState::Stuck(Stuck::NoPath(_) | Stuck::GoalGone) => {
                memory.stalled += seconds as f32;
                memory.stalled >= RETRY || memory.version != version || moved && memory.near.is_some()
            }
            _ => moved || memory.version != version,
        };
        if begin || again && self.walker.state == WalkerState::Arrived {
            self.lose();
            self.walker.state = WalkerState::Planning;
            let memory = &mut self.walker.memory;
            (memory.goal, memory.queued) = (Some(wanted), memory.queued.max(1));
            (memory.stalled, memory.nearest, memory.pace, memory.near) = (0., None, 1., None);
        } else if again {
            memory.queued = memory.queued.max(1);
        }
    }

    fn far(&self, point: Vec3) -> f64 {
        flat(self.at).distance_to(flat(point))
    }

    /// Take the way to the goal, or the one to the place nearest to it if there is none.
    fn take(
        &mut self,
        path: Result<Path, NoPath>,
        near: Option<Path>,
        goal: Vec3,
        version: u64,
        events: &mut Vec<Event>,
    ) {
        if let (Err(why), Some(end)) = (&path, near.as_ref().and_then(|path| path.stops.last())) {
            // It stands there already, or beside others who do.
            let hold = if matches!(self.walker.state, WalkerState::Stuck(Stuck::NoPath(_)))
                && self.walker.memory.near.is_some()
            {
                self.walker.memory.hold + self.walker.radius.max(0.2) * 1.5
            } else {
                0.1
            };
            self.walker.memory.near = Some(*why);
            if self.far(end.at) <= f64::from(hold) {
                let memory = &mut self.walker.memory;
                (memory.queued, memory.planned, memory.version, memory.stalled) = (0, goal, version, 0.);
                self.lose();
                return self.give_up(Stuck::NoPath(*why), events);
            }
        } else {
            self.walker.memory.near = None;
        }
        let path = path.or_else(|why| near.ok_or(why));
        let memory = &mut self.walker.memory;
        if memory.planned != goal || memory.version != version {
            memory.nearest = None;
        }
        (memory.queued, memory.planned, memory.version) = (0, goal, version);
        match path {
            Ok(path) => {
                memory.next = 1.min(path.stops.len() as u32 - 1);
                memory.stops = path.stops;
                // One who is held up by others stays so with a new path.
                if self.walker.state != WalkerState::Stuck(Stuck::Blocked) {
                    if matches!(self.walker.state, WalkerState::Stuck(_)) {
                        (self.walker.memory.stalled, self.walker.memory.pace) = (0., 1.);
                    }
                    self.walker.state = self.walker.on_the_way();
                }
            }
            Err(why) => {
                memory.stalled = 0.;
                self.lose();
                self.give_up(Stuck::NoPath(why), events);
            }
        }
    }
}

/// Find paths for those who need one, for as long as there is work left. Who has waited longest is first.
pub(super) fn plan(
    members: &mut [Member],
    goals: &[Option<(Vec3, f32)>],
    ground: &dyn Ground,
    seconds: f64,
    most: u32,
    events: &mut Vec<Event>,
) {
    let version = ground.version();
    let mut queue = Vec::new();
    for (i, member) in members.iter_mut().enumerate() {
        member.look(goals[i], version, seconds, events);
        let queued = &mut member.walker.memory.queued;
        if *queued > 0 {
            queue.push((u32::MAX - *queued, i));
            *queued += 1;
        }
    }
    queue.sort_unstable();
    let (mut work, mut found) = (0, false);
    let mut done = vec![false; queue.len()];
    for first in 0..queue.len() {
        if done[first] {
            continue;
        }
        // One search in each tick, or nobody would ever get anywhere.
        if work >= most && first > 0 {
            break;
        }
        // All who go to the same place can share one search.
        let leader = &members[queue[first].1].walker;
        let Some((goal, _)) = goals[queue[first].1] else { continue };
        let costs = leader.costs.clone();
        let group: Vec<usize> = (first..queue.len())
            .filter(|i| !done[*i])
            .filter(|i| {
                let (member, place) = (&members[queue[*i].1], goals[queue[*i].1]);
                place.is_some_and(|(at, _)| at == goal) && member.walker.costs == costs
            })
            .collect();
        let starts: Vec<(Vec3, f32)> =
            group.iter().map(|i| &members[queue[*i].1]).map(|member| (member.at, member.walker.radius)).collect();
        let paths = ground.find_paths(&starts, goal, &costs, &mut work, most);
        for (i, path) in group.into_iter().zip(paths) {
            done[i] = true;
            let member = &mut members[queue[i].1];
            let mut near = None;
            if member.walker.approach
                && let Err(why) = path
                && why != NoPath::NoStart
            {
                if work >= most && found {
                    continue; // It stays in the queue.
                }
                near = ground.find_nearest(member.at, goal, member.walker.radius, &costs, &mut work);
            }
            found = true;
            member.take(path, near, goal, version, events);
        }
    }
}

/// Who is on a link: where it leads to, where they are and how wide.
type Busy = BTreeMap<String, Vec<(Vec3, Vec3, f32)>>;

/// Go on along the paths.
pub(super) fn follow(
    members: &mut [Member],
    goals: &[Option<(Vec3, f32)>],
    ground: &dyn Ground,
    seconds: f64,
    events: &mut Vec<Event>,
) {
    let mut busy = Busy::new();
    for member in members.iter().filter(|member| member.is_crossing()) {
        if let ([_, end, ..], WalkerState::Link { name, .. }) = (member.walker.ahead(), &member.walker.state) {
            busy.entry(name.clone()).or_default().push((end.at, member.at, member.walker.radius));
        }
    }
    for (i, member) in members.iter_mut().enumerate() {
        member.go_on(goals[i], ground, seconds, i as u32, &mut busy, events);
        member.breathe(seconds);
    }
    settle(members, goals, events);
}

impl Member {
    fn go_on(
        &mut self,
        goal: Option<(Vec3, f32)>,
        ground: &dyn Ground,
        seconds: f64,
        number: u32,
        busy: &mut Busy,
        events: &mut Vec<Event>,
    ) {
        if self.is_crossing() {
            return self.cross(seconds, events);
        }
        if self.walker.memory.stops.is_empty() || self.walker.state == WalkerState::Arrived {
            return;
        }
        self.walker.memory.ticks = self.walker.memory.ticks.wrapping_add(1);
        let mut looks = self.walker.memory.ticks.wrapping_add(number).is_multiple_of(LOOK);
        let (speed, radius) = (f64::from(self.walker.speed), self.walker.radius);
        let step = speed * seconds;
        // Turn to the next corner as soon as nothing is in between.
        while let [here, next, ..] = self.walker.ahead()
            && here.link.is_none()
        {
            let far = self.far(here.at);
            // Who comes past a corner a little beside it, and cannot see the next one from there, would turn back for ever.
            let near = far <= 0.02 || self.walker.memory.stalled > TURNS_BACK && far <= step;
            looks |= far < f64::from(radius) * 2. + speed * 0.25;
            if !near && !(looks && self.can_skip(here.at, next.at, ground)) {
                break;
            }
            self.walker.memory.next += 1;
        }
        let [here, rest @ ..] = self.walker.ahead() else { return };
        let (target, link, last) = (here.at, here.link.clone(), rest.is_empty());
        let end = rest.first().map(|stop| stop.at);
        let mut target = target;
        if let (Some(end), None, true) = (end, &link, looks && ground.is_flat()) {
            // The path goes through the middle of cells. Cut the corner if there is room.
            let cuts = [0.5, 0.25, 0.125].map(|part| target.lerp(end, part));
            target = cuts.into_iter().find(|cut| self.can_skip(target, *cut, ground)).unwrap_or(target);
        }
        let mut far = self.far(target);
        if looks && far > step && !ground.is_clear(self.at, target, radius) {
            // It was pushed away from its path, or something is in the way that was not there before.
            self.walker.memory.queued = self.walker.memory.queued.max(1);
        }
        let mut slow = f64::INFINITY;
        if let (Some(name), Some(end)) = (link, end) {
            let found = ground.link(&name);
            let waits = found.is_some_and(|link| link.wait);
            if far <= (f64::from(radius) * 0.5).max(step) {
                let waited = matches!(self.walker.state, WalkerState::Link { .. });
                if waits && !(waited && self.walker.memory.cross) {
                    if !waited {
                        self.walker.state = WalkerState::Link { name: name.clone(), waiting: true };
                        self.tell(Happened::WaitsAtLink(name), events);
                    }
                    (self.walker.memory.cross, self.walker.memory.stalled) = (false, 0.);
                    return;
                }
                // One after the other, and not from both ends at once.
                let on_it = busy.entry(name.clone()).or_default();
                let free = on_it
                    .iter()
                    .all(|(to, at, other)| *to == end && at.distance_to(self.at) > f64::from(radius + other));
                if free {
                    on_it.push((end, self.at, radius));
                    self.walker.memory.cross = false;
                    self.walker.state = WalkerState::Link { name: name.clone(), waiting: false };
                    self.tell(Happened::TookLink(name), events);
                    return self.cross(seconds, events);
                }
                far = 0.;
            } else if matches!(self.walker.state, WalkerState::Link { .. }) {
                // Others have pushed it away.
                self.walker.state = self.walker.on_the_way();
            }
            if waits {
                slow = far;
            }
        } else if last {
            // Whoever follows somebody stops in front of them.
            let edge = goal.filter(|_| matches!(self.walker.goal, Some(Goal::Entity(_))));
            let room = edge.map_or(0., |(_, other)| f64::from(other + radius));
            let left = if room > 0. { self.far(edge.map_or(target, |edge| edge.0)) - room } else { far };
            let high = self.walker.height.max(0.5);
            slow = left - f64::from(self.walker.reach) * 0.5;
            if let Some(why) = self.walker.memory.near {
                // Near enough to the goal itself is near enough here too, although it cannot get to it.
                let left = goal.map_or(far, |(at, other)| {
                    self.far(at) - f64::from(other) - f64::from(edge.map_or(0., |_| radius))
                });
                let there = left <= f64::from(self.walker.reach)
                    && goal.is_some_and(|goal| (self.at.y - goal.0.y).abs() <= high);
                if far <= NEARLY || there {
                    return self.halt(target, why, events);
                }
                slow = far;
            } else if left <= f64::from(self.walker.reach).max(0.01) && (self.at.y - target.y).abs() <= high {
                return self.arrive(goal, events);
            }
        }
        self.walker.memory.cross = false;
        // Fast enough, but not so fast that it cannot stop in time.
        let brake = (1.6 * f64::from(self.walker.acceleration) * slow.max(0.)).sqrt().min(slow.max(0.) / seconds);
        let way = flat(target - self.at);
        let wish = speed.min(brake);
        self.wish = if far > 1e-4 { way * (wish / far) } else { Vec2::ZERO };
        self.watch(wish, seconds, events);
    }

    /// Whether it can go straight to `next` instead of first to `corner`, and that does not cost more.
    fn can_skip(&self, corner: Vec3, next: Vec3, ground: &dyn Ground) -> bool {
        let price = |from: Vec3, to: Vec3| ground.straight(from, to, self.walker.radius, &self.walker.costs);
        let Some(direct) = price(self.at, next) else { return false };
        let around = || Some(price(self.at, corner)? + price(corner, next)?);
        around().is_none_or(|around| direct <= around * 1.0001)
    }

    /// Notice when it does not get ahead.
    fn watch(&mut self, wish: f64, seconds: f64, events: &mut Vec<Event>) {
        let walker = &mut self.walker;
        let moved = walker.memory.seen.map_or(Vec2::ZERO, |seen| flat(self.at - seen)) / seconds;
        let ahead = if wish > 0. { moved.dot(self.wish) / (wish * wish) } else { 0. };
        let weight = (seconds / PACE).min(1.) as f32;
        walker.memory.pace += (ahead.clamp(-1., 1.) as f32 - walker.memory.pace) * weight;
        // Back and forth is not nearer.
        let mut left = 0.;
        walker.ahead().iter().fold(self.at, |from, stop| {
            left += flat(from).distance_to(flat(stop.at)) as f32;
            stop.at
        });
        if walker.memory.nearest.is_none_or(|nearest| left < nearest - walker.radius * 0.5) {
            (walker.memory.nearest, walker.memory.stalled) = (Some(left), 0.);
            if walker.state == WalkerState::Stuck(Stuck::Blocked) {
                walker.state = walker.on_the_way();
            }
        } else {
            walker.memory.stalled += seconds as f32;
            if walker.memory.stalled > walker.patience {
                self.give_up(Stuck::Blocked, events);
            }
        }
    }

    /// Nobody should be held up for ever where there is no room to get past each other. After a few seconds in such a
    /// place, people turn sideways.
    fn breathe(&mut self, seconds: f64) {
        let Walker { state, memory, .. } = &mut self.walker;
        if *state == WalkerState::Stuck(Stuck::Blocked) && memory.cramped {
            memory.slim = (memory.slim + seconds as f32 / 4.).min(1.);
        } else if !memory.squeezes {
            memory.slim = (memory.slim - seconds as f32).max(0.);
        }
    }

    fn arrive(&mut self, goal: Option<(Vec3, f32)>, events: &mut Vec<Event>) {
        self.walker.memory.hold = goal.map_or(0., |(goal, _)| self.far(goal) as f32);
        self.walker.memory.queued = 0;
        self.lose();
        self.walker.state = WalkerState::Arrived;
        self.tell(Happened::Arrived, events);
    }

    /// Wait at the place nearest to the goal, or beside others who do.
    fn halt(&mut self, place: Vec3, why: NoPath, events: &mut Vec<Event>) {
        self.walker.memory.hold = self.far(place) as f32;
        (self.walker.memory.queued, self.walker.memory.stalled) = (0, 0.);
        self.lose();
        self.give_up(Stuck::NoPath(why), events);
    }

    /// Go straight to the other end of a link.
    fn cross(&mut self, seconds: f64, events: &mut Vec<Event>) {
        let step = f64::from(self.walker.speed) * seconds;
        let Some(end) = self.walker.ahead().get(1).map(|stop| stop.at) else {
            self.walker.state = self.walker.on_the_way();
            return;
        };
        self.crossing = true;
        let way = end - self.at;
        let far = way.length();
        self.walker.wanted = if far > 0. { way * (step.min(far) / far / seconds) } else { Vec3::ZERO };
        let near = if self.walker.moves { step } else { step.max(f64::from(self.walker.radius) * 0.5) };
        if self.walker.moves {
            self.to = if far <= step { end } else { self.at + way * (step / far) };
        }
        if far <= near {
            let on = self.walker.on_the_way();
            if let WalkerState::Link { name, .. } = std::mem::replace(&mut self.walker.state, on) {
                self.tell(Happened::LeftLink(name), events);
            }
            self.walker.memory.next += 1;
            (self.walker.memory.stalled, self.walker.memory.nearest, self.walker.memory.pace) = (0., None, 1.);
        }
    }
}

/// Not everybody can stand on the same point. Who touches somebody that has arrived there, and gets no nearer, has
/// arrived too.
fn settle(members: &mut [Member], goals: &[Option<(Vec3, f32)>], events: &mut Vec<Event>) {
    settle_near(members, goals, events);
    let key = |goal: Vec3| goal.to_array().map(f32::to_bits);
    let is_last = |member: &Member| member.walker.ahead().len() == 1 && member.walker.ahead()[0].link.is_none();
    // Who is there, and how much ground they need around each goal.
    let mut there = Vec::new();
    let mut areas: BTreeMap<[u32; 3], f64> = BTreeMap::new();
    for (i, member) in members.iter().enumerate() {
        if let (WalkerState::Arrived, Some((goal, room))) = (&member.walker.state, goals[i]) {
            there.push((i, goal));
            *areas.entry(key(goal)).or_insert(f64::from(room * room)) +=
                f64::from(member.walker.radius * member.walker.radius);
        }
    }
    if there.is_empty() {
        return;
    }
    for i in 0..members.len() {
        let member = &members[i];
        let Some((goal, _)) = goals[i] else { continue };
        if !matches!(member.walker.state, WalkerState::Moving | WalkerState::Stuck(Stuck::Blocked)) || !is_last(member)
        {
            continue;
        }
        let radius = f64::from(member.walker.radius);
        // The radius of the crowd, if it stands as close as circles usually do.
        let area = areas.get(&key(goal)).copied().unwrap_or(0.) + radius * radius;
        let (crowd, far) = ((area / 0.7).sqrt() + radius * 0.35, member.far(goal));
        // In a narrow place they cannot stand around the goal.
        let held = member.walker.memory.pace < 0.3 && (far < crowd * 1.5 || member.walker.memory.stalled > 1.5);
        let slack = if far <= crowd { 1.3 } else { 1.15 };
        if !held && far > crowd {
            continue;
        }
        let touches = there.iter().any(|(other, its)| {
            let other = &members[*other];
            let both = radius + f64::from(other.walker.radius);
            // Two goals that are nearer than that are as good as one.
            member.far(other.at) < both * slack
                && flat(goal).distance_to(flat(*its)) < both
                && (member.at.y - other.at.y).abs() < member.walker.height
        });
        if touches {
            members[i].arrive(goals[i], events);
            members[i].wish = Vec2::ZERO;
        }
    }
}

/// The same for those who can only get near their goal.
fn settle_near(members: &mut [Member], goals: &[Option<(Vec3, f32)>], events: &mut Vec<Event>) {
    let stands = |member: &Member| {
        matches!(member.walker.state, WalkerState::Stuck(Stuck::NoPath(_))) && member.walker.memory.near.is_some()
    };
    let there: Vec<_> =
        (0..members.len()).filter(|i| stands(&members[*i])).filter_map(|i| Some((i, goals[i]?.0))).collect();
    for i in 0..if there.is_empty() { 0 } else { members.len() } {
        let member = &members[i];
        let ([last], Some((goal, _)), Some(why)) = (member.walker.ahead(), goals[i], member.walker.memory.near) else {
            continue;
        };
        if member.walker.memory.pace > 0.3 {
            continue;
        }
        let touches = there.iter().any(|(other, its)| {
            let other = &members[*other];
            let both = f64::from(member.walker.radius + other.walker.radius);
            member.far(other.at) < both * 1.3
                && flat(goal).distance_to(flat(*its)) < both
                && (member.at.y - other.at.y).abs() < member.walker.height
        });
        if touches {
            let last = last.at;
            members[i].halt(last, why, events);
            members[i].wish = Vec2::ZERO;
        }
    }
}
