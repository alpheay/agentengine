//! The components for space.
use crate::common::{BodyKind, Layers, Motor, entity};
use agentengine_core::{Quat, Vec3};
use agentengine_reflect::{Component, Key, Reflect};
use agentengine_world::Entity;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Lets an entity move and be moved. Its shape comes from the [`Collider`] of the entity and of
/// those attached to it. A collider without a body is scenery.
#[derive(Clone, Debug, PartialEq, Reflect, Component, Serialize, Deserialize)]
#[reflect(default)]
pub struct Body {
    pub kind: BodyKind,
    /// Metres per second.
    #[reflect(live)]
    pub velocity: Vec3,
    /// Degrees per second about the axes of the world.
    #[reflect(live)]
    pub spin: Vec3,
    /// Kilograms, however large the colliders are.
    #[reflect(min = 0.000001)]
    pub mass: f32,
    /// Kilograms per cubic metre, instead of `mass`: water has 1000, wood 600.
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
    /// Ways in which it never moves, such as `["turn_x", "turn_z"]` to stay upright.
    pub lock: BTreeSet<Axis>,
    /// Also stops at other moving bodies when it is very fast. Scenery always stops it.
    pub continuous: bool,
    /// Rest after half a second without motion, until something happens. It costs nothing then.
    pub can_sleep: bool,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            kind: BodyKind::Dynamic,
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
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

impl Body {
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

/// A way to move or to turn, along or about an axis of the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Key, Serialize, Deserialize)]
pub enum Axis {
    MoveX,
    MoveY,
    MoveZ,
    TurnX,
    TurnY,
    TurnZ,
}

/// A shape that others hit. The scale of the transform applies to it.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Collider {
    pub shape: Shape,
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
    pub offset: Vec3,
    pub rotation: Quat,
    /// What it is.
    pub layers: Layers,
    /// What it touches. The other one has to want it too.
    pub hits: Layers,
}

impl Default for Collider {
    fn default() -> Self {
        Self {
            shape: Shape::default(),
            friction: 0.6,
            restitution: 0.,
            sensor: false,
            one_way: false,
            offset: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            layers: "default".into(),
            hits: Layers::All,
        }
    }
}

impl From<Shape> for Collider {
    fn from(shape: Shape) -> Self {
        Self { shape, ..Self::default() }
    }
}

impl Collider {
    /// A box. These are whole edges, not half of them.
    pub fn cuboid(size: Vec3) -> Self {
        Shape::Box { size }.into()
    }
    pub fn ball(radius: f32) -> Self {
        Shape::Ball { radius }.into()
    }
    /// Upright. The height includes the round ends.
    pub fn capsule(radius: f32, height: f32) -> Self {
        Shape::Capsule { radius, height }.into()
    }
    /// The smallest convex shape around the points.
    pub fn hull(points: Vec<Vec3>) -> Self {
        Shape::Hull { points }.into()
    }
    /// The triangles of [`Physics::add_model`](crate::Physics::add_model), for scenery.
    pub fn model(name: &str) -> Self {
        Shape::Model { name: name.into(), hull: false }.into()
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
    pub fn at(mut self, offset: Vec3) -> Self {
        self.offset = offset;
        self
    }
}

/// A shape around the origin. Lengths are whole ones: no half sizes.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Shape {
    Box {
        size: Vec3,
    },
    Ball {
        radius: f32,
    },
    /// Along Y. The height includes the round ends.
    Capsule {
        radius: f32,
        height: f32,
    },
    /// Along Y.
    Cylinder {
        radius: f32,
        height: f32,
    },
    /// With the tip up.
    Cone {
        radius: f32,
        height: f32,
    },
    /// The smallest convex shape around the points.
    Hull {
        points: Vec<Vec3>,
    },
    /// Triangles as places in the list of points. Hollow, so only for scenery.
    Mesh {
        points: Vec<Vec3>,
        triangles: Vec<[u32; 3]>,
    },
    /// Ground from heights at equal distances, around the origin. `heights[row * columns + column]`:
    /// X grows with the column and Z with the row.
    Heights {
        /// Along X and Z.
        size: agentengine_core::Vec2,
        columns: u32,
        heights: Vec<f32>,
    },
    /// Several simple shapes as one.
    Compound {
        parts: Vec<Piece>,
    },
    /// The points that the game has given to `Physics::add_model` under this name, so that they
    /// are not in every save and scene. Bodies that move need `hull`.
    Model {
        name: String,
        #[reflect(default)]
        hull: bool,
    },
}

impl Default for Shape {
    fn default() -> Self {
        Self::Box { size: Vec3::ONE }
    }
}

/// A part of a compound shape.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct Piece {
    pub shape: Shape,
    #[reflect(default)]
    pub offset: Vec3,
    #[reflect(default)]
    pub rotation: Quat,
}

/// Fastens the body of this entity to another one. For a second joint, attach an entity with
/// nothing but a `Joint`: it belongs to the nearest body above it.
#[derive(Clone, Debug, PartialEq, Reflect, Component, Serialize, Deserialize)]
#[reflect(default)]
pub struct Joint {
    /// The other one. Nothing is the world itself, so that a lamp hangs in the air.
    #[serde(with = "entity")]
    pub to: Option<Entity>,
    pub kind: JointKind,
    /// The place of the joint, seen from this entity.
    pub anchor: Vec3,
    /// The same place seen from the other one. Without it: where `anchor` is at the start, and for
    /// a spring or a rope the origin of the other one. In the world it is a place in the world.
    pub to_anchor: Option<Vec3>,
    /// Whether the two touch each other.
    pub collide: bool,
    /// Breaks at more newtons than this. The component goes away and `events` tells of it.
    #[reflect(min = 0)]
    pub strength: Option<f32>,
}

