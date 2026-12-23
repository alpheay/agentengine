use super::*;
use std::path::Path;

/// Use Rgb10a2Unorm for an encoded screen and Rgba16Float for linear HDR.
#[derive(Clone, Copy)]
pub struct Formats {
    pub color: TextureFormat,
    pub depth: TextureFormat,
    pub shadow: TextureFormat,
    pub samples: u32,
}
impl Default for Formats {
    fn default() -> Self {
        Self { color: HDR, depth: DEPTH, shadow: TextureFormat::Depth16Unorm, samples: 4 }
    }
}
pub struct Renderer {
    pub(super) formats: Formats,
    pub(super) pipelines: Pipelines,
    pub(super) compute: BindGroupLayout,
    pub(super) render: BindGroupLayout,
    materials: BindGroupLayout,
    params: Buffer,
    plates: TextureView,
    sampler: Sampler,
    pub(super) vertices: Buffer,
    pub(super) indices: Buffer,
    pub(super) commands: Vec<Draw>,
    pub(super) opaque: u32,
    pub(super) meshes: Vec<[u32; 4]>,
    pub(super) offsets: Buffer,
    pub(super) thresholds: Buffer,
}
fn layouts(d: &Device) -> [BindGroupLayout; 3] {
    use ShaderStages as S;
    let buf = |ty| BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
    let uniform = buf(BufferBindingType::Uniform);
    let read = buf(BufferBindingType::Storage { read_only: true });
    let write = buf(BufferBindingType::Storage { read_only: false });
    let layout = |visibility, types: &[BindingType]| {
        let entries: Vec<_> = types
            .iter()
            .enumerate()
            .map(|(i, ty)| BindGroupLayoutEntry { binding: i as u32, visibility, ty: *ty, count: None })
            .collect();
        d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &entries })
    };
    [
        layout(S::COMPUTE, &[uniform, read, write, write, read, read, read]),
        layout(S::VERTEX_FRAGMENT, &[uniform, read, read, read]),
        layout(
            S::FRAGMENT,
            &[
                read,
                BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: false },
                    view_dimension: TextureViewDimension::D2Array,
                    multisampled: false,
                },
                BindingType::Texture {
                    sample_type: TextureSampleType::Depth,
                    view_dimension: TextureViewDimension::D2,
                    multisampled: false,
                },
                BindingType::Sampler(SamplerBindingType::Comparison),
            ],
        ),
    ]
}

fn pipelines(
    gpu: &Gpu,
    formats: Formats,
    dir: &Path,
    layouts: &[BindGroupLayout; 3],
    cull: &'static str,
) -> Result<Pipelines> {
    let [compute, render, material] = layouts;
    let layout = |groups: &[Option<&BindGroupLayout>]| {
        gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: groups,
            immediate_size: 0,
        })
    };
    let mut p = Pipelines::default();
    let c = layout(&[Some(compute)]);
    p.declare_embedded(
        "cull",
        dir.join("visibility.wgsl"),
        concat!(include_str!("../../shaders/frame.wgsl"), include_str!("../../shaders/cull.wgsl")),
        move |d, module, cache| {
            Pipeline::Compute(d.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some("cull"),
                layout: Some(&c),
                module,
                entry_point: Some(cull),
                compilation_options: Default::default(),
                cache,
            }))
        },
    )?;
    for name in ["shadow", "shade", "blend"] {
        let shadow = name == "shadow";
        let blend = name == "blend";
        let l = if shadow { layout(&[Some(render)]) } else { layout(&[Some(render), Some(material)]) };
        p.declare_embedded(
            name,
            dir.join("surface.wgsl"),
            concat!(include_str!("../../shaders/frame.wgsl"), include_str!("../../shaders/draw.wgsl")),
            move |d, module, cache| {
                let targets = [Some(ColorTargetState {
                    format: formats.color,
                    blend: blend.then_some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })];
                Pipeline::Render(d.create_render_pipeline(&RenderPipelineDescriptor {
                    label: Some(name),
                    layout: Some(&l),
                    vertex: VertexState {
                        module,
                        entry_point: Some(if shadow { "shadow" } else { "surface" }),
                        compilation_options: Default::default(),
                        buffers: &[Some(VertexBufferLayout {
                            array_stride: size_of::<Vertex>() as u64,
                            step_mode: VertexStepMode::Vertex,
                            attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2],
                        })],
                    },
                    primitive: PrimitiveState { cull_mode: (!blend).then_some(Face::Back), ..Default::default() },
                    multisample: MultisampleState {
                        count: if shadow { 1 } else { formats.samples },
                        ..Default::default()
                    },
                    depth_stencil: Some(DepthStencilState {
                        format: if shadow { formats.shadow } else { formats.depth },
                        depth_write_enabled: Some(!blend),
                        depth_compare: Some(CompareFunction::GreaterEqual),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    fragment: (!shadow).then_some(FragmentState {
                        module,
                        entry_point: Some(name),
                        targets: &targets,
                        compilation_options: Default::default(),
                    }),
                    multiview_mask: None,
                    cache,
                }))
            },
        )?;
    }
    p.load(gpu)?;
    Ok(p)
}
impl Renderer {
    /// The folder is used only by explicit reloads.
    pub fn new(gpu: &Gpu, formats: Formats, set: &MeshSet, materials: &Materials, reload_dir: &Path) -> Result<Self> {
        let entry = if gpu.adapter.get_info().backend == Backend::Metal { "cull_metal" } else { "cull" };
        Self::with_cull(gpu, formats, set, materials, reload_dir, entry)
    }

