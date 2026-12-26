//! Light that spreads in the lens and in the film before the curve, see `bloom.wgsl`, `include/bloom.wgsl` and
//! [`Bloom`].
//!
//! The picture gets smaller level by level, and on the way back all levels are added up in the same texture. Every step
//! hands on all of its light, and a pixel gives away as much as the others get from it. So a picture with bloom is as
//! bright as one without.
use super::{Gpu, Graph, Result, ScenePass, materials::HALF, materials::Programs, target};
use crate::Bloom;
use agentengine_gpu::{Pipeline, Pipelines, wgpu::*};
use std::{path::Path, sync::Arc};

/// The levels that a picture with 1080 rows has, all with the same part of the light. The last is so wide that a light
/// reaches a quarter of the height.
const LEVELS: f32 = 7.;
/// Light that goes through the film comes back from behind it, a little beside its place. The layer for red gets most of
/// it. That is a hundredth of the height, which the third level has.
const FILM: [f32; 3] = [0.16, 0.045, 0.006];
const FILM_LEVEL: f32 = 3.;

/// The pipelines, made once for all views.
pub struct Tools {
    first: RenderPipeline,
    next: RenderPipeline,
    up: RenderPipeline,
}

impl Tools {
    fn new(gpu: &Gpu, shaders: &Path, layout: &BindGroupLayout) -> Result<Self> {
        let path = shaders.join("bloom.wgsl");
        let layout = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("bloom"),
            bind_group_layouts: &[Some(layout)],
            immediate_size: 0,
        });
        // The constant says how much of the sum is this level. Its alpha has another meaning, see the shader.
        let sum = BlendComponent {
            src_factor: BlendFactor::OneMinusConstant,
            dst_factor: BlendFactor::Constant,
            operation: BlendOperation::Add,
        };
        let sum = BlendState { color: sum, alpha: BlendComponent::REPLACE };
        let mut list = Pipelines::default();
        for (name, pixel, blend, write_mask) in [
            ("first", "fs", None, ColorWrites::ALL),
            ("next", "fs_next", None, ColorWrites::ALL),
            ("up", "fs_up", Some(sum), ColorWrites::COLOR),
        ] {
            let layout = layout.clone();
            list.declare(name, &path, move |device, module, cache| {
                Pipeline::Render(device.create_render_pipeline(&RenderPipelineDescriptor {
                    label: Some("bloom"),
                    layout: Some(&layout),
                    vertex: VertexState {
                        module,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(FragmentState {
                        module,
                        entry_point: Some(pixel),
                        compilation_options: Default::default(),
                        targets: &[Some(ColorTargetState { format: HALF, blend, write_mask })],
                    }),
                    multiview_mask: None,
                    cache,
                }))
            })?;
        }
        list.load(gpu)?;
        let get = |name| -> Result<_> {
            match list.get(name)? {
                Pipeline::Render(pipeline) => Ok(pipeline.clone()),
                Pipeline::Compute(_) => unreachable!(),
            }
        };
        Ok(Self { first: get("first")?, next: get("next")?, up: get("up")? })
    }
}

impl Programs {
    /// The pipelines, made now if they are missing and it is not too late.
    pub fn bloom(&mut self, gpu: &Gpu, shaders: &Path, layout: &BindGroupLayout) -> Result<Arc<Tools>> {
        if let Some(tools) = &self.bloom {
            return Ok(tools.clone());
        }
        if self.sealed {
            return Err(agentengine_core::Fault::new("Unloaded bloom in play")
                .fix("Give a View with bloom to Renderer::preload_with before finish_loading."));
        }
        let tools = Arc::new(Tools::new(gpu, shaders, layout)?);
        self.bloom = Some(tools.clone());
        Ok(tools)
    }
}

/// How much of each level the picture gets, for red, green and blue and from the finest on, in a view with so many rows.
///
/// A level counts by its size in the whole picture. So light spreads equally far in every resolution and in a part of a
/// picture: with more rows there are more levels, and the finest fade out. What would spread by less than a pixel stays
/// where it is.
fn shares(bloom: &Bloom, rows: u32) -> Vec<[f32; 3]> {
    let fit = (rows as f32 / bloom.part / 1080.).log2();
    let lens = |level: f32| level.min(LEVELS + 1. - level).clamp(0., 1.);
    let film = |level: f32| (1. - (level - FILM_LEVEL).abs() / 2.).max(0.) / 2.;
    // Also of levels finer than a pixel.
    let whole: f32 = (0..=LEVELS as i32 + 1).map(|level| lens(level as f32 - fit.rem_euclid(1.))).sum();
    let count = (LEVELS + fit).ceil().clamp(1., 14.) as u32;
    let share = |level: u32| {
        let level = level as f32 - fit;
        FILM.map(|film_part| {
            let red = film_part * bloom.halation;
            bloom.strength * lens(level) / whole * (1. - red) + red * film(level)
        })
    };
    (1..=count).map(share).collect()
}

/// The levels of one view.
pub struct Levels {
    views: Vec<TextureView>,
    /// What a level is made of on the way down, and its next one on the way up.
    down: Vec<BindGroup>,
    up: Vec<BindGroup>,
    /// Takes the place of `ScenePass::screen_group`.
    pub lens: BindGroup,
    /// How much of the sum so far is each level, on the way up.
    parts: Vec<[f32; 3]>,
    tools: Arc<Tools>,
}

