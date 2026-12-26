//! The lamps of one view on the card: their light, the grid that says which of them reach a pixel,
//! and an atlas with the shadow maps of all that ask for one.
mod atlas;
pub mod grid;
pub mod maps;
mod waves;
use self::{
    grid::{CELLS, Grid, Lens},
    maps::{Job, Maps, Smoky},
};
use super::{
    batch::Batch,
    materials::{Materials, SHADOW},
    smoke::LightView,
    world::{Call, Frame, LAMPS, Light, View, World, compact},
};
use crate::{LampMap, LampQuality, LampReport, LampState, Refusal, pose::*};
use agentengine_core::{Fault, Result};
use agentengine_gpu::{Gpu, wgpu::*};
use bytemuck::{Pod, Zeroable};
pub use waves::{calls, reads_time};

/// The room for lamps in a picture with an atlas.
const MANY: usize = 256;

/// `LampMap` in `frame.wgsl`.
#[derive(Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
struct Row {
    to_lamp: [[f32; 4]; 3],
    tiles: [u32; 3],
    faces: u32,
    size: f32,
    spread: f32,
    depth: [f32; 2],
    radius: f32,
    bias: f32,
    opacity: f32,
    smoke: u32,
}

/// The maps to draw for one picture.
#[derive(Default)]
pub struct Drawn {
    pub jobs: Vec<Job>,
    /// The draw calls of each job.
    pub calls: Vec<Vec<Call>>,
    pub reach: compact::Lamps,
    /// No other map is in use, so the whole atlas can be cleared at once.
    pub all: bool,
    /// The faces that smoke casts a shadow in.
    pub smoke: Vec<LightView>,
    /// To call when the card is done.
    pub sent: Option<Box<dyn FnOnce() + Send>>,
}
/// What has to be bound again.
#[derive(Default)]
pub struct Rebind {
    pub buffers: bool,
    pub atlas: bool,
}

pub struct Lamps {
    pub quality: LampQuality,
    pub lights: Buffer,
    pub maps_table: Buffer,
    pub cells: Buffer,
    grid: Grid,
    maps: Option<Maps>,
    pub atlas: Option<TextureView>,
    /// The uniforms of each job, and a group for each of them.
    pub faces: Buffer,
    pub groups: Vec<BindGroup>,
    /// What the lamps that asked for a shadow got.
    outcome: Vec<(usize, Result<f64, Refusal>)>,
    planes: Option<[Plane; 6]>,
    redrawn: usize,
}

fn buffer(device: &Device, label: &str, size: usize, usage: BufferUsages) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some(label),
        size: size.next_power_of_two() as u64,
        usage: usage | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
/// Write a table, in a larger buffer if it has outgrown its own.
fn write<T: Pod>(gpu: &Gpu, to: &mut Buffer, label: &str, data: &[T], rebind: &mut Rebind) {
    let bytes: &[u8] = bytemuck::cast_slice(data);
    if to.size() < bytes.len() as u64 {
        *to = buffer(&gpu.device, label, bytes.len(), BufferUsages::STORAGE);
        rebind.buffers = true;
    }
    if !bytes.is_empty() {
        gpu.queue.write_buffer(to, 0, bytes);
    }
}
/// The distance between the uniforms of two passes.
pub fn stride(device: &Device) -> usize {
    size_of::<Frame>().next_multiple_of(device.limits().min_uniform_buffer_offset_alignment as usize)
}

