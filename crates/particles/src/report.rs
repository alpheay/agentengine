//! Numbers about each emitter for whoever cannot see the picture, and why it may show nothing.
use crate::layout::{Eye, Job, Show};
use crate::particles::Particles;
use crate::simulate::{compute, entry, module, storage, uniform};
use crate::store::buffer;
use agentengine_core::{Aabb, Result, Vec3};
use agentengine_gpu::{Gpu, wgpu::*};
use agentengine_reflect::closest;
use agentengine_world::Entity;
use bytemuck::{Pod, Zeroable};

/// What one emitter of an effect does at an entity.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub entity: Entity,
    pub effect: String,
    /// The name of the emitter in its effect.
    pub emitter: String,
    pub alive: u32,
    /// Since it began. Of an emitter that comes `after` another one only the last ones are known.
    pub spawned: u64,
    /// Of those that were born within the longest `lifetime`: how many are dead of age, and how many because they
    /// touched or were swallowed by something.
    pub aged: u32,
    pub killed: u32,
    /// Particles that it has a place for.
    pub places: u32,
    /// Around the middles of the living particles.
    pub bounds: Option<Aabb>,
    /// The space that was reserved for it to decide whether the camera sees it.
    pub reach: Aabb,
    /// Living particles in the last picture, the part of the picture that they cover, and how many of them lie over
    /// each other there on average. The last two are estimates.
    pub in_picture: u32,
    pub coverage: f32,
    pub overdraw: f32,
    /// Why nothing of it can be seen, or less than it should, and what to do.
    pub warning: Option<String>,
}

impl std::fmt::Display for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}.{}: {} alive of {} places, {} spawned",
            self.effect, self.emitter, self.alive, self.places, self.spawned
        )?;
        write!(f, ", {} in the picture, {:.1}% covered", self.in_picture, self.coverage * 100.)?;
        write!(f, " {:.1} times", self.overdraw)?;
        self.warning.iter().try_for_each(|warning| write!(f, ". Warning: {warning}"))
    }
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Row {
    low: [f32; 3],
    alive: u32,
    high: [f32; 3],
    aged: u32,
    killed: u32,
    seen: u32,
    pad: [u32; 2],
}
const CELLS: usize = 64 * 36;

pub(crate) struct Measure {
    pipeline: ComputePipeline,
    layout: BindGroupLayout,
}
impl Measure {
    pub fn new(gpu: &Gpu) -> Result<Self> {
        let at = ShaderStages::COMPUTE;
        let mut entries: Vec<_> = (0..5).map(|i| entry(i, at, storage(true))).collect();
        entries.extend((5..7).map(|i| entry(i, at, storage(false))));
        entries.push(entry(7, at, uniform::<Eye>(false)));
        entries.push(entry(8, at, uniform::<Job>(false)));
        let layout = gpu
            .device
            .create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("particle report"), entries: &entries });
        let module = module(gpu, "measure.wgsl", &["measure.wgsl"])?;
        Ok(Self { pipeline: compute(gpu, &module, &layout, "measure"), layout })
    }
}

