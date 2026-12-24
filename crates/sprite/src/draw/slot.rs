//! What one draw call hands to the shaders. Several can be recorded before anything is submitted, so
//! each has buffers of its own until then.
use agentengine_gpu::{Gpu, Graph};
use std::sync::Weak;
use wgpu::*;

/// A buffer that grows.
pub(crate) struct Stream(pub Buffer);

impl Stream {
    pub fn new(gpu: &Gpu, usage: BufferUsages, size: u64) -> Self {
        Self(gpu.device.create_buffer(&BufferDescriptor {
            label: Some("sprite stream"),
            size,
            usage: usage | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }))
    }
    /// Whether the buffer is another one now.
    pub fn reserve(&mut self, gpu: &Gpu, size: u64) -> bool {
        let grows = size > self.0.size();
        if grows {
            // Twice as much as needed at most, and never more than the graphics card allows.
            let limits = gpu.device.limits();
            let most = limits.max_storage_buffer_binding_size.min(limits.max_buffer_size);
            *self = Self::new(gpu, self.0.usage(), size.next_power_of_two().min(most).max(size));
        }
        grows
    }
    pub fn write<T: bytemuck::Pod>(&mut self, gpu: &Gpu, data: &[T]) -> bool {
        let bytes: &[u8] = bytemuck::cast_slice(data);
        let grows = self.reserve(gpu, bytes.len() as u64);
        if !bytes.is_empty() {
            gpu.queue.write_buffer(&self.0, 0, bytes);
        }
        grows
    }
}

/// The same for all shaders of this crate.
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct FrameData {
    pub size: [f32; 2],
    pub side: f32,
    pub unused: f32,
    pub ambient: [f32; 4],
    pub paste: [f32; 4],
}

pub(crate) struct Slot {
    recording: Weak<()>,
    pub frame: Stream,
    pub quads: Stream,
    pub extras: Stream,
    pub points: Stream,
    pub cuts: Stream,
    pub maps: Stream,
    pub chunks: Stream,
    pub lamps: Stream,
    pub edges: Stream,
    /// Which cuts and which chunks are in the buffers.
    pub cuts_version: Option<u64>,
    pub chunks_version: Option<u64>,
    /// The bind group with the buffer of the cells that it was made for.
    pub group: Option<(BindGroup, Buffer)>,
}

impl Slot {
    fn new(gpu: &Gpu) -> Self {
        let storage = |size: u64| Stream::new(gpu, BufferUsages::STORAGE, size);
        let vertices = || Stream::new(gpu, BufferUsages::VERTEX, 4096);
        Self {
            recording: Weak::new(),
            frame: Stream::new(gpu, BufferUsages::UNIFORM, size_of::<FrameData>() as u64),
            quads: vertices(),
            extras: storage(4096),
            points: storage(1024),
            cuts: storage(4096),
            maps: storage(256),
            chunks: storage(1024),
            lamps: storage(4096),
            edges: vertices(),
            cuts_version: None,
            chunks_version: None,
            group: None,
        }
    }
}

#[derive(Default)]
pub(crate) struct Slots(Vec<Slot>);

impl Slots {
    /// One that no recorded and unsubmitted work uses.
    pub fn take(&mut self, gpu: &Gpu, graph: &Graph) -> usize {
        let free = self.0.iter().position(|slot| slot.recording.strong_count() == 0);
        let index = free.unwrap_or_else(|| {
            self.0.push(Slot::new(gpu));
            self.0.len() - 1
        });
        self.0[index].recording = graph.recording();
        index
    }
    pub fn get(&mut self, index: usize) -> &mut Slot {
        &mut self.0[index]
    }
}
