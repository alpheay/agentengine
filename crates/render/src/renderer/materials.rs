//! Shaders with their fixed pipeline state, and the parameters of all materials
//! packed into one storage buffer per shader.
use super::batch::Batch;
use crate::{Blend, Cull, Depth, Format, Pixels, Range, ShaderState, Texture as Image, TextureKind, Uniform};
use agentengine_core::{Fault, Result, jobs};
use agentengine_gpu::{Entry, Gpu, Pipeline, Pipelines, Stage, wgpu::*};
use bytemuck::{Pod, Zeroable};

use naga::valid::ModuleInfo;
use std::{
    collections::HashMap,
    num::NonZeroU64,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use util::DeviceExt;

/// The screen holds encoded sRGB with ten bits, and blending happens there.
pub(super) const SCREEN: TextureFormat = TextureFormat::Rgb10a2Unorm;
pub const DEPTH: TextureFormat = TextureFormat::Depth32Float;
pub const SHADOW: TextureFormat = TextureFormat::Depth16Unorm;
/// Color and coverage of what is drawn at half size.
pub const HALF: TextureFormat = TextureFormat::Rgba16Float;
pub const OUTPUT: TextureFormat = TextureFormat::Rgba8Unorm;
/// What a scene in [`Range::Scene`] is drawn in, and the same with a background that one can see through.
pub const LIGHT: TextureFormat = TextureFormat::Rg11b10Ufloat;
pub const CLEAR_LIGHT: TextureFormat = TextureFormat::Rgba16Float;
pub fn screen(env: &crate::Environment) -> TextureFormat {
    match (env.range, env.background.to_array()[3] < 1.0) {
        (Range::Display, false) => SCREEN,
        (Range::Display, true) => OUTPUT,
        (Range::Scene { .. }, false) => LIGHT,
        (Range::Scene { .. }, true) => CLEAR_LIGHT,
    }
}
/// Whether a target holds light instead of colors, see `include/range.wgsl`.
pub fn holds_light(format: TextureFormat) -> bool {
    matches!(format, LIGHT | CLEAR_LIGHT)
}
/// Whether its alpha tells where nothing is.
pub fn is_clear(format: TextureFormat) -> bool {
    matches!(format, OUTPUT | CLEAR_LIGHT)
}
pub(super) type TargetKey = (u32, TextureFormat, Extra);

/// Parts of the shaders that only some pictures have. The others get pipelines without them, because a number alone
/// would let Metal round old pictures differently.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Extra {
    /// See `include/seen.wgsl`.
    pub occlusion: bool,
    /// Holes that are cut out for every sample, see `fs_held` in `include/model.wgsl`.
    pub holes: bool,
    /// Fog and ambient light differ between the sides of the sky.
    pub sides: bool,
    /// See `include/air.wgsl`.
    pub air: bool,
    /// See `include/smoke.wgsl`.
    pub smoke: bool,
    /// `PROBES` in `include/around.wgsl`.
    pub probes: u8,
}
/// What the pipelines of a picture depend on. Another one needs another [`ScenePass`](super::ScenePass).
pub fn target(quality: &super::Quality, env: &crate::Environment) -> TargetKey {
    let holes = quality.smoothing == super::Smoothing::Best && quality.samples == 4;
    let zero = |axes: &[agentengine_core::Vec3]| axes.iter().all(|axis| *axis == agentengine_core::Vec3::ZERO);
    let sides = !zero(&env.ambient_along) || env.fog.is_some_and(|fog| !zero(&fog.around));
    let occlusion = env.occlusion.is_some_and(|o| o.is_on());
    let probes = env.probes.as_ref().map_or(0, |probes| if probes.grids.len() == 1 { 1 } else { 2 });
    let extra = Extra { occlusion, holes, sides, air: env.air.is_some(), smoke: env.guest_shadows, probes };
    (quality.samples, screen(env), extra)
}

/// What the pipelines of two pictures do not have in common.
fn apart((samples, format, extra): TargetKey, other: TargetKey) -> Vec<&'static str> {
    [
        (samples != other.0, "sample count"),
        (holds_light(format) != holds_light(other.1), "range"),
        (is_clear(format) != is_clear(other.1), "background alpha"),
        (extra.holes != other.2.holes, "smoothing"),
        (extra.occlusion != other.2.occlusion, "occlusion"),
        (extra.air != other.2.air, "air"),
        (extra.smoke != other.2.smoke, "guest shadows"),
        (extra.sides != other.2.sides, "light that is not the same on all sides (ambient_along, Fog::around)"),
        (extra.probes != other.2.probes, "count of probe grids (none, one or several)"),
    ]
    .into_iter()
    .filter_map(|(differs, name)| differs.then_some(name))
    .collect()
}

/// A vertex without its position, which has a buffer of its own for the shadow pass.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct Attributes {
    pub normal: [u16; 2],
    pub tangent: [u16; 2],
    pub color: [u8; 4],
    pub uv: [f32; 2],
    pub uv2: [f32; 2],
}

#[derive(Clone)]
struct Slot {
    binding: u32,
    name: String,
    view: TextureViewDimension,
}

/// The constants that the renderer gives to pipelines. In a material a field with such a name is something else.
const OWN: [&str; 12] = [
    "AFTER_CURVE",
    "AIR",
    "AT_CUBEMAP_PASS",
    "EARLY",
    "EVERY_LIGHT",
    "OCCLUDED",
    "PRESERVE_ALPHA",
    "PROBES",
    "SCENE_LIGHT",
    "SKY_SIDES",
    "SMOKE",
    "SURFACE_PASS",
];
/// One shader of the game.
#[derive(Clone)]
pub struct Kind {
    pub name: String,
    /// Differs from the name for further variants of the same shader.
    pub(super) label: String,
    /// The shader's `override` constants with the name of a parameter, and
    /// the value that all members have in common.
    pub(super) constants: Vec<(String, f64)>,
    pub state: ShaderState,
    pub module: std::sync::Arc<naga::Module>,
    /// Each time that a shader is read it gets another one. wgpu gives an equal `layout` to all with equal bindings, also
    /// to the next text of the same file.
    pub(super) number: u64,
    /// The struct behind `materials`, if the shader has parameters.
    params: Option<(naga::Handle<naga::Type>, u32)>,
    slots: Vec<Slot>,
    binding: u32,
    pub(super) layout: BindGroupLayout,
    entries: Vec<BindGroupLayoutEntry>,
    base: bool,
    /// From a registry of the program at its start. Only such a shader may be part of a bundle,
    /// which trusts its rows. One that was read from a file later is checked by wgpu.
    declared: bool,
    /// Its shadow changes with `frame.time`.
    pub waves: bool,
    /// Its text with all that it includes, and a number for that as soon as somebody asks.
    text: std::sync::Arc<String>,
    hash: std::sync::OnceLock<u64>,
}

