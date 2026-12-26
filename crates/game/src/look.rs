//! What an entity looks like. Everything here works without a file.
use crate::focus::Focus;
use agentengine_core::{Color, Vec2, Vec3, real};
use agentengine_reflect::{Also, Component, Reflect};
use agentengine_world::{Types, World};
use std::collections::BTreeMap;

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
    /// Glass, ice or crystal with a color, pictures and bumps. It bends what is behind it, see `bend`, and blurs it
    /// where it is rough. It costs more than `glass`.
    Tinted,
}

/// How the pictures of a material lie on a thing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
pub enum Mapping {
    /// By the UV of its mesh. The shapes have them in metres.
    #[default]
    Mesh,
    /// From three sides of the world, so that walls and floors of any size go on in one picture. What moves slides
    /// through it.
    World,
    /// From three sides of the thing itself, which may move and turn. A ball has no poles then.
    Own,
}

/// What hides that a picture repeats.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
pub enum Vary {
    #[default]
    None,
    /// Lighter and darker places, for bricks, planks and tiles.
    Tone,
    /// Also turned and shifted copies of the pictures, for grass, sand, gravel and rock. Where two meet both are read.
    Turn,
}

/// Where a second layer lies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
pub enum LayerBy {
    /// On what faces up, like snow, moss or dust.
    #[default]
    Up,
    /// Low in the `height` picture, like sand or moss in the joints.
    Low,
    /// In patches of `size` metres.
    Patches,
    /// Where the mesh is painted red.
    Paint,
    /// Where the picture `mask` is white. It covers `size` metres.
    Mask,
}

/// A second layer on top of a [`Material`], such as snow. It has the same `mapping`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(default, text = "like", check = Self::told)]
pub struct Layer {
    /// The name of a file in `assets/materials`, which brings color, pictures, tile and roughness.
    #[reflect(added)]
    pub like: Option<String>,
    pub by: LayerBy,
    pub color: Color,
    pub texture: Option<String>,
    pub normal: Option<String>,
    /// How many metres its pictures cover.
    #[reflect(min = 0.001)]
    pub tile: f32,
    #[reflect(min = 0, max = 1)]
    pub roughness: f32,
    /// 0 is nothing, 1 is everywhere that `by` allows.
    #[reflect(min = 0, max = 1)]
    pub amount: f32,
    /// 0 is a hard edge.
    #[reflect(min = 0, max = 1)]
    pub soft: f32,
    #[reflect(min = 0.001)]
    pub size: f32,
    pub mask: Option<String>,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            like: None,
            by: LayerBy::Up,
            color: Color::WHITE,
            texture: None,
            normal: None,
            tile: 1.,
            roughness: 0.9,
            amount: 0.5,
            soft: 0.3,
            size: 2.,
            mask: None,
        }
    }
}

/// The surface of a [`Mesh`]. An entity without one is almost white, and a plane is a darker grey, so that what
/// stands on it can be seen.
///
/// ```toml
/// material = "oak"                                       # All that is in assets/materials/oak.toml.
/// material = { like = "oak", color = "#ffd9b0", wet = 0.5 }
/// ```
///
/// `describe materials` tells how such a file is written.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default, text = "like", check = Self::told)]
pub struct Material {
    /// The name of a file in `assets/materials`. What is as usual here is as in that file, and the rest is changed.
    #[reflect(added)]
    pub like: Option<String>,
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
    /// How strong the bumps are.
    #[reflect(min = 0, added)]
    pub normal_strength: f32,
    /// A picture with occlusion in its red, roughness in its green and metal in its blue. Then a `roughness` of 0.6
    /// takes it as it is, 0.3 halves it, and `metallic` is the least metal.
    #[reflect(added)]
    pub orm: Option<String>,
    /// Where it shines: multiplied with `emission`, or with white if that is black.
    #[reflect(added)]
    pub emission_texture: Option<String>,
    /// Black is low and white is high, for `over` and for puddles. It moves no surface.
    #[reflect(added)]
    pub height: Option<String>,
    #[reflect(added)]
    pub mapping: Mapping,
    #[reflect(added)]
    pub vary: Vary,
    /// The pictures move by so many metres a second, to the right and down. For lava, belts and waterfalls.
    #[reflect(added)]
    pub flow: Vec2,
    #[reflect(added)]
    pub over: Option<Layer>,
    /// Above 0 it gets darker and smoother, and from 0.4 on puddles stand on what is level. 1 is under water.
    #[reflect(min = 0, max = 1, added)]
    pub wet: f32,
    /// How much `tinted` bends what is behind it.
    #[reflect(min = 0, added)]
    pub bend: f32,
    /// Above 0 there are holes where the alpha of `texture` is lower, and it is seen from both sides. 0.5 is right for
    /// leaves, grass and fences. The pictures lie on the UV of the mesh then.
    #[reflect(min = 0, max = 1, added)]
    pub cut: f32,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            like: None,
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
            normal_strength: 1.,
            orm: None,
            emission_texture: None,
            height: None,
            mapping: Mapping::Mesh,
            vary: Vary::None,
            flow: Vec2::ZERO,
            over: None,
            wet: 0.,
            bend: 0.3,
            cut: 0.,
        }
    }
}

