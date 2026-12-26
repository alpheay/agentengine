//! One frame: shadows, the sky's reflection, the solid scene, the transparent
//! scene, then the lens.
mod air;
mod batch;
mod bloom;
mod device;
pub use device::{Preload, Renderer};
mod focus;
mod guest;
mod halves;
pub use guest::{Area, Guest, GuestLayouts, Offer, Offers, Sight};
pub use smoke::LightView;
pub use world::Warmup;
mod halo;
mod lamps;
mod materials;
mod occlusion;
mod packing;
mod passes;
mod probes;
pub use passes::{Asked, Passes, Values, look};
pub use probes::{ProbeReport, ProbeSeen, ProbeStore};
mod range;
mod skin;
mod smoke;
mod smooth;
#[doc(hidden)]
pub mod reference {
    pub use super::packing::{color, half, normal, tangent};
}
mod weld;
mod world;
use self::{
    batch::Batch,
    lamps::{Drawn, Lamps},
    materials::{DEPTH, HALF, Layouts, Materials, OUTPUT, SHADOW},
    world::{Call, Frame, Plan, View, World, linear, triangles},
};
use crate::{Directional, Shadows, pose::*};
use agentengine_core::Result;
use agentengine_gpu::{Coming, Frame as Submitted, Gpu, Graph, wgpu::*};
use bytemuck::{Pod, Zeroable};

use std::{ops::Range, sync::Arc};

const SPOT_SIZE: u32 = 1024;
/// Edge of the cube of sky that polished metal reflects, if nobody asks for more.
const REFLECTION: u32 = 32;
/// Main camera, two sun cascades, spotlight and half-size camera.
const CAMERAS: usize = 5;
/// Levels of the blurred picture behind the glow of the lens.
const BLUR_LEVELS: u32 = 6;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Rays {
    count: u32,
    weight: f32,
    pad: [f32; 2],
    items: [[f32; 4]; 128],
}
/// The edge of the cube of sky and its levels. A small one has four, and everything rougher than 0.36 mirrors the last
/// of them. That is how all scenes looked that were made for it.
fn reflection(env: &crate::Environment) -> (u32, u32) {
    let size = env.reflection_size.clamp(REFLECTION, 1024).next_power_of_two();
    (size, if size == REFLECTION { 4 } else { 6 })
}
/// What a frame has to share with its targets: another format or another cube needs new ones.
fn targets(quality: &Quality, env: &crate::Environment) -> ((u32, TextureFormat, materials::Extra), u32) {
    (materials::target(quality, env), reflection(env).0)
}
/// Three colors with a flag that says whether there is anything in them.
fn along<const N: usize>(axes: [agentengine_core::Vec3; N]) -> [[f32; 4]; N] {
    let some = f32::from(u8::from(axes.iter().any(|axis| *axis != agentengine_core::Vec3::ZERO)));
    axes.map(|axis| [axis.x, axis.y, axis.z, some])
}
/// Directions a surface of this roughness gathers light from.
fn rays((edge, levels): (u32, u32), level: u32) -> Rays {
    let roughness = (level as f32 / (levels - 1) as f32).powi(2);
    let r4 = roughness.powi(4);
    let count: u32 = [1, 8, 16, 32, 128][level.min(4) as usize];
    let mut out = Rays { count: 0, weight: 0.0, pad: [0.0; 2], items: [[0.0; 4]; 128] };
    // The levels of the sky are counted from its largest one. The small cube has always read sharper ones.
    let size = if edge == REFLECTION { edge >> level } else { edge };
    let texel = 4.0 * std::f32::consts::PI / (6 * size * size) as f32;
    for i in 0..count {
        let xi = [i as f32 / count as f32, i.reverse_bits() as f32 * 2.328_306_4e-10];
        let phi = std::f32::consts::TAU * xi[0];
        let z = ((1.0 - xi[1]) / (1.0 + (r4 - 1.0) * xi[1])).sqrt();
        let side = (1.0 - z * z).max(0.0).sqrt();
        let light = [2.0 * z * side * phi.cos(), 2.0 * z * side * phi.sin(), 2.0 * z * z - 1.0];
        if light[2] <= 0.0 {
            continue;
        }
        let spread = z * z * (r4 - 1.0) + 1.0;
        let chance = r4 / (std::f32::consts::PI * spread * spread) / 4.0 + 0.0001;
        let covered = 1.0 / (count as f32 * chance + 0.0001);
        let mip = (0.5 * (covered / texel).log2() + 1f32.max(level as f32 - 3.0)).max(1.0);
        out.items[out.count as usize] = [light[0], light[1], light[2], mip];
        out.weight += light[2];
        out.count += 1;
    }
    out
}

fn at(binding: u32, view: &TextureView) -> BindGroupEntry<'_> {
    BindGroupEntry { binding, resource: BindingResource::TextureView(view) }
}

struct Reflection {
    edge: u32,
    strip: TextureView,
    passes: Vec<(ComputePipeline, BindGroup, u32)>,
    /// The sky that a large cube was made from, and how often. A small one is made for each picture.
    made: std::cell::RefCell<Option<(crate::Material, u64, u32)>>,
}
impl Reflection {
    /// Whether the cube shows another sky than this one.
    fn is_old(&self, sky: &crate::Material) -> bool {
        /// Somebody can throw away the commands of a picture, but not those of three in a row.
        const SURE: u32 = 3;
        if self.edge == REFLECTION {
            return true;
        }
        let mut made = self.made.borrow_mut();
        let revision = sky.revision();
        let times = made.as_ref().filter(|(old, at, _)| old.same(sky) && *at == revision).map_or(0, |(.., n)| *n);
        if times >= SURE {
            return false;
        }
        *made = Some((sky.clone(), revision, times + 1));
        true
    }
}

/// Counts of one frame, as the graphics card has to draw them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub draws: usize,
    pub visible: u64,
    pub shadow: u64,
    /// What Godot counts as shadow but does not draw, see `Plan::clear`.
    pub clear: u64,
}

/// What is done about edges besides [`Quality::samples`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Smoothing {
    /// Nothing more: the samples smooth the outlines of shapes, and those alone.
    #[default]
    Samples,
    /// Also find the steps in the finished picture and smooth them, whatever they come from.
    Picture,
    /// The same, and with four samples the holes in a surface have their part of each.
    Best,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quality {
    pub size: [u32; 2],
    pub samples: u32,
    pub shadow_size: u32,
    pub variants: bool,
    pub exact: bool,
    pub smoothing: Smoothing,
}
impl Default for Quality {
    fn default() -> Self {
        Self {
            size: [1920, 1080],
            samples: 4,
            shadow_size: 4096,
            variants: true,
            exact: false,
            smoothing: Smoothing::Samples,
        }
    }
}
impl Quality {
    /// Counts usable by both the opaque world and transparent views in a gate.
    /// Only the color targets resolve. Depth is sampled directly by copy_depth.
    pub fn sample_counts(gpu: &Gpu) -> [u32; 4] {
        if !gpu.features.contains(Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES) {
            return [1, 1, 4, 4];
        }
        let flags = [materials::SCREEN, OUTPUT, DEPTH].map(|f| gpu.adapter.get_texture_format_features(f).flags);
        Self::supported(flags)
    }
    fn supported([screen, clear, depth]: [TextureFormatFeatureFlags; 3]) -> [u32; 4] {
        let resolve = TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE;
        let supports = |n| {
            screen.contains(resolve)
                && clear.contains(resolve)
                && [screen, clear, depth].iter().all(|flags| flags.sample_count_supported(n))
        };
        let mut last = 1;
        [1, 2, 4, 8].map(|n| {
            if supports(n) {
                last = n;
            }
            last
        })
    }
}

#[test]
fn samples_require_both_color_resolves_and_depth() {
    use TextureFormatFeatureFlags as Flags;
    let all = Flags::MULTISAMPLE_X2 | Flags::MULTISAMPLE_X4 | Flags::MULTISAMPLE_X8 | Flags::MULTISAMPLE_RESOLVE;
    assert_eq!(Quality::supported([all; 3]), [1, 2, 4, 8]);
    for i in 0..3 {
        let mut flags = [all; 3];
        flags[i].remove(Flags::MULTISAMPLE_X2 | Flags::MULTISAMPLE_X8);
        assert_eq!(Quality::supported(flags), [1, 1, 4, 4]);
        flags[i].remove(Flags::MULTISAMPLE_RESOLVE);
        assert_eq!(Quality::supported(flags)[2], if i == 2 { 4 } else { 1 });
    }
}

