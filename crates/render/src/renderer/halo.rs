//! A halo around what is as bright as can be, however small it is, see `halo.wgsl` and [`crate::Environment::halo`].
//!
//! The pyramid of the whole picture has lost a small light in the dark around it before `grade.wgsl` asks how bright it
//! is. So the bright parts get a pyramid of their own.
use super::{Gpu, Graph, ScenePass, materials::HALF, target};
use agentengine_gpu::wgpu::*;

/// The last has a pixel for 128 of the picture, which is enough for one that is 2160 pixels high.
const LEVELS: u32 = 7;
/// Every level is half of the one before to the pixel, or the light would move to a side from level to level and end in
/// a line. So the first has more pixels than the picture needs.
const EVEN: u32 = 1 << (LEVELS - 1);

pub struct Halo {
    levels: Vec<TextureView>,
    /// What each level is made of.
    groups: Vec<BindGroup>,
    /// Takes the place of `ScenePass::screen_group`.
    pub lens: BindGroup,
}

impl ScenePass {
    /// Make the pictures that this view needs now, or let go of them.
    pub(super) fn halo(&mut self, gpu: &Gpu, wanted: bool) {
        if wanted == self.halo.is_some() {
            return;
        }
        self.halo = wanted.then(|| {
            let [width, height] = [self.width, self.height].map(|size| size.div_ceil(2).next_multiple_of(EVEN));
            let texture = gpu.device.create_texture(&TextureDescriptor {
                label: Some("halo"),
                size: Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: LEVELS,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: HALF,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let levels: Vec<_> = (0..texture.mip_level_count())
                .map(|base_mip_level| {
                    let mip_level_count = Some(1);
                    texture.create_view(&TextureViewDescriptor {
                        base_mip_level,
                        mip_level_count,
                        ..Default::default()
                    })
                })
                .collect();
            let bind = |layout, resources: [BindingResource; 2]| {
                let mut binding = 0;
                let entries = resources.map(|resource| {
                    binding += 1;
                    BindGroupEntry { binding: binding - 1, resource }
                });
                gpu.device.create_bind_group(&BindGroupDescriptor { label: Some("halo"), layout, entries: &entries })
            };
            use BindingResource::{Sampler, TextureView as View};
            let groups = [&self.screen[0]]
                .into_iter()
                .chain(&levels[..levels.len() - 1])
                .map(|source| bind(&self.blur_layouts[0], [View(source), Sampler(&self.samplers[2])]))
                .collect();
            let picture = self.screen[0].texture().create_view(&Default::default());
            let all = texture.create_view(&Default::default());
            Halo { lens: bind(&self.blur_layouts[1], [View(&picture), View(&all)]), levels, groups }
        });
    }
    pub(super) fn shine(&self, graph: &mut Graph) {
        let Some(halo) = &self.halo else { return };
        for (i, (view, group)) in halo.levels.iter().zip(&halo.groups).enumerate() {
            let mut pass = graph.render("halo", &[Some(target(view, LoadOp::Clear(Color::BLACK)))], None);
            if self.skips("halo") {
                continue;
            }
            pass.set_pipeline(&self.materials.halo[usize::from(i > 0)]);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
