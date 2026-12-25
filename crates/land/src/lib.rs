#![doc = include_str!("../README.md")]
mod decal;
mod field;
mod grounds;
mod looks;
mod noise;
mod plants;
mod scatter;
mod shape;
mod terrain;
pub use decal::{Decal, MOST_PLAYED, Mark, NAMES as DECALS, Paints, Played, play, pose, sweep};
pub use field::{Field, MOST, PIECE, Placed, Spot};
pub use grounds::{
    Around, Cover, Ground, Grounds, Grown, MOST_PREFABS, OnGround, Planted, Standing, Store, blocks, plant, stand,
};
pub use looks::{Grain, Layer, Material, TerrainLook, Theme};
pub use plants::{Block, FORMS, Form, Palette, Plant, block, form, wrap};
pub use scatter::{Clearing, Floor, Grass, Limits, MOST_THINGS, Rules, Scatter, Thing, Wind, Zone, places};
pub use shape::Picture;
pub use terrain::{Landform, Paint, Stamp, Terrain};

/// The components of this crate.
pub fn types(types: &mut agentengine_world::Types) {
    types
        .offer::<Terrain>()
        .offer::<TerrainLook>()
        .offer::<Stamp>()
        .offer::<Scatter>()
        .offer::<Grass>()
        .offer::<Clearing>()
        .offer::<Wind>();
    types.offer::<OnGround>().offer::<Planted>().offer::<Decal>().offer::<Played>();
}
