//! A lens that is sharp at one distance, see `include/focus.wgsl` and [`Focus`].
//!
//! The picture is taken apart at half the size into what is behind the focus and what is before it. Both are blurred and
//! laid over the sharp picture. So this comes after everything of the scene and before its light spreads as bloom.
use super::{
    Gpu, Graph, Plan, Result, ScenePass, View, at, depth,
    guest::Visit,
    halves::Step as Drawn,
    materials::{DEPTH, HALF, Layouts, Materials, Programs, TargetKey, depth_state, holds_light},
    passes::{DEPTH_SHOWN, DEPTHS, depth_of},
    target,
};
use crate::Focus;
use agentengine_core::{Fault, jobs};
use agentengine_gpu::{Pipeline, Pipelines, wgpu::*};
use std::{collections::HashMap, path::Path, sync::Arc};

/// For the camera at half size, which only this asks for a value.
pub const SHOWN: u32 = DEPTH_SHOWN;

/// The largest radius of a disc in parts of the height of the picture. A larger one needs more looks to stay smooth.
const LIMIT: f64 = 0.035;
/// `RINGS` and `TILE` in the shader.
const RINGS: f64 = 3.;
const TILE: u32 = 16;
const SIZES: TextureFormat = TextureFormat::Rg16Float;
const REACH: TextureFormat = TextureFormat::R16Float;

/// The bindings of each step, by their number in the shader.
const SOLID: &[u32] = &[2];
const SPLIT: &[u32] = &[0, 1, 2, 3, 8];
const SMALLER: &[u32] = &[1, 4, 5, 6];
const TILES: &[u32] = &[1, 5, 6];
const CARRY: &[u32] = &[0, 7];
const BLUR: &[u32] = &[0, 1, 4, 5, 6, 7];
const JOIN: &[u32] = &[0, 1, 2, 3, 4, 5, 8];

struct Step {
    pipeline: RenderPipeline,
    bindings: &'static [u32],
    layout: BindGroupLayout,
}

/// The pipelines for one format of the picture, and for a depth with one sample or with several. Made once for all views.
pub struct Tools {
    solid: Step,
    split: Step,
    smaller: Step,
    tiles: Step,
    carry: Step,
    blur: Step,
    join: Step,
}

impl Tools {
    fn new(gpu: &Gpu, shaders: &Path, (single, format): Needed) -> Result<Self> {
        let texture = |sample_type, multisampled| BindingType::Texture {
            sample_type,
            view_dimension: TextureViewDimension::D2,
            multisampled,
        };
        let entry = |&binding: &u32| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::FRAGMENT,
            ty: match binding {
                0 => BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                1 => BindingType::Sampler(SamplerBindingType::Filtering),
                2 => texture(TextureSampleType::Depth, !single),
                _ => texture(TextureSampleType::Float { filterable: true }, false),
            },
            count: None,
        };
        let light = f64::from(u8::from(holds_light(format)));
        let own = [format];
        let steps = [
            ("fs_solid", SOLID, &[DEPTHS][..]),
            ("fs_split", SPLIT, &[HALF, HALF, SIZES]),
            ("fs_smaller", SMALLER, &[HALF, HALF, SIZES]),
            ("fs_tiles", TILES, &[REACH]),
            ("fs_carry", CARRY, &[REACH]),
            ("fs_blur", BLUR, &[HALF, HALF]),
            ("fs_join", JOIN, &own),
        ];
        let file = if single { "focus_single.wgsl" } else { "focus.wgsl" };
        let mut list = Pipelines::default();
        let mut made = Vec::new();
        for (pixel, bindings, formats) in steps {
            let entries: Vec<_> = bindings.iter().map(entry).collect();
            let layout = gpu
                .device
                .create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("focus"), entries: &entries });
            let whole = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("focus"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let (blend, write_mask) = match pixel {
                "fs_solid" => (None, ColorWrites::empty()),
                // The alpha of a background that one can see through stays as it is.
                "fs_join" => (Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING), ColorWrites::COLOR),
                _ => (None, ColorWrites::ALL),
            };
            let depth = (pixel == "fs_solid").then(|| depth_state(DEPTH, true, false));
            let targets: Vec<_> =
                formats.iter().map(|&format| Some(ColorTargetState { format, blend, write_mask })).collect();
            list.declare(pixel, shaders.join(file), move |device, module, cache| {
                let constants = [("SCENE_LIGHT", light)];
                Pipeline::Render(device.create_render_pipeline(&RenderPipelineDescriptor {
                    label: Some(pixel),
                    layout: Some(&whole),
                    vertex: VertexState {
                        module,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: Default::default(),
                    depth_stencil: depth.clone(),
                    multisample: Default::default(),
                    fragment: Some(FragmentState {
                        module,
                        entry_point: Some(pixel),
                        compilation_options: PipelineCompilationOptions { constants: &constants, ..Default::default() },
                        targets: &targets,
                    }),
                    multiview_mask: None,
                    cache,
                }))
            })?;
            made.push((pixel, bindings, layout));
        }
        list.load(gpu)?;
        let mut steps = made.into_iter();
        let mut next = || -> Result<Step> {
            let (pixel, bindings, layout) = steps.next().expect("one for each `next` below");
            match list.get(pixel)? {
                Pipeline::Render(pipeline) => Ok(Step { pipeline: pipeline.clone(), bindings, layout }),
                Pipeline::Compute(_) => unreachable!(),
            }
        };
        Ok(Self {
            solid: next()?,
            split: next()?,
            smaller: next()?,
            tiles: next()?,
            carry: next()?,
            blur: next()?,
            join: next()?,
        })
    }
}

