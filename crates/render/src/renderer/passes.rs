//! What a picture is made of: the surfaces, their light, the depth, and how often each pixel was drawn.
//!
//! [`Passes::take`] draws the last picture of a renderer once more, with the shadows, the lamps, the figures and the
//! copies that it had. Every surface shader ends in `surface_exit` of `include/exit.wgsl`, and with `SURFACE_PASS` that
//! hands out what it knows instead of a color. So the shaders of a game are seen too. The pipelines for it are compiled
//! when somebody asks for the first time, and a picture never waits for them.
use super::{
    Call, Frame, Gpu, Plan, Renderer, ScenePass, View, depth,
    materials::{DEPTH, HALF, Kind, Layouts, POSITION, REST, TargetKey, depth_state, holds_light, target as key_of},
    range::values,
    target,
};
use crate::{Blend, Cull, Depth};
use agentengine_core::{Result, jobs};
use agentengine_gpu::wgpu::*;
use std::collections::{HashMap, HashSet};

/// Of every triangle its number, and of a shader without `surface_exit` that it was there.
const OWN: &str = "
@fragment fn fs_one() -> @location(0) vec4f { return vec4f(1.0); }
";
const TRIANGLES: &str = "enable primitive_index;
@fragment fn fs(@builtin(primitive_index) triangle: u32) -> @location(0) vec4u { return vec4u(triangle + 1u); }
";
const NUMBER: TextureFormat = TextureFormat::R32Uint;

/// What to draw. Depth is always there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    /// Albedo, normals, roughness with metal and occlusion.
    pub surface: bool,
    pub light: bool,
    pub layers: bool,
    pub triangles: bool,
    /// Also what lets something through and what reads the scene behind it, mixed in as in the picture. Without it only
    /// the solid scene counts, and each pixel has one surface.
    pub through: bool,
}

/// What a pixel shows, for [`Values::is`].
pub mod look {
    /// Its shader told what it knows. Without this bit there is nothing, or a shader without `surface_exit`, or a solid
    /// one that puts an alpha of its own in the place of these bits.
    pub const KNOWN: u8 = 1;
    /// It takes no light.
    pub const UNLIT: u8 = 2;
    /// It is seen from both sides.
    pub const BOTH: u8 = 4;
    /// It shines by itself.
    pub const GLOWS: u8 = 8;
}

