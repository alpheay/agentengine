//! The particles of a world: they follow its emitters, and draw themselves inside a scene or a flat game.
use crate::bake::{Baked, BakedSource, Reach, Surroundings, Walls};
use crate::draw::{DEPTH, FLAT_LIT, FlatTarget, Holds, Look, Pipelines, SHADOW, flat_name};
use crate::emitters::{Emitters, Emitting};
use crate::layout::{BLOCK, Eye, RIBBON, Seen, Show, Step, TRAIL};
use crate::meshes::Models;
use crate::simulate::{Behind, Simulation};
use crate::stage::{Cast, Drawn, Item, Shape, Stages};
use crate::store::{Store, Stream};
use crate::textures::{self, Detail, Picture};
use crate::timing::Moment;
use crate::track::{Places, Track, blend};
use crate::{Amount, Blend, Draw, Effect, Form, Sheet, library};
use agentengine_core::{Fault, Result, Vec2};
use agentengine_gpu::{Gpu, Graph, wgpu::*};
use agentengine_reflect::closest;
use agentengine_render::{Area, Guest, Mesh, Offer, Offers, Pose, Renderer, Sight};
use agentengine_world::{Entity, World};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// One emitter component and its particles, also after its entity is gone.
pub(crate) struct Run {
    pub track: Track,
    pub streams: Vec<Stream>,
    /// The tick that the particles have reached.
    done: Option<i64>,
    /// The zero of the simulation in the world.
    anchor: [f64; 3],
}

/// All particles of a world. See the crate for how to use it.
pub struct Particles {
    pub(crate) tick: f64,
    pub(crate) effects: BTreeMap<String, Baked>,
    models: Models,
    corners: Buffer,
    textures: BTreeMap<String, usize>,
    pictures: Vec<TextureView>,
    details: Vec<Detail>,
    /// See [`set_halves`](Self::set_halves).
    halves: bool,
    sheets: BTreeMap<String, Option<Sheet>>,
    tables_changed: bool,
    pub(crate) store: Store,
    simulation: Simulation,
    stages: Stages,
    pipelines: Pipelines,
    pub(crate) measure: crate::report::Measure,
    pub(crate) runs: Vec<Run>,
    pub(crate) now: Option<i64>,
    weight: f32,
    /// Emitters that a scene does not show.
    hidden: BTreeSet<Entity>,
    /// The last picture of a scene and that of a flat game, which can be recorded one within the other.
    scene: Option<Drawn>,
    flat: Option<Drawn>,
    /// The camera of the last picture and where its zero was.
    pub(crate) eye: Option<View>,
}
/// The lowest and the highest corner of a box.
pub(crate) type Corners = ([f64; 3], [f64; 3]);
/// How the last picture was seen.
#[derive(Clone)]
pub(crate) struct View {
    pub eye: Eye,
    pub camera: Pose,
    pub origin: [f64; 3],
    pub size: [u32; 2],
}

/// The camera of a flat game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatEye {
    /// What is in the middle of the picture.
    pub center: Vec2,
    /// Units of the game from the bottom of the picture to its top.
    pub height: f32,
    /// The turn of the camera against the clock.
    pub degrees: f32,
    /// Pixels of the picture.
    pub size: [u32; 2],
}
/// Something to draw in a flat game, with [`Particles::draw_flat`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatItem {
    pub entity: Entity,
    /// `layer` of the emitter within its effect. The items of an entity are sorted by it already.
    pub layer: i32,
    /// `layer` of the [`Emitter`](crate::Emitter): draw it after what is on this layer of the flat world, and before the
    /// next one. `None` comes after everything.
    pub over: Option<i32>,
    pub min: Vec2,
    pub max: Vec2,
}

