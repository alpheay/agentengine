#![doc = include_str!("../README.md")]
// Without the socket nobody asks for what is only made for agents, and the linker leaves it out.
#![cfg_attr(not(all(feature = "remote", not(feature = "packaged"))), allow(dead_code))]
mod absent;
#[cfg(all(feature = "remote", not(feature = "packaged")))]
mod agent;
mod alone;
mod api;
mod args;
mod base;
#[cfg(any(feature = "physics", feature = "physics-flat"))]
mod bodies;
mod bot;
mod brief;
mod clip;
mod closeup;
mod controls;
mod crash;
pub mod critic;
mod cursor;
mod describe;
#[cfg(all(feature = "remote", not(feature = "packaged")))]
mod distance;
mod dye;
mod effects;
#[cfg(not(feature = "packaged"))]
mod export;
mod figures;
mod files;
mod film;
mod fine;
mod focus;
mod frame;
mod framing;
mod freeze;
mod game;
mod grip;
mod ground;
mod hints;
mod host;
mod inspect;
mod last;
mod library;
mod look;
mod materials;
mod menu;
pub mod motion;
mod names;
mod pace;
mod pages;
#[cfg(test)]
mod parts;
mod picture;
mod places;
mod plane;
mod play;
mod player;
#[cfg(not(feature = "packaged"))]
mod playtest;
mod portrait;
mod probes;
mod proof;
mod recording;
mod review;
mod rig;
mod rumble;
mod run;
mod saves;
mod scenery;
mod scenes;
mod session;
mod shapes;
mod skies;
mod sky;
mod sound;
mod stage;
mod stock;
mod surface;
mod tape;
mod textures;
#[cfg(not(feature = "packaged"))]
pub mod trace;
mod trail;
mod tune;
mod tuning;
mod veil;
mod view;
mod walking;
mod water;

pub use args::{Args, HELP};
#[cfg(any(feature = "physics", feature = "physics-flat"))]
pub use bodies::Solid;
#[cfg(feature = "physics")]
pub use bodies::{Toward, Turns};
pub use bot::Bot;
pub use controls::{Bindings, Controls, Device};
pub use crash::UNFINISHED;
pub use cursor::{CursorShape, Cursors};
pub use focus::Focus;
pub use frame::{Flat, Frame, Marks, Painter2, fonts};
pub use framing::{FrameSize, Framing, RigFrame, Thirds};
pub use freeze::Freeze;
pub use game::{Game, Mouse, Place, Settings, Sound, Spot, Start, Step};
pub use grip::{Gamepad, Grip};
pub use look::{
    Air, Camera, Detail, Finish, Flash, Hidden, Layer, LayerBy, Light, Look, Mapping, Material, Mesh, Mood,
};
pub use look::{Sky, SkyAir, Smoothing, Tone, Vary, types};
pub use pages::{Pages, Preference};
#[cfg(not(feature = "packaged"))]
pub use picture::{Asked, Measured, Values};
pub use play::Play;
pub use player::Preferences;
pub use probes::{Movable, Probes};
pub use rig::{Gaze, Limits, Rig, RigHold, RigKind};
pub use rumble::{Rumble, RumbleCurve};
pub use run::{run, run_in};
pub use saves::Saved;
#[cfg(not(feature = "packaged"))]
pub use session::Moment;
pub use session::State;
pub use sound::{Change, Echo, Hearing, LOOPS, Music, Room, SOUNDS, SoundSource, Sounds, Surface};
pub use surface::Sway;
pub use trail::Trail;
pub use tuning::Tuning;
pub use veil::Fades;
pub use view::{Eye, SIDES, Sight, View};
#[cfg(feature = "physics")]
pub use walking::Navigation;
pub use walking::{Navigation2, WalkArea, WalkLink};
pub use water::{Water, WaterKind, WaterPoint};

/// A tick or a picture more is done. A tool that waits for a long answer sees by it that the game is not stuck.
fn works() {
    #[cfg(all(feature = "remote", not(feature = "packaged")))]
    agentengine_remote::works();
}

/// Figures with bones: [`Animator`](animation::Animator) on an entity shows one.
pub use agentengine_animation as animation;
/// What [`Frame::canvas`] draws with: shapes, text and its `Align`, images.
pub use agentengine_canvas as canvas;
/// Vectors, colours and [`real`](math::real): the sine and its like that are the same on every computer.
pub use agentengine_core::math;
/// Terrain, what grows on it and decals: components, and the numbers behind them.
pub use agentengine_land as land;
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
/// Entities and their components, and what a component needs that brings parts: [`Maker`](world::Maker).
pub use agentengine_world as world;

/// What almost every file of a game needs: `use agentengine_game::prelude::*;`
pub mod prelude {
    #[cfg(feature = "physics-flat")]
    pub use crate::physics::{Body2, Character2, Collider2, Filter2, Physics2};
    pub use crate::{
        Bindings, Bot, Camera, Controls, Eye, Fades, Finish, Flash, Frame, Game, Gaze, Hidden, Light, Look, Material,
        Mesh, Mood, Mouse, Music, Navigation2, Pages, Play, Preference, Preferences, Rig, RigKind, RumbleCurve,
        Settings, Sky, SoundSource, Sounds, Start, Step, Trail, Tuning, View, WalkArea, WalkLink,
    };
    #[cfg(feature = "physics")]
    pub use crate::{
        Navigation,
        physics::{Body, Character, Collider, Filter, Physics},
    };
    pub use agentengine_animation::{Animator, Attached};
    pub use agentengine_core::{Color, Fault, Quat, Rect2, Result, Tick, Vec2, Vec3, vec2, vec3};
    pub use agentengine_land::Decal;
    pub use agentengine_nav::Walker;
    pub use agentengine_particles::Emitter;
    pub use agentengine_reflect::{Component, Reflect, Value, json};
    pub use agentengine_sprite::{
        Ambient2, Camera2, Light2, Parallax, Shape2, Sprite, SpriteAnimation, Text2, Tilemap,
    };
    pub use agentengine_ui::{Anchor, Theme, Ui};
    pub use agentengine_world::{Entity, Random, Transform, Transform2, Types, World};
}

/// The page with the calls of a game has to compile.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/Interface.md")]
#[doc = include_str!("../../../docs/Sound.md")]
#[doc = include_str!("../../../docs/Player.md")]
#[doc = include_str!("../../../docs/Playtest.md")]
#[doc = include_str!("../../../docs/Tuning.md")]
mod interface {}
