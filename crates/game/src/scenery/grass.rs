//! Grass and flowers in the scene of the renderer. Every picture places patches around the eye, small ones near it and
//! larger ones with fewer plants further away, so a meadow costs the same whatever its size.
use super::{Now, Sight, terrain::Maps};
use agentengine_core::{Aabb, Color, Transform3D, Vec2, Vec3, Vec4};
use agentengine_land::{Cover, Field, Grass, Grown};
use agentengine_render::{
    self as render, Format, Instance, MultiMesh, Node, NodeId, Pixels, Scene, Shadow, Surface, Texture, TextureKind,
    params,
};
use agentengine_world::Entity;
use std::sync::Arc;

/// Plants along one side of a patch, as in `grass.wgsl`.
const PATCH: u32 = 32;
/// The largest patch has every 2^6th plant.
const LEVELS: u32 = 6;
/// The most that can push plants aside at once.
pub const MOVERS: usize = 12;
const COLORS: usize = 6;

params! {
    struct Blades("grass") {
        size: Vec2 = Vec2::ONE,
        cells: Vec2 = Vec2::ONE,
        eye: Vec3 = Vec3::ZERO,
        distance: f32 = 1.,
        detail: Vec2 = Vec2::ZERO,
        whole: Vec2 = Vec2::ONE,
        first: Vec2 = Vec2::ZERO,
        step: f32 = 1.,
        height: f32 = 0.3,
        width: f32 = 0.02,
        dry: f32 = 0.,
        seed: u32 = 0,
        petals: u32 = 0,
        ground_levels: f32 = 0.,
        wind: Vec4 = Vec4::ZERO,
        root: Color = Color::WHITE,
        root_second: Color = Color::WHITE,
        tip: Color = Color::WHITE,
        dry_color: Color = Color::WHITE,
        colors: [Color; COLORS] = [Color::WHITE; COLORS],
        movers: [Vec4; MOVERS] = [Vec4::ZERO; MOVERS],
        heights: Texture = black,
        normals: Texture = white,
        cover: Texture = white,
    }
}

/// How much there is anywhere in a square, for squares of 1, 2, 4 and more texels.
struct Pyramid(Vec<([usize; 2], Vec<u8>)>);
impl Pyramid {
    fn new(cover: &Cover) -> Self {
        let wide = cover.columns.max(1) as usize;
        let mut all = vec![([wide, cover.bytes.len() / wide], cover.bytes.clone())];
        while let Some(([wide, high], bytes)) = all.last().filter(|([wide, high], _)| wide.max(high) > &1) {
            let (x, y) = (wide.div_ceil(2), high.div_ceil(2));
            let get = |i: usize, j: usize| if i < *wide && j < *high { bytes[j * wide + i] } else { 0 };
            let one = |at: usize| {
                let (i, j) = (at % x * 2, at / x * 2);
                get(i, j).max(get(i + 1, j)).max(get(i, j + 1)).max(get(i + 1, j + 1))
            };
            let next = (0..x * y).map(one).collect();
            all.push(([x, y], next));
        }
        Self(all)
    }
    /// Within a rectangle whose sides go from 0 to 1.
    fn any(&self, low: [f64; 2], high: [f64; 2]) -> bool {
        let [wide, tall] = self.0[0].0;
        let side = ((high[0] - low[0]) * wide as f64).max((high[1] - low[1]) * tall as f64).max(1.);
        let level = (side.log2().ceil() as usize).min(self.0.len() - 1);
        let (_, bytes) = &self.0[level];
        let [columns, rows] = self.0[level].0;
        let at = |v: f64, n: usize, most: usize| ((v * n as f64) as usize >> level).min(most - 1);
        let (a, b) = (at(low[0].max(0.), wide, columns), at(high[0].max(0.), wide, columns));
        let (c, d) = (at(low[1].max(0.), tall, rows), at(high[1].max(0.), tall, rows));
        (c..=d).any(|j| (a..=b).any(|i| bytes[j * columns + i] > 0))
    }
}