impl Material {
    /// A file in `assets/materials`, by its name.
    pub fn like(name: &str) -> Self {
        Self { like: Some(name.into()), ..Self::default() }
    }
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
    /// Glass with a color, bumps and pictures, see [`Finish::Tinted`].
    pub fn tinted(color: Color) -> Self {
        Self { finish: Finish::Tinted, ..Self::glass(color) }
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

/// Other colors for a model, with its pictures and all that its file says besides: for ten townspeople from one file.
///
/// ```toml
/// look = { colors = { skin = "#8d5524", "#da4045" = "#2b5da8" } }
/// ```
///
/// It works for a figure, for a `mesh.model` and for the `models` of a `scatter`, unless a [`Material`] takes the place
/// of everything. How tall and wide a figure is says `build`.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Look {
    /// New colors by the name of a material, or by a color of the picture: that color and its shades change. Both are
    /// listed by `describe` with the name of the model.
    pub colors: BTreeMap<String, Color>,
    /// A picture below `assets` in place of that of the model.
    pub texture: Option<String>,
    /// Multiplied with everything.
    pub tint: Color,
    /// Several models have this look, such as the walls and doors of a house, and each takes the colors that it has.
    /// Only a color that none of them has is a mistake.
    #[reflect(added)]
    pub shared: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self { colors: BTreeMap::new(), texture: None, tint: Color::WHITE, shared: false }
    }
}

impl Look {
    /// `Look::new().color("skin", Color::hex(0x8d5524ff))`
    pub fn new() -> Self {
        Self::default()
    }
    /// Give a material, or a color of the picture such as `#da4045`, another color.
    pub fn color(mut self, of: &str, color: Color) -> Self {
        self.colors.insert(of.into(), color);
        self
    }
    pub fn tint(mut self, tint: Color) -> Self {
        self.tint = tint;
        self
    }
}

/// Shines in one color for a moment, with everything attached to it, so that a hit is seen:
/// `world.insert(enemy, Flash::new(Color::WHITE, 8))`. It goes by itself.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Flash {
    pub color: Color,
    /// It lasts so many, weaker and weaker.
    pub ticks: u32,
    /// How many of them are over.
    #[reflect(live)]
    pub passed: u32,
}

impl Default for Flash {
    fn default() -> Self {
        Self::new(Color::WHITE, 8)
    }
}

