//! Native graphics device and offscreen rendering for a renderer or a game of its own.
use agentengine_core::{Fault, Result};
use pollster::block_on;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
pub use wgpu;
use wgpu::*;

pub const DEVICE_LOST: &str = "GPU device lost";

#[derive(Default)]
struct Errors {
    lost: bool,
    first: Option<Fault>,
}

pub const HDR: TextureFormat = TextureFormat::Rgba16Float;
pub const DEPTH: TextureFormat = TextureFormat::Depth32Float;
pub struct Gpu {
    pub adapter: Adapter,
    pub device: Device,
    pub queue: Queue,
    pub features: Features,
    errors: Arc<Mutex<Errors>>,
    entries: Entries,
    made: AtomicUsize,
    blit: util::TextureBlitter,
}

fn fault(e: impl std::fmt::Display) -> Fault {
    Fault::new(e.to_string()).fix("Check the graphics driver and device capabilities")
}
impl Gpu {
    /// Bytes currently allocated by Metal, including private texture storage.
    #[cfg(target_os = "macos")]
    pub fn allocated_bytes(&self) -> Option<usize> {
        // SAFETY: read a device property through the borrowed HAL guard. No
        // resources or references escape the lifetime of this wgpu device.
        let metal = unsafe { self.device.as_hal::<wgpu::hal::api::Metal>() }?;
        // MTLDevice.currentAllocatedSize returns NSUInteger on macOS.
        Some(unsafe { objc2::msg_send![&**metal.raw_device(), currentAllocatedSize] })
    }

