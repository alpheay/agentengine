//! Painter-ordered overlays. Prepare once per submission, then draw inside
//! the caller's color pass. All geometry and projected offsets are pixels.
use agentengine_canvas::{ATLAS_SIDE, Fonts, Geometry, Image, Texture as Material, Vertex};
use agentengine_core::{Fault, Rect2, Result, Vec2};
use agentengine_gpu::{Gpu, Pipeline, Pipelines, texture};
use bytemuck::{Pod, Zeroable, cast_slice};
use std::{collections::HashMap, ops::Range};
use wgpu::*;

pub struct Layer<'a> {
    pub geometry: &'a Geometry,
    pub offset: Vec2,
    pub opacity: f32,
}
impl<'a> Layer<'a> {
    pub fn new(geometry: &'a Geometry) -> Self {
        Self { geometry, offset: Vec2::ZERO, opacity: 1. }
    }
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Params {
    transform: [f32; 4],
    clip: [f32; 4],
    opacity: f32,
    mask: u32,
}
struct Draw {
    indices: Range<u32>,
    base: i32,
    scissor: [u32; 4],
    binding: BindGroup,
}
struct Bindings {
    atlas: Texture,
    mask: BindGroup,
    images: HashMap<Image, [BindGroup; 2]>,
    samplers: [Sampler; 2],
    layout: BindGroupLayout,
    generation: Option<u64>,
    pages: usize,
}
fn bind(gpu: &Gpu, layout: &BindGroupLayout, tex: &Texture, sampler: &Sampler) -> BindGroup {
    let view = tex
        .create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..Default::default() });
    gpu.device.create_bind_group(&BindGroupDescriptor {
        label: Some("canvas material"),
        layout,
        entries: &[
            BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&view) },
            BindGroupEntry { binding: 1, resource: BindingResource::Sampler(sampler) },
        ],
    })
}
fn make_atlas(gpu: &Gpu, layers: u32) -> Texture {
    let side = ATLAS_SIDE as u32;
    let tex = texture(
        &gpu.device,
        "canvas atlas",
        Extent3d { width: side, height: side, depth_or_array_layers: layers },
        TextureFormat::R8Unorm,
        1,
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
    );
    gpu.queue.write_texture(
        tex.as_image_copy(),
        &[255],
        TexelCopyBufferLayout::default(),
        Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
    );
    tex
}
impl Bindings {
    fn new(gpu: &Gpu, layout: BindGroupLayout) -> Self {
        let samplers = [AddressMode::ClampToEdge, AddressMode::Repeat].map(|mode| {
            gpu.device.create_sampler(&SamplerDescriptor {
                address_mode_u: mode,
                address_mode_v: mode,
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                mipmap_filter: MipmapFilterMode::Linear,
                ..Default::default()
            })
        });
        let atlas = make_atlas(gpu, 1);
        let mask = bind(gpu, &layout, &atlas, &samplers[0]);
        Self { atlas, mask, images: HashMap::new(), samplers, layout, generation: None, pages: 0 }
    }
    fn update(&mut self, gpu: &Gpu, fonts: &mut Fonts) -> Result<()> {
        let count = fonts.atlases.len();
        let layers = count.max(1).next_power_of_two() as u32;
        if layers > gpu.device.limits().max_texture_array_layers {
            return Err(Fault::new("canvas glyph atlas exceeds texture array limit"));
        }
        if self.atlas.depth_or_array_layers() != layers {
            self.atlas = make_atlas(gpu, layers);
            self.mask = bind(gpu, &self.layout, &self.atlas, &self.samplers[0]);
            self.pages = 0;
        }
        if self.generation != Some(fonts.generation()) {
            self.generation = Some(fonts.generation());
            self.pages = 0;
        }
        for (i, page) in fonts.atlases.iter_mut().enumerate() {
            let upload = |x, y, width, height| {
                gpu.queue.write_texture(
                    TexelCopyTextureInfo { origin: Origin3d { x, y, z: i as u32 }, ..self.atlas.as_image_copy() },
                    &page.pixels[y as usize * ATLAS_SIDE + x as usize..],
                    TexelCopyBufferLayout { bytes_per_row: Some(ATLAS_SIDE as u32), ..Default::default() },
                    Extent3d { width, height, depth_or_array_layers: 1 },
                );
            };
            if i >= self.pages {
                upload(0, 0, ATLAS_SIDE as u32, ATLAS_SIDE as u32)
            } else {
                for r in &page.dirty {
                    upload(r.position.x as u32, r.position.y as u32, r.size.x as u32, r.size.y as u32)
                }
            }
            page.dirty.clear();
        }
        self.pages = count;
        Ok(())
    }
}
/// A growing buffer with a stable allocation on ordinary frames.
struct Stream(Buffer);
impl Stream {
    fn new(gpu: &Gpu, usage: BufferUsages, size: u64) -> Self {
        Self(gpu.device.create_buffer(&BufferDescriptor {
            label: Some("canvas stream"),
            size,
            usage: usage | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }))
    }
    fn reserve(&mut self, gpu: &Gpu, size: u64) {
        if size > self.0.size() {
            *self = Self::new(gpu, self.0.usage(), size.next_power_of_two())
        }
    }
}
pub struct CanvasPass {
    pipeline: RenderPipeline,
    bindings: Bindings,
    vertices: Stream,
    indices: Stream,
    instances: Stream,
    params: Vec<Params>,
    draws: Vec<Draw>,
    /// Where the draws of each layer end.
    ends: Vec<usize>,
    target: [u32; 2],
}
impl CanvasPass {
    /// Use a color-only render pass with the same sample count and format.
    /// Godot's compatibility canvas blends directly into unorm RGB.
    pub fn new(gpu: &Gpu, format: TextureFormat, samples: u32) -> Result<Self> {
        let mut pipelines = Pipelines::default();
        pipelines.declare_embedded(
            "canvas",
            agentengine_gpu::crate_folder(file!()).unwrap_or_default().join("shaders/canvas.wgsl"),
            include_str!("../shaders/canvas.wgsl"),
            move |d, module, cache| {
                Pipeline::Render(d.create_render_pipeline(&RenderPipelineDescriptor {
                    label: Some("canvas"),
                    layout: None,
                    vertex: VertexState {
                        module,
                        entry_point: Some("canvas"),
                        compilation_options: Default::default(),
                        buffers: &[
                            Some(VertexBufferLayout {
                                array_stride: size_of::<Vertex>() as u64,
                                step_mode: VertexStepMode::Vertex,
                                attributes: &vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x4,3=>Uint32],
                            }),
                            Some(VertexBufferLayout {
                                array_stride: size_of::<Params>() as u64,
                                step_mode: VertexStepMode::Instance,
                                attributes: &vertex_attr_array![4=>Float32x4,5=>Float32x4,6=>Float32,7=>Uint32],
                            }),
                        ],
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: MultisampleState { count: samples, ..Default::default() },
                    fragment: Some(FragmentState {
                        module,
                        entry_point: Some("sample_canvas"),
                        compilation_options: Default::default(),
                        targets: &[Some(ColorTargetState {
                            format,
                            blend: Some(BlendState::ALPHA_BLENDING),
                            write_mask: ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache,
                }))
            },
        )?;
        pipelines.load(gpu)?;
        let Pipeline::Render(pipeline) = pipelines.get("canvas")? else {
            return Err(Fault::new("missing canvas render pipeline"));
        };
        Ok(Self {
            bindings: Bindings::new(gpu, pipeline.get_bind_group_layout(0)),
            pipeline: pipeline.clone(),
            vertices: Stream::new(gpu, BufferUsages::VERTEX, 4),
            indices: Stream::new(gpu, BufferUsages::INDEX, 4),
            instances: Stream::new(gpu, BufferUsages::VERTEX, 4),
            params: Vec::new(),
            draws: Vec::new(),
            ends: Vec::new(),
            target: [0; 2],
        })
    }
    /// Register a filterable single-layer 2D texture, including any mipmaps.
    pub fn image(&mut self, gpu: &Gpu, image: Image, tex: &Texture) -> Result<()> {
        if [tex.width(), tex.height()] != image.size
            || tex.depth_or_array_layers() != 1
            || tex.sample_count() != 1
            || tex.dimension() != TextureDimension::D2
            || !tex.usage().contains(TextureUsages::TEXTURE_BINDING)
        {
            return Err(Fault::new("invalid canvas texture").at(image.path.to_string(), 0));
        }
        let groups = self.bindings.samplers.each_ref().map(|sampler| bind(gpu, &self.bindings.layout, tex, sampler));
        self.bindings.images.insert(image, groups);
        Ok(())
    }
    pub fn remove_image(&mut self, image: &Image) {
        self.bindings.images.remove(image);
    }
    /// Reproject anchors without tessellating again. Return None to hide a marker.
    /// All layers with text must use this Fonts instance and its current scale.
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        target: [u32; 2],
        layers: &[Layer<'_>],
        fonts: Option<&mut Fonts>,
        mut project: impl FnMut([f64; 3]) -> Option<Vec2>,
    ) -> Result<()> {
        self.draws.clear();
        self.ends.clear();
        self.params.clear();
        self.target = target;
        if target.contains(&0) {
            return Ok(());
        }
        let generation = fonts.as_ref().map(|f| f.generation());
        if let Some(f) = fonts {
            self.bindings.update(gpu, f)?;
        }
        self.vertices.reserve(gpu, layers.iter().map(|l| size_of_val(l.geometry.vertices.as_slice()) as u64).sum());
        self.indices.reserve(gpu, layers.iter().map(|l| size_of_val(l.geometry.indices.as_slice()) as u64).sum());
        let (mut base, mut start) = (0, 0);
        for layer in layers {
            let g = layer.geometry;
            if g.indices.is_empty() || layer.opacity <= 0. {
                self.ends.push(self.draws.len());
                continue;
            }
            if g.atlas_generation.is_some() && g.atlas_generation != generation {
                return Err(
                    Fault::new("stale canvas glyph geometry").fix("Tessellate again with the current font atlas")
                );
            }
            gpu.queue.write_buffer(&self.vertices.0, base as u64 * size_of::<Vertex>() as u64, cast_slice(&g.vertices));
            gpu.queue.write_buffer(&self.indices.0, start as u64 * 4, cast_slice(&g.indices));
            for b in &g.batches {
                let mut offset = layer.offset;
                if let Some(anchor) = b.anchor {
                    let Some(delta) = project(anchor) else { continue };
                    offset += delta;
                }
                let Some(scissor) = scissor(b.scissor, offset, target) else { continue };
                let mut clip = [-f32::MAX, -f32::MAX, f32::MAX, f32::MAX];
                let binding = match &b.texture {
                    Material::Atlas => &self.bindings.mask,
                    Material::Image(image) => {
                        if let Some(r) = b.uv_clip {
                            let half = Vec2::new(0.5 / image.size[0] as f32, 0.5 / image.size[1] as f32);
                            let lo = r.position + half;
                            let hi = r.position + r.size - half;
                            clip = [lo.x, lo.y, hi.x, hi.y];
                        }
                        &self
                            .bindings
                            .images
                            .get(image)
                            .ok_or_else(|| Fault::new("unregistered canvas image").at(image.path.to_string(), 0))?
                            [usize::from(b.tile)]
                    }
                };
                self.params.push(Params {
                    transform: [2. / target[0] as f32, -2. / target[1] as f32, offset.x, offset.y],
                    clip,
                    opacity: layer.opacity.clamp(0., 1.),
                    mask: if b.tile { 2 } else { u32::from(b.texture == Material::Atlas) },
                });
                self.draws.push(Draw {
                    indices: start + b.indices.start..start + b.indices.end,
                    base,
                    scissor,
                    binding: binding.clone(),
                });
            }
            base += g.vertices.len() as i32;
            start += g.indices.len() as u32;
            self.ends.push(self.draws.len());
        }
        if !self.params.is_empty() {
            let data = cast_slice(&self.params);
            self.instances.reserve(gpu, data.len() as u64);
            gpu.queue.write_buffer(&self.instances.0, 0, data);
        }
        Ok(())
    }
    pub fn draw(&self, pass: &mut RenderPass<'_>) {
        self.draw_range(pass, 0..self.draws.len());
    }
    /// Only one layer of [`prepare`](Self::prepare), to draw something else between two of them.
    pub fn draw_layer(&self, pass: &mut RenderPass<'_>, layer: usize) {
        let Some(end) = self.ends.get(layer) else { return };
        let start = layer.checked_sub(1).map_or(0, |before| self.ends[before]);
        self.draw_range(pass, start..*end);
    }
    fn draw_range(&self, pass: &mut RenderPass<'_>, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.vertices.0.slice(..));
        pass.set_vertex_buffer(1, self.instances.0.slice(..));
        pass.set_index_buffer(self.indices.0.slice(..), IndexFormat::Uint32);
        for (i, draw) in self.draws.iter().enumerate().take(range.end).skip(range.start) {
            let [x, y, w, h] = draw.scissor;
            pass.set_scissor_rect(x, y, w, h);
            pass.set_bind_group(0, &draw.binding, &[]);
            pass.draw_indexed(draw.indices.clone(), draw.base, i as u32..i as u32 + 1);
        }
        pass.set_scissor_rect(0, 0, self.target[0], self.target[1]);
    }
}
fn scissor(rect: Option<Rect2>, offset: Vec2, [w, h]: [u32; 2]) -> Option<[u32; 4]> {
    let Some(rect) = rect else { return Some([0, 0, w, h]) };
    let a = rect.position + offset;
    let b = a + rect.size;
    let [x, y, r, d] = [a.x, a.y, b.x, b.y].map(|v| (v - 0.5).ceil() as u32);
    let width = r.min(w).saturating_sub(x);
    let height = d.min(h).saturating_sub(y);
    (width > 0 && height > 0).then_some([x, y, width, height])
}
