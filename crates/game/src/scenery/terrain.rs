//! The ground of a terrain in the scene of the renderer: pieces of one flat grid that the shader gives their heights.
use super::{Now, Sight, patterns};
use crate::probes::{LAYER, Probes};
use crate::stage::{Item, Shell};
use agentengine_core::{Aabb, Color, Transform3D, Vec2, Vec3, Vec4, jobs};
use agentengine_land::{Field, Grain, Ground, PIECE, TerrainLook};
use agentengine_render::{
    self as render, Format, Instance, Lod, MultiMesh, Node, NodeId, Pixels, Scene, Surface, Texture, TextureKind,
    params,
};
use agentengine_world::Entity;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

/// A cell is never smaller than this many pixels, see `ground_level` in `land.wgsl`.
const GROUND_PIXELS: f64 = 6.;

params! {
    struct Earth("terrain") {
        size: Vec2 = Vec2::ONE,
        cells: Vec2 = Vec2::ONE,
        eye: Vec3 = Vec3::ZERO,
        foot: f32 = 0.,
        detail: Vec2 = Vec2::ZERO,
        steep: Vec2 = Vec2::ZERO,
        zones: Vec2 = Vec2::ZERO,
        grain: f32 = 0.,
        faceted: bool = false,
        colors: [Color; 5] = [Color::WHITE; 5],
        seconds: [Vec4; 5] = [Vec4::ONE; 5],
        pictured: u32 = 0,
        heights: Texture = white,
        normals: Texture = white,
        paint: Texture = white,
        ground_texture: Texture = white,
        path_texture: Texture = white,
        shore_texture: Texture = white,
        cliff_texture: Texture = white,
        peak_texture: Texture = white,
        ground_bumps: Texture = white,
        path_bumps: Texture = white,
        shore_bumps: Texture = white,
        cliff_bumps: Texture = white,
        peak_bumps: Texture = white,
    }
}

/// What the shaders know about the land, for the ground and for what grows on it.
pub struct Maps {
    pub heights: Texture,
    /// The normal, and how much of the sky is seen, in the middle of each cell.
    pub normals: Texture,
    paint: Texture,
    grid: render::Mesh,
    shell: Surface,
}

fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = (bits >> 16) as u16 & 0x8000;
    if bits & 0x7f80_0000 <= 0x3800_0000 { 0 } else { sign | (((bits & 0x7fff_ffff) - 0x3800_0000) >> 13) as u16 }
}

fn texture(size: [usize; 2], format: Format, bytes: Vec<u8>, levels: u32) -> Texture {
    let size = [size[0] as u32, size[1] as u32, 1];
    Texture::mipmapped(Pixels { size, kind: TextureKind::D2, format, bytes }, levels).unwrap_or(Texture::White)
}

/// Half as many in both directions while both sides can be halved.
fn halved<const N: usize>(all: &mut Vec<[f32; N]>, [mut wide, mut high]: [usize; 2]) -> u32 {
    let (mut from, mut levels) = (0, 1);
    while wide.is_multiple_of(2) && high.is_multiple_of(2) {
        for y in 0..high / 2 {
            for x in 0..wide / 2 {
                let at = |a: usize, b: usize| all[from + (y * 2 + b) * wide + x * 2 + a];
                let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                all.push(std::array::from_fn(|part| four.iter().map(|one| one[part]).sum::<f32>() / 4.));
            }
        }
        from += wide * high;
        (wide, high) = (wide / 2, high / 2);
        levels += 1;
    }
    levels
}

/// The mean of the heights around each, within some cells to all sides.
fn blurred(heights: &[f32], [wide, high]: [usize; 2], reach: usize) -> Vec<f32> {
    let lines: Vec<&[f32]> = heights.chunks_exact(wide).collect();
    let share = 1. / (reach * 2 + 1) as f32;
    let across = jobs::map(&lines, |line| {
        let get = |i: isize| line[i.clamp(0, wide as isize - 1) as usize];
        let reach = reach as isize;
        let mut sum: f32 = (-reach..=reach).map(get).sum();
        let mut out = Vec::with_capacity(wide);
        for i in 0..wide as isize {
            out.push(sum * share);
            sum += get(i + reach + 1) - get(i - reach);
        }
        out
    });
    let get = |j: isize| &across[j.clamp(0, high as isize - 1) as usize];
    let mut sum = vec![0f32; wide];
    for j in -(reach as isize)..=reach as isize {
        sum.iter_mut().zip(get(j)).for_each(|(sum, v)| *sum += v);
    }
    let mut out = Vec::with_capacity(heights.len());
    for j in 0..high as isize {
        out.extend(sum.iter().map(|sum| sum * share));
        let (next, last) = (get(j + reach as isize + 1), get(j - reach as isize));
        sum.iter_mut().zip(next.iter().zip(last)).for_each(|(sum, (next, last))| *sum += next - last);
    }
    out
}

