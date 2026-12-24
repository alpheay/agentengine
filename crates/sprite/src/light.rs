use crate::Form;
use agentengine_core::Color;
use agentengine_reflect::{Component, Reflect};
use agentengine_world::World;

/// A lamp. As soon as a world has one, everything that is `lit` is only as bright as its light.
///
/// A cone points to the right (+X) of the entity, so `degrees = 90` in the transform turns it up.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "light2")]
pub struct Light2 {
    pub color: Color,
    /// 1 shows a picture in the middle of the light as bright as its colours.
    #[reflect(min = 0)]
    pub energy: f32,
    /// How far it reaches, in units of the world.
    #[reflect(min = 0, was = "range")]
    pub radius: f32,
    /// How fast it gets weaker. 1 is an even disc with a soft edge, 4 is only bright near the middle.
    #[reflect(min = 0.1, max = 16)]
    pub falloff: f32,
    /// Of the cone. 360 shines all around.
    #[reflect(min = 0, max = 360)]
    pub angle: f32,
    /// How much of the cone is its soft edge, from 0 to 1.
    #[reflect(min = 0, max = 1)]
    pub softness: f32,
    /// Above the picture, in units. Lower makes the relief of normal maps stronger.
    #[reflect(min = 0.01)]
    pub height: f32,
    /// Whether an `occluder2` and the tiles of a map stop it.
    pub shadows: bool,
    /// The size of what glows. A larger one has softer shadows.
    #[reflect(min = 0)]
    pub size: f32,
    /// How deep the light goes into what stops it, in units. So walls can be seen.
    #[reflect(min = 0)]
    pub depth: f32,
    pub visible: bool,
}

impl Default for Light2 {
    fn default() -> Self {
        Self {
            color: Color::WHITE,
            energy: 1.,
            radius: 6.,
            falloff: 2.,
            angle: 360.,
            softness: 0.3,
            height: 1.5,
            shadows: true,
            size: 0.2,
            depth: 0.6,
            visible: true,
        }
    }
}

impl Light2 {
    pub fn point(radius: f32, color: Color) -> Self {
        Self { radius, color, ..Self::default() }
    }
    /// A cone of this many degrees.
    pub fn cone(radius: f32, angle: f32, color: Color) -> Self {
        Self { radius, angle, color, ..Self::default() }
    }
}

/// The light that is everywhere. The first one in the world counts. With lamps but without this it is
/// a dim blue.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "ambient2")]
pub struct Ambient2 {
    pub color: Color,
    #[reflect(min = 0)]
    pub energy: f32,
}

impl Default for Ambient2 {
    fn default() -> Self {
        Self { color: Color::new(0.55, 0.65, 1., 1.), energy: 0.12 }
    }
}

/// Stops the light of lamps. The tiles of a map do it by their tag, see `Tilemap::shadow_tag`.
#[derive(Clone, Debug, Default, PartialEq, Reflect, Component)]
#[reflect(default)]
#[component(name = "occluder2")]
pub struct Occluder2 {
    pub form: Form,
}

impl Occluder2 {
    pub fn new(form: Form) -> Self {
        Self { form }
    }
}

/// Whether lamps decide how bright this world is. Without any everything has its own colours.
pub fn is_lit(world: &World) -> bool {
    world.first::<Ambient2>().is_some() || world.first::<Light2>().is_some()
}