    pub fn instance() -> Instance {
        let mut descriptor = InstanceDescriptor::new_without_display_handle();
        descriptor.backends = Backends::METAL | Backends::DX12;
        #[cfg(windows)]
        {
            // WARP runs the shaders on the CPU. Match the player's shader optimizations
            // while keeping validation enabled in test builds.
            if std::env::var("AGENTENGINE_GPU").as_deref() == Ok("software") {
                descriptor.flags.remove(InstanceFlags::DEBUG);
            }
            // Auto searches PATH. Only use the bundled compiler or an explicit SDK file.
            let exe = std::env::current_exe().ok();
            #[cfg(feature = "packaged")]
            let sdk: Option<std::path::PathBuf> = None;
            #[cfg(not(feature = "packaged"))]
            let sdk = std::env::var_os("AGENTENGINE_DXC").map(std::path::PathBuf::from);
            let dll = compiler_path(exe.as_deref(), sdk.as_deref()).and_then(|p| p.into_os_string().into_string().ok());
            if let Some(dxc_path) = dll {
                // Older SDKs load the validator by name during compilation. Tests and
                // development builds keep the SDK pair outside the executable folder.
                use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};
                static VALIDATOR: std::sync::OnceLock<Option<Library>> = std::sync::OnceLock::new();
                VALIDATOR.get_or_init(|| {
                    let path = std::path::Path::new(&dxc_path).with_file_name("dxil.dll");
                    // SAFETY: use only the validator beside the selected absolute SDK or
                    // packaged compiler. Keep it loaded for the lifetime of the process.
                    unsafe { Library::load_with_flags(path, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()
                });
                let mut candidate = InstanceDescriptor::new_without_display_handle();
                candidate.backends = Backends::DX12;
                candidate.flags = descriptor.flags;
                candidate.backend_options.dx12.shader_compiler =
                    Dx12Compiler::DynamicDxc { dxc_path: dxc_path.clone() };
                let instance = Instance::new(candidate);
                // Probe before consuming the window handle.
                if block_on(instance.request_adapter(&RequestAdapterOptions {
                    force_fallback_adapter: std::env::var("AGENTENGINE_GPU").as_deref() == Ok("software"),
                    power_preference: PowerPreference::HighPerformance,
                    ..Default::default()
                }))
                .is_ok()
                {
                    eprintln!("Direct3D 12 compiler DXC ({dxc_path})");
                    return instance;
                }
            }
            descriptor.backend_options.dx12.shader_compiler = Dx12Compiler::Fxc;
            eprintln!("Direct3D 12 compiler FXC");
        }
        Instance::new(descriptor)
    }
    pub fn headless() -> Result<Self> {
        Self::open(Self::instance(), None)
    }
    pub fn for_window<'a>(window: impl Into<SurfaceTarget<'a>>) -> Result<(Self, Surface<'a>)> {
        let instance = Self::instance();
        let surface = instance.create_surface(window).map_err(fault)?;
        Ok((Self::open(instance, Some(&surface))?, surface))
    }
    pub fn open(instance: Instance, surface: Option<&Surface<'_>>) -> Result<Self> {
        let software = std::env::var("AGENTENGINE_GPU").as_deref() == Ok("software");
        let adapter = block_on(instance.request_adapter(&RequestAdapterOptions {
            compatible_surface: surface,
            force_fallback_adapter: software,
            power_preference: PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| {
            if software { fault(e).fix("Install WARP on Windows or unset AGENTENGINE_GPU") } else { fault(e) }
        })?;
        let wanted = Features::TIMESTAMP_QUERY
            | Features::INDIRECT_FIRST_INSTANCE
            | Features::TEXTURE_COMPRESSION_BC
            | Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
            | Features::RG11B10UFLOAT_RENDERABLE
            // For pictures of the triangles.
            | Features::PRIMITIVE_INDEX
            | if cfg!(target_os = "macos") { Features::PASSTHROUGH_SHADERS } else { Features::empty() };
        let features = adapter.features() & wanted;
        let limits = adapter.limits();
        let required_limits = Limits {
            max_texture_dimension_2d: limits.max_texture_dimension_2d,
            max_storage_buffer_binding_size: limits.max_storage_buffer_binding_size,
            max_buffer_size: limits.max_buffer_size,
            // Terrain with its five materials uses all of the usual 16.
            max_sampled_textures_per_shader_stage: limits.max_sampled_textures_per_shader_stage.min(32),
            ..Limits::default()
        };
        let (device, queue) = block_on(adapter.request_device(&DeviceDescriptor {
            required_features: features,
            required_limits,
            ..Default::default()
        }))
        .map_err(fault)?;
        let errors = Arc::new(Mutex::new(Errors::default()));
        let uncaptured = errors.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            uncaptured.lock().expect("error lock").first.get_or_insert_with(|| fault(e));
        }));
        let lost = errors.clone();
        device.set_device_lost_callback(move |_, _| lost.lock().expect("error lock").lost = true);
        let blit = util::TextureBlitter::new(&device, TextureFormat::Rgba8UnormSrgb);
        let gpu = Self {
            errors,
            adapter,
            device,
            queue,
            features,
            blit,
            entries: Entries::default(),
            // The one for `blit`.
            made: AtomicUsize::new(1),
        };
        gpu.check()?;
        Ok(gpu)
    }
    /// Keep a window or a scaled world target within the device and pixel budgets.
    /// Scale both axes together so the camera and the pointer keep the same aspect.
    pub fn frame_size(&self, size: [u32; 2]) -> [u32; 2] {
        let [w, h] = size.map(|n| f64::from(n.max(1)));
        let side = f64::from(self.device.limits().max_texture_dimension_2d);
        let scale = 1f64.min(side / w.max(h)).min((33_554_432. / (w * h)).sqrt());
        [w, h].map(|n| (n * scale).floor().max(1.) as u32)
    }
    /// Device loss is sticky. A validation or memory failure is delivered once.
    pub fn check(&self) -> Result<()> {
        let mut errors = self.errors.lock().expect("error lock");
        if errors.lost {
            return Err(Fault::new(DEVICE_LOST).fix("Recreate the device and its resources"));
        }
        errors.first.take().map_or(Ok(()), Err)
    }
    /// Whether the device is lost or an error waits for `check`, such as exhausted memory.
    fn failed(&self) -> bool {
        let errors = self.errors.lock().expect("error lock");
        errors.lost || errors.first.is_some()
    }
    /// How many pipelines were made on this device so far, by all threads. Pipelines that were
    /// replaced, dropped or failed count too, so the number never gets smaller.
    pub fn pipelines_made(&self) -> usize {
        self.made.load(Ordering::Relaxed)
    }
    /// For a pipeline that is made without `Pipelines`.
    pub fn count_pipeline(&self) {
        self.made.fetch_add(1, Ordering::Relaxed);
    }
    pub fn blitter(&self, format: TextureFormat) -> util::TextureBlitter {
        self.count_pipeline();
        util::TextureBlitter::new(&self.device, format)
    }
    pub fn poll(&self) -> Result<()> {
        let status = self.device.poll(PollType::Poll);
        self.check()?;
        status.map(|_| ()).map_err(fault)
    }
    /// A failed map or staging operation can be the first sign of device loss
    /// or exhausted memory. Deliver the driver's diagnosis before the symptom.
    pub fn failure(&self, fallback: Fault) -> Fault {
        self.poll().err().unwrap_or(fallback)
    }
    pub fn submit(&self, encoder: CommandEncoder) -> Result<SubmissionIndex> {
        // Queue submission already polls the device. Only known device loss
        // should discard recorded copies. Report other errors after submission.
        if self.errors.lock().expect("error lock").lost {
            return Err(Fault::new(DEVICE_LOST));
        }
        let index = self.queue.submit([encoder.finish()]);
        self.check()?;
        index.ok_or_else(|| fault("GPU submission failed"))
    }
    pub fn wait(&self, index: SubmissionIndex) -> Result<()> {
        let result = self.device.poll(PollType::Wait { submission_index: Some(index), timeout: None });
        self.check()?;
        result.map(|_| ()).map_err(fault)
    }
}

/// What a callback sends whose submission is done. Another thread that polls can have taken the callback, and is about
/// to call it.
fn delivered<T>(from: &std::sync::mpsc::Receiver<T>) -> Result<T> {
    from.recv_timeout(std::time::Duration::from_secs(5)).map_err(fault)
}

