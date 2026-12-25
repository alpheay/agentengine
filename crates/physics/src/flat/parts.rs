//! The components for the plane.
use crate::common::{BodyKind, Layers, Motor, entity};
use agentengine_core::Vec2;
use agentengine_reflect::{Component, Key, Reflect};
use agentengine_world::Entity;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Lets an entity of a flat game move and be moved. Its shape comes from the [`Collider2`] of the
/// entity and of those attached to it. A collider without a body is scenery.
#[derive(Clone, Debug, PartialEq, Reflect, Component, Serialize, Deserialize)]
#[reflect(default)]
#[component(name = "body2")]
pub struct Body2 {
    pub kind: BodyKind,
    /// Units per second.
    #[reflect(live)]
    pub velocity: Vec2,
    /// Degrees per second, against the clock.
    #[reflect(live)]
    pub spin: f32,
    /// Kilograms, however large the colliders are.
    #[reflect(min = 0.000001)]
    pub mass: f32,
    /// Kilograms per square unit, instead of `mass`.
    #[reflect(min = 0.000001)]
    pub density: Option<f32>,
    /// 0 floats, -1 falls upward.
    pub gravity_scale: f32,
    /// The part of the velocity that it loses by itself per second.
    #[reflect(min = 0)]
    pub damping: f32,
    /// The same for the spin.
    #[reflect(min = 0)]
    pub spin_damping: f32,
    /// Ways in which it never moves, such as `["turn"]` to stay upright.
    pub lock: BTreeSet<Axis2>,
    /// Also stops at other moving bodies when it is very fast. Scenery always stops it.
    pub continuous: bool,
    /// Rest after half a second without motion, until something happens. It costs nothing then.
    pub can_sleep: bool,
}

impl Default for Body2 {
    fn default() -> Self {
        Self {
            kind: BodyKind::Dynamic,
            velocity: Vec2::ZERO,
            spin: 0.,
            mass: 1.,
            density: None,
            gravity_scale: 1.,
            damping: 0.,
            spin_damping: 0.1,
            lock: BTreeSet::new(),
            continuous: false,
            can_sleep: true,
        }
    }
}

impl Body2 {
    /// Moved by gravity, pushes and what it hits.
    pub fn dynamic() -> Self {
        Self::default()
    }
    /// Moved by the game, for doors, lifts and platforms.
    pub fn kinematic() -> Self {
        Self { kind: BodyKind::Kinematic, ..Self::default() }
    }
    pub fn fixed() -> Self {
        Self { kind: BodyKind::Fixed, ..Self::default() }
    }
}

/// A way to move or to turn in the plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Key, Serialize, Deserialize)]
pub enum Axis2 {
    MoveX,
    MoveY,
    Turn,
}

/// A flat shape that others hit. The scale of the transform applies to it.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "collider2")]
pub struct Collider2 {
    pub shape: Shape2,
    /// 0 is ice, 1 is rubber.
    #[reflect(min = 0)]
    pub friction: f32,
    /// How much it bounces: 0 not at all, 1 as high as before. The larger one of a pair counts.
    #[reflect(min = 0, max = 1)]
    pub restitution: f32,
    /// Notices others without stopping them.
    pub sensor: bool,
    /// Stops only what comes from above, along its own Y. For platforms to jump up through. Whoever walks onto it from the
    /// side falls through where it is higher than their floor, so a lift that is entered on foot goes without this.
    pub one_way: bool,
    /// From the origin of the entity.
    pub offset: Vec2,
    /// Against the clock.
    pub degrees: f32,
    /// What it is.
    pub layers: Layers,
    /// What it touches. The other one has to want it too.
    pub hits: Layers,
}

impl Default for Collider2 {
    fn default() -> Self {
        Self {
            shape: Shape2::default(),
            friction: 0.6,
            restitution: 0.,
            sensor: false,
            one_way: false,
            offset: Vec2::ZERO,
            degrees: 0.,
            layers: "default".into(),
            hits: Layers::All,
        }
    }
}

impl From<Shape2> for Collider2 {
    fn from(shape: Shape2) -> Self {
        Self { shape, ..Self::default() }
    }
}

