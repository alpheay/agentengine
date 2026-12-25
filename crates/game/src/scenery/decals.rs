//! Decals in the scene of the renderer: all with the same look are copies of one box.
use super::Now;
use crate::library::Library;
use agentengine_core::{Aabb, Color, Transform3D, Vec2, Vec3, Vec4};
use agentengine_land::{Decal, Mark, Paints};
use agentengine_render::{self as render, Instance, MultiMesh, Node, NodeId, Scene, Shadow, Surface, Texture, params};

/// Before the dark corners, which have -1000, and all else that blends. First come decals on scenery, then once more
/// what must not have them, then the decals on everything.
const FIRST: i32 = -100_000;
const AGAIN: i32 = -50_000;
const LAST: i32 = -49_000;

params! {
    struct Sign("decal") {
        shape: u32 = 0,
        numbers: Vec4 = Vec4::ZERO,
        soft: f32 = 0.,
        roughness: f32 = 1.,
        glow: f32 = 0.,
        angle: f32 = 0.,
        bumpy: bool = false,
        picture: Texture = white,
        bumps: Texture = white,
    }
}

/// The number of a shape in `decal.wgsl`, and its numbers there.
fn numbers(shape: Mark) -> (u32, [f32; 4]) {
    match shape {
        Mark::Dot => (0, [0.; 4]),
        Mark::Circle => (1, [0.; 4]),
        Mark::Ring { width, fill } => (2, [width, fill, 0., 0.]),
        Mark::Sector { angle, inner, width, fill } => (3, [angle.to_radians() / 2., inner, width, fill]),
        Mark::Arrow { head, shaft } => (4, [head, shaft, 0., 0.]),
        Mark::Cross { width } => (5, [width, 0., 0., 0.]),
        Mark::Square { width, fill, gap } => (6, [width, fill, gap, 0.]),
        Mark::Splat { rough } => (7, [rough, 0., 0., 0.]),
        Mark::Scorch => (8, [0.; 4]),
        Mark::Hole => (9, [0.; 4]),
        Mark::Foot { right } => (10, [if right { 1. } else { -1. }, 0., 0., 0.]),
    }
}
const PICTURE: u32 = 11;

/// All that copies of one look share: a decal without its own color, size and time.
fn shared(decal: &Decal) -> Decal {
    let nothing = Decal::default();
    Decal {
        color: Some(Color::WHITE),
        size: Vec2::ONE,
        depth: 1.,
        life: 0.,
        fade: 0.,
        since: None,
        shape: if decal.picture.is_some() { nothing.shape } else { decal.shape },
        ..decal.clone()
    }
}

struct Look {
    own: Decal,
    material: render::Material,
    node: Option<NodeId>,
    /// What the node has.
    now: Vec<Instance>,
    next: Vec<Instance>,
    /// The first entity with it, for an order that follows from the state alone.
    first: usize,
    priority: i32,
}

#[derive(Default)]
pub struct Decals {
    cube: Option<render::Mesh>,
    looks: Vec<Look>,
    library: u32,
    /// Around those that not everything takes.
    boxes: Vec<Aabb>,
}

fn cube() -> render::Mesh {
    let positions = (0..8).map(|i| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32) - Vec3::splat(0.5));
    let indices = vec![
        0, 1, 3, 0, 3, 2, 4, 6, 7, 4, 7, 5, 0, 4, 5, 0, 5, 1, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 5, 7, 1, 7, 3,
    ];
    let surface = Surface { positions: positions.collect(), indices, ..Surface::default() };
    render::Mesh::single(surface).expect("a box is a mesh")
}

fn material(own: &Decal, library: &Library) -> render::Material {
    let (shape, numbers) = numbers(own.shape);
    render::Material::new(Sign {
        shape: if own.picture.is_some() { PICTURE } else { shape },
        numbers: Vec4::new(numbers[0], numbers[1], numbers[2], numbers[3]),
        soft: own.soft,
        roughness: own.roughness,
        glow: own.glow,
        angle: own.angle.to_radians().cos(),
        bumpy: own.normal.is_some(),
        picture: own.picture.as_ref().map_or(Texture::White, |file| library.texture(file)),
        bumps: own.normal.as_ref().map_or(Texture::White, |file| library.texture(file)),
    })
}

