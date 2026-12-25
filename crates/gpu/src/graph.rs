use super::*;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc,
};

/// Metal has 32 of these for a whole program, and the device is lost with one more. Some are given back late.
const COUNTERS: usize = 24;
static MADE: AtomicUsize = AtomicUsize::new(0);
/// For tests that need a counter for sure, and for the one that takes all of them.
#[cfg(test)]
pub(crate) static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Counters {
    queries: QuerySet,
    resolve: Buffer,
    read: Buffer,
}

struct Timer {
    max_passes: u32,
    slots: Vec<Arc<Counters>>,
    /// Without one a frame has no times.
    active: Option<usize>,
    labels: Vec<&'static str>,
}

struct Transient {
    texture: Texture,
    idle: bool,
}

/// One ordered command stream. Submit before reusing transient textures.
pub struct Graph {
    pub encoder: CommandEncoder,
    timer: Option<Timer>,
    pool: Vec<Transient>,
    recording: Arc<()>,
    used: usize,
}

#[derive(Debug)]
pub struct Timings {
    pub passes: Vec<(&'static str, f64)>,
    /// Earliest to latest valid timestamp. Passes may overlap.
    pub span_ms: f64,
    /// The time of each pass after the end of all before it. Together they are not more than the span.
    pub own_ms: Vec<f64>,
}
impl Graph {
    pub fn new(gpu: &Gpu, max_passes: u32) -> Result<Self> {
        gpu.poll()?;
        if max_passes > QUERY_SET_MAX_QUERIES / 2 {
            return Err(Fault::new("Too many timestamp queries"));
        }

        let device = &gpu.device;
        let timer = (max_passes > 0 && gpu.features.contains(Features::TIMESTAMP_QUERY)).then(|| {
            let mut timer = Timer { max_passes, slots: Vec::new(), active: None, labels: Vec::new() };
            timer.take_slot(device);
            timer
        });
        let graph = Self {
            recording: Arc::new(()),
            encoder: device.create_command_encoder(&Default::default()),
            timer,
            pool: Vec::new(),
            used: 0,
        };
        gpu.check()?;
        Ok(graph)
    }

    /// Start a frame. Discard an abandoned command stream and make its
    /// transients available again after an early return.
    pub fn begin(&mut self, gpu: &Gpu) {
        self.encoder = gpu.device.create_command_encoder(&Default::default());
        if let Some(t) = &mut self.timer {
            t.labels.clear()
        }
        self.recycle();
    }
    /// Remains live until the encoder is submitted, abandoned or dropped.
    pub fn recording(&self) -> std::sync::Weak<()> {
        Arc::downgrade(&self.recording)
    }
    fn recycle(&mut self) {
        self.recording = Arc::new(());
        for slot in &mut self.pool[..self.used] {
            slot.idle = false
        }
        self.pool.retain(|s| !s.idle);
        for slot in &mut self.pool[self.used..] {
            slot.idle = true
        }
        self.used = 0;
    }

