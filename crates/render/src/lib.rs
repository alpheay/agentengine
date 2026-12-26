//! A scene is CPU data. Graphics resources belong to the renderer.
pub mod canvas;
pub mod instances;
mod lamps;
pub mod library;
mod material;
#[cfg(feature = "models")]
pub mod models;
mod pose;
mod resources;
mod scene;
mod shaders;
pub mod skin;
mod view;
pub use lamps::*;
pub use material::*;
pub use pose::Pose;
pub use resources::*;
pub use scene::*;
pub use shaders::*;
pub use skin::{Bends, Figure, Skin};
pub use view::*;
mod renderer;
/// How vertices are stored, for tests against other engines.
#[doc(hidden)]
pub use renderer::reference;
pub use renderer::{Area, Guest, GuestLayouts, LightView, Offer, Offers, Sight};
pub use renderer::{Asked, Passes, Values, look};
pub use renderer::{Preload, Quality, Renderer, Smoothing, Stats, Warmup};
pub use renderer::{ProbeReport, ProbeSeen, ProbeStore};