impl Particles {
    /// Count the particles of every emitter, as the last picture saw them. This waits for the graphics card, so it is
    /// for a question of somebody and not for every frame.
    pub fn report(&mut self, gpu: &Gpu) -> Result<Vec<Report>> {
        self.update(gpu)?;
        let mut reports = Vec::new();
        let Some(now) = self.now else { return Ok(reports) };
        let view = self.eye.clone();
        let flat = view.as_ref().is_some_and(|v| v.eye.plane != 0);
        let (camera, origin) = view.as_ref().map_or((Default::default(), [0.; 3]), |v| (v.camera, v.origin));
        let mut items = self.items(&agentengine_render::Pose::inverse(&camera), origin, flat, false);
        let hidden = self.items(&agentengine_render::Pose::inverse(&camera), origin, !flat, false);
        let shown = items.len();
        items.extend(hidden);
        let mut blocks: Vec<[u32; 2]> = Vec::new();
        for (i, (item, _)) in items.iter_mut().enumerate() {
            item.show.index = i as u32;
            item.show.counts = blocks.len() as u32;
            blocks.extend((0..item.blocks).map(|block| [i as u32, block]));
        }
        let shows: Vec<Show> = items.iter().map(|(item, _)| item.show).collect();
        // Without a picture nothing is in it. A camera that sees nothing has a size of 0.
        let eye = view.as_ref().map_or_else(Eye::default, |v| v.eye);
        let (rows, cells) = self.count(gpu, &shows, &blocks, &eye)?;
        for (i, (item, source)) in items.iter().enumerate() {
            let first = item.show.counts as usize;
            let own = &rows[first..first + item.blocks as usize];
            let sum = |of: fn(&Row) -> u32| own.iter().map(of).sum::<u32>();
            let alive = sum(|r| r.alive);
            let bounds = (alive > 0).then(|| {
                let low = own.iter().fold([f32::MAX; 3], |a, r| std::array::from_fn(|i| a[i].min(r.low[i])));
                let high = own.iter().fold([f32::MIN; 3], |a, r| std::array::from_fn(|i| a[i].max(r.high[i])));
                aabb(low, high)
            });
            let layers = cells[i * CELLS..(i + 1) * CELLS].iter().map(|c| f64::from(*c) / 1024.);
            // Particles lie at random over each other within a cell.
            let covered: f64 = layers.clone().map(|n| 1. - agentengine_core::real::exp(-n)).sum();
            let all: f64 = layers.sum();
            let seen = i < shown && view.is_some();
            let run = self.runs.iter().find(|r| r.streams.iter().any(|s| s.kind == item.show.kind));
            let Some(run) = run else { continue };
            let Some(baked) = self.effects.get(&run.track.emitter.effect) else { continue };
            let part = &baked.sources[source.index];
            let (aged, killed) = (sum(|r| r.aged), sum(|r| r.killed));
            let mut report = Report {
                entity: source.entity,
                effect: run.track.emitter.effect.clone(),
                emitter: part.name.clone(),
                alive,
                spawned: match part.parent {
                    None => part.timing.total(&run.track.moment(now)),
                    Some(_) => u64::from(alive + aged + killed),
                },
                aged,
                killed,
                places: run.streams[source.index].capacity,
                bounds,
                reach: aabb(source.min.map(|v| v as f32), source.max.map(|v| v as f32)),
                in_picture: if seen { sum(|r| r.seen) } else { 0 },
                coverage: if seen { (covered / CELLS as f64) as f32 } else { 0. },
                overdraw: if seen && covered > 0. { (all / covered) as f32 } else { 0. },
                warning: None,
            };
            report.warning = self.explain(&report, run, source.index, now);
            reports.push(report);
        }
        // Emitters without any particles have no place among those.
        for run in self.runs.iter().filter(|run| run.streams.is_empty()) {
            let emitter = &run.track.emitter;
            let blank = |name: &str, spawned, warning| Report {
                entity: run.track.entity,
                effect: emitter.effect.clone(),
                emitter: name.into(),
                alive: 0,
                spawned,
                aged: 0,
                killed: 0,
                places: 0,
                bounds: None,
                reach: Aabb::default(),
                in_picture: 0,
                coverage: 0.,
                overdraw: 0.,
                warning: Some(warning),
            };
            let Some(baked) = self.effects.get(&emitter.effect) else {
                let fix = closest(&emitter.effect, self.names());
                reports.push(blank("", 0, format!("there is no effect `{}`: {fix}", emitter.effect)));
                continue;
            };
            for part in &baked.sources {
                let spawned = part.timing.total(&run.track.moment(now));
                let why = if now <= run.track.begin {
                    format!("it starts at tick {} and now it is {now}", emitter.since)
                } else if !emitter.on {
                    "it is off: set `on` to true".into()
                } else if emitter.speed <= 0. {
                    "its `speed` is 0, so no time passes for it".into()
                } else if run.track.until.is_some_and(|t| t <= now) {
                    "it was stopped, and its last particles are gone: call `restart`".into()
                } else if !baked.effect.r#loop && spawned > 0 {
                    "it is over: an effect without `loop` runs once. Call `restart`, or set `since` to now".into()
                } else {
                    "it has not emitted anything lately: look at its `rate`, `per_metre`, `delay` and bursts".into()
                };
                reports.push(blank(&part.name, spawned, why));
            }
        }
        reports.sort_by(|a, b| (a.entity, &a.emitter).cmp(&(b.entity, &b.emitter)));
        Ok(reports)
    }

    fn explain(&self, report: &Report, run: &crate::particles::Run, index: usize, now: i64) -> Option<String> {
        let baked = self.effects.get(&report.effect)?;
        let part = &baked.sources[index];
        let emitter = &run.track.emitter;
        if crate::particles::scale_of(&run.track.pose(now), run.track.flat) <= 1e-6 {
            return Some("its size is 0: look at `scale` of the emitter and of the transforms above it".into());
        }
        if emitter.tint.a <= 0. {
            return Some("its `tint` has an alpha of 0, so it is transparent".into());
        }
        if let Some(fault) = baked.faults.iter().find(|f| f.cause.contains(&format!("emitters.{}.", part.name))) {
            return Some(format!("{}: {}", fault.cause, fault.fix));
        }
        if part.parent.is_none() {
            let step = run.track.step(now);
            let wanted = part.wanted(step, 0., 0);
            if wanted > u64::from(report.places) {
                let places = report.places;
                return Some(format!(
                    "it needs {wanted} places and has {places}, so the oldest particles go early: raise `limit`, or \
                     lower `rate` or `lifetime`"
                ));
            }
        }
        if part.parent.is_some() && report.alive >= report.places {
            let places = report.places;
            return Some(format!(
                "all of its {places} places are in use, so the oldest particles go early: raise `limit`, or lower \
                 `after.count` or `lifetime`"
            ));
        }
        let view = self.eye.as_ref()?;
        if (view.eye.plane != 0) != run.track.flat {
            return Some("the last picture was of the other kind: flat games show entities with a `transform2`".into());
        }
        if report.alive == 0 {
            return None;
        }
        let middle = report.bounds.unwrap_or(report.reach).get_center().to_array().map(f64::from);
        let to =
            agentengine_render::Pose::inverse(&view.camera).apply(std::array::from_fn(|i| middle[i] - view.origin[i]));
        if report.in_picture == 0 {
            let [x, y, z] = middle.map(|v| (v * 10.).round() / 10.);
            return Some(if to[2] > 0. && view.eye.plane == 0 {
                format!("it is behind the camera, around [{x}, {y}, {z}]")
            } else {
                format!("it is outside of the picture, around [{x}, {y}, {z}]")
            });
        }
        let far = part.source.fade.far.y;
        let distance = to.iter().map(|v| v * v).sum::<f64>().sqrt();
        if far > 0. && distance > f64::from(far) {
            return Some(format!("it is {distance:.0} m away and `fade.far` hides it from {far} m on"));
        }
        let pixels = f64::from(report.coverage) * f64::from(view.size[0]) * f64::from(view.size[1]);
        if pixels < f64::from(report.in_picture) * 0.1 && pixels < 4. {
            return Some("its particles are much smaller than a pixel: raise `size`, or go closer".into());
        }
        None
    }

    fn count(&self, gpu: &Gpu, shows: &[Show], blocks: &[[u32; 2]], eye: &Eye) -> Result<(Vec<Row>, Vec<u32>)> {
        if blocks.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        let usage = BufferUsages::STORAGE | BufferUsages::COPY_SRC;
        let (row_bytes, cell_bytes) = ((blocks.len() * size_of::<Row>()) as u64, (shows.len() * CELLS * 4) as u64);
        let make = |label, bytes: &[u8], usage| -> Result<Buffer> {
            let buffer = buffer(gpu, label, bytes.len() as u64, usage)?;
            gpu.queue.write_buffer(&buffer, 0, bytes);
            Ok(buffer)
        };
        let rows = buffer(gpu, "report rows", row_bytes, usage)?;
        let cells = buffer(gpu, "report cells", cell_bytes, usage)?;
        let shows = make("report draws", bytemuck::cast_slice(shows), BufferUsages::STORAGE)?;
        let listed = make("report blocks", bytemuck::cast_slice(blocks), BufferUsages::STORAGE)?;
        let eye = make("report eye", bytemuck::bytes_of(eye), BufferUsages::UNIFORM)?;
        let read = gpu.device.create_buffer(&BufferDescriptor {
            label: Some("report"),
            size: row_bytes + cell_bytes,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        for first in (0..blocks.len() as u32).step_by(65535) {
            let job = make("report job", bytemuck::bytes_of(&Job { first, ..Job::default() }), BufferUsages::UNIFORM)?;
            let all = [
                &self.store.particles,
                &self.store.kinds,
                &shows,
                &listed,
                &self.store.tables,
                &rows,
                &cells,
                &eye,
                &job,
            ];
            let entries: Vec<_> = all
                .iter()
                .enumerate()
                .map(|(i, b)| BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() })
                .collect();
            let group = gpu.device.create_bind_group(&BindGroupDescriptor {
                label: Some("particle report"),
                layout: &self.measure.layout,
                entries: &entries,
            });
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.measure.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups((blocks.len() as u32 - first).min(65535), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&rows, 0, &read, 0, row_bytes);
        encoder.copy_buffer_to_buffer(&cells, 0, &read, row_bytes, cell_bytes);
        let index = gpu.submit(encoder)?;
        let data = gpu.map_read(&read, index)?;
        let (a, b) = data.split_at(row_bytes as usize);
        Ok((bytemuck::cast_slice(a).to_vec(), bytemuck::cast_slice(b).to_vec()))
    }
}
fn aabb(low: [f32; 3], high: [f32; 3]) -> Aabb {
    let v = |a: [f32; 3]| Vec3::new(a[0], a[1], a[2]);
    Aabb { position: v(low), size: v(std::array::from_fn(|i| high[i] - low[i])) }
}