impl Lamps {
    pub fn new(device: &Device) -> Self {
        let storage = |label, size| buffer(device, label, size, BufferUsages::STORAGE);
        Self {
            quality: LampQuality::default(),
            lights: storage("lights", LAMPS * size_of::<Light>()),
            maps_table: storage("lamp maps", size_of::<Row>()),
            cells: storage("lamp cells", 64),
            grid: Grid::default(),
            maps: None,
            atlas: None,
            faces: buffer(device, "lamp faces", stride(device), BufferUsages::UNIFORM),
            groups: vec![],
            outcome: vec![],
            planes: None,
            redrawn: 0,
        }
    }
    /// The most lamps in a picture that sorts them into a grid. None for one that does not.
    pub fn limit(&self, scene: &Batch) -> Option<usize> {
        // The grid holds their numbers in 16 bits.
        let limit = (self.quality.lamps as usize).clamp(1, 0xffff);
        if scene.atlas() { Some(limit.max(MANY)) } else { Some(limit).filter(|l| *l > LAMPS) }
    }
    /// The zero of all places has moved.
    pub fn shift(&mut self, by: V3) {
        if let Some(maps) = &mut self.maps {
            maps.shift(by);
        }
    }
    /// Upload the light of all lamps, and decide which shadow maps this picture draws.
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        view: &View,
        [width, height]: [u32; 2],
        exact: bool,
        world: &mut World,
        scene: &Batch,
        materials: &Materials,
        frame: &mut Frame,
        smoke: &[Bounds],
    ) -> Result<(Drawn, Rebind)> {
        let mut rebind = Rebind::default();
        let mut drawn = Drawn::default();
        let to_view = view.pose.inverse();
        write(gpu, &mut self.lights, "lights", &world.lights(&to_view), &mut rebind);
        self.planes = Some(view.frustum(view.near, view.far).planes);
        self.outcome.clear();
        self.redrawn = 0;
        if self.limit(scene).is_none() {
            self.maps = None;
            return Ok((drawn, rebind));
        }
        let lens = Lens {
            width: view.width as f32,
            height: view.height as f32,
            shift: view.shift.map(|v| v as f32),
            parallel: view.parallel,
            near: view.near as f32,
            far: view.far as f32,
        };
        if self.grid.fill(lens, &world.reaches(&to_view)) {
            write(gpu, &mut self.cells, "lamp cells", &self.grid.words, &mut rebind);
        }
        let [scale, shift, far] = self.grid.depth;
        frame.lamp_grid = [CELLS[0] as u32, CELLS[1] as u32, CELLS[2] as u32, 1];
        frame.lamp_depth = [scale, shift, far, 0.];

        let mut rows = vec![Row::default(); world.lit().count()];
        if scene.atlas() {
            // A small picture has no use for the texels of a large one.
            let most = gpu.device.limits().max_texture_dimension_2d;
            let useful = (2 * width.max(height)).next_power_of_two().max(512);
            let edge = 1 << self.quality.shadow_size.clamp(256, most).min(useful).ilog2();
            if self.atlas.as_ref().is_none_or(|a| a.texture().width() != edge) {
                self.atlas = Some(texture(&gpu.device, edge));
                (self.maps, rebind.atlas) = (None, true);
            }
            frame.lamp_depth[3] = 1. / edge as f32;
            let maps = self.maps.get_or_insert_with(|| Maps::new(edge));
            world.wave(frame.time);
            maps.disturb(&world.disturbed());
            let (indices, mut wanted): (Vec<_>, Vec<_>) = world.wanted(view, height, scene)?.into_iter().unzip();
            let camera = view.frustum(view.near, view.far);
            let none_waits = exact || self.quality.redraws == u32::MAX;
            // Smoke changes in every picture, so that has a limit all the same.
            let redraws = if none_waits { LampQuality::default().redraws } else { self.quality.redraws };
            let for_smoke = maps::count_smoky(&wanted, smoke, &camera).min(redraws / 2);
            let budget = (!none_waits).then_some(redraws - for_smoke);
            drawn.jobs = maps.choose(&mut wanted, &camera, budget);
            // From here on an early return counts as commands that were never sent.
            drawn.sent = (!drawn.jobs.is_empty()).then(|| Box::new(maps.sent(&drawn.jobs)) as _);
            drawn.all = maps.only(&drawn.jobs);

            let numbers: Vec<usize> = world.lit().map(|(lamp, _)| lamp).collect();
            for (index, w) in indices.iter().zip(&wanted) {
                self.outcome.push((*index, w.strength));
                let (Ok(strength), Some(map)) = (w.strength, maps.find(w.node)) else { continue };
                let shadow = scene.lamps[*index].shadow().unwrap_or_default();
                let number = numbers.binary_search(index).expect("only lamps of the picture are wanted");
                rows[number] = row(&maps.maps[map], &view.pose, &shadow, strength as f32);
            }
            let most = if exact { usize::MAX } else { for_smoke as usize };
            for Smoky { wanted, map, faces, strength } in maps.smoky(&wanted, smoke, &camera, most) {
                let number = numbers.binary_search(&indices[wanted]).expect("only lamps of the picture are wanted");
                rows[number].smoke = u32::from(faces) | ((strength * 255.).round() as u32) << 8;
                let map = &maps.maps[map];
                let of_face = |face: usize| {
                    let corner = map.corners[face].map(|v| u32::from(v) * atlas::TILE);
                    LightView::lamp(&map.shape, face, corner, map.size)
                };
                drawn.smoke.extend((0..6).filter(|face| faces >> face & 1 != 0).map(of_face));
            }
            self.redrawn = drawn.jobs.len();
            if !drawn.jobs.is_empty() {
                drawn.calls = world.faces(materials, maps, &drawn.jobs);
                drawn.reach = reach(maps, &drawn.jobs);
                self.uniforms(gpu, &drawn.jobs, frame)?;
            }
        } else {
            // Nobody keeps an eye on what moves without a shadow.
            self.maps = None;
        }
        write(gpu, &mut self.maps_table, "lamp maps", &rows, &mut rebind);
        Ok((drawn, rebind))
    }
    fn uniforms(&mut self, gpu: &Gpu, jobs: &[Job], frame: &Frame) -> Result<()> {
        let stride = stride(&gpu.device);
        let size = stride * jobs.len();
        if self.faces.size() < size as u64 {
            self.faces = buffer(&gpu.device, "lamp faces", size, BufferUsages::UNIFORM);
            self.groups.clear();
        }
        let maps = &self.maps.as_ref().expect("maps for these jobs").maps;
        let mut upload = gpu
            .queue
            .write_buffer_with(&self.faces, 0, BufferSize::new(size as u64).expect("at least one job"))
            .ok_or_else(|| Fault::new("Cannot stage the uniforms of the lamps"))?;
        for (i, &(map, face)) in jobs.iter().enumerate() {
            let shape = &maps[map].shape;
            let (pose, half, [a, b]) = (shape.face(face), shape.half(maps[map].size), depth(shape));
            let clip = [[1. / half, 0., 0., 0.], [0., 1. / half, 0., 0.], [0., 0., a, -1.], [0., 0., b, 0.]];
            let frame = Frame {
                view: to_f32(&pose.inverse().matrix()),
                inv_view: to_f32(&pose.matrix()),
                clip: to_f32(&clip),
                camera: pose.origin.map(|v| v as f32),
                shadow_bias: 0.,
                ..*frame
            };
            upload.slice(i * stride..i * stride + size_of::<Frame>()).copy_from_slice(bytemuck::bytes_of(&frame));
        }
        Ok(())
    }
    /// The maps of these jobs are not drawn.
    pub fn forget(&mut self, drawn: &mut Drawn) {
        if let Some(maps) = &mut self.maps {
            maps.forget(&drawn.jobs);
        }
        *drawn = Drawn::default();
        self.redrawn = 0;
    }
    /// Corner and size of the map of a job in the atlas, in texels.
    pub fn place(&self, (map, face): Job) -> ([u32; 2], u32) {
        let map = &self.maps.as_ref().expect("maps for this job").maps[map];
        (map.corners[face].map(|v| u32::from(v) * atlas::TILE), map.size)
    }

    pub fn report(&self, world: &World, scene: &Batch) -> LampReport {
        let mut light = vec![0.; scene.lamps.len()];
        world.lit().for_each(|(i, strength)| light[i] = strength);
        let single = scene.spot().is_some();
        let state = |(i, l): (usize, &super::batch::Lamp)| {
            let in_picture = self.planes.is_some_and(|p| world.in_picture(i, &p));
            let shadow = || {
                let Some(shadow) = l.shadow() else { return LampMap::None };
                if single {
                    return LampMap::Single { size: super::SPOT_SIZE };
                }
                if !in_picture {
                    return LampMap::Refused(Refusal::OutOfPicture);
                }
                let Some((_, outcome)) = self.outcome.iter().find(|(lamp, _)| *lamp == i) else {
                    return LampMap::Refused(Refusal::TooManyLamps);
                };
                let map = self.maps.as_ref().and_then(|m| Some(&m.maps[m.find(l.id)?]));
                match (outcome, map) {
                    (Ok(strength), Some(m)) => LampMap::Atlas {
                        size: m.size,
                        faces: m.shape.faces() as u32,
                        redrawn: m.drawn,
                        waiting: m.waited,
                        opacity: *strength as f32 * shadow.opacity.clamp(0., 1.),
                    },
                    (Err(why), _) => LampMap::Refused(*why),
                    (Ok(_), None) => LampMap::Refused(Refusal::AtlasFull),
                }
            };
            LampState {
                node: l.id,
                place: add(l.pose.origin, scene.origin),
                axis: scale(l.pose.orthonormal().axes[2], -1.),
                range: l.light.range,
                angle: l.light.spot.map(|s| s.angle),
                in_picture,
                light: light[i],
                shadow: shadow(),
            }
        };
        LampReport {
            lamps: scene.lamps.iter().enumerate().map(state).collect(),
            limit: self.limit(scene).unwrap_or(LAMPS),
            grid: self.limit(scene).is_some(),
            atlas: self.maps.as_ref().map_or(0, Maps::edge),
            taken: self.maps.as_ref().map_or(0., Maps::taken),
            redrawn: self.redrawn as u32,
        }
    }
}