impl Kind {
    pub(super) fn new(gpu: &Gpu, folder: &Path, name: &str, registered: Option<&crate::Shader>) -> Result<Self> {
        let path = folder.join(name).with_extension("wgsl");
        let fault = |cause: &str| Fault::new(cause).at(path.display().to_string(), 0);
        let registered = registered.filter(|s| s.path.as_ref() == Some(&path));
        let (text, state, module, info) = if let Some(shader) = registered {
            (shader.source.clone().into(), shader.state.clone(), shader.module.clone(), shader.info.clone())
        } else {
            let loaded = agentengine_gpu::reflect(&path)?;
            let state = ShaderState::parse(&loaded.source).map_err(|e| {
                let line = e.line;
                e.at(path.display().to_string(), line)
            })?;
            state.validate(&loaded.module).map_err(|e| {
                let line = e.line;
                e.at(path.display().to_string(), line)
            })?;
            (loaded.source.into(), state, std::sync::Arc::new(loaded.module), std::sync::Arc::new(loaded.info))
        };
        if state.depth == Depth::Prepass {
            return Err(fault("depth=prepass needs an alpha-tested depth stage, unsupported by this renderer"));
        }
        let mut params = None;
        let mut binding = 0;
        let mut slots = Vec::new();
        let mut entries = Vec::new();
        // The sampler in WGSL determines filterability, even when the first
        // material binds only a white placeholder instead of a float map.
        for (handle, global) in module.global_variables.iter() {
            let Some(at) = global.binding.as_ref().filter(|b| b.group == 1) else {
                continue;
            };
            let ty = match module.types[global.ty].inner {
                naga::TypeInner::Array { base, stride, .. } => {
                    binding = at.binding;
                    params = Some((base, stride));
                    BindingType::Buffer {
                        ty: BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: true,
                        min_binding_size: NonZeroU64::new(stride.into()),
                    }
                }
                naga::TypeInner::Image { dim, arrayed, .. } => {
                    let view = match (dim, arrayed) {
                        (naga::ImageDimension::D3, _) => TextureViewDimension::D3,
                        (naga::ImageDimension::Cube, _) => TextureViewDimension::Cube,
                        (_, true) => TextureViewDimension::D2Array,
                        _ => TextureViewDimension::D2,
                    };
                    let name = global.name.clone().unwrap_or_default();
                    let filterable = (0..module.entry_points.len()).any(|i| {
                        info.get_entry_point(i).sampling_set.iter().any(|pair| {
                            pair.image == handle
                                && module.global_variables[pair.sampler]
                                    .binding
                                    .as_ref()
                                    .is_none_or(|b| b.group != 0 || !matches!(b.binding, 4 | 5))
                        })
                    });
                    slots.push(Slot { binding: at.binding, name, view });
                    BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable },
                        view_dimension: view,
                        multisampled: false,
                    }
                }
                _ => return Err(fault("Unknown kind of binding in group 1")),
            };
            entries.push(BindGroupLayoutEntry {
                binding: at.binding,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                ty,
                count: None,
            });
        }
        entries.sort_by_key(|e| e.binding);
        static READ: AtomicU64 = AtomicU64::new(0);
        let layout =
            gpu.device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some(name), entries: &entries });
        Ok(Self {
            text,
            hash: Default::default(),
            waves: state.own_shadow && super::lamps::reads_time(&module),
            name: name.into(),
            label: name.into(),
            constants: Vec::new(),
            state,
            module,
            number: READ.fetch_add(1, Ordering::Relaxed),
            params,
            slots,
            binding,
            layout,
            entries,
            base: true,
            declared: registered.is_some(),
        })
    }

    /// The values one material gives to the constants of the shader.
    fn constants(&self, material: &Fields) -> Vec<(String, f64)> {
        let overrides = self.module.overrides.iter();
        overrides
            .filter_map(|(_, o)| {
                let name = o.name.as_ref().filter(|name| !OWN.contains(&name.as_str()))?;
                let (_, values) = parameter(material, &name.to_lowercase())?;
                Some((name.clone(), *values.first()?))
            })
            .collect()
    }

    fn select(&self, fields: &Fields, variants: bool) -> Result<usize> {
        let variant =
            self.state.variants.iter().position(|v| v.fits(|name, i| parameter(fields, name)?.1.get(i).copied()));
        let mut selected = if variants { variant.map_or(0, |v| v + 1) } else { 0 };
        for (i, (name, params)) in self.state.defines.iter().enumerate() {
            let count = params.iter().filter(|p| fields.contains_key(*p)).count();
            if count != 0 {
                if count != params.len() || selected > self.state.variants.len() {
                    return Err(Fault::new(format!("Incomplete or conflicting {name}")));
                }
                selected = self.state.variants.len() + 1 + i;
            }
        }
        Ok(selected)
    }
    fn image<'a>(&self, fields: &'a Fields, name: &str) -> &'a Image {
        match fields.get(name) {
            Some(Uniform::Texture(t)) => t,
            _ if self.state.black.iter().any(|n| n == name) => &Image::Black,
            _ => &Image::White,
        }
    }
    /// Append one material to the buffer of its shader.
    fn pack(&self, fields: &Fields, index: usize, out: &mut Vec<u8>) -> Result<()> {
        let Some((ty, stride)) = self.params else {
            return Ok(());
        };
        let naga::TypeInner::Struct { members, .. } = &self.module.types[ty].inner else {
            return Err(Fault::new("Material must be a struct").at(self.name.clone(), 0));
        };
        let start = out.len();
        out.resize(start + stride as usize, 0);
        for member in members {
            let name = member.name.as_deref().unwrap_or_default();
            if self.state.defines.values().flatten().any(|f| f == name) && !fields.contains_key(name) {
                continue;
            }
            let (width, values) = parameter(fields, name).ok_or_else(|| {
                Fault::new(format!("Material {index} has no parameter {name}"))
                    .at(format!("{}.wgsl", self.name), 0)
                    .fix("Compare the uniforms of the shader with the dump")
            })?;
            self.write(member.ty, &values, width, &mut out[start + member.offset as usize..]);
        }
        Ok(())
    }

    fn write(&self, ty: naga::Handle<naga::Type>, values: &[f64], width: usize, out: &mut [u8]) {
        let put = |scalar: naga::Scalar, i: usize, at: usize, out: &mut [u8]| {
            let v = values.get(i).copied().unwrap_or(0.0);
            let bytes = match scalar.kind {
                naga::ScalarKind::Float => (v as f32).to_le_bytes(),
                naga::ScalarKind::Sint => (v as i32).to_le_bytes(),
                _ => (v as u32).to_le_bytes(),
            };
            out[at..at + 4].copy_from_slice(&bytes);
        };
        match self.module.types[ty].inner {
            naga::TypeInner::Scalar(s) => put(s, 0, 0, out),
            naga::TypeInner::Vector { size, scalar } => (0..size as usize).for_each(|i| put(scalar, i, i * 4, out)),
            naga::TypeInner::Matrix { columns, rows, scalar } => {
                let (rows, stride) = (rows as usize, if rows as usize == 2 { 8 } else { 16 });
                for c in 0..columns as usize {
                    (0..rows).for_each(|r| put(scalar, c * rows + r, c * stride + r * 4, out));
                }
            }
            naga::TypeInner::Array { base, size: naga::ArraySize::Constant(n), stride } => {
                let own = match self.module.types[base].inner {
                    naga::TypeInner::Vector { size, .. } => size as usize,
                    _ => 1,
                };
                let width = if width == 0 { own } else { width };
                for (i, item) in values.chunks(width).take(n.get() as usize).enumerate() {
                    self.write(base, item, 0, &mut out[i * stride as usize..]);
                }
            }
            _ => {}
        }
    }
}

type Fields = HashMap<String, Uniform>;
fn parameter(fields: &Fields, name: &str) -> Option<(usize, Vec<f64>)> {
    let field = fields.get(name).or_else(|| fields.get(name.trim_end_matches('_')))?;
    fn collect(v: &Uniform, out: &mut Vec<f64>) -> usize {
        match v {
            Uniform::Float(x) => out.push((*x).into()),
            Uniform::Signed(x) => out.push((*x).into()),
            Uniform::Unsigned(x) => out.push((*x).into()),
            Uniform::Vec2(x) => out.extend(x.map(f64::from)),
            Uniform::Vec3(x) => out.extend(x.map(f64::from)),
            Uniform::Vec4(x) => out.extend(x.map(f64::from)),
            Uniform::Mat3(x) => out.extend(x.iter().flatten().copied().map(f64::from)),
            Uniform::Mat4(x) => out.extend(x.iter().flatten().copied().map(f64::from)),
            Uniform::Array(a) => {
                for x in a {
                    collect(x, out);
                }
            }
            Uniform::Numbers(a, width) => {
                out.extend(a);
                return *width;
            }
            Uniform::Texture(_) => {}
        }
        0
    }
    let mut out = vec![];
    let width = collect(field, &mut out);
    Some((width, out))
}
/// What the scene needs to draw with one material.
#[derive(Clone)]
pub struct Bound {
    pub kind: usize,
    /// Where its parameters start in the buffer of its shader, if that has any.
    pub row: Option<u32>,
    base: usize,
    buffer: Buffer,
    textures: Vec<Image>,
    /// Equal for materials that can share one draw call state.
    pub group: usize,
}

#[derive(Clone)]
pub struct Materials {
    pub kinds: Vec<Kind>,
    /// Per material of the dump.
    pub bound: Vec<Option<Bound>>,
    pub groups: Vec<BindGroup>,
    pub color: Vec<Option<RenderPipeline>>,
    /// For objects that only the sun and the fill light reach.
    pub plain: Vec<Option<RenderPipeline>>,
    pub shadow: Vec<Option<RenderPipeline>>,
    pub two_sided: Vec<Option<RenderPipeline>>,
    pub half: Vec<Option<RenderPipeline>>,
    /// For a shader at half size that has its own way back to the full one, `fs_over`.
    pub over: Vec<Option<RenderPipeline>>,
    /// For shaders with early parts: their smaller pass and the surface that uses it.
    pub early: Vec<Option<[RenderPipeline; 2]>>,
    pub plain_shadow: [RenderPipeline; 3],
    /// The same for the depth that occlusion is measured in, seen by the camera: of shaders that move or cut their
    /// surface, and of all others by the side that is left out.
    pub depth: Vec<Option<RenderPipeline>>,
    pub plain_depth: Option<[RenderPipeline; 3]>,
    pub upsample: RenderPipeline,
    /// Draws the sky into the reflection.
    pub cube: Vec<Option<RenderPipeline>>,
    pub blur: RenderPipeline,
    /// The first level and the others.
    pub halo: [RenderPipeline; 2],
    pub copy_depth: RenderPipeline,
    pub unpack: ComputePipeline,
    pub halve: ComputePipeline,
    pub soften: ComputePipeline,
}

/// The bind group layouts of the shared groups.
#[derive(Clone)]
pub struct Layouts {
    pub frame: BindGroupLayout,
    pub light: BindGroupLayout,
    /// A picture and the depth of the solid scene.
    pub scene: BindGroupLayout,
    pub early: BindGroupLayout,
    pub blur: BindGroupLayout,
    pub depth: [BindGroupLayout; 2],
    pub unpack: BindGroupLayout,
    pub halve: BindGroupLayout,
    pub soften: BindGroupLayout,
    pub compact: [BindGroupLayout; 4],
    /// What the groups of the render pipelines consist of.
    entries: Vec<(BindGroupLayout, Vec<BindGroupLayoutEntry>)>,
}

pub fn buffer_entry(binding: u32, ty: BufferBindingType) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::VERTEX_FRAGMENT,
        ty: BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}
fn texture_entry(
    binding: u32,
    sample_type: TextureSampleType,
    view_dimension: TextureViewDimension,
) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty: BindingType::Texture { sample_type, view_dimension, multisampled: false },
        count: None,
    }
}