impl Flash {
    pub fn new(color: Color, ticks: u32) -> Self {
        Self { color, ticks, passed: 0 }
    }
    /// How much of the color is seen, from 0 to 1.
    pub(crate) fn strength(&self) -> f32 {
        1. - self.passed.saturating_sub(1) as f32 / self.ticks.max(1) as f32
    }
    /// One tick is over for all.
    pub(crate) fn pass(world: &mut World) {
        if world.first::<Self>().is_none() {
            return;
        }
        let mut over = Vec::new();
        world.each::<&mut Self>(|entity, flash| {
            flash.passed += 1;
            if flash.passed > flash.ticks {
                over.push(entity);
            }
        });
        for entity in over {
            world.remove::<Self>(entity);
        }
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

/// Half of the height of a picture on film or on a sensor of 36 x 24 millimetres.
const HALF: f64 = 12.;

/// The other way to write `fov`.
const LENS: Also = Also {
    key: "lens",
    doc: "In mm: 24 for rooms, 35 for people, 50 for things, 85 for faces. As photographers say it, on a sensor \
          of 36 x 24 mm:\nthey are 53, 38, 27 and 16 degrees. A longer one brings near what is behind somebody, a \
          shorter one makes a\nroom deep.",
    min: 1.05,
    max: 1375.,
    read: |millimetres| (2. * real::atan(HALF / millimetres)).to_degrees(),
    show: |degrees| (HALF / real::tan((degrees * 0.5).to_radians()) * 100.).round() / 100.,
};

/// Looks forward, along -Z, from the [`Transform`](agentengine_world::Transform) of its entity. Without any
/// camera a picture shows the whole scene. A `rig` beside it lets it follow somebody.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Camera {
    /// From the lower to the upper edge of the picture, in degrees.
    #[reflect(min = 1, max = 170, also = LENS)]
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
    /// What it is sharp at: metres along the view, or the name of an entity, such as `"player"`. What is nearer or
    /// further away gets blurred, and lights become discs. All is sharp with `null`, and while the entity is not in
    /// front of the camera.
    #[reflect(min = 0.01, added)]
    pub focus: Option<Focus>,
    /// The f-number, with a `focus`. A small one blurs much: 1.4 with a `lens` of 85 shows somebody before a street of
    /// soft lights, and with one of 24 hardly blurs anything that is more than 3 metres away. 16 is almost sharp.
    #[reflect(min = 0.05, max = 64, added)]
    pub aperture: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { fov: 50., ortho: None, near: 0.05, far: 2000., priority: 0, focus: None, aperture: 2.8 }
    }
}

impl Camera {
    pub fn fov(fov: f32) -> Self {
        Self { fov, ..Self::default() }
    }
    /// With a lens of so many millimetres on a sensor of 36 x 24, as `lens` in a file: 35 is 37.8 degrees.
    pub fn lens(millimetres: f32) -> Self {
        Self::fov((LENS.read)(millimetres.into()) as f32)
    }
    pub fn ortho(height: f32) -> Self {
        Self { ortho: Some(height), ..Self::default() }
    }

