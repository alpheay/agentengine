//! Light that the solid scene throws from wall to wall, kept at the points of a grid. [`Probes`] says where, and
//! `Probes.md` beside the README how it is meant.
//!
//! A [`Bake`] is what stands still, as light sees it: for each probe a small picture of how far it sees, and for each
//! source of light alone what comes to the probe from it, also over several walls. What a picture needs is the sum of
//! that with the colors of its lamps. So a lamp that flickers costs a sum and no bake, and since the sum begins anew
//! each time, a picture never depends on the ones before.
use super::{Gpu, Result, ScenePass, device::Resources, linear};
use crate::{Directional, Environment, Pose, Probes, Scene, View, pose::*};
use agentengine_core::{Fault, Vec3};
use agentengine_gpu::wgpu::*;
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::time::Instant;

mod bake;
mod file;
mod still;
use bake::{From, Going, Set, Tools};
pub(super) use still::hash;
use still::{Name, Names, Still};

/// Texels along a side of the six pictures of a probe, as in `include/probes.wgsl`.
const SIDE: u32 = 16;
/// So many probes lie beside each other in the picture that has all of them.
const COLUMNS: u32 = 16;
/// The most that one scene can have.
const MOST: usize = 8192;
/// The most that can lie in one row, those of all boxes above each other. A texture has no more texels for their parts.
const ROW: u32 = 250;
/// The most texels for the parts of all cells. They are many if one box is long and another one wide.
const TEXELS: u64 = 1 << 24;
/// Metres along a side of the parts of a cell. Across its corners one is shorter than a wall is thick, so that hardly one has
/// a room on both sides of it.
const PART: f64 = 0.13;
/// The most parts of a cell along each axis, if there are no more than `SHORT` probes in a row.
const PARTS: u32 = 12;
const SHORT: u32 = 160;
/// The place of a probe that lies within something solid.
const NOWHERE: u32 = 0x80;

/// The light that comes to a probe, for each color: its average times the direction along each axis, and its mean.
type Light = [[f32; 4]; 3];

