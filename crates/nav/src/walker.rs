//! Somebody who walks to a goal, as a component.
use crate::{Costs, NoPath, Stop, ground};
use agentengine_core::{Fault, Vec2, Vec3};
use agentengine_reflect::{Component, Reflect};
use agentengine_world::Entity;
use std::fmt;

/// Where a walker wants to go.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub enum Goal {
    /// A place. In a flat game its Z is not used.
    Point(Vec3),
    /// Up to another entity, wherever it goes.
    Entity(Entity),
}

impl From<Vec3> for Goal {
    fn from(point: Vec3) -> Self {
        Self::Point(point)
    }
}
impl From<Vec2> for Goal {
    fn from(point: Vec2) -> Self {
        Self::Point(Vec3::new(point.x, point.y, 0.))
    }
}
impl From<Entity> for Goal {
    fn from(entity: Entity) -> Self {
        Self::Entity(entity)
    }
}

/// What a walker is doing.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
pub enum WalkerState {
    /// It has no goal.
    #[default]
    Idle,
    /// It has a goal and waits for its first path to it.
    Planning,
    Moving,
    /// It is on a link, or stands in front of one that waits for [`Walker::cross`].
    Link {
        name: String,
        waiting: bool,
    },
    /// It is at its goal, or as near as the others there let it. It goes on when the goal moves away.
    Arrived,
    /// It does not get any nearer. It keeps trying, so this can end by itself.
    Stuck(Stuck),
    /// There is no path to its goal, for this reason, so it goes as near as it can. There it is `Stuck` until a way
    /// opens. Only with [`Walker::approach`].
    Approaching(NoPath),
}

/// Why a walker does not get to its goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Stuck {
    /// There is no path.
    NoPath(NoPath),
    /// Others are in the way, for longer than the `patience` of the walker.
    Blocked,
    /// The entity that it follows is gone or has no transform.
    GoalGone,
}

impl fmt::Display for Stuck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPath(why) => why.fmt(f),
            Self::Blocked => f.write_str("others are in the way"),
            Self::GoalGone => f.write_str("the entity that it follows is gone or has no transform"),
        }
    }
}

impl From<Stuck> for Fault {
    fn from(why: Stuck) -> Self {
        let fix = match why {
            Stuck::NoPath(why) => why.fix(),
            Stuck::Blocked => "wait, move those who stand in the way, make the way wider, or choose another goal",
            Stuck::GoalGone => "give it another goal, or call `stop`",
        };
        Fault::new(why.to_string()).fix(fix)
    }
}

/// Somebody who walks to a goal along a path and around others. [`navigate`](crate::navigate()) moves all of them.
///
/// It needs a `Transform` or a `Transform2`, whose position is at its feet, and no parent except
/// one at the origin. The defaults suit a person, in metres and seconds.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Walker {
    /// Set it with [`go`](Self::go), or by hand at any time.
    pub goal: Option<Goal>,
    #[reflect(min = 0)]
    pub speed: f32,
    /// How much faster or slower it can get in a second.
    #[reflect(min = 0)]
    pub acceleration: f32,
    /// How much room it takes. The ground should be made for a radius that is not smaller.
    #[reflect(min = 0)]
    pub radius: f32,
    /// Others are only in its way if they are not above or below it.
    #[reflect(min = 0)]
    pub height: f32,
    /// How near it has to get: to a point, or to the edge of an entity.
    #[reflect(min = 0)]
    pub reach: f32,
    /// Whether `navigate` changes the transform. If not, the game moves the walker with the velocity `wanted`, for
    /// example with a physics engine.
    pub moves: bool,
    /// How fast it turns to where it goes, in degrees per second. Only for a `Transform`, and only if it `moves`.
    #[reflect(min = 0)]
    pub turn: f32,
    /// How far the position of its transform is above its feet.
    pub lift: f32,
    /// After so many seconds without getting nearer it is stuck. Then it squeezes past others, but only where there is
    /// no room to step aside.
    #[reflect(min = 0)]
    pub patience: f32,
    /// Whether it goes as near as it can when there is no way to its goal, and waits there until one opens. If not, it
    /// stops where it is.
    #[reflect(added)]
    pub approach: bool,
    /// What areas and links cost for this one, if that is not what they cost for all. `inf` forbids one.
    pub costs: Costs,
    #[reflect(live)]
    pub state: WalkerState,
    /// The velocity that `navigate` has chosen for this tick.
    #[reflect(live)]
    pub wanted: Vec3,
    /// What `navigate` remembers between two ticks.
    #[reflect(memory)]
    pub memory: Memory,
}