/// The numbers behind a picture, row by row from the top. What was not asked for is empty.
#[derive(Clone, Debug, Default)]
pub struct Values {
    pub size: [u32; 2],
    /// Metres along the view. Infinite where nothing is.
    pub distance: Vec<f32>,
    /// Bits of [`look`].
    pub is: Vec<u8>,
    /// Linear light, from 0 to 1.
    pub albedo: Vec<[f32; 3]>,
    /// In the world, with bumps.
    pub normal: Vec<[f32; 3]>,
    /// Roughness, metal, and how much of the light from everywhere arrives.
    pub surface: Vec<[f32; 3]>,
    /// All light that arrives, as a white surface throws it back. Linear, and more than 1 in bright light.
    pub light: Vec<[f32; 3]>,
    /// How often each pixel was drawn, without the sky and the particles.
    pub layers: Vec<u16>,
    /// A number for each triangle of a mesh. 0 where nothing is.
    pub triangles: Vec<u32>,
    /// Shaders of the game that do not end in `surface_exit`, or change its color. They are only in the depth, the layers
    /// and the triangles.
    pub silent: Vec<String>,
}
impl Values {
    /// Only this part of them.
    pub fn cut(&mut self, corner: [u32; 2], size: [u32; 2]) {
        fn cut<T: Copy>(all: &mut Vec<T>, width: usize, [x, y]: [usize; 2], [w, h]: [usize; 2]) {
            let rows = all.chunks_exact(width.max(1)).skip(y).take(h);
            *all = rows.flat_map(|row| &row[x..x + w]).copied().collect();
        }
        let (width, corner, part) = (self.size[0] as usize, corner.map(|v| v as usize), size.map(|v| v as usize));
        cut(&mut self.distance, width, corner, part);
        cut(&mut self.is, width, corner, part);
        for all in [&mut self.albedo, &mut self.normal, &mut self.surface, &mut self.light] {
            cut(all, width, corner, part);
        }
        cut(&mut self.layers, width, corner, part);
        cut(&mut self.triangles, width, corner, part);
        self.size = size;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Look {
    Surface,
    Layers,
    Triangles,
    /// See [`depth_of`].
    Depth,
}

/// The pipelines for this, compiled when they are needed. Keep it, or the next one compiles them again.
#[derive(Default)]
pub struct Passes {
    /// By `Kind::number`, and what else a pipeline depends on.
    made: HashMap<(u64, String, Look), RenderPipeline>,
    own: Option<ShaderModule>,
    triangles: Option<ShaderModule>,
}

impl Passes {
    /// Whether this graphics card can number the triangles.
    pub fn has_triangles(gpu: &Gpu) -> bool {
        gpu.features.contains(Features::PRIMITIVE_INDEX)
    }

    /// The numbers of the last picture that `renderer` has recorded and somebody has submitted. `view` is the one that
    /// it was recorded with.
    pub fn take(&mut self, gpu: &Gpu, renderer: &Renderer, view: &crate::View, asked: Asked) -> Result<Values> {
        let pass = renderer.last()?;
        let camera = crate::View { camera: view.camera.relative(pass.batch.origin), ..view.clone() };
        let camera = View::new(&camera, pass.quality.size);
        let plan = pass.world.plan(&pass.materials, &camera, &[vec![], vec![], vec![]], pass.width);
        let mut looks = vec![Look::Surface];
        looks.extend(asked.layers.then_some(Look::Layers));
        looks.extend((asked.triangles && Self::has_triangles(gpu)).then_some(Look::Triangles));
        self.compile(gpu, renderer, pass, &plan, &looks, asked.through)?;

        let target = |label, format| {
            let extent = Extent3d { width: pass.width, height: pass.height, depth_or_array_layers: 1 };
            let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
            agentengine_gpu::texture(&gpu.device, label, extent, format, 1, usage)
        };
        let (values, solid) = (target("values", HALF), target("depth of values", DEPTH));
        let mut out = Values { size: [pass.width, pass.height], ..Values::default() };
        let scene = Drawn { passes: self, pass, plan: &plan, through: asked.through };
        let half = |texture: &Texture| -> Result<Vec<[f32; 4]>> {
            let bytes = bring(gpu, texture, 8)?;
            Ok(bytes.as_chunks::<8>().0.iter().map(|p| [0, 2, 4, 6].map(|i| small([p[i], p[i + 1]]))).collect())
        };
        let three = |all: Vec<[f32; 4]>| all.into_iter().map(|[x, y, z, _]| [x, y, z]).collect();
        scene.draw(gpu, Look::Surface, 0, &values, &solid)?;
        let far = bring(gpu, &solid, 4)?;
        out.distance = far.as_chunks::<4>().0.iter().map(|b| distance(&camera, f32::from_le_bytes(*b))).collect();
        if asked.surface {
            let albedo = half(&values)?;
            out.is = albedo.iter().map(|p| p[3] as u8).collect();
            out.albedo = three(albedo);
            scene.draw(gpu, Look::Surface, 1, &values, &solid)?;
            out.normal = three(half(&values)?);
            scene.draw(gpu, Look::Surface, 2, &values, &solid)?;
            out.surface = three(half(&values)?);
        }
        if asked.light {
            scene.draw(gpu, Look::Surface, 3, &values, &solid)?;
            out.light = three(half(&values)?);
        }
        if asked.layers {
            scene.draw(gpu, Look::Layers, 4, &values, &solid)?;
            out.layers = half(&values)?.iter().map(|p| p[0] as u16).collect();
        }
        if looks.contains(&Look::Triangles) {
            let numbers = target("triangles", NUMBER);
            scene.draw(gpu, Look::Triangles, 0, &numbers, &solid)?;
            let bytes = bring(gpu, &numbers, 4)?;
            out.triangles = bytes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
        }
        let kinds = plan.opaque.iter().chain(&plan.transparent).filter_map(|call| pass.materials.kinds.get(call.kind));
        for kind in kinds.filter(|kind| kind.state.blend != Blend::Add && !is_effect(kind) && !exits(kind, false)) {
            if !out.silent.contains(&kind.name) {
                out.silent.push(kind.name.clone());
            }
        }
        out.silent.sort();
        Ok(out)
    }

    /// Make what is missing, on all cores.
    fn compile(
        &mut self,
        gpu: &Gpu,
        renderer: &Renderer,
        pass: &ScenePass,
        plan: &Plan,
        looks: &[Look],
        through: bool,
    ) -> Result<()> {
        let module = |label, source: &'static str| {
            let source = ShaderSource::Wgsl(source.into());
            gpu.device.create_shader_module(ShaderModuleDescriptor { label: Some(label), source })
        };
        let own = self.own.get_or_insert_with(|| module("one", OWN)).clone();
        let numbered = looks
            .contains(&Look::Triangles)
            .then(|| self.triangles.get_or_insert_with(|| module("triangles", TRIANGLES)).clone());
        let mut missing: Vec<((u64, String, Look), Recipe)> = Vec::new();
        for look in looks {
            for call in plan.calls(*look != Look::Surface || through) {
                let Some(kind) = pass.materials.kinds.get(call.kind) else { continue };
                let key = (kind.number, label(pass, kind), *look);
                if !is_drawn(kind, *look) || self.made.contains_key(&key) || missing.iter().any(|(k, _)| *k == key) {
                    continue;
                }
                let pixel = match look {
                    Look::Triangles => Some((numbered.clone().unwrap_or_else(|| own.clone()), "fs")),
                    Look::Layers if !exits(kind, false) => Some((own.clone(), "fs_one")),
                    _ => None,
                };
                let target = key_of(&pass.quality, &pass.batch.environment);
                missing.push((key, Recipe::new(gpu, renderer.layouts(), target, kind, *look, pixel)));
            }
        }
        let made = jobs::map(&missing, |(_, recipe)| {
            gpu.count_pipeline();
            recipe.build(gpu)
        });
        gpu.check()?;
        self.made.extend(missing.into_iter().map(|(key, _)| key).zip(made));
        Ok(())
    }
}

/// What a pipeline depends on besides its shader.
fn label(pass: &ScenePass, kind: &Kind) -> String {
    let (_, format, extra) = key_of(&pass.quality, &pass.batch.environment);
    format!("{} {} {extra:?}", kind.label, holds_light(format))
}

/// Something of the engine over the whole picture, such as `contact.wgsl`.
fn is_effect(kind: &Kind) -> bool {
    let is_solid = kind.state.pass == crate::Pass::Opaque;
    !is_solid && !exits(kind, false) && agentengine_gpu::library(&format!("{}.wgsl", kind.name)).is_some()
}

/// Additions of light are no surface. What does not tell anything is one, if it is solid.
fn is_drawn(kind: &Kind, look: Look) -> bool {
    match look {
        _ if is_effect(kind) => false,
        Look::Surface => kind.state.blend == Blend::None || kind.state.blend == Blend::Mix && exits(kind, false),
        Look::Layers | Look::Triangles | Look::Depth => true,
    }
}

/// The pipeline that tells the depth of something that blends, for `focus.rs`: into a target with two numbers, the depth
/// and 1, both mixed by how much of a pixel it covers. So the first by the second is the depth of what one mostly sees.
/// There is none for what reads the scene behind it, such as a decal or hot air, and for a shader without `surface_exit`.
/// `shown` of the frame has to be [`DEPTH_SHOWN`].
pub(super) fn depth_of(gpu: &Gpu, layouts: &Layouts, key: TargetKey, kind: &Kind) -> Option<Recipe> {
    let s = &kind.state;
    let is_veil = s.pass == crate::Pass::Transparent && s.blend != Blend::None && s.depth != Depth::Write;
    (is_veil && !s.reads_scene && exits(kind, false)).then(|| Recipe::new(gpu, layouts, key, kind, Look::Depth, None))
}
/// Of `surface_value` in `include/exit.wgsl`.
pub(super) const DEPTH_SHOWN: u32 = 5;
/// Of [`depth_of`].
pub(super) const DEPTHS: TextureFormat = TextureFormat::Rg16Float;

/// All that a pipeline is made from, so that several can be made at once.
pub(super) struct Recipe {
    pub layout: PipelineLayout,
    pub module: std::sync::Arc<naga::Module>,
    pub constants: Vec<(String, f64)>,
    /// In place of `fs` of the shader.
    pub pixel: Option<(ShaderModule, &'static str)>,
    pub cull: Option<Face>,
    pub depth: DepthStencilState,
    pub target: ColorTargetState,
}
impl Recipe {
    fn new(
        gpu: &Gpu,
        layouts: &Layouts,
        (_, format, extra): TargetKey,
        kind: &Kind,
        look: Look,
        pixel: Option<(ShaderModule, &'static str)>,
    ) -> Self {
        let state = &kind.state;
        let mut groups = vec![Some(&layouts.frame), Some(&kind.layout), Some(&layouts.light)];
        if state.early {
            groups.push(Some(&layouts.early));
        } else if state.reads_scene {
            groups.push(Some(&layouts.scene));
        }
        let layout = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("values"),
            bind_group_layouts: &groups,
            immediate_size: 0,
        });
        let is_solid = state.pass == crate::Pass::Opaque;
        let mut constants = kind.constants.clone();
        let adds = look == Look::Depth && state.blend == Blend::Add;
        let bits = 1
            + 2 * u32::from(state.cull == Cull::None)
            + 4 * u32::from(state.blend != Blend::None)
            + 8 * u32::from(adds);
        for (is_wanted, name, value) in [
            (holds_light(format), "SCENE_LIGHT", 1.),
            (extra.sides, "SKY_SIDES", 1.),
            (extra.smoke, "SMOKE", 1.),
            (extra.probes > 0, "PROBES", f64::from(extra.probes)),
            (extra.occlusion, "OCCLUDED", if is_solid { 1. } else { 2. }),
            (true, "SURFACE_PASS", f64::from(bits)),
        ] {
            if is_wanted && kind.module.overrides.iter().any(|(_, o)| o.name.as_deref() == Some(name)) {
                constants.push((name.to_owned(), value));
            }
        }
        let part = |src_factor, dst_factor| BlendComponent { src_factor, dst_factor, operation: BlendOperation::Add };
        let most = BlendComponent { operation: BlendOperation::Max, ..part(BlendFactor::One, BlendFactor::One) };
        let blend = match look {
            Look::Triangles => None,
            Look::Depth => Some(BlendState::ALPHA_BLENDING),
            Look::Layers => Some(BlendState { color: part(BlendFactor::One, BlendFactor::One), alpha: most }),
            // Nothing of it but that it is there, without `look::KNOWN`.
            Look::Surface if !exits(kind, false) => Some(BlendState {
                color: part(BlendFactor::Zero, BlendFactor::Zero),
                alpha: part(BlendFactor::Constant, BlendFactor::Zero),
            }),
            Look::Surface if state.blend == Blend::Mix => {
                Some(BlendState { color: part(BlendFactor::SrcAlpha, BlendFactor::OneMinusSrcAlpha), alpha: most })
            }
            // Its alpha is no `look`, so nobody knows what it is.
            Look::Surface if !exits(kind, true) => Some(BlendState {
                color: part(BlendFactor::One, BlendFactor::Zero),
                alpha: part(BlendFactor::Constant, BlendFactor::Zero),
            }),
            Look::Surface => None,
        };
        let format = match look {
            Look::Triangles => NUMBER,
            Look::Depth => DEPTHS,
            _ => HALF,
        };
        Self {
            layout,
            module: kind.module.clone(),
            constants,
            pixel,
            cull: match state.cull {
                Cull::Front => Some(Face::Front),
                Cull::Back => Some(Face::Back),
                Cull::None => None,
            },
            depth: depth_state(DEPTH, state.depth == Depth::Write, state.depth != Depth::None),
            target: ColorTargetState { format, blend, write_mask: ColorWrites::ALL },
        }
    }

