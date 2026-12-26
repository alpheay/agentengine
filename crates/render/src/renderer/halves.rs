//! What a guest draws at half size: soft things in layers, each blended in where it belongs between what is sharp.
use super::guest::{Area, Guest};
use super::{Gpu, Graph, Result, ScenePass, materials};
use agentengine_gpu::wgpu::*;

/// The most texels for the layers of a picture, and the most pictures of half the size.
const TEXELS: u32 = 8 << 20;
const PICTURES: u32 = 16;
/// Pixels around a layer, because the merge looks a little farther.
const MARGIN: u32 = 2;

/// What the renderer draws for a guest, from far to near.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Step {
    /// Transparent objects of the scene.
    Calls(std::ops::Range<usize>),
    /// An offer in full.
    Offer(usize),
    /// Offers at half size, as one picture over this part of the screen. All layers share a texture, and `at` is the
    /// place of this one.
    Layer { offers: Vec<usize>, area: Area, at: [u32; 2] },
}

/// One step before it is known what is drawn at half size.
pub(super) struct Part {
    pub step: Step,
    pub area: Area,
    pub body: Area,
    /// How often it covers the whole picture, or 0 for what is sharp.
    pub half: f32,
}

/// Put as many offers as possible into few layers. Two parts change their places only where they do not touch on the
/// screen, so what covers what stays as it was. `half` is the size of a small picture.
pub(super) fn split(parts: Vec<Part>, half: [u32; 2]) -> Vec<Step> {
    // Counted from the front: something sharp comes right after the layer with its number, and what is in a layer
    // before everything sharp with the number of that layer.
    let mut places: Vec<(usize, bool)> = vec![(0, false); parts.len()];
    for i in (0..parts.len()).rev() {
        let (mut layer, mut sharp) = (0, 0);
        for k in (i + 1..parts.len()).filter(|k| parts[*k].body.touches(&parts[i].body)) {
            let (place, soft) = places[k];
            layer = layer.max(place);
            sharp = sharp.max(place + usize::from(soft));
        }
        let soft = parts[i].half > 0.;
        places[i] = (if soft { layer } else { sharp }, soft);
    }
    let last = places.iter().map(|(place, _)| *place).max().unwrap_or(0);
    let mut room = Room::new(half);
    let mut groups = Vec::new();
    // From the front, because what is near covers most.
    for place in 0..=last {
        let of = |soft: bool| (0..parts.len()).filter(|i| places[*i] == (place, soft)).collect::<Vec<usize>>();
        let own = of(true);
        // To blend a layer in takes about as long as to draw one soft thing of the same size in full.
        let covers: f32 = own.iter().map(|i| parts[*i].half).sum();
        let area = own.iter().map(|i| parts[*i].area).reduce(Area::with).filter(|area| covers > area.size());
        let at = area.and_then(|area| Some((area, room.take(area.pixels(half, MARGIN))?)));
        let steps = |list: Vec<usize>| list.into_iter().map(|i| parts[i].step.clone()).collect::<Vec<_>>();
        // First the layer, then what is sharp right in front of it.
        groups.push(match at {
            Some((area, at)) => {
                let offers =
                    own.iter().filter_map(|i| if let Step::Offer(o) = parts[*i].step { Some(o) } else { None });
                [vec![Step::Layer { offers: offers.collect(), area, at }], steps(of(false))].concat()
            }
            None => [steps(own), steps(of(false))].concat(),
        });
    }
    groups.into_iter().rev().flatten().collect()
}

/// Places in the texture of the layers, in rows.
struct Room {
    size: [u32; 2],
    at: [u32; 2],
    high: u32,
}
impl Room {
    fn new([w, h]: [u32; 2]) -> Self {
        // Two pictures beside each other are as wide as the whole one, which fits always.
        let high = (TEXELS / (2 * w)).min(PICTURES / 2 * h).min(8192);
        Self { size: [2 * w, high], at: [0; 2], high: 0 }
    }
    fn take(&mut self, [.., w, h]: [u32; 4]) -> Option<[u32; 2]> {
        if self.at[0] + w > self.size[0] {
            (self.at, self.high) = ([0, self.at[1] + self.high], 0);
        }
        let at = self.at;
        if at[1] + h > self.size[1] {
            return None;
        }
        self.at[0] += w;
        self.high = self.high.max(h);
        Some(at)
    }
}

