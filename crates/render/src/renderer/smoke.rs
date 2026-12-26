//! The shadows of what takes only a part of the light, such as smoke, see `include/smoke_map.wgsl`.
//!
//! They are in maps of their own beside those of the solid things, which stay as they are. So a lamp that stands still
//! keeps its shadows, however much smoke moves before it. The maps are drawn anew in every picture that has any.
use super::{Frame, Gpu, Graph, ScenePass, V3, guest::Visit, lamps, materials::HALF, target};
use crate::pose::*;
use agentengine_gpu::wgpu::*;

/// A texel is as large as so many of the shadow map along each side. Smoke has no sharp edge.
pub const COARSE: u32 = 2;

/// Which map a [`LightView`] lies in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Map {
    Sun,
    Lamps,
}

/// The sun or a lamp as a [`Guest`](super::Guest) sees it that casts a shadow. It is a part of a target that holds what
/// `include/smoke_map.wgsl` says.
#[derive(Clone, Debug)]
pub struct LightView {
    /// It looks along its -z, relative to [`Sight::origin`](super::Sight::origin). The camera of the sun is above all
    /// that casts a shadow.
    pub camera: Pose,
    /// Half of its width and of its height, for a lamp at a distance of 1.
    pub half: [f64; 2],
    /// The sun shines from everywhere in the same direction.
    pub parallel: bool,
    /// Nothing casts a shadow that is nearer to the lamp.
    pub near: f64,
    /// The depth of a point in the map is `(zero + z) * per_metre`, with its `z` as the camera of the light sees it.
    pub zero: f64,
    pub per_metre: f64,
    /// The width of a texel in metres, for a lamp at a distance of 1. What is smaller has to be spread over it.
    pub texel: f64,
    planes: Vec<Plane>,
    map: Map,
    /// Left, top, width and height in its map.
    place: [f32; 4],
}
impl LightView {
    /// Whether something in this box can cast a shadow that the picture shows.
    pub fn sees(&self, min: V3, max: V3) -> bool {
        Bounds { min, max }.inside(&self.planes)
    }
    /// One face of a lamp, whose map has its `corner` here and is so many texels large, both in texels of the shadow map.
    pub(super) fn lamp(shape: &lamps::maps::Shape, face: usize, corner: [u32; 2], size: u32) -> Self {
        let (camera, half) = (shape.face(face), shape.half(size));
        let [x, y, wide] = [corner[0], corner[1], size].map(|v| v as f32 / COARSE as f32);
        Self {
            camera,
            half: [half; 2],
            parallel: false,
            near: shape.near,
            zero: 0.5 * shape.far,
            per_metre: 1. / shape.far,
            texel: 2. * half / f64::from(wide),
            planes: Frustum::new(&camera, half, half, [0.; 2], shape.near, shape.far, false).planes.to_vec(),
            map: Map::Lamps,
            place: [x, y, wide, wide],
        }
    }
}

/// The maps of a view, made when the first smoke comes.
#[derive(Default)]
pub struct Smoke {
    pub sun: Option<TextureView>,
    pub lamps: Option<TextureView>,
}
impl Smoke {
    /// Both maps, or this picture in the place of one that there is not.
    pub fn or<'a>(&'a self, none: &'a TextureView) -> [&'a TextureView; 2] {
        [&self.sun, &self.lamps].map(|map| map.as_ref().unwrap_or(none))
    }
}

