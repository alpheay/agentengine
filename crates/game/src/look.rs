//! What an entity looks like. Everything here works without a file.
use agentengine_core::{Color, Vec2, Vec3};
use agentengine_reflect::{Component, Reflect};
use agentengine_world::Types;

/// A shape at the [`Transform`](agentengine_world::Transform) of its entity, in metres. Its middle is at the
/// position; a plane lies flat and faces up.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
pub enum Mesh {
    Box {
        #[reflect(default = Vec3::ONE)]
        size: Vec3,
    },
    /// A box with round edges.
    RoundedBox {
        #[reflect(default = Vec3::ONE)]
        size: Vec3,
        /// Of the edges.
        #[reflect(default = 0.1, min = 0)]
        radius: f32,
    },
    Ball {
        #[reflect(default = 0.5, min = 0)]
        radius: f32,
    },
    /// Stands upright. The height includes both round ends.
    Capsule {
        #[reflect(default = 0.4, min = 0)]
        radius: f32,
        #[reflect(default = 1.8, min = 0)]
        height: f32,
    },
    Cylinder {
        #[reflect(default = 0.5, min = 0)]
        radius: f32,
        #[reflect(default = 1.0, min = 0)]
        height: f32,
    },
    /// The tip points up.
    Cone {
        #[reflect(default = 0.5, min = 0)]
        radius: f32,
        #[reflect(default = 1.0, min = 0)]
        height: f32,
    },
    /// A ring that lies flat.
    Torus {
        /// To the middle of the ring.
        #[reflect(default = 0.5, min = 0)]
        radius: f32,
        /// Of the ring itself, from its middle.
        #[reflect(default = 0.15, min = 0)]
        thickness: f32,
    },
    Plane {
        /// Along x and z.
        #[reflect(default = Vec2::splat(10.))]
        size: Vec2,
    },
    /// A ramp that rises towards -Z, forward.
    Wedge {
        #[reflect(default = Vec3::ONE)]
        size: Vec3,
    },
    /// A file below `assets`, such as `models/tree.glb`.
    Model {
        file: String,
        /// Only the node with this name and what belongs to it. Empty is everything.
        #[reflect(default)]
        part: String,
    },
}

impl Default for Mesh {
    fn default() -> Self {
        Self::cube(1.)
    }
}

impl Mesh {
    pub fn cube(side: f32) -> Self {
        Self::Box { size: Vec3::splat(side) }
    }
    pub fn cuboid(x: f32, y: f32, z: f32) -> Self {
        Self::Box { size: Vec3::new(x, y, z) }
    }
    pub fn rounded(size: Vec3, radius: f32) -> Self {
        Self::RoundedBox { size, radius }
    }
    pub fn ball(radius: f32) -> Self {
        Self::Ball { radius }
    }
    pub fn capsule(radius: f32, height: f32) -> Self {
        Self::Capsule { radius, height }
    }
    pub fn cylinder(radius: f32, height: f32) -> Self {
        Self::Cylinder { radius, height }
    }
    pub fn cone(radius: f32, height: f32) -> Self {
        Self::Cone { radius, height }
    }
    pub fn torus(radius: f32, thickness: f32) -> Self {
        Self::Torus { radius, thickness }
    }
    pub fn plane(x: f32, z: f32) -> Self {
        Self::Plane { size: Vec2::new(x, z) }
    }
    pub fn wedge(x: f32, y: f32, z: f32) -> Self {
        Self::Wedge { size: Vec3::new(x, y, z) }
    }
    pub fn model(file: &str) -> Self {
        Self::Model { file: file.into(), part: String::new() }
    }
}

/// How light falls on a surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
pub enum Finish {
    #[default]
    Lit,
    /// Shows what is behind it, by the alpha of the color.
    Glass,
    /// Always the plain color, for signs and beams.
    Unshaded,
}

/// The surface of a [`Mesh`]. An entity without one is almost white, and a plane is a darker grey, so that what
/// stands on it can be seen.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Material {
    pub color: Color,
    /// 0 is paint, wood or stone, 1 is bare metal.
    #[reflect(min = 0, max = 1)]
    pub metallic: f32,
    /// 0 is a mirror, 1 is chalk.
    #[reflect(min = 0, max = 1)]
    pub roughness: f32,
    /// Light of its own. It makes the surface bright but does not light others: add a [`Light`] for that.
    pub emission: Color,
    /// How strong `emission` is. Above 1 it glows.
    #[reflect(min = 0)]
    pub energy: f32,
    pub finish: Finish,
    /// A picture below `assets`, or one of the engine: `checker`, `grid` or `dots`. It is multiplied with
    /// the color.
    pub texture: Option<String>,
    /// A picture of bumps below `assets`.
    pub normal: Option<String>,
    /// How many metres the texture covers before it repeats.
    #[reflect(min = 0.001)]
    pub tile: f32,
    /// Casts a shadow.
    pub shadow: bool,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: Color::rgb(0.86, 0.85, 0.83),
            metallic: 0.,
            roughness: 0.6,
            emission: Color::BLACK,
            energy: 1.,
            finish: Finish::Lit,
            texture: None,
            normal: None,
            tile: 1.,
            shadow: true,
        }
    }
}