    /// The millimetres that `fov` stands for.
    pub fn millimetres(&self) -> f32 {
        (LENS.show)(self.fov.into()) as f32
    }
    /// Half of the height that it sees one metre away, with perspective.
    pub(crate) fn half(&self) -> f64 {
        (f64::from(self.fov).to_radians() * 0.5).tan()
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

/// Put it on one entity. The first one counts. Whatever is `null` comes from the mood, or from the picture if there
/// is one.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Sky {
    pub mood: Mood,
    /// A picture of everything around, below `assets`: equirectangular, twice as wide as high, with the north (-Z) in
    /// its middle. Sun, ambient light, haze and what metal mirrors follow from it, and the mood keeps contrast and
    /// glow. Put it into the folder `skies`, where pictures take a quarter of the memory.
    #[reflect(added)]
    pub picture: Option<String>,
    /// A second one, which `blend` fades to, such as the evening after the day.
    #[reflect(added)]
    pub next: Option<String>,
    /// 0 is `picture`, 1 is `next`. Light and haze change with it.
    #[reflect(min = 0, max = 1, added)]
    pub blend: f32,
    /// The pictures to the right, in degrees. Their sun goes with them, one that `sun` gives does not.
    #[reflect(added)]
    pub turn: f32,
    /// How bright the pictures are, and the light that follows from them.
    #[reflect(min = 0, added)]
    pub strength: f32,
    /// How much of a picture vanishes in haze at the horizon and below it. `null` is all of it if there is fog, so
    /// that the ground ends softly. 0 is for a picture with a ground or walls of its own.
    #[reflect(min = 0, max = 1, added)]
    pub haze: Option<f32>,
    /// The direction to the sun: degrees above the horizon, and around from north (-Z) by east (+X).
    pub sun: Option<[f32; 2]>,
    /// Compared to the mood or the picture.
    #[reflect(min = 0)]
    pub sun_energy: f32,
    #[reflect(added)]
    pub sun_color: Option<Color>,
    /// Light from everywhere, compared to the mood or the picture.
    #[reflect(min = 0)]
    pub ambient: f32,
    /// The same from all sides, and as bright as before.
    #[reflect(added)]
    pub ambient_color: Option<Color>,
    /// Of the background, or the horizon if there is a sky.
    pub color: Option<Color>,
    /// Where things vanish, in metres. 0 is no fog.
    #[reflect(min = 0)]
    pub fog: Option<f32>,
    pub shadows: bool,
    /// How far from the camera there are shadows, in metres. Less is sharper.
    #[reflect(min = 1)]
    pub shadow_distance: Option<f32>,
    /// Brighter above 0. With a `tone` one more is twice the light, before the curve. Without one it multiplies the
    /// finished color, which is about twice as strong: 0.45 there looks like 0.9 with a tone.
    pub exposure: f32,
    /// The curve that makes a picture of the light. `null` has none: each surface ends its own light at white, which is
    /// right for flat colors, and for a scene that is tuned already. With a curve light goes on above white, so that
    /// lamps, fire, signs and the sun may be as strong as they are: an `energy` of 4 is a sign, 16 a bulb, and a white
    /// one glows fully from 2 on. A shader of the game that ends in a color of its own is then a fault that says what to
    /// write. It costs 0.1 ms.
    #[reflect(added)]
    pub tone: Option<Tone>,
    /// 0 is grey, 1 is as it is.
    #[reflect(min = 0)]
    pub saturation: f32,
    /// Around what is bright.
    #[reflect(min = 0)]
    pub glow: Option<f32>,
    /// A soft light around everything that shines, also if it is small: a lantern far away, sparks, eyes. 1 is much.
    /// `glow` is only around larger places.
    #[reflect(added, min = 0)]
    pub halo: f32,
    /// Light that spreads in the lens around what is brighter than the rest, and the brighter it is the further one sees
    /// it: lamps, fire, a window seen from a dark room. It needs a `tone`. The picture as a whole stays as bright as it
    /// was. 0.3 is a good lens at night, 1 a wet one in fog. While this or `halation` is above 0, `glow` and `halo` rest,
    /// for they do the same without light.
    #[reflect(added, min = 0, max = 1)]
    pub bloom: f32,
    /// The red ring that film has around lamps and bright edges before something dark. It needs a `tone`. 0.5 is film,
    /// 1 is much.
    #[reflect(added, min = 0, max = 1)]
    pub halation: f32,
    /// The grain of film, most of it between dark and bright. It needs a `tone`. Another tick has another grain, and
    /// the same one the same. 0.15 is fine, 0.5 is an old film.
    #[reflect(added, min = 0, max = 1)]
    pub grain: f32,
    /// A table that gives every color another one, for a look from a grading program: a 3D `.cube` file below `assets`
    /// with 17, 33 or 65 colors along each side, by its path or name. It needs a `tone`. It takes the finished
    /// color, sRGB from 0 to 1, after the curve, `contrast`, `saturation` and `vignette`, and gives sRGB. One that
    /// brings a curve of its own, as those for ACES do, takes `tone = "log"`. Saved again, it counts at once.
    #[reflect(added)]
    pub lut: Option<String>,
    /// How far dark and bright are apart. 1 is as it is, 1.1 is much. `null` is that of the mood.
    #[reflect(added, min = 0)]
    pub contrast: Option<f32>,
    /// How much darker the corners of the picture are. `null` is that of the mood.
    #[reflect(added, min = 0, max = 1)]
    pub vignette: Option<f32>,
    /// What the dark places of the picture turn towards, for example a blue. They stay as dark. Pale colors are enough.
    #[reflect(added)]
    pub tint_dark: Option<Color>,
    /// The same for the bright places, for example a pale orange.
    #[reflect(added)]
    pub tint_bright: Option<Color>,
    /// How much less of the light from everywhere gets into corners and under things: 1 is usual, more is darker. The sun
    /// and the lamps keep their light. With 0 there is a simpler dark around things instead, over all light. Both darken
    /// open ground at the edge of the picture, but not with a `tone`.
    #[reflect(added, min = 0, max = 4)]
    pub occlusion: f32,
    /// From how far away a thing takes that light, in metres. `null` fits it to the size of the scene.
    #[reflect(added, min = 0.01)]
    pub occlusion_radius: Option<f32>,
    #[reflect(added)]
    pub occlusion_quality: Detail,
    /// Air that one can see: haze, mist or dust with beams of light, where the sun comes through a window or between
    /// leaves and around the lamps, for example `{ density = 0.02 }`. It is best with a `tone`: without one a strong
    /// beam ends at white. The old `fog` hides only what is far away, and both go together. It costs about 0.5 ms.
    #[reflect(added)]
    pub air: Option<SkyAir>,
    /// How the edges get smooth. `null` is `samples`, or `none` in a game whose settings are not `fine`. What the player
    /// chooses, `Preferences::smoothing`, comes first.
    #[reflect(added)]
    pub smoothing: Option<Smoothing>,
    /// The most lamps in one picture, the nearest first. Up to 32, a thing is lit by the first 8 that reach it, and all
    /// things with the same model and material count as one: a floor of many tiles gets 8. Above 32 every place has all
    /// lamps that reach it. A level with many lamps needs that, such as `lamps = 100`.
    #[reflect(added, min = 1, max = 4096)]
    pub lamps: u32,
}

/// How finely something is worked out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Detail {
    /// Half of the time of `medium`, with a little less in narrow places.
    Low,
    #[default]
    Medium,
    /// Occlusion for every pixel instead of every fourth one, in about eight times the time. Air with a
    /// finer grid, in about four times the time.
    High,
}