// One binding list per entry point in world/compact.wgsl.
pub(super) const COMPACT: [(&str, &[usize]); 4] = [
    ("classify", &[0, 1, 2, 3, 4, 8]),
    ("offsets", &[0, 2, 4, 5]),
    ("scatter", &[0, 1, 2, 4, 5, 6, 7, 8]),
    ("move_nodes", &[6, 7, 8]),
];
impl Layouts {
    pub fn new(device: &Device) -> Self {
        let known = std::cell::RefCell::new(vec![]);
        let make = |label, entries: &[BindGroupLayoutEntry]| {
            let made = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some(label), entries });
            known.borrow_mut().push((made.clone(), entries.to_vec()));
            made
        };
        let storage = BufferBindingType::Storage { read_only: true };
        let of_pixel =
            |binding, ty| BindGroupLayoutEntry { visibility: ShaderStages::FRAGMENT, ..buffer_entry(binding, ty) };
        let mut frame = vec![
            buffer_entry(0, BufferBindingType::Uniform),
            buffer_entry(1, storage),
            buffer_entry(2, storage),
            buffer_entry(3, storage),
        ];
        frame.extend((4..14).map(|binding| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            // The two that never blend texels also read 32-bit height maps.
            ty: BindingType::Sampler(if binding < 6 {
                SamplerBindingType::NonFiltering
            } else {
                SamplerBindingType::Filtering
            }),
            count: None,
        }));
        // Which lamps reach a pixel, and where their shadows are.
        frame.extend(
            [14, 15].map(|b| BindGroupLayoutEntry { visibility: ShaderStages::FRAGMENT, ..buffer_entry(b, storage) }),
        );
        let smooth = TextureSampleType::Float { filterable: true };
        let sampler = |binding| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::FRAGMENT,
            ty: BindingType::Sampler(SamplerBindingType::Filtering),
            count: None,
        };
        let compute = |entry| BindGroupLayoutEntry { visibility: ShaderStages::COMPUTE, ..entry };
        let target = BindGroupLayoutEntry {
            binding: 1,
            visibility: ShaderStages::COMPUTE,
            ty: BindingType::StorageTexture {
                access: StorageTextureAccess::WriteOnly,
                format: OUTPUT,
                view_dimension: TextureViewDimension::D2Array,
            },
            count: None,
        };
        // These groups live as long as their view textures. Every shader set
        // must consume the same layouts when it replaces the pipelines.
        let mut all = Self {
            entries: vec![],
            blur: make("blur", &[texture_entry(0, smooth, TextureViewDimension::D2), sampler(1)]),
            depth: [0, 1].map(|binding| {
                make(
                    "copy depth",
                    &[BindGroupLayoutEntry {
                        binding,
                        visibility: ShaderStages::FRAGMENT,
                        ty: BindingType::Texture {
                            sample_type: TextureSampleType::Depth,
                            view_dimension: TextureViewDimension::D2,
                            multisampled: binding == 0,
                        },
                        count: None,
                    }],
                )
            }),
            unpack: make("unpack", &[compute(texture_entry(0, smooth, TextureViewDimension::D2)), target]),
            halve: make("halve", &[target, compute(texture_entry(5, smooth, TextureViewDimension::D2Array))]),
            soften: make(
                "soften",
                &[
                    target,
                    compute(texture_entry(2, smooth, TextureViewDimension::Cube)),
                    compute(sampler(3)),
                    compute(buffer_entry(4, BufferBindingType::Uniform)),
                ],
            ),
            compact: COMPACT.map(|(name, bindings)| {
                let entries = bindings
                    .iter()
                    .map(|&b| {
                        compute(buffer_entry(
                            b as u32,
                            BufferBindingType::Storage { read_only: !matches!(b, 4 | 5 | 7) },
                        ))
                    })
                    .collect::<Vec<_>>();
                make(name, &entries)
            }),
            frame: make("frame", &frame),
            light: make(
                "light",
                &[
                    texture_entry(0, TextureSampleType::Depth, TextureViewDimension::D2),
                    BindGroupLayoutEntry {
                        binding: 1,
                        visibility: ShaderStages::FRAGMENT,
                        ty: BindingType::Sampler(SamplerBindingType::Comparison),
                        count: None,
                    },
                    texture_entry(2, smooth, TextureViewDimension::Cube),
                    texture_entry(3, TextureSampleType::Depth, TextureViewDimension::D2),
                    // How much of the light from everywhere arrives, or white.
                    texture_entry(4, smooth, TextureViewDimension::D2),
                    // The air up to each place, or nothing.
                    texture_entry(5, smooth, TextureViewDimension::D3),
                    // Smoke before the sun and before the lamps, or white.
                    texture_entry(6, smooth, TextureViewDimension::D2),
                    texture_entry(7, smooth, TextureViewDimension::D2),
                    // The probes: how far they see, their light, where they are and who sees what. Or nothing.
                    of_pixel(8, BufferBindingType::Uniform),
                    texture_entry(9, smooth, TextureViewDimension::D2),
                    texture_entry(10, smooth, TextureViewDimension::D3),
                    of_pixel(11, storage),
                    texture_entry(12, smooth, TextureViewDimension::D3),
                ],
            ),
            early: make(
                "early colors",
                &[
                    texture_entry(0, smooth, TextureViewDimension::D2),
                    texture_entry(1, smooth, TextureViewDimension::D2),
                ],
            ),
            scene: make(
                "scene behind",
                &[
                    texture_entry(0, smooth, TextureViewDimension::D2),
                    texture_entry(1, TextureSampleType::Float { filterable: false }, TextureViewDimension::D2),
                ],
            ),
        };
        all.entries = known.into_inner();
        all
    }
}

pub(super) const POSITION: &[VertexAttribute] = &vertex_attr_array![0 => Float32x3];
pub(super) const REST: &[VertexAttribute] =
    &vertex_attr_array![1 => Unorm16x2, 2 => Unorm16x2, 3 => Unorm8x4, 4 => Float32x2, 5 => Float32x2];

/// Tells a shader that its early parts are ready.
fn early(mut recipe: Recipe) -> Recipe {
    recipe.constants.push(("EARLY".into(), 1.0));
    recipe
}

/// Leaves the lamps out of a shader that has them.
fn plain(mut recipe: Recipe) -> Recipe {
    recipe.constants.push(("EVERY_LIGHT".into(), 0.0));
    recipe
}

/// A pipeline layout that remembers its groups.
#[derive(Clone)]
struct Fixed {
    raw: PipelineLayout,
    groups: std::sync::Arc<[Vec<BindGroupLayoutEntry>]>,
}

/// How one render pipeline differs from the others.
#[derive(Clone)]
struct Recipe {
    layout: Fixed,
    vertex: &'static str,
    /// Position only, all attributes, or none for a triangle over the whole screen.
    buffers: usize,
    pixel: &'static str,
    fragment: &'static [TextureFormat],
    /// Runs the fragment shader without a target, only to leave out pixels.
    clips: bool,
    blend: Option<BlendState>,
    cull: Option<Face>,
    depth: Option<DepthStencilState>,
    samples: u32,
    constants: Vec<(String, f64)>,
}
impl Recipe {
    fn pixels(&self) -> bool {
        self.clips || !self.fragment.is_empty()
    }
    fn stages<'a>(&'a self, module: &'a naga::Module, info: &'a ModuleInfo) -> impl Iterator<Item = Stage<'a>> {
        let vertex = (naga::ShaderStage::Vertex, self.vertex);
        let pixel = self.pixels().then_some((naga::ShaderStage::Fragment, self.pixel));
        [vertex].into_iter().chain(pixel).map(move |(stage, entry)| Stage {
            module,
            info,
            kind: stage,
            entry,
            constants: &self.constants,
            groups: &self.layout.groups,
        })
    }
    /// From `ready`, the entry points of its stages, or else from the module.
    fn build(
        &self,
        device: &Device,
        module: &ShaderModule,
        ready: Option<&[Entry]>,
        cache: Option<&PipelineCache>,
    ) -> Pipeline {
        let buffers = [
            Some(VertexBufferLayout { array_stride: 12, step_mode: VertexStepMode::Vertex, attributes: POSITION }),
            Some(VertexBufferLayout { array_stride: 28, step_mode: VertexStepMode::Vertex, attributes: REST }),
        ];
        let target = |format: &TextureFormat| {
            Some(ColorTargetState { format: *format, blend: self.blend, write_mask: ColorWrites::ALL })
        };
        let targets: Vec<_> = self.fragment.iter().map(target).collect();
        let named = self.constants.iter().map(|(name, v)| (name.as_str(), *v));
        let constants: Vec<_> = named.collect();
        let options = PipelineCompilationOptions {
            constants: if ready.is_some() { &[] } else { &constants },
            ..Default::default()
        };
        let stage = |i: usize, name| ready.map_or((module, name), |e| (&e[i].module, e[i].name.as_str()));
        let (vertex, pixel) = (stage(0, self.vertex), self.pixels().then(|| stage(1, self.pixel)));
        Pipeline::Render(device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(&self.layout.raw),
            vertex: VertexState {
                module: vertex.0,
                entry_point: Some(vertex.1),
                compilation_options: options.clone(),
                buffers: &buffers[..self.buffers],
            },
            primitive: PrimitiveState { front_face: FrontFace::Cw, cull_mode: self.cull, ..Default::default() },
            depth_stencil: self.depth.clone(),
            multisample: MultisampleState { count: self.samples, ..Default::default() },
            fragment: pixel.map(|(module, name)| FragmentState {
                module,
                entry_point: Some(name),
                compilation_options: options,
                targets: &targets,
            }),
            multiview_mask: None,
            cache,
        }))
    }
}

