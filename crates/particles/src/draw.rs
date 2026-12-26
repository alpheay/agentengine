//! The pipelines that draw particles, inside a scene and in a flat game.
use crate::meshes::Corner;
use crate::simulate::{compile, module, read};
use crate::stage::Shape;
use agentengine_core::{Fault, Result, jobs};
use agentengine_gpu::{Gpu, wgpu::*};
use agentengine_render::{GuestLayouts, Renderer};
use std::{collections::BTreeMap, sync::OnceLock};

/// What a pipeline is made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Look {
    pub shape: Shape,
    pub soft: bool,
    pub solid: bool,
}
/// What a scene does with the light, each with pipelines of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Holds {
    /// Its target holds light, see `include/range.wgsl` of agentengine-gpu.
    pub light: bool,
    /// One can see its air, see `include/air.wgsl` there.
    pub air: bool,
    /// Something in it has a shadow like smoke, see `include/smoke.wgsl` there.
    pub smoke: bool,
}
impl Holds {
    fn constants(self) -> Vec<(&'static str, f64)> {
        [(self.light, "SCENE_LIGHT"), (self.air, "AIR"), (self.smoke, "SMOKE")]
            .into_iter()
            .filter(|(is, _)| *is)
            .map(|(_, name)| (name, 1.))
            .collect()
    }
    /// Of a shader for scenes what such a scene needs.
    fn only(self, whole: &naga::Module) -> naga::Module {
        agentengine_gpu::settled(whole, &[&self.constants()])
    }
    /// The name of a target of this format.
    pub fn name(self, format: TextureFormat) -> String {
        format!("{format:?}{}", self.more())
    }
    /// The name of the target of [`Pipelines::for_half`].
    pub fn half_name(self) -> String {
        format!("{HALF}{}{}", if self.light { " of light" } else { "" }, self.more())
    }
    fn more(self) -> &'static str {
        match (self.air, self.smoke) {
            (false, false) => "",
            (true, false) => " in air",
            (false, true) => " with smoke",
            (true, true) => " in air with smoke",
        }
    }
}
/// Where particles of a flat game are drawn into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FlatTarget {
    pub format: TextureFormat,
    pub samples: u32,
    /// The format of the depth buffer of the pass, if it has one. Particles neither read nor write it.
    pub depth: Option<TextureFormat>,
}
type Key = (Look, String, u32);

pub(crate) struct Pipelines {
    /// With [`SHADERS`], read when the first pipeline needs one.
    scene: Option<(GuestLayouts, [OnceLock<Result<naga::Module>>; 2])>,
    flat: Option<ShaderModule>,
    cast: Option<ShaderModule>,
    layout: BindGroupLayout,
    made: BTreeMap<Key, RenderPipeline>,
    pub sealed: bool,
}

const LOOKS: [Look; 8] = {
    const fn look(shape: Shape, soft: bool, solid: bool) -> Look {
        Look { shape, soft, solid }
    }
    [
        look(Shape::Quad, false, false),
        look(Shape::Quad, true, false),
        look(Shape::Quad, false, true),
        look(Shape::Trail, false, false),
        look(Shape::Trail, true, false),
        look(Shape::Mesh, false, false),
        look(Shape::Mesh, true, false),
        look(Shape::Mesh, false, true),
    ]
};

const HARD: &[&str] = &["draw.wgsl", "eye.wgsl", "scene.wgsl", "hard.wgsl"];
const SOFT: &[&str] = &["draw.wgsl", "eye.wgsl", "scene.wgsl", "near.wgsl", "soft.wgsl"];
/// Soft ones into a picture with half as many pixels.
const SMALL: &[&str] = &["draw.wgsl", "eye.wgsl", "scene.wgsl", "near.wgsl", "half.wgsl"];
/// Of hard and of soft particles in a scene.
const SHADERS: [(&str, &[&str]); 2] = [("particles in a scene", HARD), ("soft particles in a scene", SOFT)];

