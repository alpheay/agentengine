//! What land is made of, as colors and patterns.
use crate::terrain::Paint;
use agentengine_core::Color;
use agentengine_reflect::{Component, Reflect};

/// Colors and patterns that belong together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum Theme {
    /// Green, with brown paths and grey rock.
    #[default]
    Meadow,
    /// Darker ground, as under trees.
    Forest,
    Autumn,
    Desert,
    Snow,
    /// Black sand and dark rock.
    Ash,
}

/// A small pattern made in code, so that a color does not look like plastic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
pub enum Grain {
    /// None at all.
    Plain,
    #[default]
    Grass,
    Earth,
    Sand,
    Rock,
    Snow,
}

/// One material of a terrain. Whatever is missing comes from the theme.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(default, text = "like")]
pub struct Layer {
    /// The name of a file in `assets/materials`, which brings the pictures and all that is missing here:
    /// `terrain_look = { ground = "meadow", path = "dirt" }`.
    #[reflect(added)]
    pub like: Option<String>,
    pub color: Option<Color>,
    /// It goes over into this one in large soft spots.
    pub second: Option<Color>,
    pub grain: Option<Grain>,
    /// A picture below `assets` in place of the grain. It is multiplied with the colors.
    pub texture: Option<String>,
    /// A picture of bumps that belongs to it.
    pub normal: Option<String>,
    /// How many metres the picture or the grain covers before it repeats.
    #[reflect(min = 0.01)]
    pub size: Option<f32>,
    #[reflect(min = 0, max = 1)]
    pub roughness: Option<f32>,
}

/// What a [`Terrain`](crate::Terrain) is made of. `cliff` is where it is steep, `peak` where it is high, `shore` where
/// it is low or beside a lake, `path` where a path was painted, and `ground` is everywhere else.
#[derive(Clone, Debug, PartialEq, Reflect, Component)]
#[reflect(default)]
pub struct TerrainLook {
    pub theme: Theme,
    pub ground: Layer,
    pub path: Layer,
    pub shore: Layer,
    pub cliff: Layer,
    pub peak: Layer,
    /// From which slope there is cliff, and from which there is nothing else, in degrees.
    #[reflect(min = 0, max = 90)]
    pub steep: [f32; 2],
    /// Above this height over the entity there is `peak`.
    pub peaks_from: Option<f32>,
    /// Below this height over the entity there is `shore`.
    pub shore_to: Option<f32>,
    /// How strong the pattern is, from 0 to 1.
    #[reflect(min = 0, max = 1)]
    pub grain: f32,
    /// Flat triangles with one color each, for a world of few corners. Give the terrain a `cell` of 2 to 4 metres with it.
    pub faceted: bool,
}

impl Default for TerrainLook {
    fn default() -> Self {
        let layer = Layer::default;
        Self {
            theme: Theme::Meadow,
            ground: layer(),
            path: layer(),
            shore: layer(),
            cliff: layer(),
            peak: layer(),
            steep: [32., 42.],
            peaks_from: None,
            shore_to: None,
            grain: 0.6,
            faceted: false,
        }
    }
}

/// A layer without gaps.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub color: Color,
    pub second: Color,
    pub grain: Grain,
    pub texture: Option<String>,
    pub normal: Option<String>,
    pub size: f32,
    pub roughness: f32,
}

impl Theme {
    /// `ground`, `path`, `shore`, `cliff` and `peak`: color, second color, grain.
    fn layers(self) -> [(u32, u32, Grain); 5] {
        use Grain::{Earth, Grass, Rock, Sand, Snow};
        match self {
            Self::Meadow => [
                (0x67924a, 0x8ca85a, Grass),
                (0xa07c54, 0x8c6a47, Earth),
                (0xc0ab7c, 0x9c8a63, Sand),
                (0x86806f, 0x6c675c, Rock),
                (0x9a9a92, 0x7f8478, Rock),
            ],
            Self::Forest => [
                (0x4b7438, 0x66803e, Grass),
                (0x80603f, 0x6b5138, Earth),
                (0x8f8259, 0x74694a, Earth),
                (0x73726a, 0x5b5d57, Rock),
                (0x82857d, 0x6b7268, Rock),
            ],
            Self::Autumn => [
                (0x9a8c3e, 0xb3893a, Grass),
                (0x86603f, 0x6d4d34, Earth),
                (0xa8946a, 0x877652, Earth),
                (0x7f7566, 0x655d52, Rock),
                (0x948c7f, 0x7a7266, Rock),
            ],
            Self::Desert => [
                (0xdcae6c, 0xcb9656, Sand),
                (0xc08d55, 0xad7b48, Earth),
                (0xe9cf9b, 0xd9b67d, Sand),
                (0xb87a4e, 0x9a5f3e, Rock),
                (0xe0b67c, 0xcf9c62, Sand),
            ],
            Self::Snow => [
                (0xeaf1f8, 0xd3e0ee, Snow),
                (0xb9aa98, 0xa09283, Earth),
                (0xbfcbd4, 0xa5b4bf, Sand),
                (0x78808b, 0x626a75, Rock),
                (0xf7fafd, 0xe6eef6, Snow),
            ],
            Self::Ash => [
                (0x4a4644, 0x5b5450, Earth),
                (0x6b5e55, 0x584d46, Earth),
                (0x35322f, 0x45403c, Sand),
                (0x39363a, 0x2b292c, Rock),
                (0x57514d, 0x6a4a3c, Rock),
            ],
        }
    }
}

impl TerrainLook {
    /// `ground`, `path`, `shore`, `cliff` and `peak`, with what the theme has for the gaps.
    pub fn layers(&self) -> [Material; 5] {
        let own = [&self.ground, &self.path, &self.shore, &self.cliff, &self.peak];
        let theme = self.theme.layers();
        std::array::from_fn(|i| {
            let (layer, (color, second, grain)) = (own[i], theme[i]);
            let hex = |hex: u32| Color::hex(hex << 8 | 0xff);
            let color = layer.color.unwrap_or_else(|| hex(color));
            // The second color of the theme would not suit another first one.
            let other = layer.color.map_or_else(|| hex(second), |color| color.darkened(0.12));
            let pictured = layer.texture.is_some();
            let (color, second) = match (pictured, layer.color, layer.second) {
                (true, None, None) => (Color::WHITE, Color::WHITE),
                (_, _, second) => (color, second.unwrap_or(other)),
            };
            let grain = layer.grain.unwrap_or(grain);
            let (size, roughness) = match grain {
                Grain::Rock => (7., 0.85),
                Grain::Snow => (5., 0.55),
                Grain::Sand => (4., 0.9),
                _ => (3.5, 0.95),
            };
            Material {
                color,
                second,
                grain,
                texture: layer.texture.clone(),
                normal: layer.normal.clone(),
                size: layer.size.unwrap_or(size),
                roughness: layer.roughness.unwrap_or(roughness),
            }
        })
    }
}

impl Paint {
    /// Its place in [`Spot::paint`](crate::Spot::paint).
    pub fn index(self) -> usize {
        match self {
            Self::Path => 0,
            Self::Shore => 1,
            Self::Cliff => 2,
            Self::Peak => 3,
        }
    }
}