    /// Match the description among unused textures, independent of pass order.
    pub fn transient(
        &mut self,
        gpu: &Gpu,
        size: Extent3d,
        format: TextureFormat,
        samples: u32,
        usage: TextureUsages,
    ) -> Result<TextureView> {
        gpu.check()?;
        let limits = gpu.device.limits();
        if size.width == 0
            || size.height == 0
            || size.depth_or_array_layers == 0
            || size.width.max(size.height) > limits.max_texture_dimension_2d
            || size.depth_or_array_layers > limits.max_texture_array_layers
            || !matches!(samples, 1 | 4)
            || usage.is_empty()
        {
            return Err(Fault::new("Invalid transient texture descriptor"));
        }
        let free = self.pool[self.used..].iter().position(|slot| {
            let t = &slot.texture;
            t.size() == size && t.format() == format && t.sample_count() == samples && t.usage() == usage
        });
        let index = if let Some(i) = free {
            self.used + i
        } else {
            let t = texture(&gpu.device, "transient", size, format, samples, usage);
            gpu.check()?;
            self.pool.push(Transient { texture: t, idle: false });
            self.pool.len() - 1
        };
        self.pool.swap(index, self.used);
        self.used += 1;
        let view = self.pool[self.used - 1].texture.create_view(&Default::default());
        gpu.check()?;
        Ok(view)
    }
    pub fn compute(&mut self, label: &'static str) -> ComputePass<'_> {
        let timestamp_writes = self.timer.as_mut().and_then(|timer| {
            let (counters, i) = timer.start(label)?;
            Some(ComputePassTimestampWrites {
                query_set: &counters.queries,
                beginning_of_pass_write_index: Some(i),
                end_of_pass_write_index: Some(i + 1),
            })
        });
        self.encoder.begin_compute_pass(&ComputePassDescriptor { label: Some(label), timestamp_writes })
    }
    pub fn render(
        &mut self,
        label: &'static str,
        colors: &[Option<RenderPassColorAttachment<'_>>],
        depth: Option<RenderPassDepthStencilAttachment<'_>>,
    ) -> RenderPass<'_> {
        let timestamp_writes = self.timer.as_mut().and_then(|timer| {
            let (counters, i) = timer.start(label)?;
            Some(RenderPassTimestampWrites {
                query_set: &counters.queries,
                beginning_of_pass_write_index: Some(i),
                end_of_pass_write_index: Some(i + 1),
            })
        });
        self.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some(label),
            color_attachments: colors,
            depth_stencil_attachment: depth,
            timestamp_writes,
            ..Default::default()
        })
    }
    pub fn submit(&mut self, gpu: &Gpu) -> Result<Frame> {
        let encoder = std::mem::replace(&mut self.encoder, gpu.device.create_command_encoder(&Default::default()));
        self.recycle();
        let index = gpu.submit(encoder).inspect_err(|_| {
            if let Some(timer) = &mut self.timer {
                timer.labels.clear();
            }
        })?;
        let timestamps = self.timer.as_mut().and_then(|timer| {
            let Some(active) = timer.active else {
                timer.take_slot(&gpu.device);
                return None;
            };
            if timer.labels.is_empty() {
                return None;
            }
            let counters = timer.slots[active].clone();
            let completed = Arc::new(AtomicBool::new(false));
            let signal = completed.clone();
            gpu.queue.on_submitted_work_done(move || signal.store(true, Ordering::Release));
            timer.take_slot(&gpu.device);
            Some(Pending { counters, labels: std::mem::take(&mut timer.labels), completed, mapping: None })
        });
        gpu.check()?;
        Ok(Frame { index, timestamps })
    }
}
impl Counters {
    /// Nothing when the program has too many already.
    fn new(device: &Device, max_passes: u32) -> Option<Self> {
        let more = |made: usize| (made < COUNTERS).then_some(made + 1);
        MADE.try_update(Ordering::Relaxed, Ordering::Relaxed, more).ok()?;
        let buffer = |usage| {
            device.create_buffer(&BufferDescriptor {
                label: Some("timestamps"),
                size: u64::from(max_passes) * 16,
                usage,
                mapped_at_creation: false,
            })
        };
        Some(Counters {
            queries: device.create_query_set(&QuerySetDescriptor {
                label: Some("pass times"),
                ty: QueryType::Timestamp,
                count: max_passes * 2,
            }),
            resolve: buffer(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC),
            read: buffer(BufferUsages::COPY_DST | BufferUsages::MAP_READ),
        })
    }
}
impl Drop for Counters {
    fn drop(&mut self) {
        MADE.fetch_sub(1, Ordering::Relaxed);
    }
}
impl Timer {
    /// Counters that no frame waits for, or new ones.
    fn take_slot(&mut self, device: &Device) {
        self.active = self.slots.iter().position(|slot| Arc::strong_count(slot) == 1).or_else(|| {
            self.slots.push(Arc::new(Counters::new(device, self.max_passes)?));
            Some(self.slots.len() - 1)
        });
    }
    fn start(&mut self, label: &'static str) -> Option<(&Counters, u32)> {
        let i = self.labels.len() as u32 * 2;
        let counters = &self.slots[self.active?];
        if i >= counters.queries.count() {
            return None;
        }
        self.labels.push(label);
        Some((counters, i))
    }
}
struct Pending {
    labels: Vec<&'static str>,
    counters: Arc<Counters>,
    completed: Arc<AtomicBool>,
    mapping: Option<(SubmissionIndex, mpsc::Receiver<Result<(), BufferAsyncError>>)>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        if self.mapping.is_some() {
            self.counters.read.unmap();
        }
    }
}
pub struct Frame {
    pub index: SubmissionIndex,
    timestamps: Option<Pending>,
}
impl Frame {
    pub fn wait(mut self, gpu: &Gpu) -> Result<Option<Timings>> {
        gpu.wait(self.index.clone())?;
        self.timings(gpu, true)
    }
    /// Poll later from the frame loop. The first completed poll queues a
    /// resolve, subsequent polls return the timings once mapped, exactly once.
    pub fn try_timings(&mut self, gpu: &Gpu) -> Result<Option<Timings>> {
        gpu.poll()?;
        self.timings(gpu, false)
    }
    fn timings(&mut self, gpu: &Gpu, block: bool) -> Result<Option<Timings>> {
        let Some(p) = &mut self.timestamps else { return Ok(None) };
        if !block && !p.completed.load(Ordering::Acquire) {
            return Ok(None);
        }
        let c = &p.counters;
        if p.mapping.is_none() {
            // Metal can return the previous end-of-fragment sample if counters
            // are resolved in the same submission as the measured passes.
            let count = p.labels.len() as u32 * 2;
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.resolve_query_set(&c.queries, 0..count, &c.resolve, 0);
            encoder.copy_buffer_to_buffer(&c.resolve, 0, &c.read, 0, u64::from(count) * 8);
            let (tx, rx) = mpsc::channel();
            encoder.map_buffer_on_submit(&c.read, MapMode::Read, .., move |r| {
                let _ = tx.send(r);
            });
            p.mapping = Some((gpu.submit(encoder)?, rx));
        }
        let (index, rx) = p.mapping.as_ref().expect("mapping requested");
        if block {
            gpu.wait(index.clone())?;
            crate::delivered(rx)?.map_err(fault)?;
        } else {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return Ok(None),
                Err(e) => return Err(fault(e)),
                Ok(r) => r.map_err(fault)?,
            }
        }
        let data = c.read.get_mapped_range(..).map_err(|e| gpu.failure(fault(e)))?;
        let ticks: &[u64] = bytemuck::cast_slice(&data);
        let period = f64::from(gpu.queue.get_timestamp_period()) / 1e6;
        let ms = |a: u64, b: u64| b.saturating_sub(a) as f64 * period;
        let valid = ticks[..p.labels.len() * 2].iter().copied().filter(|&v| v != 0 && v != u64::MAX);
        let span_ms = ms(valid.clone().min().unwrap_or(0), valid.max().unwrap_or(0));
        let passes = p
            .labels
            .iter()
            .copied()
            .zip(ticks.as_chunks::<2>().0.iter())
            .map(|(label, pair)| (label, ms(pair[0], pair[1])))
            .collect();
        let own_ms = own(&ticks.as_chunks::<2>().0[..p.labels.len()]).into_iter().map(|t| ms(0, t)).collect();
        drop(data);
        self.timestamps = None;
        Ok(Some(Timings { passes, span_ms, own_ms }))
    }
}