    pub(super) fn with_cull(
        gpu: &Gpu,
        formats: Formats,
        set: &MeshSet,
        materials: &Materials,
        reload_dir: &Path,
        entry: &'static str,
    ) -> Result<Self> {
        gpu.poll()?;
        let d = &gpu.device;
        if !gpu.features.contains(Features::INDIRECT_FIRST_INSTANCE) {
            return Err(Fault::new("Indirect first instance unavailable"));
        }
        if !matches!(formats.samples, 1 | 4)
            || set.meshes.is_empty()
            || set.vertices.is_empty()
            || set.indices.iter().any(|&i| i as usize >= set.vertices.len())
            || std::mem::size_of_val(set.vertices.as_slice()) as u64 > d.limits().max_buffer_size
            || std::mem::size_of_val(set.indices.as_slice()) as u64 > d.limits().max_buffer_size
        {
            return Err(Fault::new("Invalid mesh data or sample count"));
        }
        let mut meshes = vec![[0; 4]; set.meshes.len()];
        let mut commands = Vec::new();
        let mut opaque = 0;
        let mut pixels = Vec::new();
        for blended in [false, true] {
            for (i, m) in set.meshes.iter().enumerate().filter(|(_, m)| m.blended == blended) {
                let first = commands.len() as u32;
                let mut last = f32::INFINITY;
                for level in &m.levels {
                    let range = &level.indices;
                    if range.is_empty()
                        || range.end as usize > set.indices.len()
                        || !range.len().is_multiple_of(3)
                        || !(0.0..last).contains(&level.min_pixels)
                    {
                        return Err(Fault::new("Invalid mesh range or descending pixel limit"));
                    }
                    last = level.min_pixels;
                    commands.push(Draw { indices: range.len() as u32, first: range.start, ..Draw::zeroed() });
                    pixels.push(last);
                }
                if last != 0. {
                    return Err(Fault::new("Mesh needs a final zero pixel threshold"));
                }
                meshes[i] = [first, commands.len() as u32, blended as u32, 0];
            }
            if !blended {
                opaque = commands.len() as u32;
            }
        }
        if std::mem::size_of_val(commands.as_slice()) as u64 > d.limits().max_storage_buffer_binding_size {
            return Err(Fault::new("Too many draw bins"));
        }
        let layouts = layouts(d);
        let pipelines = pipelines(gpu, formats, reload_dir, &layouts, entry)?;
        let [compute, render, materials_layout] = layouts;
        let size = Extent3d { width: 16, height: 16, depth_or_array_layers: 8 };
        let tex = texture(
            d,
            "plates",
            size,
            TextureFormat::R8Unorm,
            1,
            TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        );
        gpu.queue.write_texture(
            tex.as_image_copy(),
            bytemuck::cast_slice(&materials.plates),
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(16), rows_per_image: Some(16) },
            size,
        );
        let sampler = d.create_sampler(&SamplerDescriptor {
            compare: Some(CompareFunction::GreaterEqual),
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            ..Default::default()
        });
        let r = Self {
            formats,
            pipelines,
            compute,
            render,
            materials: materials_layout,
            sampler,
            plates: tex.create_view(&Default::default()),
            params: init(gpu, "materials", &materials.parameters, BufferUsages::STORAGE)?,
            vertices: init(gpu, "vertices", &set.vertices, BufferUsages::VERTEX)?,
            indices: init(gpu, "indices", &set.indices, BufferUsages::INDEX)?,
            offsets: init(gpu, "mesh bins", &meshes, BufferUsages::STORAGE)?,
            thresholds: init(gpu, "pixel limits", &pixels, BufferUsages::STORAGE)?,
            meshes,
            commands,
            opaque,
        };
        gpu.check()?;
        Ok(r)
    }

    pub fn reload(&mut self, gpu: &Gpu) -> Result<()> {
        self.pipelines.reload(gpu)
    }
    pub(super) fn material_group(&self, d: &Device, atlas: &TextureView) -> BindGroup {
        bind(
            d,
            &self.materials,
            &[
                self.params.as_entire_binding(),
                BindingResource::TextureView(&self.plates),
                BindingResource::TextureView(atlas),
                BindingResource::Sampler(&self.sampler),
            ],
        )
    }
}