/// What the views with a focus needed so far.
#[derive(Clone, Default)]
pub struct Made {
    tools: Vec<(Needed, Arc<Tools>)>,
    /// For the kinds of `Materials` with this target that blend, see [`depth_of`].
    depths: HashMap<TargetKey, Depths>,
}
/// Whether a pixel of the depth has only one sample, and the format of the picture.
type Needed = (bool, TextureFormat);
fn needed((samples, format, _): TargetKey) -> Needed {
    (samples == 1, format)
}
type Depths = Arc<HashMap<usize, Option<RenderPipeline>>>;
/// What one view needs of it.
pub type Wanted = (Arc<Tools>, Depths);

impl Made {
    pub fn has(&self, key: TargetKey) -> bool {
        self.tools.iter().any(|(known, _)| *known == needed(key))
    }
    /// Whether a view with this format had a focus, with any number of samples.
    pub fn has_format(&self, format: TextureFormat) -> bool {
        self.tools.iter().any(|((_, known), _)| *known == format)
    }
    pub fn for_samples(&self, samples: u32) -> Self {
        let depths = self.depths.iter().filter(|((count, ..), _)| *count == samples);
        Self { tools: self.tools.clone(), depths: depths.map(|(key, all)| (*key, all.clone())).collect() }
    }
    pub fn install(&mut self, compiled: Self) {
        for one in compiled.tools {
            if !self.tools.iter().any(|(known, _)| *known == one.0) {
                self.tools.push(one);
            }
        }
        self.depths.extend(compiled.depths);
    }
    pub fn count(&self) -> usize {
        7 * self.tools.len() + self.depths.values().map(|all| all.values().flatten().count()).sum::<usize>()
    }
}

impl Programs {
    /// The pipelines for the materials of a view, or for all of this target. They are made now if they are missing and it
    /// is not too late.
    pub fn focus(
        &mut self,
        gpu: &Gpu,
        shaders: &Path,
        layouts: &Layouts,
        key: TargetKey,
        used: Option<&Materials>,
    ) -> Result<Wanted> {
        let all = self.loaded.get(&key).map_or(&[][..], |materials| &materials.kinds);
        let kinds: Vec<_> = match used {
            Some(materials) => materials.bound.iter().flatten().map(|bound| bound.kind).collect(),
            None => (0..all.len()).collect(),
        };
        let is_known = self.focus.has(key);
        let depths = self.focus.depths.entry(key).or_default();
        let mut missing: Vec<_> = kinds.into_iter().filter(|kind| !depths.contains_key(kind)).collect();
        missing.sort_unstable();
        missing.dedup();
        if self.sealed && !(is_known && missing.is_empty()) {
            return Err(Fault::new("Unloaded focus in play").fix(
                "Give a View with a focus to Renderer::preload_with, together with a scene that has its materials, before \
                 finish_loading.",
            ));
        }
        if !is_known {
            self.focus.tools.push((needed(key), Arc::new(Tools::new(gpu, shaders, needed(key))?)));
        }
        if !missing.is_empty() {
            let recipes: Vec<_> = missing.iter().map(|&kind| depth_of(gpu, layouts, key, &all[kind])).collect();
            let made = jobs::map(&recipes, |recipe| {
                recipe.as_ref().map(|recipe| {
                    gpu.count_pipeline();
                    recipe.build(gpu)
                })
            });
            gpu.check()?;
            Arc::make_mut(depths).extend(missing.into_iter().zip(made));
        }
        let depths = depths.clone();
        let tools = self.focus.tools.iter().find(|(known, _)| *known == needed(key)).map(|(_, tools)| tools.clone());
        Ok((tools.expect("made above"), depths))
    }
}