    pub(super) fn build(&self, gpu: &Gpu) -> RenderPipeline {
        let constants: Vec<(&str, f64)> = self.constants.iter().map(|(name, value)| (name.as_str(), *value)).collect();
        let shader = gpu.module("values", agentengine_gpu::settled(&self.module, &[&constants]));
        let own = PipelineCompilationOptions { constants: &constants, ..Default::default() };
        let (module, entry, pixel) = match &self.pixel {
            Some((module, entry)) => (module, *entry, Default::default()),
            None => (&shader, "fs", own.clone()),
        };
        let buffer = |array_stride, attributes| {
            Some(VertexBufferLayout { array_stride, step_mode: VertexStepMode::Vertex, attributes })
        };
        gpu.device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("values"),
            layout: Some(&self.layout),
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: own,
                buffers: &[buffer(12, POSITION), buffer(28, REST)],
            },
            primitive: PrimitiveState { front_face: FrontFace::Cw, cull_mode: self.cull, ..Default::default() },
            depth_stencil: Some(self.depth.clone()),
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module,
                entry_point: Some(entry),
                compilation_options: pixel,
                targets: &[Some(self.target.clone())],
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

impl Plan {
    fn calls(&self, through: bool) -> impl Iterator<Item = &Call> {
        self.opaque.iter().chain(self.transparent.iter().filter(move |_| through))
    }
}

struct Drawn<'a> {
    passes: &'a Passes,
    pass: &'a ScenePass,
    plan: &'a Plan,
    through: bool,
}
impl Drawn<'_> {
    /// Once more, with the value that `surface_exit` knows as `shown`.
    fn draw(&self, gpu: &Gpu, look: Look, shown: u32, to: &Texture, solid: &Texture) -> Result<()> {
        let pass = self.pass;
        gpu.queue.write_buffer(&pass.frames, std::mem::offset_of!(Frame, shown) as u64, &shown.to_le_bytes());
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let [to, solid] = [to, solid].map(|texture| texture.create_view(&Default::default()));
            let mut drawn = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("values"),
                color_attachments: &[Some(target(&to, LoadOp::Clear(Color::TRANSPARENT)))],
                depth_stencil_attachment: Some(depth(&solid, LoadOp::Clear(0.), StoreOp::Store)),
                ..Default::default()
            });
            drawn.set_blend_constant(Color { a: 0.5, ..Color::TRANSPARENT });
            pass.shared(&mut drawn);
            for call in self.plan.calls(look != Look::Surface || self.through) {
                let Some(kind) = pass.materials.kinds.get(call.kind) else { continue };
                let key = (kind.number, label(pass, kind), look);
                let Some(pipeline) = self.passes.made.get(&key) else { continue };
                drawn.set_pipeline(pipeline);
                if kind.state.early {
                    drawn.set_bind_group(3, &pass.early_group, &[]);
                } else if kind.state.reads_scene {
                    drawn.set_bind_group(3, &pass.behind_group, &[]);
                }
                pass.material(&mut drawn, call);
                pass.world.bind(&mut drawn, call.page);
                pass.issue(&mut drawn, call);
            }
        }
        gpu.submit(encoder).map(|_| ())
    }
}

