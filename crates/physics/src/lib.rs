// Its example is about both.
#![cfg_attr(all(feature = "space", feature = "flat"), doc = include_str!("../README.md"))]
// `space` and `flat` are the same sources, compiled once for each dimension.
#![allow(clippy::duplicate_mod)]
mod codec;
mod common;
#[cfg(feature = "flat")]
mod flat;
#[cfg(feature = "space")]
mod space;

use agentengine_world::Types;
pub use common::{BodyKind, Layers, Motor, Problem};
#[cfg(feature = "flat")]
pub use flat::{
    Axis2, Block as Block2, Body2, Character2, Collider2, Event as Event2, Filter as Filter2, Hit as Hit2, Joint2,
    JointKind2, Line as Line2, Physics as Physics2, Piece2, Post as Post2, Scenery as Scenery2, Shape2, Show as Show2,
    Touch as Touch2, block as block2, moving as moving2, scenery as scenery2,
};
#[cfg(feature = "space")]
pub use space::{
    Axis, Body, Character, Collider, Event, Filter, Heights, Hit, Joint, JointKind, Line, Physics, Piece, Post,
    Scenery, Shape, Show, Surface, Touch,
};

/// Register the components, so that scenes and agents can name them.
pub fn types(types: &mut Types) {
    #[cfg(feature = "space")]
    types.add::<Body>().add::<Collider>().add::<Joint>().add::<Character>();
    #[cfg(feature = "flat")]
    types.add::<Body2>().add::<Collider2>().add::<Joint2>().add::<Character2>();
}