impl Default for Joint {
    fn default() -> Self {
        Self { to: None, kind: JointKind::Fixed, anchor: Vec3::ZERO, to_anchor: None, collide: false, strength: None }
    }
}

impl Joint {
    pub fn new(kind: JointKind, to: Entity) -> Self {
        Self { kind, to: Some(to), ..Self::default() }
    }
    /// To a place in the world that does not move.
    pub fn to_world(kind: JointKind) -> Self {
        Self { kind, ..Self::default() }
    }
    /// The place of the joint, seen from this entity.
    pub fn at(mut self, anchor: Vec3) -> Self {
        self.anchor = anchor;
        self
    }
}

/// What a joint still allows. Angles and distances count from how the two are at the start.
#[derive(Clone, Debug, PartialEq, Reflect, Serialize, Deserialize)]
pub enum JointKind {
    /// Nothing.
    Fixed,
    /// To turn about one axis of this entity, like a door or a wheel.
    Hinge {
        axis: Vec3,
        /// The smallest and the largest angle in degrees.
        #[reflect(default)]
        limits: Option<[f32; 2]>,
        #[reflect(default)]
        motor: Option<Motor>,
    },
    /// To move along one axis of this entity, like a drawer or a piston.
    Slider {
        axis: Vec3,
        /// In metres.
        #[reflect(default)]
        limits: Option<[f32; 2]>,
        #[reflect(default)]
        motor: Option<Motor>,
    },
    /// To turn in every direction, like a shoulder or a chain.
    Ball,
    /// Everything, but it pulls and pushes towards its length.
    Spring {
        /// Without it: the distance at the start.
        #[reflect(default)]
        length: Option<f32>,
        /// Newtons per metre.
        #[reflect(default = 100.0, min = 0)]
        stiffness: f32,
        /// Newtons per metre per second. 0 swings for ever.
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

/// Somebody who walks: up slopes and steps, along walls, on moving platforms. It moves the entity
/// by itself in every step. Give it a [`Collider`], or it gets a capsule 1.8 metres high, and no
/// [`Body`]. Somebody through whom all may walk keeps the collider, with `hits` empty: without one it would get its own.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Character {
    /// Where it wants to go, in metres per second. On the ground only the direction along it
    /// counts. Set it in every step, or once for as long as it goes on.
    #[reflect(live)]
    pub walk: Vec3,
    /// Jump with this speed in the next step, if it stands. It is 0 again afterwards.
    /// 5 jumps 1.3 metres high.
    pub jump: f32,
    /// Fall through the one-way platform that it stands on. It is false again afterwards.
    pub drop: bool,
    /// Make itself so high, in metres, with its feet where they are: 1.1 goes under a table. `null` stands up again, as
    /// soon as there is room for it.
    #[reflect(added, min = 0)]
    pub crouch: Option<f32>,
    /// Its own velocity. On something that moves, compared to that. Change it for a blow or a
    /// jump in the air.
    #[reflect(live)]
    pub velocity: Vec3,
    /// Whether it stands. Set by the physics.
    #[reflect(live)]
    pub on_ground: bool,
    /// On what it stands. Set by the physics.
    #[reflect(live)]
    pub ground: Option<Entity>,
    /// Away from the wall that stopped it in the last step. Set by the physics.
    #[reflect(live)]
    pub wall: Option<Vec3>,
    /// Away from the ground on which it slides down, because that is too steep to stand on. Set by the physics.
    #[reflect(live, added)]
    pub steep: Option<Vec3>,
    /// How high its collider is when it stands, and where, while it crouches. Set by the physics.
    #[reflect(memory, added)]
    pub tall: Option<[f32; 2]>,
    /// The steepest ground that it can stand on, in degrees.
    #[reflect(min = 0, max = 89)]
    pub max_slope: f32,
    /// The highest step that it walks up.
    #[reflect(min = 0)]
    pub step_height: f32,
    /// How far down it follows the ground instead of flying off an edge.
    #[reflect(min = 0)]
    pub snap: f32,
    /// How fast it reaches `walk` on the ground, in metres per second per second.
    #[reflect(min = 0)]
    pub acceleration: f32,
    /// The same in the air.
    #[reflect(min = 0)]
    pub air_acceleration: f32,
    /// 0 flies: `walk` then counts in every direction, and there is no ground.
    pub gravity_scale: f32,
    /// How hard it is pulled down, in metres per second per second, in place of the gravity of the world. So a jump is as
    /// high and as long as the game wants it, whatever pulls the crates.
    #[reflect(added, min = 0)]
    pub gravity: Option<f32>,
    /// The force on the bodies that it walks into, in newtons.
    #[reflect(min = 0)]
    pub push: f32,
    /// Kilograms on what it stands on.
    #[reflect(min = 0)]
    pub mass: f32,
    /// Away from the ground.
    pub up: Vec3,
}

impl Default for Character {
    fn default() -> Self {
        Self {
            walk: Vec3::ZERO,
            jump: 0.,
            drop: false,
            crouch: None,
            velocity: Vec3::ZERO,
            on_ground: false,
            ground: None,
            wall: None,
            steep: None,
            tall: None,
            max_slope: 50.,
            step_height: 0.3,
            snap: 0.2,
            acceleration: 60.,
            air_acceleration: 15.,
            gravity_scale: 1.,
            gravity: None,
            push: 300.,
            mass: 80.,
            up: Vec3::UP,
        }
    }
}