impl Levels {
    fn new(gpu: &Gpu, pass: &ScenePass, tools: Arc<Tools>, count: u32) -> Self {
        // Every level is half of the one before to the pixel, or light would move to a side from level to level. So the
        // first has more pixels than the picture needs.
        let even = 1 << (count - 1);
        let [width, height] = [pass.width, pass.height].map(|size| size.div_ceil(2).next_multiple_of(even));
        let texture = gpu.device.create_texture(&TextureDescriptor {
            label: Some("bloom"),
            size: Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: count,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: HALF,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let level = |base_mip_level| {
            let one = TextureViewDescriptor { base_mip_level, mip_level_count: Some(1), ..Default::default() };
            texture.create_view(&one)
        };
        let views: Vec<_> = (0..count).map(level).collect();
        let bind = |layout, second| {
            let entry = |binding, resource| BindGroupEntry { binding, resource };
            move |first| {
                let entries = [entry(0, BindingResource::TextureView(first)), entry(1, second)];
                gpu.device.create_bind_group(&BindGroupDescriptor { label: Some("bloom"), layout, entries: &entries })
            }
        };
        let [blur, early] = &pass.blur_layouts;
        let read = |view| bind(blur, BindingResource::Sampler(&pass.samplers[2]))(view);
        let down = [&pass.screen[0]].into_iter().chain(&views[..views.len() - 1]).map(read).collect();
        let up = views[1..].iter().map(read).collect();
        let picture = pass.screen[0].texture().create_view(&Default::default());
        let lens = bind(early, BindingResource::TextureView(&views[0]))(&picture);
        Self { views, down, up, lens, parts: Vec::new(), tools }
    }
}

impl ScenePass {
    /// Make the levels that this view needs now, or let go of them. Returns how much of each color leaves its place.
    pub(super) fn bloom(&mut self, gpu: &Gpu, wanted: Option<(&Bloom, &Arc<Tools>)>) -> [f32; 3] {
        let Some((bloom, tools)) = wanted else {
            self.bloom = None;
            return [0.; 3];
        };
        let shares = shares(bloom, self.height);
        let known = |old: &Levels| old.views.len() == shares.len() && Arc::ptr_eq(&old.tools, tools);
        if !self.bloom.as_ref().is_some_and(known) {
            self.bloom = Some(Levels::new(gpu, self, tools.clone(), shares.len() as u32));
        }
        // From the widest on: the sum of all so far, and which part of it is new.
        let mut sum = [0.; 3];
        let mut parts: Vec<_> = shares
            .iter()
            .rev()
            .map(|share| {
                std::array::from_fn(|i| {
                    sum[i] += share[i];
                    if sum[i] > 0. { share[i] / sum[i] } else { 1. }
                })
            })
            .collect();
        parts.reverse();
        if let Some(levels) = &mut self.bloom {
            levels.parts = parts;
        }
        sum
    }
    pub(super) fn spread(&self, graph: &mut Graph) {
        let Some(Levels { views, down, up, parts, tools, .. }) = &self.bloom else { return };
        if self.skips("bloom") {
            graph.render("bloom", &[Some(target(&views[0], LoadOp::Clear(Color::BLACK)))], None);
            return;
        }
        for (i, (view, group)) in views.iter().zip(down).enumerate() {
            let mut pass = graph.render("bloom", &[Some(target(view, LoadOp::Clear(Color::BLACK)))], None);
            pass.set_pipeline(if i == 0 { &tools.first } else { &tools.next });
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        for ((view, group), part) in views.iter().zip(up).zip(parts).rev() {
            let mut pass = graph.render("bloom", &[Some(target(view, LoadOp::Load))], None);
            pass.set_pipeline(&tools.up);
            let [r, g, b] = part.map(f64::from);
            pass.set_blend_constant(Color { r, g, b, a: 1. });
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

#[test]
fn light_spreads_equally_far_in_every_resolution() {
    let all = |rows, part| shares(&Bloom { strength: 1., halation: 0., part }, rows);
    let sum = |shares: &[[f32; 3]]| shares.iter().map(|share| share[0]).sum::<f32>();
    let usual = all(1080, 1.);
    assert!(usual.len() == 7 && (sum(&usual) - 1.).abs() < 1e-5, "{usual:?}");
    let twice = all(2160, 1.);
    assert!(twice.len() == 8 && twice[0][0] < 1e-6, "{twice:?}");
    assert!(usual.iter().zip(&twice[1..]).all(|(a, b)| (a[0] - b[0]).abs() < 1e-5));
    // Rows of a part that is drawn twice as large.
    assert_eq!(all(540, 0.25), twice);
    // Nothing jumps while a window is made larger.
    for rows in 200..2400 {
        let [a, b] = [rows, rows + 1].map(|rows| all(rows, 1.));
        let apart = b.iter().enumerate().map(|(i, b)| (b[0] - a.get(i).map_or(0., |a| a[0])).abs()).fold(0., f32::max);
        assert!(apart < 0.01 && sum(&a) < 1.0001, "{rows}: {a:?} {b:?}");
    }
    let red = shares(&Bloom { strength: 1., halation: 1., part: 1. }, 1080);
    let sums = [0, 1, 2].map(|i| red.iter().map(|share| share[i]).sum::<f32>());
    assert!(sums.iter().all(|sum| *sum <= 1.0001), "nobody can give away more than there is: {sums:?}");
}
