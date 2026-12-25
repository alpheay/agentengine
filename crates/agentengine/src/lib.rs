#![doc = include_str!("../README.md")]
pub use agentengine_core as core;
pub use agentengine_core::{Fault, Result, Tick};

#[cfg(feature = "animation")]
pub use agentengine_animation as animation;
#[cfg(feature = "assets")]
pub use agentengine_assets as assets;
#[cfg(feature = "audio")]
pub use agentengine_audio as audio;
#[cfg(feature = "canvas")]
pub use agentengine_canvas as canvas;
#[cfg(feature = "game")]
pub use agentengine_game as game;
#[cfg(feature = "gpu")]
pub use agentengine_gpu as gpu;
#[cfg(feature = "land")]
pub use agentengine_land as land;
#[cfg(feature = "nav")]
pub use agentengine_nav as nav;
#[cfg(feature = "particles")]
pub use agentengine_particles as particles;
#[cfg(feature = "physics")]
pub use agentengine_physics as physics;
#[cfg(feature = "platform")]
pub use agentengine_platform as platform;
#[cfg(feature = "reflect")]
pub use agentengine_reflect as reflect;
#[cfg(feature = "remote")]
pub use agentengine_remote as remote;
#[cfg(feature = "render")]
pub use agentengine_render as render;
#[cfg(feature = "scene")]
pub use agentengine_scene as scene;
#[cfg(feature = "sim")]
pub use agentengine_sim as sim;
#[cfg(feature = "sprite")]
pub use agentengine_sprite as sprite;
#[cfg(feature = "testkit")]
pub use agentengine_testkit as testkit;
#[cfg(feature = "ui")]
pub use agentengine_ui as ui;
#[cfg(feature = "world")]
pub use agentengine_world as world;