/// The grids of a scene, with their probes one after the other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    grids: Vec<Grid>,
    count: usize,
    /// Of the cells of all grids.
    parts: usize,
    /// Of `probe_lights`, without the last one.
    rows: u32,
    layers: u32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    /// Where the first probe is, without its shift.
    first: V3,
    cell: V3,
    count: [u32; 3],
    start: usize,
    /// Into how many parts each cell is cut along each axis, and the number of the first one of all.
    parts: [u32; 3],
    part: usize,
    /// Its first row in `probe_lights`.
    row: u32,
}
impl Grid {
    fn parts(&self) -> usize {
        self.count.iter().zip(self.parts).map(|(count, parts)| (count * parts) as usize).product()
    }
}
impl Probes {
    /// Whether they fit on the graphics card. The fault says what does.
    pub fn check(&self) -> Result<()> {
        Plan::new(self).map(|_| ())
    }
    /// What the names in a [`ProbeStore`] begin with for all that ever stood in these boxes, up to a `-`.
    pub fn name(&self) -> String {
        still::boxes(self).to_string()
    }
}
impl Plan {
    fn new(wanted: &Probes) -> Result<Self> {
        if wanted.grids.is_empty() {
            return Err(
                Fault::new("probes without a box").fix("give them a `ProbeGrid`, or the environment none of them")
            );
        }
        let mut plan = Self { layers: wanted.layers, ..Self::default() };
        for own in &wanted.grids {
            let count = own.count().ok_or_else(|| {
                Fault::new(format!("a grid of probes of {:?} metres with one every {} metres", own.size, own.spacing))
                    .fix("give a `size` and a `spacing` above 0")
            })?;
            let size = own.size.to_array().map(f64::from);
            let cell: V3 = std::array::from_fn(|i| size[i] / f64::from(count[i]));
            let center = own.center.to_array().map(f64::from);
            let first = std::array::from_fn(|i| center[i] - size[i] * 0.5 + cell[i] * 0.5);
            plan.grids.push(Grid { first, cell, count, start: plan.count, parts: [0; 3], part: 0, row: plan.rows });
            plan.rows += 3 * count[1];
            plan.count += count.iter().map(|n| *n as usize).product::<usize>();
        }
        if plan.grids.len() > GRIDS {
            return Err(Fault::new(format!("{} boxes of probes, and a scene can have {GRIDS}", plan.grids.len()))
                .fix("put some of them together into one"));
        }
        // The finest lies over the others.
        plan.grids.sort_by(|a, b| a.cell.iter().sum::<f64>().total_cmp(&b.cell.iter().sum()));
        if plan.count > MOST {
            let room: f64 =
                wanted.grids.iter().map(|own| own.size.to_array().map(f64::from).iter().product::<f64>()).sum();
            let wide = (room / MOST as f64).cbrt() * 1.05 + 0.05;
            return Err(Fault::new(format!("{} probes, and a scene can have {MOST}", plan.count))
                .fix(format!("a `spacing` of {wide:.1} metres fits, or a smaller `size`")));
        }
        let most = |axis: usize| plan.grids.iter().map(|grid| grid.count[axis]).max().unwrap_or_default();
        let longest = most(0).max(most(2)).max(plan.rows / 3);
        if longest > ROW {
            return Err(Fault::new(format!("{longest} probes in one row, and {ROW} fit beside or above each other"))
                .fix("give the boxes a wider spacing, or make them shorter"));
        }
        for grid in &mut plan.grids {
            // An even number, so that no part lies on both sides of a probe.
            let most = if longest > SHORT { 8 } else { PARTS };
            grid.parts = grid.cell.map(|v| ((v / PART * 0.5).ceil() as u32 * 2).clamp(2, most));
            grid.part = plan.parts;
            plan.parts += grid.parts();
        }
        let Extent3d { width, height, depth_or_array_layers } = plan.around();
        if u64::from(width) * u64::from(height) * u64::from(depth_or_array_layers) > TEXELS {
            return Err(Fault::new("boxes of probes that are long in different directions")
                .fix("give the long ones a wider spacing, or make them shorter"));
        }
        Ok(plan)
    }
    /// How large `probe_lights` is.
    fn lights(&self) -> Extent3d {
        let most = |axis: usize| self.grids.iter().map(|grid| grid.count[axis]).max().unwrap_or(1);
        Extent3d { width: most(0).max(3), height: self.rows + 1, depth_or_array_layers: most(2) }
    }
    /// How large `probe_parts` is. Each grid has one more part on each side.
    fn around(&self) -> Extent3d {
        let long = |grid: &Grid, axis: usize| grid.count[axis] * grid.parts[axis] + 2;
        let most = |axis: usize| self.grids.iter().map(|grid| long(grid, axis)).max().unwrap_or(1);
        let height = self.grids.iter().map(|grid| long(grid, 1)).sum::<u32>().max(1);
        Extent3d { width: most(0), height, depth_or_array_layers: most(2) }
    }
    /// `probe_parts` of `include/probes.wgsl`, from what `sort` in `probes.wgsl` has found. Around that and without it
    /// everyone has to be asked.
    fn known(&self, parts: &[u32]) -> Vec<u32> {
        const ALL: u32 = u32::from_le_bytes([63, 31, 31, -127_i8 as u8]);
        let size = self.around();
        let [width, height] = [size.width, size.height].map(|v| v as usize);
        let mut texels = vec![ALL; width * height * size.depth_or_array_layers as usize];
        let mut row = 0;
        for grid in &self.grids {
            let [x, y, _]: [usize; 3] = std::array::from_fn(|i| (grid.count[i] * grid.parts[i]) as usize);
            for (i, line) in parts.get(grid.part..).unwrap_or_default().chunks(x).take(grid.parts() / x).enumerate() {
                let at = ((i / y + 1) * height + row + i % y + 1) * width + 1;
                texels[at..at + x].copy_from_slice(line);
            }
            row += y + 2;
        }
        texels
    }
    /// How large the picture of all probes is.
    fn size(&self) -> [u32; 2] {
        [COLUMNS * 6 * SIDE, (self.count as u32).div_ceil(COLUMNS).max(1) * SIDE]
    }
    /// Each probe with its grid, in their order.
    fn probes(&self) -> impl Iterator<Item = (&Grid, [u32; 3])> {
        let mut grids: Vec<&Grid> = self.grids.iter().collect();
        grids.sort_by_key(|grid| grid.start);
        grids.into_iter().flat_map(|grid| {
            let [x, y, z] = grid.count;
            (0..x * y * z).map(move |i| (grid, [i % x, i / x % y, i / x / y]))
        })
    }
    /// Where the probes are. `places` has their last words.
    fn homes(&self, places: &[u32]) -> Vec<V3> {
        let home = |((grid, at), place): ((&Grid, [u32; 3]), &u32)| {
            let shift = shift_of(*place);
            std::array::from_fn(|i| grid.first[i] + (f64::from(at[i]) + shift[i] * 0.5) * grid.cell[i])
        };
        self.probes().zip(places).map(home).collect()
    }
    /// Where each probe is in `probe_lights`, and how many rows further the next color is.
    fn spots(&self) -> impl Iterator<Item = [u32; 4]> {
        self.probes().map(|(grid, [x, y, z])| [x, y + grid.row, z, grid.count[1]])
    }
    /// `probes` of `include/probes.wgsl`.
    fn head(&self, outside: Light) -> Head {
        let texel = |size: Extent3d| [size.width, size.height, size.depth_or_array_layers].map(|n| 1. / n as f32);
        let (light_texel, part_texel) = (texel(self.lights()), texel(self.around()));
        let mut part = 0;
        let mut head = Head {
            grids: self.grids.len() as u32,
            texel: 1. / self.size()[1] as f32,
            outside,
            // Every point lies outside of a grid without a probe.
            all: [HeadGrid { last: [-2.; 3], ..HeadGrid::default() }; GRIDS],
            pad: [0; 2],
        };
        for (to, grid) in head.all.iter_mut().zip(&self.grids) {
            *to = HeadGrid {
                scale: grid.cell.map(|v| (1. / v) as f32),
                start: grid.start as u32,
                shift: std::array::from_fn(|i| (-grid.first[i] / grid.cell[i]) as f32),
                next: grid.count[1] as f32 * light_texel[1],
                last: grid.count.map(|n| n as f32 - 1.),
                light: std::array::from_fn(|i| (0.5 + [0, grid.row, 0][i] as f32) * light_texel[i]),
                light_texel,
                parts: grid.parts.map(|n| n as f32),
                part_scale: grid.parts.map(|n| 1. / n as f32),
                // The parts of the first probe begin half a cell before it.
                part: std::array::from_fn(|i| (grid.parts[i] / 2 + 1 + [0, part, 0][i]) as f32 * part_texel[i]),
                part_texel,
                ..HeadGrid::default()
            };
            part += grid.count[1] * grid.parts[1] + 2;
        }
        head
    }
    /// `probe_homes` there.
    fn homes_on_card(&self, gpu: &Gpu, places: &[u32]) -> Buffer {
        let home =
            |([x, y, z], place): (V3, &u32)| [x as f32, y as f32, z as f32, if *place == NOWHERE { 0. } else { 1. }];
        let homes: Vec<_> = self.homes(places).into_iter().zip(places).map(home).collect();
        buffer(gpu, bytemuck::cast_slice(&homes), BufferUsages::STORAGE)
    }
    /// `probe_parts` there. Without `parts` everyone has to be asked everywhere.
    fn parts_on_card(&self, gpu: &Gpu, parts: &[u32]) -> TextureView {
        let size = self.around();
        let view = solid(gpu, "parts of probes", size, TextureFormat::Rgba8Snorm, TextureUsages::COPY_DST);
        fill(gpu, &view, &self.known(parts), size);
        view
    }
}

