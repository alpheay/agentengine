//! All pipelines. They are made at once, so that nothing is compiled while a game runs.
use super::Instance;
use super::lamps::Edge;
use agentengine_core::Result;
use agentengine_gpu::{Gpu, Pipeline, Pipelines};
use wgpu::*;

/// Of light, and the pictures that light falls on.
pub(crate) const LIGHT: TextureFormat = TextureFormat::Rgba16Float;
pub(crate) const COLOR: TextureFormat = TextureFormat::Rgba8Unorm;
pub(crate) const SHADOW: TextureFormat = TextureFormat::Depth32Float;

pub(crate) struct Layouts {
    /// The buffers of a slot, and the textures with images and letters.
    pub scene: BindGroupLayout,
    pub art: BindGroupLayout,
    pub shadow: BindGroupLayout,
    pub lamps: BindGroupLayout,
    pub finish: BindGroupLayout,
    pub paste: BindGroupLayout,
}

pub(crate) struct Pipes {
    pub layouts: Layouts,
    /// By `[lit][plain][blend]`.
    quads: Vec<RenderPipeline>,
    pub shadow: RenderPipeline,
    pub lamp: RenderPipeline,
    pub finish: RenderPipeline,
    pub paste: RenderPipeline,
}

const OVER: BlendState = BlendState::PREMULTIPLIED_ALPHA_BLENDING;
/// The alpha of the target stays.
const KEEP: BlendComponent =
    BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::One, operation: BlendOperation::Add };
const fn colors(src_factor: BlendFactor, dst_factor: BlendFactor) -> BlendState {
    let color = BlendComponent { src_factor, dst_factor, operation: BlendOperation::Add };
    BlendState { color, alpha: KEEP }
}

impl Layouts {
    fn new(device: &Device) -> Self {
        let layout = |label: &str, entries: &[(ShaderStages, BindingType)]| {
            let entry = |(binding, (visibility, ty)): (usize, &(ShaderStages, BindingType))| BindGroupLayoutEntry {
                binding: binding as u32,
                visibility: *visibility,
                ty: *ty,
                count: None,
            };
            // A type that is never used stands for a number that is left out.
            let entries: Vec<_> = entries.iter().enumerate().filter(|(_, e)| !e.0.is_empty()).map(entry).collect();
            device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some(label), entries: &entries })
        };
        let buffer = |ty| BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let uniform = buffer(BufferBindingType::Uniform);
        let storage = buffer(BufferBindingType::Storage { read_only: true });
        let image = |filterable: bool, view_dimension| BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable },
            view_dimension,
            multisampled: false,
        };
        let depth = BindingType::Texture {
            sample_type: TextureSampleType::Depth,
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        };
        let (both, vertex, pixel) = (ShaderStages::VERTEX_FRAGMENT, ShaderStages::VERTEX, ShaderStages::FRAGMENT);
        let gap = (ShaderStages::NONE, uniform);
        let (pages, flat) = (image(true, TextureViewDimension::D2Array), image(false, TextureViewDimension::D2));
        let sampler = BindingType::Sampler(SamplerBindingType::Filtering);
        Self {
            scene: layout(
                "flat scene",
                &[
                    (both, uniform),
                    (both, storage),
                    (pixel, storage),
                    (pixel, storage),
                    (pixel, storage),
                    (pixel, storage),
                    (pixel, storage),
                ],
            ),
            art: layout("flat art", &[(pixel, pages), (pixel, pages), (pixel, pages), (pixel, sampler)]),
            shadow: layout("flat shadows", &[(vertex, uniform)]),
            lamps: layout("lamps", &[(both, uniform), (both, storage), (pixel, flat), (pixel, depth)]),
            finish: layout(
                "light and colour",
                &[(pixel, uniform), gap, gap, gap, (pixel, flat), (pixel, flat), (pixel, flat)],
            ),
            paste: layout("paste", &[(pixel, uniform), (pixel, flat)]),
        }
    }
}

/// Whether the target turns light into colours itself.
pub(super) fn is_srgb(format: TextureFormat) -> bool {
    format.remove_srgb_suffix() != format
}

