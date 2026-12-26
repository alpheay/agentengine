use crate::{Material, Pose, Texture};
use agentengine_core::{Color, Fault, Result, Vec3};
use std::sync::{Arc, LazyLock};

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
    /// Light that the color gains towards +X and towards +Z, and loses on the way back. For a horizon that is not
    /// the same all around.
    pub around: [Vec3; 2],
}
impl Default for Fog {
    fn default() -> Self {
        Self {
            color: Color::WHITE,
            energy: 1.,
            density: 0.01,
            sun_scatter: 0.,
            begin: 0.,
            end: 100.,
            curve: 1.,
            around: [Vec3::ZERO; 2],
        }
    }
}
/// How finely [`Occlusion`] is worked out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OcclusionQuality {
    /// At half the size, with less than half of the looks around of `Medium`.
    Low,
    #[default]
    /// At half the size.
    Medium,
    /// For every pixel.
    High,
}
/// Less light from everywhere, `ambient` and the reflection of the sky, in corners and where things touch. The sun and
/// the lamps keep their light, and so do fog and the sky.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Occlusion {
    /// From how far away something takes light, in metres.
    pub radius: f32,
    /// 1 is about what happens under even light from all sides. More is darker, and 0 is without.
    pub strength: f32,
    pub quality: OcclusionQuality,
}
impl Default for Occlusion {
    fn default() -> Self {
        Self { radius: 0.5, strength: 1., quality: OcclusionQuality::Medium }
    }
}
impl Occlusion {
    pub(crate) fn is_on(&self) -> bool {
        self.strength > 0. && self.radius > 0.
    }
}
/// Light that spreads before the curve makes a picture of it, only in [`Range::Scene`]. None is added and none is lost, so
/// the picture as a whole stays as bright as it was. It takes the place of `glow` and `halo` of `library::Grade`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bloom {
    /// The part of all light that the lens spreads, from 0 to 1.
    pub strength: f32,
    /// Light that the back of the film throws back: a red ring around what is bright, before something dark. 1 is much.
    pub halation: f32,
    /// How much of the height of a larger picture this view shows, see [`Projection::part`].
    pub part: f32,
}
impl Default for Bloom {
    fn default() -> Self {
        Self { strength: 0.1, halation: 0., part: 1. }
    }
}
/// A lens that is sharp at one distance and blurs what is nearer or further away, each point into a disc of light. Only
/// for a perspective view. The discs are in the light of the scene, before [`Bloom`] and the curve.
///
/// For a lens like that of a camera with a sensor `h` high: `opening` is its focal length by its f-number, and the focal
/// length is `h / 2 / tan(fov_y / 2)`. `Focus.md` beside the README tells more.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focus {
    /// What is sharp, in metres along the view.
    pub distance: f32,
    /// How wide the lens is open, as its diameter in metres. A wider one blurs more, and 0 nothing.
    pub opening: f32,
    /// How much of the height of a larger picture this view shows, see [`Projection::part`]. The largest disc depends on
    /// it, and nothing else.
    pub part: f32,
}
impl Default for Focus {
    fn default() -> Self {
        Self { distance: 5., opening: 0.02, part: 1. }
    }
}
/// How finely [`Air`] is worked out, always the same for pictures of all sizes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AirQuality {
    /// 128 x 72 cells in 48 slices, in about half of the time.
    Low,
    #[default]
    /// 160 x 90 cells in 64 slices.
    Medium,
    /// 256 x 144 cells in 96 slices, in about four times the time.
    High,
}
/// Air that one can see, as haze, mist or dust. It takes light away from what is behind it, and throws that of the sun
/// and the lamps to the eye, but not in their shadows. So a window, a crown of a tree and a street lamp have beams.
///
/// The light has shadows up to 160 metres from the eye, and up to where the [`Shadows`] end. Behind that the air is even.
/// `Air.md` beside the README tells more.
#[derive(Clone, Debug, PartialEq)]
pub struct Air {
    /// How much light a metre of it takes away: after 1 / `density` metres a third is left. 0.01 is a hazy day, 0.05 mist
    /// and dust, and 0.2 thick fog. 0 is only for `clouds`.
    pub density: f32,
    /// After so many metres up it has a third of the density. 0 is the same at all heights, which hides the sky.
    pub height: f32,
    /// Where that begins, as a height in the world. Below it the density is the same.
    pub floor: f32,
    /// Where the light goes on to, from -1 to 1: 0 is to all sides, and 0.6 mostly ahead, as in mist. Then it is bright
    /// towards the sun and dim with the sun behind.
    pub scatter: f32,
    /// What it throws back of white light. Dark is smoke.
    pub color: Color,
    /// How bright lamps make it, compared to what they do in reality.
    pub lamps: f32,
    /// Places with more of it. A picture has the nearest 64, up to 160 metres from the eye.
    pub clouds: Vec<Cloud>,
    pub quality: AirQuality,
}
impl Default for Air {
    fn default() -> Self {
        Self {
            density: 0.02,
            height: 30.,
            floor: 0.,
            scatter: 0.6,
            color: Color::WHITE,
            lamps: 1.,
            clouds: Vec::new(),
            quality: AirQuality::Medium,
        }
    }
}
/// Thicker air in one place, with soft edges. It casts no shadow, and is not seen from more than 160 metres away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cloud {
    /// Of its middle, in the world.
    pub place: Pose,
    pub size: Vec3,
    /// A ball that fills `size` instead of a box.
    pub round: bool,
    /// As that of [`Air`], and comes on top of it.
    pub density: f32,
    pub color: Color,
    /// Which part of the way from its side to its middle is soft, up to 1.
    pub edge: f32,
}
impl Default for Cloud {
    fn default() -> Self {
        Self { place: Pose::default(), size: Vec3::ONE, round: true, density: 0.5, color: Color::WHITE, edge: 0.5 }
    }
}
/// Points in space that keep the light which the solid scene throws from wall to wall. It takes the place of `ambient`
/// for whatever is within them, and `Probes.md` beside the README tells how.
#[derive(Clone, Debug, PartialEq)]
pub struct Probes {
    pub grids: Vec<ProbeGrid>,
    /// The meshes of these layers stop light and throw it back, and the lamps of these layers shine. Everything else
    /// takes the light, and gives none. So whatever moves or comes and goes belongs into another layer.
    pub layers: u32,
    /// How bright the light of `ambient` is where one looks straight up and straight down, if nothing is there.
    pub above: f32,
    pub below: f32,
}
impl Default for Probes {
    fn default() -> Self {
        Self { grids: Vec::new(), layers: u32::MAX, above: 1., below: 1. }
    }
}
/// A box full of probes, along the axes of the world. Where several overlap, the finest counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProbeGrid {
    pub center: Vec3,
    pub size: Vec3,
    /// About so many metres lie between two of them. It is changed a little so that they fill the box evenly.
    pub spacing: f32,
}
impl ProbeGrid {
    /// How many there are along each axis. None for a box that has no size.
    pub fn count(&self) -> Option<[u32; 3]> {
        let is_sound = self.center.is_finite() && self.size.is_finite() && self.spacing.is_finite();
        let is_sound = is_sound && self.spacing > 0. && self.size.to_array().iter().all(|side| *side > 0.);
        is_sound.then(|| self.size.to_array().map(|side| (side / self.spacing).round().clamp(1., 1023.) as u32))
    }
}
#[derive(Clone, Debug)]
pub struct Environment {
    pub background: Color,
    pub background_energy: f32,
    pub ambient: Color,
    pub ambient_energy: f32,
    /// Light that a surface gains if it faces +X, +Y or +Z, and loses if it faces away. Only the shaders with
    /// `soft.wgsl` know it.
    pub ambient_along: [Vec3; 3],
    pub sky: Option<Material>,
    pub reflection: bool,
    /// Texels along a side of the cube that metal mirrors. 32 is enough for soft colors. A sky with something to see
    /// takes a larger power of two, up to 1024. Such a cube has six levels and is made only when the sky changes, so
    /// its shader must not look at the time.
    pub reflection_size: u32,
    pub lens: Option<Material>,
    pub fog: Option<Fog>,
    pub sun: Option<Directional>,
    pub shadows: Option<Shadows>,
    pub fill: Option<Directional>,
    /// A guest of the picture, such as particles, casts shadows that let a part of the light through, see
    /// [`Guest::cast`](crate::Guest::cast). They darken the sun, if it has `shadows`, and every lamp with a shadow. The
    /// shaders of all that gets light are others then, so say it from the first picture on.
    pub guest_shadows: bool,
    /// `None` costs nothing.
    pub occlusion: Option<Occlusion>,
    /// `None` costs nothing.
    pub air: Option<Air>,
    /// Light that is thrown from wall to wall. `None` costs nothing.
    pub probes: Option<Arc<Probes>>,
    /// What the scene is drawn as before the lens makes a picture of it.
    pub range: Range,
    /// Make a blurred picture of only what is as bright as can be, for a `lens` that uses it, as `Grade` does with its
    /// own `halo`. It is the second one in `include/early.wgsl`.
    pub halo: bool,
    /// `None` costs nothing. A `lens` of the game itself takes it from `include/bloom.wgsl`. The levels of
    /// `scene_color_texture` below the first are not drawn meanwhile.
    pub bloom: Option<Bloom>,
    /// `None` costs nothing.
    pub focus: Option<Focus>,
}
impl Default for Environment {
    fn default() -> Self {
        Self {
            background: Color::BLACK,
            background_energy: 1.,
            ambient: Color::WHITE,
            ambient_energy: 0.2,
            ambient_along: [Vec3::ZERO; 3],
            sky: None,
            reflection: false,
            reflection_size: 32,
            lens: None,
            fog: None,
            sun: None,
            shadows: None,
            fill: None,
            guest_shadows: false,
            occlusion: None,
            air: None,
            probes: None,
            range: Range::Display,
            halo: false,
            bloom: None,
            focus: None,
        }
    }
}
impl Environment {
    /// The bloom, if there is any.
    pub(crate) fn spread(&self) -> Option<&Bloom> {
        let is_light = matches!(self.range, Range::Scene { .. });
        self.bloom.as_ref().filter(|bloom| is_light && (bloom.strength > 0. || bloom.halation > 0.))
    }
    /// The sky, or at least its background if there is air before it. What one can see through stays free of it.
    pub(crate) fn behind(&self) -> Option<&Material> {
        static EMPTY: LazyLock<Material> = LazyLock::new(|| Material::new(crate::library::EmptySky {}));
        let full = self.air.is_some() && self.background.to_array()[3] >= 1.;
        self.sky.as_ref().or_else(|| full.then(|| &*EMPTY))
    }
    /// The lens, or in the range of the scene at least its curve.
    pub(crate) fn post(&self) -> Option<&Material> {
        static CURVE: LazyLock<Material> = LazyLock::new(|| Material::new(crate::library::Grade::default()));
        self.lens.as_ref().or_else(|| matches!(self.range, Range::Scene { .. }).then(|| &*CURVE))
    }
}
/// Which numbers a scene is drawn in. `Tone.md` beside the README tells what changes with it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Range {
    /// Colors from 0 to 1, as the display takes them. Each surface bends what is brighter, and things blend in sRGB.
    #[default]
    Display,
    /// Light without an end. The lens makes a picture of it with a curve, after it has made it brighter by `exposure`
    /// stops: one more is twice the light. The pipelines for it are made when a view asks for it.
    Scene { tone: Tone, exposure: f32 },
}
/// The curves of `include/tone.wgsl`, in the order of their numbers there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// AgX, as film: soft in the bright, and strong light turns white.
    Agx,
    /// Khronos PBR Neutral: a color under a white light of 1 stays what it is.
    Neutral,
    /// None: the light as ACEScct, for a `lut` of `library::Grade` that brings its own curve.
    Log,
}
#[derive(Clone, Copy, Debug)]
pub enum Projection {
    Perspective {
        fov_y: f64,
    },
    Orthographic {
        height: f64,
    },
    /// Column-major, with depth from -1 to 1. Its middle may be off the axis of the camera: then the picture is a part of
    /// a larger one, as [`part`](Self::part) gives it.
    Matrix([[f64; 4]; 4]),
}
impl Projection {
    /// Of a picture of `size` only the part that begins at `corner` and is `part` large, all in pixels. What is in it
    /// looks as in the whole picture.
    pub fn part(self, size: [f64; 2], corner: [f64; 2], part: [f64; 2]) -> Self {
        let (width, height, parallel, shift) = self.shape(size[0] / size[1]);
        let half = [width * part[0] / size[0], height * part[1] / size[1]];
        let middle: [f64; 2] = std::array::from_fn(|i| (2. * corner[i] + part[i]) / size[i] - 1.);
        let shift = [shift[0] + middle[0] * width, shift[1] - middle[1] * height];
        let mut all = [[0.; 4]; 4];
        (all[0][0], all[1][1]) = (1. / half[0], 1. / half[1]);
        for i in 0..2 {
            all[if parallel { 3 } else { 2 }][i] = if parallel { -shift[i] } else { shift[i] } / half[i];
        }
        all[if parallel { 3 } else { 2 }][3] = if parallel { 1. } else { -1. };
        Self::Matrix(all)
    }
    /// Half its width and height at distance 1, whether it is parallel, and there also its middle.
    pub(crate) fn shape(&self, aspect: f64) -> (f64, f64, bool, [f64; 2]) {
        match *self {
            Self::Perspective { fov_y } => {
                let h = agentengine_core::real::tan(fov_y.to_radians() * 0.5);
                (h * aspect, h, false, [0.; 2])
            }
            Self::Orthographic { height } => (height * aspect * 0.5, height * 0.5, true, [0.; 2]),
            Self::Matrix(p) => {
                let parallel = p[3][3] != 0.;
                let shift = [0, 1].map(|i| if parallel { -p[3][i] } else { p[2][i] } / p[i][i]);
                (1. / p[0][0], 1. / p[1][1], parallel, shift)
            }
        }
    }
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
        if let Range::Scene { exposure, .. } = self.environment.range
            && !(-24. ..=24.).contains(&exposure)
        {
            return Err(Fault::new(format!("An exposure of {exposure} stops")).fix("Give one from -24 to 24"));
        }
        if let Some(Bloom { strength, halation, part }) = self.environment.bloom
            && !([strength, halation].iter().all(|v| (0. ..=1.).contains(v)) && part > 0. && part <= 1.)
        {
            return Err(Fault::new(format!("A bloom of {strength}, halation {halation} and part {part}"))
                .fix("Give numbers from 0 to 1"));
        }
        if let Some(Focus { distance, opening, part }) = self.environment.focus
            && !(distance.is_finite() && distance > 0. && (0. ..=10.).contains(&opening) && part > 0. && part <= 1.)
        {
            return Err(Fault::new(format!("A focus at {distance} m with an opening of {opening} m and part {part}"))
                .fix("Give a distance above 0, an opening of a few centimetres and a part from 0 to 1"));
        }
        if let Some(air) = &self.environment.air {
            let numbers = [air.density, air.height, air.floor, air.scatter, air.lamps];
            let clouds =
                air.clouds.iter().all(|c| c.density.is_finite() && c.place.origin.iter().all(|v| v.is_finite()));
            if !numbers.iter().all(|v| v.is_finite()) || !clouds {
                return Err(Fault::new(format!(
                    "Air with a number that is none: density, height, floor, scatter and lamps are {numbers:?}"
                ))
                .fix("Give finite numbers, also to the clouds in it"));
            }
        }
        Ok(())
    }
}