/// The planes around what an eye sees, in the space of something.
pub struct Edges(Vec<(Vec3, f64)>);
impl Edges {
    fn new(sight: &Sight, place: Transform3D) -> Self {
        let to = place.affine_inverse() * sight.eye.place;
        let at = |x: f64, y: f64, z: f64| to * Vec3::new(x as f32, y as f32, z as f32);
        let eye = to.origin;
        let mut all = Vec::new();
        let mut plane = |on: Vec3, normal: Vec3| all.push((normal.normalized(), normal.normalized().dot(on)));
        let ahead = (at(0., 0., -1.) - eye).normalized();
        match sight.eye.lens.ortho {
            Some(height) => {
                let (up, side) = (f64::from(height) / 2., f64::from(height) / 2. * sight.aspect);
                for (x, y) in [(side, 0.), (-side, 0.), (0., up), (0., -up)] {
                    let on = at(x, y, 0.);
                    plane(on, eye - on);
                }
            }
            None => {
                let up = (f64::from(sight.eye.lens.fov).to_radians() / 2.).tan();
                let side = up * sight.aspect;
                let corner = [(-side, -up), (side, -up), (side, up), (-side, up)].map(|(x, y)| at(x, y, -1.) - eye);
                for i in 0..4 {
                    let normal = corner[i].cross(corner[(i + 1) % 4]);
                    let inward = if normal.dot(ahead) < 0. { -normal } else { normal };
                    plane(eye, inward);
                }
                plane(eye, ahead);
            }
        }
        Self(all)
    }
    fn see(&self, low: Vec3, high: Vec3) -> bool {
        self.0.iter().all(|(normal, from)| {
            let far = Vec3::new(
                if normal.x > 0. { high.x } else { low.x },
                if normal.y > 0. { high.y } else { low.y },
                if normal.z > 0. { high.z } else { low.z },
            );
            normal.dot(far) >= *from
        })
    }
}