impl Collider2 {
    /// A box. These are whole edges, not half of them.
    pub fn rect(size: Vec2) -> Self {
        Shape2::Box { size }.into()
    }
    pub fn ball(radius: f32) -> Self {
        Shape2::Ball { radius }.into()
    }
    /// Upright. The height includes the round ends.
    pub fn capsule(radius: f32, height: f32) -> Self {
        Shape2::Capsule { radius, height }.into()
    }
    /// The smallest convex shape around the points.
    pub fn hull(points: Vec<Vec2>) -> Self {
        Shape2::Hull { points }.into()
    }
    /// Lines from point to point, for the ground of a level.
    pub fn line(points: Vec<Vec2>) -> Self {
        Shape2::Line { points }.into()
    }
    /// Notices others without stopping them.
    pub fn sensor(mut self) -> Self {
        self.sensor = true;
        self
    }
    /// Stops only what comes from above.
    pub fn one_way(mut self) -> Self {
        self.one_way = true;
        self
    }
    /// What it is.
    pub fn on(mut self, layers: impl Into<Layers>) -> Self {
        self.layers = layers.into();
        self
    }
    /// What it touches.
    pub fn hitting(mut self, layers: impl Into<Layers>) -> Self {
        self.hits = layers.into();
        self
    }
    /// Away from the origin of the entity.
    pub fn at(mut self, offset: Vec2) -> Self {
        self.offset = offset;
        self
    }
}

/// A flat shape around the origin. Lengths are whole ones: no half sizes.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Shape2 {
    Box {
        size: Vec2,
    },
    Ball {
        radius: f32,
    },
    /// Along Y. The height includes the round ends.
    Capsule {
        radius: f32,
        height: f32,
    },
    /// The smallest convex shape around the points.
    Hull {
        points: Vec<Vec2>,
    },
    /// Lines from point to point. Hollow, so only for scenery.
    Line {
        points: Vec<Vec2>,
    },
    /// Triangles as places in the list of points, for areas that are not convex. For scenery.
    Mesh {
        points: Vec<Vec2>,
        triangles: Vec<[u32; 3]>,
    },
    /// Ground from heights at equal distances along X, around the origin.
    Heights {
        width: f32,
        heights: Vec<f32>,
    },
    /// Several simple shapes as one.
    Compound {
        parts: Vec<Piece2>,
    },
    /// The points that the game has given to `Physics2::add_model` under this name, so that they
    /// are not in every save and scene. Bodies that move need `hull`.
    Model {
        name: String,
        #[reflect(default)]
        hull: bool,
    },
}

impl Default for Shape2 {
    fn default() -> Self {
        Self::Box { size: Vec2::ONE }
    }
}

/// A part of a compound shape.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Piece2 {
    pub shape: Shape2,
    #[reflect(default)]
    pub offset: Vec2,
    #[reflect(default)]
    pub degrees: f32,
}

/// Fastens the body of this entity to another one. For a second joint, attach an entity with
/// nothing but a `Joint2`: it belongs to the nearest body above it.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component, Serialize, Deserialize)]
#[reflect(default)]
#[component(name = "joint2")]
pub struct Joint2 {
    /// The other one. Nothing is the world itself, so that a lamp hangs in the air.
    #[serde(with = "entity")]
    pub to: Option<Entity>,
    pub kind: JointKind2,
    /// The place of the joint, seen from this entity.
    pub anchor: Vec2,
    /// The same place seen from the other one. Without it: where `anchor` is at the start, and for
    /// a spring or a rope the origin of the other one. In the world it is a place in the world.
    pub to_anchor: Option<Vec2>,
    /// Whether the two touch each other.
    pub collide: bool,
    /// Breaks at more newtons than this. The component goes away and `events` tells of it.
    #[reflect(min = 0)]
    pub strength: Option<f32>,
}

impl Joint2 {
    pub fn new(kind: JointKind2, to: Entity) -> Self {
        Self { kind, to: Some(to), ..Self::default() }
    }
    /// To a place in the world that does not move.
    pub fn to_world(kind: JointKind2) -> Self {
        Self { kind, ..Self::default() }
    }
    /// The place of the joint, seen from this entity.
    pub fn at(mut self, anchor: Vec2) -> Self {
        self.anchor = anchor;
        self
    }
}

/// What a flat joint still allows. Angles and distances count from how the two are at the start.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Serialize, Deserialize)]
pub enum JointKind2 {
    /// Nothing.
    #[default]
    Fixed,
    /// To turn, like a wheel or a link of a chain.
    Hinge {
        /// The smallest and the largest angle in degrees.
        #[reflect(default)]
        limits: Option<[f32; 2]>,
        #[reflect(default)]
        motor: Option<Motor>,
    },
    /// To move along one axis of this entity, like a piston.
    Slider {
        axis: Vec2,
        /// In units.
        #[reflect(default)]
        limits: Option<[f32; 2]>,
        #[reflect(default)]
        motor: Option<Motor>,
    },
    /// Everything, but it pulls and pushes towards its length.
    Spring {
        /// Without it: the distance at the start.
        #[reflect(default)]
        length: Option<f32>,
        /// Newtons per unit.
        #[reflect(default = 100.0, min = 0)]
        stiffness: f32,
        /// Newtons per unit per second. 0 swings for ever.
        #[reflect(default = 2.0, min = 0)]
        damping: f32,
    },
    /// Everything, up to its length.
    Rope {
        /// Without it: the distance at the start.
        #[reflect(default)]
        length: Option<f32>,
    },
}