/// Like DeviceExt::create_buffer_init, but a failed map is a Fault.
pub fn initialized(gpu: &Gpu, label: &str, bytes: &[u8], usage: BufferUsages) -> Result<Buffer> {
    gpu.check()?;
    let size = (bytes.len() as u64).max(4).next_multiple_of(COPY_BUFFER_ALIGNMENT);
    if size > gpu.device.limits().max_buffer_size {
        return Err(Fault::new("Buffer exceeds device limit"));
    }
    let b = gpu.device.create_buffer(&BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: true });
    let result = b.get_mapped_range_mut(..);
    match result {
        Ok(mut range) => range.slice(..bytes.len()).copy_from_slice(bytes),
        Err(e) => return Err(gpu.failure(fault(e))),
    }
    b.unmap();
    gpu.check()?;
    Ok(b)
}

pub fn texture(
    device: &Device,
    label: &str,
    size: Extent3d,
    format: TextureFormat,
    sample_count: u32,
    usage: TextureUsages,
) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: Some(label),
        size,
        format,
        sample_count,
        usage,
        mip_level_count: 1,
        dimension: TextureDimension::D2,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

pub struct Target {
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub color: TextureView,
    pub depth: TextureView,
    pub msaa: Option<TextureView>,
}

impl Target {
    pub fn new(gpu: &Gpu, width: u32, height: u32, samples: u32) -> Result<Self> {
        gpu.poll()?;
        let max = gpu.device.limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width.max(height) > max || !matches!(samples, 1 | 4) {
            return Err(Fault::new("Invalid render target").fix(format!("Use dimensions 1..={max} and 1 or 4 samples")));
        }
        let size = Extent3d { width, height, depth_or_array_layers: 1 };
        let view = |name, format, n, extra| {
            texture(&gpu.device, name, size, format, n, TextureUsages::RENDER_ATTACHMENT | extra)
                .create_view(&Default::default())
        };
        let target = Self {
            width,
            height,
            samples,
            color: view("HDR", HDR, 1, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC),
            depth: view("depth", DEPTH, samples, TextureUsages::TEXTURE_BINDING),
            msaa: (samples > 1).then(|| view("MSAA", HDR, samples, TextureUsages::empty())),
        };
        gpu.check()?;
        Ok(target)
    }
    pub fn color_attachment(&self, clear: Color) -> RenderPassColorAttachment<'_> {
        RenderPassColorAttachment {
            view: self.msaa.as_ref().unwrap_or(&self.color),
            resolve_target: self.msaa.as_ref().map(|_| &self.color),
            depth_slice: None,
            ops: Operations {
                load: LoadOp::Clear(clear),
                store: if self.msaa.is_some() { StoreOp::Discard } else { StoreOp::Store },
            },
        }
    }
    pub fn depth_attachment(&self, clear: f32) -> RenderPassDepthStencilAttachment<'_> {
        RenderPassDepthStencilAttachment {
            view: &self.depth,
            depth_ops: Some(Operations { load: LoadOp::Clear(clear), store: StoreOp::Store }),
            stencil_ops: None,
        }
    }
    /// Resolve linear HDR to tightly packed sRGB RGBA8, clipping values outside [0,1].
    pub fn read_back(&self, gpu: &Gpu) -> Result<Vec<u8>> {
        gpu.poll()?;
        let size = Extent3d { width: self.width, height: self.height, depth_or_array_layers: 1 };
        let rgba = texture(
            &gpu.device,
            "sRGB",
            size,
            TextureFormat::Rgba8UnormSrgb,
            1,
            TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        );
        let pitch = (4 * self.width).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = gpu.device.create_buffer(&BufferDescriptor {
            label: Some("readback"),
            size: u64::from(pitch) * u64::from(self.height),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        gpu.blit.copy(&gpu.device, &mut encoder, &self.color, &rgba.create_view(&Default::default()));
        encoder.copy_texture_to_buffer(
            rgba.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: None },
            },
            size,
        );
        let index = gpu.submit(encoder)?;
        let data = gpu.map_read(&buffer, index)?;
        let mut pixels = Vec::with_capacity(self.width as usize * self.height as usize * 4);
        for row in data.chunks_exact(pitch as usize) {
            pixels.extend_from_slice(&row[..self.width as usize * 4]);
        }
        Ok(pixels)
    }
}
/// A picture on its way from the graphics card into main memory, see [`Gpu::bring`].
pub struct Coming {
    buffer: Buffer,
    index: SubmissionIndex,
    row: usize,
    pitch: usize,
}

