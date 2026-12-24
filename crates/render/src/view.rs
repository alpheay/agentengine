use crate::{Material, Pose, Texture};
use agentengine_core::{Color, Fault, Result};

/// The shadows of the sun, in two maps or in one.
#[derive(Clone, Copy, Debug)]
pub struct Shadows {
    /// How much of `distance` the sharp map near the camera covers. From 1 there is only
    /// one map with all the texels, Godot's `SHADOW_ORTHOGONAL`.
    pub split: f64,
    pub distance: f64,
    pub fade: f64,
    pub pancake: f64,
    pub bias: f64,
    pub normal_bias: f64,
    pub opacity: f32,
}
impl Default for Shadows {
    fn default() -> Self {
        Self { split: 0.1, distance: 100., fade: 0.8, pancake: 20., bias: 0.1, normal_bias: 2., opacity: 1. }
    }
}
impl Shadows {
    pub(crate) fn one_map(&self) -> bool {
        self.split >= 1.
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Directional {
    /// Local +Z points towards the sun.
    pub pose: Pose,
    pub color: Color,
    pub energy: f32,
    pub specular: f32,
    pub layers: u32,
}
impl Default for Directional {
    fn default() -> Self {
        Self { pose: Pose::default(), color: Color::WHITE, energy: 1., specular: 1., layers: u32::MAX }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    /// Casts a shadow. If this is the only lamp of the view that does, it has a map of its own.
    /// [`Node::casts`](crate::Node::casts) says how the shadow looks, also for a lamp without a cone.
    pub shadow: bool,
    pub angle: f32,
    pub attenuation: f32,
}
/// Positional light. Omit the cone for an omni light.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub color: Color,
    pub energy: f32,
    /// Counts twice, like in Godot, so 0.5 is as strong as 1 of a [`Directional`].
    pub specular: f32,
    pub range: f64,
    pub attenuation: f32,
    pub spot: Option<Spot>,
}
impl Default for Light {
    fn default() -> Self {
        Self { color: Color::WHITE, energy: 1., specular: 0.5, range: 5., attenuation: 1., spot: None }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Fog {
    pub color: Color,
    pub energy: f32,
    pub density: f32,
    pub sun_scatter: f32,
    pub begin: f32,
    pub end: f32,
    pub curve: f32,
}
impl Default for Fog {
    fn default() -> Self {
        Self { color: Color::WHITE, energy: 1., density: 0.01, sun_scatter: 0., begin: 0., end: 100., curve: 1. }
    }
}
#[derive(Clone, Debug)]
pub struct Environment {
    pub background: Color,
    pub background_energy: f32,
    pub ambient: Color,
    pub ambient_energy: f32,
    pub sky: Option<Material>,
    pub reflection: bool,
    pub lens: Option<Material>,
    pub fog: Option<Fog>,
    pub sun: Option<Directional>,
    pub shadows: Option<Shadows>,
    pub fill: Option<Directional>,
}
impl Default for Environment {
    fn default() -> Self {
        Self {
            background: Color::BLACK,
            background_energy: 1.,
            ambient: Color::WHITE,
            ambient_energy: 0.2,
            sky: None,
            reflection: false,
            lens: None,
            fog: None,
            sun: None,
            shadows: None,
            fill: None,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Projection {
    Perspective {
        fov_y: f64,
    },
    Orthographic {
        height: f64,
    },
    /// Column-major, with depth from -1 to 1.
    Matrix([[f64; 4]; 4]),
}
#[derive(Clone, Debug, Default)]
pub enum Target {
    #[default]
    Window,
    Texture(Texture),
}
#[derive(Clone, Debug)]
pub struct View {
    pub camera: Pose,
    pub projection: Projection,
    pub near: f64,
    pub far: f64,
    pub environment: Environment,
    pub layers: u32,
    pub target: Target,
    pub time: f32,
    /// Moves [`View::origin`]. Only for tests that nobody sees where it is.
    pub shift: [f64; 3],
    /// Fixed world anchor of the sun's shadow texel grid. Translate it with a whole
    /// world in picture tests, never with the camera or the floating origin.
    pub shadow_anchor: [f64; 3],
}
impl Default for View {
    fn default() -> Self {
        Self {
            camera: Pose::default(),
            projection: Projection::Perspective { fov_y: 75. },
            near: 0.05,
            far: 4000.,
            environment: Environment::default(),
            layers: u32::MAX,
            target: Target::Window,
            time: 0.,
            shift: [0.; 3],
            shadow_anchor: [0.; 3],
        }
    }
}
impl View {
    pub fn to(texture: &Texture) -> Result<Self> {
        if !matches!(texture, Texture::Target(_)) {
            return Err(Fault::new("View needs a render target texture"));
        }
        Ok(Self { target: Target::Texture(texture.clone()), ..Self::default() })
    }
    /// Where in the world the shaders have their zero. It is near the eye and moves only on
    /// leaving a cell. README.md says which numbers count from it.
    pub fn origin(&self) -> [f64; 3] {
        let cell = |v: f64| if v.abs() < 16384. { 0. } else { (v / 1024.).round() * 1024. };
        std::array::from_fn(|i| cell(self.camera.origin[i]) + self.shift[i])
    }
    pub fn check(&self) -> Result<()> {
        let ok = match self.projection {
            Projection::Perspective { fov_y } => fov_y > 0. && fov_y < 180.,
            Projection::Orthographic { height } => height.is_finite() && height > 0.,
            Projection::Matrix(m) => m.into_iter().flatten().all(f64::is_finite),
        };
        if !ok
            || !(self.near > 0. && self.far.is_finite() && self.far > self.near)
            || !matches!(self.target, Target::Window | Target::Texture(Texture::Target(_)))
        {
            return Err(Fault::new("Invalid view projection or target"));
        }
        Ok(())
    }
}
