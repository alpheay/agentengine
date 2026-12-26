#![doc = include_str!("../README.md")]
mod animation;
mod art;
mod aseprite;
mod camera;
mod cells;
mod check;
mod draw;
mod file;
mod gather;
mod image;
mod inspect;
mod light;
mod overlay;
mod shape;
mod sheet;
mod shot;
mod sprite;
mod text;
mod tiled;
mod tilemap;

pub use animation::{AnimationEvent, SpriteAnimation, animate};
pub use art::{Art, Picture, Source};
pub use camera::{Camera2, Past, PixelPerfect, View2, follow, follow_cuts};
pub use cells::{Cells, Tile, TileKind};
pub use check::problems;
pub use draw::{Between, Drawn, SpriteRenderer};
pub use image::Image;
pub use inspect::{Picked, Seen, Sight, inspect, owners, pick};
pub use light::{Ambient2, Light2, Occluder2, is_lit};
pub use overlay::Overlay;
pub use shape::{Form, Shape2};
pub use sheet::{Clip, Filter, Frame, FrameInfo, Frames, Grid, Mode, Sheet, Terrain, TerrainKind, Timeline};
pub use shot::Shot;
pub use sprite::{Blend, Lighting, Parallax, Sprite, global2};
pub use text::{Text2, TextAlign};
pub use tiled::{MapObject, TiledMap, load_tiled};
pub use tilemap::{TileLayer, Tilemap};

/// Tell a world of all components of this crate, so that scenes, saves and agents can use their names.
pub fn types(types: &mut agentengine_world::Types) {
    types
        .add::<Sprite>()
        .add::<SpriteAnimation>()
        .add::<Shape2>()
        .add::<Text2>()
        .add::<Tilemap>()
        .add::<Parallax>()
        .add::<Camera2>()
        .add::<Light2>()
        .add::<Ambient2>()
        .add::<Occluder2>();
}