/// What [`navigate`](crate::navigate()) remembers about a walker.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default)]
pub struct Memory {
    /// The way to `planned`, on the ground and never flat. Before `next` it is done.
    pub(crate) stops: Vec<Stop>,
    pub(crate) next: u32,
    /// The goal and the place where it was when the path was found.
    pub(crate) goal: Option<Goal>,
    pub(crate) planned: Vec3,
    /// The version of the ground at that time.
    pub(crate) version: u64,
    /// For so many ticks it has been waiting for a path, or 0 if it needs none.
    pub(crate) queued: u32,
    /// For so many ticks it has been on the way.
    pub(crate) ticks: u32,
    /// How well it gets ahead: 1 is as fast as it can.
    pub(crate) pace: f32,
    /// The shortest rest of the way so far, and for how many seconds it has not got any shorter.
    pub(crate) nearest: Option<f32>,
    pub(crate) stalled: f32,
    /// How slim it makes itself to squeeze past somebody, from 0 to 1, and whether it is doing so.
    pub(crate) slim: f32,
    pub(crate) squeezes: bool,
    /// It is held up where there is hardly any place to step aside to.
    pub(crate) cramped: bool,
    /// Where it was last between two walls, as long as that is near.
    pub(crate) door: Option<Vec3>,
    /// How far from its goal, or from the place nearest to it, it stands.
    pub(crate) hold: f32,
    /// Where it was, and how fast.
    pub(crate) seen: Option<Vec3>,
    pub(crate) velocity: Vec3,
    /// The game has let it take the link.
    pub(crate) cross: bool,
    /// Its place is in a flat game.
    pub(crate) flat: bool,
    /// The way leads only near the goal, because there is none to it.
    #[reflect(added)]
    pub(crate) near: Option<NoPath>,
}

impl Default for Walker {
    fn default() -> Self {
        Self {
            goal: None,
            speed: 3.,
            acceleration: 15.,
            radius: 0.4,
            height: 1.8,
            reach: 0.1,
            moves: true,
            turn: 540.,
            lift: 0.,
            patience: 4.,
            approach: false,
            costs: Costs::new(),
            state: WalkerState::Idle,
            wanted: Vec3::ZERO,
            memory: Memory::default(),
        }
    }
}

impl Walker {
    /// Somebody who stands still until it gets a goal.
    pub fn new(speed: f32, radius: f32) -> Self {
        Self { speed, radius, ..Self::default() }
    }
    /// The same walker with a goal.
    pub fn with_goal(mut self, goal: impl Into<Goal>) -> Self {
        self.go(goal);
        self
    }
    /// Go to a `Vec3`, in a flat game to a `Vec2`, or after an `Entity`.
    pub fn go(&mut self, goal: impl Into<Goal>) {
        self.goal = Some(goal.into());
    }
    /// Forget the goal and stand still. A link is still crossed to its end.
    pub fn stop(&mut self) {
        self.goal = None;
    }
    /// Let it take the link in front of which it waits.
    pub fn cross(&mut self) {
        self.memory.cross = true;
    }
    /// While it walks: to its goal, or only near it.
    pub(crate) fn on_the_way(&self) -> WalkerState {
        self.memory.near.map_or(WalkerState::Moving, WalkerState::Approaching)
    }
    pub fn has_arrived(&self) -> bool {
        self.state == WalkerState::Arrived
    }
    /// The rest of its way, from the next turn to the goal.
    pub fn path(&self) -> impl Iterator<Item = Vec3> + '_ {
        let flat = self.memory.flat;
        self.ahead().iter().map(move |stop| if flat { on_map(stop.at) } else { stop.at })
    }
    pub(crate) fn ahead(&self) -> &[Stop] {
        self.memory.stops.get(self.memory.next as usize..).unwrap_or(&[])
    }
}

/// Something that walkers go around, but that `navigate` does not move: a player, a vehicle, a crate. It needs a
/// `Transform` or `Transform2`. For what never moves, changing the ground is better.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Obstacle {
    #[reflect(min = 0)]
    pub radius: f32,
    #[reflect(min = 0)]
    pub height: f32,
    /// How far the position of its transform is above its lowest point.
    pub lift: f32,
    /// Where it was in the last tick, which tells how fast it is.
    #[reflect(memory)]
    pub seen: Option<Vec3>,
}

impl Default for Obstacle {
    fn default() -> Self {
        Self { radius: 0.4, height: 1.8, lift: 0., seen: None }
    }
}

impl Obstacle {
    pub fn new(radius: f32) -> Self {
        Self { radius, ..Self::default() }
    }
}

/// A point of the ground on the map of a flat game, and a point of a flat game on the ground.
pub(crate) fn on_map(point: Vec3) -> Vec3 {
    Vec3::new(point.x, -point.z, 0.)
}
pub(crate) fn from_map(point: Vec3) -> Vec3 {
    ground(Vec2::new(point.x, point.y), 0.)
}