pub fn depth_state(format: TextureFormat, write: bool, test: bool) -> DepthStencilState {
    DepthStencilState {
        format,
        depth_write_enabled: Some(write),
        depth_compare: Some(if test { CompareFunction::GreaterEqual } else { CompareFunction::Always }),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

impl Materials {
    /// Change one parameter row in place, without flattening an assembly
    /// or invalidating its indirect commands. A new binding needs a rebuild.
    pub fn patch(&self, gpu: &Gpu, index: usize, material: &crate::Material, variants: bool) -> Result<bool> {
        let Some(bound) = &self.bound[index] else { return Ok(false) };
        let k = &self.kinds[bound.base];
        let fields: Fields = material.fields().into_iter().collect();
        if self.base(&k.name, &k.constants(&fields))? != bound.base
            || bound.base + k.select(&fields, variants)? != bound.kind
            || k.slots.iter().zip(&bound.textures).any(|(s, t)| !t.same(k.image(&fields, &s.name)))
        {
            return Ok(false);
        }
        let mut row = vec![];
        k.pack(&fields, index, &mut row)?;
        if let Some(start) = bound.row {
            gpu.queue.write_buffer(&bound.buffer, u64::from(start), &row);
        }
        Ok(true)
    }
    pub fn new(
        gpu: &Gpu,
        scene: &Batch,
        shaders: &Path,
        layouts: &Layouts,
        quality: &super::Quality,
        cache: &mut Programs,
        textures: &mut Textures,
        previous: Option<(&super::ScenePass, &[u64])>,
    ) -> Result<Self> {
        let device = &gpu.device;
        let mut names = Vec::new();
        for m in &scene.materials {
            if !names.contains(&m.shader()) {
                names.push(m.shader());
            }
        }
        // One shader owns one parameter buffer. A new terrain material should
        // not recreate the ship's tables (or vice versa). Keep row order and
        // rebuild the whole shader if even one binding or revision changed.
        let mut reuse = HashMap::new();
        if let Some((pass, revisions)) = previous.filter(|_| cache.sealed) {
            for &name in &names {
                let mut old = pass.batch.materials.iter().enumerate().filter(|(_, m)| m.shader() == name);
                let mut rows = Vec::new();
                let same = scene.materials.iter().enumerate().filter(|(_, m)| m.shader() == name).all(|(i, m)| {
                    let Some((j, before)) = old.next() else { return false };
                    rows.push((i, j));
                    before.same(m) && revisions[j] == m.revision()
                });
                if same && old.next().is_none() {
                    reuse.insert(name, (&pass.materials, rows));
                }
            }
        }
        let fields: Vec<Fields> = scene
            .materials
            .iter()
            .map(|m| if reuse.contains_key(m.shader()) { Fields::default() } else { m.fields().into_iter().collect() })
            .collect();
        // First, because what a view has that was not loaded says more than its sky.
        let key = target(quality, &scene.environment);
        cache.open(key)?;
        cache.sources(gpu, shaders, &names, None)?;
        let requested: Vec<_> = scene
            .materials
            .iter()
            .zip(&fields)
            .map(|(m, f)| {
                let kind = &cache.sources[m.shader()];
                (m.shader(), kind.constants(f))
            })
            .collect();
        let variants = quality.variants;
        cache.ensure(gpu, shaders, layouts, key, &requested)?;
        let template = &cache.loaded[&key];
        let mut groups = vec![];
        let mut bound = vec![None; fields.len()];
        for name in names {
            if let Some((old, rows)) = reuse.remove(name) {
                // Texture groups are consecutive within each shader, in order
                // of first use. Other shaders may have moved in the list.
                let start = groups.len();
                let first = old.bound[rows[0].1].as_ref().expect("bound material").group;
                for (i, j) in rows {
                    let mut entry = old.bound[j].clone().expect("bound material");
                    let index = start + (entry.group - first);
                    if index == groups.len() {
                        groups.push(old.groups[entry.group].clone());
                    }
                    entry.group = index;
                    bound[i] = Some(entry);
                }
                continue;
            }
            let kind = &cache.sources[name];
            let mut members = vec![];
            let mut packed = vec![];
            // Every draw binds its own row, and a binding starts at such a multiple.
            let align = device.limits().min_storage_buffer_offset_alignment as usize;
            for (i, m) in scene.materials.iter().enumerate().filter(|(_, m)| m.shader() == kind.name) {
                if m.typed() {
                    crate::shaders::check(
                        &kind.module,
                        fields[i].iter().map(|(n, v)| (n.as_str(), v.clone())).collect(),
                        &kind.state,
                    )
                    .map_err(|e| e.at(format!("{}.wgsl", kind.name), 1))?;
                }
                let row = kind.params.map(|_| packed.len() as u32);
                kind.pack(&fields[i], i, &mut packed)?;
                packed.resize(packed.len().next_multiple_of(align), 0);
                members.push((i, row));
            }
            // One parameter buffer and one texture table across all variants.
            let buffer =
                agentengine_gpu::initialized(gpu, &kind.name, &packed, BufferUsages::STORAGE | BufferUsages::COPY_DST)?;
            let mut known = HashMap::new();
            for (m, row) in members {
                let first = template.base(name, &requested[m].1)?;
                let selected = kind.select(&fields[m], variants)?;
                let mut images = vec![];
                let mut set = vec![];
                for s in &kind.slots {
                    let tex = kind.image(&fields[m], &s.name);
                    images.push(tex.clone());
                    set.push(textures.bind(gpu, tex, s.view)?);
                }
                let group = *known.entry(set.clone()).or_insert_with(|| {
                    let mut entries = Vec::new();
                    if let Some((_, stride)) = kind.params {
                        let row = BufferBinding { buffer: &buffer, offset: 0, size: NonZeroU64::new(stride.into()) };
                        entries.push(BindGroupEntry { binding: kind.binding, resource: BindingResource::Buffer(row) })
                    }
                    for (s, &i) in kind.slots.iter().zip(&set) {
                        entries.push(BindGroupEntry {
                            binding: s.binding,
                            resource: BindingResource::TextureView(&textures.views[i]),
                        });
                    }
                    groups.push(device.create_bind_group(&BindGroupDescriptor {
                        label: Some(&kind.name),
                        layout: &kind.layout,
                        entries: &entries,
                    }));
                    groups.len() - 1
                });
                bound[m] = Some(Bound {
                    base: first,
                    buffer: buffer.clone(),
                    textures: images,
                    kind: first + selected,
                    row,
                    group,
                });
            }
        }
        gpu.check()?;
        Ok(Self { bound, groups, ..template.clone() })
    }
    fn base(&self, name: &str, constants: &[(String, f64)]) -> Result<usize> {
        let find = |values: &[(String, f64)]| {
            self.kinds.iter().position(|k| k.base && k.name == name && k.constants == values)
        };
        find(constants).or_else(|| find(&[])).ok_or_else(|| unloaded(name))
    }
    /// Declare the pipelines for `kinds`. Those that all targets have in common are in `shared`.
    fn draft(
        gpu: &Gpu,
        shaders: &Path,
        layouts: &Layouts,
        (samples, format, extra): TargetKey,
        kinds: Vec<Kind>,
        shared: Option<&Materials>,
        list: &mut Pipelines,
    ) -> Result<Draft> {
        let prefix = format!("{samples} {format:?} {extra:?} ");
        let entries = |group: &BindGroupLayout| {
            let own = kinds.iter().map(|k| (&k.layout, &k.entries));
            let mut all = layouts.entries.iter().map(|(l, e)| (l, e)).chain(own);
            all.find(|(l, _)| *l == group).map(|(_, e)| e.clone()).expect("a layout of the renderer")
        };
        let layout = |groups: &[Option<&BindGroupLayout>]| Fixed {
            raw: gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: groups,
                immediate_size: 0,
            }),
            groups: groups.iter().map(|g| g.map(entries).unwrap_or_default()).collect(),
        };
        let mut recipes: Vec<(String, String, Recipe)> = vec![];
        let mut add = |name: String, file: &str, recipe: Recipe| -> Result<()> {
            recipes.push((format!("{prefix}{name}"), file.to_owned(), recipe));
            Ok(())
        };
        let shadow_state = || Some(depth_state(SHADOW, true, true));
        let screen = Recipe {
            layout: layout(&[]),
            vertex: "vs",
            buffers: 0,
            pixel: "fs",
            fragment: match format {
                OUTPUT => &[OUTPUT],
                LIGHT => &[LIGHT],
                CLEAR_LIGHT => &[CLEAR_LIGHT],
                _ => &[SCREEN],
            },
            clips: false,
            blend: None,
            cull: None,
            depth: None,
            samples: 1,
            constants: Vec::new(),
        };
        // As Godot: what is added counts its alpha twice, what is mixed once.
        let premade = |alpha: BlendFactor, dest: BlendFactor| {
            let part = |src_factor| BlendComponent { src_factor, dst_factor: dest, operation: BlendOperation::Add };
            Some(BlendState { color: part(BlendFactor::SrcAlpha), alpha: part(alpha) })
        };
        let light = holds_light(format);
        for kind in &kinds {
            let s = &kind.state;
            if light {
                super::range::check(kind)?;
            }
            let mut used = vec![Some(&layouts.frame), Some(&kind.layout), Some(&layouts.light)];
            if s.early {
                used.push(Some(&layouts.early));
            } else if s.reads_scene {
                used.push(Some(&layouts.scene));
            }
            let mut constants = kind.constants.clone();
            let mut tell = |wanted: bool, name: &str, value| {
                if wanted && kind.module.overrides.iter().any(|(_, o)| o.name.as_deref() == Some(name)) {
                    constants.push((name.to_owned(), value));
                }
            };
            tell(light, "SCENE_LIGHT", 1.);
            tell(extra.sides, "SKY_SIDES", 1.);
            tell(extra.smoke, "SMOKE", 1.);
            tell(extra.probes > 0, "PROBES", f64::from(extra.probes));
            tell(extra.occlusion, "OCCLUDED", if s.pass == crate::Pass::Opaque { 1. } else { 2. });
            tell(extra.air, "AIR", if s.blend == Blend::Add { 2. } else { 1. });
            let has = |entry: &str| kind.module.entry_points.iter().any(|e| e.name == entry);
            // Without a hole there is nothing to look for.
            let holes = extra.holes && s.own_shadow && has("fs_held");
            let color = Recipe {
                layout: layout(&used),
                buffers: 2,
                pixel: if holes { "fs_held" } else { "fs" },
                blend: match s.blend {
                    Blend::None => None,
                    Blend::Add => premade(BlendFactor::SrcAlpha, BlendFactor::One),
                    Blend::Mix => premade(BlendFactor::One, BlendFactor::OneMinusSrcAlpha),
                },
                cull: match s.cull {
                    Cull::Front => Some(Face::Front),
                    Cull::Back => Some(Face::Back),
                    Cull::None => None,
                },
                depth: Some(depth_state(DEPTH, s.depth == Depth::Write, s.depth != Depth::None)),
                samples,
                constants,
                ..screen.clone()
            };
            let name = kind.name.as_str();
            match s.pass {
                crate::Pass::Post => {
                    let used = [Some(&layouts.frame), Some(&kind.layout), None, Some(&layouts.early)];
                    let mut constants = kind.constants.clone();
                    if is_clear(format) {
                        constants.push(("PRESERVE_ALPHA".to_owned(), 1.));
                    }
                    if light {
                        constants.extend(["SCENE_LIGHT", "AFTER_CURVE"].map(|name| (name.to_owned(), 1.)));
                    }
                    let lens = Recipe { layout: layout(&used), fragment: &[OUTPUT], constants, ..screen.clone() };
                    if s.early {
                        let half = Recipe { pixel: "fs_half", fragment: &[HALF], ..lens.clone() };
                        add(format!("{} early", kind.label), name, half)?;
                        add(format!("{} late", kind.label), name, early(lens.clone()))?;
                    }
                    add(kind.label.clone(), name, lens)?;
                }
                crate::Pass::Sky => {
                    let used = layout(&[Some(&layouts.frame), Some(&kind.layout), Some(&layouts.light)]);
                    let sky = Recipe { layout: used, buffers: 0, ..color.clone() };
                    let mut constants = kind.constants.clone();
                    constants.push(("AT_CUBEMAP_PASS".into(), 1.0));
                    let cube = Recipe { fragment: &[OUTPUT], depth: None, samples: 1, constants, ..sky.clone() };
                    add(format!("{} cube", kind.label), name, cube)?;
                    let depth = Some(depth_state(DEPTH, false, true));
                    add(kind.label.clone(), name, Recipe { depth, cull: None, ..sky })?;
                }
                _ => {
                    if s.own_shadow {
                        let used = layout(&[Some(&layouts.frame), Some(&kind.layout)]);
                        // Half a thing has half a shadow.
                        let cut = kind.constants.iter().any(|(name, _)| name == "CUT_AWAY");
                        let shadow = Recipe {
                            layout: used,
                            vertex: if cut { "vs_cut" } else { "vs_shadow" },
                            pixel: "fs_cut",
                            clips: cut,
                            fragment: &[],
                            blend: None,
                            depth: shadow_state(),
                            samples: 1,
                            ..color.clone()
                        };
                        if shadow.cull.is_some() {
                            add(format!("{} two-sided", kind.label), name, Recipe { cull: None, ..shadow.clone() })?;
                        }
                        if extra.occlusion && s.depth == Depth::Write {
                            let depth = Some(depth_state(DEPTH, true, true));
                            add(format!("{} depth", kind.label), name, Recipe { depth, ..shadow.clone() })?;
                        }
                        add(format!("{} shadow", kind.label), name, shadow)?;
                    }
                    if s.half {
                        let pixel = if has("fs_half") { "fs_half" } else { "fs" };
                        let half =
                            Recipe { pixel, fragment: &[HALF], blend: None, depth: None, samples: 1, ..color.clone() };
                        add(format!("{} half", kind.label), name, half)?;
                        if has("fs_over") {
                            let over = Recipe { pixel: "fs_over", ..color.clone() };
                            add(format!("{} over", kind.label), name, over)?;
                        }
                    }
                    if s.early {
                        let half = Recipe {
                            layout: layout(&used[..3]),
                            pixel: "fs_half",
                            fragment: &[HALF, HALF],
                            samples: 1,
                            ..color.clone()
                        };
                        add(format!("{} early", kind.label), name, half)?;
                        add(format!("{} late", kind.label), name, early(color.clone()))?;
                    }
                    if kind.module.overrides.iter().any(|(_, o)| o.name.as_deref() == Some("EVERY_LIGHT")) {
                        add(format!("{} plain", kind.label), name, plain(color.clone()))?;
                    }
                    add(kind.label.clone(), name, color)?;
                }
            }
        }
        let plain = Recipe {
            layout: layout(&[Some(&layouts.frame)]),
            buffers: 1,
            fragment: &[],
            cull: Some(Face::Back),
            depth: shadow_state(),
            ..screen.clone()
        };
        if extra.occlusion && shared.is_none_or(|s| s.plain_depth.is_none()) {
            let plain = Recipe { depth: Some(depth_state(DEPTH, true, true)), ..plain.clone() };
            add("depth front".into(), "shadow", Recipe { cull: Some(Face::Front), ..plain.clone() })?;
            add("depth both".into(), "shadow", Recipe { cull: None, ..plain.clone() })?;
            add("depth".into(), "shadow", plain)?;
        }
        if shared.is_none() {
            add("shadow front".into(), "shadow", Recipe { cull: Some(Face::Front), ..plain.clone() })?;
            add("shadow both".into(), "shadow", Recipe { cull: None, ..plain.clone() })?;
            add("shadow".into(), "shadow", plain)?;
            let over = Recipe {
                layout: layout(&[Some(&layouts.scene)]),
                blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                depth: Some(depth_state(DEPTH, false, false)),
                samples,
                constants: if light { vec![("SCENE_LIGHT".into(), 1.)] } else { vec![] },
                ..screen.clone()
            };
            add("upsample".into(), "upsample", over)?;
            for (name, format, group) in [
                ("blur", format, &layouts.blur),
                ("halo", HALF, &layouts.blur),
                ("halo next", HALF, &layouts.blur),
                ("copy_depth", TextureFormat::R32Float, &layouts.depth[usize::from(samples == 1)]),
            ] {
                let fixed = layout(&[Some(group)]).raw;
                let path = shaders.join(name.split(' ').next().unwrap_or(name)).with_extension("wgsl");
                let constants: &[_] = if light && name == "halo" { &[("SCENE_LIGHT", 1.)] } else { &[] };
                let entry = match name {
                    "copy_depth" if samples == 1 => "fs_single",
                    "halo next" => "fs_next",
                    _ => "fs",
                };
                list.declare(&format!("{prefix}{name}"), path, move |d, module, cache| {
                    Pipeline::Render(d.create_render_pipeline(&RenderPipelineDescriptor {
                        label: Some(name),
                        layout: Some(&fixed),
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
                            entry_point: Some(entry),
                            compilation_options: PipelineCompilationOptions { constants, ..Default::default() },
                            targets: &[Some(format.into())],
                        }),
                        multiview_mask: None,
                        cache,
                    }))
                })?;
            }
            for (name, group) in [("unpack", &layouts.unpack), ("halve", &layouts.halve), ("blur", &layouts.soften)] {
                let fixed = layout(&[Some(group)]).raw;
                list.declare(
                    &format!("{prefix}reflection {name}"),
                    shaders.join("reflection.wgsl"),
                    move |d, module, cache| {
                        Pipeline::Compute(d.create_compute_pipeline(&ComputePipelineDescriptor {
                            label: Some(name),
                            layout: Some(&fixed),
                            module,
                            entry_point: Some(name),
                            compilation_options: Default::default(),
                            cache,
                        }))
                    },
                )?;
            }
        }
        // Variants of a shader are kinds with the same file.
        let files: HashMap<_, _> = kinds.iter().map(|kind| (kind.name.as_str(), kind)).collect();
        let parts = jobs::map(&Vec::from_iter(files), |(file, kind)| {
            let own = recipes.iter().filter(|(_, of, _)| of == file).map(|(.., recipe)| recipe.constants.as_slice());
            Part::new(gpu, shaders, kind, &Vec::from_iter(own))
        });
        let parts = parts.into_iter().collect::<Result<_>>()?;
        Ok(Draft { prefix, kinds, parts, recipes })
    }
}
/// A shader without what the pipelines of one target leave out.
struct Part {
    file: String,
    module: naga::Module,
    /// If it can be part of a bundle, see `Kind::declared`. Only a Mac makes those.
    info: Option<ModuleInfo>,
    shader: ShaderModule,
}
impl Part {
    fn new(gpu: &Gpu, shaders: &Path, kind: &Kind, pipelines: &[&[(String, f64)]]) -> Result<Self> {
        let path = || shaders.join(&kind.name).with_extension("wgsl").display().to_string();
        let module = agentengine_gpu::settled(&kind.module, pipelines);
        let check =
            || naga::valid::Validator::new(Default::default(), naga::valid::Capabilities::all()).validate(&module);
        let bundled = kind.declared && gpu.features.contains(Features::PASSTHROUGH_SHADERS);
        let info = bundled.then(check).transpose().map_err(|e| Fault::new(e.emit_to_string("")).at(path(), 0))?;
        let shader = gpu.module(&kind.name, module.clone());
        gpu.check().map_err(|e| e.at(path(), 0))?;
        Ok(Self { file: kind.name.clone(), module, info, shader })
    }
}
/// The pipelines of one target before they are compiled.
struct Draft {
    prefix: String,
    kinds: Vec<Kind>,
    parts: Vec<Part>,
    recipes: Vec<(String, String, Recipe)>,
}
impl Draft {
    fn part(&self, file: &str) -> Option<&Part> {
        self.parts.iter().find(|part| part.file == file)
    }
    /// Without those of shaders that must not be part of a bundle.
    fn stages(&self) -> impl Iterator<Item = Stage<'_>> {
        let stages = self.recipes.iter().filter_map(|(_, file, recipe)| {
            let part = self.part(file)?;
            Some(recipe.stages(&part.module, part.info.as_ref()?))
        });
        stages.flatten()
    }
    /// `ready` has the entries for the stages of all drafts, in order.
    fn declare(
        &self,
        shaders: &Path,
        list: &mut Pipelines,
        mut ready: Option<&mut impl Iterator<Item = Entry>>,
    ) -> Result<()> {
        for (name, file, recipe) in &self.recipes {
            let path = shaders.join(file).with_extension("wgsl");
            let recipe = recipe.clone();
            if let Some(part) = self.part(file) {
                let count = 1 + usize::from(recipe.pixels());
                let ready = ready.as_mut().filter(|_| part.info.is_some()).map(|all| all.take(count).collect());
                list.declare_bundled(name, path, &part.shader, ready, move |d, m, ready, c| {
                    recipe.build(d, m, ready, c)
                })?;
            } else {
                list.declare(name, path, move |d, m, c| recipe.build(d, m, None, c))?;
            }
        }
        Ok(())
    }
    fn finish(self, list: &Pipelines, shared: Option<&Materials>) -> Result<Materials> {
        let Self { prefix, kinds, .. } = self;
        let render = |name: &str| match list.get(&format!("{prefix}{name}")) {
            Ok(Pipeline::Render(p)) => Ok(p.clone()),
            Ok(_) => Err(Fault::new(format!("{name} is not a render pipeline"))),
            Err(e) => Err(e),
        };
        let compute = |name: &str| match list.get(&format!("{prefix}{name}")) {
            Ok(Pipeline::Compute(p)) => Ok(p.clone()),
            Ok(_) => Err(Fault::new(format!("{name} is not a compute pipeline"))),
            Err(e) => Err(e),
        };
        Ok(Materials {
            color: kinds.iter().map(|k| render(&k.label).ok()).collect(),
            plain: kinds.iter().map(|k| render(&format!("{} plain", k.label)).ok()).collect(),
            two_sided: kinds.iter().map(|k| render(&format!("{} two-sided", k.label)).ok()).collect(),
            shadow: kinds.iter().map(|k| render(&format!("{} shadow", k.label)).ok()).collect(),
            half: kinds.iter().map(|k| render(&format!("{} half", k.label)).ok()).collect(),
            over: kinds.iter().map(|k| render(&format!("{} over", k.label)).ok()).collect(),
            early: kinds
                .iter()
                .map(|k| {
                    let part = |part| render(&format!("{} {part}", k.label)).ok();
                    Some([part("early")?, part("late")?])
                })
                .collect(),
            plain_shadow: match shared {
                Some(s) => s.plain_shadow.clone(),
                None => [render("shadow")?, render("shadow front")?, render("shadow both")?],
            },
            depth: kinds.iter().map(|k| render(&format!("{} depth", k.label)).ok()).collect(),
            plain_depth: match shared.and_then(|s| s.plain_depth.clone()) {
                Some(known) => Some(known),
                None => ["depth", "depth front", "depth both"]
                    .map(|name| render(name).ok())
                    .into_iter()
                    .collect::<Option<Vec<_>>>()
                    .and_then(|all| all.try_into().ok()),
            },
            upsample: match shared {
                Some(s) => s.upsample.clone(),
                None => render("upsample")?,
            },
            cube: kinds.iter().map(|k| render(&format!("{} cube", k.label)).ok()).collect(),
            blur: match shared {
                Some(s) => s.blur.clone(),
                None => render("blur")?,
            },
            halo: match shared {
                Some(s) => s.halo.clone(),
                None => [render("halo")?, render("halo next")?],
            },
            copy_depth: match shared {
                Some(s) => s.copy_depth.clone(),
                None => render("copy_depth")?,
            },
            unpack: match shared {
                Some(s) => s.unpack.clone(),
                None => compute("reflection unpack")?,
            },
            halve: match shared {
                Some(s) => s.halve.clone(),
                None => compute("reflection halve")?,
            },
            soften: match shared {
                Some(s) => s.soften.clone(),
                None => compute("reflection blur")?,
            },
            kinds,
            bound: vec![],
            groups: vec![],
        })
    }
}

