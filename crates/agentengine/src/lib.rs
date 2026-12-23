#![doc = include_str!("../README.md")]
pub use agentengine_core as core;
pub use agentengine_core::{Fault, Result, Tick};

#[cfg(feature = "assets")]
pub use agentengine_assets as assets;
#[cfg(feature = "audio")]
pub use agentengine_audio as audio;
#[cfg(feature = "canvas")]
pub use agentengine_canvas as canvas;
#[cfg(feature = "gpu")]
pub use agentengine_gpu as gpu;
#[cfg(feature = "platform")]
pub use agentengine_platform as platform;
#[cfg(feature = "remote")]
pub use agentengine_remote as remote;
#[cfg(feature = "render")]
pub use agentengine_render as render;
#[cfg(feature = "sim")]
pub use agentengine_sim as sim;
#[cfg(feature = "testkit")]
pub use agentengine_testkit as testkit;
