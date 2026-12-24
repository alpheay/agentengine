#![doc = include_str!("../README.md")]
// Without the socket nobody asks for what is only made for agents, and the linker leaves it out.
#![cfg_attr(not(all(feature = "remote", not(feature = "packaged"))), allow(dead_code))]
#[cfg(all(feature = "remote", not(feature = "packaged")))]
mod agent;
mod alone;
mod api;
mod args;
mod base;
#[cfg(any(feature = "physics", feature = "physics-flat"))]
mod bodies;
mod brief;
mod controls;
mod crash;
mod describe;
mod effects;
#[cfg(not(feature = "packaged"))]
mod export;
mod figures;
mod files;
mod frame;
mod game;
mod hints;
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
mod proof;
mod recording;
mod run;
mod scenes;
mod session;
mod shapes;
mod sky;
mod sound;
mod stage;
mod stock;
mod textures;
mod tuning;
mod view;
mod walking;

pub use args::{Args, HELP};
#[cfg(any(feature = "physics", feature = "physics-flat"))]
pub use bodies::Solid;
#[cfg(feature = "physics")]
pub use bodies::Turns;
pub use controls::{Bindings, Controls, Device};
pub use crash::UNFINISHED;
pub use frame::{Flat, Frame, Marks, Painter2, fonts};
pub use game::{Game, Mouse, Place, Preferences, Settings, Sound, Spot, Start, Step};
pub use look::{Camera, Finish, Hidden, Light, Material, Mesh, Mood, Sky, types};
pub use play::Play;
pub use run::run;
pub use session::State;
pub use sound::{LOOPS, SOUNDS, SoundSource, Sounds};
pub use tuning::Tuning;
pub use view::{Eye, SIDES, Sight, View};
#[cfg(feature = "physics")]
pub use walking::Navigation;
pub use walking::{Navigation2, WalkArea, WalkLink};

/// Figures with bones: [`Animator`](animation::Animator) on an entity shows one.
pub use agentengine_animation as animation;
/// What [`Frame::canvas`] draws with: shapes, text and its `Align`, images.
pub use agentengine_canvas as canvas;
/// Vectors, colours and [`real`](math::real): the sine and its like that are the same on every computer.
pub use agentengine_core::math;
/// Ways around walls and each other: a [`Walker`](nav::Walker) on an entity goes to its goal.
pub use agentengine_nav as nav;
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
    #[cfg(feature = "physics-flat")]
    pub use crate::physics::{Body2, Character2, Collider2, Physics2};
    pub use crate::{
        Bindings, Camera, Controls, Finish, Frame, Game, Hidden, Light, Material, Mesh, Mood, Mouse, Navigation2, Play,
        Preferences, Settings, Sky, SoundSource, Sounds, Start, Step, Tuning, View, WalkArea, WalkLink,
    };
    #[cfg(feature = "physics")]
    pub use crate::{
        Navigation,
        physics::{Body, Character, Collider, Physics},
    };
    pub use agentengine_animation::Animator;
    pub use agentengine_core::{Color, Fault, Quat, Rect2, Result, Tick, Vec2, Vec3};
    pub use agentengine_nav::Walker;
    pub use agentengine_particles::Emitter;
    pub use agentengine_reflect::{Component, Reflect, Value, json};
    pub use agentengine_sprite::{Camera2, Light2, Shape2, Sprite, SpriteAnimation, Text2, Tilemap};
    pub use agentengine_ui::{Anchor, Theme, Ui};
    pub use agentengine_world::{Entity, Random, Transform, Transform2, Types, World};
}

/// The page with the calls of a game has to compile.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/Interface.md")]
mod interface {}
