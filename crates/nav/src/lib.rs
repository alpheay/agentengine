#![doc = include_str!("../README.md")]
mod avoid;
mod grid;
mod ground;
mod mesh;
mod navigate;
mod overlay;
mod walker;

pub use grid::{Distances, FlowField, Grid, MAX_COST, Neighbours};
pub use ground::{Costs, Ground, NoPath, Path, Stop, flat, ground};
pub use mesh::{Link, NavMesh, NavSettings, Piece, RayHit};
pub use navigate::{Event, Happened, Options, Passing, explain, navigate, navigate_with};
pub use overlay::{Label, Line, Overlay};
pub use walker::{Goal, Memory, Obstacle, Stuck, Walker, WalkerState};

/// Make the components of this crate known by name.
pub fn types(types: &mut agentengine_world::Types) {
    types.add::<Walker>().add::<Obstacle>();
}