/// Whether `fs` gives back the color of `surface_exit` as it is. Who counts with it makes something else of a normal. The
/// alpha may be another one, unless it has to be the same too.
pub(super) fn exits(kind: &Kind, with_alpha: bool) -> bool {
    let entry = kind.module.entry_points.iter().find(|entry| entry.name == "fs");
    entry.is_some_and(|entry| hands_on(&kind.module, &entry.function, with_alpha))
}

/// The same for one function. Values are followed through its variables and into what it calls, but not into arguments.
fn hands_on(module: &naga::Module, function: &naga::Function, with_alpha: bool) -> bool {
    use naga::{Expression as E, Handle, SwizzleComponent as C, TypeInner};
    let all = &function.expressions;
    // The color in the struct that `fs` gives back.
    let color = |ty: Handle<naga::Type>| match &module.types[ty].inner {
        TypeInner::Struct { members, .. } => {
            let is_color =
                |m: &naga::StructMember| matches!(m.binding, Some(naga::Binding::Location { location: 0, .. }));
            Some(members.iter().position(is_color))
        }
        _ => None,
    };
    // A variable, and which part of it: `out.color.r` is 0 of 0.
    let target = |mut pointer: Handle<E>| {
        let mut path = Vec::new();
        loop {
            match all[pointer] {
                E::AccessIndex { base, index } => {
                    path.insert(0, index);
                    pointer = base;
                }
                // One that is known only when it runs.
                E::Access { base, .. } => {
                    path.insert(0, u32::MAX);
                    pointer = base;
                }
                E::LocalVariable(variable) => return Some((variable, path)),
                _ => return None,
            }
        }
    };
    let channel = |value: Handle<E>| match all[value] {
        E::AccessIndex { index, .. } => Some(index),
        E::Load { pointer } => target(pointer).and_then(|(_, path)| path.last().copied()),
        _ => None,
    };
    let (mut next, mut stores) = (vec![], vec![]);
    values(&function.body, &mut next, &mut stores);
    let gives = !next.is_empty();
    let mut seen = HashSet::new();
    while let Some(value) = next.pop() {
        if !seen.insert(value) {
            continue;
        }
        match &all[value] {
            E::CallResult(f) => {
                let called = &module.functions[*f];
                if called.name.as_deref() != Some("surface_exit") && !hands_on(module, called, with_alpha) {
                    return false;
                }
            }
            E::Load { pointer } => {
                let Some((from, path)) = target(*pointer) else { return false };
                let local = &function.local_variables[from];
                let member = color(local.ty);
                let is_other = path.first().is_some_and(|first| member.is_some_and(|m| m != Some(*first as usize)));
                if member == Some(None) || is_other {
                    return false;
                }
                let known = next.len();
                next.extend(local.init);
                for [to, value] in &stores {
                    let Some((_, path)) = target(*to).filter(|(to, _)| *to == from) else { continue };
                    let path = match (member, path.as_slice()) {
                        (Some(member), [first, rest @ ..]) if member == Some(*first as usize) => rest,
                        // The depth, for example.
                        (Some(_), [_, ..]) => continue,
                        (_, path) => path,
                    };
                    match path {
                        [] => next.push(*value),
                        [3] if !with_alpha => {}
                        _ => return false,
                    }
                }
                if next.len() == known {
                    return false;
                }
            }
            E::Compose { ty, components } => match (color(*ty), &module.types[*ty].inner) {
                (Some(Some(member)), _) => next.push(components[member]),
                (None, TypeInner::Vector { size, .. }) => {
                    let count = *size as usize;
                    let last = usize::from(count == 4 && !with_alpha);
                    let is_apart = components.len() == count;
                    for (i, part) in components[..components.len() - last].iter().enumerate() {
                        // Red stays red, and the alpha is the last one.
                        let place = if is_apart { i } else { count - 1 };
                        if (is_apart || i > 0) && channel(*part) != Some(place as u32) {
                            return false;
                        }
                        next.push(*part);
                    }
                }
                _ => return false,
            },
            E::Swizzle { vector, pattern, .. } if pattern[..3] == [C::X, C::Y, C::Z] => next.push(*vector),
            E::AccessIndex { base, .. } => next.push(*base),
            E::Select { accept, reject, .. } => next.extend([*accept, *reject]),
            _ => return false,
        }
    }
    gives
}