fn snap(place: [f64; 3]) -> [f64; 3] {
    place.map(|v| (v / 1024.).round() * 1024.)
}
fn less(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}
fn at(origin: [f64; 3]) -> Pose {
    Pose { origin, ..Pose::default() }
}
pub(crate) fn length(v: [f64; 3]) -> f64 {
    v.iter().map(|v| v * v).sum::<f64>().sqrt()
}
fn four(v: [f64; 3], w: f64) -> [f32; 4] {
    [v[0] as f32, v[1] as f32, v[2] as f32, w as f32]
}
/// One number for the size of an entity.
pub(crate) fn scale_of(pose: &Pose, flat: bool) -> f64 {
    let [x, y, z] = pose.axes.map(length);
    if flat { (x * y).sqrt() } else { (x * y * z).cbrt() }
}
impl Particles {
    /// With the effects, textures and meshes of the engine. `ticks_per_second` is that of the simulation of the game.
    pub fn new(gpu: &Gpu, ticks_per_second: u32) -> Result<Self> {
        if ticks_per_second == 0 {
            return Err(
                Fault::new("Particles need at least one tick per second").fix("Give the rate of the simulation")
            );
        }
        let stages = Stages::new(gpu)?;
        let mut particles = Self {
            tick: 1. / f64::from(ticks_per_second),
            effects: BTreeMap::new(),
            models: Models::new(),
            corners: agentengine_gpu::initialized(gpu, "particle meshes", &[0; 32], BufferUsages::VERTEX)?,
            textures: BTreeMap::new(),
            pictures: Vec::new(),
            details: Vec::new(),
            halves: false,
            sheets: BTreeMap::new(),
            tables_changed: true,
            store: Store::new(gpu)?,
            simulation: Simulation::new(gpu)?,
            pipelines: Pipelines::new(&stages.draw_layout),
            stages,
            measure: crate::report::Measure::new(gpu)?,
            runs: Vec::new(),
            now: None,
            weight: 1.,
            hidden: BTreeSet::new(),
            scene: None,
            flat: None,
            eye: None,
        };
        for (name, picture) in textures::all() {
            particles.add_texture(gpu, name, &picture)?;
        }
        for (name, text) in library::FILES {
            particles.read(name, &format!("{name}.toml"), text).map_err(|faults| {
                faults.into_iter().next().unwrap_or_else(|| Fault::new("an effect of the engine is broken"))
            })?;
        }
        Ok(particles)
    }
    /// Prepare the pipelines for scenes of a renderer with this number of samples for each pixel. Call it again for
    /// every other number that the player can choose.
    ///
    /// A view with a tone, [`Range::Scene`](agentengine_render::Range), has others. They are made with its first picture,
    /// or before [`finish_loading`](Self::finish_loading) with [`for_light`](Self::for_light). So are those of a view with
    /// air, with [`for_air`](Self::for_air), and with a focus, with [`for_focus`](Self::for_focus).
    pub fn for_scene(&mut self, gpu: &Gpu, renderer: &Renderer, samples: u32) -> Result<()> {
        self.scenes(gpu, renderer, samples, Holds::default())
    }
    /// Whether an effect has a `shadow`. Then a view needs `guest_shadows` in its
    /// [`Environment`](agentengine_render::Environment) to show it, and the pipelines for it are made while loading if the
    /// effect was there before.
    pub fn casts(&self) -> bool {
        self.effects.values().flat_map(|baked| &baked.sources).any(BakedSource::casts)
    }
    /// The same for scenes that hold light. Load the views of the renderer first.
    pub fn for_light(&mut self, gpu: &Gpu, renderer: &Renderer, samples: u32) -> Result<()> {
        self.scenes(gpu, renderer, samples, Holds { light: true, ..Holds::default() })
    }
    /// The same for views with [`Air`](agentengine_render::Air), which hold light or do not.
    pub fn for_air(&mut self, gpu: &Gpu, renderer: &Renderer, samples: u32, light: bool) -> Result<()> {
        self.scenes(gpu, renderer, samples, Holds { light, air: true, ..Holds::default() })
    }
    /// The same for views with a [`Focus`](agentengine_render::Focus), after one of the others.
    pub fn for_focus(&mut self, gpu: &Gpu) -> Result<()> {
        self.pipelines.for_depth(gpu)
    }
    fn scenes(&mut self, gpu: &Gpu, renderer: &Renderer, samples: u32, holds: Holds) -> Result<()> {
        let holds = Holds { smoke: self.casts(), ..holds };
        self.pipelines.for_scene(gpu, renderer.guest_layouts(), samples, holds)?;
        if holds.smoke {
            self.pipelines.for_shadows(gpu)?;
        }
        if self.halves {
            self.pipelines.for_half(gpu, holds)?;
            renderer.prepare_halves(gpu, samples)?;
        }
        Ok(())
    }
    /// Draw large soft particles with half the pixels in both ways where many of them cover each other, as in thick
    /// smoke. That is a lot faster, and the picture is the same but for a few steps of brightness. It is off at first.
    /// Say it before [`for_scene`](Self::for_scene).
    pub fn set_halves(&mut self, on: bool) {
        self.halves = on;
    }
    /// Prepare the pipelines for a flat game.
    pub fn for_flat(&mut self, gpu: &Gpu, target: FlatTarget) -> Result<()> {
        self.pipelines.for_flat(gpu, target)
    }
    /// The same for [`draw_flat_lit`](Self::draw_flat_lit).
    pub fn for_flat_lit(&mut self, gpu: &Gpu) -> Result<()> {
        self.pipelines.for_flat_lit(gpu)
    }
    /// From now on a picture that needs another pipeline is a fault.
    pub fn finish_loading(&mut self) {
        self.pipelines.sealed = true;
    }

