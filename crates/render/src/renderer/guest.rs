//! A place in the scene for things that draw themselves, such as particles.
use super::world::World;
use super::{Gpu, Graph, Plan, Result, ScenePass, View, materials};
use crate::pose::*;
use agentengine_gpu::wgpu::*;

/// Something that draws itself inside a scene, among its transparent objects. Give it to
/// [`Renderer::record_with`](super::Renderer::record_with).
pub trait Guest {
    /// Before anything is drawn: record compute passes, and say what there is to draw in this picture.
    fn prepare(&mut self, gpu: &Gpu, graph: &mut Graph, sight: &Sight) -> Result<Offers>;
    /// Draw what is solid, right after the solid scene and into its depth. Only with [`Offers::solid`].
    fn solid(&self, _pass: &mut RenderPass<'_>) {}
    /// Draw one of the offers. Bind groups 0 (frame) and 2 (light) are those of the scene, and for an offer that
    /// `reads_scene` group 3 is the picture and the depth of the solid scene. Group 1 and the vertex buffers are free.
    fn draw(&self, pass: &mut RenderPass<'_>, offer: usize);
}

#[derive(Clone, Debug, Default)]
pub struct Offers {
    /// In any order. The renderer sorts them with the transparent objects.
    pub list: Vec<Offer>,
    /// Whether there is something to draw in [`Guest::solid`].
    pub solid: bool,
    /// Keep [`Sight::depth`] of this picture, for the next step of a simulation.
    pub keeps_depth: bool,
}
/// Something transparent that is drawn in one go.
#[derive(Clone, Copy, Debug, Default)]
pub struct Offer {
    /// Like that of a material: a higher one is drawn over a lower one.
    pub priority: i32,
    /// From [`Sight::distance`]. Farther ones are drawn first, and equal ones in the order of the list.
    pub distance: f64,
    pub reads_scene: bool,
}

/// One picture as a guest sees it. Positions are relative to `origin`.
pub struct Sight<'a> {
    /// Where the picture has its zero, in the world.
    pub origin: V3,
    pub camera: crate::Pose,
    /// From the view to the screen, column by column. Depth goes from 1 near to 0 far away.
    pub clip: [[f32; 4]; 4],
    pub size: [u32; 2],
    pub format: TextureFormat,
    pub samples: u32,
    /// The distance in front of which nothing is drawn.
    pub near: f64,
    /// The depth of the solid scene without multisampling. Before the picture is drawn it holds the last one that was
    /// kept, see [`Offers::keeps_depth`].
    pub depth: &'a TextureView,
    parallel: bool,
    planes: [Plane; 6],
    world: &'a World,
}
impl Sight<'_> {
    /// Whether the camera sees anything of a box.
    pub fn sees(&self, min: V3, max: V3) -> bool {
        Bounds { min, max }.inside(&self.planes)
    }
    /// How far away a box is, for sorting. It is measured as for the objects of the scene.
    pub fn distance(&self, min: V3, max: V3) -> f64 {
        let bounds = Bounds { min, max };
        let middle = sub(bounds.center(), self.camera.origin);
        if !self.parallel {
            return length(middle);
        }
        let back = self.camera.axes[2];
        let half = scale(sub(max, min), 0.5);
        -(0..3).map(|i| back[i] * middle[i] + (back[i] * half[i]).abs()).sum::<f64>()
    }
    /// The lamps that reach a box, one bit for each entry of the lights in bind group 0.
    pub fn lamps(&self, min: V3, max: V3) -> u32 {
        self.world.reaching(&Bounds { min, max })
    }
}

/// The bind groups of a scene, for pipelines of a guest.
#[derive(Clone, Debug)]
pub struct GuestLayouts {
    pub frame: BindGroupLayout,
    pub light: BindGroupLayout,
    pub scene: BindGroupLayout,
}
impl super::Renderer {
    pub fn guest_layouts(&self) -> GuestLayouts {
        let l = self.layouts();
        GuestLayouts { frame: l.frame.clone(), light: l.light.clone(), scene: l.scene.clone() }
    }
    /// The formats that a scene can be drawn in: usually, and with a background that is transparent.
    pub const GUEST_FORMATS: [TextureFormat; 2] = [materials::SCREEN, materials::OUTPUT];
    /// How a depth buffer of a scene is stored.
    pub const GUEST_DEPTH: TextureFormat = materials::DEPTH;
}

/// A guest in one picture, with its offers from far to near. Without a guest nothing changes.
#[derive(Default)]
pub(super) struct Visit<'a> {
    guest: Option<&'a dyn Guest>,
    order: Vec<usize>,
    offers: Offers,
}
impl<'a> Visit<'a> {
    pub fn new(
        pass: &ScenePass,
        guest: Option<&'a mut dyn Guest>,
        gpu: &Gpu,
        graph: &mut Graph,
        view: &View,
        clip: [[f32; 4]; 4],
    ) -> Result<Self> {
        let Some(guest) = guest else { return Ok(Self::default()) };
        let sight = Sight {
            origin: pass.batch.origin,
            camera: view.pose,
            clip,
            size: [pass.width, pass.height],
            format: materials::screen(&pass.batch.environment),
            samples: pass.quality.samples,
            near: view.near,
            depth: &pass.behind_depth,
            parallel: view.parallel,
            planes: view.frustum(view.near, view.far).planes,
            world: &pass.world,
        };
        let offers = guest.prepare(gpu, graph, &sight)?;
        let mut order: Vec<_> = (0..offers.list.len()).collect();
        let key = |i: usize| (offers.list[i].priority, offers.list[i].distance);
        order.sort_by(|&a, &b| before(key(a), key(b)));
        Ok(Self { guest: Some(guest), order, offers })
    }
    /// Whether it needs a copy of the solid scene.
    pub fn apart(&self) -> bool {
        self.offers.keeps_depth || self.offers.list.iter().any(|o| o.reads_scene)
    }
    pub fn solid(&self, scene: &ScenePass, pass: &mut RenderPass) {
        if let Some(guest) = self.guest.filter(|_| self.offers.solid) {
            guest.solid(pass);
            scene.shared(pass);
        }
    }
    /// The transparent objects of the scene, with the offers where they belong between them.
    pub fn blend(&self, scene: &ScenePass, pass: &mut RenderPass, plan: &Plan) {
        let calls = &plan.transparent;
        let Some(guest) = self.guest.filter(|_| !self.order.is_empty()) else {
            return scene.calls(pass, calls, false);
        };
        let half = scene.single_half(calls);
        let mut done = 0;
        for &offer in &self.order {
            let own = &self.offers.list[offer];
            let count =
                calls[done..].iter().take_while(|c| before(c.sort, (own.priority, own.distance)).is_le()).count();
            scene.calls_with(pass, &calls[done..done + count], false, half);
            done += count;
            guest.draw(pass, offer);
            scene.shared(pass);
        }
        scene.calls_with(pass, &calls[done..], false, half);
    }
}
fn before(a: (i32, f64), b: (i32, f64)) -> std::cmp::Ordering {
    a.0.cmp(&b.0).then(b.1.total_cmp(&a.1))
}