impl ScenePass {
    /// The maps of the sun, and that of the single spotlight, that something in these boxes throws a shadow into.
    /// `frames` are the cameras of the picture, and `casters` what can cast a shadow for each but the first.
    pub(super) fn smoke_views(
        &self,
        frames: &[Frame; 4],
        casters: &[Vec<Plane>; 3],
        range: f64,
        boxes: &[Bounds],
    ) -> Vec<LightView> {
        let (width, lines) = (self.quality.shadow_size, self.shadow_lines());
        let mut views = Vec::new();
        for (i, planes) in casters.iter().enumerate() {
            if planes.is_empty() || !boxes.iter().any(|b| b.inside(planes)) {
                continue;
            }
            let frame = &frames[i + 1];
            let column = |c: usize| [0, 1, 2].map(|r| f64::from(frame.inv_view[c][r]));
            let camera = Pose { axes: [column(0), column(1), column(2)], origin: column(3) };
            let half = [0, 1].map(|axis| 1. / f64::from(frame.clip[axis][axis]));
            let single = i == 2;
            let size = if single { [super::SPOT_SIZE; 2] } else { [width, lines] }.map(|v| v as f32 / COARSE as f32);
            let texel = [0, 1].map(|axis| 2. * half[axis] / f64::from(size[axis]));
            // The depth of the camera of the picture, or the middle of the light.
            let (zero, per_metre) = if single {
                (0.5 * range, 1. / range)
            } else {
                let eye = frames[0].camera.map(f64::from);
                (dot(camera.axes[2], sub(camera.origin, eye)), f64::from(frame.clip[2][2]))
            };
            views.push(LightView {
                camera,
                half,
                parallel: !single,
                near: 0.,
                zero,
                per_metre,
                texel: texel[0].max(texel[1]),
                planes: planes.clone(),
                map: if single { Map::Lamps } else { Map::Sun },
                place: [0., if single { 0. } else { i as f32 * size[1] }, size[0], size[1]],
            });
        }
        views
    }
    /// Make room for these maps, and tell the shaders which there are.
    pub(super) fn smoke_maps(&mut self, gpu: &Gpu, views: &[LightView], frame: &mut Frame) {
        let has = |map| views.iter().any(|view| view.map == map);
        frame.smoke = u32::from(has(Map::Sun)) | u32::from(self.spot.is_some() && has(Map::Lamps)) << 1;
        let atlas = self.lamps.atlas.as_ref().map_or(0, |atlas| atlas.texture().width());
        let edges = [self.quality.shadow_size, if self.spot.is_some() { super::SPOT_SIZE } else { atlas }];
        let mut is_new = false;
        for ((map, held), edge) in
            [(Map::Sun, &mut self.smoke.sun), (Map::Lamps, &mut self.smoke.lamps)].into_iter().zip(edges)
        {
            let edge = (edge / COARSE).max(1);
            if has(map) && held.as_ref().is_none_or(|old| old.texture().width() != edge) {
                let extent = Extent3d { width: edge, height: edge, depth_or_array_layers: 1 };
                let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
                let made = agentengine_gpu::texture(&gpu.device, "smoke", extent, HALF, 1, usage);
                *held = Some(made.create_view(&TextureViewDescriptor::default()));
                is_new = true;
            }
        }
        if is_new {
            self.relight();
        }
    }
    pub(super) fn draw_smoke(&self, graph: &mut Graph, visit: &Visit) {
        let Some(guest) = visit.guest else { return };
        for (map, name, held) in
            [(Map::Sun, "smoke before the sun", &self.smoke.sun), (Map::Lamps, "smoke before lamps", &self.smoke.lamps)]
        {
            let views = || visit.lights.iter().enumerate().filter(|(_, light)| light.map == map);
            let Some(held) = held.as_ref().filter(|_| views().next().is_some()) else { continue };
            let mut pass = graph.render(name, &[Some(target(held, LoadOp::Clear(Color::TRANSPARENT)))], None);
            if self.skips("smoke") {
                continue;
            }
            for (i, light) in views() {
                let [x, y, width, height] = light.place;
                pass.set_viewport(x, y, width, height, 0., 1.);
                let (left, top) = (x.floor(), y.floor());
                pass.set_scissor_rect(
                    left as u32,
                    top as u32,
                    ((x + width).ceil() - left) as u32,
                    ((y + height).ceil() - top) as u32,
                );
                guest.cast(&mut pass, i);
            }
        }
    }
}