/// Somebody who walks in a flat game: up slopes and steps, on moving platforms. It moves the entity
/// by itself in every step. Give it a [`Collider2`], or it gets a capsule 1.8 metres high, and no
/// [`Body2`]. The defaults are for metres: with [`Physics2::with_unit`](crate::Physics2::with_unit)
/// use [`Character2::with_unit`].
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "character2")]
pub struct Character2 {
    /// Where it wants to go, in units per second. On the ground only the direction along it
    /// counts. Set it in every step, or once for as long as it goes on.
    #[reflect(live)]
    pub walk: Vec2,
    /// Jump with this speed in the next step, if it stands. It is 0 again afterwards.
    pub jump: f32,
    /// Fall through the one-way platform that it stands on. It is false again afterwards.
    pub drop: bool,
    /// Its own velocity. On something that moves, compared to that. Change it for a blow or a
    /// jump in the air.
    #[reflect(live)]
    pub velocity: Vec2,
    /// Whether it stands. Set by the physics.
    #[reflect(live)]
    pub on_ground: bool,
    /// On what it stands. Set by the physics.
    #[reflect(live)]
    pub ground: Option<Entity>,
    /// Away from the wall that stopped it in the last step. Set by the physics.
    #[reflect(live)]
    pub wall: Option<Vec2>,
    /// The steepest ground that it can stand on, in degrees.
    #[reflect(min = 0, max = 89)]
    pub max_slope: f32,
    /// The highest step that it walks up.
    #[reflect(min = 0)]
    pub step_height: f32,
    /// How far down it follows the ground instead of flying off an edge.
    #[reflect(min = 0)]
    pub snap: f32,
    /// How fast it reaches `walk` on the ground, in units per second per second.
    #[reflect(min = 0)]
    pub acceleration: f32,
    /// The same in the air.
    #[reflect(min = 0)]
    pub air_acceleration: f32,
    /// 0 flies: `walk` then counts in every direction, and there is no ground.
    pub gravity_scale: f32,
    /// How hard it is pulled down, in units per second per second, in place of the gravity of the world. So a jump is as
    /// high and as long as the game wants it, whatever pulls the crates.
    #[reflect(added, min = 0)]
    pub gravity: Option<f32>,
    /// In the air it slips so far aside when its head only just hits an edge, and up when its feet do, instead of being
    /// stopped. 0 is never.
    #[reflect(added, min = 0)]
    pub corner: f32,
    /// In the air it feels walls beside it from so far away: `wall` tells of them also when it does not walk against them.
    #[reflect(added, min = 0)]
    pub reach: f32,
    /// It is seen from above. Then all directions are alike: nothing pulls it, it slides around whatever is round, and
    /// pushes to every side. Give the physics no gravity either, for all that lies around.
    #[reflect(added)]
    pub top_down: bool,
    /// The force on the bodies that it walks into, in newtons.
    #[reflect(min = 0)]
    pub push: f32,
    /// Kilograms on what it stands on.
    #[reflect(min = 0)]
    pub mass: f32,
    /// Away from the ground.
    pub up: Vec2,
}

impl Default for Character2 {
    fn default() -> Self {
        Self {
            walk: Vec2::ZERO,
            jump: 0.,
            drop: false,
            velocity: Vec2::ZERO,
            on_ground: false,
            ground: None,
            wall: None,
            max_slope: 50.,
            step_height: 0.3,
            snap: 0.2,
            acceleration: 60.,
            air_acceleration: 30.,
            gravity_scale: 1.,
            gravity: None,
            corner: 0.,
            reach: 0.,
            top_down: false,
            push: 300.,
            mass: 80.,
            // `Vec2::UP` points up on a screen, where Y goes down. Here Y goes up.
            up: Vec2::new(0., 1.),
        }
    }
}

impl Character2 {
    /// The defaults for a game with so many units in a metre.
    pub fn with_unit(unit: f32) -> Self {
        let new = Self::default();
        Self {
            step_height: new.step_height * unit,
            snap: new.snap * unit,
            acceleration: new.acceleration * unit,
            air_acceleration: new.air_acceleration * unit,
            push: new.push * unit,
            ..new
        }
    }
}