/// The air of a [`Sky`], which lamps and the sun make bright. In the shadow of something it stays dark.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(default)]
pub struct SkyAir {
    /// How much light a metre takes away: after 1 / `density` metres a third is left. 0.005 is a hazy day in the open,
    /// 0.02 to 0.05 mist or a dusty room, and 0.2 thick fog. 0 leaves only the entities with [`Air`].
    #[reflect(min = 0)]
    pub density: f32,
    /// So many metres higher there is a third of it. 0 is the same everywhere, and then no sky is left.
    #[reflect(min = 0)]
    pub height: f32,
    /// The height in the world where that begins. Below it the air is as thick as there.
    pub floor: f32,
    /// How much of the light goes on ahead: 0 is to all sides, and 0.6 makes the air bright towards the sun and dim with
    /// the sun behind. Below 0 it is the other way around.
    #[reflect(min = -0.9, max = 0.9)]
    pub scatter: f32,
    /// Of the light that it throws back. Dark is smoke.
    pub color: Color,
    /// How bright lamps make the air, compared to what they do in reality. More lets one see their cones better.
    #[reflect(min = 0)]
    pub lamps: f32,
    pub quality: Detail,
}
impl Default for SkyAir {
    fn default() -> Self {
        Self {
            density: 0.02,
            height: 30.,
            floor: 0.,
            scatter: 0.6,
            color: Color::WHITE,
            lamps: 1.,
            quality: Detail::Medium,
        }
    }
}

/// More air in one place, for lamps and the sun to shine through: mist over a pond, dust in a beam, smoke, steam. It has
/// soft edges, casts no shadow and stands still. It needs no `air` of the [`Sky`], which adds to it. A picture has the
/// nearest 64, up to 160 metres from the eye. The first one makes pipelines, which can stop the game for a second or two.
/// So if they only come in play, as smoke does, give the sky `air = { density = 0 }` from the start.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct Air {
    /// In metres, around the place of the entity.
    pub size: Vec3,
    /// A ball that fills `size` instead of a box.
    pub round: bool,
    /// How much light a metre takes away, see [`SkyAir::density`].
    #[reflect(min = 0)]
    pub density: f32,
    pub color: Color,
}
impl Default for Air {
    fn default() -> Self {
        Self { size: Vec3::new(6., 2., 6.), round: true, density: 0.1, color: Color::WHITE }
    }
}

