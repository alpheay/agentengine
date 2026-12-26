//! Device resources are shared. Each view recorded before submission needs
//! independent frame buffers, even when two cameras use the same target size.
use super::world::{Part, Stream};
use super::{Batch, Gpu, Graph, Layouts, OUTPUT, Quality, ScenePass, Stats, Submitted, materials};
use crate::{LampQuality, LampReport, Scene, Target, Texture, View};
use agentengine_core::{Fault, Result};
use agentengine_gpu::Coming;
use agentengine_gpu::wgpu::{self, util::TextureBlitter};
use std::{
    collections::{BTreeMap, btree_map::Entry},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, Weak},
};

pub(super) struct Resources {
    pub shaders: PathBuf,
    pub samples: [u32; 4],
    pub layouts: Layouts,
    pub pages: super::world::Pages,
    pub programs: materials::Programs,
    pub textures: materials::Textures,
    pub copy: Arc<TextureBlitter>,
}
type Stamp = (u64, u64, u64);
struct Slot {
    busy: Weak<()>,
    /// Views that share buffers have the same number.
    family: u64,
    /// When it was drawn last, 0 for never.
    drawn: u64,
    owner: Weak<crate::scene::Identity>,
    loaded: bool,
    age: u32,
    stamp: Stamp,
    target: Target,
    /// Meshes that are not ready.
    pending: usize,
    /// Meshes that are ready for nodes which are not listed yet.
    kept: Vec<(crate::Mesh, Arc<Part>)>,
    reload: bool,
    layers: u32,
    material_revisions: Vec<u64>,
    pass: ScenePass,
}
impl Slot {
    /// Whether this is the same scene for the same target. The window has two of them: its live
    /// view, and the still picture behind a page.
    fn shows(&self, scene: &Scene, view: &View) -> bool {
        self.stamp.0 == scene.stamp().0
            && self.layers == view.layers
            && match (&self.target, &view.target) {
                (Target::Window, Target::Window) => true,
                (Target::Texture(a), Target::Texture(b)) => a.same(b),
                _ => false,
            }
    }
    /// Whether it waits to be submitted.
    fn busy(&self) -> bool {
        self.busy.strong_count() != 0
    }
    /// Bring the draw list up to date without making it again. False if that is not enough.
    fn matches(
        &mut self,
        gpu: &Gpu,
        scene: &Scene,
        view: &View,
        quality: Quality,
        stream: &Stream,
        uploads: &mut u64,
    ) -> bool {
        let b = &self.pass.batch;
        let same = |slot: Option<usize>, m: Option<&crate::Material>| match (slot, m) {
            (None, None) => true,
            (Some(i), Some(m)) => b.materials[i].same(m),
            _ => false,
        };
        let stamp = scene.stamp();
        let compatible = b.origin == view.origin()
            && self.pass.quality == quality
            && super::targets(&quality, &b.environment) == super::targets(&quality, &view.environment)
            && self.layers == view.layers
            && self.stamp.0 == stamp.0
            && same(b.sky, view.environment.behind())
            && same(b.post, view.environment.post());
        if !compatible {
            return false;
        }
        for (index, (m, saved)) in b.materials.iter().zip(&mut self.material_revisions).enumerate() {
            let revision = m.revision();
            if *saved != revision {
                if !self.pass.materials.patch(gpu, index, m, quality.variants).unwrap_or(false) {
                    return false;
                }
                *saved = revision;
                self.pass.world.edited(index, &self.pass.batch, &self.pass.materials);
            }
        }
        // A mesh gets ready without a change of the scene. Nodes that come and go
        // count only if they draw: many are hidden or still wait for their mesh.
        if self.stamp.2 != stamp.2 || self.pending != 0 {
            if !self.pass.batch.moves(scene, view.layers, stream) {
                return false;
            }
            let Some(patched) = self.pass.batch.assemblies.patch(gpu, scene, uploads) else { return false };
            self.pass.world.patched(&patched, &self.pass.batch, &self.pass.materials);
            self.pass.world.moved(gpu, &self.pass.batch);
            self.pass.batch.instances.iter_mut().for_each(|o| o.changed.clear());
            self.stamp = stamp;
        }
        true
    }
}
struct WorldPipelines {
    recipes: materials::Recipes,
    active: u32,
    ready: Vec<u32>,
    pending: Option<(u32, agentengine_core::jobs::Pending<Result<materials::Programs>>)>,
}