impl Gpu {
    /// Begin to bring a texture with four bytes for each pixel into main memory. Whoever makes many pictures draws the
    /// next one meanwhile, also into the same texture.
    pub fn bring(&self, texture: &Texture) -> Result<Coming> {
        let row = 4 * texture.width();
        let pitch = row.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&BufferDescriptor {
            label: Some("read back"),
            size: u64::from(pitch) * u64::from(texture.height()),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: None };
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            TexelCopyBufferInfo { buffer: &buffer, layout },
            texture.size(),
        );
        let index = self.submit(encoder)?;
        Ok(Coming { buffer, index, row: row as usize, pitch: pitch as usize })
    }
    /// Wait until it is there. Its rows follow each other without a gap.
    pub fn arrived(&self, coming: Coming) -> Result<Vec<u8>> {
        let data = self.map_read(&coming.buffer, coming.index)?;
        let mut pixels = Vec::with_capacity(data.len() / coming.pitch * coming.row);
        data.chunks_exact(coming.pitch).for_each(|row| pixels.extend_from_slice(&row[..coming.row]));
        Ok(pixels)
    }
    /// Wait only for the submission that last wrote the staging buffer.
    pub fn map_read(&self, buffer: &Buffer, index: SubmissionIndex) -> Result<BufferView> {
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.map_async(MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        self.wait(index)?;
        // The caller can have reused the buffer in a later submission. Poll
        // that only when the expected fence did not deliver the callback.
        match rx.try_recv() {
            Ok(r) => r.map_err(fault)?,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                let status = self.device.poll(PollType::Wait { submission_index: None, timeout: None });
                self.check()?;
                status.map_err(fault)?;
                delivered(&rx)?.map_err(fault)?;
            }
            Err(e) => return Err(fault(e)),
        }
        buffer.get_mapped_range(..).map_err(|e| self.failure(fault(e)))
    }
}

mod bundle;
pub use bundle::*;
mod pipelines;
pub use pipelines::*;
mod settled;
pub use settled::settled;
mod graph;
pub use graph::*;

/// Geometrically growing GPU storage. Rebuild bindings whenever write returns true.
#[derive(Clone)]
pub struct Storage {
    buffer: Buffer,
}
impl Storage {
    pub fn new(gpu: &Gpu, bytes: u64, extra: BufferUsages) -> Result<Self> {
        gpu.poll()?;
        let device = &gpu.device;
        if bytes > device.limits().max_storage_buffer_binding_size {
            return Err(Fault::new("Storage capacity exceeds device limit"));
        }
        let storage = Self {
            buffer: device.create_buffer(&BufferDescriptor {
                label: Some("persistent storage"),
                size: bytes.max(4).next_multiple_of(4),
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC | extra,
                mapped_at_creation: false,
            }),
        };
        gpu.check()?;
        Ok(storage)
    }
    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }
    pub fn write<T: bytemuck::Pod>(
        &mut self,
        gpu: &Gpu,
        encoder: &mut CommandEncoder,
        uploads: &mut Uploads,
        offset: u64,
        data: &[T],
    ) -> Result<bool> {
        // Deliver pending callbacks before recycling staging pages.
        gpu.poll()?;
        let device = &gpu.device;
        let bytes = bytemuck::cast_slice(data);
        let Some(size) = BufferSize::new(bytes.len() as u64) else {
            return Ok(false);
        };
        let max = device.limits().max_storage_buffer_binding_size;
        if !offset.is_multiple_of(4) || !size.get().is_multiple_of(4) || offset.saturating_add(size.get()) > max {
            return Err(
                Fault::new("Invalid storage write").fix("Use four-byte aligned writes within the storage limit")
            );
        }
        let end = offset + size.get();
        let grew = end > self.buffer.size();
        if grew {
            let new = Self::new(gpu, end.next_power_of_two().min(max), self.buffer.usage())?;
            encoder.copy_buffer_to_buffer(&self.buffer, 0, &new.buffer, 0, self.buffer.size());
            *self = new;
        }
        uploads.0[uploads.1].write(gpu, encoder, &self.buffer, offset, bytes)?;
        gpu.check()?;
        Ok(grew)
    }
}