impl Decals {
    pub fn sync(&mut self, now: &Now, tick: f64, scene: &mut Scene, others: &[(NodeId, Aabb)]) {
        if self.library != now.library.version() {
            self.clear(scene);
            self.library = now.library.version();
        }
        self.looks.iter_mut().for_each(|look| look.next.clear());
        self.boxes.clear();
        let mut all: Vec<_> = now.world.all::<Decal>().filter(|(entity, _)| now.shows(*entity)).collect();
        // Within one look the older ones lie below.
        all.sort_by_key(|(entity, decal)| (decal.since.unwrap_or(0), entity.index()));
        for (entity, decal) in all {
            let strength = decal.strength(tick) as f32;
            let place = now.place(entity);
            if strength <= 0. || !place.is_finite() || place.basis.determinant().abs() < 1e-12 {
                continue;
            }
            let own = shared(decal);
            let known = self.looks.iter().position(|look| look.own == own).unwrap_or_else(|| {
                let material = material(&own, now.library);
                let (now, next) = (Vec::new(), Vec::new());
                self.looks.push(Look { own, material, node: None, now, next, first: 0, priority: 0 });
                self.looks.len() - 1
            });
            let look = &mut self.looks[known];
            if look.next.is_empty() {
                look.first = entity.index();
            }
            let sides = Vec3::new(decal.size.x.max(1e-4), decal.depth.max(1e-4) * 2., decal.size.y.max(1e-4));
            let transform = Transform3D { basis: place.basis.scaled_local(sides), origin: place.origin };
            let scale = place.basis.get_scale();
            let mut hash = agentengine_reflect::StateHash::new();
            hash.word(entity.index() as u64);
            let chance = (hash.finish() % 1021) as f32 / 1021.;
            let custom = [sides.x * scale.x.abs(), sides.z * scale.z.abs(), sides.y, chance];
            let color = decal.paint();
            let color = color.with_alpha(f64::from(color.a * strength));
            look.next.push(Instance { transform, color, custom });
            if decal.on == Paints::Scenery && !others.is_empty() {
                self.boxes.push(crate::stage::around(transform, Aabb::new(Vec3::splat(-0.5), Vec3::ONE)));
            }
        }
        self.commit(scene);
        let touched = others.iter().filter(|(_, around)| self.boxes.iter().any(|own| own.intersects(*around)));
        scene.again.clear();
        scene.again.extend(touched.map(|(node, _)| (*node, AGAIN)));
    }

    fn commit(&mut self, scene: &mut Scene) {
        self.looks.retain(|look| {
            if look.next.is_empty()
                && let Some(node) = look.node
            {
                scene.remove(node);
            }
            !look.next.is_empty()
        });
        self.looks.sort_by_key(|look| (look.own.on != Paints::Scenery, look.own.priority, look.first));
        let cube = self.cube.get_or_insert_with(cube);
        for (i, look) in self.looks.iter_mut().enumerate() {
            let base = if look.own.on == Paints::Scenery { FIRST } else { LAST };
            let priority = base + (i as i32).min(40_000);
            // The renderer has less to do while their number stays: the rest are boxes without a size.
            let nothing =
                Transform3D { basis: agentengine_core::Basis::from_scale(Vec3::ZERO), ..look.next[0].transform };
            let count = look.next.len().next_multiple_of(16);
            look.next.resize(count, Instance { transform: nothing, ..Instance::default() });
            match look.node {
                Some(node) => {
                    if look.priority != priority {
                        scene[node].priority = priority;
                    }
                    if look.now != look.next
                        && let render::Content::MultiMesh(own) = &mut scene[node].content
                    {
                        own.instances.clone_from(&look.next);
                    }
                }
                None => {
                    let content = MultiMesh::new(cube.clone(), look.next.clone());
                    let node = Node { priority, shadow: Shadow::Off, ..Node::from(content) };
                    look.node = Some(scene.add(node.material(look.material.clone())));
                }
            }
            look.priority = priority;
            look.now.clone_from(&look.next);
        }
    }

    pub fn nodes(&self, visit: &mut dyn FnMut(NodeId)) {
        self.looks.iter().filter_map(|look| look.node).for_each(visit);
    }
    pub fn forget_nodes(&mut self) {
        self.looks.iter_mut().for_each(|look| look.node = None);
    }
    pub fn clear(&mut self, scene: &mut Scene) {
        self.nodes(&mut |node| _ = scene.remove(node));
        self.looks.clear();
        scene.again.clear();
    }
}