/// The most grids of one scene, `PROBE_GRIDS` in `include/probes.wgsl`.
const GRIDS: usize = 16;
#[derive(Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
struct HeadGrid {
    scale: [f32; 3],
    start: u32,
    shift: [f32; 3],
    next: f32,
    last: [f32; 3],
    pad: u32,
    light: [f32; 3],
    pad2: u32,
    light_texel: [f32; 3],
    pad3: u32,
    parts: [f32; 3],
    pad4: u32,
    part_scale: [f32; 3],
    pad5: u32,
    part: [f32; 3],
    pad6: u32,
    part_texel: [f32; 3],
    pad7: u32,
}
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Head {
    grids: u32,
    texel: f32,
    pad: [u32; 2],
    outside: Light,
    all: [HeadGrid; GRIDS],
}

/// How far a probe is moved, in halves of a cell.
fn shift_of(place: u32) -> V3 {
    let [_, x, y, z] = place.to_le_bytes().map(|byte| f64::from((byte as i8).max(-127)) / 127.);
    [x, y, z]
}
fn place_of(shift: V3) -> u32 {
    let [x, y, z] = shift.map(|v| ((v.clamp(-1., 1.) * 127.).round() as i8).to_le_bytes()[0]);
    u32::from_le_bytes([0, x, y, z])
}