struct Belt {
    chunk: u64,
    active: Vec<(Buffer, u64)>,
    free: Arc<Mutex<Vec<(Buffer, u64)>>>,
    frame: u64,
}
impl Belt {
    fn write(
        &mut self,
        gpu: &Gpu,
        encoder: &mut CommandEncoder,
        target: &Buffer,
        offset: u64,
        data: &[u8],
    ) -> Result<()> {
        let len = data.len() as u64;
        let (buffer, start) = if let Some(i) = self.active.iter().rposition(|(b, at)| *at + len <= b.size()) {
            self.active.swap_remove(i)
        } else {
            let recycled = {
                let mut free = self.free.lock().expect("upload pool");
                free.iter()
                    .enumerate()
                    .filter(|(_, (b, _))| b.size() >= len)
                    .min_by_key(|(_, (b, _))| b.size())
                    .map(|(i, _)| i)
                    .map(|i| free.swap_remove(i).0)
            };
            let buffer = recycled.unwrap_or_else(|| {
                gpu.device.create_buffer(&BufferDescriptor {
                    label: Some("upload page"),
                    size: self.chunk.max(len),
                    usage: BufferUsages::COPY_SRC | BufferUsages::MAP_WRITE,
                    mapped_at_creation: true,
                })
            });
            (buffer, 0)
        };
        let end = start + len;
        match buffer.get_mapped_range_mut(start..end) {
            Ok(mut view) => view.copy_from_slice(data),
            Err(e) => {
                // A destroyed device can still have work in flight. Its loss
                // callback only fires once that work drains. Wait on failure only.
                let _ = gpu
                    .device
                    .poll(PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(2)) });
                gpu.check()?;
                return Err(fault(e));
            }
        }
        encoder.copy_buffer_to_buffer(&buffer, start, target, offset, len);
        self.active.push((buffer, end.next_multiple_of(MAP_ALIGNMENT)));
        Ok(())
    }
    fn finish(&mut self, encoder: &CommandEncoder) {
        self.frame += 1;
        let frame = self.frame;
        // Each slot is revisited every third frame. Prefer a small free page
        // for new writes so that large one-off uploads expire first.
        self.free.lock().expect("upload pool").retain(|(_, last)| frame - last < 20);
        for (buffer, _) in self.active.drain(..) {
            buffer.unmap();
            let free = self.free.clone();
            let page = buffer.clone();
            encoder.map_buffer_on_submit(&buffer, MapMode::Write, .., move |status| {
                if status.is_ok() {
                    free.lock().expect("upload pool").push((page, frame));
                }
            });
        }
    }
}
/// Three slots. Each belt recycles chunks only after the GPU finishes with them.
pub struct Uploads([Belt; 3], usize);
impl Uploads {
    pub fn new(gpu: &Gpu, chunk: u64) -> Result<Self> {
        gpu.poll()?;
        let device = &gpu.device;
        if chunk == 0 || chunk > device.limits().max_buffer_size {
            return Err(Fault::new("Invalid upload chunk size"));
        }
        let chunk = chunk.next_multiple_of(COPY_BUFFER_ALIGNMENT);
        Ok(Self(std::array::from_fn(|_| Belt { chunk, frame: 0, active: Vec::new(), free: Arc::default() }), 0))
    }
    pub fn finish(&mut self, encoder: &CommandEncoder) {
        self.0[self.1].finish(encoder);
        self.1 = (self.1 + 1) % self.0.len();
    }
}

#[cfg(any(windows, test))]
fn compiler_path(exe: Option<&std::path::Path>, sdk: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    exe.map(|exe| exe.with_file_name("dxcompiler.dll")).filter(|path| path.is_absolute() && path.is_file()).or_else(
        || {
            sdk.filter(|path| {
                path.is_absolute() && path.file_name().is_some_and(|name| name == "dxcompiler.dll") && path.is_file()
            })
            .map(std::path::Path::to_owned)
        },
    )
}