/// Shaders and scenes that `Renderer::preload_with` prepares for one quality.
#[derive(Clone)]
pub struct Preload<'a> {
    pub shaders: &'a crate::Shaders,
    pub quality: Quality,
    pub scenes: Vec<(&'a Scene, &'a View)>,
}
pub struct Renderer {
    world: Option<WorldPipelines>,
    first: Option<materials::Recipes>,
    resources: Resources,
    quality: Quality,
    lamps: LampQuality,
    slots: Vec<Slot>,
    last: Option<usize>,
    uploads: u64,
    allocations: u64,
    /// How many views were drawn.
    drawn: u64,
    rebuilds: u64,
    baker: super::probes::Baker,
    pub width: u32,
    pub height: u32,
    /// Omit one pass or shader when profiling.
    pub skip: Option<String>,
    /// For parity checks, disable performance variants of just this shader.
    pub general: Option<String>,
    /// What blends pictures of half the size in, for each number of samples, and whether the scene holds light.
    halves: Mutex<BTreeMap<(u32, bool), Arc<super::halves::Merge>>>,
}
impl Renderer {
    pub fn new(gpu: &Gpu, shaders: impl AsRef<Path>, quality: Quality) -> Result<Self> {
        gpu.poll()?;
        let mut quality = quality;
        let samples = Quality::sample_counts(gpu);
        if matches!(quality.samples, 1 | 2 | 4 | 8) {
            quality.samples = samples[quality.samples.trailing_zeros() as usize];
        }
        let resources = Resources {
            shaders: shaders.as_ref().into(),
            samples,
            pages: Default::default(),
            layouts: Layouts::new(&gpu.device),
            programs: Default::default(),
            textures: Default::default(),
            copy: Arc::new(gpu.blitter(OUTPUT)),
        };
        gpu.check()?;
        Ok(Self {
            world: None,
            first: None,
            resources,
            quality,
            lamps: LampQuality::default(),
            slots: vec![],
            last: None,
            uploads: 0,
            allocations: 0,
            drawn: 0,
            rebuilds: 0,
            baker: Default::default(),
            width: quality.size[0],
            height: quality.size[1],
            skip: None,
            general: None,
            halves: Default::default(),
        })
    }
    /// Let guests draw soft things at half size, in scenes with this number of samples for each pixel. Call it while
    /// loading, because it makes pipelines, and after `preload_with` if that had a view in [`Range::Scene`](crate::Range).
    /// Without it, and with [`Quality::exact`], everything is drawn in full.
    pub fn prepare_halves(&self, gpu: &Gpu, samples: u32) -> Result<()> {
        let mut halves = self.halves.lock().unwrap_or_else(PoisonError::into_inner);
        for light in [false, true] {
            if (!light || self.resources.programs.hold_light(samples))
                && let Entry::Vacant(place) = halves.entry((samples, light))
            {
                place.insert(Arc::new(super::halves::Merge::new(gpu, samples, light)?));
            }
        }
        Ok(())
    }
    /// That for this view. The one for light comes with the first view that needs it, unless the loading is finished.
    fn merge(&self, gpu: &Gpu, samples: u32, light: bool) -> Result<Option<Arc<super::halves::Merge>>> {
        let has = |light| self.halves.lock().unwrap_or_else(PoisonError::into_inner).get(&(samples, light)).cloned();
        if light && !self.resources.programs.sealed && has(true).is_none() && has(false).is_some() {
            self.prepare_halves(gpu, samples)?;
        }
        Ok(has(light))
    }
    pub fn set_quality(&mut self, mut quality: Quality) {
        quality.samples = self.supported(quality.samples);
        self.quality = quality;
    }
    /// How edges get smooth in the next pictures. A count of samples and a smoothing that were not loaded are made
    /// with the next picture, unless the loading is finished.
    pub fn set_smoothing(&mut self, samples: u32, smoothing: super::Smoothing) {
        self.quality.samples = self.supported(samples);
        self.quality.smoothing = smoothing;
    }
    /// How many lamps the next pictures can have, and what their shadows can cost.
    pub fn set_lamp_quality(&mut self, quality: LampQuality) {
        self.lamps = quality;
    }
    /// What became of each lamp in the last recorded view: its shadow map, or why it has none.
    pub fn lamps(&self) -> Result<LampReport> {
        let pass = self.last()?;
        Ok(pass.lamps.report(&pass.world, &pass.batch))
    }
    fn supported(&self, count: u32) -> u32 {
        match count {
            1 | 2 | 4 | 8 => self.resources.samples[count.trailing_zeros() as usize],
            _ => count,
        }
    }
    /// Finish the initial world registry before loading the always-visible page views.
    pub fn remember_world(&mut self) {
        let active = self.quality.samples;
        self.world = Some(WorldPipelines {
            recipes: self.first.take().unwrap_or_else(|| self.resources.programs.recipes(active)),
            active,
            ready: vec![active],
            pending: None,
        });
    }
    /// Keep drawing with the old count until all shaders for the requested one are ready.
    /// Changes made during compilation are coalesced. Each count is built at most once.
    pub fn request_samples(&mut self, gpu: &Arc<Gpu>, requested: u32) -> Result<u32> {
        let ready = self.prepare_samples(gpu, requested)?;
        let samples = self.supported(requested);
        let Some(world) = &mut self.world else { return Ok(samples) };
        if ready {
            world.active = samples;
        }
        Ok(world.active)
    }
    /// Prepare an auxiliary world view without switching the player's main view.
    pub fn prepare_samples(&mut self, gpu: &Arc<Gpu>, requested: u32) -> Result<bool> {
        let samples = self.supported(requested);
        if !self.resources.samples.contains(&samples) {
            return Err(Fault::new("Unsupported sample count"));
        }
        let Some(world) = &mut self.world else { return Ok(true) };
        let r = &mut self.resources;
        if let Some((count, job)) = &world.pending {
            match job.try_collect() {
                Ok(programs) => {
                    r.programs.install(programs?);
                    world.ready.push(*count);
                    world.pending = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => (),
                Err(_) => return Err(Fault::new("Sample pipeline loading stopped")),
            }
        }
        if world.ready.contains(&samples) {
            return Ok(true);
        }
        if world.pending.is_none() {
            let mut programs = r.programs.for_samples(samples);
            let (gpu, shaders, layouts, recipes) =
                (gpu.clone(), r.shaders.clone(), r.layouts.clone(), world.recipes.clone());
            world.pending = Some((
                samples,
                agentengine_core::jobs::Pending::isolated(move || {
                    programs.build(&gpu, &shaders, &layouts, samples, recipes)?;
                    drop(gpu);
                    Ok(programs)
                }),
            ));
        }
        Ok(false)
    }
    pub fn set_world_quality(&mut self, mut quality: Quality) {
        if let Some(world) = &self.world {
            quality.samples = world.active;
        }
        self.set_quality(quality);
    }
    /// Cumulative part slots uploaded, including edits.
    pub fn assembly_uploads(&self) -> u64 {
        self.uploads
    }
    /// Number of view target allocations since construction.
    pub fn view_allocations(&self) -> u64 {
        self.allocations
    }
    /// Draw list rebuilds. Motion and ordinary parameter writes leave this unchanged.
    pub fn rebuilds(&self) -> u64 {
        self.rebuilds
    }
    /// Recheck the actual mesh handles, including edits received since the
    /// last frame. An unsealed renderer loads its scene in one operation.
    pub fn standby_ready(&self, scene: &Scene) -> bool {
        if !self.resources.programs.sealed {
            return true;
        }
        let mut ready = true;
        scene.standby_meshes(|_, m| {
            ready &= m.bent().is_some() || (0..m.surfaces().len()).all(|i| self.resources.pages.ready(m, i).is_some());
        });
        ready
    }
    pub fn mesh_bytes(&self) -> u64 {
        self.resources.pages.bytes()
    }
    /// Prepare one complete picture on workers. Keep the ticket alive
    /// through record so that the weak surface cache can hand the parts over.
    pub fn warm_view(&self, gpu: &Gpu, scene: &Scene, view: &View) -> super::Warmup {
        self.resources.pages.warm(gpu, scene, view.layers)
    }
    pub fn view_ready(&mut self, gpu: &Gpu, job: &mut super::Warmup) -> Result<bool> {
        job.ready(gpu, &mut self.resources.pages)
    }
    /// Let go of the views whose scene is gone, when nothing is drawn after it.
    pub fn forget(&mut self) {
        self.slots.retain(|s| s.busy() || s.owner.strong_count() != 0);
        self.last = None;
        self.resources.pages.forget();
        self.resources.textures.collect();
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        self.quality.size = [width, height];
    }
    /// Enqueue a 2D mip chain once, while its owner is still off screen.
    pub fn warm_texture(&mut self, image: &Texture) {
        self.resources.textures.warm(image);
    }
    /// Advance one chain by at most one MiB per displayed frame.
    pub fn advance_textures(&mut self, gpu: &Gpu) -> Result<()> {
        self.resources.textures.advance(gpu, 1024 * 1024)
    }
    /// Get the very same texture for a canvas image, a canvas render target
    /// or a material. A target is one RGBA8 layer with one sample.
    pub fn texture(&mut self, gpu: &Gpu, image: &Texture) -> Result<wgpu::Texture> {
        let table = &mut self.resources.textures;
        let i = table.bind(gpu, image, wgpu::TextureViewDimension::D2)?;
        Ok(table.views[i].texture().clone())
    }
    fn prepare(&mut self, gpu: &Gpu, scene: &Scene, view: &View) -> Result<usize> {
        view.check()?;
        let mut quality = self.quality;
        if let Target::Texture(t) = &view.target {
            quality.size = t.size();
            // The directional shadow binding is still required by the shaders.
            // Spotlights have their own map.
            if view.environment.shadows.is_none() {
                quality.shadow_size = 2;
            }
        }
        // The two views of the window share buffers, and writes come before all draws of a
        // submission. So of each family only one can wait to be submitted.
        let window = matches!(view.target, Target::Window);
        let find = |still: bool, family: Option<u64>| {
            self.slots.iter().position(|s| {
                s.shows(scene, view)
                    && (!window || s.pass.quality.exact == still)
                    && family.is_none_or(|f| s.family == f)
                    && !self.slots.iter().any(|o| o.family == s.family && o.busy())
            })
        };
        let slot = find(quality.exact, None);
        let live = (window && quality.exact).then(|| find(false, slot.map(|i| self.slots[i].family))).flatten();
        if let Some(i) = slot
            && !self.slots[i].reload
            && scene.standby.is_none()
            && self.slots[i].pending == 0
            && self.slots[i].stamp.1 == scene.stamp().1
            && self.slots[i].matches(
                gpu,
                scene,
                view,
                quality,
                &Stream { sealed: self.resources.programs.sealed, ..Default::default() },
                &mut self.uploads,
            )
        {
            return Ok(i);
        }
        let mut stream = if self.resources.programs.sealed {
            // A mesh that is not ready keeps the last one that was drawn, in either view.
            let mut last: Vec<_> = self.slots.iter().filter(|s| s.shows(scene, view)).collect();
            last.sort_by_key(|s| std::cmp::Reverse(s.drawn));
            let last: Vec<_> = last.iter().map(|s| &s.pass.batch).collect();
            self.resources.pages.stream(gpu, scene, view.layers, &last)?
        } else {
            Default::default()
        };
        let (pending, kept) = (stream.waiting, std::mem::take(&mut stream.kept));
        // While tiles wait for a worker, the live draw list lasts until one is ready.
        if let Some(i) = slot
            && !self.slots[i].reload
            && self.slots[i].matches(gpu, scene, view, quality, &stream, &mut self.uploads)
        {
            (self.slots[i].pending, self.slots[i].kept) = (pending, kept);
            return Ok(i);
        }
        self.rebuilds += 1;
        let mut assemblies = slot
            .map(|i| {
                let s = &mut self.slots[i];
                s.pending = usize::MAX;
                std::mem::take(&mut s.pass.batch.assemblies)
            })
            .or_else(|| live.map(|i| self.slots[i].pass.batch.assemblies.clone()))
            .unwrap_or_default();
        assemblies.sync(gpu, scene, view.layers, &mut self.uploads)?;
        let previous = slot.map(|i| &self.slots[i].pass.batch);
        let batch = Batch::new(scene, view, &stream, assemblies, previous);
        let material_revisions: Vec<_> = batch.materials.iter().map(|m| m.revision()).collect();
        if let Some(i) = slot.filter(|&i| {
            !self.slots[i].reload
                && self.slots[i].pass.quality == quality
                && super::targets(&quality, &self.slots[i].pass.batch.environment)
                    == super::targets(&quality, &view.environment)
                && self.slots[i].pass.batch.sky.is_some() == batch.sky.is_some()
        }) {
            let s = &mut self.slots[i];
            let same = s.material_revisions == material_revisions
                && s.pass.batch.materials.iter().zip(&batch.materials).all(|(a, b)| a.same(b));
            s.pass.replace(gpu, batch, same, &s.material_revisions, &mut self.resources)?;
            (s.pending, s.kept) = (pending, kept);
            s.material_revisions = material_revisions;
            s.stamp = scene.stamp();
            s.layers = view.layers;
            self.resources.textures.collect();
            return Ok(i);
        }
        let target = materials::target(&quality, &view.environment);
        let shared = live
            .map(|i| &self.slots[i])
            .filter(|s| {
                !s.reload
                    && s.pass.quality.variants == quality.variants
                    && materials::target(&s.pass.quality, &s.pass.batch.environment) == target
            })
            .map(|s| (&s.pass, &s.material_revisions[..]));
        let pass = ScenePass::new(gpu, batch, &mut self.resources, quality, shared)?;
        self.allocations += 1;
        let new_slot = Slot {
            family: slot.or(live).map_or(self.allocations, |i| self.slots[i].family),
            drawn: 0,
            target: view.target.clone(),
            reload: false,
            owner: Arc::downgrade(&scene.identity),
            loaded: slot.is_some_and(|i| self.slots[i].loaded),
            age: 0,
            pending,
            kept,
            busy: Weak::new(),
            stamp: scene.stamp(),
            layers: view.layers,
            material_revisions,
            pass,
        };
        let index = if let Some(i) = slot {
            self.slots[i] = new_slot;
            i
        } else {
            self.slots.push(new_slot);
            self.slots.len() - 1
        };
        self.resources.textures.collect();
        Ok(index)
    }
    /// Warm each scene at load, then seal the pipeline list before play.
    pub fn load(&mut self, gpu: &Gpu, scene: &Scene, view: &View) -> Result<()> {
        let i = self.prepare(gpu, scene, view).map_err(|e| gpu.failure(e))?;
        self.slots[i].loaded = true;
        self.baker.load(gpu, &self.resources).map_err(|e| gpu.failure(e))
    }
    /// Compile the registry from this renderer's WGSL directory at the current sample count.
    pub fn preload(&mut self, gpu: &Gpu, shaders: &crate::Shaders) -> Result<()> {
        let quality = self.quality;
        self.preload_with(gpu, &[Preload { shaders, quality, scenes: vec![] }])
    }
    /// Compile several registries at once, each with the variants that its scenes need. The
    /// first of several is the world: `remember_world` keeps its pipelines alone.
    pub fn preload_with(&mut self, gpu: &Gpu, sets: &[Preload]) -> Result<()> {
        let quality = |own: Quality| Quality { samples: self.supported(own.samples), ..own };
        let sets: Vec<_> = sets.iter().map(|set| (quality(set.quality), set)).collect();
        let r = &mut self.resources;
        let first = r.programs.preload(gpu, &r.shaders, &r.layouts, &sets)?;
        self.first = (sets.len() > 1).then_some(first);
        // Warm common compute pipelines even if the registry has no nodes yet.
        self.load(gpu, &Scene::new(), &View::default())
    }
    /// Material and shared render pipelines plus the four assembly and motion stages, the one that
    /// empties a shadow map and the one for figures.
    pub fn pipeline_count(&self) -> usize {
        let pages = &self.resources.pages;
        self.resources.programs.count() + 5 * usize::from(pages.compute.is_some()) + pages.skins.pipelines()
    }
    pub fn finish_loading(&mut self) {
        self.resources.programs.sealed = true;
    }
    pub fn reload(&mut self, gpu: &Gpu, scene: &Scene, view: &View) -> Result<()> {
        let r = &mut self.resources;
        let next = r.programs.reload(gpu, &r.shaders, &r.layouts)?;
        let old = std::mem::replace(&mut r.programs, next);
        // Keep resident geometry and assembly slots. Refresh each view's
        // pipelines and reflection bindings when it is used again.
        for s in &mut self.slots {
            s.reload = true;
        }
        self.baker.forget();
        if let Err(error) = self.load(gpu, scene, view) {
            self.resources.programs = old;
            return Err(error);
        }
        if let Some(world) = &mut self.world {
            // Do not install variants compiled from the previous shader revision.
            world.pending = None;
        }
        self.resources.programs.sealed = old.sealed;
        Ok(())
    }
    pub fn record(&mut self, gpu: &Gpu, graph: &mut Graph, scene: &Scene, view: &View) -> Result<Stats> {
        self.record_frame(gpu, graph, scene, view, None).map_err(|e| gpu.failure(e))
    }
    /// The same with a guest, such as particles, that draws itself inside the scene.
    pub fn record_with(
        &mut self,
        gpu: &Gpu,
        graph: &mut Graph,
        scene: &Scene,
        view: &View,
        guest: &mut dyn super::Guest,
    ) -> Result<Stats> {
        self.record_frame(gpu, graph, scene, view, Some(guest)).map_err(|e| gpu.failure(e))
    }
    pub(super) fn layouts(&self) -> &Layouts {
        &self.resources.layouts
    }
    fn record_frame(
        &mut self,
        gpu: &Gpu,
        graph: &mut Graph,
        scene: &Scene,
        view: &View,
        guest: Option<&mut dyn super::Guest>,
    ) -> Result<Stats> {
        let dest = match &view.target {
            Target::Texture(t) => Some(self.texture(gpu, t)?),
            _ => None,
        };
        let before = self.slots.len();
        self.slots.retain_mut(|s| {
            if s.busy() {
                return true;
            }
            if s.owner.strong_count() == 0 {
                return false;
            }
            // Page illustrations can outnumber world frames by hundreds.
            // Only another window view should age out the live world.
            if s.loaded || (matches!(s.target, Target::Window) && !matches!(view.target, Target::Window)) {
                return true;
            }
            s.age += 1;
            s.age <= 60
        });
        if before != self.slots.len() {
            self.resources.textures.collect();
        }
        self.last = None;
        let index = self.prepare(gpu, scene, view)?;
        let probes = view.environment.probes.as_ref();
        if let Some(wanted) = probes {
            let pass = &self.slots[index].pass;
            self.baker.follow(gpu, scene, view, wanted, pass, &mut self.resources)?;
        } else {
            self.baker.rest();
        }
        self.slots[index].pass.surround(gpu, probes.map(|_| &self.baker));
        let light = materials::holds_light(materials::screen(&view.environment));
        let merge = self.merge(gpu, self.slots[index].pass.quality.samples, light)?;
        let r = &mut self.resources;
        let bloom =
            view.environment.spread().map(|_| r.programs.bloom(gpu, &r.shaders, &r.layouts.blur)).transpose()?;
        let focus = view.environment.focus.map(|_| {
            let pass = &self.slots[index].pass;
            let key = materials::target(&pass.quality, &view.environment);
            r.programs.focus(gpu, &r.shaders, &r.layouts, key, Some(&pass.materials))
        });
        let focus = focus.transpose()?;
        self.drawn += 1;
        let slot = &mut self.slots[index];
        (slot.age, slot.drawn) = (0, self.drawn);
        slot.busy = graph.recording();
        let pass = &mut slot.pass;
        pass.skip.clone_from(&self.skip);
        pass.general.clone_from(&self.general);
        pass.world.again.clone_from(&scene.again);
        pass.lamps.quality = self.lamps;
        let mut camera = view.clone();
        camera.camera = camera.camera.relative(pass.batch.origin);
        let stats = pass.encode(gpu, graph, &camera, view.time, guest, merge.as_deref(), bloom.as_ref(), focus)?;
        if let Some(t) = dest {
            graph.encoder.copy_texture_to_texture(pass.output.as_image_copy(), t.as_image_copy(), t.size());
        }
        self.last = Some(index);
        self.width = pass.width;
        self.height = pass.height;
        gpu.check()?;
        Ok(stats)
    }
    pub fn draw(&mut self, gpu: &Gpu, graph: &mut Graph, scene: &Scene, view: &View) -> Result<(Submitted, Stats)> {
        let stats = self.record(gpu, graph, scene, view).inspect_err(|_| graph.begin(gpu))?;
        Ok((graph.submit(gpu)?, stats))
    }
    pub(super) fn last(&self) -> Result<&ScenePass> {
        self.last.and_then(|i| self.slots.get(i)).map(|s| &s.pass).ok_or_else(|| Fault::new("No recorded view"))
    }
    /// The probes of the last picture, if it had some, see [`Probes`](crate::Probes).
    pub fn probes(&self) -> Option<super::ProbeReport> {
        self.baker.report()
    }
    /// Where the light of probes is kept between two starts.
    pub fn keep_probes(&mut self, store: Option<Box<dyn super::ProbeStore>>) {
        self.baker.store = store;
    }
    /// Work the light of probes out in small steps, one for each picture. Until it is ready, pictures have the light of
    /// before. Without this a picture waits for it, and so it is what follows from the scene alone.
    pub fn wait_for_probes(&mut self, waits: bool) {
        self.baker.is_patient = !waits;
    }
    /// The actual number of samples per pixel in the last recorded scene.
    pub fn recorded_samples(&self) -> Result<u32> {
        Ok(self.last()?.quality.samples)
    }
    /// Keep the last complete world on screen during a landing, even when
    /// a page illustration was the last view recorded.
    pub fn previous_window(&self, scene: &Scene) -> Option<wgpu::TextureView> {
        self.slots
            .iter()
            .filter(|s| s.stamp.0 == scene.stamp().0 && matches!(s.target, Target::Window) && !s.pass.quality.exact)
            .max_by_key(|s| s.drawn)
            .map(|s| s.pass.output())
    }
    pub fn output(&self) -> Result<wgpu::TextureView> {
        Ok(self.last()?.output())
    }
    /// Begin to bring the last picture into main memory, see [`Gpu::bring`]. Its alpha means nothing.
    pub fn bring(&self, gpu: &Gpu) -> Result<Coming> {
        self.last()?.bring(gpu)
    }
    pub fn read_back(&self, gpu: &Gpu) -> Result<Vec<u8>> {
        self.last()?.read_back(gpu)
    }
    pub fn costs(&self) -> Vec<String> {
        self.last().map_or_else(|_| vec![], ScenePass::costs)
    }
    pub fn assembly_triangles(&self, gpu: &Gpu) -> Result<[u64; 3]> {
        self.last()?.assembly_triangles(gpu)
    }
}

#[cfg(test)]
mod residency {
    use super::*;
    use crate::{Mesh, Surface, Visibility};
    fn renderer(gpu: &Gpu) -> Result<Renderer> {
        Renderer::new(gpu, "", Quality { size: [64, 64], samples: 1, ..Default::default() })
    }
    #[test]
    fn a_chain_is_bound_only_when_complete() -> Result<()> {
        use crate::{Format, Pixels, TextureKind};
        let gpu = Gpu::headless()?;
        let mut r = renderer(&gpu)?;
        let image = Texture::mipmapped(
            Pixels {
                size: [1024, 512, 1],
                kind: TextureKind::D2,
                format: Format::Rgba8,
                bytes: vec![110; 1024 * 512 * 4 + 512 * 256 * 4],
            },
            2,
        )?;
        let start = r.resources.textures.views.len();
        r.warm_texture(&image);
        r.warm_texture(&image);
        for _ in 0..2 {
            r.advance_textures(&gpu)?;
            assert_eq!(r.resources.textures.views.len(), start);
        }
        r.advance_textures(&gpu)?;
        assert_eq!(r.resources.textures.views.len(), start + 1);
        let bound = r.texture(&gpu, &image)?;
        assert_eq!(bound.mip_level_count(), 2);
        r.advance_textures(&gpu)?;
        assert_eq!(r.resources.textures.views.len(), start + 1);
        Ok(())
    }