/// `Focus` in the shader for a view with so many rows: the size of a disc in pixels of half the size, as a number and a
/// factor of the depth, and the largest one.
fn numbers(focus: &Focus, view: &View, rows: u32) -> [f32; 4] {
    let half_rows = f64::from(rows) / 2.;
    // A lens with this opening throws a point at distance z apart by opening * |1 - z / distance|, seen from there.
    let scale = half_rows * f64::from(focus.opening) / (4. * view.height);
    let (near, far) = (view.near, view.far);
    [
        (scale * (1. / f64::from(focus.distance) - 1. / far)) as f32,
        (-scale * (far - near) / (near * far)) as f32,
        (LIMIT * half_rows / f64::from(focus.part)) as f32,
        0.,
    ]
}

/// The pictures of one view.
pub struct Blur {
    tools: Arc<Tools>,
    /// For what blends in this view.
    depths: Depths,
    levels: u32,
    /// See [`numbers`], and the last one says whether there are veils.
    numbers: [f32; 4],
    uniform: Buffer,
    /// The depth of what one can see through, mixed by how much of a pixel it covers, and that.
    veils: TextureView,
    /// What is behind the focus, what is before it, and the size of that, from the first level on.
    layers: Vec<[TextureView; 3]>,
    reach: [TextureView; 2],
    blurred: [TextureView; 2],
    solid: BindGroup,
    split: BindGroup,
    smaller: Vec<BindGroup>,
    tiles: BindGroup,
    carry: BindGroup,
    blur: BindGroup,
    join: BindGroup,
}