#[test]
fn compiler_has_to_be_an_explicit_dll() {
    use std::path::Path;
    let root = std::env::temp_dir().join(format!("agentengine-dxc-{}", std::process::id()));
    let exe = root.join("game.exe");
    let sdk = root.join("sdk/dxcompiler.dll");
    std::fs::create_dir_all(sdk.parent().unwrap()).unwrap();
    std::fs::write(&sdk, []).unwrap();
    assert_eq!(compiler_path(Some(&exe), Some(Path::new("dxcompiler.dll"))), None);
    assert_eq!(compiler_path(Some(&exe), Some(&sdk)), Some(sdk.clone()));
    let bundled = root.join("dxcompiler.dll");
    std::fs::write(&bundled, []).unwrap();
    assert_eq!(compiler_path(Some(&exe), Some(&sdk)), Some(bundled));
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn submit_storage_and_msaa() -> Result<()> {
        let gpu = Gpu::headless()?;

        let target = Target::new(&gpu, 65, 17, 4)?;
        let mut graph = Graph::new(&gpu, 2)?;
        let mut uploads = Uploads::new(&gpu, 256)?;
        let mut data = Storage::new(&gpu, 4, BufferUsages::empty())?;
        for (i, value) in [3u32, 7].into_iter().enumerate() {
            assert_eq!(data.write(&gpu, &mut graph.encoder, &mut uploads, 4 * i as u64, &[value])?, i == 1);
        }
        uploads.finish(&graph.encoder);
        let read = gpu.device.create_buffer(&BufferDescriptor {
            label: None,
            size: 8,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        graph.encoder.copy_buffer_to_buffer(data.buffer(), 0, &read, 0, 8);
        // Metal omits timestamps for empty compute passes.
        let module = gpu.device.create_shader_module(ShaderModuleDescriptor {
            label: None,
            source: ShaderSource::Wgsl("@compute @workgroup_size(64) fn main() {}".into()),
        });
        let pipeline = gpu.device.create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: None,
            compilation_options: Default::default(),
            cache: None,
        });
        {
            let mut pass = graph.compute("compute");
            pass.set_pipeline(&pipeline);
            pass.dispatch_workgroups(128, 1, 1);
        }
        drop(graph.render(
            "render",
            &[Some(target.color_attachment(Color { r: 0.5, g: 0.214041, b: 0.1, a: 1. }))],
            Some(target.depth_attachment(1.)),
        ));
        drop(graph.compute("extra"));
        let frame = graph.submit(&gpu)?;
        let index = frame.index.clone();
        if let Some(times) = frame.wait(&gpu)? {
            assert_eq!(times.passes.iter().map(|p| p.0).collect::<Vec<_>>(), ["compute", "render"]);
            assert!(times.span_ms > 0. && times.passes.iter().all(|p| p.1 > 0.), "{times:?}");
        }
        let view = gpu.map_read(&read, index)?;
        assert_eq!(&*view, bytemuck::cast_slice::<_, u8>(&[3u32, 7]));
        let pixels = target.read_back(&gpu)?;
        assert_eq!(pixels.len(), 65 * 17 * 4);
        // UNORM rounding differs by one between Metal and DX12.
        for rgba in pixels.as_chunks::<4>().0 {
            assert!(rgba.iter().zip([188, 127, 89, 255]).all(|(a, b)| a.abs_diff(b) <= 1), "{rgba:?}");
        }
        Ok(())
    }
    #[test]
    fn reload_or_keep_previous() -> Result<()> {
        let gpu = Gpu::headless()?;
        let dir = std::env::temp_dir().join(format!("agentengine-wgsl-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let entry = dir.join("main.wgsl");
        let sub = dir.join("sub.wgsl");
        let source = |value| {
            format!(
                "@group(0) @binding(0) var<storage,read_write> x:u32; @compute @workgroup_size(1) fn main() {{x={value}u;}}"
            )
        };
        std::fs::write(&sub, source(17))?;
        std::fs::write(dir.join("a.wgsl"), "#include \"sub.wgsl\"")?;
        std::fs::write(dir.join("b.wgsl"), "#include \"sub.wgsl\"")?;
        std::fs::write(&entry, "#include \"a.wgsl\"\n#include \"b.wgsl\"")?;
        let run = |p: &Pipelines| -> Result<u32> {
            let Pipeline::Compute(c) = p.get("main")? else { unreachable!() };
            let data = Storage::new(&gpu, 4, BufferUsages::empty())?;
            let group = gpu.device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &c.get_bind_group_layout(0),
                entries: &[BindGroupEntry { binding: 0, resource: data.buffer().as_entire_binding() }],
            });
            let read = gpu.device.create_buffer(&BufferDescriptor {
                label: None,
                size: 4,
                usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut graph = Graph::new(&gpu, 0)?;
            {
                let mut pass = graph.compute("run");
                pass.set_pipeline(c);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(1, 1, 1);
            }
            graph.encoder.copy_buffer_to_buffer(data.buffer(), 0, &read, 0, 4);
            let bytes = gpu.map_read(&read, graph.submit(&gpu)?.index)?;
            Ok(bytemuck::pod_read_unaligned(&bytes))
        };
        let build = |device: &Device, module: &ShaderModule, cache: Option<&PipelineCache>| {
            Pipeline::Compute(device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: None,
                layout: None,
                module,
                entry_point: None,
                compilation_options: Default::default(),
                cache,
            }))
        };
        let mut p = Pipelines::default();
        p.declare("main", &entry, build)?;
        let second = dir.join("second.wgsl");
        std::fs::write(&second, source(3).replace("fn main", "fn"))?;
        p.declare("second", &second, build)?;
        std::fs::write(&sub, "this is invalid")?;
        let both = p.load(&gpu).unwrap_err().to_string();
        assert!(both.contains("sub.wgsl") && both.contains("second.wgsl"), "{both}");
        std::fs::write(&sub, source(17))?;
        std::fs::write(&second, source(3))?;
        p.load(&gpu)?;
        assert_eq!(run(&p)?, 17);
        assert!(p.declare("late", &entry, build).is_err());
        std::fs::write(&sub, "// sub\nthis is invalid")?;
        let error = p.reload(&gpu).unwrap_err();
        assert!(error.file.ends_with("sub.wgsl"));
        assert_eq!(error.line, 2);
        assert_eq!(run(&p)?, 17);
        std::fs::write(&sub, "#include \"main.wgsl\"")?;
        assert!(compose(&entry).is_err());
        std::fs::write(&sub, source(49))?;
        p.reload(&gpu)?;
        assert_eq!(run(&p)?, 49);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn every_shader_of_the_engine_is_valid_without_a_folder() -> Result<()> {
        for (name, _) in LIBRARY.iter().filter(|(name, _)| !name.contains('/')) {
            compose(name)?;
        }
        assert!(compose("no_such_shader.wgsl").is_err() && library("include/std.wgsl").is_some());
        Ok(())
    }
    /// wgpu has no text of a module, and finds what this device cannot do later than our own check.
    #[test]
    fn a_shader_that_the_device_cannot_run_is_told_with_its_file() -> Result<()> {
        let gpu = Gpu::headless()?;
        let path = std::env::temp_dir().join(format!("agentengine-refused-{}.wgsl", std::process::id()));
        std::fs::write(&path, "var<immediate> given: f32;\n@compute @workgroup_size(1) fn main() { _ = given; }")?;
        let mut pipelines = Pipelines::default();
        // They share the module, and any of them can be the one that makes it.
        for name in ["refused", "refused too"] {
            pipelines.declare(name, &path, |device, module, cache| {
                Pipeline::Compute(device.create_compute_pipeline(&ComputePipelineDescriptor {
                    label: None,
                    layout: None,
                    module,
                    entry_point: Some("main"),
                    compilation_options: Default::default(),
                    cache,
                }))
            })?;
        }
        let error = pipelines.load(&gpu).unwrap_err();
        assert!(error.file == path.display().to_string() && error.cause.contains("IMMEDIATES"), "{error}");
        std::fs::remove_file(path)?;
        Ok(())
    }
    #[test]
    fn a_file_of_the_game_takes_the_place_of_an_include() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("agentengine-library-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("include"))?;
        let own = library("include/std.wgsl").unwrap().to_owned() + "\nconst OF_THE_GAME = 1.0;\n";
        std::fs::write(dir.join("include/std.wgsl"), own)?;
        assert!(compose(dir.join("standard.wgsl"))?.contains("OF_THE_GAME"));
        assert!(!compose("standard.wgsl")?.contains("OF_THE_GAME"));
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    /// The compiler of Direct3D stops at such a write, so every computer has to refuse it.
    #[test]
    fn writes_to_a_chosen_component_are_refused() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("agentengine-gpu-chosen-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("main.wgsl");
        let check = |write: &str| {
            let source = format!(
                "@group(0) @binding(0) var<storage, read_write> kept: vec3f;\nfn fold(axis: i32) -> vec3f {{\n    var bend = vec3f(1.0);\n    \
                 var turn = mat3x3f();\n    var row = array<f32, 4>();\n    if axis > 0 {{\n        {write}\n    }}\n    return bend + turn[0] + row[0];\n}}"
            );
            std::fs::write(&path, source)?;
            compose(&path).map(drop)
        };
        for refused in ["bend[axis] = 2.0;", "bend[axis] += 2.0;", "turn[axis] = bend;", "turn[1][axis] = 2.0;"] {
            let error = check(refused).unwrap_err();
            assert!(error.cause.contains("Direct3D") && error.line == 7, "{refused}: {error}");
        }
        for fine in ["bend[1] = 2.0;", "row[axis] = 2.0;", "kept[axis] = bend[axis];", "bend.y = bend[axis];"] {
            check(fine)?;
        }
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn upload_rotation() -> Result<()> {
        let gpu = Gpu::headless()?;
        let mut data = Storage::new(&gpu, 4, BufferUsages::empty())?;
        let mut graph = Graph::new(&gpu, 0)?;
        let mut uploads = Uploads::new(&gpu, 256)?;
        let read = gpu.device.create_buffer(&BufferDescriptor {
            label: None,
            size: 16,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        for i in 0..4u32 {
            assert_eq!(uploads.1, i as usize % 3);
            data.write(&gpu, &mut graph.encoder, &mut uploads, 0, &[i + 10])?;
            uploads.finish(&graph.encoder);
            graph.encoder.copy_buffer_to_buffer(data.buffer(), 0, &read, u64::from(i) * 4, 4);
            graph.submit(&gpu)?;
        }
        let view = gpu.map_read(&read, graph.submit(&gpu)?.index)?;
        assert_eq!(&*view, bytemuck::cast_slice::<_, u8>(&[10u32, 11, 12, 13]));
        Ok(())
    }

    #[test]
    fn unmapped_upload_is_a_fault() -> Result<()> {
        let gpu = Gpu::headless()?;
        let mut graph = Graph::new(&gpu, 0)?;
        let mut storage = Storage::new(&gpu, 4, BufferUsages::empty())?;
        let mut uploads = Uploads::new(&gpu, 5)?;
        // Reproduce an unusable page without depending on callback timing.
        let page = gpu.device.create_buffer(&BufferDescriptor {
            label: None,
            size: 8,
            usage: BufferUsages::COPY_SRC | BufferUsages::MAP_WRITE,
            mapped_at_creation: false,
        });
        uploads.0[0].free.lock().expect("upload pool").push((page, 0));
        assert!(storage.write(&gpu, &mut graph.encoder, &mut uploads, 0, &[1u32]).is_err());
        storage.write(&gpu, &mut graph.encoder, &mut uploads, 0, &[7u32])?;
        uploads.finish(&graph.encoder);
        graph.submit(&gpu)?.wait(&gpu)?;
        assert_eq!(uploads.0[0].free.lock().expect("upload pool").len(), 1);
        Ok(())
    }
    #[test]
    fn faults_and_pool() -> Result<()> {
        let _counters = graph::ONE_AT_A_TIME.lock();
        let gpu = Gpu::headless()?;
        assert!(Graph::new(&gpu, 3000).is_err());
        let most = gpu.device.limits().max_storage_buffer_binding_size;
        assert!(Storage::new(&gpu, most + 1, BufferUsages::empty()).is_err());
        let mut graph = Graph::new(&gpu, 1)?;
        let request = |graph: &mut Graph, width| {
            graph.transient(
                &gpu,
                Extent3d { width, height: 4, depth_or_array_layers: 1 },
                HDR,
                1,
                TextureUsages::RENDER_ATTACHMENT,
            )
        };
        assert!(request(&mut graph, 0).is_err());
        // A 4x4 fast clear can begin and end on the same D3D12 timestamp tick.
        // Include an MSAA resolve so the timed pass does measurable work.
        let target = Target::new(&gpu, 256, 256, 4)?;
        let mut first = None;
        let mut saved = None;
        for i in 0..10 {
            if i % 2 == 0 {
                request(&mut graph, 8)?;
            }
            let view = request(&mut graph, 16)?;
            assert_eq!(&*saved.get_or_insert_with(|| view.texture().clone()), view.texture());
            drop(graph.render("clear", &[Some(target.color_attachment(Color::BLACK))], None));
            let frame = graph.submit(&gpu)?;
            if i == 0 {
                first = Some(frame);
            }
        }
        if gpu.features.contains(Features::TIMESTAMP_QUERY) {
            let mut f = first.expect("first submission");
            gpu.wait(f.index.clone())?;
            let now = f.try_timings(&gpu)?;
            gpu.wait(graph.submit(&gpu)?.index)?;
            let t = now.or(f.try_timings(&gpu)?).expect("asynchronous timing");
            assert_eq!(t.passes[0].0, "clear");
            assert!(t.span_ms > 0.);
        }
        let _bad = gpu.device.create_buffer(&BufferDescriptor {
            label: None,
            size: 4,
            usage: BufferUsages::empty(),
            mapped_at_creation: false,
        });
        assert!(graph.submit(&gpu).is_err());
        let mut storage = Storage::new(&gpu, 4, BufferUsages::empty())?;
        let mut uploads = Uploads::new(&gpu, 256)?;
        gpu.device.destroy();
        assert_eq!(storage.write(&gpu, &mut graph.encoder, &mut uploads, 0, &[1u32]).unwrap_err().cause, DEVICE_LOST);
        assert!(Target::new(&gpu, 4, 4, 1).is_err());
        assert!(Pipelines::default().reload(&gpu).is_err());
        Ok(())
    }
}

#[cfg(test)]
mod reuse_tests {
    use super::*;
    #[test]
    fn a_failed_upload_reports_the_device_error_once() -> Result<()> {
        let gpu = Gpu::headless()?;
        let memory = fault("Out of Memory");
        gpu.errors.lock().unwrap().first = Some(memory.clone());
        let staging = Fault::new("Cannot stage the frame uniforms");
        assert_eq!(gpu.failure(staging.clone()), memory);
        assert_eq!(gpu.failure(staging.clone()), staging);
        Ok(())
    }

    #[test]
    fn read_after_reuse_and_submission_with_an_older_error() -> Result<()> {
        let gpu = Gpu::headless()?;
        let staging = gpu.device.create_buffer(&BufferDescriptor {
            label: None,
            size: 4,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let index = gpu.submit(gpu.device.create_command_encoder(&Default::default()))?;
        let source = initialized(&gpu, "value", &7u32.to_le_bytes(), BufferUsages::COPY_SRC)?;
        let mut next = gpu.device.create_command_encoder(&Default::default());
        next.copy_buffer_to_buffer(&source, 0, &staging, 0, 4);
        gpu.errors.lock().unwrap().first = Some(Fault::new("unrelated"));
        assert_eq!(gpu.submit(next).unwrap_err().cause, "unrelated");
        let bytes = gpu.map_read(&staging, index)?;
        assert_eq!(&*bytes, &7u32.to_le_bytes());
        Ok(())
    }

    /// Each poll can take what the other waits for.
    #[test]
    fn two_threads_read_at_once() -> Result<()> {
        let gpu = Gpu::headless()?;
        let read = |first: u32| -> Result<()> {
            for value in first..first + 300 {
                let source = initialized(&gpu, "value", &value.to_le_bytes(), BufferUsages::COPY_SRC)?;
                let staging = gpu.device.create_buffer(&BufferDescriptor {
                    label: None,
                    size: 4,
                    usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                encoder.copy_buffer_to_buffer(&source, 0, &staging, 0, 4);
                let index = gpu.submit(encoder)?;
                assert_eq!(&*gpu.map_read(&staging, index)?, &value.to_le_bytes());
            }
            Ok(())
        };
        std::thread::scope(|scope| {
            let other = scope.spawn(|| read(1000));
            read(0).and(other.join().unwrap())
        })
    }
}