struct ScenePass {
    materials: Materials,
    world: World,
    pub width: u32,
    pub height: u32,
    /// A pass or shader to leave out, to find out what it costs.
    pub skip: Option<String>,
    /// Compare one shader against its general pipeline without changing
    /// optimisations in the rest of the scene.
    pub general: Option<String>,
    /// Draw soft materials at full size too, exactly as Godot does.
    pub exact: bool,
    batch: Batch,
    quality: Quality,
    copy: std::sync::Arc<util::TextureBlitter>,
    device: Device,
    samplers: [Sampler; 10],
    /// For the camera, the shadow maps and the camera at half size.
    frames: Buffer,
    lamps: Lamps,
    /// For the groups 0 and 2.
    layouts: [BindGroupLayout; 2],
    frame_groups: [BindGroup; CAMERAS],
    light_group: BindGroup,
    cube: TextureView,
    compare: Sampler,
    behind_group: BindGroup,
    screen_group: BindGroup,
    shadow: TextureView,
    spot: Option<TextureView>,
    smoke: smoke::Smoke,
    color: TextureView,
    depth: TextureView,
    behind: TextureView,
    behind_depth: TextureView,
    screen: Vec<TextureView>,
    depth_group: BindGroup,
    half: TextureView,
    half_group: BindGroup,
    halves: Option<halves::Halves>,
    /// The second picture and the depth of the early parts.
    early: [TextureView; 2],
    early_group: BindGroup,
    lens_group: BindGroup,
    blur_groups: Vec<BindGroup>,
    /// For `blur_groups` and `lens_group`.
    blur_layouts: [BindGroupLayout; 2],
    halo: Option<halo::Halo>,
    bloom: Option<bloom::Levels>,
    focus: Option<focus::Blur>,
    reflection: Option<Reflection>,
    occlusion: Option<Arc<occlusion::Tools>>,
    shade: Option<occlusion::Shade>,
    /// For `Shade::seen` without a shade, and for the maps of smoke without any.
    white: TextureView,
    air_tools: Option<Arc<air::Tools>>,
    air: Option<air::Room>,
    /// For `Room::seen` without a room.
    no_air: TextureView,
    probes: Option<probes::Shown>,
    /// In place of them.
    nothing: probes::Shown,
    smooth: Option<smooth::Smooth>,
    output: Texture,
}

struct Cascade {
    view: Pose,
    clip: M4,
    /// World to a place in the atlas.
    bias: f64,
    normal_bias: f64,
    planes: Vec<Plane>,
}

