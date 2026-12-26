//! Cooked asset formats, loading, hot reload and schema checks.
//!
//! [`cook()`] turns source files into a folder of content-addressed blobs and a
//! manifest. [`Assets`] loads from that folder, or from one pack file, by path.
//! [`Watcher`] cooks and reloads what changes while the game runs, and the
//! tuning tables of [`agentengine_core::Table`] too.
mod assets;
mod blob;
mod blocks;
mod cook;
mod cube;
mod dds;
mod figure;
mod font;
mod gltf;
mod levels;
mod manifest;
mod model;
mod numbers;
mod ogg;
mod pattern;
mod qoa;
mod recipe;
mod sound;
mod sources;
mod store;
mod svg;
mod text;
mod texture;
mod watch;

pub use assets::{Asset, Assets, Handle};
pub use blocks::decode;
pub use cook::{Report, Root, Rules, cook};
pub use figure::{
    Alpha, Animation, Channel, Event, Finish, Interpolation, Joint, Light, LightKind, Morph, Path, Skin, UvTransform,
};
pub use font::Font;
pub use gltf::{Gltf, read_gltf};
pub use manifest::{Entry, Kind, Manifest};
pub use model::{Lod, Material, Mesh, Model, Node, Surface, octahedral_decode, octahedral_encode};
pub use numbers::{NumberType, Numbers};
pub use sound::{Codec, Sound, Stream};
pub use store::write_pack;
pub use text::Text;
pub use texture::{Format, Region, Texture, add_levels, picture};
pub use watch::{Change, Watcher};