/// One piece with all its levels, and sides that go down from its edge.
fn grid(cell: f64) -> render::Mesh {
    let n = PIECE;
    let mut positions = Vec::new();
    for z in 0..=n {
        for x in 0..=n {
            positions.push(Vec3::new(x as f32, 0., z as f32));
        }
    }
    // Around the edge, seen from outside from left to right.
    let around: Vec<[u32; 2]> = (0..n)
        .map(|i| [i, n])
        .chain((0..n).map(|i| [n, n - i]))
        .chain((0..n).map(|i| [n - i, 0]))
        .chain((0..n).map(|i| [0, i]))
        .collect();
    let first = positions.len() as u32;
    positions.extend(around.iter().map(|[x, z]| Vec3::new(*x as f32, 1., *z as f32)));
    let level = |k: u32| {
        let step = 1 << k;
        let at = |x: u32, z: u32| z * (n + 1) + x;
        let mut all = Vec::new();
        for z in (0..n).step_by(step) {
            for x in (0..n).step_by(step) {
                let (e, s) = (x + step as u32, z + step as u32);
                let [a, b, c, d] = [at(x, z), at(e, z), at(x, s), at(e, s)];
                all.extend([a, b, c, b, d, c]);
            }
        }
        for i in (0..around.len()).step_by(step) {
            let next = (i + step) % around.len();
            let [a, b] = [around[i], around[next]].map(|[x, z]| at(x, z));
            let [c, d] = [i, next].map(|i| first + i as u32);
            all.extend([a, b, c, b, d, c]);
        }
        all
    };
    let lods = (1..=n.ilog2())
        .map(|k| Lod { pixels: (GROUND_PIXELS / (cell * f64::from(1 << k))) as f32, indices: level(k) })
        .collect();
    let surface = Surface { positions, indices: level(0), lods, ..Surface::default() };
    render::Mesh::single(surface).expect("a grid is a mesh")
}

/// Fewer corners, for whoever asks what is at a place in the picture.
fn shell(field: &Field) -> Surface {
    let wide = field.columns as usize + 1;
    let step = (field.columns.max(field.rows) as usize).div_ceil(160).next_power_of_two();
    let [along, down] = field.cell();
    let line = |n: u32| (0..=n as usize).step_by(step).collect::<Vec<_>>();
    let (columns, rows) = (line(field.columns), line(field.rows));
    let mut positions = Vec::with_capacity(columns.len() * rows.len());
    for j in &rows {
        for i in &columns {
            let x = *i as f64 * along - f64::from(field.size.x) / 2.;
            let z = *j as f64 * down - f64::from(field.size.y) / 2.;
            positions.push(Vec3::new(x as f32, field.heights[j * wide + i], z as f32));
        }
    }
    let mut indices = Vec::new();
    for j in 1..rows.len() as u32 {
        for i in 1..columns.len() as u32 {
            let n = columns.len() as u32;
            let d = j * n + i;
            let [a, b, c] = [d - n - 1, d - n, d - 1];
            indices.extend([a, b, c, b, d, c]);
        }
    }
    Surface { positions, indices, ..Surface::default() }
}