    #[test]
    fn a_forgotten_scene_leaves_no_mesh_on_its_way() -> Result<()> {
        let gpu = Gpu::headless()?;
        let mut r = renderer(&gpu)?;
        let mut scene = Scene::new();
        r.load(&gpu, &scene, &View::default())?;
        r.finish_loading();
        let surface = Surface { positions: vec![agentengine_core::Vec3::ONE; 24_000], ..Default::default() };
        scene.add(Mesh::single(surface)?);
        r.prepare(&gpu, &scene, &View::default())?;
        assert_eq!(r.resources.pages.preparing(), 1);
        drop(scene);
        r.forget();
        assert_eq!((r.resources.pages.preparing(), r.slots.len()), (0, 0));
        Ok(())
    }
    #[test]
    fn shadowless_inset_has_no_large_atlas() -> Result<()> {
        let gpu = Gpu::headless()?;
        let mut r = renderer(&gpu)?;
        let view = View::to(&Texture::target(80, 64)?)?;
        r.draw(&gpu, &mut Graph::new(&gpu, 0)?, &Scene::new(), &view)?.0.wait(&gpu)?;
        assert_eq!(r.last()?.shadow.texture().width(), 2);
        Ok(())
    }
    #[test]
    fn flight_keeps_one_tile_per_slot_through_a_burst() -> Result<()> {
        use agentengine_core::Vec3;
        let gpu = Gpu::headless()?;
        let mut r = renderer(&gpu)?;
        let mut scene = Scene::new();
        let mut graph = Graph::new(&gpu, 0)?;
        let mut view = View::default();
        let material = crate::Material::new(crate::library::Glass::default());
        let tile = |x: f32, count: usize| {
            let mut positions = Vec::with_capacity(3 * count);
            for j in 0..count {
                let y = j as f32 * 2. / count as f32 - 1.;
                positions.extend([
                    Vec3::new(x, y, -2.),
                    Vec3::new(x, y + 1.5 / count as f32, -2.),
                    Vec3::new(x + 0.055, y, -2.),
                ]);
            }
            Mesh::single(Surface { positions, material: Some(material.clone()), ..Default::default() })
        };
        let mut rows = Vec::new();
        for i in 0..32 {
            let x = i as f32 / 16. - 1.;
            let old = tile(x, 1)?;
            let n = if i < 16 { 512 } else { 2048 };
            rows.push((scene.add(old.clone()), old, tile(x, n)?, n as u64 * 3 * 48));
        }
        r.load(&gpu, &scene, &view)?;
        r.finish_loading();
        for (id, _, mesh, _) in &rows {
            scene[*id].content = crate::Content::Mesh(mesh.clone());
        }
        let mut done = vec![false; rows.len()];
        let list = |r: &Renderer| -> Result<Vec<_>> {
            let b = &r.last()?.batch;
            Ok(b.instances.iter().map(|o| (o.id, b.meshes[o.mesh].key())).collect())
        };
        for i in 0..500 {
            view.camera.origin[0] = -((4 - i.min(4)) as f64) * 0.25;
            r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
            let shown = list(&r)?;
            assert_eq!(shown.len(), rows.len());
            let (mut new_buffers, mut bytes, mut total) = (0, 0, 0);
            for (((id, old, mesh, size), active), (node, key)) in rows.iter().zip(&mut done).zip(shown) {
                assert_eq!(*id, node);
                if key == mesh.key() {
                    if !*active {
                        // One surface, one packed buffer, one worker result.
                        new_buffers += 1;
                        bytes += size;
                        *active = true;
                    }
                    total += size;
                } else {
                    assert!(!*active);
                    assert_eq!(key, old.key());
                    total += 3 * 48;
                }
            }
            assert!(new_buffers <= 8 && bytes <= 2 * 1024 * 1024);
            assert_eq!(r.mesh_bytes(), total);
            if done.iter().all(|v| *v) {
                break;
            }
        }
        assert!(done.iter().all(|v| *v));
        assert_eq!(r.view_allocations(), 1);
        let mut full = renderer(&gpu)?;
        full.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        assert_eq!(list(&r)?, list(&full)?);
        let image = r.read_back(&gpu)?;
        assert!(image.chunks_exact(4).any(|pixel| pixel != &image[..4]));
        assert_eq!(image, full.read_back(&gpu)?);
        Ok(())
    }