struct Recipe<'a> {
    name: String,
    file: &'static str,
    layouts: Vec<&'a BindGroupLayout>,
    entries: [&'static str; 2],
    buffers: Vec<VertexBufferLayout<'static>>,
    topology: PrimitiveTopology,
    targets: Vec<Option<ColorTargetState>>,
    depth: bool,
    constants: Vec<(&'static str, f64)>,
}

impl Pipes {
    pub fn new(gpu: &Gpu, format: TextureFormat) -> Result<Self> {
        let layouts = Layouts::new(&gpu.device);
        let linear = f64::from(u8::from(is_srgb(format)));
        let target = |format, blend, write_mask| Some(ColorTargetState { format, blend: Some(blend), write_mask });
        let all = ColorWrites::ALL;
        let quad = || VertexBufferLayout {
            array_stride: size_of::<Instance>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: const {
                &vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Uint16x4, 4 => Uint32,
                                    5 => Unorm8x4, 6 => Uint32]
            },
        };
        let edge = VertexBufferLayout {
            array_stride: size_of::<Edge>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: const { &vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32, 3 => Float32] },
        };
        let mut recipes = Vec::new();
        for lit in [false, true] {
            for plain in [false, true] {
                let multiply = colors(BlendFactor::Dst, BlendFactor::OneMinusSrcAlpha);
                let screen = colors(BlendFactor::One, BlendFactor::OneMinusSrc);
                for (i, blend) in [OVER, multiply, screen].into_iter().enumerate() {
                    let targets = if lit {
                        // What only tints has no surface of its own.
                        let surface = if i == 0 { all } else { ColorWrites::empty() };
                        vec![target(COLOR, blend, all), target(COLOR, OVER, surface), target(COLOR, blend, all)]
                    } else {
                        vec![target(format, blend, all)]
                    };
                    recipes.push(Recipe {
                        name: format!("sprites {lit} {plain} {i}"),
                        file: "sprite",
                        layouts: vec![&layouts.scene, &layouts.art],
                        entries: ["quad", if lit { "lit" } else { "direct" }],
                        buffers: vec![quad()],
                        topology: PrimitiveTopology::TriangleStrip,
                        targets,
                        depth: false,
                        constants: vec![("PLAIN", f64::from(u8::from(plain))), ("LINEAR", linear)],
                    });
                }
            }
        }
        let one = BlendComponent {
            src_factor: BlendFactor::One,
            dst_factor: BlendFactor::One,
            operation: BlendOperation::Add,
        };
        let whole = |name: &str, file, layout, entry, constants| Recipe {
            name: name.to_owned(),
            file,
            layouts: vec![layout],
            entries: ["all", entry],
            buffers: Vec::new(),
            topology: PrimitiveTopology::TriangleList,
            targets: vec![target(format, OVER, all)],
            depth: false,
            constants,
        };
        recipes.push(Recipe {
            name: "flat shadows".into(),
            file: "light",
            layouts: vec![&layouts.shadow],
            entries: ["shadow", "shadow_depth"],
            buffers: vec![edge],
            topology: PrimitiveTopology::TriangleList,
            targets: Vec::new(),
            depth: true,
            constants: Vec::new(),
        });
        recipes.push(Recipe {
            name: "lamps".into(),
            file: "light",
            layouts: vec![&layouts.lamps],
            entries: ["lamp", "shine"],
            buffers: Vec::new(),
            topology: PrimitiveTopology::TriangleStrip,
            targets: vec![target(LIGHT, BlendState { color: one, alpha: one }, all)],
            depth: false,
            constants: Vec::new(),
        });
        recipes.push(whole("light and colour", "light", &layouts.finish, "finish", vec![("LINEAR", linear)]));
        recipes.push(whole("paste", "paste", &layouts.paste, "paste", Vec::new()));

        let mut pipelines = Pipelines::default();
        let names: Vec<String> = recipes.iter().map(|recipe| recipe.name.clone()).collect();
        for recipe in recipes {
            declare(gpu, &mut pipelines, recipe)?;
        }
        pipelines.load(gpu)?;
        let mut made = Vec::new();
        for name in &names {
            let Pipeline::Render(pipeline) = pipelines.get(name)? else { unreachable!("all of them draw") };
            made.push(pipeline.clone());
        }
        let mut last = made.split_off(12).into_iter();
        let mut next = || last.next().expect("four follow the twelve");
        let (shadow, lamp, finish, paste) = (next(), next(), next(), next());
        Ok(Self { layouts, quads: made, shadow, lamp, finish, paste })
    }
    pub fn quads(&self, lit: bool, plain: bool, blend: u32) -> &RenderPipeline {
        &self.quads[usize::from(lit) * 6 + usize::from(plain) * 3 + blend as usize]
    }
}

fn declare(gpu: &Gpu, pipelines: &mut Pipelines, recipe: Recipe<'_>) -> Result<()> {
    let groups: Vec<_> = recipe.layouts.iter().map(|layout| Some(*layout)).collect();
    let layout = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some(&recipe.name),
        bind_group_layouts: &groups,
        immediate_size: 0,
    });
    let source = match recipe.file {
        "sprite" => include_str!("../../shaders/sprite.wgsl"),
        "light" => include_str!("../../shaders/light.wgsl"),
        _ => include_str!("../../shaders/paste.wgsl"),
    };
    let folder = agentengine_gpu::crate_folder(file!()).unwrap_or_default();
    let path = folder.join("shaders").join(recipe.file).with_extension("wgsl");
    let Recipe { name, entries, buffers, topology, targets, depth, constants, .. } = recipe;
    pipelines.declare_embedded(&name.clone(), path, source, move |device, module, cache| {
        let options = || PipelineCompilationOptions { constants: &constants, ..Default::default() };
        let buffers: Vec<_> = buffers.iter().cloned().map(Some).collect();
        Pipeline::Render(device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some(&name),
            layout: Some(&layout),
            vertex: VertexState {
                module,
                entry_point: Some(entries[0]),
                compilation_options: options(),
                buffers: &buffers,
            },
            primitive: PrimitiveState { topology, ..Default::default() },
            depth_stencil: depth.then(|| DepthStencilState {
                format: SHADOW,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Less),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState::default(),
            fragment: Some(FragmentState {
                module,
                entry_point: Some(entries[1]),
                compilation_options: options(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache,
        }))
    })
}