fn texture(device: &Device, edge: u32) -> TextureView {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("lamp shadows"),
        size: Extent3d { width: edge, height: edge, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: SHADOW,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    texture.create_view(&Default::default())
}
/// `depth = [1] / distance - [0]`, from 1 at the near end to 0 at the far one.
fn depth(shape: &maps::Shape) -> [f64; 2] {
    let k = shape.near / (shape.far - shape.near);
    [k, shape.far * k]
}
fn row(map: &maps::Map, view: &Pose, shadow: &crate::LampShadow, strength: f32) -> Row {
    let shape = &map.shape;
    let [a, b] = depth(shape);
    let tile = |i: usize| u32::from(map.corners[i][0]) | u32::from(map.corners[i][1]) << 8;
    Row {
        to_lamp: shape.pose.inverse().mul(view).rows(),
        tiles: std::array::from_fn(|i| tile(2 * i) | tile(2 * i + 1) << 16),
        faces: shape.faces() as u32,
        size: map.size as f32,
        spread: (1. / shape.half(map.size)) as f32,
        depth: [-a, b].map(|v| v as f32),
        radius: map.radius(f64::from(shadow.softness)) as f32,
        bias: shadow.bias.max(0.),
        opacity: shadow.opacity.clamp(0., 1.) * strength,
        smoke: 0,
    }
}
/// What assemblies need to know to draw into all these maps at once.
fn reach(maps: &Maps, jobs: &[Job]) -> compact::Lamps {
    let mut out = compact::Lamps::default();
    for group in jobs.chunk_by(|a, b| a.0 == b.0) {
        let m = &maps.maps[group[0].0];
        let [x, y, z] = m.shape.pose.origin.map(|v| v as f32);
        out.balls.push([x, y, z, m.shape.far as f32]);
        // A simpler version of a part may be off by half a texel.
        out.focal = out.focal.max((f64::from(m.size) / m.shape.half(m.size)) as f32);
    }
    out
}
