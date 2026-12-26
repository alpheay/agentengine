//! Shadows of lamps, how many lamps a picture can have, and what became of each of them.
use crate::NodeId;
use agentengine_core::Color;

/// Compiles the example in the guide.
#[cfg(doctest)]
#[doc = include_str!("../Lamps.md")]
struct Guide;

/// Makes the lamp of a node cast a shadow, see [`Node::casts`](crate::Node::casts).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampShadow {
    /// How far the soft edge of a shadow reaches to either side, per metre between the lamp and
    /// the surface. A smaller number takes a larger map. 0 is as sharp as the maps allow.
    pub softness: f32,
    /// Nothing closer to the lamp casts a shadow, for example its own housing. 0 stands for
    /// a 64th of the range.
    pub near: f64,
    /// Multiplies the distance that keeps a surface out of its own shadow. Raise it if stripes
    /// show up on a surface, lower it if a shadow does not touch its object.
    pub bias: f32,
    /// How dark the shadow is, from 0 to 1.
    pub opacity: f32,
    /// Multiplies the size of the lamp in the picture where the renderer decides which lamps
    /// come first.
    pub importance: f32,
}
impl Default for LampShadow {
    fn default() -> Self {
        Self { softness: 0.012, near: 0., bias: 1., opacity: 1., importance: 1. }
    }
}

/// How many lamps a picture can have and what their shadows can cost, for
/// [`Renderer::set_lamp_quality`](crate::Renderer::set_lamp_quality).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LampQuality {
    /// The most lamps in one picture. Above 32, or as soon as a lamp takes a map from the atlas,
    /// the lamps are sorted into the cells of a grid, and an object can have all of them. With a
    /// shadow from the atlas a picture has room for at least 256. Else an object has the first
    /// 8 lamps and the first 8 spotlights that reach it.
    pub lamps: u32,
    /// Width and height of the texture that holds the shadow maps of all lamps, a power of two.
    pub shadow_size: u32,
    /// How many maps a picture can draw again because something moved. A lamp that shines
    /// everywhere has up to six. A map that is needed for the first time is always drawn. While particles cast shadows,
    /// half of it is for theirs, which change in every picture: the largest lamps come first. With `u32::MAX` no map is
    /// ever late, and size and place of all maps follow from the picture alone, whatever was drawn before.
    pub redraws: u32,
}
impl Default for LampQuality {
    fn default() -> Self {
        Self { lamps: 32, shadow_size: 4096, redraws: 64 }
    }
}

/// Why a lamp that asked for a shadow has none in this picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Its light does not reach into the picture. If it had a map it keeps it for a while.
    OutOfPicture,
    /// The picture has more lamps than [`LampQuality::lamps`].
    TooManyLamps,
    /// Its light covers only a few pixels.
    TooSmall,
    /// All maps have the smallest size, and the atlas is full. Raise
    /// [`LampQuality::shadow_size`] or [`LampShadow::importance`].
    AtlasFull,
}

/// The shadow of one lamp in the last picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LampMap {
    /// The lamp did not ask for one.
    None,
    /// The only `Spot { shadow: true, .. }` without `Node::casts` has a map of its own, which is
    /// drawn for every picture.
    Single {
        size: u32,
    },
    Atlas {
        /// Width and height of one map, in texels.
        size: u32,
        /// 1 for a cone and 6 for a lamp that shines everywhere or nearly so.
        faces: u32,
        /// How many of them were drawn for this picture.
        redrawn: u32,
        /// How many pictures it has waited for its turn since something moved.
        waiting: u32,
        /// Below 1 while the shadow fades out, or as chosen in `LampShadow::opacity`.
        opacity: f32,
    },
    Refused(Refusal),
}

/// One visible lamp of the scene.
#[derive(Clone, Copy, Debug)]
pub struct LampState {
    pub node: NodeId,
    /// In the world, like `axis`, the direction of a spotlight.
    pub place: [f64; 3],
    pub axis: [f64; 3],
    pub range: f64,
    /// Half the angle of the cone in degrees.
    pub angle: Option<f32>,
    /// Whether its light can reach what the camera sees.
    pub in_picture: bool,
    /// How much of its light the picture has: 0 for a lamp that was left out, and less than 1
    /// for one that is about to be.
    pub light: f32,
    pub shadow: LampMap,
}