/// The pipelines that blend a layer in, for both formats of a scene in one range.
pub(super) struct Merge {
    formats: [TextureFormat; 2],
    pipelines: [RenderPipeline; 2],
    /// Finds the pixels where the neighbours lie at other distances. It is the same for all layers.
    edges: RenderPipeline,
    layouts: [BindGroupLayout; 2],
    smooth: Sampler,
}
impl Merge {
    pub fn new(gpu: &Gpu, samples: u32, light: bool) -> Result<Self> {
        let device = &gpu.device;
        let source = ShaderSource::Wgsl(include_str!("halves.wgsl").into());
        let module = &device.create_shader_module(ShaderModuleDescriptor { label: Some("halves"), source });
        let picture = |binding, filterable| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::FRAGMENT,
            ty: BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable },
                view_dimension: TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler =
            BindGroupLayoutEntry { ty: BindingType::Sampler(SamplerBindingType::Filtering), ..picture(3, true) };
        let all = [picture(0, false), picture(1, true), picture(2, true), sampler];
        let layouts = [&all[..], &all[..1]].map(|entries| {
            device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("halves"), entries })
        });
        let make = |entry, layout, depth_stencil, count, target| {
            gpu.count_pipeline();
            let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("halves"),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some("halves"),
                layout: Some(&layout),
                vertex: VertexState {
                    module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil,
                multisample: MultisampleState { count, ..Default::default() },
                fragment: Some(FragmentState {
                    module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(target)],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let depth = DepthStencilState {
            format: materials::DEPTH,
            depth_write_enabled: Some(false),
            depth_compare: Some(CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        };
        let formats = super::Renderer::guest_formats(light);
        let pipelines = formats.map(|format| {
            let blend = Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING);
            let target = ColorTargetState { format, blend, write_mask: ColorWrites::ALL };
            make("fs", &layouts[0], Some(depth.clone()), samples, target)
        });
        let edges = make("fs_edges", &layouts[1], None, 1, EDGES.into());
        gpu.check()?;
        let smooth = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        Ok(Self { formats, pipelines, edges, layouts, smooth })
    }
}
const EDGES: TextureFormat = TextureFormat::R8Unorm;

/// The textures of one view for its layers.
pub(super) struct Halves {
    /// All layers. It is as high as one of the frames has needed.
    view: TextureView,
    height: u32,
    edges: TextureView,
    /// For the pipelines, and for the one that finds edges.
    groups: [BindGroup; 2],
}

impl ScenePass {
    pub(super) fn half_size(&self) -> [u32; 2] {
        [self.width.div_ceil(2), self.height.div_ceil(2)]
    }
    pub(super) fn make_halves(&mut self, gpu: &Gpu, merge: &Merge, steps: &[Step]) -> Result<()> {
        let half = self.half_size();
        let need = steps.iter().filter_map(|step| match step {
            Step::Layer { area, at, .. } => Some(at[1] + area.pixels(half, MARGIN)[3]),
            _ => None,
        });
        let need = need.max().unwrap_or(0);
        if self.halves.as_ref().map_or(0, |halves| halves.height) >= need {
            return Ok(());
        }
        // Not again for each line that a cloud grows.
        let height = need.next_multiple_of(half[1]);
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let texture = |label, [width, height]: [u32; 2], format| {
            let size = Extent3d { width, height, depth_or_array_layers: 1 };
            agentengine_gpu::texture(&gpu.device, label, size, format, 1, usage).create_view(&Default::default())
        };
        let view = texture("half layers", [2 * half[0], height], materials::HALF);
        let edges = texture("half edges", [self.width, self.height], EDGES);
        let resources = [
            BindingResource::TextureView(&self.behind_depth),
            BindingResource::TextureView(&view),
            BindingResource::TextureView(&edges),
            BindingResource::Sampler(&merge.smooth),
        ];
        let entries: Vec<_> =
            (0..).zip(resources).map(|(binding, resource)| BindGroupEntry { binding, resource }).collect();
        let group = |layout, entries| {
            gpu.device.create_bind_group(&BindGroupDescriptor { label: Some("half layers"), layout, entries })
        };
        let groups = [group(&merge.layouts[0], &entries), group(&merge.layouts[1], &entries[..1])];
        self.halves = Some(Halves { view, height, edges, groups });
        Ok(())
    }

    /// All layers, after the solid scene.
    pub(super) fn draw_halves(&self, graph: &mut Graph, guest: &dyn Guest, merge: &Merge, steps: &[Step]) {
        let Some(halves) = self.halves.as_ref().filter(|_| steps.iter().any(|s| matches!(s, Step::Layer { .. })))
        else {
            return;
        };
        {
            let target = super::target(&halves.edges, LoadOp::Clear(Color::BLACK));
            let mut pass = graph.render("half edges", &[Some(target)], None);
            pass.set_pipeline(&merge.edges);
            pass.set_bind_group(0, &halves.groups[1], &[]);
            pass.draw(0..3, 0..1);
        }
        let clear = super::target(&halves.view, LoadOp::Clear(Color::TRANSPARENT));
        let mut pass = graph.render("half layers", &[Some(clear)], None);
        self.shared(&mut pass);
        pass.set_bind_group(3, &self.behind_group, &[]);
        for step in steps {
            let Step::Layer { offers, area, at } = step else { continue };
            let [x, y, w, h] = area.pixels(self.half_size(), MARGIN);
            pass.set_scissor_rect(at[0], at[1], w, h);
            let (x, y) = (at[0] as f32 - x as f32, at[1] as f32 - y as f32);
            // With an odd number of pixels the last half pixel is only half there.
            pass.set_viewport(x, y, self.width as f32 * 0.5, self.height as f32 * 0.5, 0., 1.);
            offers.iter().for_each(|offer| guest.draw_half(&mut pass, *offer));
        }
    }

    /// Blend one layer over the scene.
    pub(super) fn merge(&self, pass: &mut RenderPass, merge: &Merge, area: &Area, at: [u32; 2]) {
        let format = materials::screen(&self.batch.environment);
        let index = usize::from(format != merge.formats[0]);
        let Some(halves) = &self.halves else { return };
        let (w, h) = (self.width, self.height);
        pass.set_pipeline(&merge.pipelines[index]);
        pass.set_bind_group(0, &halves.groups[0], &[]);
        // Everything in the layer is behind this depth, and so is no sample that is covered by something before it.
        pass.set_viewport(0., 0., w as f32, h as f32, area.near, area.near);
        let [x, y, wide, high] = area.pixels([w, h], MARGIN);
        pass.set_scissor_rect(x, y, wide, high);
        // The way from the pixel of a small picture to its place in the texture goes to the shader as a number.
        let own = area.pixels(self.half_size(), MARGIN);
        let way = |axis: usize| (at[axis] + 0x8000 - own[axis]) & 0xffff;
        let way = way(0) | way(1) << 16;
        pass.draw(0..3, way..way + 1);
        pass.set_viewport(0., 0., w as f32, h as f32, 0., 1.);
        pass.set_scissor_rect(0, 0, w, h);
        self.shared(pass);
        pass.set_bind_group(3, &self.behind_group, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(offer: usize, [left, right]: [f32; 2], half: f32) -> Part {
        let area = Area { sides: [left, -1., right, 1.], near: 0.1 * offer as f32 };
        Part { step: Step::Offer(offer), area, body: area, half }
    }
    fn layers(steps: &[Step]) -> Vec<(Vec<usize>, bool)> {
        steps
            .iter()
            .map(|step| match step {
                Step::Offer(offer) => (vec![*offer], false),
                Step::Layer { offers, .. } => (offers.clone(), true),
                Step::Calls(_) => (Vec::new(), false),
            })
            .collect()
    }

    #[test]
    fn what_covers_what_stays() {
        // On the left smoke, fire and smoke, and on the right only smoke, which goes into the layer in front.
        let list =
            [([-1., 0.], 9.), ([-0.9, -0.1], 0.), ([0.1, 1.], 9.), ([-1., 0.], 9.), ([0.1, 1.], 9.), ([0.5, 1.], 0.)];
        let parts = || (0..).zip(list).map(|(i, (sides, half))| part(i, sides, half)).collect::<Vec<_>>();
        let steps = split(parts(), [960, 540]);
        let own = |offers: &[usize], layer| (offers.to_vec(), layer);
        assert_eq!(layers(&steps), [own(&[0], true), own(&[1], false), own(&[2, 3, 4], true), own(&[5], false)]);
        // Something of the scene in between is in front of what is behind it, wherever that is.
        let mut parts = parts();
        parts.insert(3, Part { step: Step::Calls(0..1), area: Area::WHOLE, body: Area::WHOLE, half: 0. });
        let steps = layers(&split(parts, [960, 540]));
        let calls = steps.iter().position(|(offers, _)| offers.is_empty()).expect("it is there");
        let at = |offer| steps.iter().position(|(offers, _)| offers.contains(&offer)).expect("it is there");
        assert!([0, 1, 2].into_iter().all(|i| at(i) < calls) && [3, 4, 5].into_iter().all(|i| at(i) > calls));
    }

    #[test]
    fn layers_that_are_worth_little_or_have_no_room_are_drawn_in_full() {
        let steps = split(vec![part(0, [-1., 1.], 0.9), part(1, [-1., 1.], 0.), part(2, [-1., 1.], 1.1)], [960, 540]);
        assert_eq!(layers(&steps).iter().map(|(_, layer)| *layer).collect::<Vec<_>>(), [false, false, true]);
        let many = (0..60).map(|i| part(i, [-1., 1.], if i % 2 == 0 { 9. } else { 0. })).collect();
        let steps = split(many, [960, 540]);
        let mut places = Vec::new();
        for step in &steps {
            if let Step::Layer { area, at, .. } = step {
                let [.., w, h] = area.pixels([960, 540], MARGIN);
                assert!(at[0] + w <= 1920 && at[1] + h <= 8192 && w * h > 0);
                assert!(places.iter().all(|old| old != at));
                places.push(*at);
            }
        }
        // The nearest of all.
        assert!(places.len() == PICTURES as usize && matches!(steps[59 - 1], Step::Layer { .. }), "{steps:?}");
        assert_eq!(steps.len(), 60);
    }
}