impl ScenePass {
    /// Group 0 with the uniforms that start at `offset`.
    fn group(
        device: &Device,
        layout: &BindGroupLayout,
        uniforms: &Buffer,
        offset: usize,
        lamps: &Lamps,
        samplers: &[Sampler; 10],
        world: &World,
    ) -> BindGroup {
        let mut entries: Vec<_> = [uniforms, &lamps.lights, &world.table, &world.instances]
            .iter()
            .enumerate()
            .map(|(b, buffer)| BindGroupEntry { binding: b as u32, resource: buffer.as_entire_binding() })
            .collect();
        entries[0].resource = BindingResource::Buffer(BufferBinding {
            buffer: uniforms,
            offset: offset as u64,
            size: BufferSize::new(size_of::<Frame>() as u64),
        });
        entries.extend(
            samplers
                .iter()
                .enumerate()
                .map(|(b, s)| BindGroupEntry { binding: b as u32 + 4, resource: BindingResource::Sampler(s) }),
        );
        for (binding, buffer) in [(14, &lamps.maps_table), (15, &lamps.cells)] {
            entries.push(BindGroupEntry { binding, resource: buffer.as_entire_binding() });
        }
        device.create_bind_group(&BindGroupDescriptor { label: Some("frame"), layout, entries: &entries })
    }
    fn groups(
        gpu: &Gpu,
        layout: &BindGroupLayout,
        frames: &Buffer,
        lamps: &Lamps,
        samplers: &[Sampler; 10],
        world: &mut World,
    ) -> [BindGroup; CAMERAS] {
        gpu.queue.write_buffer(&world.table.clone(), 0, bytemuck::cast_slice(world.draws()));
        let stride = lamps::stride(&gpu.device);
        std::array::from_fn(|i| Self::group(&gpu.device, layout, frames, i * stride, lamps, samplers, world))
    }
    /// The map of the single spotlight.
    fn lamp_map(device: &Device, enabled: bool) -> Option<TextureView> {
        enabled.then(|| {
            device
                .create_texture(&TextureDescriptor {
                    label: Some("suit lamp"),
                    size: Extent3d { width: SPOT_SIZE, height: SPOT_SIZE, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format: SHADOW,
                    usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default())
        })
    }
    fn light_group(
        device: &Device,
        layout: &BindGroupLayout,
        compare: &Sampler,
        [shadow, cube, lamp, seen, air, sun_smoke, lamp_smoke]: [&TextureView; 7],
        around: &probes::Shown,
    ) -> BindGroup {
        device.create_bind_group(&BindGroupDescriptor {
            label: Some("light"),
            layout,
            entries: &[
                at(0, shadow),
                BindGroupEntry { binding: 1, resource: BindingResource::Sampler(compare) },
                at(2, cube),
                at(3, lamp),
                at(4, seen),
                at(5, air),
                at(6, sun_smoke),
                at(7, lamp_smoke),
                BindGroupEntry { binding: 8, resource: around.head.as_entire_binding() },
                at(9, &around.depths),
                at(10, &around.lights),
                BindGroupEntry { binding: 11, resource: around.homes.as_entire_binding() },
                at(12, &around.parts),
            ],
        })
    }
    /// How much of the light from everywhere arrives, and the air.
    fn seen(&self) -> [&TextureView; 2] {
        [
            self.shade.as_ref().map_or(&self.white, |shade| &shade.seen),
            self.air.as_ref().map_or(&self.no_air, |room| &room.seen),
        ]
    }
    /// Bind the same pictures again, after one of them has changed.
    fn relight(&mut self) {
        let lamp = self.spot.as_ref().or(self.lamps.atlas.as_ref()).unwrap_or(&self.shadow);
        let [seen, air] = self.seen();
        let [sun_smoke, lamp_smoke] = self.smoke.or(&self.white);
        let views = [&self.shadow, &self.cube, lamp, seen, air, sun_smoke, lamp_smoke];
        self.light_group = Self::light_group(&self.device, &self.layouts[1], &self.compare, views, self.around());
        self.stale_air();
    }
    /// Replace scene tables while keeping the view targets and samplers,
    /// and with `same_materials` also those.
    fn replace(
        &mut self,
        gpu: &Gpu,
        batch: Batch,
        same_materials: bool,
        revisions: &[u64],
        cache: &mut device::Resources,
    ) -> Result<()> {
        if !same_materials {
            self.materials = Materials::new(
                gpu,
                &batch,
                &cache.shaders,
                &cache.layouts,
                &self.quality,
                &mut cache.programs,
                &mut cache.textures,
                Some((self, revisions)),
            )?;
        }
        let previous = Some(&self.world);
        let mut world = World::new(gpu, &batch, &self.materials, &mut cache.pages, previous, &cache.layouts)?;
        let groups = Self::groups(gpu, &cache.layouts.frame, &self.frames, &self.lamps, &self.samplers, &mut world);
        gpu.check()?;
        if batch.origin == self.batch.origin {
            world.inherit(&mut self.world, &self.batch);
        } else {
            self.lamps.shift(sub(batch.origin, self.batch.origin));
        }
        self.lamps.groups.clear();
        if self.spot.is_some() != batch.spot().is_some() {
            self.spot = Self::lamp_map(&gpu.device, batch.spot().is_some());
            self.relight();
        }
        self.frame_groups = groups;
        self.world = world;
        self.batch = batch;
        Ok(())
    }
    /// Materials that are the same in `shared`, another view of this scene, are not made again.
    fn new(
        gpu: &Gpu,
        batch: Batch,
        cache: &mut device::Resources,
        quality: Quality,
        shared: Option<(&Self, &[u64])>,
    ) -> Result<Self> {
        let shaders = cache.shaders.as_path();
        gpu.poll()?;

        let device = &gpu.device;
        let [width, height] = quality.size;
        let samples = quality.samples;
        let max = device.limits().max_texture_dimension_2d;
        if width.min(height) == 0
            || width.max(height) > max
            || !cache.samples.contains(&samples)
            || quality.shadow_size < 2
            || quality.shadow_size > max
            || !quality.shadow_size.is_multiple_of(2)
        {
            return Err(agentengine_core::Fault::new(
                "Expected a nonempty view, a supported sample count and an even shadow size within device limits",
            ));
        }
        let layouts = &cache.layouts;
        let materials =
            Materials::new(gpu, &batch, shaders, layouts, &quality, &mut cache.programs, &mut cache.textures, shared)?;
        let mut world = World::new(gpu, &batch, &materials, &mut cache.pages, None, &cache.layouts)?;
        let copy = cache.copy.clone();
        let levels = BLUR_LEVELS.min(width.max(height).ilog2() + 1);
        let make = |label, width, height, format, samples, mips, layers, usage| {
            device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d { width, height, depth_or_array_layers: layers },
                mip_level_count: mips,
                sample_count: samples,
                dimension: TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let drawn = TextureUsages::RENDER_ATTACHMENT;
        let read = TextureUsages::TEXTURE_BINDING;
        let whole = |t: &Texture| t.create_view(&Default::default());
        let atlas = quality.shadow_size;
        let shadow = whole(&make("shadow", atlas, atlas, SHADOW, 1, 1, 1, drawn | read));
        let format = materials::screen(&batch.environment);
        let color = whole(&make("color", width, height, format, samples, 1, 1, drawn));
        let depth = whole(&make("depth", width, height, DEPTH, samples, 1, 1, drawn | read));
        let behind = whole(&make("behind", width, height, format, 1, 1, 1, drawn | read | TextureUsages::COPY_SRC));
        let behind_depth = whole(&make("depth behind", width, height, TextureFormat::R32Float, 1, 1, 1, drawn | read));
        let pyramid = make("screen", width, height, format, 1, levels, 1, drawn | read | TextureUsages::COPY_DST);
        let screen: Vec<_> = (0..levels)
            .map(|base_mip_level| {
                pyramid.create_view(&TextureViewDescriptor {
                    base_mip_level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let output = make("output", width, height, OUTPUT, 1, 1, 1, drawn | read | TextureUsages::COPY_SRC);

        let sampler = |smooth: bool, mips: bool, repeat: bool, anisotropy_clamp| {
            let address = if repeat { AddressMode::Repeat } else { AddressMode::ClampToEdge };
            let filter = if smooth { FilterMode::Linear } else { FilterMode::Nearest };
            device.create_sampler(&SamplerDescriptor {
                address_mode_u: address,
                address_mode_v: address,
                address_mode_w: address,
                mag_filter: filter,
                min_filter: filter,
                mipmap_filter: if mips { MipmapFilterMode::Linear } else { MipmapFilterMode::Nearest },
                lod_max_clamp: if mips { 32.0 } else { 0.0 },
                anisotropy_clamp,
                ..Default::default()
            })
        };
        let samplers = [
            sampler(false, false, false, 1),
            sampler(false, false, true, 1),
            sampler(true, false, false, 1),
            sampler(true, false, true, 1),
            sampler(false, true, false, 1),
            sampler(false, true, true, 1),
            sampler(true, true, false, 1),
            sampler(true, true, true, 1),
            sampler(true, true, false, 4),
            sampler(true, true, true, 4),
        ];
        let buffer = |label, size: usize, usage| {
            device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size: size.max(64) as u64,
                usage: usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        // One upload, with a fixed binding for each camera. No dynamic offset in the draw loop.
        let frames = buffer("frames", lamps::stride(device) * CAMERAS, BufferUsages::UNIFORM);
        let lamps = Lamps::new(device);
        let frame_groups = Self::groups(gpu, &layouts.frame, &frames, &lamps, &samplers, &mut world);

        let bind = |label, layout: &BindGroupLayout, resources: &[BindingResource]| {
            let entries: Vec<_> = resources
                .iter()
                .enumerate()
                .map(|(b, r)| BindGroupEntry { binding: b as u32, resource: r.clone() })
                .collect();
            device.create_bind_group(&BindGroupDescriptor { label: Some(label), layout, entries: &entries })
        };
        use BindingResource::{Sampler, TextureView as View};
        let cube_usage = read | TextureUsages::STORAGE_BINDING;
        let (edge, cube_levels) = reflection(&batch.environment);
        let cube = make("reflection", edge, edge, OUTPUT, 1, cube_levels, 6, cube_usage);
        let as_cube = |t: &Texture| {
            t.create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..Default::default() })
        };
        let compare = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            compare: Some(CompareFunction::Greater),
            ..Default::default()
        });
        let reflection_cube = as_cube(&cube);
        let white = cache.textures.bind(gpu, &crate::Texture::White, TextureViewDimension::D2)?;
        let white = cache.textures.views[white].clone();
        let spot = Self::lamp_map(device, batch.spot().is_some());
        let no_air = air::nothing(device);
        let air_tools = cache.programs.air[usize::from(batch.environment.guest_shadows)].clone();
        let lamp = spot.as_ref().unwrap_or(&shadow);
        let nothing = probes::Shown::new(gpu, None, &white);
        let views = [&shadow, &reflection_cube, lamp, &white, &no_air, &white, &white];
        let light_group = Self::light_group(device, &layouts.light, &compare, views, &nothing);
        let smooth = smooth::Smooth::new(gpu, &mut cache.programs, shaders, quality)?;
        let behind_group = bind("behind", &layouts.scene, &[View(&behind), View(&behind_depth)]);
        // The first lens pass needs only the pyramid. Bind its base level
        // again in the unused color slot so it does not depend on scene depth.
        let screen_group = bind("screen", &layouts.early, &[View(&whole(&pyramid)), View(&screen[0])]);
        let depth_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("copy depth"),
            layout: &layouts.depth[usize::from(samples == 1)],
            entries: &[at(u32::from(samples == 1), &depth)],
        });
        let half = whole(&make("half", width.div_ceil(2), height.div_ceil(2), HALF, 1, 1, 1, drawn | read));
        let half_group = bind("half", &layouts.scene, &[View(&half), View(&behind_depth)]);
        let small = |label, format, usage| {
            let (w, h) = (width.div_ceil(2), height.div_ceil(2));
            whole(&make(label, w, h, format, 1, 1, 1, usage))
        };
        let early = [
            small("early", HALF, drawn | read),
            small("early depth", DEPTH, drawn | TextureUsages::TRANSIENT_ATTACHMENT),
        ];
        let early_group = bind("early", &layouts.early, &[View(&half), View(&early[0])]);
        let lens_group = bind("lens", &layouts.early, &[View(&whole(&pyramid)), View(&half)]);
        let blur_groups = (1..screen.len())
            .map(|i| bind("blur", &layouts.blur, &[View(&screen[i - 1]), Sampler(&samplers[2])]))
            .collect();

        let reflection = materials
            .cube
            .iter()
            .any(Option::is_some)
            .then(|| -> Result<_> {
                let strip = whole(&make("sky strip", edge * 6, edge, OUTPUT, 1, 1, 1, drawn | read));
                let raw_levels = edge.ilog2() + 1;
                let raw = make("raw sky", edge, edge, OUTPUT, 1, raw_levels, 6, cube_usage);
                let level = |t: &Texture, base_mip_level| {
                    t.create_view(&TextureViewDescriptor {
                        dimension: Some(TextureViewDimension::D2Array),
                        base_mip_level,
                        mip_level_count: Some(1),
                        ..Default::default()
                    })
                };
                // Each of the shader's entry points uses some of its bindings.
                let group = |layout: &BindGroupLayout, entries: &[BindGroupEntry]| {
                    device.create_bind_group(&BindGroupDescriptor { label: Some("reflection"), layout, entries })
                };
                let mut passes = Vec::new();
                for target in [&raw, &cube] {
                    let p = &materials.unpack;
                    let group = group(&layouts.unpack, &[at(0, &strip), at(1, &level(target, 0))]);
                    passes.push((p.clone(), group, edge / 8));
                }
                for i in 1..raw_levels {
                    let p = &materials.halve;
                    let group = group(&layouts.halve, &[at(1, &level(&raw, i)), at(5, &level(&raw, i - 1))]);
                    passes.push((p.clone(), group, (edge >> i).div_ceil(4)));
                }
                for i in 1..cube_levels {
                    let rays = rays((edge, cube_levels), i);
                    let uniform =
                        agentengine_gpu::initialized(gpu, "rays", bytemuck::bytes_of(&rays), BufferUsages::UNIFORM)?;
                    let p = &materials.soften;
                    let group = group(
                        &layouts.soften,
                        &[
                            at(1, &level(&cube, i)),
                            at(2, &as_cube(&raw)),
                            BindGroupEntry { binding: 3, resource: Sampler(&samplers[6]) },
                            BindGroupEntry { binding: 4, resource: uniform.as_entire_binding() },
                        ],
                    );
                    passes.push((p.clone(), group, (edge >> i).div_ceil(4)));
                }
                Ok(Reflection { edge, strip, passes, made: Default::default() })
            })
            .transpose()?;
        gpu.check()?;
        Ok(Self {
            materials,
            world,
            width,
            height,
            skip: None,
            general: None,
            exact: quality.exact,
            batch,
            quality,
            copy,
            device: gpu.device.clone(),
            samplers,
            frames,
            lamps,
            layouts: [layouts.frame.clone(), layouts.light.clone()],
            frame_groups,
            light_group,
            compare,
            cube: reflection_cube,
            behind_group,
            screen_group,
            shadow,
            spot,
            smoke: smoke::Smoke::default(),
            color,
            depth,
            behind,
            behind_depth,
            screen,
            depth_group,
            half,
            half_group,
            halves: None,
            early,
            early_group,
            lens_group,
            blur_groups,
            reflection,
            blur_layouts: [layouts.blur.clone(), layouts.early.clone()],
            halo: None,
            bloom: None,
            focus: None,
            occlusion: cache.programs.occlusion.clone(),
            shade: None,
            white,
            air_tools,
            air: None,
            no_air,
            probes: None,
            nothing,
            smooth,
            output,
        })
    }

    pub fn output(&self) -> TextureView {
        self.output.create_view(&Default::default())
    }

    /// The space one of the two shadow maps covers.
    fn cascade(&self, view: &View, sun: &Directional, shadows: &Shadows, far: f64, limit: f64) -> Cascade {
        let light = sun.pose.orthonormal();
        let size = f64::from(self.quality.shadow_size);
        let frustum = view.frustum(view.near.min(limit), far);
        let center = frustum.center();
        // Move in steps of whole texels so that shadow edges do not crawl. Two of them, because with two maps they are
        // twice as high as wide, and those of smoke are larger.
        let guests = self.batch.environment.guest_shadows;
        let step = if guests { f64::from(2 * smoke::COARSE).min(0.5 * size) } else { 2.0 };
        let radius = frustum.corners.iter().map(|c| length(sub(*c, center))).fold(0.0, f64::max) * size / (size - step);
        let unit = radius * (2.0 * step) / size;
        let snap = |v: f64| (v / unit + 0.5).floor() * unit;
        let origin = sub(self.batch.origin, view.shadow_anchor);
        let [x, y, z] = light.axes;
        let side = |axis: V3| {
            // In the world, or they would jump whenever the origin moves.
            let (at, home) = (dot(axis, center), dot(axis, origin));
            (snap(at + home - radius) - home, snap(at + home + radius) - home)
        };
        let ((left, right), (bottom, top)) = (side(x), side(y));
        let z_far = dot(z, center) - radius;
        let z_near = dot(z, center) + radius + shadows.pancake;
        let depth = z_near - z_far;
        let origin = add(add(scale(x, (left + right) * 0.5), scale(y, (bottom + top) * 0.5)), scale(z, z_near));
        let clip = [
            [2.0 / (right - left), 0.0, 0.0, 0.0],
            [0.0, 2.0 / (top - bottom), 0.0, 0.0],
            [0.0, 0.0, 1.0 / depth, 0.0],
            [0.0, 0.0, 1.0, 1.0],
        ];
        let mut planes = view.frustum(view.near, view.far).casters(z);
        for axis in [x, y] {
            for sign in [1.0, -1.0] {
                let normal = scale(axis, sign);
                let d = frustum.corners.iter().map(|c| dot(normal, *c)).fold(f64::MIN, f64::max);
                planes.push(Plane { normal, d });
            }
        }
        let normal = scale(z, -1.0);
        let d = frustum.corners.iter().map(|c| dot(normal, *c)).fold(f64::MIN, f64::max);
        planes.push(Plane { normal, d });
        Cascade {
            view: Pose { axes: light.axes, origin },
            clip,
            bias: shadows.bias / 100.0 * depth,
            normal_bias: shadows.normal_bias * radius * 2.0 / size,
            planes,
        }
    }

    /// Everything the shaders share, for the camera and for both shadow maps.
    fn uniforms(&self, view: &View, time: f32) -> ([Frame; 3], [Vec<Plane>; 2]) {
        let scene = &self.batch;
        let env = &scene.environment;
        let world_to_view = view.pose.inverse();
        let v3 = |v: V3| v.map(|x| x as f32);
        let sun = env.sun.as_ref();
        let fill = env.fill.as_ref();
        let fog = env.fog.unwrap_or_default();
        let (w, h) = (view.width, view.height);
        let [x, y] = view.shift;
        let (near, far) = (view.near, view.far);
        // From 1 at the near plane to 0 at the far plane, so that precision is
        // spread evenly over the distance.
        let (a, b) = (near / (far - near), near * far / (far - near));
        let clip = [[1.0 / w, 0.0, 0.0, 0.0], [0.0, 1.0 / h, 0.0, 0.0], [x / w, y / h, a, -1.0], [0.0, 0.0, b, 0.0]];
        // The same with y down and z from 1 to -1.
        let (c, d) = (2.0 * a + 1.0, 2.0 * b);
        let projection =
            [[1.0 / w, 0.0, 0.0, 0.0], [0.0, -1.0 / h, 0.0, 0.0], [x / w, -y / h, c, -1.0], [0.0, 0.0, d, 0.0]];
        let inverse = [[w, 0.0, 0.0, 0.0], [0.0, -h, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0 / d], [x, y, -1.0, c / d]];
        let (clip, projection, inverse) = if view.parallel {
            let depth = 1. / (far - near);
            let ortho =
                [[1. / w, 0., 0., 0.], [0., 1. / h, 0., 0.], [0., 0., depth, 0.], [-x / w, -y / h, far * depth, 1.]];
            let proj = [
                [1. / w, 0., 0., 0.],
                [0., -1. / h, 0., 0.],
                [0., 0., 2. * depth, 0.],
                [-x / w, y / h, (far + near) * depth, 1.],
            ];
            let inv = [[w, 0., 0., 0.], [0., -h, 0., 0.], [0., 0., 0.5 / depth, 0.], [x, y, -0.5 * (far + near), 1.]];
            (ortho, proj, inv)
        } else {
            (clip, projection, inverse)
        };
        let sky = env.sky.is_some();
        let reflects = env.reflection;
        let direction = |l: &Directional| v3(normalize(world_to_view.turn(l.pose.orthonormal().axes[2])));
        let size = [self.width as f32, self.height as f32];
        let mut main = Frame {
            view: to_f32(&world_to_view.matrix()),
            inv_view: to_f32(&view.pose.matrix()),
            projection: to_f32(&projection),
            inv_projection: to_f32(&inverse),
            clip: to_f32(&clip),
            camera: v3(view.pose.origin),
            time,
            viewport: size,
            pixel: size.map(|s| 1.0 / s),
            ambient: linear(env.ambient.to_array(), env.ambient_energy),
            reflection: if sky && reflects { env.background_energy } else { 0.0 },
            fog_color: linear(fog.color.to_array(), fog.energy),
            fog_density: fog.density,
            fog_begin: fog.begin.min(fog.end - 0.001),
            fog_end: fog.end,
            fog_curve: fog.curve,
            sun_scatter: fog.sun_scatter,
            fog: f32::from(u8::from(env.fog.is_some())),
            fog_east: along(fog.around)[0],
            fog_south: along(fog.around)[1],
            ambient_along: along(env.ambient_along),
            shadow_pixel: 1.0 / self.quality.shadow_size as f32,
            sun: [0.0, 1.0, 0.0],
            fill: [0.0, 1.0, 0.0],
            origin: v3(scene.origin),
            air: air::Numbers::new(env, view, scene.origin),
            ..Default::default()
        };
        if env.air.is_some() {
            // The surfaces look for both at once.
            main.fog = 1.;
            main.fog_density = env.fog.map_or(0., |fog| fog.density);
        }
        if let crate::Range::Scene { tone, exposure } = env.range {
            (main.exposure, main.tone) = (exposure.exp2(), tone as u32);
        }
        let power = std::f32::consts::PI;
        if let Some(l) = fill {
            main.fill = direction(l);
            main.fill_color = linear(l.color.to_array(), l.energy * power);
            main.fill_specular = l.specular;
        }
        let Some(l) = sun else {
            return ([main; 3], Default::default());
        };
        main.sun = direction(l);
        main.sun_color = linear(l.color.to_array(), l.energy * power);
        main.sun_specular = l.specular;
        let Some(shadows) = env.shadows.as_ref() else { return ([main; 3], Default::default()) };
        main.shadow_opacity = shadows.opacity;
        let limit = shadows.distance.min(far).max(near + 0.001);
        let split = near + shadows.split * (limit - near);
        let ends = if shadows.one_map() { vec![limit] } else { vec![split, limit] };
        // The shader looks into the near map before this depth, and never if there is one map.
        main.shadow_split = [if shadows.one_map() { 0. } else { split as f32 }, limit as f32];
        main.shadow_fade = [(limit * shadows.fade.min(0.999)) as f32, limit as f32];
        let maps: Vec<_> = ends.iter().map(|&end| self.cascade(view, l, shadows, end, limit)).collect();
        let last = maps.len() - 1;
        main.shadow_normal_bias = [maps[0].normal_bias as f32, maps[last].normal_bias as f32];
        // The maps lie above each other in one texture.
        let height = 1.0 / maps.len() as f64;
        let mut frames = [main; 3];
        let mut planes = [vec![], vec![]];
        for (i, c) in maps.into_iter().enumerate() {
            let to_light = c.view.inverse();
            let place = [
                [0.5, 0.0, 0.0, 0.0],
                [0.0, -0.5 * height, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.5, height * (0.5 + i as f64), 0.0, 1.0],
            ];
            let lookup = to_f32(&mul(&place, &mul(&c.clip, &to_light.mul(&view.pose).matrix())));
            if i == 0 {
                frames[0].shadow_near = lookup;
            }
            if i == last {
                frames[0].shadow_far = lookup;
            }
            let mut gl = c.clip;
            for column in &mut gl {
                column[1] = -column[1];
                column[2] = 2.0 * column[2] - column[3];
            }
            frames[i + 1] = Frame {
                view: to_f32(&to_light.matrix()),
                inv_view: to_f32(&c.view.matrix()),
                projection: to_f32(&gl),
                clip: to_f32(&c.clip),
                camera: v3(c.view.origin),
                shadow_bias: c.bias as f32,
                ..main
            };
            planes[i] = c.planes;
        }
        (frames, planes)
    }

    /// Record and submit one frame into the output texture.
    fn encode(
        &mut self,
        gpu: &Gpu,
        graph: &mut Graph,
        camera: &crate::View,
        time: f32,
        mut guest: Option<&mut dyn Guest>,
        merge: Option<&halves::Merge>,
        bloom: Option<&Arc<bloom::Tools>>,
        focus: Option<focus::Wanted>,
    ) -> Result<Stats> {
        camera.check()?;
        self.world.directional(gpu, &camera.environment);
        self.batch.environment = camera.environment.clone();
        let view = &View::new(camera, self.quality.size);
        self.world.follow(gpu, &self.batch);
        let limit = self.lamps.limit(&self.batch);
        match limit {
            Some(limit) => self.world.choose_many(gpu, view, self.height, &self.batch, limit),
            None => self.world.choose(gpu, view),
        }
        self.world.range(view.pose.origin);
        let ([mut main, near, far], [a, b]) = self.uniforms(view, time);
        main.bloom = self.bloom(gpu, camera.environment.spread().zip(bloom));
        self.focus(gpu, view, camera.environment.focus.as_ref().zip(focus));
        let mut frames = [main, near, far, main];
        let mut casters = [a, b, vec![]];
        let mut range = 0.;
        if let Some((pose, l)) = self.batch.spot() {
            let pose = pose.orthonormal();
            let angle = l.spot.expect("spot").angle;
            if !(0.0..90.).contains(&angle) || angle == 0. || !l.range.is_finite() || l.range <= 0.05 {
                return Err(agentengine_core::Fault::new("Invalid spotlight frustum"));
            }
            let (near, far) = (0.05, l.range);
            range = far;
            let half = agentengine_core::real::tan(f64::from(angle).to_radians());
            let k = near / (far - near);
            let clip = [[1. / half, 0., 0., 0.], [0., 1. / half, 0., 0.], [0., 0., k, -1.], [0., 0., far * k, 0.]];
            let inverse = pose.inverse();
            frames[0].spot_clip = to_f32(&mul(&clip, &inverse.mul(&view.pose).matrix()));
            frames[3] = Frame {
                view: to_f32(&inverse.matrix()),
                inv_view: to_f32(&pose.matrix()),
                clip: to_f32(&clip),
                camera: pose.origin.map(|v| v as f32),
                ..main
            };
            casters[2] = Frustum::new(&pose, half, half, [0.; 2], near, far, false).planes.to_vec();
        }
        // What a guest hides of the light.
        let mut boxes = vec![];
        if let Some(guest) = guest.as_deref_mut().filter(|_| camera.environment.guest_shadows) {
            let near = |p: V3| sub(p, self.batch.origin);
            boxes.extend(guest.casters(gpu)?.into_iter().map(|(min, max)| Bounds { min: near(min), max: near(max) }));
        }
        let mut lights = self.smoke_views(&frames, &casters, range, &boxes);
        let mut lamps = self.light(gpu, view, &mut frames[0], &boxes)?;
        lights.append(&mut lamps.smoke);
        self.smoke_maps(gpu, &lights, &mut frames[0]);
        {
            let pixel = frames[0].pixel.map(|p| p * 2.0);
            let half = Frame { pixel, shown: focus::SHOWN, ..frames[0] };
            let size = BufferSize::new(self.frames.size()).expect("five frames");
            let mut upload = gpu
                .queue
                .write_buffer_with(&self.frames, 0, size)
                .ok_or_else(|| agentengine_core::Fault::new("Cannot stage the frame uniforms"))?;
            let stride = upload.len() / CAMERAS;
            for (i, frame) in frames.iter().chain([&half]).enumerate() {
                let start = stride * i;
                upload.slice(start..start + size_of::<Frame>()).copy_from_slice(bytemuck::bytes_of(frame));
            }
        }
        self.shade(gpu, camera.environment.occlusion, &frames[0]);
        self.breathe(gpu, view);
        self.halo(gpu, camera.environment.halo && self.bloom.is_none());
        let mut plan = self.world.plan(&self.materials, view, &casters, self.width);
        if let Some(name) = &self.general
            && let Some(base) = self.materials.kinds.iter().position(|k| k.name == *name)
        {
            let variants = self.materials.kinds[base].state.variants.len();
            for call in plan
                .opaque
                .iter_mut()
                .chain(&mut plan.transparent)
                .chain(plan.shadow.iter_mut().chain(&mut lamps.calls).flatten())
            {
                if (base..=base + variants).contains(&call.kind) {
                    call.kind = base;
                }
            }
        }
        if let Some(skip) = &self.skip {
            let keep = |c: &Call| self.materials.kinds.get(c.kind).is_none_or(|k| k.name != *skip);
            plan.opaque.retain(keep);
            plan.transparent.retain(keep);
            if skip == "solid" || skip == "all" {
                plan.opaque.clear();
            }
            if skip == "transparent" || skip == "all" {
                plan.transparent.clear();
            }
            if skip == "shadow" || skip == "all" {
                plan.shadow = Default::default();
                self.lamps.forget(&mut lamps);
            }
        }
        self.world.motion(graph);
        self.world.bend(gpu, graph, &plan, &lamps.calls)?;
        if !self.world.compact.is_empty() {
            let lines = self.shadow_lines();
            let mut pass = graph.compute("assembly visibility");
            for c in &mut self.world.compact {
                c.issued.clear();
                c.prepare(gpu, &mut pass, view, &casters, self.width, &frames, lines, &lamps.reach);
            }
            for cmd in plan.opaque.iter().chain(&plan.transparent).chain(plan.shadow[..2].iter().flatten()) {
                if !cmd.commands.is_empty() {
                    self.world.compact[cmd.bank].issued.push(cmd.commands.clone());
                }
            }
        }
        if let Some(sent) = lamps.sent.take() {
            graph.encoder.on_submitted_work_done(sent);
        }
        let halves = merge.is_some() && !self.exact;
        let visit = guest::Visit::new(self, guest, gpu, graph, view, frames[0].clip, &plan, halves, lights)?;
        self.focus_on(gpu, &plan, &visit);
        if let Some(merge) = merge {
            self.make_halves(gpu, merge, &visit.steps)?;
        }
        self.record(graph, &plan, &lamps, &visit, merge);
        let shadows = || plan.shadow.iter().chain(&lamps.calls);
        let stats = Stats {
            draws: plan.opaque.len() + plan.transparent.len() + shadows().map(Vec::len).sum::<usize>(),
            visible: triangles(&plan.opaque) + triangles(&plan.transparent),
            shadow: shadows().map(|s| triangles(s)).sum(),
            clear: plan.clear,
        };
        Ok(stats)
    }

    /// The lamps of this picture, and the shadow maps that it has to draw for them.
    fn light(&mut self, gpu: &Gpu, view: &View, frame: &mut Frame, smoke: &[Bounds]) -> Result<Drawn> {
        let size = [self.width, self.height];
        let (world, batch) = (&mut self.world, &self.batch);
        let (drawn, rebind) =
            self.lamps.prepare(gpu, view, size, self.exact, world, batch, &self.materials, frame, smoke)?;
        if rebind.atlas {
            self.relight();
        }
        let device = &gpu.device;
        let layout = &self.layouts[0];
        if rebind.buffers {
            self.frame_groups = Self::groups(gpu, layout, &self.frames, &self.lamps, &self.samplers, &mut self.world);
            self.lamps.groups.clear();
        }
        for i in self.lamps.groups.len()..drawn.jobs.len() {
            let (lamps, offset) = (&self.lamps, i * lamps::stride(device));
            let group = Self::group(device, layout, &lamps.faces, offset, lamps, &self.samplers, &self.world);
            self.lamps.groups.push(group);
        }
        if rebind.atlas || rebind.buffers {
            self.stale_air();
        }
        Ok(drawn)
    }

    /// The height of one shadow map of the sun.
    fn shadow_lines(&self) -> u32 {
        let whole = self.batch.environment.shadows.is_some_and(|s| s.one_map());
        if whole { self.quality.shadow_size } else { self.quality.shadow_size / 2 }
    }

    /// All maps of the lamps in one pass, each in its place of the atlas.
    fn lamp_shadows(&self, graph: &mut Graph, drawn: &Drawn) {
        let Some(atlas) = self.lamps.atlas.as_ref().filter(|_| !drawn.jobs.is_empty()) else { return };
        let load = if drawn.all { LoadOp::Clear(0.) } else { LoadOp::Load };
        let mut pass = graph.render("lamp shadows", &[], Some(depth(atlas, load, StoreOp::Store)));
        let place = |pass: &mut RenderPass, job| {
            let ([x, y], size) = self.lamps.place(job);
            pass.set_viewport(x as f32, y as f32, size as f32, size as f32, 0., 1.);
            pass.set_scissor_rect(x, y, size, size);
        };
        if !drawn.all {
            pass.set_pipeline(&self.world.clear);
            for job in &drawn.jobs {
                place(&mut pass, *job);
                pass.draw(0..3, 0..1);
            }
        }
        for ((job, calls), group) in drawn.jobs.iter().zip(&drawn.calls).zip(&self.lamps.groups) {
            if !calls.is_empty() {
                place(&mut pass, *job);
                pass.set_bind_group(0, group, &[]);
                self.calls(&mut pass, calls, true);
            }
        }
    }

    fn record(
        &self,
        graph: &mut Graph,
        plan: &Plan,
        lamps: &Drawn,
        visit: &guest::Visit,
        merge: Option<&halves::Merge>,
    ) {
        let (width, lines) = (self.quality.shadow_size, self.shadow_lines());
        {
            let mut pass = graph.render("shadow", &[], Some(depth(&self.shadow, LoadOp::Clear(0.0), StoreOp::Store)));

            for (i, calls) in plan.shadow[..2].iter().enumerate().filter(|(_, calls)| !calls.is_empty()) {
                let i = i as u32;
                pass.set_viewport(0.0, (i * lines) as f32, width as f32, lines as f32, 0.0, 1.0);
                pass.set_scissor_rect(0, i * lines, width, lines);
                pass.set_bind_group(0, &self.frame_groups[i as usize + 1], &[]);
                self.calls(&mut pass, calls, true);
            }
        }
        if let Some(map) = &self.spot {
            let mut pass = graph.render("suit lamp", &[], Some(depth(map, LoadOp::Clear(0.), StoreOp::Store)));
            pass.set_bind_group(0, &self.frame_groups[3], &[]);
            self.calls(&mut pass, &plan.shadow[2], true);
        }
        self.lamp_shadows(graph, lamps);
        self.draw_smoke(graph, visit);
        let cube = self.sky_kind().and_then(|k| self.materials.cube[k].as_ref());
        if let (Some(r), Some(pipeline)) = (&self.reflection, cube)
            && !self.skips("reflection")
            && self.batch.sky.is_some_and(|sky| r.is_old(&self.batch.materials[sky]))
        {
            {
                let mut pass = graph.render("sky cube", &[Some(target(&r.strip, LoadOp::Clear(Color::BLACK)))], None);
                pass.set_pipeline(pipeline);
                self.sky(&mut pass, 0..0);
                for face in 0..6 {
                    let size = r.edge as f32;
                    pass.set_viewport(face as f32 * size, 0.0, size, size, 0.0, 1.0);
                    pass.set_scissor_rect(face * r.edge, 0, r.edge, r.edge);
                    pass.draw(0..3, face..face + 1);
                }
            }
            let mut pass = graph.compute("reflection");
            for (pipeline, group, size) in &r.passes {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, group, &[]);
                pass.dispatch_workgroups(*size, *size, 6);
            }
        }
        self.occlude(graph, plan);
        self.fill_air(graph);
        let is_early = |c: &&Call| self.early(c.kind).is_some();
        if plan.opaque.iter().any(|c| is_early(&c)) {
            let targets =
                [&self.half, &self.early[0]].map(|view| Some(target(view, LoadOp::Clear(Color::TRANSPARENT))));
            let depth = depth(&self.early[1], LoadOp::Clear(0.0), StoreOp::Discard);
            let mut pass = graph.render("early", &targets, Some(depth));
            self.shared(&mut pass);
            pass.set_bind_group(0, &self.frame_groups[4], &[]);
            for call in plan.opaque.iter().filter(is_early) {
                if let Some([early, _]) = self.early(call.kind) {
                    pass.set_pipeline(early);
                    self.material(&mut pass, call);
                    self.world.bind(&mut pass, call.page);
                    self.issue(&mut pass, call);
                }
            }
        }
        // Leaving a pass and coming back moves all samples through memory. Only
        // do it for something that reads the solid scene.
        let apart = plan.transparent.iter().any(|c| {
            let kind = self.materials.kinds.get(c.kind);
            kind.is_some_and(|k| k.state.reads_scene || k.state.half)
        }) || visit.apart();
        {
            let env = &self.batch.environment;
            let mut background = env.background.to_array();
            if let crate::Range::Scene { exposure, .. } = env.range {
                let light = linear(background, exposure.exp2());
                background[..3].copy_from_slice(&light);
            }
            let [r, g, b, a] = background.map(f64::from);
            let clear = Color { r, g, b, a };
            let (resolved, store) =
                if apart { (&self.behind, StoreOp::Store) } else { (&self.screen[0], StoreOp::Discard) };
            let attachment = if self.quality.samples == 1 {
                target(resolved, LoadOp::Clear(clear))
            } else {
                RenderPassColorAttachment {
                    resolve_target: Some(resolved),
                    ops: Operations { load: LoadOp::Clear(clear), store },
                    ..target(&self.color, LoadOp::Load)
                }
            };
            let kept = if self.focus.is_some() { StoreOp::Store } else { store };
            let depth = depth(&self.depth, LoadOp::Clear(0.0), kept);
            let mut pass = graph.render("solid", &[Some(attachment)], Some(depth));
            self.shared(&mut pass);
            pass.set_bind_group(3, &self.early_group, &[]);
            self.calls(&mut pass, &plan.opaque, false);
            visit.solid(self, &mut pass);
            self.sky_pass(&mut pass);
            if !apart {
                self.shared(&mut pass);
                visit.blend(self, &mut pass, plan, None);
            }
        }
        if apart {
            self.over(graph, plan, visit, merge);
        }
        self.blur_by_distance(graph, plan, visit);
        for (view, group) in self.screen[1..].iter().zip(&self.blur_groups) {
            // Bloom takes the place of the glow, which this is for.
            if self.bloom.is_some() || self.skips("blur") {
                break;
            }
            let mut pass = graph.render("blur", &[Some(target(view, LoadOp::Clear(Color::BLACK)))], None);
            pass.set_pipeline(&self.materials.blur);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.shine(graph);
        self.spread(graph);
        let finished = self.output();
        let output = self.smooth.as_ref().filter(|_| !self.skips("smoothing")).map_or(&finished, |s| &s.picture);
        self.lens(graph, output);
        if let Some(smooth) = self.smooth.as_ref().filter(|_| !self.skips("smoothing")) {
            smooth.draw(graph, &finished);
        }
    }

    /// The last step of the picture itself.
    fn lens(&self, graph: &mut Graph, output: &TextureView) {
        let post = self.batch.post.filter(|_| !self.skips_material(self.batch.post));
        let lens = self.full_screen(post);
        if lens.is_none() {
            self.copy.copy(&self.device, &mut graph.encoder, &self.screen[0], output);
            return;
        }
        let kind = post.and_then(|m| Some(self.materials.bound[m].as_ref()?.kind));
        let early = kind.and_then(|k| self.early(k)).filter(|_| self.bloom.is_none());
        let bloom = self.bloom.as_ref().map(|bloom| &bloom.lens);
        let screen = bloom.or(self.halo.as_ref().map(|halo| &halo.lens)).unwrap_or(&self.screen_group);
        let draw = |pass: &mut RenderPass, pipeline, (group, row): (_, &[u32]), picture| {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.frame_groups[0], &[]);
            pass.set_bind_group(1, group, row);
            pass.set_bind_group(3, picture, &[]);
            pass.draw(0..3, 0..1);
        };
        if let (Some((_, group)), Some([small, _])) = (lens, early) {
            let targets = [Some(target(&self.half, LoadOp::Clear(Color::BLACK)))];
            let mut pass = graph.render("lens light", &targets, None);
            draw(&mut pass, small, group, screen);
        }
        let targets = [Some(target(output, LoadOp::Clear(Color::BLACK)))];
        let mut pass = graph.render("lens", &targets, None);
        if let Some((whole, group)) = lens {
            match early {
                Some([_, late]) => draw(&mut pass, late, group, &self.lens_group),
                None => draw(&mut pass, whole, group, screen),
            }
        }
    }

    /// Copy the solid scene, then draw what reads that copy and the rest that blends.
    fn over(&self, graph: &mut Graph, plan: &Plan, visit: &guest::Visit, merge: Option<&halves::Merge>) {
        {
            let mut pass =
                graph.render("copy depth", &[Some(target(&self.behind_depth, LoadOp::Clear(Color::BLACK)))], None);
            pass.set_pipeline(&self.materials.copy_depth);
            pass.set_bind_group(0, &self.depth_group, &[]);
            pass.draw(0..3, 0..1);
        }
        if let Some(call) = self.single_half(&plan.transparent)
            && let Some(pipeline) = &self.materials.half[call.kind]
        {
            let mut pass = graph.render("half", &[Some(target(&self.half, LoadOp::Clear(Color::TRANSPARENT)))], None);
            self.shared(&mut pass);
            pass.set_bind_group(0, &self.frame_groups[4], &[]);
            self.material(&mut pass, call);
            pass.set_bind_group(3, &self.behind_group, &[]);
            pass.set_pipeline(pipeline);
            self.world.bind(&mut pass, call.page);
            self.issue(&mut pass, call);
        }
        if !self.skips("second pass") {
            if let (Some(guest), Some(merge)) = (visit.guest, merge) {
                self.draw_halves(graph, guest, merge, &visit.steps);
            }
            let attachment = if self.quality.samples == 1 {
                graph.encoder.copy_texture_to_texture(
                    self.behind.texture().as_image_copy(),
                    self.screen[0].texture().as_image_copy(),
                    self.behind.texture().size(),
                );
                target(&self.screen[0], LoadOp::Load)
            } else {
                RenderPassColorAttachment {
                    resolve_target: Some(&self.screen[0]),
                    ops: Operations { load: LoadOp::Load, store: StoreOp::Discard },
                    ..target(&self.color, LoadOp::Load)
                }
            };
            let kept = if self.focus.is_some() { StoreOp::Store } else { StoreOp::Discard };
            let depth = depth(&self.depth, LoadOp::Load, kept);
            let mut pass = graph.render("transparent", &[Some(attachment)], Some(depth));
            self.shared(&mut pass);
            pass.set_bind_group(3, &self.behind_group, &[]);
            visit.blend(self, &mut pass, plan, merge);
        }
    }

    /// Pipeline and textures of a material that covers the whole screen.
    fn full_screen(&self, material: Option<usize>) -> Option<(&RenderPipeline, (&BindGroup, &[u32]))> {
        let bound = self.materials.bound.get(material?)?.as_ref()?;
        let group = (&self.materials.groups[bound.group], bound.row.as_slice());
        Some((self.materials.color[bound.kind].as_ref()?, group))
    }
    fn skips(&self, name: &str) -> bool {
        self.skip.as_deref().is_some_and(|s| s == name || s == "all")
    }
    fn skips_material(&self, material: Option<usize>) -> bool {
        let bound = material.and_then(|m| self.materials.bound.get(m)?.as_ref());
        bound.is_some_and(|b| self.skips(&self.materials.kinds[b.kind].name))
    }
    /// Everything `skip` understands in this scene.
    pub fn costs(&self) -> Vec<String> {
        let passes = ["all", "second pass", "solid", "transparent", "shadow", "reflection", "blur"].map(str::to_owned);
        let own = [
            ("occlusion", self.shade.is_some()),
            ("air", self.air.is_some()),
            ("smoothing", self.smooth.is_some()),
            ("halo", self.halo.is_some()),
            ("bloom", self.bloom.is_some()),
            ("smoke", self.smoke.sun.is_some() || self.smoke.lamps.is_some()),
            ("focus", self.focus.is_some()),
        ];
        let own = own.into_iter().filter(|(_, is_used)| *is_used).map(|(name, _)| name.to_owned());
        let kinds = self.materials.kinds.iter().map(|k| k.name.clone());
        let mut names: Vec<_> = passes.into_iter().chain(own).chain(kinds).collect();
        let mut known = std::collections::HashSet::new();
        names.retain(|n| known.insert(n.clone()));
        names
    }
    fn sky_kind(&self) -> Option<usize> {
        let material = self.batch.sky?;
        Some(self.materials.bound[material].as_ref()?.kind)
    }
    fn sky_pass(&self, pass: &mut RenderPass) {
        if self.skips_material(self.batch.sky) {
            return;
        }
        let material = self.batch.sky;
        if let Some((pipeline, _)) = self.full_screen(material) {
            pass.set_pipeline(pipeline);
            self.sky(pass, 0..1);
        }
    }
    fn sky(&self, pass: &mut RenderPass, faces: Range<u32>) {
        let material = self.batch.sky;
        if let Some((_, (group, row))) = self.full_screen(material) {
            pass.set_bind_group(0, &self.frame_groups[0], &[]);
            pass.set_bind_group(1, group, row);
            pass.set_bind_group(2, &self.light_group, &[]);
            if !faces.is_empty() {
                pass.draw(0..3, faces);
            }
        }
    }

    fn shared(&self, pass: &mut RenderPass) {
        pass.set_bind_group(0, &self.frame_groups[0], &[]);
        pass.set_bind_group(2, &self.light_group, &[]);
    }
    fn material(&self, pass: &mut RenderPass, call: &Call) {
        pass.set_bind_group(1, &self.materials.groups[call.group], call.row.as_slice());
    }
    /// Whether a call belongs to the pass of half the size.
    fn single_half<'a>(&self, calls: &'a [Call]) -> Option<&'a Call> {
        let mut half = calls.iter().filter(|c| self.is_half(c));
        let call = half.next()?;
        half.next().is_none().then_some(call)
    }
    fn is_half(&self, call: &Call) -> bool {
        !self.exact && self.materials.half.get(call.kind).is_some_and(Option::is_some)
    }
    /// The two pipelines of a shader whose soft parts a smaller pass works out.
    fn early(&self, kind: usize) -> Option<&[RenderPipeline; 2]> {
        let early = self.materials.early.get(kind)?.as_ref();
        // All owner IDs up to 2048 are exact in RGBA16Float. Fall back
        // to full resolution before distinct draws can round to the same ID.
        early.filter(|_| {
            !self.exact
                && (self.world.items.len() <= 2048 || self.materials.kinds[kind].state.pass == crate::Pass::Post)
        })
    }
    fn calls(&self, pass: &mut RenderPass, calls: &[Call], shadow: bool) {
        self.calls_with(pass, calls, shadow, (!shadow).then(|| self.single_half(calls)).flatten());
    }
    fn calls_with(&self, pass: &mut RenderPass, calls: &[Call], shadow: bool, half: Option<&Call>) {
        let (mut kind, mut group, mut page) = (None, None, None);
        for call in calls {
            if half.is_some_and(|c| std::ptr::eq(c, call)) {
                // Its picture is ready. Blend it in where it belongs in the order.
                if let Some(over) = &self.materials.over[call.kind] {
                    pass.set_pipeline(over);
                    self.material(pass, call);
                    pass.set_bind_group(3, &self.half_group, &[]);
                    self.world.bind(pass, call.page);
                    self.issue(pass, call);
                    pass.set_bind_group(3, &self.behind_group, &[]);
                    page = Some(call.page);
                } else {
                    pass.set_pipeline(&self.materials.upsample);
                    pass.set_bind_group(0, &self.half_group, &[]);
                    pass.draw(0..3, 0..1);
                    pass.set_bind_group(0, &self.frame_groups[0], &[]);
                }
                (kind, group) = (None, None);
                continue;
            }
            let next = if shadow && !call.own { usize::MAX } else { call.kind };
            let key = (next, if shadow { call.shadow_cull } else { usize::from(call.plain) });
            if kind != Some(key) {
                let pipeline = if next == usize::MAX {
                    Some(&self.materials.plain_shadow[call.shadow_cull])
                } else if shadow {
                    let normal = self.materials.shadow[next].as_ref();
                    if call.shadow_cull == 2 { self.materials.two_sided[next].as_ref().or(normal) } else { normal }
                } else {
                    let late = self.early(next).map(|[_, late]| late);
                    let plain = self.materials.plain[next].as_ref().filter(|_| call.plain);
                    late.or(plain).or(self.materials.color[next].as_ref())
                };
                let Some(pipeline) = pipeline else { continue };
                pass.set_pipeline(pipeline);
                kind = Some(key);
            }
            if next != usize::MAX && group != Some((call.group, call.row)) {
                self.material(pass, call);
                group = Some((call.group, call.row));
            }
            if page != Some(call.page) {
                self.world.bind(pass, call.page);
                page = Some(call.page);
            }
            self.issue(pass, call);
        }
    }
    fn issue(&self, pass: &mut RenderPass, call: &Call) {
        if !call.commands.is_empty() {
            let c = &self.world.compact[call.bank];
            pass.multi_draw_indexed_indirect(
                &c.indirect,
                u64::from(call.commands.start) * 20,
                call.commands.len() as u32,
            );
        } else {
            pass.draw_indexed(call.indices.clone(), call.base_vertex, call.instances.clone());
        }
    }

    /// Exact counts after a completed frame. Ordinary stats skip indirect
    /// triangles so drawing never has to wait for the visibility pass.
    pub fn assembly_triangles(&self, gpu: &Gpu) -> Result<[u64; 3]> {
        let size = self.world.compact.iter().map(|c| c.indirect.size()).sum::<u64>();
        if size == 0 {
            return Ok([0; 3]);
        }
        let read = gpu.device.create_buffer(&BufferDescriptor {
            label: Some("assembly counts"),
            size,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let mut offset = 0;
        for c in &self.world.compact {
            encoder.copy_buffer_to_buffer(&c.indirect, 0, &read, offset, c.indirect.size());
            offset += c.indirect.size();
        }
        let data = gpu.map_read(&read, gpu.submit(encoder)?)?;
        let draws: &[[u32; 5]] = bytemuck::cast_slice(&data);
        let mut totals = [0; 3];
        let mut first = 0;
        for c in &self.world.compact {
            for range in &c.issued {
                for i in range.clone() {
                    let d = draws[first + i as usize];
                    totals[(i / c.commands) as usize] += u64::from(d[0] / 3) * u64::from(d[1]);
                }
            }
            first += 4 * c.commands as usize;
        }
        Ok(totals)
    }
    /// Begin to bring the picture into main memory. Its alpha means nothing.
    pub fn bring(&self, gpu: &Gpu) -> Result<Coming> {
        gpu.bring(&self.output)
    }
    /// The finished picture in main memory.
    pub fn read_back(&self, gpu: &Gpu) -> Result<Vec<u8>> {
        let mut rgba = gpu.arrived(self.bring(gpu)?)?;
        if !materials::is_clear(materials::screen(&self.batch.environment)) {
            rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        }
        Ok(rgba)
    }
}

/// A pipeline that covers a whole picture with one triangle. Its shader has the entry points `vs` and `pixel`.
fn full_screen(
    device: &Device,
    module: &ShaderModule,
    cache: Option<&PipelineCache>,
    layout: &PipelineLayout,
    pixel: &str,
    format: TextureFormat,
    constants: &[(&str, f64)],
) -> agentengine_gpu::Pipeline {
    agentengine_gpu::Pipeline::Render(device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(pixel),
        layout: Some(layout),
        vertex: VertexState { module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(FragmentState {
            module,
            entry_point: Some(pixel),
            compilation_options: PipelineCompilationOptions { constants, ..Default::default() },
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache,
    }))
}

fn target(view: &TextureView, load: LoadOp<Color>) -> RenderPassColorAttachment<'_> {
    RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: Operations { load, store: StoreOp::Store },
    }
}
fn depth(view: &TextureView, load: LoadOp<f32>, store: StoreOp) -> RenderPassDepthStencilAttachment<'_> {
    RenderPassDepthStencilAttachment { view, depth_ops: Some(Operations { load, store }), stencil_ops: None }
}
