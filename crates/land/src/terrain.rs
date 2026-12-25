//! The components that say what the land is like.
use agentengine_core::Vec2;
use agentengine_reflect::{Component, Reflect};

/// What the ground is like before anything is stamped into it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Landform {
    /// Level, with bumps only if it is `rough`.
    Flat,
    /// Soft hills and valleys.
    #[default]
    Hills,
    /// Crests, steep sides and wide valleys between them.
    Mountains,
    /// Hills in a sea. The shore is at the height of the entity and the bed of the sea lies below it.
    Islands,
    /// High land that a winding river has cut in steps. The bed of the river is the lowest place.
    Canyon,
    /// Level steps with cliffs between them, and here and there a ramp to walk up.
    Plateaus,
    /// Waves of sand, steep on one side.
    Dunes,
}

/// Land made of a few numbers, with its middle at the entity. The heights go from 0 to `height` above it. It is
/// solid, walkers find their way over it, and [`TerrainLook`](crate::TerrainLook) says what it is made of.
///
/// To shape it further, write `stamps`, or attach entities with a `stamp`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Terrain {
    /// Along x and z, in metres.
    pub size: Vec2,
    /// How far the corners of the ground are apart, in metres. Less is finer and costs more. It becomes a little
    /// smaller where the size does not divide by 32 of them.
    #[reflect(min = 0.05)]
    pub cell: f32,
    pub kind: Landform,
    /// Heights from a picture below `assets` in place of `kind`: black is 0 and white is `height`. A PNG with 16 bits
    /// of grey in `assets/heights`, or an `.npy` with rows of numbers from 0 to 1.
    pub picture: Option<String>,
    /// Of the highest places, in metres.
    pub height: f32,
    /// From one hill to the next, in metres.
    #[reflect(min = 0.1)]
    pub width: f32,
    /// Small shapes on the large ones: 0 is smooth, 1 is wild.
    #[reflect(min = 0, max = 1)]
    pub rough: f32,
    /// How many levels plateaus and the sides of a canyon have.
    #[reflect(min = 1, max = 32)]
    pub steps: u32,
    /// Another number is another land of the same kind.
    pub seed: u32,
    /// Level ground around the middle, to this radius in metres.
    #[reflect(min = 0)]
    pub flat: f32,
    /// How much the land rises towards its edge, in metres. It hides the end of the world. Below 0 it falls.
    pub rim: f32,
    /// Changes in this order: roads, holes, level places. Those of entities come after them.
    pub stamps: Vec<Stamp>,
    /// Stops bodies, and walkers find their way over it.
    pub solid: bool,
}

impl Default for Terrain {
    fn default() -> Self {
        Self {
            size: Vec2::splat(256.),
            cell: 1.,
            kind: Landform::Hills,
            picture: None,
            height: 20.,
            width: 90.,
            rough: 0.35,
            steps: 4,
            seed: 0,
            flat: 0.,
            rim: 0.,
            stamps: Vec::new(),
            solid: true,
        }
    }
}

/// What the ground can be painted with, beside what comes from its slope and height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Paint {
    /// Trodden earth, or whatever `path` is in the look of the terrain.
    #[default]
    Path,
    Shore,
    Cliff,
    Peak,
}

/// A change to the land. In a list it counts from the middle of the terrain, as x and z in metres. As a component it
/// counts from its entity, turns with it, and changes any terrain that lies there.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
pub enum Stamp {
    /// A mound. A height below 0 is a hollow.
    Raise {
        #[reflect(default)]
        at: Vec2,
        #[reflect(default = 10.0, min = 0)]
        radius: f32,
        #[reflect(default = 4.0)]
        height: f32,
    },
    /// A pit with a level floor, such as the bed of a lake.
    Dig {
        #[reflect(default)]
        at: Vec2,
        #[reflect(default = 10.0, min = 0)]
        radius: f32,
        #[reflect(default = 3.0)]
        depth: f32,
        /// How wide the slope around it is.
        #[reflect(default = 6.0, min = 0)]
        soft: f32,
        /// How high the water will stand: above the terrain, or for an entity from its own height. The bed is `depth`
        /// below, and where the land around is lower it gets a bank. Without one it is the lowest place on the edge.
        #[reflect(default)]
        level: Option<f32>,
    },
    /// Level ground for a house or a square.
    Flatten {
        #[reflect(default)]
        at: Vec2,
        /// Of a round place.
        #[reflect(default = 8.0, min = 0)]
        radius: f32,
        /// Along x and z, for a place with corners instead.
        #[reflect(default)]
        size: Option<Vec2>,
        /// Above the terrain, or for an entity from its own height. Without one it is as high as the ground there.
        #[reflect(default)]
        height: Option<f32>,
        /// How wide the slope around it is.
        #[reflect(default = 6.0, min = 0)]
        soft: f32,
    },
    /// A road through these points that is level from side to side.
    Path {
        points: Vec<Vec2>,
        #[reflect(default = 3.0, min = 0)]
        width: f32,
        /// How wide the slopes beside it are.
        #[reflect(default = 3.0, min = 0)]
        soft: f32,
        /// How deep it lies in the ground.
        #[reflect(default)]
        depth: f32,
        #[reflect(default)]
        paint: Paint,
    },
    /// Only color, and no change of the height.
    Paint {
        #[reflect(default)]
        at: Vec2,
        #[reflect(default = 6.0, min = 0)]
        radius: f32,
        #[reflect(default)]
        paint: Paint,
        #[reflect(default = 3.0, min = 0)]
        soft: f32,
    },
}
