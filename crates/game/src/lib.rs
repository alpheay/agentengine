#![doc = include_str!("../README.md")]
#[cfg(all(feature = "remote", not(feature = "packaged")))]
mod agent;
mod args;
mod base;
mod controls;
mod crash;
mod describe;
mod effects;
mod figures;
mod files;
mod frame;
mod game;
mod host;
mod inspect;
mod library;
mod look;
mod menu;
#[cfg(test)]
mod parts;
mod picture;
mod places;
mod plane;
mod play;
mod run;
mod scenes;
mod session;
mod shapes;
mod sky;
mod sound;
mod stage;
mod textures;
mod tuning;
mod view;

pub use args::{Args, HELP};
pub use controls::{Bindings, Controls, Device};
pub use crash::UNFINISHED;
pub use frame::{Flat, Frame, Marks, Painter2, fonts};
pub use game::{Game, Mouse, Place, Settings, Sound, Spot, Start, Step};
pub use look::{Camera, Finish, Hidden, Light, Material, Mesh, Mood, Sky, types};
pub use play::Play;
pub use run::run;
pub use session::State;
pub use sound::SOUNDS;
pub use tuning::Tuning;
pub use view::{Eye, SIDES, Sight};

/// Figures with bones: [`Animator`](animation::Animator) on an entity shows one.
pub use agentengine_animation as animation;
/// Particle effects: [`Emitter`](particles::Emitter) on an entity shows one, see also [`Step::effect`].
pub use agentengine_particles as particles;
/// Bodies, colliders and characters, with the features `physics` and `physics-flat`.
#[cfg(any(feature = "physics", feature = "physics-flat"))]
pub use agentengine_physics as physics;
/// Everything that a state is made of. The derives look for it here.
pub use agentengine_reflect as reflect;
/// Scenes and prefabs as files, see [`Start::load`].
pub use agentengine_scene as scene;
/// Images, shapes, texts, tiles, lamps and cameras of a flat world.
pub use agentengine_sprite as sprite;
/// Widgets for [`Game::ui`].
pub use agentengine_ui as ui;

/// What almost every file of a game needs: `use agentengine_game::prelude::*;`
pub mod prelude {
    pub use crate::{
        Bindings, Camera, Controls, Finish, Frame, Game, Hidden, Light, Material, Mesh, Mood, Mouse, Play, Settings,
        Sky, Start, Step, Tuning,
    };
    pub use agentengine_animation::Animator;
    pub use agentengine_core::{Color, Fault, Quat, Rect2, Result, Tick, Vec2, Vec3};
    pub use agentengine_particles::Emitter;
    pub use agentengine_reflect::{Component, Reflect, Value, json};
    pub use agentengine_sprite::{Camera2, Light2, Shape2, Sprite, SpriteAnimation, Text2, Tilemap};
    pub use agentengine_ui::{Anchor, Theme, Ui};
    pub use agentengine_world::{Entity, Random, Transform, Transform2, Types, World};
}