/// What the last picture did with the lamps, see [`Renderer::lamps`](crate::Renderer::lamps).
#[derive(Clone, Debug, Default)]
pub struct LampReport {
    /// All visible lamps in the order of the scene.
    pub lamps: Vec<LampState>,
    /// The most lamps this picture can have.
    pub limit: usize,
    /// Whether the lamps are sorted into a grid, so that an object can have any number of them.
    pub grid: bool,
    /// Width and height of the atlas, 0 as long as no lamp needs it.
    pub atlas: u32,
    /// How much of it is taken, from 0 to 1.
    pub taken: f32,
    /// Maps drawn for this picture.
    pub redrawn: u32,
}

/// A line of [`LampReport::lines`] in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampLine {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub color: Color,
}

impl LampReport {
    /// The lamps that asked for a shadow and got none, with the reason.
    pub fn refused(&self) -> impl Iterator<Item = (NodeId, Refusal)> + '_ {
        self.lamps.iter().filter_map(|l| match l.shadow {
            LampMap::Refused(why) => Some((l.node, why)),
            _ => None,
        })
    }
    /// The lamps that are missing in the picture although their light reaches into it.
    pub fn dropped(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.lamps.iter().filter(|l| l.light == 0. && l.in_picture).map(|l| l.node)
    }
    /// The reach of every lamp as lines: three circles, or a cone. Yellow has a shadow, white
    /// needs none, red was refused one, and grey is not in the picture.
    pub fn lines(&self) -> Vec<LampLine> {
        const STEPS: usize = 24;
        let mut lines = vec![];
        for l in &self.lamps {
            let color = match l.shadow {
                _ if l.light == 0. => Color::new(0.5, 0.5, 0.5, 1.),
                LampMap::None => Color::WHITE,
                LampMap::Refused(_) => Color::new(1., 0.2, 0.1, 1.),
                _ => Color::new(1., 0.85, 0.2, 1.),
            };
            use crate::pose::{add, cross, normalize, scale};
            let mut line = |from, to| lines.push(LampLine { from, to, color });
            let mut circle = |middle, a: [f64; 3], b: [f64; 3], radius: f64| {
                let at = |i: usize| {
                    let turn = i as f64 / STEPS as f64 * std::f64::consts::TAU;
                    let (sin, cos) = (agentengine_core::real::sin(turn), agentengine_core::real::cos(turn));
                    add(middle, add(scale(a, cos * radius), scale(b, sin * radius)))
                };
                (0..STEPS).for_each(|i| line(at(i), at(i + 1)));
            };
            let Some(angle) = l.angle else {
                let [x, y, z] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
                for (a, b) in [(x, y), (y, z), (z, x)] {
                    circle(l.place, a, b, l.range);
                }
                continue;
            };
            let aside = if l.axis[1].abs() < 0.9 { [0., 1., 0.] } else { [1., 0., 0.] };
            let a = normalize(cross(l.axis, aside));
            let b = cross(l.axis, a);
            let angle = f64::from(angle).to_radians();
            let radius = agentengine_core::real::sin(angle) * l.range;
            let middle = add(l.place, scale(l.axis, agentengine_core::real::cos(angle) * l.range));
            circle(middle, a, b, radius);
            for side in [a, b, scale(a, -1.), scale(b, -1.)] {
                line(l.place, add(middle, scale(side, radius)));
            }
        }
        lines
    }
}

/// A line for the whole picture, and one for each lamp.
impl std::fmt::Display for LampReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let lit = self.lamps.iter().filter(|l| l.light > 0.).count();
        let shadows = self.lamps.iter().filter(|l| matches!(l.shadow, LampMap::Single { .. } | LampMap::Atlas { .. }));
        writeln!(
            f,
            "{lit} of {} lamps lit (at most {}, {}), {} with a shadow, {} maps drawn, atlas {} px, {:.0}% taken",
            self.lamps.len(),
            self.limit,
            if self.grid { "in a grid" } else { "8 and 8 spotlights per object" },
            shadows.count(),
            self.redrawn,
            self.atlas,
            self.taken * 100.
        )?;
        for l in &self.lamps {
            let [x, y, z] = l.place;
            let kind = if l.angle.is_some() { "spot" } else { "omni" };
            write!(f, "  {kind} at {x:.1} {y:.1} {z:.1}, range {:.1}, light {:.2}, ", l.range, l.light)?;
            match l.shadow {
                LampMap::None => writeln!(f, "asks for no shadow")?,
                LampMap::Single { size } => writeln!(f, "a map of its own, {size} px")?,
                LampMap::Atlas { size, faces, redrawn, waiting, opacity } => writeln!(
                    f,
                    "{faces} x {size} px, {redrawn} drawn, waits for {waiting} pictures, opacity {opacity:.2}"
                )?,
                LampMap::Refused(why) => writeln!(f, "no shadow: {why:?}")?,
            }
        }
        Ok(())
    }
}