/// `rings` corners from the ground to the tip for each blade of a patch.
fn blades(rings: u32) -> render::Mesh {
    let (mut positions, mut uv, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for plant in 0..PATCH * PATCH {
        let first = positions.len() as u32;
        for ring in 0..rings {
            let y = ring as f32 / rings as f32;
            positions.extend([Vec3::new(-1., y, 0.), Vec3::new(1., y, 0.)]);
        }
        positions.push(Vec3::new(0., 1., 0.));
        for ring in 0..rings - 1 {
            let a = first + ring * 2;
            indices.extend([a, a + 1, a + 2, a + 1, a + 3, a + 2]);
        }
        let a = first + rings * 2 - 2;
        indices.extend([a, a + 1, a + 2]);
        uv.resize(positions.len(), Vec2::new((plant % PATCH) as f32, (plant / PATCH) as f32));
    }
    render::Mesh::single(Surface { positions, uv, indices, ..Surface::default() }).expect("grass is a mesh")
}

/// A stem with a head of petals around a middle.
fn flowers(petals: u32) -> render::Mesh {
    let (mut positions, mut uv, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for plant in 0..PATCH * PATCH {
        let first = positions.len() as u32;
        positions.extend(
            [(-1., 0.), (1., 0.), (-1., 0.55), (1., 0.55), (-1., 1.), (1., 1.)].map(|(x, y)| Vec3::new(x, y, 0.)),
        );
        indices.extend([0, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4].map(|i| first + i));
        let round = |turn: f32, far: f32, y: f32| {
            let angle = turn * std::f32::consts::TAU;
            Vec3::new(angle.sin() * far, 2. + y, angle.cos() * far)
        };
        for k in 0..petals {
            let (at, wide) = (k as f32 / petals as f32, 0.44 / petals as f32);
            let a = positions.len() as u32;
            positions.push(round(at, 0.12, 0.));
            positions.push(round(at - wide, 0.72, 0.1));
            positions.push(round(at, 1., 0.04));
            positions.push(round(at + wide, 0.72, 0.1));
            indices.extend([a, a + 1, a + 2, a, a + 2, a + 3]);
        }
        let a = positions.len() as u32;
        positions.push(Vec3::new(0., 2.2, 0.));
        positions.extend((0..5).map(|k| round(k as f32 / 5., 0.3, 0.1)));
        indices.extend((0..5).flat_map(|k| [a, a + 1 + k, a + 1 + (k + 1) % 5]));
        uv.resize(positions.len(), Vec2::new((plant % PATCH) as f32, (plant / PATCH) as f32));
    }
    render::Mesh::single(Surface { positions, uv, indices, ..Surface::default() }).expect("flowers are a mesh")
}

/// The meshes, which all meadows share.
pub struct Plants {
    /// From fine to coarse.
    blades: [render::Mesh; 3],
    flowers: [render::Mesh; 2],
}
impl Default for Plants {
    fn default() -> Self {
        Self { blades: [blades(3), blades(2), blades(1)], flowers: [flowers(6), flowers(4)] }
    }
}

/// Grass, or the flowers in it.
struct Kind {
    material: render::Material,
    step: f64,
    whole: [f64; 2],
    meshes: Vec<render::Mesh>,
    /// The node of each mesh, with what it has now.
    nodes: Vec<(NodeId, Vec<Instance>)>,
}

pub struct Meadow {
    pub entity: Entity,
    grass: Grass,
    hash: u64,
    /// Of the ground below it.
    colors: Option<[Color; 2]>,
    place: Transform3D,
    /// Its place in relation to the entity stays, also between two ticks.
    kinds: Vec<Kind>,
    ground: Option<Arc<Field>>,
    size: Vec2,
    pyramid: Pyramid,
    pub owner: usize,
}

impl Meadow {
    /// `colors` are those of the terrain, if it has any.
    pub fn new(
        entity: Entity,
        grass: &Grass,
        grown: &Grown<Cover>,
        maps: Option<&Maps>,
        colors: Option<[Color; 2]>,
        plants: &Plants,
    ) -> Self {
        let cover = &grown.what;
        let rows = (cover.bytes.len() / cover.columns.max(1) as usize) as u32;
        let size = [cover.columns, rows, 1];
        let pixels = Pixels { size, kind: TextureKind::D2, format: Format::R8, bytes: cover.bytes.clone() };
        let covered = Texture::new(pixels).unwrap_or(Texture::Black);
        // A floor is a terrain of one level cell.
        let level = || {
            let bytes = vec![0; 16];
            let pixels = Pixels { size: [2, 2, 1], kind: TextureKind::D2, format: Format::R32Float, bytes };
            Texture::new(pixels).unwrap_or(Texture::Black)
        };
        let upright = || {
            let bytes = [0u16, 0x3c00, 0, 0x3c00].iter().flat_map(|v| v.to_le_bytes()).collect();
            let pixels = Pixels { size: [1, 1, 1], kind: TextureKind::D2, format: Format::Rgba16Float, bytes };
            Texture::new(pixels).unwrap_or(Texture::White)
        };
        let cells = grown.ground.as_ref().map_or(Vec2::ONE, |f| Vec2::new(f.columns as f32, f.rows as f32));
        let plain = Color::hex(0x67924aff);
        let root = grass.color.or(colors.map(|[first, _]| first)).unwrap_or(plain);
        let second = grass.color.map_or_else(|| colors.map_or(plain, |[_, second]| second), |own| own.darkened(0.08));
        let warm = Color::rgb(0.86, 0.93, 0.42);
        let tip = grass.tips.unwrap_or_else(|| root.lerp(warm, 0.38));
        let blades = Blades {
            size: grown.size,
            cells,
            distance: grass.distance,
            height: grass.height,
            width: grass.width,
            dry: grass.dry,
            seed: grass.seed,
            ground_levels: if grown.ground.is_some() { 5. } else { 0. },
            root,
            root_second: second,
            tip,
            dry_color: grass.dry_color,
            heights: maps.map_or_else(level, |maps| maps.heights.clone()),
            normals: maps.map_or_else(upright, |maps| maps.normals.clone()),
            cover: covered,
            ..Blades::default()
        };
        let mut kinds = Vec::new();
        let mut kind = |density: f32, pixel: f32, near: f64, meshes: &[render::Mesh], blades: Blades| {
            if density <= 0. {
                return;
            }
            // Patches count in half floats, and nobody can walk through more than this.
            let step = 1. / f64::from(density.min(4000.)).sqrt();
            let whole = [f64::from(pixel), near];
            let whole_there = Vec2::new(pixel, near as f32);
            let material = render::Material::new(Blades { step: step as f32, whole: whole_there, ..blades });
            kinds.push(Kind { material, step, whole, meshes: meshes.to_vec(), nodes: Vec::new() });
        };
        kind(grass.density, grass.width / 2.2, 13., &plants.blades, blades.clone());
        if !grass.flower_colors.is_empty() {
            let mut colors = [Color::WHITE; COLORS];
            colors.iter_mut().zip(&grass.flower_colors).for_each(|(to, color)| *to = *color);
            let petals = grass.flower_colors.len().min(COLORS) as u32;
            let head = grass.width.max(0.012);
            kind(
                grass.flowers,
                head / 1.1,
                30.,
                &plants.flowers,
                Blades { petals, colors, width: head, seed: grass.seed + 77, ..blades },
            );
        }
        Self {
            entity,
            grass: grass.clone(),
            hash: grown.hash,
            colors,
            place: grown.place,
            kinds,
            ground: grown.ground.clone(),
            size: grown.size,
            pyramid: Pyramid::new(cover),
            owner: 0,
        }
    }
    pub fn fits(&self, entity: Entity, grass: &Grass, grown: &Grown<Cover>, colors: Option<[Color; 2]>) -> bool {
        self.entity == entity && self.hash == grown.hash && self.grass == *grass && self.colors == colors
    }
    pub fn bounds(&self) -> Aabb {
        let (low, high) = self.ground.as_ref().map_or((0., 0.), |field| (field.low, field.high));
        let size = Vec3::new(self.size.x, high - low + self.grass.height * 1.5, self.size.y);
        Aabb::new(Vec3::new(-size.x / 2., low, -size.z / 2.), size)
    }

    pub fn sync(&mut self, place: Transform3D, scene: &mut Scene) {
        self.place = place;
        for kind in &mut self.kinds {
            if kind.nodes.is_empty() {
                for mesh in &kind.meshes {
                    let node = scene.add(Node {
                        // The patches that nobody sees are left out before.
                        bounds: Some(Aabb::new(Vec3::splat(-1e6), Vec3::splat(2e6))),
                        shadow: Shadow::Off,
                        ..Node::from(MultiMesh::new(mesh.clone(), vec![NOTHING])).material(kind.material.clone())
                    });
                    kind.nodes.push((node, vec![NOTHING]));
                }
            }
            for (node, _) in &kind.nodes {
                if scene[*node].transform != place {
                    scene[*node].transform = place;
                }
            }
        }
    }

    /// Put the patches where this eye needs them.
    pub fn look(&mut self, sight: &Sight, wind: Vec4, movers: &[(Vec3, f32)], scene: &mut Scene) {
        let (eye, detail) = sight.within(self.place);
        let back = self.place.affine_inverse();
        let edges = Edges::new(sight, self.place);
        let mut near: Vec<(f64, Vec4)> = movers
            .iter()
            .map(|(at, reach)| {
                let at = back * *at;
                ((at - eye).length(), Vec4::new(at.x, at.y, at.z, *reach))
            })
            .filter(|(far, _)| *far < 60.)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let movers = std::array::from_fn(|i| near.get(i).map_or(Vec4::ZERO, |(_, mover)| *mover));
        let blows = back.basis * Vec3::new(wind.x, 0., wind.y);
        let wind = Vec4::new(blows.x, blows.z, wind.z, wind.w);
        let high = f64::from(self.grass.height) * 1.6;
        for kind in &mut self.kinds {
            let mut wanted: Vec<Vec<Instance>> = vec![Vec::new(); kind.meshes.len()];
            let side = f64::from(PATCH) * kind.step;
            let half = [f64::from(self.size.x) / 2., f64::from(self.size.y) / 2.];
            let most = side * f64::from(1 << LEVELS);
            // The patches count from a place near the eye that is a corner of the largest ones.
            let first = [f64::from(eye.x) + half[0], f64::from(eye.z) + half[1]].map(|v| (v / most).floor());
            let reach = (f64::from(self.grass.distance) / most).ceil() as i64;
            let around = Around {
                eye,
                detail,
                whole: kind.whole,
                distance: self.grass.distance.into(),
                half,
                size: self.size,
                high,
                margin: kind.step * 8.,
                ground: self.ground.as_deref(),
                pyramid: &self.pyramid,
                edges: &edges,
                from: first.map(|v| v * most),
                side,
            };
            for j in -reach..=reach {
                for i in -reach..=reach {
                    around.visit([i, j], LEVELS, &mut wanted);
                }
            }
            for ((node, now), mut wanted) in kind.nodes.iter_mut().zip(wanted) {
                // The renderer has less to do while their number stays.
                wanted.resize(wanted.len().max(1).next_multiple_of(16), NOTHING);
                if *now != wanted {
                    if let render::Content::MultiMesh(own) = &mut scene[*node].content {
                        own.instances.clone_from(&wanted);
                    }
                    *now = wanted;
                }
            }
            let first = first.map(|v| v * f64::from(PATCH << LEVELS));
            // It has the type that it was made with.
            let _ = kind.material.edit::<Blades>(|own| {
                (own.eye, own.detail, own.wind, own.movers) = (eye, detail, wind, movers);
                own.first = Vec2::new(first[0] as f32, first[1] as f32);
            });
        }
    }

    pub fn nodes(&mut self, visit: &mut dyn FnMut(NodeId)) {
        self.kinds.iter().for_each(|kind| kind.nodes.iter().for_each(|(node, _)| visit(*node)));
    }
    pub fn forget_nodes(&mut self) {
        self.kinds.iter_mut().for_each(|kind| kind.nodes.clear());
    }
}

/// A copy without a patch.
const NOTHING: Instance = Instance { transform: Transform3D::IDENTITY, color: Color::WHITE, custom: [0., 0., -1., 0.] };

struct Around<'a> {
    eye: Vec3,
    detail: Vec2,
    whole: [f64; 2],
    distance: f64,
    half: [f64; 2],
    size: Vec2,
    high: f64,
    margin: f64,
    ground: Option<&'a Field>,
    pyramid: &'a Pyramid,
    edges: &'a Edges,
    /// Where patch 0 begins, and how wide the smallest one is.
    from: [f64; 2],
    side: f64,
}
impl Around<'_> {
    fn visit(&self, at: [i64; 2], level: u32, wanted: &mut [Vec<Instance>]) {
        let side = self.side * f64::from(1 << level);
        let low: [f64; 2] = std::array::from_fn(|k| self.from[k] + at[k] as f64 * side);
        let size = [f64::from(self.size.x), f64::from(self.size.y)];
        let part = |v: f64, k: usize| (v / size[k]).clamp(0., 1.);
        let (first, last): ([f64; 2], [f64; 2]) = (
            std::array::from_fn(|k| part(low[k] - self.margin, k)),
            std::array::from_fn(|k| part(low[k] + side + self.margin, k)),
        );
        if (0..2).any(|k| last[k] <= first[k]) {
            return;
        }
        let nearest: [f64; 2] = std::array::from_fn(|k| {
            [self.eye.x, self.eye.z].map(f64::from)[k].clamp(low[k] - self.half[k], low[k] + side - self.half[k])
        });
        // Of the ground below the patch: its corners, its middle and the place next to the eye tell enough.
        let height = |x: f64, z: f64| {
            let inside = [x.clamp(-self.half[0], self.half[0]), z.clamp(-self.half[1], self.half[1])];
            self.ground.and_then(|field| field.height(inside[0], inside[1])).unwrap_or(0.)
        };
        let (a, b) = (low[0] - self.half[0], low[1] - self.half[1]);
        let places =
            [[a, b], [a + side, b], [a, b + side], [a + side, b + side], [a + side / 2., b + side / 2.], nearest];
        let heights = places.map(|[x, z]| height(x, z));
        let (bottom, top) = heights.iter().fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(*v), high.max(*v)));
        let spare = if self.ground.is_some() { side * 0.25 } else { 0. };
        let (bottom, top) = (bottom - spare, top + spare + self.high);
        let up = f64::from(self.eye.y).clamp(bottom, top) - f64::from(self.eye.y);
        let far = (f64::from(self.eye.x) - nearest[0]).hypot(f64::from(self.eye.z) - nearest[1]).hypot(up);
        if far > self.distance {
            return;
        }
        let corner = |x: f64, y: f64, z: f64| Vec3::new(x as f32, y as f32, z as f32);
        let m = self.margin;
        if !self.edges.see(corner(a - m, bottom, b - m), corner(a + side + m, top, b + side + m)) {
            return;
        }
        if !self.pyramid.any(first, last) {
            return;
        }
        let pixel = f64::from(self.detail.x) * far + f64::from(self.detail.y);
        let fine = (pixel / self.whole[0]).max(far / self.whole[1]).max(1e-6).log2();
        if level == 0 || fine >= f64::from(level) {
            let mesh = [0, 1, 1, 2, 2, 2, 2][level as usize].min(wanted.len() - 1);
            let custom = [at[0] as f32, at[1] as f32, level as f32, 0.];
            wanted[mesh].push(Instance { custom, ..NOTHING });
            return;
        }
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            self.visit([at[0] * 2 + x, at[1] * 2 + y], level - 1, wanted);
        }
    }
}