    #[test]
    fn moving_copies_keep_local_rows_when_a_tile_arrives() -> Result<()> {
        use crate::{Instance, MultiMesh};
        use agentengine_core::Vec3;
        let gpu = Gpu::headless()?;
        let mut graph = Graph::new(&gpu, 0)?;
        let mut r = renderer(&gpu)?;
        let mut scene = Scene::new();
        let view = View::default();
        let mesh = Mesh::single(Surface {
            positions: vec![Vec3::new(-1., -1., -2.), Vec3::new(0., 1., -2.), Vec3::new(1., -1., -2.)],
            material: Some(crate::Material::new(crate::library::Glass::default())),
            ..Default::default()
        })?;
        let mut ids = vec![];
        for i in 0..32 {
            let id = scene.add(MultiMesh::new(mesh.clone(), vec![Instance::default()]));
            scene[id].transform.origin.x = (i + 1) as f32;
            ids.push(id);
        }
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        for &id in &ids {
            scene[id].transform.origin.x -= 1.;
        }
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        let before = r.read_back(&gpu)?;
        let tile = scene.add(mesh);
        scene[tile].transform.origin.x = -100.;
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        assert_eq!(r.rebuilds(), 2);
        assert_eq!(r.read_back(&gpu)?, before);
        assert!(r.last()?.world.items.iter().all(|i| !i.baked));
        Ok(())
    }