    /// Add an effect, or replace the one of this name. Emitters that run it go on with the new one, as if it had been
    /// this one all the time.
    pub fn add(&mut self, name: &str, effect: Effect) {
        let baked = Baked::new(name, effect, &self.models, &self.sheets);
        self.effects.insert(name.into(), baked);
        self.tables_changed = true;
        for run in self.runs.iter_mut().filter(|run| run.track.emitter.effect == name) {
            run.streams.drain(..).for_each(|stream| self.store.give(stream));
            run.done = None;
        }
    }
    /// Add an effect from the text of its TOML file, or replace it when the file has changed. With mistakes in it the
    /// old one stays, and all of them are returned.
    pub fn read(&mut self, name: &str, path: &str, text: &str) -> Result<(), Vec<Fault>> {
        let effect = crate::file::read(path, text)?;
        self.add(name, effect);
        Ok(())
    }
    pub fn effect(&self, name: &str) -> Option<&Effect> {
        self.effects.get(name).map(|baked| &baked.effect)
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.effects.keys().map(String::as_str)
    }
    /// A texture for effects, by the name that they use.
    pub fn add_texture(&mut self, gpu: &Gpu, name: &str, picture: &Picture) -> Result<()> {
        let sheet = picture.sheet.unwrap_or(Sheet { columns: 1, rows: 1, ..Sheet::default() });
        let levels = picture.levels(&sheet);
        let size = |p: &Picture| Extent3d { width: p.size[0], height: p.size[1], depth_or_array_layers: 1 };
        let texture = gpu.device.create_texture(&TextureDescriptor {
            label: Some(name),
            size: size(picture),
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (level, picture) in levels.iter().enumerate() {
            let place = TexelCopyTextureInfo { mip_level: level as u32, ..texture.as_image_copy() };
            let layout =
                TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(picture.size[0] * 4), rows_per_image: None };
            gpu.queue.write_texture(place, &picture.rgba, layout, size(picture));
        }
        gpu.check()?;
        let view = texture.create_view(&Default::default());
        let detail = Detail::of(&levels, &sheet);
        match self.textures.get(name) {
            Some(&i) => {
                (self.pictures[i], self.details[i]) = (view, detail);
                self.store.revision += 1;
            }
            None => {
                self.textures.insert(name.into(), self.pictures.len());
                self.pictures.push(view);
                self.details.push(detail);
            }
        }
        let old = self.sheets.insert(name.into(), picture.sheet);
        let changed = old.is_some_and(|old| old != picture.sheet);
        self.bake_again(|source| changed && source.texture == name);
        Ok(())
    }
    /// A mesh for effects, by the name that they use. Only its shape matters.
    pub fn add_mesh(&mut self, name: &str, mesh: &Mesh) -> Result<()> {
        self.models.add_mesh(name, mesh)?;
        self.tables_changed = true;
        self.bake_again(|used| {
            let drawn = matches!(&used.source.draw, Draw::Mesh { name: own } if own == name);
            drawn || matches!(&used.source.shape, Form::Mesh { name: own } if own == name)
        });
        Ok(())
    }
    /// Effects that waited for a texture or a mesh find it now, and those that use something that changed follow.
    fn bake_again(&mut self, uses: impl Fn(&BakedSource) -> bool) {
        let waiting: Vec<_> = self
            .effects
            .iter()
            .filter(|(_, b)| !b.faults.is_empty() || b.sources.iter().any(&uses))
            .map(|(n, _)| n.clone())
            .collect();
        for name in waiting {
            if let Some(effect) = self.effects.get(&name).map(|baked| baked.effect.clone()) {
                self.add(&name, effect);
            }
        }
    }

    /// See what the emitters of the world do. Call it after every step of the simulation, with its tick. It costs no
    /// work on the graphics card. Ticks can be left out: between two of them everything moves evenly.
    pub fn follow(&mut self, world: &World, tick: u64) {
        self.follow_emitters(&Emitters::of(world), tick);
    }
    /// The same with what [`Emitters`] has kept of a world.
    pub fn follow_emitters(&mut self, emitters: &Emitters, tick: u64) {
        let now = tick as i64;
        if self.now.is_some_and(|old| now < old) {
            self.clear();
        }
        self.now = Some(now);
        let index: BTreeMap<Entity, usize> =
            self.runs.iter().enumerate().filter(|(_, r)| !r.track.gone).map(|(i, r)| (r.track.entity, i)).collect();
        let mut seen = vec![false; self.runs.len()];
        for Emitting { entity, emitter, pose, flat } in &emitters.0 {
            let (entity, flat) = (*entity, *flat);
            if let Some(&i) = index.get(&entity)
                && self.runs[i].track.continues(emitter, flat)
            {
                self.runs[i].track.follow(emitter, *pose, now);
                seen[i] = true;
                continue;
            }
            let warm_up = self.effect(&emitter.effect).map_or(0., |e| e.warm_up);
            let track = Track::new(entity, emitter.clone(), warm_up, *pose, flat, now, self.tick);
            self.runs.push(Run { track, streams: Vec::new(), done: None, anchor: [0.; 3] });
        }
        for i in (0..seen.len()).filter(|i| !seen[*i]) {
            if !self.runs[i].track.gone {
                let ends = self.effect(&self.runs[i].track.emitter.effect).is_none_or(|e| !e.r#loop);
                self.runs[i].track.leave(now, ends);
            }
        }
    }
    /// Jump to a tick, forwards or backwards. The particles become those that playing until there would have given, if
    /// the emitters had always been where they are now.
    pub fn seek(&mut self, world: &World, tick: u64) {
        self.clear();
        self.follow(world, tick);
    }
    /// Forget all particles.
    pub fn clear(&mut self) {
        for run in self.runs.drain(..) {
            run.streams.into_iter().for_each(|stream| self.store.give(stream));
        }
        self.now = None;
    }
    /// Leave these emitters out of the next pictures of a scene. Their particles live on.
    pub fn hide(&mut self, emitters: BTreeSet<Entity>) {
        self.hidden = emitters;
    }
    /// Which moment the pictures show: 1 is the last tick, and 0 the one before.
    pub fn set_weight(&mut self, weight: f32) {
        self.weight = weight.clamp(0., 1.);
    }
    /// Places for particles that are in use now.
    pub fn places(&self) -> u32 {
        self.runs.iter().flat_map(|r| &r.streams).map(|s| s.blocks() * BLOCK).sum()
    }
    /// Measure the time of the simulation on the graphics card from now on, for [`simulation_ms`](Self::simulation_ms).
    pub fn time_simulation(&mut self, gpu: &Gpu, on: bool) -> Result<()> {
        self.simulation.time(gpu, on)
    }
    /// Milliseconds of the last [`update`](Self::update). It waits until they are known.
    pub fn simulation_ms(&mut self, gpu: &Gpu) -> Result<f64> {
        let mut sum = 0.;
        for frame in std::mem::take(&mut self.simulation.frames) {
            sum += frame.wait(gpu)?.map_or(0., |t| t.passes.iter().map(|p| p.1).sum());
        }
        Ok(sum)
    }

    /// Let the graphics card catch up with the last tick. Every picture does this first, so call it only to have the
    /// work done at another time.
    pub fn update(&mut self, gpu: &Gpu) -> Result<()> {
        let Some(now) = self.now else { return Ok(()) };
        // What is recorded shows the buffers as they are when it is submitted, and this goes to the card at once.
        let waits = self.stages.waits([&self.scene, &self.flat]);
        if std::mem::take(&mut self.tables_changed) {
            self.write_tables(gpu, waits)?;
        }
        let Self { runs, effects, store, simulation, tick, .. } = self;
        let (mut clear, mut behind, mut which) = (Vec::new(), Vec::new(), Vec::new());
        for (i, run) in runs.iter_mut().enumerate() {
            let baked = effects.get(&run.track.emitter.effect);
            let Some(from) = baked.and_then(|baked| run.arrange(baked, store, now, *tick, &mut clear)) else {
                run.streams.drain(..).for_each(|stream| store.give(stream));
                run.done = None;
                continue;
            };
            if from < now {
                let baked = baked.expect("it was arranged");
                let streams = run.streams.iter().zip(&baked.sources).map(|(s, b)| (s.kind, s.blocks(), b.generation));
                behind.push(Behind { from, streams: streams.collect() });
                which.push(i);
            }
        }
        let mut anchors: Vec<_> = which.iter().map(|&i| runs[i].anchor).collect();
        let seen_from = simulation.seen_from;
        let leave = waits && (store.changed() || !behind.is_empty() || !clear.is_empty());
        simulation.run(gpu, store, &behind, &clear, now, leave, |n, tick_now, steps| {
            let run = &runs[which[n]];
            if let Some(baked) = effects.get(&run.track.emitter.effect) {
                run.fill(baked, tick_now, &mut anchors[n], seen_from, steps);
            }
        })?;
        for (&i, anchor) in which.iter().zip(anchors) {
            (runs[i].anchor, runs[i].done) = (anchor, Some(now));
        }
        runs.retain(|run| !run.track.gone || !run.streams.is_empty());
        Ok(())
    }
    fn write_tables(&mut self, gpu: &Gpu, leave: bool) -> Result<()> {
        let mut rows = Vec::new();
        for source in self.effects.values_mut().flat_map(|baked| &mut baked.sources) {
            source.table = rows.len() as u32;
            rows.extend(source.table());
        }
        self.store.set_tables(gpu, &rows, &self.models.surfaces, leave)?;
        let corners = bytemuck::cast_slice(&self.models.corners);
        if self.corners.size() != corners.len() as u64 {
            self.corners = agentengine_gpu::initialized(gpu, "particle meshes", corners, BufferUsages::VERTEX)?;
        }
        Ok(())
    }

    /// What there is to draw, with a box around it in the world. `flat` leaves out what is not in a flat game and the
    /// other way round.
    pub(crate) fn items(&self, view: &Pose, origin: [f64; 3], flat: bool, parts: bool) -> Vec<(Item, Source)> {
        let Some(now) = self.now else { return Vec::new() };
        let mut order: Vec<_> = (0..self.runs.len()).filter(|&i| self.runs[i].track.flat == flat).collect();
        order.sort_by_key(|&i| (self.runs[i].track.entity, self.runs[i].track.begin));
        let mut items = Vec::new();
        for run in order.into_iter().map(|i| &self.runs[i]).filter(|r| !r.streams.is_empty()) {
            let Some(baked) = self.effects.get(&run.track.emitter.effect) else { continue };
            let round = |s: &BakedSource| self.textures.get(&s.texture).is_some_and(|i| self.details[*i].round);
            let walls = [Walls::All, Walls::Tight, Walls::Most];
            let walls = if self.halves && !flat { &walls[..] } else { &walls[..1] };
            let bounds = run.bounds(baked, now, self.tick, walls, &round);
            let pose = blend(&run.track.pose(now - 1), &run.track.pose(now), f64::from(self.weight));
            let step = run.track.step(now - 1);
            let mut own: Vec<_> = (0..baked.sources.len()).collect();
            own.sort_by_key(|&s| baked.sources[s].source.layer);
            for s in own {
                let (source, stream) = (&baked.sources[s], &run.streams[s]);
                let model = if source.source.local { pose.orthonormal() } else { at(run.anchor) };
                let place = view.mul(&model.relative(origin)).rows();
                let (min, max) = bounds[0][s];
                let mut show = Show {
                    place,
                    world: model.rows(),
                    back: ((1. - f64::from(self.weight)) * step) as f32,
                    step: step as f32,
                    kind: stream.kind,
                    ..Show::default()
                };
                let mut add = |part: u32, shape: Shape, vertices: u32, first_vertex: u32| {
                    let blend = source.source.blend;
                    let sorts = matches!(blend, Blend::Alpha | Blend::Premultiplied);
                    (show.part, show.vertices, show.first_vertex) = (part, vertices, first_vertex);
                    if sorts {
                        // Along the way that the camera looks, or by age in a flat game.
                        let middle = view.apply(less(std::array::from_fn(|i| (min[i] + max[i]) * 0.5), origin));
                        let half: f64 = (0..3).map(|i| (view.axes[i][2] * (max[i] - min[i]) * 0.5).abs()).sum();
                        let near = (-middle[2] - half).max(0.);
                        let far = (-middle[2] + half).max(near + 1e-3);
                        let (near, range) =
                            if flat { (0., f64::from(source.source.lifetime.high)) } else { (near, far - near) };
                        (show.nearest, show.per_metre) = (near as f32, (1. / range) as f32);
                    }
                    let soft = source.source.soft > 0. && blend != Blend::Solid && !flat;
                    let item = Item {
                        show,
                        table: source.table,
                        blocks: stream.blocks(),
                        sorted: sorts,
                        shape,
                        soft,
                        solid: blend == Blend::Solid,
                        texture: self.textures.get(&source.texture).copied().unwrap_or(0),
                        repeat: part == RIBBON,
                    };
                    let depth = source.source.collide.as_ref().is_some_and(|c| c.depth);
                    let lit = source.source.lit;
                    let layer = source.source.layer;
                    let (entity, over) = (run.track.entity, run.track.emitter.layer);
                    // Where its size is not known, as in a tail, it is sharp.
                    let known = shape == Shape::Quad && !matches!(source.source.draw, Draw::Ribbon { .. });
                    let (count, size) = run.shown(baked, s, now);
                    let size = if known && soft { size } else { 0. };
                    let source = Source {
                        model: model.relative(origin),
                        casts: source.casts() && count > 0.,
                        capacity: stream.capacity,
                        sides: if source.model.as_ref().is_some_and(|m| m.closed) { 0.5 } else { 1. },
                        entity,
                        over,
                        min,
                        max,
                        depth,
                        lit,
                        layer,
                        index: s,
                        count,
                        size,
                        closer: [1, 2].map(|i| bounds.get(i).map_or((min, max), |all| all[s])),
                    };
                    items.push((item, source));
                };
                let kind = &self.store.list[stream.kind as usize];
                // For a report one item for each emitter is enough, whatever it draws.
                if source.source.trail.is_some() && parts {
                    add(TRAIL, Shape::Trail, 2 * (kind.point_count + 1), 0);
                }
                match (&source.source.draw, &source.model) {
                    (Draw::Nothing, _) if parts => {}
                    (Draw::Mesh { .. }, Some(m)) => {
                        add(kind.draw, Shape::Mesh, m.vertices.end - m.vertices.start, m.vertices.start);
                    }
                    _ => add(kind.draw, Shape::Quad, 4, 0),
                }
            }
        }
        items
    }

    fn draw_item(&self, drawn: &Option<Drawn>, target: Option<&str>, pass: &mut RenderPass<'_>, index: usize) {
        let Some(Drawn { stage, target: usual, .. }) = drawn else { return };
        let Some(item) = stage.items.get(index) else { return };
        let look = Look { shape: item.shape, soft: item.soft, solid: item.solid };
        let (name, samples) = target.map_or((usual.0.as_str(), usual.1), |name| (name, 1));
        let Some(pipeline) = self.pipelines.get(look, name, samples) else { return };
        pass.set_pipeline(pipeline);
        if item.shape == Shape::Mesh {
            pass.set_vertex_buffer(0, self.corners.slice(..));
        }
        stage.draw(pass, index);
    }

    /// Before the pass of a flat game: decide what there is to draw. The pass can draw each item where its own order
    /// wants it. Entities with a `transform2` take part, others do not.
    pub fn prepare_flat(
        &mut self,
        gpu: &Gpu,
        graph: &mut Graph,
        eye: &FlatEye,
        target: FlatTarget,
    ) -> Result<Vec<FlatItem>> {
        self.update(gpu)?;
        let name = flat_name(&target);
        if !self.pipelines.has(&name, target.samples) {
            if self.pipelines.sealed {
                return Err(Pipelines::missing("this flat target", "`Particles::for_flat` with it"));
            }
            self.pipelines.for_flat(gpu, target)?;
        }
        let angle = f64::from(eye.degrees).to_radians();
        let (sin, cos) = (agentengine_core::real::sin(angle), agentengine_core::real::cos(angle));
        let camera = Pose {
            axes: [[cos, sin, 0.], [-sin, cos, 0.], [0., 0., 1.]],
            origin: [f64::from(eye.center.x), f64::from(eye.center.y), 0.],
        };
        let half = [
            f64::from(eye.height) * 0.5 * f64::from(eye.size[0]) / f64::from(eye.size[1].max(1)),
            f64::from(eye.height) * 0.5,
        ];
        // Everything lies at depth 0.5 of the picture.
        let [w, h] = half.map(|v| (1. / v.max(1e-9)) as f32);
        let clip = [[w, 0., 0., 0.], [0., h, 0., 0.], [0., 0., 0., 0.], [0., 0., 0.5, 1.]];
        let view = camera.inverse();
        let sides = [[1., 0.], [-1., 0.], [0., 1.], [0., -1.]]
            .map(|[x, y]: [f32; 2]| [x, y, 0., (half[0] as f32) * x.abs() + (half[1] as f32) * y.abs()]);
        let eye = Eye { view: matrix(&view), clip, sides, size: eye.size.map(|v| v as f32), plane: 1, nearest: -1e30 };
        let seen = |s: &Source| {
            let middle = view.apply(std::array::from_fn(|i| if i < 2 { (s.min[i] + s.max[i]) * 0.5 } else { 0. }));
            (0..2).all(|i| {
                let reach: f64 = (0..2).map(|c| (view.axes[c][i] * (s.max[c] - s.min[c]) * 0.5).abs()).sum();
                middle[i].abs() <= half[i] + reach
            })
        };
        let items: Vec<_> = self.items(&view, [0.; 3], true, true).into_iter().filter(|(_, s)| seen(s)).collect();
        let list = items.iter().map(|(_, s)| FlatItem {
            entity: s.entity,
            layer: s.layer,
            over: s.over,
            min: Vec2::new(s.min[0] as f32, s.min[1] as f32),
            max: Vec2::new(s.max[0] as f32, s.max[1] as f32),
        });
        let list = list.collect();
        self.eye = Some(View { eye, camera, origin: [0.; 3], size: [eye.size[0] as u32, eye.size[1] as u32] });
        let items = items.into_iter().map(|i| i.0).collect();
        let old = self.flat.take().map(|drawn| drawn.stage);
        let stage = self.stages.prepare(gpu, graph, &self.store, &self.pictures, &eye, items, Vec::new(), old)?;
        self.flat = Some(Drawn { stage, target: (name, target.samples), holds: Holds::default() });
        Ok(list)
    }
    /// Draw one item of [`prepare_flat`](Self::prepare_flat). It uses bind group 1 and vertex buffer 0.
    pub fn draw_flat(&self, pass: &mut RenderPass<'_>, item: usize) {
        self.draw_item(&self.flat, None, pass, item);
    }
    /// The same between the layers of a flat world with lamps, where a pass has three targets: colours that get light,
    /// surfaces, and what glows by itself, all of `Rgba8Unorm`. Particles glow. Call
    /// [`for_flat_lit`](Self::for_flat_lit) before.
    pub fn draw_flat_lit(&self, pass: &mut RenderPass<'_>, item: usize) {
        self.draw_item(&self.flat, Some(FLAT_LIT), pass, item);
    }

    /// What is wrong with the effects in use, for a log: names that do not exist, with the closest one that does.
    pub fn problems(&self) -> Vec<Fault> {
        let mut faults: Vec<Fault> = Vec::new();
        for run in self.runs.iter().filter(|run| !run.track.gone) {
            let name = &run.track.emitter.effect;
            match self.effects.get(name) {
                Some(baked) => faults.extend(baked.faults.iter().cloned()),
                None => {
                    let fix = closest(name, self.names());
                    faults.push(Fault::new(format!("there is no effect `{name}`")).fix(fix));
                }
            }
        }
        let mut said = std::collections::BTreeSet::new();
        faults.retain(|fault| said.insert(fault.to_string()));
        faults
    }
}

/// Where an item comes from, and the box around it in the world.
pub(crate) struct Source {
    /// From the simulation to the picture, before the camera.
    pub model: Pose,
    pub casts: bool,
    pub capacity: u32,
    /// How much of the light one of its sides takes, if it is a mesh.
    pub sides: f32,
    pub entity: Entity,
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub depth: bool,
    pub lit: bool,
    pub layer: i32,
    pub over: Option<i32>,
    pub index: usize,
    /// About how many particles there are, and how large they are on average, or 0 where that is not known.
    pub count: f64,
    pub size: f64,
    /// Smaller boxes around all of it and around nearly all of it.
    pub closer: [Corners; 2],
}
fn matrix(pose: &Pose) -> [[f32; 4]; 4] {
    pose.matrix().map(|c| c.map(|v| v as f32))
}

impl Run {
    fn total(&self, baked: &Baked, tick: i64) -> u64 {
        let moment = self.track.moment(tick);
        baked.sources.iter().filter(|s| s.parent.is_none()).map(|s| s.timing.total(&moment)).sum()
    }
    /// The oldest tick that a living particle can come from.
    pub fn oldest(&self, baked: &Baked, now: i64) -> i64 {
        // The shader adds up the ages of particles in single precision, and every step can round them down.
        let step = self.track.step(now).max(1e-5);
        let late = (baked.memory / step * f64::from(f32::EPSILON)).min(1.) * baked.memory;
        self.track.when(self.track.time(now) - baked.memory - late, now).saturating_sub(2).max(self.track.begin)
    }
    /// Find places for its particles. The result is the tick from which they have to be simulated, or nothing if none
    /// of them lives.
    fn arrange(
        &mut self,
        baked: &Baked,
        store: &mut Store,
        now: i64,
        tick: f64,
        clear: &mut Vec<Range<u32>>,
    ) -> Option<i64> {
        let oldest = self.oldest(baked, now);
        let before = self.total(baked, oldest);
        if now <= self.track.begin || self.total(baked, now) == before {
            return None;
        }
        self.track.forget_before(oldest);
        let places = self.track.places(oldest, now);
        // Whoever moves much gets more places than it needs now, so that they last for a while.
        let speed = if places.fastest > 8. { places.fastest * 1.5 } else { 10. };
        let bursts = &self.track.emitter.bursts;
        let extra: u64 = bursts.iter().filter(|b| b.tick as i64 >= oldest - 1).map(|b| u64::from(b.count)).sum();
        let step = self.track.step(now).max(self.track.step(now - 1)).max(tick * 1e-3);
        let mut needs: Vec<(u32, u32)> = Vec::with_capacity(baked.sources.len());
        for source in &baked.sources {
            let parent = source.parent.map(|p| needs[p].0);
            needs.push(source.capacity(step, speed, extra, parent));
        }
        let tail = |s: &BakedSource| s.tail(tick * f64::from(self.track.emitter.speed.max(0.01)));
        let fits = self.streams.len() == needs.len()
            && self.streams.iter().zip(&needs).all(|(s, (capacity, laps))| s.capacity >= *capacity && s.laps >= *laps)
            && self
                .streams
                .iter()
                .zip(&baked.sources)
                .all(|(s, b)| s.points.end - s.points.start >= tail(b).0 * (s.places.end - s.places.start));
        if !fits {
            self.streams.drain(..).for_each(|stream| store.give(stream));
            self.done = None;
            self.streams =
                needs.iter().zip(&baked.sources).map(|((c, laps), b)| store.take(*c, *laps, tail(b).0)).collect();
        }
        let from = match self.done {
            Some(done) if (oldest..=now).contains(&done) => done,
            _ => {
                clear.extend(self.streams.iter().map(|s| s.places.clone()));
                // Nothing happens before the first birth.
                let (mut low, mut high) = (oldest, now - 1);
                while low < high {
                    let middle = low + (high - low) / 2;
                    if self.total(baked, middle + 1) > before { high = middle } else { low = middle + 1 }
                }
                self.anchor = snap(self.track.pose(low).origin);
                low
            }
        };
        self.write_kinds(baked, store, now, &tail);
        Some(from)
    }
    fn write_kinds(&self, baked: &Baked, store: &mut Store, now: i64, tail: &dyn Fn(&BakedSource) -> (u32, f32)) {
        let emitter = &self.track.emitter;
        let flat = self.track.flat || baked.effect.flat;
        let scale = scale_of(&self.track.pose(now), self.track.flat) as f32;
        for (stream, source) in self.streams.iter().zip(&baked.sources) {
            let mut kind = source.kind(scale, emitter.tint.to_array(), emitter.seed, flat);
            (kind.start, kind.capacity, kind.laps) = (stream.places.start, stream.capacity, stream.laps);
            if let Some(parent) = source.parent.map(|p| &self.streams[p]) {
                (kind.parent, kind.parent_capacity) = (parent.places.start, parent.capacity);
                kind.each = source.each();
            }
            if source.source.trail.is_some() {
                (kind.point_count, kind.interval) = tail(source);
                kind.points = stream.points.start;
            }
            store.set(stream, kind);
        }
    }

    /// Everything that the shader needs to know about one step, from this tick to the next one.
    fn fill(&self, baked: &Baked, now: i64, anchor: &mut [f64; 3], seen_from: Option<[f64; 3]>, steps: &mut [Step]) {
        let track = &self.track;
        let (from, to) = (track.pose(now), track.pose(now + 1));
        let mut shift = [0.; 3];
        if (0..3).any(|i| (to.origin[i] - anchor[i]).abs() > 2048.) {
            let next = snap(to.origin);
            shift = less(*anchor, next);
            *anchor = next;
        }
        let dt = track.step(now);
        let (before, after): (Moment, Moment) = (track.moment(now), track.moment(now + 1));
        let time = track.time(now);
        let scale = scale_of(&to, track.flat);
        let body = to.orthonormal();
        let into = body.inverse();
        for (stream, source) in self.streams.iter().zip(&baked.sources) {
            let s = &source.source;
            let step = &mut steps[stream.kind as usize];
            let births = source.timing.between(&before, &after).fit(stream.capacity);
            // A step without any time in it changes nothing.
            step.runs = u32::from(dt > 0. || (births.count() > 0 && source.parent.is_none()));
            step.dt = dt as f32;
            if source.parent.is_none() {
                step.first = births.first as u32;
                step.first_slot = (births.first % u64::from(stream.capacity)) as u32;
                step.lap = (births.first / u64::from(stream.capacity)) as u32;
                (step.by_time, step.time_begin, step.time_step) =
                    (births.by_time.count, births.by_time.begin, births.by_time.every);
                (step.by_metre, step.metre_begin, step.metre_step) =
                    (births.by_metre.count, births.by_metre.begin, births.by_metre.every);
                (step.burst, step.burst_at) = (births.burst, births.burst_at);
            }
            // The space of the simulation: the world, or the entity without its scale.
            let (a, b) = if s.local {
                let own = from.orthonormal().inverse().mul(&from);
                (own, into.mul(&to))
            } else {
                (from.relative(*anchor), to.relative(*anchor))
            };
            (step.from, step.to) = (a.rows(), b.rows());
            let turned = |v: [f64; 3]| if s.local { into.turn(v) } else { v };
            step.down = four(turned([0., -1., 0.]), 0.);
            step.wind = four(turned(s.wind.to_array().map(f64::from)), 0.);
            if !s.local {
                step.shift = four(shift, 0.);
            }
            if let Some(t) = &s.turbulence {
                // The pattern repeats after 1024 cells, so large numbers can be left out.
                let cell = 1. / (f64::from(t.size) * scale).max(1e-4);
                let seed = f64::from((track.emitter.seed ^ source.seed) % 1021);
                let home = if s.local { [0.; 3] } else { *anchor };
                let offset = home.map(|v| (v * cell + seed).rem_euclid(1024.));
                step.noise = four(offset, (time * f64::from(t.change) + seed).rem_euclid(1024.));
            }
            if let Some(c) = &s.collide {
                let home = if s.local { to.origin } else { *anchor };
                let floor = track.emitter.floor.map(|height| ([0., 1., 0.], [0., f64::from(height), 0.]));
                let own = c.planes.iter().map(|p| {
                    let point = p.point.to_array().map(|v| f64::from(v) * scale);
                    let normal = p.normal.normalized().to_array().map(f64::from);
                    (normal, std::array::from_fn(|i| point[i] + to.origin[i]))
                });
                let planes: Vec<([f64; 3], [f64; 3])> =
                    floor.map_or_else(|| own.take(4).collect(), |floor| vec![floor]);
                for (row, (normal, point)) in step.planes.iter_mut().zip(&planes) {
                    let d: f64 = (0..3).map(|i| normal[i] * (point[i] - home[i])).sum();
                    *row = four(turned(*normal), d);
                }
                step.planes_used = planes.len() as u32;
                if let Some(origin) = seen_from.filter(|_| c.depth) {
                    let model = if s.local { body } else { at(*anchor) };
                    step.seen = model.relative(origin).rows();
                }
            }
            if let Draw::Ribbon { .. } = s.draw {
                // Along the way of the emitter, and along the stream that leaves it.
                let stream = f64::from(s.speed.low + s.speed.high) * 0.5 * scale;
                step.along = (before.distance + stream * time) as f32;
                step.along_step = (after.distance - before.distance + stream * dt) as f32;
            }
        }
    }

    /// About how many particles of an emitter are alive, and the side of a square as large as their average. Without a
    /// living one the number is 0.
    fn shown(&self, baked: &Baked, index: usize, now: i64) -> (f64, f64) {
        let source = &baked.sources[index];
        let middle = |a: &Amount| f64::from(a.low + a.high) * 0.5;
        // One that comes after others has as many for each of them as it gives.
        let (mut root, mut each) = (source, 1.);
        let own = middle(&source.source.lifetime);
        let (mut since, mut longest) = (own, f64::from(source.source.lifetime.high) + source.linger);
        while let Some(parent) = root.parent {
            each *= f64::from(root.each()) * root.source.after.as_ref().map_or(1., |a| f64::from(a.chance));
            root = &baked.sources[parent];
            since += middle(&root.source.lifetime);
            longest += f64::from(root.source.lifetime.high) + root.linger;
        }
        let born = |since: f64| {
            let from = self.track.when(self.track.time(now) - since * 1.001, now) - 2;
            root.timing.total(&self.track.moment(now)) - root.timing.total(&self.track.moment(from))
        };
        if born(longest) == 0 {
            return (0., 0.);
        }
        let count = (born(since) as f64 * each * own / since.max(1e-9)).max(1.);
        let life = &source.source.size.over_life;
        let share: f64 = (0..8).map(|i| f64::from(life.at((i as f32 + 0.5) / 8.)).powi(2)).sum::<f64>() / 8.;
        let size = middle(&source.source.size) * scale_of(&self.track.pose(now), self.track.flat);
        (count, size * (share * f64::from(source.source.aspect)).sqrt())
    }

    /// Boxes in the world around everything that each emitter of the effect can show now, once for each kind of walls.
    pub fn bounds(
        &self,
        baked: &Baked,
        now: i64,
        tick: f64,
        walls: &[Walls],
        round: &dyn Fn(&BakedSource) -> bool,
    ) -> Vec<Vec<Corners>> {
        let oldest = self.oldest(baked, now);
        let places = self.track.places(oldest - 1, now);
        let last = self.track.places(now - 1, now);
        let pose = self.track.pose(now);
        let around = Surroundings {
            axes: pose.axes,
            scale: scale_of(&pose, self.track.flat),
            speed: places.fastest,
            turned: places.turned,
            tick,
        };
        let corners = |(reach, source): (&Reach, &BakedSource)| {
            // What moves with the entity is only around the place where that is now.
            let own: &Places = if source.source.local { &last } else { &places };
            let mut min: [f64; 3] = std::array::from_fn(|i| own.low[i] + reach.low[i] - reach.around);
            let mut max: [f64; 3] = std::array::from_fn(|i| own.high[i] + reach.high[i] + reach.around);
            if let (Some(height), Some(_)) = (self.track.emitter.floor, &source.source.collide) {
                // The ground may be where they appear, and then it lifts them.
                let height = f64::from(height);
                min[1] = min[1].min(height - reach.around);
                max[1] = max[1].max(height + reach.around);
            }
            (min, max)
        };
        let all = walls.iter().map(|&walls| {
            let mut reaches: Vec<Reach> = Vec::with_capacity(baked.sources.len());
            for source in &baked.sources {
                let parent = source.parent.map(|p| reaches[p]);
                reaches.push(source.reach(&around, parent.as_ref(), walls, round(source)));
            }
            reaches.iter().zip(&baked.sources).map(corners).collect()
        });
        all.collect()
    }
}

impl Guest for Particles {
    fn prepare(&mut self, gpu: &Gpu, graph: &mut Graph, sight: &Sight) -> Result<Offers> {
        self.update(gpu)?;
        let holds = Holds { light: sight.light, air: sight.air, smoke: self.casts() };
        let name = holds.name(sight.format);
        if !self.pipelines.has(&name, sight.samples) {
            let layouts = self.pipelines.layouts().filter(|_| !self.pipelines.sealed);
            let Some(layouts) = layouts else {
                let more = [(holds.light, " and a tone"), (holds.air, " and air")]
                    .map(|(is, name)| if is { name } else { "" });
                let call = match holds {
                    Holds { air: true, .. } => "for_air",
                    Holds { light: true, .. } => "for_light",
                    _ => "for_scene",
                };
                return Err(Pipelines::missing(
                    &format!("{} samples{}", sight.samples, more.concat()),
                    &format!("`Particles::{call}` with this number of samples, after the effects were added"),
                ));
            };
            self.pipelines.for_scene(gpu, layouts, sight.samples, holds)?;
        }
        if self.halves && sight.halves && holds != Holds::default() && !self.pipelines.sealed {
            self.pipelines.for_half(gpu, holds)?;
        }
        if sight.focus {
            if self.pipelines.sealed && !self.pipelines.has(DEPTH, 1) {
                return Err(Pipelines::missing("a focus", "`Particles::for_focus` after `for_scene`"));
            }
            self.pipelines.for_depth(gpu)?;
        }
        let view = sight.camera.inverse();
        let c = sight.clip;
        // The sides of the picture through the camera, or beside it in a parallel projection.
        let parallel = c[2][3] == 0.;
        let side = |axis: usize, sign: f32| {
            let (mut plane, scale) = ([0.; 4], c[axis][axis]);
            if parallel {
                plane[axis] = sign;
                plane[3] = (1. + sign * c[3][axis]) / scale;
            } else {
                let back = sign * c[2][axis] - 1.;
                let long = (scale * scale + back * back).sqrt();
                (plane[axis], plane[2]) = (sign * scale / long, back / long);
            }
            plane
        };
        let eye = Eye {
            view: matrix(&view),
            clip: c,
            sides: [side(0, 1.), side(0, -1.), side(1, 1.), side(1, -1.)],
            size: sight.size.map(|v| v as f32),
            plane: 0,
            nearest: sight.near as f32,
        };
        let (mut items, mut offers, mut distances) = (Vec::new(), Offers::default(), BTreeMap::new());
        let halves = self.halves && sight.halves && self.pipelines.has(&holds.half_name(), 1);
        let mut all = self.items(&view, sight.origin, false, true);
        all.retain(|(_, source)| !self.hidden.contains(&source.entity));
        for (_, source) in &all {
            // All emitters of an entity are equally far away, so that their layers decide.
            let (min, max) = distances.entry(source.entity).or_insert((source.min, source.max));
            for i in 0..3 {
                (min[i], max[i]) = (min[i].min(source.min[i]), max[i].max(source.max[i]));
            }
        }
        let casts = shadows(&all, sight);
        if !casts.is_empty() && !self.pipelines.has(SHADOW, 1) {
            if self.pipelines.sealed {
                return Err(Pipelines::missing("shadows", "`Particles::for_scene` after the effects were added"));
            }
            self.pipelines.for_shadows(gpu)?;
        }
        for (mut item, source) in all {
            offers.keeps_depth |= source.depth;
            let [min, max] = [source.min, source.max].map(|p| less(p, sight.origin));
            if !sight.sees(min, max) {
                continue;
            }
            if source.lit {
                item.show.lamps = sight.lamps(min, max);
            }
            offers.solid |= item.solid;
            let (low, high) = distances[&source.entity];
            let mut half = 0.;
            if halves && source.size > 0. {
                let middle = view.apply(std::array::from_fn(|i| (min[i] + max[i]) * 0.5));
                let away = if parallel { 1. } else { (-middle[2]).max(sight.near) };
                let pixels = source.size * f64::from(c[1][1]) * f64::from(sight.size[1]) * 0.5 / away;
                if pixels >= f64::from(self.details[item.texture].enough) {
                    half = source.count * pixels * pixels / (f64::from(sight.size[0]) * f64::from(sight.size[1]));
                }
            }
            // Solid ones are there already.
            let nothing = item.solid || source.count == 0.;
            let area = |(min, max): Corners| match nothing {
                true => Area::NONE,
                false => sight.area(less(min, sight.origin), less(max, sight.origin)),
            };
            let [area, body] = source.closer.map(|walls| halves.then(|| area(walls)));
            offers.list.push(Offer {
                priority: 0,
                distance: sight.distance(less(low, sight.origin), less(high, sight.origin)),
                reads_scene: item.soft,
                area,
                body,
                half: half as f32,
            });
            items.push(item);
        }
        let old = self.scene.take().map(|drawn| drawn.stage);
        let stage = self.stages.prepare(gpu, graph, &self.store, &self.pictures, &eye, items, casts, old)?;
        self.scene = Some(Drawn { stage, target: (name, sight.samples), holds });
        self.eye = Some(View { eye, camera: sight.camera, origin: sight.origin, size: sight.size });
        if offers.keeps_depth {
            let seen = Seen { view: eye.view, clip: eye.clip, size: eye.size, exists: 1, pad: 0 };
            self.simulation.see(gpu, sight.depth, &seen, sight.origin);
        }
        Ok(offers)
    }
    fn solid(&self, pass: &mut RenderPass<'_>) {
        let items = self.scene.iter().flat_map(|drawn| &drawn.stage.items);
        for (i, _) in items.enumerate().filter(|(_, item)| item.solid) {
            self.draw_item(&self.scene, None, pass, i);
        }
    }
    fn draw(&self, pass: &mut RenderPass<'_>, offer: usize) {
        // Solid ones are there already.
        if self.scene.as_ref().is_some_and(|d| d.stage.items.get(offer).is_some_and(|item| !item.solid)) {
            self.draw_item(&self.scene, None, pass, offer);
        }
    }
    fn draw_half(&self, pass: &mut RenderPass<'_>, offer: usize) {
        let holds = self.scene.as_ref().map_or_else(Holds::default, |drawn| drawn.holds);
        self.draw_item(&self.scene, Some(&holds.half_name()), pass, offer);
    }
    fn casters(&mut self, gpu: &Gpu) -> Result<Vec<Corners>> {
        // Where they are depends on the tick that they have reached.
        self.update(gpu)?;
        let Some(now) = self.now else { return Ok(Vec::new()) };
        let mut boxes = Vec::new();
        for run in self.runs.iter().filter(|run| !run.track.flat && !run.streams.is_empty()) {
            let baked = self.effects.get(&run.track.emitter.effect);
            let Some(baked) = baked.filter(|baked| baked.sources.iter().any(BakedSource::casts)) else { continue };
            if self.hidden.contains(&run.track.entity) {
                continue;
            }
            let bounds = run.bounds(baked, now, self.tick, &[Walls::All], &|_| false);
            for (i, source) in baked.sources.iter().enumerate() {
                if source.casts() && run.shown(baked, i, now).0 > 0. {
                    boxes.push(bounds[0][i]);
                }
            }
        }
        Ok(boxes)
    }
    fn cast(&self, pass: &mut RenderPass<'_>, light: usize) {
        let Some(Drawn { stage, .. }) = &self.scene else { return };
        for (i, cast) in stage.casts.iter().enumerate().filter(|(_, cast)| cast.light == light) {
            let look = Look { shape: cast.item.shape, soft: false, solid: false };
            let Some(pipeline) = self.pipelines.get(look, SHADOW, 1) else { continue };
            pass.set_pipeline(pipeline);
            if look.shape == Shape::Mesh {
                pass.set_vertex_buffer(0, self.corners.slice(..));
            }
            stage.cast(pass, i);
        }
    }
    fn draw_depth(&self, pass: &mut RenderPass<'_>, offer: usize) {
        self.draw_item(&self.scene, Some(DEPTH), pass, offer);
    }
}

/// What casts a shadow before which light of the picture, with the numbers that `cast.wgsl` reads.
fn shadows(all: &[(Item, Source)], sight: &Sight) -> Vec<Cast> {
    let mut casts = Vec::new();
    for (light, view) in sight.lights.iter().enumerate() {
        let into = view.camera.inverse();
        let axis = |i: usize| into.axes[i];
        let eye = into.apply(sight.camera.origin);
        for (item, source) in all.iter().filter(|(_, source)| source.casts) {
            if !view.sees(less(source.min, sight.origin), less(source.max, sight.origin)) {
                continue;
            }
            let mut item = item.clone();
            item.show.place = into.mul(&source.model).rows();
            item.show.more = [
                four(axis(0), 1. / view.half[0]),
                four(axis(1), 1. / view.half[1]),
                four(axis(2), f64::from(source.sides)),
                [view.zero, view.per_metre, view.texel, view.near].map(|v| v as f32),
                four(eye, f64::from(u8::from(view.parallel))),
                [0.; 4],
            ];
            casts.push(Cast { item, light, capacity: source.capacity });
        }
    }
    casts
}
