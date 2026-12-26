//! Small meshes for particles.
use agentengine_core::{Fault, Result, Vec2, Vec3};
use agentengine_render::Mesh;
use bytemuck::{Pod, Zeroable};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct Corner {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}
/// As many triangles as the shader can choose from when particles appear on a mesh.
const PICKS: usize = 2048;

/// Where a mesh lies in the buffers.
#[derive(Clone, Debug)]
pub(crate) struct Model {
    pub vertices: Range<u32>,
    /// In rows of the surfaces, three for each triangle.
    pub surface: u32,
    /// From the middle to the outermost corner.
    pub radius: f32,
    /// A ray goes through it twice.
    pub closed: bool,
}

#[derive(Default)]
pub(crate) struct Models {
    pub names: std::collections::BTreeMap<String, Model>,
    pub corners: Vec<Corner>,
    pub surfaces: Vec<[f32; 4]>,
}
impl Models {
    pub fn new() -> Self {
        let mut models = Self::default();
        for (name, corners) in [("quad", quad()), ("cube", cube()), ("ball", ball()), ("shard", shard())] {
            models.add(name, corners);
        }
        models
    }
    pub fn add_mesh(&mut self, name: &str, mesh: &Mesh) -> Result<()> {
        let mut corners = Vec::new();
        for surface in mesh.surfaces() {
            let order: Vec<u32> = if surface.indices.is_empty() {
                (0..surface.positions.len() as u32).collect()
            } else {
                surface.indices.clone()
            };
            for triangle in order.as_chunks::<3>().0 {
                let place = |i: u32| surface.positions.get(i as usize).copied().unwrap_or_default();
                let [a, b, c] = triangle.map(place);
                let plain = (b - a).cross(c - a).normalized();
                corners.extend(triangle.map(|i| Corner {
                    position: place(i).to_array(),
                    normal: surface.normals.get(i as usize).copied().unwrap_or(plain).to_array(),
                    uv: surface.uv.get(i as usize).copied().unwrap_or(Vec2::new(0.5, 0.5)).to_array(),
                }));
            }
        }
        if corners.is_empty() || corners.len() > 3 * 65536 {
            return Err(Fault::new(format!("The mesh `{name}` has {} triangles", corners.len() / 3))
                .fix("Use one with 1 to 65536 triangles. Particles are many, so a few dozen are plenty"));
        }
        self.add(name, corners);
        Ok(())
    }
    fn add(&mut self, name: &str, corners: Vec<Corner>) {
        let first = self.corners.len() as u32;
        let surface = self.surfaces.len() as u32;
        let triangles = corners.as_chunks::<3>().0;
        let places = |t: &[Corner; 3]| t.map(|c| Vec3::from(c.position));
        let area = |t: &[Corner; 3]| {
            let [a, b, c] = places(t);
            (b - a).cross(c - a).length()
        };
        let whole: f64 = triangles.iter().map(area).sum();
        let (mut next, mut passed) = (triangles.iter(), 0.);
        let mut at = &triangles[0];
        for i in 0..PICKS {
            // Large triangles are listed more often.
            while passed <= whole * (i as f64 + 0.5) / PICKS as f64 {
                let Some(triangle) = next.next() else { break };
                passed += area(triangle);
                at = triangle;
            }
            self.surfaces.extend(places(at).map(|p| [p.x, p.y, p.z, 0.]));
        }
        let radius = corners.iter().map(|c| Vec3::from(c.position).length()).fold(0., f64::max) as f32;
        // The sides of something closed face all ways, and together none.
        let ways: Vec3 = triangles.iter().fold(Vec3::ZERO, |sum, t| {
            let normal = t.iter().fold(Vec3::ZERO, |sum, c| sum + Vec3::from(c.normal)).normalized();
            sum + normal * area(t)
        });
        let closed = ways.length() < 0.2 * whole;
        self.corners.extend(corners);
        let vertices = first..self.corners.len() as u32;
        self.names.insert(name.into(), Model { vertices, surface, radius, closed });
    }
    pub const PICKS: u32 = PICKS as u32;
}