/// A curve from the light of a scene to its picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Tone {
    /// As on film, for sun, fire, neon and night. Strong light turns white and keeps its hue, and white under a light of
    /// 1 is only 201 of 255, and so is the sun in a `picture`. All colors lose a fifth: `saturation = 1.25` and
    /// `contrast = 1.15` bring that back.
    Agx,
    /// Clear colors, for goods, toys and comics. What is not brighter than 231 of 255 stays as it is written, so a scene
    /// that was tuned without a tone looks almost the same. Only what is brighter bends and turns pale, also fire.
    Neutral,
    /// No curve, only for a `lut` that brings its own, such as the one of ACES: the light in ACEScct (AP1), where 0.41 is
    /// the grey of 0.18 and 1 a light of 222. Without such a `lut` the picture is pale. The `contrast` and `vignette` of
    /// the mood are left out, `glow` and `halo` rest, and `bloom` does not. What the `sky` itself says of `contrast`,
    /// `saturation`, `vignette` and the tints works on these numbers, where a little is much.
    Log,
}

/// What makes edges smooth. Texts, the interface and flat games are always as sharp as they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Smoothing {
    /// Steps everywhere, for a very slow computer.
    None,
    /// Finds the steps in the finished picture and smooths them, whatever they come from. What is thinner than a pixel
    /// still breaks up.
    Soft,
    /// Four samples for each pixel. Only the outlines of shapes get smooth.
    #[default]
    Samples,
    /// Samples, also for the holes in leaves and fences, then what `soft` does for the steps that are left.
    Best,
}

impl Default for Sky {
    fn default() -> Self {
        Self {
            mood: Mood::Studio,
            picture: None,
            next: None,
            blend: 0.,
            turn: 0.,
            strength: 1.,
            haze: None,
            sun: None,
            sun_energy: 1.,
            sun_color: None,
            ambient: 1.,
            ambient_color: None,
            color: None,
            fog: None,
            shadows: true,
            shadow_distance: None,
            exposure: 0.,
            tone: None,
            saturation: 1.,
            glow: None,
            halo: 0.,
            bloom: 0.,
            halation: 0.,
            grain: 0.,
            lut: None,
            contrast: None,
            vignette: None,
            tint_dark: None,
            tint_bright: None,
            occlusion: 0.,
            occlusion_radius: None,
            occlusion_quality: Detail::Medium,
            air: None,
            smoothing: None,
            lamps: 32,
        }
    }
}

impl Sky {
    pub fn new(mood: Mood) -> Self {
        Self { mood, ..Self::default() }
    }
    /// A file below `assets`, see [`Sky::picture`].
    pub fn picture(file: &str) -> Self {
        Self { mood: Mood::Day, picture: Some(file.into()), ..Self::default() }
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
    agentengine_land::types(types);
    types.add::<crate::sound::SoundSource>().add::<crate::sound::Sounds>();
    types.add::<crate::WalkArea>().add::<crate::WalkLink>();
    // What came later leaves its name to a component of the game.
    types.offer::<Look>().offer::<Flash>().offer::<crate::Freeze>().offer::<crate::Rig>();
    types.offer::<crate::Room>().offer::<crate::Hearing>().offer::<crate::Surface>().offer::<crate::Music>();
    types.add::<Mesh>().add::<Material>().add::<Light>().add::<Camera>().add::<Sky>().add::<Hidden>();
    // Games may have had their own before.
    types.offer::<crate::Sway>().offer::<crate::Water>().offer::<crate::Fades>().offer::<crate::Trail>().offer::<Air>();
    types.offer::<crate::Probes>().offer::<crate::Movable>();
}