impl Material {
    pub fn color(color: Color) -> Self {
        Self { color, ..Self::default() }
    }
    pub fn metal(color: Color) -> Self {
        Self { color, metallic: 1., roughness: 0.3, ..Self::default() }
    }
    /// Shines in its own color.
    pub fn glowing(color: Color, energy: f32) -> Self {
        Self { color, emission: color, energy, shadow: false, ..Self::default() }
    }
    /// The alpha of the color says how much of it is seen. An opaque color gets 0.25.
    pub fn glass(color: Color) -> Self {
        let color = if color.a < 1. { color } else { color.with_alpha(0.25) };
        Self { color, roughness: 0.05, finish: Finish::Glass, shadow: false, ..Self::default() }
    }
    pub fn unshaded(color: Color) -> Self {
        Self { color, finish: Finish::Unshaded, shadow: false, ..Self::default() }
    }
    pub fn rough(mut self, roughness: f32) -> Self {
        self.roughness = roughness;
        self
    }
    pub fn metallic(mut self, metallic: f32) -> Self {
        self.metallic = metallic;
        self
    }
    /// A file below `assets`, or `checker`, `grid` or `dots`, and how many metres it covers.
    pub fn texture(mut self, texture: &str, tile: f32) -> Self {
        (self.texture, self.tile) = (Some(texture.into()), tile);
        self
    }
}

/// A lamp at the position of its entity. The sun belongs to [`Sky`].
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Light {
    pub color: Color,
    #[reflect(min = 0)]
    pub energy: f32,
    /// In metres. Beyond it there is no light.
    #[reflect(min = 0, was = "radius")]
    pub range: f32,
    /// For a spotlight that shines forward, along -Z: half the angle of its cone in degrees.
    #[reflect(min = 0, max = 90)]
    pub spot: Option<f32>,
    /// Whether things in its light cast shadows. A lamp that shines to all sides needs six times the work of a
    /// spotlight.
    pub shadow: bool,
}

impl Default for Light {
    fn default() -> Self {
        Self { color: Color::rgb(1., 0.93, 0.82), energy: 2., range: 8., spot: None, shadow: false }
    }
}

impl Light {
    pub fn lamp(color: Color, energy: f32, range: f32) -> Self {
        Self { color, energy, range, ..Self::default() }
    }
    pub fn spot(color: Color, energy: f32, range: f32, degrees: f32) -> Self {
        Self { color, energy, range, spot: Some(degrees), shadow: true }
    }
}

/// Looks forward, along -Z, from the [`Transform`](agentengine_world::Transform) of its entity. Without any
/// camera a picture shows the whole scene.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Camera {
    /// From the lower to the upper edge of the picture, in degrees.
    #[reflect(min = 1, max = 170)]
    pub fov: f32,
    /// Without perspective, this many metres high.
    #[reflect(min = 0.001)]
    pub ortho: Option<f32>,
    #[reflect(min = 0.001)]
    pub near: f32,
    #[reflect(min = 0.01)]
    pub far: f32,
    /// The camera with the highest number is used, and of equal ones the first.
    pub priority: i32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { fov: 50., ortho: None, near: 0.05, far: 2000., priority: 0 }
    }
}

impl Camera {
    pub fn fov(fov: f32) -> Self {
        Self { fov, ..Self::default() }
    }
    pub fn ortho(height: f32) -> Self {
        Self { ortho: Some(height), ..Self::default() }
    }
}

/// The light and the background of a scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Mood {
    /// Soft light on a plain background, for anything that has no place yet.
    #[default]
    Studio,
    Day,
    Dusk,
    Night,
    Overcast,
    /// Black, with one hard sun.
    Space,
}

/// Put it on one entity. The first one counts. Whatever is `null` comes from the mood.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Sky {
    pub mood: Mood,
    /// The direction to the sun: degrees above the horizon, and around from north (-Z) by east (+X).
    pub sun: Option<[f32; 2]>,
    /// Compared to the mood.
    #[reflect(min = 0)]
    pub sun_energy: f32,
    /// Light from everywhere, compared to the mood.
    #[reflect(min = 0)]
    pub ambient: f32,
    /// Of the background, or the horizon if there is a sky.
    pub color: Option<Color>,
    /// Where things vanish, in metres. 0 is no fog.
    #[reflect(min = 0)]
    pub fog: Option<f32>,
    pub shadows: bool,
    /// How far from the camera there are shadows, in metres. Less is sharper.
    #[reflect(min = 1)]
    pub shadow_distance: Option<f32>,
    /// Brighter above 0. One more is twice the light.
    pub exposure: f32,
    /// 0 is grey, 1 is as it is.
    #[reflect(min = 0)]
    pub saturation: f32,
    /// Around what is bright.
    #[reflect(min = 0)]
    pub glow: Option<f32>,
}

impl Default for Sky {
    fn default() -> Self {
        Self {
            mood: Mood::Studio,
            sun: None,
            sun_energy: 1.,
            ambient: 1.,
            color: None,
            fog: None,
            shadows: true,
            shadow_distance: None,
            exposure: 0.,
            saturation: 1.,
            glow: None,
        }
    }
}

impl Sky {
    pub fn new(mood: Mood) -> Self {
        Self { mood, ..Self::default() }
    }
}

/// Neither the entity nor what is attached to it is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect, Component)]
pub struct Hidden;

/// The components of this crate and the transforms, so that agents and files can name them.
pub fn types(types: &mut Types) {
    // The transforms too.
    agentengine_scene::types(types);
    agentengine_animation::types(types);
    agentengine_particles::types(types);
    agentengine_sprite::types(types);
    #[cfg(any(feature = "physics", feature = "physics-flat"))]
    {
        agentengine_physics::types(types);
        types.add::<crate::bodies::Solid>();
    }
    #[cfg(feature = "physics")]
    types.add::<crate::bodies::Turns>();
    agentengine_nav::types(types);
    types.add::<crate::sound::SoundSource>().add::<crate::sound::Sounds>();
    types.add::<crate::WalkArea>().add::<crate::WalkLink>();
    types.add::<Mesh>().add::<Material>().add::<Light>().add::<Camera>().add::<Sky>().add::<Hidden>();
}
