//! A small place to look at particles, without a window.
#![allow(dead_code)]
use agentengine_core::{Basis, Color, Result, Transform3D, Vec3};
use agentengine_gpu::{Gpu, Graph};
use agentengine_particles::Particles;
use agentengine_render::library::{Standard, cuboid};
use agentengine_render::*;
use agentengine_testkit::Image;
use std::sync::Arc;

pub struct Stage {
    pub gpu: Arc<Gpu>,
    pub renderer: Renderer,
    pub graph: Graph,
    pub scene: Scene,
    pub view: View,
    pub size: [u32; 2],
}
impl Stage {
    pub fn new(size: [u32; 2], samples: u32) -> Result<Self> {
        let gpu = Arc::new(Gpu::headless()?);
        let quality = Quality { size, samples, shadow_size: 1024, ..Default::default() };
        let renderer = Renderer::new(&gpu, "none: the engine has its own shaders", quality)?;
        let graph = Graph::new(&gpu, 24)?;
        let mut view = View::default();
        view.environment.background = Color::from([0.05, 0.06, 0.08, 1.]);
        view.projection = Projection::Perspective { fov_y: 45. };
        Ok(Self { gpu, renderer, graph, scene: Scene::new(), view, size })
    }
    /// Look from one point at another.
    pub fn look(&mut self, from: [f32; 3], to: [f32; 3]) {
        let place = Transform3D::new(Basis::IDENTITY, Vec3::from(from));
        self.view.camera = place.looking_at(Vec3::from(to), Vec3::UP).into();
    }
    /// Light from above on one side.
    pub fn sun(&mut self, energy: f32) {
        let pose = Transform3D::IDENTITY.looking_at(Vec3::new(-0.5, -1., -0.6), Vec3::UP);
        self.view.environment.sun = Some(Directional { pose: pose.into(), energy, ..Default::default() });
    }
    pub fn block(&mut self, center: [f32; 3], size: [f32; 3], color: [f32; 4]) -> Result<NodeId> {
        let material = Material::new(Standard { albedo: Color::from(color), ..Default::default() });
        let at = Transform3D::new(Basis::IDENTITY, Vec3::from(center));
        Ok(self.scene.add(Node::from(cuboid(Vec3::from(size))?).material(material).at(at)))
    }
    pub fn draw(&mut self, particles: &mut Particles) -> Result<Image> {
        self.renderer.record_with(&self.gpu, &mut self.graph, &self.scene, &self.view, particles)?;
        self.graph.submit(&self.gpu)?.wait(&self.gpu)?;
        Ok(Image { width: self.size[0], height: self.size[1], rgba: self.renderer.read_back(&self.gpu)? })
    }
}
/// How much brighter or darker each picture is than another one, summed over all pixels.
pub fn difference(a: &Image, b: &Image) -> u64 {
    a.rgba.iter().zip(&b.rgba).map(|(a, b)| u64::from(a.abs_diff(*b))).sum()
}