impl Maps {
    pub fn new(field: &Field) -> Self {
        let (columns, rows) = (field.columns as usize, field.rows as usize);
        let wide = columns + 1;
        let [along, down] = field.cell().map(|v| v as f32);
        let heights = &field.heights;
        // What lies lower than all around it sees less of the sky.
        let mut open = vec![0f32; heights.len()];
        for reach in [3., 10., 32.] {
            let cells = ((reach / along) as usize).max(1);
            let metres = cells as f32 * along;
            let around = blurred(heights, [wide, rows + 1], cells);
            let shut = open.iter_mut().zip(around.iter().zip(heights));
            shut.for_each(|(open, (around, own))| *open += ((around - own) / metres).max(0.));
        }
        let lines: Vec<usize> = (0..rows).collect();
        let made = jobs::map(&lines, |j| {
            let four = |i: usize, from: &[f32]| {
                let a = j * wide + i;
                [from[a], from[a + 1], from[a + wide], from[a + wide + 1]]
            };
            let one = |i: usize| {
                let [a, b, c, d] = four(i, heights);
                let n = Vec3::new((a + c - b - d) / 2. / along, 1., (a + b - c - d) / 2. / down).normalized();
                let shut: f32 = four(i, &open).iter().sum::<f32>() / 4.;
                [n.x, n.y, n.z, (-1.1 * shut).exp().max(0.3)]
            };
            (0..columns).map(one).collect::<Vec<[f32; 4]>>()
        });
        let mut normals: Vec<[f32; 4]> = made.into_iter().flatten().collect();
        let levels = halved(&mut normals, [columns, rows]);
        let bytes = normals.iter().flatten().flat_map(|v| half(*v).to_le_bytes()).collect();
        let normals = texture([columns, rows], Format::Rgba16Float, bytes, levels);

        let mut paint: Vec<[f32; 4]> = Vec::with_capacity(columns * rows * 4 / 3 + 1);
        for j in 0..rows {
            for i in 0..columns {
                let a = j * wide + i;
                let four = [a, a + 1, a + wide, a + wide + 1].map(|at| field.paint[at]);
                paint.push(std::array::from_fn(|k| four.iter().map(|one| f32::from(one[k])).sum::<f32>() / 4.));
            }
        }
        let levels = halved(&mut paint, [columns, rows]);
        let bytes = paint.iter().flatten().map(|v| v.round() as u8).collect();
        let paint = texture([columns, rows], Format::Rgba8, bytes, levels);
        let bytes = heights.iter().flat_map(|v| v.to_le_bytes()).collect();
        let heights = texture([wide, rows + 1], Format::R32Float, bytes, 1);
        Self { heights, normals, paint, grid: grid(along.max(down).into()), shell: shell(field) }
    }
}

pub struct Land {
    pub entity: Entity,
    pub hash: u64,
    look: TerrainLook,
    library: u32,
    material: render::Material,
    /// The same as it is seen from nowhere, for the probes.
    still: Option<render::Material>,
    maps: Arc<Maps>,
    pub nodes: Vec<NodeId>,
    place: Transform3D,
    owner: usize,
}

/// How far down the sides of a terrain go.
fn foot(field: &Field) -> f32 {
    field.low - (field.size.x.min(field.size.y) * 0.04).clamp(0.5, 20.)
}

impl Land {
    pub fn new(ground: &Ground, look: TerrainLook, maps: Arc<Maps>, grains: &mut Grains, now: &Now) -> Self {
        let (library, probed) = (now.library, now.world.first::<Probes>().is_some());
        let layers = look.layers();
        let field = &ground.field;
        let steep = look.steep.map(|angle| angle.to_radians().cos());
        let mut pictured = 0;
        let mut textures = layers.iter().enumerate().map(|(i, layer)| {
            let [color, bumps] = grains.get(layer.grain);
            let bumps = match (&layer.normal, &layer.texture) {
                (Some(file), _) => library.texture(file),
                (None, Some(_)) => patterns::level(),
                (None, None) => bumps,
            };
            let color = layer.texture.as_ref().map_or(color, |file| {
                pictured |= 1 << i;
                library.texture(file)
            });
            [color, bumps]
        });
        let mut next = || textures.next().unwrap_or([Texture::White, Texture::White]);
        let [ground_of, path, shore, cliff, peak] = [next(), next(), next(), next(), next()];
        drop(textures);
        let earth = Earth {
            size: field.size,
            cells: Vec2::new(field.columns as f32, field.rows as f32),
            foot: foot(field),
            steep: Vec2::new(steep[0], steep[1].min(steep[0] - 1e-3)),
            zones: Vec2::new(look.peaks_from.unwrap_or(1e6), look.shore_to.unwrap_or(-1e6)),
            grain: look.grain,
            faceted: look.faceted,
            colors: layers.each_ref().map(|layer| layer.color.with_alpha(layer.roughness.into())),
            seconds: layers
                .each_ref()
                .map(|layer| Vec4::new(layer.second.r, layer.second.g, layer.second.b, 1. / layer.size.max(0.01))),
            pictured,
            heights: maps.heights.clone(),
            normals: maps.normals.clone(),
            paint: maps.paint.clone(),
            ground_texture: ground_of[0].clone(),
            path_texture: path[0].clone(),
            shore_texture: shore[0].clone(),
            cliff_texture: cliff[0].clone(),
            peak_texture: peak[0].clone(),
            ground_bumps: ground_of[1].clone(),
            path_bumps: path[1].clone(),
            shore_bumps: shore[1].clone(),
            cliff_bumps: cliff[1].clone(),
            peak_bumps: peak[1].clone(),
            ..Earth::default()
        };
        // Every corner of the land counts, wherever the camera is.
        let finest = Vec2::new(0., (field.cell()[0].min(field.cell()[1]) / GROUND_PIXELS) as f32);
        let still = Earth { detail: finest, ..earth.clone() };
        Self {
            entity: ground.entity,
            hash: ground.hash,
            look,
            library: library.version(),
            material: render::Material::new(earth),
            still: probed.then(|| render::Material::new(still)),
            maps,
            nodes: Vec::new(),
            place: ground.place,
            owner: 0,
        }
    }
    pub fn fits(&self, ground: &Ground, look: &TerrainLook, now: &Now) -> bool {
        self.entity == ground.entity
            && self.still.is_some() == now.world.first::<Probes>().is_some()
            && self.hash == ground.hash
            && self.look == *look
            && self.library == now.library.version()
    }