    #[test]
    fn removing_a_shader_keeps_the_other_parameter_table() -> Result<()> {
        use crate::library::Unshaded;
        let gpu = Gpu::headless()?;
        let mut graph = Graph::new(&gpu, 0)?;
        let mut r = renderer(&gpu)?;
        let mut scene = Scene::new();
        let view = View::default();
        let tile = |m| {
            Mesh::single(Surface {
                positions: vec![
                    agentengine_core::Vec3::ZERO,
                    agentengine_core::Vec3::UP,
                    agentengine_core::Vec3::RIGHT,
                ],
                material: Some(m),
                ..Default::default()
            })
        };
        let first = scene.add(tile(crate::Material::new(crate::library::Glass::default()))?);
        let patch = crate::Material::new(Unshaded::default());
        scene.add(tile(patch)?);
        r.load(&gpu, &scene, &view)?;
        r.finish_loading();
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        let groups = r.last()?.materials.groups.clone();
        assert_eq!(groups.len(), 2);
        scene.remove(first);
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        assert_eq!(r.last()?.materials.groups, groups[1..]);
        assert_eq!(r.last()?.materials.bound[0].as_ref().unwrap().group, 0);
        scene.add(tile(crate::Material::new(Unshaded::default()))?);
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        assert_ne!(r.last()?.materials.groups, groups[1..]);
        Ok(())
    }

    #[test]
    fn sleeping_mesh_outlives_its_cache_key() -> Result<()> {
        let gpu = Gpu::headless()?;
        let mut r = renderer(&gpu)?;
        let mut scene = Scene::new();
        let mut graph = Graph::new(&gpu, 0)?;
        let view = View::default();
        r.load(&gpu, &scene, &view)?;
        r.finish_loading();
        let mesh = Mesh::single(Surface {
            positions: vec![agentengine_core::Vec3::ZERO, agentengine_core::Vec3::UP, agentengine_core::Vec3::RIGHT],
            ..Default::default()
        })?;
        let id = scene.add(mesh.clone());
        scene[id].range = Some(Visibility::NEVER);
        for _ in 0..100 {
            r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
            if !r.slots[0].kept.is_empty() {
                break;
            }
        }
        assert!(!r.slots[0].kept.is_empty());
        scene.remove(id);
        assert!(mesh.shared(), "cache still holds geometry without the mesh");
        r.draw(&gpu, &mut graph, &scene, &view)?.0.wait(&gpu)?;
        assert!(!mesh.shared());
        Ok(())
    }
}