/// A texture in main memory, without gaps between its rows.
fn bring(gpu: &Gpu, texture: &Texture, bytes: u32) -> Result<Vec<u8>> {
    let row = bytes * texture.width();
    let pitch = row.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&BufferDescriptor {
        label: Some("values"),
        size: u64::from(pitch) * u64::from(texture.height()),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: None };
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        TexelCopyBufferInfo { buffer: &buffer, layout },
        texture.size(),
    );
    let data = gpu.map_read(&buffer, gpu.submit(encoder)?)?;
    Ok(data.chunks_exact(pitch as usize).flat_map(|one| &one[..row as usize]).copied().collect())
}

/// Metres along the view, from the depth on the graphics card: 1 is near, and 0 is far or nothing.
fn distance(view: &View, depth: f32) -> f32 {
    if depth <= 0. {
        return f32::INFINITY;
    }
    let (near, far, depth) = (view.near, view.far, f64::from(depth));
    let metres = if view.parallel { far - depth * (far - near) } else { near * far / (depth * (far - near) + near) };
    metres as f32
}

/// A number with 16 bits.
fn small(bytes: [u8; 2]) -> f32 {
    let bits = u16::from_le_bytes(bytes);
    let (exponent, rest) = (i32::from(bits >> 10 & 31), f32::from(bits & 1023));
    let size = match exponent {
        0 => rest * 2f32.powi(-24),
        31 if rest > 0. => f32::NAN,
        31 => f32::INFINITY,
        _ => (1024. + rest) * 2f32.powi(exponent - 25),
    };
    if bits >> 15 == 1 { -size } else { size }
}

