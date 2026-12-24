#![doc = include_str!("../README.md")]
#[cfg(all(feature = "remote", not(feature = "packaged")))]
mod agent;
mod args;
mod base;
mod controls;
mod crash;
mod describe;
mod files;
mod frame;
mod game;
mod host;
mod inspect;
mod library;
mod look;
mod menu;
mod picture;
mod places;
mod play;
mod run;
mod scenes;
mod session;
mod shapes;
mod sky;
mod sound;
mod stage;
mod tuning;
mod view;

pub use args::{Args, HELP};
pub use controls::{Bindings, Controls, Device};
pub use crash::UNFINISHED;
pub use frame::{Flat, Frame, Marks, Painter2, fonts};
pub use game::{Game, Mouse, Place, Settings, Sound, Start, Step};
pub use look::{Camera, Finish, Hidden, Light, Material, Mesh, Mood, Sky, types};
pub use play::Play;
pub use run::run;
pub use session::State;
pub use sound::SOUNDS;
pub use tuning::Tuning;
pub use view::{Eye, SIDES, Sight};

/// Scenes and prefabs as files, see [`Start::load`].
pub use agentengine_scene as scene;
/// Widgets for [`Game::ui`].
pub use agentengine_ui as ui;

/// What almost every file of a game needs: `use agentengine_game::prelude::*;`
pub mod prelude {
    pub use crate::{
        Bindings, Camera, Controls, Finish, Frame, Game, Hidden, Light, Material, Mesh, Mood, Mouse, Play, Settings,
        Sky, Start, Step, Tuning,
    };
    pub use agentengine_core::{Color, Fault, Quat, Rect2, Result, Tick, Vec2, Vec3};
    pub use agentengine_reflect::{Component, Reflect, Value, json};
    pub use agentengine_ui::{Anchor, Theme, Ui};
    pub use agentengine_world::{Entity, Random, Transform, Transform2, Types, World};
}
