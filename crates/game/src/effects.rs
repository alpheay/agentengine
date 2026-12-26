//! Particle effects: what the state does for them, and the part of a picture.
use crate::game::Spot;
use crate::library::Library;
use agentengine_core::{Fault, Result, Tick, Vec3};
use agentengine_gpu::{Gpu, Graph, wgpu};
use agentengine_particles::{self as particles, Emitter, Emitters, FlatEye, FlatTarget, Particles};
use agentengine_reflect::closest;
use agentengine_render::{Environment, Range, Renderer};
use agentengine_sprite::{PixelPerfect, View2, is_lit};
use agentengine_world::{Entity, Transform, Transform2, World};
use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};

/// Where the effects of a game are, below `assets`.
pub const FOLDER: &str = "effects";
/// Particles that are older than this many ticks and not in a picture yet are forgotten.
const KEPT: u64 = 600;

pub fn play(world: &mut World, name: &str, at: Spot, tick: u64) -> Entity {
    match at {
        Spot::Space(at) => particles::play(world, name, at, tick),
        Spot::Flat(at) => {
            let entity = particles::play(world, name, Vec3::ZERO, tick);
            world.remove::<Transform>(entity);
            world.insert(entity, Transform2::at(at));
            entity
        }
    }
}

/// What the emitters did in the last ticks. Particles depend on where their emitter was, so a picture that is taken
/// after a hundred ticks without one has to know the way. It is not a part of the state: after a jump the particles
/// are as if everything had always been where it is.
#[derive(Default)]
pub struct Trail {
    /// From the first to the last tick nothing has changed.
    kept: VecDeque<(u64, u64, Emitters)>,
    /// Another one is another history. No two sessions of a program have the same.
    epoch: u64,
}