/// Whoever walks through plants: figures, characters and bodies that move.
pub fn movers(now: &Now) -> Vec<(Vec3, f32)> {
    let world = now.world;
    let mut all: Vec<(Vec3, f32)> = Vec::new();
    #[cfg(feature = "physics")]
    {
        use crate::physics::{Body, BodyKind, Character, Collider, Shape};
        for (entity, _) in world.all::<Character>() {
            all.push((now.place(entity).origin, 0.75));
        }
        for (entity, body) in world.all::<Body>().filter(|(_, body)| body.kind != BodyKind::Fixed) {
            let _ = body;
            let place = now.place(entity);
            let size = match world.get::<Collider>(entity).map(|own| &own.shape) {
                Some(Shape::Box { size }) => size.length() as f32 / 2.,
                Some(Shape::Ball { radius } | Shape::Capsule { radius, .. } | Shape::Cylinder { radius, .. }) => {
                    *radius
                }
                _ => 0.4,
            };
            all.push((place.origin - Vec3::UP * f64::from(size), size + 0.3));
        }
    }
    for (entity, _) in world.all::<agentengine_animation::Animator>() {
        let at = now.place(entity).origin;
        if !all.iter().any(|(own, _)| (*own - at).length() < 0.3) {
            all.push((at, 0.75));
        }
    }
    all
}