#[derive(Default)]
pub(super) struct Textures {
    pub(super) views: Vec<TextureView>,
    images: Vec<(Image, TextureViewDimension)>,
    warming: std::collections::VecDeque<Chain>,
}
// A chain becomes visible only when all its rows are initialized. A view
// that gets here early finishes the outstanding rows before its first draw.
struct Chain {
    image: Image,
    texture: Option<Texture>,
    level: u32,
    row: u32,
    offset: usize,
}
impl Chain {
    fn write(&mut self, gpu: &Gpu, bytes: &mut usize) -> Result<bool> {
        let Image::Mipmapped(p, levels) = &self.image else { unreachable!() };
        let [w, h, _] = p.size;
        let texture = self.texture.get_or_insert_with(|| {
            gpu.device.create_texture(&TextureDescriptor {
                label: Some("streamed material"),
                size: Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: *levels,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: format_of(p.format),
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        });
        while self.level < *levels {
            let width = (w >> self.level).max(1);
            let height = (h >> self.level).max(1);
            let pitch = width as usize * p.format.bytes();
            let count = (*bytes / pitch).min((height - self.row) as usize);
            if count == 0 {
                break;
            }
            let end = self.offset + count * pitch;
            gpu.queue.write_texture(
                TexelCopyTextureInfo {
                    texture,
                    mip_level: self.level,
                    origin: Origin3d { x: 0, y: self.row, z: 0 },
                    aspect: TextureAspect::All,
                },
                &p.bytes[self.offset..end],
                TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch as u32), rows_per_image: None },
                Extent3d { width, height: count as u32, depth_or_array_layers: 1 },
            );
            *bytes -= count * pitch;
            self.offset = end;
            self.row += count as u32;
            if self.row == height {
                self.row = 0;
                self.level += 1;
            }
        }
        gpu.check()?;
        Ok(self.level == *levels)
    }
}
impl Textures {
    pub(super) fn warm(&mut self, image: &Image) {
        if matches!(image,Image::Mipmapped(p,_) if p.kind==TextureKind::D2 && p.format.block() == 1)
            && !self.images.iter().any(|(i, _)| i.same(image))
            && !self.warming.iter().any(|chain| chain.image.same(image))
        {
            self.warming.push_back(Chain { image: image.clone(), texture: None, level: 0, row: 0, offset: 0 });
        }
    }
    pub(super) fn advance(&mut self, gpu: &Gpu, mut bytes: usize) -> Result<()> {
        if let Some(chain) = self.warming.front_mut()
            && chain.write(gpu, &mut bytes)?
        {
            let chain = self.warming.pop_front().unwrap();
            self.views.push(chain.texture.unwrap().create_view(&Default::default()));
            self.images.push((chain.image, TextureViewDimension::D2));
        }
        Ok(())
    }
    pub(super) fn bind(&mut self, gpu: &Gpu, t: &Image, view: TextureViewDimension) -> Result<usize> {
        if let Some(i) = self.images.iter().position(|(image, d)| image.same(t) && *d == view) {
            return Ok(i);
        }
        if view == TextureViewDimension::D2
            && let Some(i) = self.warming.iter().position(|c| c.image.same(t))
        {
            self.warming.swap(0, i);
            self.advance(gpu, usize::MAX)?;
            return Ok(self.views.len() - 1);
        }
        let v = upload(gpu, t, view)?;
        let i = self.views.len();
        self.views.push(v);
        self.images.push((t.clone(), view));
        Ok(i)
    }
}
fn format_of(format: Format) -> TextureFormat {
    match format {
        Format::R8 => TextureFormat::R8Unorm,
        Format::Rg8 => TextureFormat::Rg8Unorm,
        Format::Rgba8 => TextureFormat::Rgba8Unorm,
        Format::Srgb8 => TextureFormat::Rgba8UnormSrgb,
        Format::R32Float => TextureFormat::R32Float,
        Format::Rg32Float => TextureFormat::Rg32Float,
        Format::Rgba16Float => TextureFormat::Rgba16Float,
        Format::Rgba32Float => TextureFormat::Rgba32Float,
        Format::Bc3 => TextureFormat::Bc3RgbaUnorm,
        Format::Bc5 => TextureFormat::Bc5RgUnorm,
        Format::Bc7 => TextureFormat::Bc7RgbaUnorm,
    }
}
/// The texels as RGBA8, for a graphics card that cannot read blocks.
#[cfg(not(feature = "models"))]
fn unblocked(_: &Pixels, _: u32) -> Result<Vec<u8>> {
    Err(Fault::new("This graphics card cannot read textures in blocks").fix("Turn on the feature `models`"))
}
#[cfg(feature = "models")]
fn unblocked(p: &Pixels, levels: u32) -> Result<Vec<u8>> {
    let format = match p.format {
        Format::Bc3 => agentengine_assets::Format::Bc3,
        Format::Bc5 => agentengine_assets::Format::Bc5,
        _ => agentengine_assets::Format::Bc7,
    };
    let (mut out, mut rest) = (Vec::new(), p.bytes.as_slice());
    for _ in 0..p.size[2] {
        for level in 0..levels {
            let [w, h] = [p.size[0], p.size[1]].map(|side| (side >> level).max(1));
            let bytes = (w.div_ceil(4) * h.div_ceil(4)) as usize * p.format.bytes();
            let (one, next) = rest.split_at_checked(bytes).ok_or_else(|| Fault::new("Too few blocks"))?;
            out.extend(agentengine_assets::decode(format, w, h, one));
            rest = next;
        }
    }
    Ok(out)
}
fn upload(gpu: &Gpu, t: &Image, view: TextureViewDimension) -> Result<TextureView> {
    let layers = if view == TextureViewDimension::Cube { 6 } else { 1 };
    let value = if matches!(t, Image::Black) { 0 } else { 255 };
    let fallback = [value, value, value, 255].repeat(layers);
    let mut levels = 1;
    let plain;
    let (size, format, bytes) = match t {
        Image::White | Image::Black => ([1, 1, layers as u32], TextureFormat::Rgba8Unorm, fallback.as_slice()),
        Image::Target(size) => {
            if view != TextureViewDimension::D2
                || size.iter().any(|&n| n == 0 || n > gpu.device.limits().max_texture_dimension_2d)
            {
                return Err(Fault::new("Invalid view texture"));
            }
            let t = agentengine_gpu::texture(
                &gpu.device,
                "view",
                Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                OUTPUT,
                1,
                TextureUsages::TEXTURE_BINDING
                    | TextureUsages::RENDER_ATTACHMENT
                    | TextureUsages::COPY_DST
                    | TextureUsages::COPY_SRC,
            );
            gpu.check()?;
            return Ok(t.create_view(&Default::default()));
        }
        Image::Image(p) | Image::Mipmapped(p, _) => {
            if let Image::Mipmapped(_, n) = t {
                levels = *n
            }
            let expected = match p.kind {
                TextureKind::D2 => TextureViewDimension::D2,
                TextureKind::D3 => TextureViewDimension::D3,
                TextureKind::Array => TextureViewDimension::D2Array,
                TextureKind::Cube => TextureViewDimension::Cube,
            };
            if expected != view {
                return Err(Fault::new("Incompatible texture dimension"));
            }
            if p.format.block() > 1 && !gpu.features.contains(Features::TEXTURE_COMPRESSION_BC) {
                plain = unblocked(p, levels)?;
                (p.size, TextureFormat::Rgba8Unorm, plain.as_slice())
            } else {
                (p.size, format_of(p.format), p.bytes.as_slice())
            }
        }
    };
    let [width, height, depth_or_array_layers] = size;
    let dimension = if view == TextureViewDimension::D3 { TextureDimension::D3 } else { TextureDimension::D2 };
    let texture = gpu.device.create_texture_with_data(
        &gpu.queue,
        &TextureDescriptor {
            label: Some("material texture"),
            size: Extent3d { width, height, depth_or_array_layers },
            mip_level_count: levels,
            sample_count: 1,
            dimension,
            format,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        util::TextureDataOrder::LayerMajor,
        bytes,
    );
    gpu.check()?;
    Ok(texture.create_view(&TextureViewDescriptor { dimension: Some(view), ..Default::default() }))
}

#[derive(Default)]
pub(super) struct Programs {
    pub sealed: bool,
    sources: HashMap<String, Kind>,
    pub(super) loaded: HashMap<TargetKey, Materials>,
    /// Made with the first target that needs it.
    pub occlusion: Option<Arc<super::occlusion::Tools>>,
    /// Without the shadows of smoke and with them.
    pub air: [Option<Arc<super::air::Tools>>; 2],
    pub smooth: Option<Arc<super::smooth::Tools>>,
    pub bloom: Option<Arc<super::bloom::Tools>>,
    pub focus: super::focus::Made,
}
type Constants = Vec<(String, f64)>;
type ShaderRecipe = (String, Constants);
/// Capture only the world pipeline recipes before page-specific shaders are added.
#[derive(Clone, Default)]
pub(super) struct Recipes(Vec<(TextureFormat, Extra, Vec<ShaderRecipe>)>);

fn unloaded(shader: &str) -> Fault {
    Fault::new(format!("Unloaded shader {shader} in play"))
        .fix("Give the registry that holds it to Renderer::preload before finish_loading.")
}

impl Programs {
    pub fn recipes(&self, samples: u32) -> Recipes {
        Recipes(
            self.loaded
                .iter()
                .filter(|((n, ..), _)| *n == samples)
                .map(|((_, format, extra), material)| {
                    (
                        *format,
                        *extra,
                        material
                            .kinds
                            .iter()
                            .filter(|k| k.base)
                            .map(|k| (k.name.clone(), k.constants.clone()))
                            .collect(),
                    )
                })
                .collect(),
        )
    }
    /// Share the reflected shader modules and existing page pipelines with a worker.
    pub fn for_samples(&self, samples: u32) -> Self {
        Self {
            sealed: false,
            occlusion: self.occlusion.clone(),
            air: self.air.clone(),
            smooth: self.smooth.clone(),
            bloom: self.bloom.clone(),
            focus: self.focus.for_samples(samples),
            sources: self.sources.clone(),
            loaded: self
                .loaded
                .iter()
                .filter(|((count, ..), _)| *count == samples)
                .map(|(key, m)| (*key, m.clone()))
                .collect(),
        }
    }
    pub fn build(
        &mut self,
        gpu: &Gpu,
        shaders: &Path,
        layouts: &Layouts,
        samples: u32,
        recipes: Recipes,
    ) -> Result<()> {
        for (format, extra, kinds) in recipes.0 {
            let requested = kinds.iter().map(|(name, values)| (name.as_str(), values.clone())).collect::<Vec<_>>();
            let key = (samples, format, extra);
            self.ensure(gpu, shaders, layouts, key, &requested)?;
            if self.focus.has_format(format) {
                self.focus(gpu, shaders, layouts, key, None)?;
            }
        }
        Ok(())
    }
    pub fn install(&mut self, compiled: Self) {
        self.loaded.extend(compiled.loaded);
        self.occlusion = self.occlusion.take().or(compiled.occlusion);
        for (own, new) in self.air.iter_mut().zip(compiled.air) {
            *own = own.take().or(new);
        }
        self.smooth = self.smooth.take().or(compiled.smooth);
        self.bloom = self.bloom.take().or(compiled.bloom);
        self.focus.install(compiled.focus);
    }
    /// Whether a view in the range of the scene has its pipelines.
    pub fn hold_light(&self, samples: u32) -> bool {
        self.loaded.keys().any(|(count, format, _)| *count == samples && holds_light(*format))
    }
    pub fn count(&self) -> usize {
        let one = usize::from;
        let tools = 4 * one(self.occlusion.is_some())
            + 2 * self.air.iter().flatten().count()
            + 4 * one(self.smooth.is_some())
            + 3 * one(self.bloom.is_some())
            + self.focus.count();
        let targets = self.loaded.values().map(|m| {
            9 + 3 * usize::from(m.plain_depth.is_some())
                + m.depth.iter().flatten().count()
                + m.two_sided.iter().flatten().count()
                + m.color.iter().flatten().count()
                + m.plain.iter().flatten().count()
                + m.shadow.iter().flatten().count()
                + m.cube.iter().flatten().count()
                + m.half.iter().chain(&m.over).flatten().count()
                + 2 * m.early.iter().flatten().count()
        });
        tools + targets.sum::<usize>()
    }
    /// A number for the text of a shader.
    pub fn hash(&mut self, gpu: &Gpu, shaders: &Path, shader: &str) -> Result<u64> {
        self.sources(gpu, shaders, &[shader], None)?;
        let kind = &self.sources[shader];
        Ok(*kind.hash.get_or_init(|| super::probes::hash(kind.text.as_bytes())))
    }
    fn sources(&mut self, gpu: &Gpu, shaders: &Path, names: &[&str], registry: Option<&crate::Shaders>) -> Result<()> {
        let missing: Vec<_> = names.iter().copied().filter(|name| !self.sources.contains_key(*name)).collect();
        if self.sealed && !missing.is_empty() {
            return Err(unloaded(missing[0]));
        }
        let missing: std::collections::BTreeSet<_> = missing.into_iter().collect();
        for k in jobs::map(&Vec::from_iter(missing), |name| {
            Kind::new(gpu, shaders, name, registry.and_then(|r| r.get(name)))
        }) {
            let kind = k?;
            self.sources.insert(kind.name.clone(), kind);
        }
        Ok(())
    }
    pub fn preload(
        &mut self,
        gpu: &Gpu,
        shaders: &Path,
        layouts: &Layouts,
        sets: &[(super::Quality, &crate::Preload)],
    ) -> Result<Recipes> {
        let mut targets: Vec<(TargetKey, Vec<ShaderRecipe>)> = vec![];
        let mut first = None;
        for (quality, set) in sets {
            let registry: Vec<_> = set.shaders.iter().map(|(name, _)| name).collect();
            self.sources(gpu, shaders, &registry, Some(set.shaders))?;
            let (_, format, extra) = target(quality, &Default::default());
            let mut own: Vec<(TextureFormat, Extra, Vec<ShaderRecipe>)> =
                vec![(format, extra, registry.iter().map(|name| (name.to_string(), vec![])).collect())];
            for (scene, view) in &set.scenes {
                let mut assemblies = super::world::assembly::Assemblies::default();
                assemblies.sync(gpu, scene, view.layers, &mut 0)?;
                let scene = Batch::new(scene, view, &Default::default(), assemblies, None);
                let names: Vec<_> = scene.materials.iter().map(|m| m.shader()).collect();
                self.sources(gpu, shaders, &names, Some(set.shaders))?;
                let constants =
                    |m: &crate::Material| self.sources[m.shader()].constants(&m.fields().into_iter().collect());
                let recipes = scene.materials.iter().map(|m| (m.shader().to_owned(), constants(m))).collect();
                let (_, format, extra) = target(quality, &view.environment);
                own.push((format, extra, recipes));
            }
            for (format, extra, recipes) in own.iter().filter(|(.., recipes)| !recipes.is_empty()) {
                let key = (quality.samples, *format, *extra);
                match targets.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, all)) => all.extend_from_slice(recipes),
                    None => targets.push((key, recipes.clone())),
                }
            }
            first.get_or_insert(Recipes(own));
        }
        let mut open = true;
        for (key, _) in &targets {
            open = self.open(*key)?;
        }
        if !open {
            return Ok(first.unwrap_or_default());
        }
        let missing = targets.iter().map(|(key, recipes)| {
            let requested: Vec<_> = recipes.iter().map(|(name, values)| (name.as_str(), values.clone())).collect();
            (*key, self.missing(*key, &requested))
        });
        let missing = missing.collect();
        if sets.iter().any(|(quality, _)| quality.smoothing != super::Smoothing::Samples) {
            self.smoothing(gpu, shaders)?;
        }
        if sets.iter().flat_map(|(_, set)| &set.scenes).any(|(_, view)| view.environment.spread().is_some()) {
            self.bloom(gpu, shaders, &layouts.blur)?;
        }
        self.compile(gpu, shaders, layouts, missing)?;
        for (quality, set) in sets {
            for (_, view) in set.scenes.iter().filter(|(_, view)| view.environment.focus.is_some()) {
                self.focus(gpu, shaders, layouts, target(quality, &view.environment), None)?;
            }
        }
        Ok(first.unwrap_or_default())
    }
    pub fn reload(&self, gpu: &Gpu, shaders: &Path, layouts: &Layouts) -> Result<Self> {
        let mut out = Self::default();
        if self.smooth.is_some() {
            out.smoothing(gpu, shaders)?;
        }
        if self.bloom.is_some() {
            out.bloom(gpu, shaders, &layouts.blur)?;
        }
        for (&key, loaded) in &self.loaded {
            let keys = loaded
                .kinds
                .iter()
                .filter(|k| k.base)
                .map(|k| (k.name.as_str(), k.constants.clone()))
                .collect::<Vec<_>>();
            out.sources(gpu, shaders, &keys.iter().map(|k| k.0).collect::<Vec<_>>(), None)?;
            out.ensure(gpu, shaders, layouts, key, &keys)?;
            if self.focus.has(key) {
                out.focus(gpu, shaders, layouts, key, None)?;
            }
        }
        Ok(out)
    }
    fn ensure(
        &mut self,
        gpu: &Gpu,
        shaders: &Path,
        layouts: &Layouts,
        key: TargetKey,
        requested: &[(&str, Vec<(String, f64)>)],
    ) -> Result<()> {
        if !self.open(key)? {
            return Ok(());
        }
        let missing = self.missing(key, requested);
        self.compile(gpu, shaders, layouts, vec![(key, missing)])
    }
    /// Whether pipelines can still be made. In play a target must be there already.
    fn open(&self, key: TargetKey) -> Result<bool> {
        if self.sealed && !self.loaded.contains_key(&key) {
            let parts = |loaded: &TargetKey| apart(key, *loaded);
            let nearest = self.loaded.keys().map(parts).map(|parts| (parts.len(), parts)).min();
            let what = nearest.map_or_else(|| "sample count".into(), |(_, parts)| parts.join(", "));
            return Err(Fault::new(format!("Unloaded {what} in play")).fix(
                "Give a View and a Quality like these, also with or without a tone, to Renderer::preload_with before \
                 finish_loading, together with a scene that has the materials. Each combination needs its own: air alone and \
                 occlusion alone do not load both, and one grid of probes does not load two.",
            ));
        }
        Ok(!self.sealed)
    }
    fn missing(&self, key: TargetKey, requested: &[(&str, Vec<(String, f64)>)]) -> Vec<Kind> {
        let current = self.loaded.get(&key);
        let mut missing: Vec<Kind> = vec![];
        for (name, values) in requested {
            // A general pipeline is available when travel or quality settings change.
            for constants in [values.as_slice(), &[]] {
                let known = |k: &Kind| k.base && k.name == *name && k.constants == constants;
                if current.is_some_and(|m| m.kinds.iter().any(known)) || missing.iter().any(known) {
                    continue;
                }
                let mut kind = self.sources[*name].clone();
                kind.constants = constants.to_vec();
                kind.label = format!("{} {:?}", name, constants);
                missing.push(kind.clone());
                for v in kind.state.variants.iter().map(|v| &v.name).chain(kind.state.defines.keys()) {
                    let mut constants = kind.constants.clone();
                    constants.push((v.clone(), 1.));
                    missing.push(Kind { label: format!("{} {v}", kind.label), constants, base: false, ..kind.clone() });
                }
            }
        }
        missing
    }
    /// All at once: the libraries share what the targets have in common, and no target waits
    /// for the slowest pipeline of another one.
    fn compile(
        &mut self,
        gpu: &Gpu,
        shaders: &Path,
        layouts: &Layouts,
        missing: Vec<(TargetKey, Vec<Kind>)>,
    ) -> Result<()> {
        if self.occlusion.is_none() && missing.iter().any(|((.., extra), _)| extra.occlusion) {
            self.occlusion = Some(Arc::new(super::occlusion::Tools::new(gpu, shaders)?));
        }
        for (tools, smoke) in self.air.iter_mut().zip([false, true]) {
            if tools.is_none() && missing.iter().any(|((.., extra), _)| extra.air && extra.smoke == smoke) {
                *tools = Some(Arc::new(super::air::Tools::new(gpu, shaders, smoke)?));
            }
        }
        let mut list = Pipelines::default();
        let mut drafts = vec![];
        for (key, kinds) in missing {
            if !kinds.is_empty() || !self.loaded.contains_key(&key) {
                let shared = self.relative(key);
                drafts.push((key, Materials::draft(gpu, shaders, layouts, key, kinds, shared, &mut list)?));
            }
        }
        let stages: Vec<_> = drafts.iter().flat_map(|(_, d)| d.stages()).collect();
        // SAFETY: `Draft::stages` gives only shaders that a registry of the program declared, each
        // with what the validator said about it and the groups of its layout. Their rows are
        // written by the renderer: each draw binds its own material, and `compact.wgsl` and the
        // uploads write every instance, joint and lamp that a draw or a mask names. Whoever edits
        // a shader keeps its indices inside these buffers (gpu/README.md).
        #[allow(unsafe_code)]
        let mut ready = (!stages.is_empty()).then(|| unsafe { gpu.bundle(&stages) }).flatten().map(Vec::into_iter);
        for (_, draft) in &drafts {
            draft.declare(shaders, &mut list, ready.as_mut())?;
        }
        list.load(gpu)?;
        for (key, draft) in drafts {
            let next = draft.finish(&list, self.relative(key))?;
            self.add(key, next);
        }
        Ok(())
    }
    /// Those of the same target, or else of one that differs in its extras alone. Most of them have no part in these.
    fn relative(&self, key: TargetKey) -> Option<&Materials> {
        let near = || self.loaded.iter().filter(|((samples, format, _), _)| (*samples, *format) == (key.0, key.1));
        self.loaded.get(&key).or_else(|| near().max_by_key(|(_, m)| m.plain_depth.is_some()).map(|(_, m)| m))
    }
    fn add(&mut self, key: TargetKey, next: Materials) {
        if let Some(old) = self.loaded.get_mut(&key) {
            old.kinds.extend(next.kinds);
            old.color.extend(next.color);
            old.plain.extend(next.plain);
            old.shadow.extend(next.shadow);
            old.depth.extend(next.depth);
            old.two_sided.extend(next.two_sided);
            old.cube.extend(next.cube);
            old.half.extend(next.half);
            old.over.extend(next.over);
            old.early.extend(next.early);
        } else {
            self.loaded.insert(key, next);
        }
    }
}
impl Textures {
    pub(super) fn collect(&mut self) {
        use std::sync::Arc;
        for i in (0..self.images.len()).rev() {
            let unused = match &self.images[i].0 {
                Image::White | Image::Black => false,
                Image::Image(p) | Image::Mipmapped(p, _) => Arc::strong_count(p) == 1,
                Image::Target(p) => Arc::strong_count(p) == 1,
            };
            if unused {
                self.images.swap_remove(i);
                self.views.swap_remove(i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    crate::params! {struct Standard("standard"){
        albedo:agentengine_core::Color=agentengine_core::Color::WHITE,emission:agentengine_core::Color=agentengine_core::Color::BLACK,
        emission_energy:f32=0.,metallic:f32=0.,metallic_specular:f32=0.,roughness:f32=1.,normal_scale:f32=1.,
        vertex_color:bool=false,normal_enabled:bool=false,albedo_texture:crate::Texture=white,
        normal_texture:crate::Texture=white,
    }}
    #[test]
    fn tools_are_made_with_the_first_target_that_needs_them() -> Result<()> {
        let gpu = Gpu::headless()?;
        let folder = std::path::PathBuf::new();
        let (layouts, mut programs) = (Layouts::new(&gpu.device), Programs::default());
        for (i, (air, smoke, made)) in [(false, false, 0), (true, false, 2), (true, true, 2)].into_iter().enumerate() {
            let before = programs.count();
            programs.ensure(&gpu, &folder, &layouts, (1, SCREEN, Extra { air, smoke, ..Extra::default() }), &[])?;
            let tools = programs.air.each_ref().map(Option::is_some);
            assert_eq!((tools, programs.loaded.len()), ([air, smoke], 1 + i));
            assert_eq!(programs.count() - before, 9 + made);
        }
        assert!(programs.occlusion.is_none() && programs.smooth.is_none() && programs.bloom.is_none());
        Ok(())
    }
    #[test]
    fn a_field_of_a_material_sets_no_constant_of_the_engine() -> Result<()> {
        let mut programs = Programs::default();
        programs.sources(&Gpu::headless()?, Path::new(""), &["standard", "gradient_sky"], None)?;
        for (shader, kind) in &programs.sources {
            let names = kind.module.overrides.iter().filter_map(|(_, constant)| constant.name.clone());
            let wind = |name: String| (name.to_lowercase(), Uniform::Vec3([5., 0., 2.]));
            assert_eq!(kind.constants(&names.map(wind).collect()), [], "{shader}: OWN has to have these");
        }
        Ok(())
    }
    #[test]
    fn a_draft_with_a_broken_bundle_still_gives_its_pipelines() -> Result<()> {
        let mut gpu = Gpu::headless()?;
        let folder = std::path::PathBuf::new();
        let layouts = Layouts::new(&gpu.device);
        let mut registry = crate::Shaders::default();
        registry.load::<Standard>(&folder)?;
        let mut programs = Programs::default();
        programs.sources(&gpu, &folder, &["standard"], Some(&registry))?;
        let key = (1, SCREEN, Extra::default());
        let draft = |gpu: &Gpu, programs: &Programs, list: &mut Pipelines| {
            Materials::draft(gpu, &folder, &layouts, key, programs.missing(key, &[("standard", vec![])]), None, list)
        };
        let mut list = Pipelines::default();
        let made = draft(&gpu, &programs, &mut list)?;
        let functions = |module: &naga::Module| -> Vec<_> {
            module.functions.iter().filter_map(|(_, function)| function.name.clone()).collect()
        };
        let whole = functions(&programs.sources["standard"].module);
        let left = functions(&made.part("standard").expect("it draws with that").module);
        for off in ["air_and_fog", "ambient_seen", "sun_through"] {
            assert!(whole.iter().any(|name| name == off) && left.iter().all(|name| name != off), "{off}");
        }
        let stages: Vec<_> = made.stages().collect();
        // Windows has no bundles.
        // SAFETY: nothing draws with it.
        #[allow(unsafe_code)]
        let bundle = unsafe { gpu.bundle(&stages) };
        let expected = gpu.features.contains(wgpu::Features::PASSTHROUGH_SHADERS) && cfg!(target_os = "macos");
        assert_eq!(!stages.is_empty(), expected);
        assert_eq!(bundle.is_some(), expected, "the shaders of the program fit into a bundle");
        if let Some(ready) = bundle {
            let mut gone = ready.into_iter().map(|e| Entry { name: format!("{}_gone", e.name), ..e });
            made.declare(&folder, &mut list, Some(&mut gone))?;
            assert!(gone.next().is_none());
            let before = gpu.pipelines_made();
            list.load(&gpu)?;
            assert!(gpu.pipelines_made() > before + made.recipes.len(), "a second attempt counts too");
            programs.add(key, made.finish(&list, None)?);
            assert!(programs.count() > 9);
        } else {
            programs.ensure(&gpu, &folder, &layouts, key, &[("standard", vec![])])?;
        }
        // The same shader from a file is left to wgpu, also for another sample count.
        let again = programs.reload(&gpu, &folder, &layouts)?.for_samples(4);
        assert!(draft(&gpu, &again, &mut Pipelines::default())?.stages().next().is_none());
        // Where nobody can make a bundle nothing is checked for one.
        let next = programs.for_samples(4);
        assert_eq!(draft(&gpu, &next, &mut Pipelines::default())?.stages().next().is_some(), expected);
        gpu.features.remove(wgpu::Features::PASSTHROUGH_SHADERS);
        assert!(draft(&gpu, &next, &mut Pipelines::default())?.stages().next().is_none());
        Ok(())
    }
}