/// How much of each pass comes after the end of those before it. Some cards begin with the vertices of a later pass
/// while the pixels of an earlier one are drawn, so its whole time says little about what it costs.
fn own(passes: &[[u64; 2]]) -> Vec<u64> {
    let mut done = 0;
    let mut share = |&[begin, end]: &[u64; 2]| {
        let own = end.saturating_sub(begin.max(done));
        done = done.max(end);
        own
    };
    passes.iter().map(&mut share).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_pass_does_not_count_the_wait_for_the_one_before() {
        assert_eq!(own(&[[10, 20], [12, 50], [15, 55], [60, 70], [61, 65]]), [10, 30, 5, 10, 0]);
    }
    #[test]
    fn many_graphs_go_without_times_and_lose_no_device() -> Result<()> {
        let _counters = ONE_AT_A_TIME.lock();
        let gpu = Gpu::headless()?;
        let mut graphs = (0..40).map(|_| Graph::new(&gpu, 2)).collect::<Result<Vec<_>>>()?;
        for graph in &mut graphs {
            drop(graph.compute("nothing"));
            graph.submit(&gpu)?.wait(&gpu)?;
        }
        gpu.check()
    }
    #[test]
    fn abandoned_frames_recycle_their_targets() -> Result<()> {
        let gpu = Gpu::headless()?;
        let mut graph = Graph::new(&gpu, 0)?;
        for _ in 0..200 {
            graph.begin(&gpu);
            graph.transient(
                &gpu,
                Extent3d { width: 20, height: 30, depth_or_array_layers: 1 },
                HDR,
                1,
                TextureUsages::RENDER_ATTACHMENT,
            )?;
            assert_eq!(graph.pool.len(), 1);
        }
        Ok(())
    }
}