/// `root_of` in `probes.wgsl`, for each color.
fn roots_of(light: &Light) -> Light {
    light.map(|[x, y, z, mean]| {
        let mean = mean.max(0.);
        let size = (x * x + y * y + z * z).sqrt();
        let way = size.min(0.75 * mean);
        let root = (0.5 * (mean + (mean * mean - 4. / 3. * way * way).max(0.).sqrt())).sqrt();
        let part = way / (size * root).max(1e-12);
        [x * part, y * part, z * part, root]
    })
}

/// A number with 16 bits, rounded to the nearest.
fn half(v: f32) -> u16 {
    let size = v.abs().min(65504.);
    // The numbers below the smallest power of two are as far from each other as those above it.
    let power = ((size.to_bits() >> 23) as i32 - 127).max(-14);
    let steps = size * f32::from_bits(((137 - power) as u32) << 23);
    let bits = (((power + 14) as u32) << 10) + steps.round_ties_even() as u32;
    bits as u16 | if v < 0. { 0x8000 } else { 0 }
}

/// A source of light without its color, by all that decides where its light goes.
type Source = Vec<u32>;
/// What comes to each probe from one source.
struct Sum {
    light: Vec<Light>,
    /// Whether the file has it too.
    is_kept: bool,
}
/// What shines by itself.
const OWN: u32 = 0;
const SKY: u32 = 1;
const SUN: u32 = 2;
const LAMP: u32 = 3;
/// A sky that comes only from one side, along an axis.
const ONE_SIDE: u32 = 4;

/// The sky as `probes.wgsl` wants it: how it changes along each axis, and its light in the middle.
fn sky_of(source: &Source) -> [f32; 4] {
    std::array::from_fn(|i| f32::from_bits(source[1 + i]))
}
/// The average of its light times its direction, and of the light alone.
fn average_of(source: &Source) -> [f32; 4] {
    let (part, mean) = match source[0] {
        SKY => (1. / 3., sky_of(source)[3]),
        ONE_SIDE => (1. / 8., 1. / 6.),
        _ => return [0.; 4],
    };
    let [x, y, z, _] = sky_of(source);
    [x * part, y * part, z * part, mean]
}

/// All light of a scene, each with its color.
fn sources(
    env: &Environment,
    lamps: &[(Pose, crate::Light, f64)],
    plan: &Plan,
    wanted: &Probes,
) -> Vec<(Source, [f32; 3])> {
    let mut all = vec![(vec![OWN], [1.; 3])];
    // Straight up it is `above` and straight down `below`.
    let (middle, half) = ((wanted.above + wanted.below) * 0.5, (wanted.above - wanted.below) * 0.5);
    let ambient = linear(env.ambient.to_array(), env.ambient_energy);
    let mut sky =
        |kind: u32, sky: [f32; 4], color| all.push(([kind].into_iter().chain(sky.map(f32::to_bits)).collect(), color));
    if env.ambient_along == [Vec3::ZERO; 3] {
        sky(SKY, [0., half, 0., middle], ambient);
    } else {
        // Each side is a source, so that a sky which turns into another one only gives them other colors. Their squares
        // have the same average as light that changes evenly, and with 4 / 3 of the change the same direction. No side
        // is below zero.
        for (axis, along) in env.ambient_along.iter().enumerate() {
            let along = along.to_array();
            for side in [1., -1.] {
                let color = std::array::from_fn(|i| {
                    let change = along[i] * 1.5 + if axis == 1 { ambient[i] * half } else { 0. };
                    (ambient[i] * middle + side * change * 4. / 3.).max(0.)
                });
                sky(ONE_SIDE, std::array::from_fn(|i| if i == axis { side } else { 0. }), color);
            }
        }
    }
    for sun in [&env.sun, &env.fill].into_iter().flatten().filter(|sun| sun.energy > 0.) {
        let to = sun_of(sun).map(|v| (v as f32).to_bits());
        all.push(([SUN].into_iter().chain(to).collect(), linear(sun.color.to_array(), sun.energy)));
    }
    for (pose, light, near) in lamps {
        let at = pose.origin;
        if !(light.range > 0. && light.energy > 0. && plan.is_near(at, light.range)) {
            continue;
        }
        // Turning a lamp that shines everywhere changes nothing.
        let to = if light.spot.is_some() { scale(pose.orthonormal().axes[2], -1.) } else { [0.; 3] };
        let cone = light.spot.map_or([-2., 0.], |spot| {
            [agentengine_core::real::cos(f64::from(spot.angle).to_radians()) as f32, 1. / spot.attenuation]
        });
        let numbers = at.map(|v| v as f32).into_iter().chain([1. / light.range as f32]);
        // As its own shadows have it, see `Lamp::shape`.
        let near = if *near > 0. { near.min(light.range * 0.5) } else { light.range / 64. };
        let numbers = numbers.chain(to.map(|v| v as f32)).chain([light.attenuation]).chain(cone).chain([near as f32]);
        let source = [LAMP].into_iter().chain(numbers.map(f32::to_bits)).collect();
        all.push((source, linear(light.color.to_array(), light.energy)));
    }
    all
}
/// The way to the sun in steps of a degree, so that one that wanders all day is not worked out for each picture.
fn sun_of(sun: &Directional) -> V3 {
    normalize(sun.pose.orthonormal().axes[2].map(|v| (v * 64.).round()))
}
impl Plan {
    fn is_near(&self, at: V3, range: f64) -> bool {
        self.grids.iter().any(|grid| {
            let far: V3 = std::array::from_fn(|i| {
                let low = grid.first[i] - grid.cell[i];
                let high = grid.first[i] + grid.cell[i] * f64::from(grid.count[i]);
                (low - at[i]).max(at[i] - high).max(0.)
            });
            length(far) < range
        })
    }
}