impl Blur {
    fn new(gpu: &Gpu, pass: &ScenePass, (tools, depths): Wanted, levels: u32) -> Self {
        let device = &gpu.device;
        let make = |label, [width, height]: [u32; 2], format, mip_level_count| {
            device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let all = |texture: &Texture| texture.create_view(&Default::default());
        let veils = all(&make("depth of veils", pass.half_size(), DEPTHS, 1));
        // Every level and the tiles end with a whole pixel, or the discs would not be round what they come from.
        let even = TILE.max(1 << (levels - 1));
        let half = [pass.width, pass.height].map(|size| size.div_ceil(2).next_multiple_of(even));
        let textures =
            [("far", HALF), ("near", HALF), ("sizes", SIZES)].map(|(label, format)| make(label, half, format, levels));
        let layers: Vec<_> = (0..levels)
            .map(|base_mip_level| {
                let one = TextureViewDescriptor { base_mip_level, mip_level_count: Some(1), ..Default::default() };
                textures.each_ref().map(|texture| texture.create_view(&one))
            })
            .collect();
        let tiles = half.map(|size| size / TILE);
        let reach = ["reach of a tile", "reach"].map(|label| all(&make(label, tiles, REACH, 1)));
        let blurred = ["blurred far", "blurred near"].map(|label| all(&make(label, half, HALF, 1)));
        let uniform = device.create_buffer(&BufferDescriptor {
            label: Some("focus"),
            size: size_of::<[f32; 4]>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = |step: &Step, views: &[&TextureView]| {
            let mut views = views.iter();
            let entries: Vec<_> = step
                .bindings
                .iter()
                .map(|&binding| match binding {
                    0 => BindGroupEntry { binding, resource: uniform.as_entire_binding() },
                    // Between the pixels and the levels.
                    1 => BindGroupEntry { binding, resource: BindingResource::Sampler(&pass.samplers[6]) },
                    _ => at(binding, views.next().expect("a picture for each binding")),
                })
                .collect();
            device.create_bind_group(&BindGroupDescriptor {
                label: Some("focus"),
                layout: &step.layout,
                entries: &entries,
            })
        };
        let [far, near, sizes] = &textures.each_ref().map(all);
        let smaller = layers[..layers.len() - 1].iter().map(|[a, b, c]| group(&tools.smaller, &[a, b, c])).collect();
        Self {
            solid: group(&tools.solid, &[&pass.depth]),
            split: group(&tools.split, &[&pass.depth, &pass.screen[0], &veils]),
            smaller,
            tiles: group(&tools.tiles, &[&layers[2][1], &layers[2][2]]),
            carry: group(&tools.carry, &[&reach[0]]),
            blur: group(&tools.blur, &[far, near, sizes, &reach[1]]),
            join: group(&tools.join, &[&pass.depth, far, &blurred[0], &blurred[1], &veils]),
            tools,
            depths,
            levels,
            numbers: [0.; 4],
            uniform,
            veils,
            layers,
            reach,
            blurred,
        }
    }
}

impl ScenePass {
    /// Make the pictures that this view needs now, or let go of them.
    pub(super) fn focus(&mut self, gpu: &Gpu, view: &View, wanted: Option<(&Focus, Wanted)>) {
        // Lines that never meet have no lens that could be sharp at one distance.
        let Some((focus, wanted)) = wanted.filter(|(focus, _)| focus.opening > 0. && !view.parallel) else {
            self.focus = None;
            return;
        };
        let numbers = numbers(focus, view, self.height);
        let levels = (f64::from(numbers[2]) / (RINGS + 0.5)).log2().ceil().max(2.) as u32 + 1;
        match &mut self.focus {
            Some(blur) if blur.levels == levels && Arc::ptr_eq(&blur.tools, &wanted.0) => blur.depths = wanted.1,
            _ => self.focus = Some(Blur::new(gpu, self, wanted, levels)),
        }
        if let Some(blur) = &mut self.focus {
            blur.numbers = numbers;
        }
    }
    /// Once it is known what is drawn. Without anything that one can see through there is nothing to ask for its depth.
    pub(super) fn focus_on(&mut self, gpu: &Gpu, plan: &Plan, visit: &Visit) {
        let Some(blur) = &mut self.focus else { return };
        let has_depth = |call: &super::Call| matches!(blur.depths.get(&call.kind), Some(Some(_)));
        let is_veiled = visit.guest.is_some_and(|_| !visit.steps.is_empty()) || plan.transparent.iter().any(has_depth);
        blur.numbers[3] = f32::from(u8::from(is_veiled));
        gpu.queue.write_buffer(&blur.uniform, 0, bytemuck::cast_slice(&blur.numbers));
    }
    pub(super) fn blur_by_distance(&self, graph: &mut Graph, plan: &Plan, visit: &Visit) {
        let Some(blur) = self.focus.as_ref().filter(|_| !self.skips("focus")) else { return };
        let tools = &blur.tools;
        let new = LoadOp::Clear(Color::TRANSPARENT);
        if blur.numbers[3] > 0. {
            let solid = depth(&self.early[1], LoadOp::Clear(0.), StoreOp::Discard);
            let mut pass = graph.render("focus depth", &[Some(target(&blur.veils, new))], Some(solid));
            pass.set_viewport(0., 0., self.width as f32 * 0.5, self.height as f32 * 0.5, 0., 1.);
            pass.set_pipeline(&tools.solid.pipeline);
            pass.set_bind_group(0, &blur.solid, &[]);
            pass.draw(0..3, 0..1);
            self.veils(&mut pass, blur, plan, visit);
        }
        let mut draw = |step: &Step, group, views: &[&TextureView], load| {
            let targets: Vec<_> = views.iter().map(|view| Some(target(view, load))).collect();
            let mut pass = graph.render("focus", &targets, None);
            pass.set_pipeline(&step.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        };
        let [first, rest @ ..] = &blur.layers[..] else { return };
        draw(&tools.split, &blur.split, &first.each_ref(), new);
        for (level, group) in rest.iter().zip(&blur.smaller) {
            draw(&tools.smaller, group, &level.each_ref(), new);
        }
        draw(&tools.tiles, &blur.tiles, &[&blur.reach[0]], new);
        draw(&tools.carry, &blur.carry, &[&blur.reach[1]], new);
        draw(&tools.blur, &blur.blur, &blur.blurred.each_ref(), new);
        draw(&tools.join, &blur.join, &[&self.screen[0]], LoadOp::Load);
    }
    /// Once more what blends, from far to near, but only its depth.
    fn veils(&self, pass: &mut RenderPass, blur: &Blur, plan: &Plan, visit: &Visit) {
        let begin = |pass: &mut RenderPass| {
            self.shared(pass);
            pass.set_bind_group(0, &self.frame_groups[4], &[]);
        };
        let calls = |pass: &mut RenderPass, calls: &[super::Call]| {
            for call in calls {
                let Some(Some(pipeline)) = blur.depths.get(&call.kind) else { continue };
                pass.set_pipeline(pipeline);
                self.material(pass, call);
                self.world.bind(pass, call.page);
                self.issue(pass, call);
            }
        };
        begin(pass);
        let Some(guest) = visit.guest.filter(|_| !visit.steps.is_empty()) else {
            return calls(pass, &plan.transparent);
        };
        for step in &visit.steps {
            let offers = match step {
                Drawn::Calls(range) => {
                    calls(pass, &plan.transparent[range.clone()]);
                    continue;
                }
                Drawn::Offer(offer) => std::slice::from_ref(offer),
                Drawn::Layer { offers, .. } => offers,
            };
            pass.set_bind_group(3, &self.behind_group, &[]);
            for offer in offers {
                guest.draw_depth(pass, *offer);
            }
            begin(pass);
        }
    }
}
