//! A place in the scene for things that draw themselves, such as particles.
use super::halves::{Merge, Part, Step, split};
use super::world::World;
use super::{Gpu, Graph, LightView, Plan, Result, ScenePass, View, materials};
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
    /// The same at half size: into a target of [`Renderer::GUEST_HALF`](super::Renderer::GUEST_HALF) with one sample and
    /// no depth, blended as premultiplied colour. The depth in group 3 is still that of whole pixels. Only for offers
    /// with [`Offer::half`].
    fn draw_half(&self, _pass: &mut RenderPass<'_>, _offer: usize) {}
    /// Boxes around all that casts a shadow, each with its lowest and its highest corner in the world. The renderer asks
    /// before [`prepare`](Self::prepare), and only with [`Environment::guest_shadows`](crate::Environment::guest_shadows).
    fn casters(&mut self, _gpu: &Gpu) -> Result<Vec<(V3, V3)>> {
        Ok(vec![])
    }
    /// Draw what hides the light of one of [`Sight::lights`], into a target of
    /// [`Renderer::GUEST_SMOKE`](super::Renderer::GUEST_SMOKE) with one sample and no depth, where everything is added up.
    /// `include/smoke_map.wgsl` says what a pixel is. All bind groups are free.
    fn cast(&self, _pass: &mut RenderPass<'_>, _light: usize) {}
    /// Draw its depth for a lens that blurs by distance, only with [`Sight::focus`]: into a target of
    /// [`Renderer::GUEST_DEPTHS`](super::Renderer::GUEST_DEPTHS) at half size with one sample, and with a depth to test.
    /// Its first number is the depth and the second 1, and the alpha says how much of a pixel it covers or outshines, for
    /// [`BlendState::ALPHA_BLENDING`]. What does not draw it is as blurred as what is behind it.
    fn draw_depth(&self, _pass: &mut RenderPass<'_>, _offer: usize) {}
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
    /// What it covers at most, from [`Sight::area`]. `None` can be anywhere.
    pub area: Option<Area>,
    /// Where nearly all of it is. Two offers that do not touch there can change their places in the order.
    pub body: Option<Area>,
    /// It is soft enough for [`Guest::draw_half`], and all of it together covers the picture so many times. Where that is
    /// often, the renderer draws it at half size. 0 is always drawn in full.
    pub half: f32,
}
/// A part of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    /// Left, bottom, right and top. The whole picture goes from -1 to 1.
    pub sides: [f32; 4],
    /// The depth of its nearest point. 1 is near and 0 far away.
    pub near: f32,
}
impl Area {
    pub const WHOLE: Self = Self { sides: [-1., -1., 1., 1.], near: 1. };
    /// For what draws nothing.
    pub const NONE: Self = Self { sides: [2., 2., -2., -2.], near: 0. };
    /// The part of the picture, from 0 to 1.
    pub fn size(&self) -> f32 {
        let [left, bottom, right, top] = self.sides;
        ((right - left) * (top - bottom) * 0.25).max(0.)
    }
    pub(super) fn touches(&self, other: &Self) -> bool {
        let (a, b) = (self.sides, other.sides);
        a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
    }
    pub(super) fn with(self, other: Self) -> Self {
        let (a, b) = (self.sides, other.sides);
        let sides = [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
        Self { sides, near: self.near.max(other.near) }
    }
    /// Left, top, width and height in a picture of this size, with some pixels more on each side.
    pub(super) fn pixels(&self, size: [u32; 2], more: u32) -> [u32; 4] {
        let [w, h] = size.map(|v| v as f32);
        let more = more as f32;
        let along = |low: f32, high: f32, size: f32| {
            let low = ((low * 0.5 + 0.5) * size - more).floor().clamp(0., size - 1.);
            (low as u32, (((high * 0.5 + 0.5) * size + more).ceil().clamp(low + 1., size) - low) as u32)
        };
        let ((x, wide), (y, high)) = (along(self.sides[0], self.sides[2], w), along(-self.sides[3], -self.sides[1], h));
        [x, y, wide, high]
    }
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
    /// Whether that holds light and no colors, see [`Range`](crate::Range). A shader of the guest says so with the
    /// constant `SCENE_LIGHT` of `include/range.wgsl`.
    pub light: bool,
    /// Whether there is air to see, see [`Air`](crate::Air). A shader of the guest that includes `include/air.wgsl` says so
    /// with its constant `AIR`.
    pub air: bool,
    pub samples: u32,
    /// The distance in front of which nothing is drawn.
    pub near: f64,
    /// The depth of the solid scene without multisampling. Before the picture is drawn it holds the last one that was
    /// kept, see [`Offers::keeps_depth`].
    pub depth: &'a TextureView,
    /// Whether [`Offer::half`] counts, see [`Renderer::prepare_halves`](super::Renderer::prepare_halves).
    pub halves: bool,
    /// The lights that something in the boxes of [`Guest::casters`] hides from a part of the picture.
    pub lights: &'a [LightView],
    /// Whether [`Guest::draw_depth`] will be asked.
    pub focus: bool,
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
    /// The part of the picture that a box covers.
    pub fn area(&self, min: V3, max: V3) -> Area {
        let into = self.camera.inverse();
        let mut area: Option<Area> = None;
        for corner in 0..8 {
            let at = into.apply(std::array::from_fn(|i| if corner >> i & 1 == 0 { min[i] } else { max[i] }));
            let clip =
                |i: usize| (0..3).map(|c| f64::from(self.clip[c][i]) * at[c]).sum::<f64>() + f64::from(self.clip[3][i]);
            let w = clip(3);
            // Part of it is beside or behind the camera.
            if w <= 1e-6 || clip(2) >= w {
                return Area::WHOLE;
            }
            let [x, y, near] = [0, 1, 2].map(|i| (clip(i) / w) as f32);
            let point = Area { sides: [x, y, x, y], near };
            area = Some(area.map_or(point, |area| area.with(point)));
        }
        let mut area = area.unwrap_or(Area::WHOLE);
        area.sides = area.sides.map(|v| v.clamp(-1., 1.));
        area.near = area.near.clamp(0., 1.);
        area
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
    /// The same for scenes that hold light, see [`Sight::light`].
    pub const GUEST_LIGHT: [TextureFormat; 2] = [materials::LIGHT, materials::CLEAR_LIGHT];
    pub const fn guest_formats(light: bool) -> [TextureFormat; 2] {
        if light { Self::GUEST_LIGHT } else { Self::GUEST_FORMATS }
    }
    /// The format of what is drawn at half size.
    pub const GUEST_HALF: TextureFormat = materials::HALF;
    /// The format of what [`Guest::cast`] draws.
    pub const GUEST_SMOKE: TextureFormat = materials::HALF;
    /// The format for [`Guest::draw_depth`].
    pub const GUEST_DEPTHS: TextureFormat = super::passes::DEPTHS;
    /// How a depth buffer of a scene is stored.
    pub const GUEST_DEPTH: TextureFormat = materials::DEPTH;
}

/// A guest in one picture, with its offers from far to near. Without a guest nothing changes.
#[derive(Default)]
pub(super) struct Visit<'a> {
    pub guest: Option<&'a dyn Guest>,
    /// What blends, from far to near.
    pub steps: Vec<Step>,
    /// Those that it casts a shadow in.
    pub lights: Vec<LightView>,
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
        plan: &Plan,
        halves: bool,
        lights: Vec<LightView>,
    ) -> Result<Self> {
        let Some(guest) = guest else { return Ok(Self::default()) };
        let format = materials::screen(&pass.batch.environment);
        let sight = Sight {
            origin: pass.batch.origin,
            camera: view.pose,
            clip,
            size: [pass.width, pass.height],
            format,
            light: materials::holds_light(format),
            air: pass.batch.environment.air.is_some(),
            samples: pass.quality.samples,
            near: view.near,
            depth: &pass.behind_depth,
            halves,
            lights: &lights,
            focus: pass.focus.is_some(),
            parallel: view.parallel,
            planes: view.frustum(view.near, view.far).planes,
            world: &pass.world,
        };
        let offers = guest.prepare(gpu, graph, &sight)?;
        let mut order: Vec<_> = (0..offers.list.len()).collect();
        let key = |i: usize| (offers.list[i].priority, offers.list[i].distance);
        order.sort_by(|&a, &b| before(key(a), key(b)));
        // The transparent objects of the scene, with the offers where they belong between them.
        let calls = &plan.transparent;
        let (mut parts, mut done) = (Vec::with_capacity(order.len() + 1), 0);
        let whole = |step| Part { step, area: Area::WHOLE, body: Area::WHOLE, half: 0. };
        for &offer in &order {
            let own = &offers.list[offer];
            let count =
                calls[done..].iter().take_while(|c| before(c.sort, (own.priority, own.distance)).is_le()).count();
            if count > 0 {
                parts.push(whole(Step::Calls(done..done + count)));
                done += count;
            }
            let area = own.area.unwrap_or(Area::WHOLE);
            // The layers need the depth of the scene, which there is for something that reads it.
            let half = if halves && own.reads_scene { own.half } else { 0. };
            let body = own.body.unwrap_or(area);
            parts.push(Part { step: Step::Offer(offer), area, body, half });
        }
        if !order.is_empty() && done < calls.len() {
            parts.push(whole(Step::Calls(done..calls.len())));
        }
        let steps = if parts.iter().any(|part| part.half > 0.) {
            split(parts, pass.half_size())
        } else {
            parts.into_iter().map(|part| part.step).collect()
        };
        Ok(Self { guest: Some(guest), steps, lights, offers })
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
    /// Everything that blends, from far to near.
    pub fn blend(&self, scene: &ScenePass, pass: &mut RenderPass, plan: &Plan, merge: Option<&Merge>) {
        let calls = &plan.transparent;
        let Some(guest) = self.guest.filter(|_| !self.steps.is_empty()) else {
            return scene.calls(pass, calls, false);
        };
        let half = scene.single_half(calls);
        for step in &self.steps {
            match step {
                Step::Calls(range) => scene.calls_with(pass, &calls[range.clone()], false, half),
                Step::Offer(offer) => {
                    guest.draw(pass, *offer);
                    scene.shared(pass);
                }
                Step::Layer { area, at, .. } => {
                    merge.iter().for_each(|merge| scene.merge(pass, merge, area, *at));
                }
            }
        }
    }
}
fn before(a: (i32, f64), b: (i32, f64)) -> std::cmp::Ordering {
    a.0.cmp(&b.0).then(b.1.total_cmp(&a.1))
}