    pub fn sync(&mut self, now: &Now, field: &Field, scene: &mut Scene, items: &mut Vec<Item>) {
        let place = now.place(self.entity);
        self.owner = items.len();
        let size = Vec3::new(field.size.x, field.high - field.low, field.size.y);
        let bounds = Aabb::new(Vec3::new(-size.x / 2., field.low, -size.z / 2.), size);
        items.push(Item { entity: self.entity, place, bounds, flat: false });
        if self.nodes.is_empty() {
            self.add(field, place, scene);
        } else if self.place != place {
            self.nodes.iter().for_each(|node| scene[*node].transform = place);
        }
        self.place = place;
    }
    fn add(&mut self, field: &Field, place: Transform3D, scene: &mut Scene) {
        let (columns, rows) = (field.columns / PIECE, field.rows / PIECE);
        let (wide, n) = (field.columns as usize + 1, PIECE as usize);
        let [along, down] = field.cell();
        for j in 0..rows {
            for i in 0..columns {
                let first = j as usize * n * wide + i as usize * n;
                let own = (0..=n).flat_map(|b| &field.heights[first + b * wide..=first + b * wide + n]);
                let (mut low, high) = own.fold((f32::MAX, f32::MIN), |(low, high), v| (low.min(*v), high.max(*v)));
                if i == 0 || j == 0 || i + 1 == columns || j + 1 == rows {
                    low = foot(field);
                }
                let at = |k: u32, cell: f64, size: f32| f64::from(k * PIECE) * cell - f64::from(size) / 2.;
                let from = Vec3::new(at(i, along, field.size.x) as f32, low, at(j, down, field.size.y) as f32);
                let size = Vec3::new((along * f64::from(PIECE)) as f32, high - low, (down * f64::from(PIECE)) as f32);
                let custom = [i as f32, j as f32, 0., 0.];
                let copy = Instance { transform: Transform3D::IDENTITY, color: Color::WHITE, custom };
                let still = self.still.iter().map(|still| (still, LAYER));
                for (material, layers) in [(&self.material, 1)].into_iter().chain(still) {
                    self.nodes.push(scene.add(Node {
                        transform: place,
                        bounds: Some(Aabb::new(from, size)),
                        layers,
                        ..Node::from(MultiMesh::new(self.maps.grid.clone(), vec![copy])).material(material.clone())
                    }));
                }
            }
        }
    }

    pub fn look(&self, sight: &Sight) {
        let (eye, detail) = sight.within(self.place);
        let known = self.material.get::<Earth>().is_some_and(|own| own.eye == eye && own.detail == detail);
        if !known {
            // It has the type that it was made with.
            let _ = self.material.edit::<Earth>(|own| (own.eye, own.detail) = (eye, detail));
        }
    }
    pub fn shell(&self) -> Shell<'_> {
        let surface = &self.maps.shell;
        Shell { owner: self.owner, place: self.place, points: Cow::Borrowed(&surface.positions), surface, glass: false }
    }
}

/// The patterns that somebody has asked for.
#[derive(Default)]
pub struct Grains(HashMap<Grain, [Texture; 2]>);
impl Grains {
    fn get(&mut self, grain: Grain) -> [Texture; 2] {
        self.0.entry(grain).or_insert_with(|| patterns::pattern(grain)).clone()
    }
}