fn next_epoch() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Trail {
    /// After a jump to another state.
    pub fn begin(&mut self, world: Option<&World>, tick: Tick) {
        self.kept.clear();
        self.epoch = next_epoch();
        self.keep(world, tick);
    }
    /// For a copy of the game that goes its own way.
    pub fn branch(&self) -> Self {
        Self { kept: self.kept.clone(), epoch: next_epoch() }
    }
    /// After each tick, or a change between two.
    pub fn keep(&mut self, world: Option<&World>, tick: Tick) {
        let Some(world) = world else { return };
        let nothing = world.first::<Emitter>().is_none();
        if nothing && self.kept.back().is_none_or(|(.., last)| last.is_empty()) && self.kept.len() < 2 {
            self.kept.clear();
            return;
        }
        let now = Emitters::of(world);
        let tick = tick.0;
        while self.kept.front().is_some_and(|(_, last, _)| last + KEPT < tick) {
            self.kept.pop_front();
        }
        match self.kept.back_mut() {
            Some((_, last, same)) if *same == now => *last = tick,
            // Something was changed between two ticks, so what was drawn of this one is wrong.
            Some((first, last, same)) if *last == tick => {
                self.epoch = next_epoch();
                if first == last {
                    *same = now;
                } else {
                    *last -= 1;
                    self.kept.push_back((tick, tick, now));
                }
            }
            _ => self.kept.push_back((tick, tick, now)),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }
}

/// What is wrong in the files, also of those that nothing shows yet.
pub fn mistakes(library: &Library) -> Vec<Fault> {
    match library.texts(FOLDER) {
        Ok(files) => files
            .into_iter()
            .filter_map(|(_, path, text)| particles::read(&format!("assets/{path}"), &text).err())
            .flatten()
            .collect(),
        Err(fault) => vec![fault],
    }
}

/// Whether an effect goes on for ever, as one with `loop` does.
pub fn is_endless(name: &str, library: &Library) -> bool {
    let files = library.texts(FOLDER).unwrap_or_default();
    let own = files.iter().find(|(own, ..)| own == name).map(|(_, _, text)| text.as_str());
    let text = own.or_else(|| particles::source(name));
    text.and_then(|text| particles::read("", text).ok()).is_some_and(|effect| effect.r#loop)
}
/// Somebody has shown it with `step.effect` all the same.
pub fn endless(name: &str) -> Fault {
    Fault::new(format!("warning: the effect `{name}` has no end, and `step.effect` plays it for 10 s"))
        .fix("say how long with `step.effect_for(world, name, at, 0.5)`")
}

/// Emitters whose effect does not exist or cannot be read, for somebody who takes no picture.
pub fn problems(world: &World, library: &Library) -> Vec<Fault> {
    let mut files: Option<Vec<(String, String, String)>> = None;
    let (mut read, mut looped) = (BTreeSet::new(), BTreeSet::new());
    let mut faults = Vec::new();
    // A flat game without sprites draws its world by itself, and that is where they are.
    let unseen = crate::stage::has_scene(world) && !crate::plane::has_plane(world);
    for (entity, emitter) in world.all::<Emitter>() {
        if unseen && particles::is_flat(world, entity) {
            let cause = format!("`{}` is in the flat world, and no camera shows that", world.label(entity));
            faults.push(Fault::new(cause).fix("add an entity with a `camera2`, or give it a `transform`"));
        }
        let files = files.get_or_insert_with(|| library.texts(FOLDER).unwrap_or_default());
        // `step.effect` lets it go after ten seconds, and until then it goes on.
        let once = emitter.until.is_none() && emitter.on && emitter.remove_at == Some(emitter.since + 600);
        if once && looped.insert(&emitter.effect) {
            if is_endless(&emitter.effect, library) {
                faults.push(endless(&emitter.effect));
            }
        }
        // An own file wins over the effect of the engine with its name.
        if let Some((_, path, text)) = files.iter().find(|(name, ..)| *name == emitter.effect) {
            if read.insert(&emitter.effect) {
                faults.extend(particles::read(&format!("assets/{path}"), text).err().into_iter().flatten());
            }
        } else if particles::source(&emitter.effect).is_none() {
            let known = files.iter().map(|(name, ..)| name.as_str()).chain(particles::names().map(|name| name as &str));
            let cause = format!("`{}` shows `{}`, and there is no such effect", world.label(entity), emitter.effect);
            faults.push(Fault::new(cause).fix(closest(&emitter.effect, known)));
        }
    }
    faults
}

/// What there is to draw of the particles in a flat world.
#[derive(Default)]
pub struct Spray {
    /// Numbers for [`Particles::draw_flat`], from back to front.
    pub items: Vec<usize>,
    /// The first of them lie over these layers of the world, the others over all of it.
    pub layers: Vec<i32>,
}

/// The particles on the graphics card. Nothing is made before the first emitter.
#[derive(Default)]
pub struct Effects {
    pub particles: Option<Particles>,
    /// Whether some are in a flat world.
    pub flat: bool,
    /// See [`Settings::quick_effects`](crate::Settings::quick_effects).
    pub quick: bool,
    epoch: u64,
    reached: u64,
    /// Of the files.
    version: Option<u32>,
    /// Whether one of the files has an emitter with a `shadow`, and for which version of them that was found out.
    shadows: Option<(u32, bool)>,
}

impl Effects {
    /// Bring the particles to the moment of a picture. How they are depends on what is kept and not on what was drawn
    /// before.
    pub fn follow(&mut self, gpu: &Gpu, trail: &Trail, library: &Library, weight: f64) -> Result<()> {
        if trail.is_empty() {
            self.flat = false;
            if let Some(particles) = &mut self.particles {
                particles.clear();
                self.epoch = 0;
            }
            return Ok(());
        }
        let particles = match &mut self.particles {
            Some(particles) => particles,
            None => self.particles.insert(Particles::new(gpu, Tick::RATE)?),
        };
        particles.set_halves(self.quick);
        if self.version != Some(library.version()) {
            self.version = Some(library.version());
            for (name, path, text) in library.texts(FOLDER)? {
                if let Err(faults) = particles.read(&name, &format!("assets/{path}"), &text) {
                    faults.into_iter().for_each(|fault| library.fault(fault));
                }
            }
        }
        let last = trail.kept.back().map_or(0, |(_, last, _)| *last);
        // Tick 0 is one that can be drawn too.
        let mut next = self.reached + 1;
        if self.epoch != trail.epoch || last < self.reached {
            particles.clear();
            self.epoch = trail.epoch;
            next = 0;
        }
        let from = next;
        for (first, last, emitters) in trail.kept.iter().filter(|(_, last, _)| *last >= from) {
            for tick in [*first, *last] {
                if tick >= next {
                    particles.follow_emitters(emitters, tick);
                    next = tick + 1;
                }
            }
        }
        self.reached = last;
        self.flat = trail.kept.iter().any(|(_, _, emitters)| emitters.any_flat());
        particles.set_weight(weight as f32);
        particles.problems().into_iter().for_each(|fault| library.fault(fault));
        Ok(())
    }

    /// Whether something in a scene may cast the shadow of particles. It asks the files and not the world, so that the
    /// shaders are the same before the first smoke comes.
    pub fn cast(&mut self, library: &Library) -> Result<bool> {
        let version = library.version();
        if let Some((_, known)) = self.shadows.filter(|(known, _)| *known == version) {
            return Ok(known);
        }
        let shown = self.particles.as_ref().is_some_and(Particles::casts);
        let casts = |text: &str| match particles::read("", text) {
            Ok(effect) => effect.emitters.values().any(|source| source.shadow > 0.),
            // The last good one is still shown, and what is wrong is said there.
            Err(_) => shown,
        };
        let found = library.texts(FOLDER)?.iter().any(|(_, _, text)| (shown || text.contains("shadow")) && casts(text));
        self.shadows = Some((version, found));
        Ok(found)
    }

    /// Those of a flat world that are in a picture.
    pub fn flat(
        &mut self,
        gpu: &Gpu,
        graph: &mut Graph,
        eye: &FlatEye,
        world: Option<&World>,
        look: Option<View2>,
        format: wgpu::TextureFormat,
    ) -> Result<Spray> {
        let Some(particles) = self.particles.as_mut().filter(|_| self.flat) else { return Ok(Spray::default()) };
        let target = FlatTarget { format, samples: 1, depth: None };
        let found = particles.prepare_flat(gpu, graph, eye, target)?;
        // Of pixel art they are pixels too, wherever they are.
        let retro = look.is_some_and(|look| look.pixel_perfect == PixelPerfect::Retro);
        let layer = |item: &usize| found[*item].over.or(retro.then_some(i32::MAX));
        let mut items: Vec<usize> = (0..found.len()).collect();
        items.sort_by_key(|item| layer(item).map_or((1, 0), |layer| (0, layer)));
        let layers: Vec<i32> = items.iter().map_while(layer).collect();
        if !layers.is_empty() && world.is_some_and(is_lit) {
            particles.for_flat_lit(gpu)?;
        }
        Ok(Spray { items, layers })
    }

    /// For a scene, in the range of the view and in its air. `None` if there are no particles.
    pub fn scene(
        &mut self,
        gpu: &Gpu,
        renderer: &Renderer,
        samples: u32,
        environment: &Environment,
    ) -> Result<Option<&mut Particles>> {
        let Some(particles) = self.particles.as_mut().filter(|_| self.epoch != 0) else { return Ok(None) };
        match (environment.air.is_some(), environment.range) {
            (true, range) => particles.for_air(gpu, renderer, samples, range != Range::Display)?,
            (false, Range::Display) => particles.for_scene(gpu, renderer, samples)?,
            (false, Range::Scene { .. }) => particles.for_light(gpu, renderer, samples)?,
        }
        Ok(Some(particles))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Frame;
    use crate::game::{Game, Start, Step};
    use crate::host::Host;
    use crate::look::{Camera, Mesh};
    use crate::picture::Shot;
    use crate::session::Session;
    use agentengine_core::{Color, Rect2, Vec2};
    use agentengine_reflect::Reflect;
    use agentengine_render::{Air, Quality, Scene, View};

    #[test]
    fn whoever_plays_an_effect_without_an_end_is_told() {
        let mut types = agentengine_world::Types::new();
        types.add::<Emitter>();
        let mut world = World::with_types(types);
        let library = Library::new(std::env::temp_dir().join("no such folder"));
        let place = |world: &mut World, name: &str| play(world, name, Vec3::ZERO.into(), 5);
        place(&mut world, "explosion");
        assert_eq!(problems(&world, &library), []);
        let magic = place(&mut world, "magic");
        let told = problems(&world, &library);
        assert!(told.len() == 1 && told[0].cause.contains("`magic` has no end"), "{told:?}");
        // As `step.effect_for` does it.
        world.get_mut::<Emitter>(magic).unwrap().until = Some(30);
        assert_eq!(problems(&world, &library), []);
    }

    #[test]
    fn a_view_makes_only_its_own_pipelines() -> Result<()> {
        let gpu = Gpu::headless()?;
        let made = |range, air: Option<Air>| -> Result<usize> {
            let quality = Quality { size: [32; 2], samples: 1, shadow_size: 64, ..Quality::default() };
            let mut renderer = Renderer::new(&gpu, "no folder", quality)?;
            let (scene, mut view, mut graph) = (Scene::new(), View::default(), Graph::new(&gpu, 0)?);
            (view.environment.range, view.environment.air) = (range, air);
            renderer.record(&gpu, &mut graph, &scene, &view)?;
            let particles = Some(Particles::new(&gpu, Tick::RATE)?);
            let mut effects = Effects { particles, epoch: 1, ..Effects::default() };
            let before = gpu.pipelines_made();
            if let Some(particles) = effects.scene(&gpu, &renderer, 1, &view.environment)? {
                renderer.record_with(&gpu, &mut graph, &scene, &view, particles)?;
            }
            Ok(gpu.pipelines_made() - before)
        };
        let light = Range::Scene { tone: agentengine_render::Tone::Agx, exposure: 0. };
        let plain = made(Range::Display, None)?;
        let others =
            [made(light, None)?, made(Range::Display, Some(Air::default()))?, made(light, Some(Air::default()))?];
        assert_eq!(others, [plain; 3]);
        Ok(())
    }

    #[derive(Clone, Reflect)]
    struct Yard {
        world: World,
        /// A picture in a corner.
        page: String,
    }
    impl Game for Yard {
        const NAME: &str = "yard";
        type Command = ();
        fn new(start: &mut Start) -> Result<Self> {
            let mut world = start.world();
            let floor = world.spawn("floor");
            world.with(floor, Transform::at(Vec3::new(0., -0.5, 0.))).with(floor, Mesh::cuboid(6., 1., 6.));
            let smoke = world.spawn("smoke");
            world.with(smoke, Transform::at(Vec3::new(0., 1.5, 0.))).with(smoke, Emitter::new("puff", 0));
            let mirror = world.spawn("mirror");
            let place = Transform::at(Vec3::new(0., 4., 5.)).turned(Vec3::RIGHT, -35.);
            world.with(mirror, place).with(mirror, Camera::default());
            Ok(Self { world, page: String::new() })
        }
        fn step(&mut self, _: &mut Step<()>) {}
        fn draw(&self, frame: &mut Frame) {
            if !self.page.is_empty() {
                frame.image(&self.page, Rect2::new(Vec2::ZERO, Vec2::splat(64.)), Color::WHITE);
            }
        }
        fn world(&self) -> Option<&World> {
            Some(&self.world)
        }
    }
    const PUFF: &str =
        "[emitters.a]\nburst = 200\nspeed = 0\nlifetime = 100\nsize = 1\nshape = { sphere = { radius = 0.6 } }\n";
    fn write(root: &std::path::Path, text: &str) {
        let folder = root.join("assets/effects");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("puff.toml"), text).unwrap();
    }
    fn yard(root: &std::path::Path, text: &str) -> Host<Yard> {
        write(root, text);
        let mut host = Host::new(Session::new(1, None, root.into()).unwrap());
        (0..20).for_each(|_| host.session.step());
        host
    }

    #[test]
    fn a_file_with_a_shadow_changes_the_picture() {
        let root = tempfile::tempdir().unwrap();
        let shot = Shot::new([320, 180]);
        let take = |text: &str| yard(root.path(), text).take(&shot).unwrap();
        let open = take(PUFF);
        // A word in a comment is not one.
        assert_eq!(take(&format!("# shadow\n{PUFF}")).mismatches(&open).unwrap(), 0);
        let mut host = yard(root.path(), &format!("{PUFF}shadow = 1"));
        let shaded = host.take(&shot).unwrap();
        let darker = open.rgba.iter().zip(&shaded.rgba).filter(|(a, b)| a.saturating_sub(**b) > 15).count();
        assert!(darker > 600, "{darker}");
        // With a mistake in the file the last good one stays, with its shadow.
        write(root.path(), &format!("{PUFF}shadw = 1"));
        assert!(!host.reload().is_empty());
        assert_eq!(host.take(&shot).unwrap().mismatches(&shaded).unwrap(), 0);
        write(root.path(), PUFF);
        assert_eq!(host.reload(), []);
        assert_eq!(host.take(&shot).unwrap().mismatches(&open).unwrap(), 0);
    }

    #[test]
    fn a_shadow_makes_no_more_pipelines_for_a_picture_inside_the_picture() {
        let root = tempfile::tempdir().unwrap();
        let shot = Shot::new([320, 180]);
        let made = |text: &str| {
            let mut host = yard(root.path(), text);
            host.take(&shot).unwrap();
            let gpu = host.painter().unwrap().gpu.clone();
            ["camera:mirror", "figure:floor"].map(|page| {
                let before = gpu.pipelines_made();
                host.session.state.game.page = page.into();
                host.take(&shot).unwrap();
                gpu.pipelines_made() - before
            })
        };
        assert_eq!(made(&format!("{PUFF}shadow = 1")), made(PUFF));
    }
}