impl Pipelines {
    pub fn new(layout: &BindGroupLayout) -> Self {
        Self { scene: None, flat: None, cast: None, layout: layout.clone(), made: BTreeMap::new(), sealed: false }
    }
    /// Everything that a scene can need with this number of samples, of this kind.
    pub fn for_scene(&mut self, gpu: &Gpu, layouts: GuestLayouts, samples: u32, holds: Holds) -> Result<()> {
        if self.scene.as_ref().is_none_or(|(old, ..)| old.frame != layouts.frame) {
            self.scene = Some((layouts, Default::default()));
            self.made.retain(|key, _| key.1.starts_with("flat") || key.1 == SHADOW);
        }
        let Some((layouts, shaders)) = &self.scene else { return Ok(()) };
        let mut wanted = Vec::new();
        for format in Renderer::guest_formats(holds.light) {
            for look in LOOKS {
                let key = (look, holds.name(format), samples);
                if !self.made.contains_key(&key) {
                    wanted.push((key, format));
                }
            }
        }
        // The first pipeline that needs a shader makes it, and the others wait for that.
        let modules: [OnceLock<Result<ShaderModule>>; 2] = Default::default();
        let module = |i: usize| {
            let (label, files) = SHADERS[i];
            let whole = shaders[i].get_or_init(|| read(label, files)).as_ref().map_err(Clone::clone)?;
            compile(gpu, label, holds.only(whole))
        };
        let made = jobs::map(&wanted, |((look, _, samples), format)| {
            let mut groups = vec![Some(&layouts.frame), Some(&self.layout), Some(&layouts.light)];
            if look.soft {
                groups.push(Some(&layouts.scene));
            }
            let i = usize::from(look.soft);
            let module = modules[i].get_or_init(|| module(i)).clone()?;
            pipeline(gpu, &module, &groups, *look, *format, *samples, Some(tested(look.solid)), holds)
        });
        for ((key, _), pipeline) in wanted.into_iter().zip(made) {
            self.made.insert(key, pipeline?);
        }
        Ok(())
    }
    /// What draws soft particles at half size.
    pub fn for_half(&mut self, gpu: &Gpu, holds: Holds) -> Result<()> {
        let name = holds.half_name();
        let Some((layouts, ..)) = self.scene.as_ref().filter(|_| !self.has(&name, 1)) else { return Ok(()) };
        let label = "particles at half size";
        let module = compile(gpu, label, holds.only(&read(label, SMALL)?))?;
        let groups = [&layouts.frame, &self.layout, &layouts.light, &layouts.scene].map(Some);
        let made = pipeline(gpu, &module, &groups, BIG, Renderer::GUEST_HALF, 1, None, holds)?;
        self.made.insert((BIG, name, 1), made);
        Ok(())
    }
    /// What tells the depth of particles to a lens that blurs by distance.
    pub fn for_depth(&mut self, gpu: &Gpu) -> Result<()> {
        let Some((layouts, ..)) = self.scene.as_ref().filter(|_| !self.has(DEPTH, 1)) else { return Ok(()) };
        let label = "depth of particles";
        let module = |files| compile(gpu, label, Holds::default().only(&read(label, files)?));
        let (hard, soft) = (module(HARD)?, module(SMALL)?);
        let looks: Vec<_> = LOOKS.into_iter().filter(|look| !look.solid).collect();
        let made = jobs::map(&looks, |look| {
            let mut groups = vec![Some(&layouts.frame), Some(&self.layout), Some(&layouts.light)];
            groups.extend(look.soft.then_some(Some(&layouts.scene)));
            let target = ColorTargetState {
                format: Renderer::GUEST_DEPTHS,
                blend: Some(BlendState::ALPHA_BLENDING),
                write_mask: ColorWrites::ALL,
            };
            let module = if look.soft { &soft } else { &hard };
            pipeline_into(
                gpu,
                module,
                &groups,
                *look,
                ("fs_depth", &[Some(target)]),
                1,
                Some(tested(false)),
                Holds::default(),
            )
        });
        for (look, pipeline) in looks.into_iter().zip(made) {
            self.made.insert((look, DEPTH.into(), 1), pipeline?);
        }
        Ok(())
    }
    fn flat_module(&mut self, gpu: &Gpu) -> Result<ShaderModule> {
        if let Some(module) = &self.flat {
            return Ok(module.clone());
        }
        let made = module(gpu, "flat particles", &["draw.wgsl", "eye.wgsl", "flat.wgsl", "hard.wgsl"])?;
        Ok(self.flat.insert(made).clone())
    }
    /// What draws the shadows, see `cast.wgsl`.
    pub fn for_shadows(&mut self, gpu: &Gpu) -> Result<()> {
        if self.has(SHADOW, 1) {
            return Ok(());
        }
        let module = match &self.cast {
            Some(module) => module.clone(),
            None => {
                self.cast.insert(module(gpu, "shadows of particles", &["draw.wgsl", "cast.wgsl", "hard.wgsl"])?).clone()
            }
        };
        let add = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, ..Default::default() };
        let target = ColorTargetState {
            format: Renderer::GUEST_SMOKE,
            blend: Some(BlendState { color: add, alpha: add }),
            write_mask: ColorWrites::ALL,
        };
        for look in LOOKS.into_iter().filter(|look| !look.soft && !look.solid) {
            let (groups, targets) = ([None, Some(&self.layout)], [Some(target.clone())]);
            let made = pipeline_into(gpu, &module, &groups, look, ("fs_cast", &targets), 1, None, Holds::default())?;
            self.made.insert((look, SHADOW.to_owned(), 1), made);
        }
        Ok(())
    }
    pub fn for_flat(&mut self, gpu: &Gpu, target: FlatTarget) -> Result<()> {
        let module = &self.flat_module(gpu)?;
        let depth = target.depth.map(|format| DepthStencilState {
            format,
            depth_write_enabled: Some(false),
            depth_compare: Some(CompareFunction::Always),
            stencil: Default::default(),
            bias: Default::default(),
        });
        for look in LOOKS.into_iter().filter(|look| !look.soft) {
            let key = (look, flat_name(&target), target.samples);
            if !self.made.contains_key(&key) {
                let groups = [None, Some(&self.layout)];
                let made = pipeline(
                    gpu,
                    module,
                    &groups,
                    look,
                    target.format,
                    target.samples,
                    depth.clone(),
                    Holds::default(),
                )?;
                self.made.insert(key, made);
            }
        }
        Ok(())
    }
    pub fn for_flat_lit(&mut self, gpu: &Gpu) -> Result<()> {
        let module = &self.flat_module(gpu)?;
        for look in LOOKS.into_iter().filter(|look| !look.soft) {
            let key = (look, FLAT_LIT.to_owned(), 1);
            if !self.made.contains_key(&key) {
                // They leave the surfaces under them as they are.
                let targets = [ColorWrites::ALL, ColorWrites::empty(), ColorWrites::ALL].map(|write_mask| {
                    Some(ColorTargetState { format: TextureFormat::Rgba8Unorm, blend: Some(OVER), write_mask })
                });
                let groups = [None, Some(&self.layout)];
                let made = pipeline_into(gpu, module, &groups, look, ("fs_lit", &targets), 1, None, Holds::default())?;
                self.made.insert(key, made);
            }
        }
        Ok(())
    }
    /// The layouts that the pipelines for scenes were made with.
    pub fn layouts(&self) -> Option<GuestLayouts> {
        self.scene.as_ref().map(|(layouts, ..)| layouts.clone())
    }
    pub fn has(&self, name: &str, samples: u32) -> bool {
        let look = if name.starts_with(HALF) { BIG } else { LOOKS[0] };
        self.made.contains_key(&(look, name.to_owned(), samples))
    }
    pub fn get(&self, look: Look, name: &str, samples: u32) -> Option<&RenderPipeline> {
        self.made.get(&(look, name.to_owned(), samples))
    }
    /// `call` is what makes them.
    pub fn missing(what: &str, call: &str) -> Fault {
        Fault::new(format!("The pipelines of the particles for {what} are not ready"))
            .fix(format!("While loading call {call}"))
    }
}
/// How the names of all targets at half size begin.
const HALF: &str = "half";
/// The name of the target of [`Pipelines::for_shadows`].
pub(crate) const SHADOW: &str = "shadow";
pub(crate) const BIG: Look = Look { shape: Shape::Quad, soft: true, solid: false };
/// The name of the target of [`Pipelines::for_depth`].
pub(crate) const DEPTH: &str = "depth";
/// The name of the target of [`Pipelines::for_flat_lit`].
pub(crate) const FLAT_LIT: &str = "flat with lamps";
pub(crate) fn flat_name(target: &FlatTarget) -> String {
    format!("flat {:?} {:?}", target.format, target.depth)
}