fn flat(triangle: [Vec3; 3]) -> [Corner; 3] {
    let [a, b, c] = triangle;
    let mut normal = (b - a).cross(c - a).normalized();
    if normal.dot(a + b + c) < 0. {
        normal = -normal;
    }
    triangle.map(|p| Corner { position: p.to_array(), normal: normal.to_array(), uv: [p.x + 0.5, 0.5 - p.y] })
}
fn quad() -> Vec<Corner> {
    let [a, b, c, d] = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(x, y)| Vec3::new(x, y, 0.));
    let mut all: Vec<_> = [flat([a, b, c]), flat([a, c, d])].concat();
    all.iter_mut().for_each(|c| c.normal = [0., 0., 1.]);
    all
}
fn cube() -> Vec<Corner> {
    let mut all = Vec::new();
    for axis in 0..3 {
        for side in [-0.5, 0.5] {
            let at = |u: f32, v: f32| {
                let mut p = [0.; 3];
                (p[axis], p[(axis + 1) % 3], p[(axis + 2) % 3]) = (side, u, v);
                Vec3::from(p)
            };
            let [a, b, c, d] = [at(-0.5, -0.5), at(0.5, -0.5), at(0.5, 0.5), at(-0.5, 0.5)];
            let uv = [[0., 1.], [1., 1.], [1., 0.], [0., 1.], [1., 0.], [0., 0.]];
            let face = [flat([a, b, c]), flat([a, c, d])].concat();
            all.extend(face.into_iter().zip(uv).map(|(c, uv)| Corner { uv, ..c }));
        }
    }
    all
}
/// An octahedron, each triangle divided in four and again, on a sphere.
fn ball() -> Vec<Corner> {
    let ends = [Vec3::RIGHT, Vec3::UP, Vec3::BACK];
    let mut triangles = Vec::new();
    for i in 0..8 {
        let sign = |bit: usize| if i >> bit & 1 == 0 { 1. } else { -1. };
        triangles.push([ends[0] * sign(0), ends[1] * sign(1), ends[2] * sign(2)]);
    }
    for _ in 0..2 {
        triangles = triangles
            .into_iter()
            .flat_map(|[a, b, c]| {
                let [d, e, f] = [(a + b).normalized(), (b + c).normalized(), (c + a).normalized()];
                [[a, d, f], [d, b, e], [f, e, c], [d, e, f]]
            })
            .collect();
    }
    let corner = |n: Vec3| Corner {
        position: (n * 0.5).to_array(),
        normal: n.to_array(),
        uv: [n.x * 0.5 + 0.5, 0.5 - n.y * 0.5],
    };
    triangles.into_iter().flatten().map(corner).collect()
}
/// A splinter of stone or wood.
fn shard() -> Vec<Corner> {
    let top = Vec3::new(0.08, 0.5, -0.05);
    let bottom = Vec3::new(-0.1, -0.5, 0.06);
    let belt = [(0.3, 0.05, 0.1), (0.02, -0.1, 0.24), (-0.26, 0.12, 0.03), (-0.05, 0.02, -0.22)];
    let belt = belt.map(|(x, y, z)| Vec3::new(x, y, z));
    (0..4)
        .flat_map(|i| [flat([belt[i], belt[(i + 1) % 4], top]), flat([belt[(i + 1) % 4], belt[i], bottom])].concat())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_triangles_get_more_particles() {
        let mut models = Models::default();
        let small = [Vec3::ZERO, Vec3::new(1., 0., 0.), Vec3::new(0., 1., 0.)];
        let large = small.map(|p| p * 2. + Vec3::new(10., 0., 0.));
        models.add("two", [flat(small), flat(large)].concat());
        let picks = models.surfaces.as_chunks::<3>().0;
        let on_large = picks.iter().filter(|t| t[0][0] >= 10.).count();
        assert_eq!((picks.len(), on_large), (PICKS, PICKS * 4 / 5));
        let all = Models::new();
        assert_eq!(all.names["ball"].vertices.len(), 8 * 16 * 3);
        assert_eq!(["quad", "cube", "ball", "shard"].map(|name| all.names[name].closed), [false, true, true, true]);
        assert!(all.corners.iter().all(|c| (Vec3::from(c.normal).length() - 1.).abs() < 1e-3));
    }
}