/// What stands still, as light sees it.
pub struct Bake {
    /// Of all that it depends on besides the light.
    key: String,
    plan: Plan,
    /// Where each probe is in its cell, see `place_of`.
    places: Vec<u32>,
    /// `EACH` for each probe, one over the way to what it sees, as 16 bits.
    depths: Vec<u16>,
    /// Who sees the parts of the cells.
    parts: Vec<u32>,
    /// All that on the card.
    view: TextureView,
    homes: Buffer,
    known: TextureView,
    sums: HashMap<Source, Sum>,
    /// Seconds that it took, or none if it was in a file.
    seconds: Option<f64>,
    /// To work out more light. Without it the scene is drawn again for that.
    set: Option<bake::Set>,
}
impl Bake {
    fn new(gpu: &Gpu, key: String, plan: Plan, places: Vec<u32>, depths: Vec<u16>, parts: Vec<u32>) -> Self {
        let view = bake::depths_on_card(gpu, plan.size(), Some(&depths));
        let (homes, known) = (plan.homes_on_card(gpu, &places), plan.parts_on_card(gpu, &parts));
        Self { key, plan, places, depths, parts, view, homes, known, sums: HashMap::new(), seconds: None, set: None }
    }
    /// The light of one picture.
    fn light(&self, sources: &[(Source, [f32; 3])]) -> Vec<Light> {
        let mut all = vec![Light::default(); self.plan.count];
        for (source, color) in sources {
            let Some(sum) = self.sums.get(source) else { continue };
            for (to, light) in all.iter_mut().zip(&sum.light) {
                for ((to, light), color) in to.iter_mut().zip(light).zip(color) {
                    (0..4).for_each(|i| to[i] += light[i] * color);
                }
            }
        }
        all
    }
}
fn buffer(gpu: &Gpu, bytes: &[u8], usage: BufferUsages) -> Buffer {
    let buffer = gpu.device.create_buffer(&BufferDescriptor {
        label: Some("probes"),
        size: bytes.len().max(16) as u64,
        usage: usage | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&buffer, 0, bytes);
    buffer
}

/// How the light of the probes was made, see [`Renderer::probes`](crate::Renderer::probes).
#[derive(Clone, Debug, Default)]
pub struct ProbeReport {
    pub probes: Vec<ProbeSeen>,
    /// Seconds that the last bake took, or `None` if it came from the store.
    pub seconds: Option<f64>,
    /// Lamps and suns that shine on the probes.
    pub lamps: usize,
    /// False while a window shows the light of before.
    pub is_ready: bool,
    /// How often the solid scene was drawn for them since the start.
    pub bakes: u64,
    /// How often light was worked out for a lamp that is new or has moved.
    pub lit: u64,
    /// Nodes that stop light and throw it back.
    pub nodes: usize,
}
/// One probe of a [`ProbeReport`].
#[derive(Clone, Copy, Debug)]
pub struct ProbeSeen {
    /// In the world.
    pub at: Vec3,
    /// Its light on average, linear. None if it lies within something solid.
    pub light: Option<Vec3>,
}

/// Where bakes are kept between two starts of a program: read one by its name, and write one. A name begins with that of the
/// boxes, see [`Probes::name`].
pub trait ProbeStore: Send {
    fn load(&self, name: &str) -> Option<Vec<u8>>;
    fn save(&self, name: &str, bytes: &[u8]);
}

/// The light of the probes, shared by all views.
#[derive(Default)]
pub(super) struct Baker {
    tools: Option<Tools>,
    names: Names,
    /// What stood still in the last picture, and since when `bake` is of that.
    stamp: Option<Name>,
    bake: Option<Bake>,
    going: Option<Going>,
    pub store: Option<Box<dyn ProbeStore>>,
    /// Show pictures while a bake goes on, with the light of the last one.
    pub is_patient: bool,
    /// The light of each probe in this picture, and that outside of the grids.
    light: Vec<Light>,
    outside: Light,
    /// What they are of, and how often they were new.
    colors: Vec<(Source, [f32; 3])>,
    edition: u64,
    bakes: u64,
    lit: u64,
    nodes: usize,
    /// So many pictures had no probes since the last one that had some.
    unused: u32,
}

/// After so many pictures without probes the solid scene is let go of. The light stays.
const UNUSED: u32 = 60;
/// So much light is kept for lamps that come back, one for each source and probe. That is 6 MB.
const KEPT: usize = 1 << 17;

impl Baker {
    /// Make all pipelines that views with probes can need, for the materials that are loaded for such views.
    pub fn load(&mut self, gpu: &Gpu, cache: &Resources) -> Result<()> {
        let with_probes = cache.programs.loaded.iter().filter(|((.., extra), _)| extra.probes != 0);
        let mut kinds = with_probes.flat_map(|(_, materials)| &materials.kinds).peekable();
        if kinds.peek().is_none() {
            return Ok(());
        }
        self.tools(gpu, cache)?.compile(gpu, &cache.layouts, kinds)
    }
    fn tools(&mut self, gpu: &Gpu, cache: &Resources) -> Result<&mut Tools> {
        if self.tools.is_none() {
            self.tools = Some(Tools::new(gpu, &cache.shaders)?);
        }
        Ok(self.tools.as_mut().expect("made above"))
    }
    /// Everything that a picture needs. It is what follows from the scene, unless `is_patient`.
    pub fn follow(
        &mut self,
        gpu: &Gpu,
        scene: &Scene,
        view: &View,
        wanted: &Probes,
        pass: &ScenePass,
        cache: &mut Resources,
    ) -> Result<()> {
        let from = &From { scene, env: &view.environment, wanted, pass };
        let still = Still::new(scene, wanted);
        (self.nodes, self.unused) = (still.nodes, 0);
        let text = self.tools(gpu, cache)?.text;
        if self.stamp != Some(still.stamp) {
            let (programs, shaders) = (&mut cache.programs, &cache.shaders);
            let name = self.names.of(scene, wanted, text, |shader| programs.hash(gpu, shaders, shader))?;
            let key = format!("{}-{name}", wanted.name());
            if self.bake.as_ref().is_some_and(|bake| bake.key == key) {
                self.going = None;
            } else if self.going.as_ref().is_none_or(|going| going.key != key) {
                self.begin(gpu, from, key, Plan::new(wanted)?, cache)?;
            }
            self.stamp = Some(still.stamp);
        }
        while self.going.is_some() {
            self.step(gpu)?;
            if self.is_patient {
                break;
            }
        }
        self.shine(gpu, from, &still.lamps, cache)
    }

    /// Another scene stands still now. Take it from the store, or begin to work it out.
    fn begin(&mut self, gpu: &Gpu, from: &From, key: String, plan: Plan, cache: &mut Resources) -> Result<()> {
        self.going = None;
        let kept = self.store.as_ref().and_then(|store| store.load(&key));
        if let Some(bake) = kept.and_then(|bytes| Bake::read(gpu, &key, plan.clone(), &bytes)) {
            self.change(Some(bake));
            return Ok(());
        }
        let began = Instant::now();
        let tools = self.tools.as_mut().expect("made before");
        let set = Set::new(gpu, tools, from, &self.names, plan, cache)?;
        self.bakes += 1;
        self.going = Some(Going::new(key, set, began));
        Ok(())
    }
    fn step(&mut self, gpu: &Gpu) -> Result<()> {
        let (Some(going), Some(tools)) = (&mut self.going, &self.tools) else { return Ok(()) };
        let Some((places, depths, parts)) = going.step(gpu, tools)? else { return Ok(()) };
        let Some(going) = self.going.take() else { return Ok(()) };
        let (key, set, seconds) = going.done();
        let bake = Bake::new(gpu, key, set.plan().clone(), places, depths, parts);
        self.change(Some(Bake { seconds: Some(seconds), set: Some(set), ..bake }));
        Ok(())
    }
    /// Another bake has other light, even if all lamps are those of the last picture.
    fn change(&mut self, bake: Option<Bake>) {
        (self.bake, self.colors) = (bake, Vec::new());
    }

    /// The sum of all light, for the colors of this picture.
    fn shine(
        &mut self,
        gpu: &Gpu,
        from: &From,
        lamps: &[(Pose, crate::Light, f64)],
        cache: &mut Resources,
    ) -> Result<()> {
        let &From { env, wanted, .. } = from;
        let Some(bake) = &mut self.bake else {
            // Nothing is known yet, so it is as light as outside.
            self.show(sources(env, &[], &Plan::default(), wanted));
            return Ok(());
        };
        let colors = sources(env, lamps, &bake.plan, wanted);
        let is_same = |((old, _), (new, _)): (&(Source, _), &(Source, _))| old == new;
        let rests =
            self.colors.is_empty() || self.colors.len() == colors.len() && self.colors.iter().zip(&colors).all(is_same);
        // The first time also the lamps that are off, so that nobody waits when they go on.
        let is_first = bake.sums.is_empty();
        let on =
            |(pose, light, near): &(Pose, crate::Light, f64)| (*pose, crate::Light { energy: 1., ..*light }, *near);
        let others = is_first.then(|| sources(env, &lamps.iter().map(on).collect::<Vec<_>>(), &bake.plan, wanted));
        let mut missing: Vec<Source> = Vec::new();
        for (source, _) in colors.iter().chain(others.iter().flatten()) {
            if !bake.sums.contains_key(source) && !missing.contains(source) {
                missing.push(source.clone());
            }
        }
        // While another scene is worked out, a lamp that is new waits for that.
        if !missing.is_empty() && self.going.is_none() {
            let began = Instant::now();
            let tools = self.tools.as_mut().expect("made before");
            if bake.set.is_none() {
                let mut set = Set::new(gpu, tools, from, &self.names, bake.plan.clone(), cache)?;
                set.look_again(gpu, tools, &bake.places)?;
                bake.set = Some(set);
            }
            if (bake.sums.len() + missing.len()) * bake.plan.count > KEPT {
                bake.sums.retain(|source, _| colors.iter().any(|(used, _)| used == source));
            }
            self.lit += missing.len() as u64;
            for some in missing.chunks(bake::AT_ONCE) {
                let set = bake.set.as_ref().expect("made above");
                let sums = set.light(gpu, tools, bake, some)?;
                let sums = sums.into_iter().map(|light| Sum { light, is_kept: is_first });
                bake.sums.extend(some.iter().cloned().zip(sums));
            }
            bake.seconds = Some(bake.seconds.unwrap_or_default() + began.elapsed().as_secs_f64());
            self.colors.clear();
        }
        // A lamp on its way is elsewhere in each picture. Only where it rests is worth another file.
        if rests && self.going.is_none() {
            let mut is_new = is_first;
            for (source, _) in &colors {
                is_new |= bake.sums.get_mut(source).is_some_and(|sum| !std::mem::replace(&mut sum.is_kept, true));
            }
            if let Some(store) = self.store.as_ref().filter(|_| is_new) {
                store.save(&bake.key, &bake.write());
            }
        }
        self.show(colors);
        Ok(())
    }
    /// The sum of this light, if it is another than in the last picture.
    fn show(&mut self, colors: Vec<(Source, [f32; 3])>) {
        if self.colors != colors {
            self.light = self.bake.as_ref().map(|bake| bake.light(&colors)).unwrap_or_default();
            self.outside = Light::default();
            for (source, color) in &colors {
                for (to, color) in self.outside.iter_mut().zip(color) {
                    to.iter_mut().zip(average_of(source)).for_each(|(to, light)| *to += light * color);
                }
            }
            (self.colors, self.edition) = (colors, self.edition + 1);
        }
    }

    /// Forget the pipelines, after an edit of a shader.
    pub fn forget(&mut self) {
        (self.tools, self.stamp, self.going) = (None, None, None);
        self.change(None);
    }
    /// This picture has no probes.
    pub fn rest(&mut self) {
        self.unused = self.unused.saturating_add(1);
        if self.unused == UNUSED {
            (self.names, self.stamp, self.going) = (Names::default(), None, None);
            if let Some(bake) = &mut self.bake {
                bake.set = None;
            }
        }
    }
    pub fn report(&self) -> Option<ProbeReport> {
        let bake = self.bake.as_ref().filter(|_| self.unused == 0)?;
        let seen = |((home, place), light): ((V3, &u32), &Light)| ProbeSeen {
            at: Vec3::from(home.map(|v| v as f32)),
            light: (*place != NOWHERE).then(|| Vec3::from(light.map(|color| color[3]))),
        };
        Some(ProbeReport {
            probes: bake.plan.homes(&bake.places).into_iter().zip(&bake.places).zip(&self.light).map(seen).collect(),
            seconds: bake.seconds,
            lamps: self.colors.iter().filter(|(source, _)| [SUN, LAMP].contains(&source[0])).count(),
            is_ready: self.going.is_none(),
            bakes: self.bakes,
            lit: self.lit,
            nodes: self.nodes,
        })
    }
}

/// The probes as one view reads them: what `include/probes.wgsl` has. Views that are drawn at once can have other lamps, so
/// each has its own.
pub(super) struct Shown {
    pub head: Buffer,
    pub homes: Buffer,
    pub depths: TextureView,
    pub lights: TextureView,
    pub parts: TextureView,
    /// Of the baker.
    edition: u64,
}
impl Shown {
    /// `white` stands for the depths of no probe.
    pub fn new(gpu: &Gpu, bake: Option<&Bake>, white: &TextureView) -> Self {
        let none = Plan::default();
        let plan = bake.map_or(&none, |bake| &bake.plan);
        Self {
            head: buffer(gpu, bytemuck::bytes_of(&plan.head(Light::default())), BufferUsages::UNIFORM),
            homes: bake.map_or_else(|| plan.homes_on_card(gpu, &[]), |bake| bake.homes.clone()),
            parts: bake.map_or_else(|| plan.parts_on_card(gpu, &[]), |bake| bake.known.clone()),
            depths: bake.map_or(white, |bake| &bake.view).clone(),
            lights: solid(gpu, "light of probes", plan.lights(), TextureFormat::Rgba16Float, TextureUsages::COPY_DST),
            edition: 0,
        }
    }
    fn write(&mut self, gpu: &Gpu, baker: &Baker) {
        self.edition = baker.edition;
        let none = Plan::default();
        let plan = baker.bake.as_ref().map_or(&none, |bake| &bake.plan);
        gpu.queue.write_buffer(&self.head, 0, bytemuck::bytes_of(&plan.head(roots_of(&baker.outside))));
        let size = plan.lights();
        let [width, height] = [size.width, size.height].map(|v| v as usize);
        let mut texels = vec![[0u16; 4]; width * height * size.depth_or_array_layers as usize];
        for (light, [x, y, z, rows]) in baker.light.iter().zip(plan.spots()) {
            for (i, color) in roots_of(light).iter().enumerate() {
                let row = z as usize * height + y as usize + i * rows as usize;
                texels[row * width + x as usize] = color.map(half);
            }
        }
        fill(gpu, &self.lights, &texels, size);
    }
}
/// A texture with three axes.
fn solid(gpu: &Gpu, label: &str, size: Extent3d, format: TextureFormat, more: TextureUsages) -> TextureView {
    let texture = gpu.device.create_texture(&TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D3,
        format,
        usage: TextureUsages::TEXTURE_BINDING | more,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    texture.create_view(&Default::default())
}
fn fill<T: Pod>(gpu: &Gpu, to: &TextureView, texels: &[T], size: Extent3d) {
    let layout = TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(size_of::<T>() as u32 * size.width),
        rows_per_image: Some(size.height),
    };
    gpu.queue.write_texture(to.texture().as_image_copy(), bytemuck::cast_slice(texels), layout, size);
}
impl ScenePass {
    /// Bind the light of the probes, or let go of it.
    pub(super) fn surround(&mut self, gpu: &Gpu, baker: Option<&Baker>) {
        let Some(baker) = baker else {
            if self.probes.take().is_some() {
                self.relight();
            }
            return;
        };
        let bake = baker.bake.as_ref();
        if self.probes.as_ref().is_none_or(|shown| shown.depths != *bake.map_or(&self.white, |bake| &bake.view)) {
            self.probes = Some(Shown::new(gpu, bake, &self.white));
            self.relight();
        }
        if let Some(shown) = self.probes.as_mut().filter(|shown| shown.edition != baker.edition) {
            shown.write(gpu, baker);
        }
    }
    pub(super) fn around(&self) -> &Shown {
        self.probes.as_ref().unwrap_or(&self.nothing)
    }
}