/// One blend for all: a colour that is multiplied already, and how much it covers.
const OVER: BlendState = BlendState::PREMULTIPLIED_ALPHA_BLENDING;

/// Against the depth of a scene, which only solid ones change.
fn tested(solid: bool) -> DepthStencilState {
    DepthStencilState {
        format: Renderer::GUEST_DEPTH,
        depth_write_enabled: Some(solid),
        depth_compare: Some(CompareFunction::GreaterEqual),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

fn pipeline(
    gpu: &Gpu,
    module: &ShaderModule,
    groups: &[Option<&BindGroupLayout>],
    look: Look,
    format: TextureFormat,
    samples: u32,
    depth: Option<DepthStencilState>,
    holds: Holds,
) -> Result<RenderPipeline> {
    let target = ColorTargetState { format, blend: (!look.solid).then_some(OVER), write_mask: ColorWrites::ALL };
    pipeline_into(gpu, module, groups, look, ("fs", &[Some(target)]), samples, depth, holds)
}

fn pipeline_into(
    gpu: &Gpu,
    module: &ShaderModule,
    groups: &[Option<&BindGroupLayout>],
    look: Look,
    (pixel, targets): (&str, &[Option<ColorTargetState>]),
    samples: u32,
    depth: Option<DepthStencilState>,
    holds: Holds,
) -> Result<RenderPipeline> {
    let constants = &holds.constants();
    let scope = gpu.device.push_error_scope(ErrorFilter::Validation);
    let layout = gpu.device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some("particles"),
        bind_group_layouts: groups,
        immediate_size: 0,
    });
    let (entry, topology) = match look.shape {
        Shape::Quad => ("vs_quad", PrimitiveTopology::TriangleStrip),
        Shape::Trail => ("vs_trail", PrimitiveTopology::TriangleStrip),
        Shape::Mesh => ("vs_mesh", PrimitiveTopology::TriangleList),
    };
    let corner = VertexBufferLayout {
        array_stride: size_of::<Corner>() as u64,
        step_mode: VertexStepMode::Vertex,
        attributes: &vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2],
    };
    let buffers = if look.shape == Shape::Mesh { vec![Some(corner)] } else { vec![] };
    gpu.count_pipeline();
    let made = gpu.device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(&format!("particles {look:?}")),
        layout: Some(&layout),
        vertex: VertexState {
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            buffers: &buffers,
        },
        primitive: PrimitiveState { topology, ..Default::default() },
        depth_stencil: depth,
        multisample: MultisampleState { count: samples, ..Default::default() },
        fragment: Some(FragmentState {
            module,
            entry_point: Some(pixel),
            compilation_options: PipelineCompilationOptions { constants, ..Default::default() },
            targets,
        }),
        multiview_mask: None,
        cache: None,
    });
    match pollster::block_on(scope.pop()) {
        Some(e) => {
            Err(Fault::new(e.to_string()).at("draw.wgsl", 0).fix("Correct the shader in crates/particles/shaders"))
        }
        None => Ok(made),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shader_for_a_scene_has_nothing_that_is_off() -> Result<()> {
        let none = Holds::default();
        for files in [HARD, SOFT, SMALL] {
            let whole = read("test", files)?;
            for (part, holds) in [
                ("scene_alpha", Holds { light: true, ..none }),
                ("air_and_fog", Holds { air: true, ..none }),
                ("sun_through", Holds { smoke: true, ..none }),
            ] {
                let has = |holds: Holds| {
                    holds.only(&whole).functions.iter().any(|(_, function)| function.name.as_deref() == Some(part))
                };
                assert_eq!((has(holds), has(none)), (true, false), "{part} in {files:?}");
            }
        }
        Ok(())
    }
}