#[test]
fn every_surface_of_the_engine_tells_what_it_is() -> Result<()> {
    let gpu = Gpu::headless()?;
    let folder = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../gpu/shaders"));
    let (mut all, mut others) = (0, vec![]);
    for file in std::fs::read_dir(folder)?.flatten().map(|entry| entry.path()) {
        let source = std::fs::read_to_string(&file).unwrap_or_default();
        if ["opaque", "transparent"].iter().any(|pass| source.starts_with(&format!("//! pass={pass}"))) {
            let kind = Kind::new(&gpu, folder, &file.file_stem().unwrap_or_default().to_string_lossy(), None)?;
            all += 1;
            // An alpha of its own is right for what is mixed.
            if kind.state.blend != Blend::Add && !exits(&kind, kind.state.blend == Blend::None) {
                others.push(kind.name);
            }
        }
    }
    assert!(all > 20 && others == ["contact"], "{others:?} of {all}");
    Ok(())
}

/// Whether the color comes through, and whether the alpha does too.
#[test]
fn a_color_is_followed_to_the_end_of_a_shader() {
    let start = "
        struct Out { @builtin(frag_depth) depth: f32, @location(0) color: vec4f }
        fn surface_exit() -> vec4f { return vec4f(0.5); }
        fn lit() -> vec4f { return surface_exit(); }
        fn more(c: ptr<function, vec4f>) { *c *= 2.0; }";
    for (back, body, wanted) in [
        ("vec4f", "return lit();", [true; 2]),
        ("vec4f", "if at.x > 9.0 { return lit(); } let c = lit(); return vec4f(c.rgb, 1.0);", [true, false]),
        ("vec4f", "var c = lit(); c.a = 0.5; return c;", [true, false]),
        ("vec4f", "var c = lit().rgb; return vec4f(c.r, c.g, c.b, lit().a);", [true; 2]),
        ("Out", "return Out(0.5, lit());", [true; 2]),
        ("Out", "var out: Out; out.color = lit(); out.depth = 0.5; return out;", [true; 2]),
        ("Out", "var out: Out; out.depth = 0.5; return out;", [false; 2]),
        ("vec4f", "return lit() * 2.0;", [false; 2]),
        ("vec4f", "return vec4f(lit().bgr, 1.0);", [false; 2]),
        ("vec4f", "var c = lit(); c.r += 0.1; return c;", [false; 2]),
        ("vec4f", "var c = lit(); more(&c); return c;", [false; 2]),
        ("vec4f", "var c = lit(); for (var i = 0; i < 3; i++) { c[i] *= 2.0; } return c;", [false; 2]),
        ("vec4f", "if at.x > 9.0 { return vec4f(1.0); } return lit();", [false; 2]),
    ] {
        let location = if back == "Out" { "" } else { "@location(0) " };
        let end = format!("@fragment fn fs(@builtin(position) at: vec4f) -> {location}{back} {{ {body} }}");
        let module = naga::front::wgsl::parse_str(&format!("{start}\n{end}")).unwrap();
        let of = |with_alpha| hands_on(&module, &module.entry_points[0].function, with_alpha);
        assert_eq!([false, true].map(of), wanted, "{body}");
    }
}

#[test]
fn numbers_with_16_bits() {
    let all = [0x3c00u16, 0xc000, 0x3555, 0x0001, 0x7bff, 0x0000].map(|bits| small(bits.to_le_bytes()));
    assert_eq!(all, [1., -2., 0.333_251_95, 5.960_464_5e-8, 65504., 0.]);
    assert!(small(0x7e00u16.to_le_bytes()).is_nan() && small(0xfc00u16.to_le_bytes()) == f32::NEG_INFINITY);
}
