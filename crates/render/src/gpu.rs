//! The graphics card: device, small helpers, and a timer for every pass.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Instant;

use bytemuck::{NoUninit, Pod};
use wgpu::util::DeviceExt;

/// Color of the picture before tone mapping, and most other things with a wide range.
pub const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Bytes that a pass may set right before a draw or dispatch.
pub const IMMEDIATES: u32 = 64;

pub struct Gpu {
    pub device: wgpu::Device,
    /// Only through [`Self::queue`].
    queue: wgpu::Queue,
    sender: Sender,
    pub name: String,
    pub(crate) cache: Option<wgpu::PipelineCache>,
}

#[derive(Debug)]
pub struct Unsupported(pub String);

impl std::fmt::Display for Unsupported {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "This graphics card or its driver can't run the game: {}", self.0)
    }
}

impl std::error::Error for Unsupported {}

impl Gpu {
    /// Starts the best card. `window` gives the surface to draw on, if there is one.
    pub fn new<'w>(window: Option<wgpu::SurfaceTarget<'w>>) -> Result<(Self, Option<(wgpu::Surface<'w>, wgpu::Adapter)>), Unsupported> {
        let mut about = wgpu::InstanceDescriptor::new_without_display_handle();
        about.backends = wgpu::Backends::VULKAN;
        // Otherwise the card looks at each list that it has made for itself before it draws it. Our shaders never write
        // more into one than it has room for, see `cull.wgsl`, `scatter.wgsl` and `grass_blades.wgsl`.
        about.flags -= wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL;
        let instance = wgpu::Instance::new(about);
        let surface = window.map(|window| instance.create_surface(window)).transpose();
        let surface = surface.map_err(|error| Unsupported(error.to_string()))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface.as_ref(),
            ..Default::default()
        }))
        .map_err(|error| Unsupported(error.to_string()))?;

        let needed = wgpu::Features::TIMESTAMP_QUERY
            | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
            | wgpu::Features::MULTI_DRAW_INDIRECT_COUNT
            | wgpu::Features::INDIRECT_FIRST_INSTANCE
            | wgpu::Features::TEXTURE_COMPRESSION_BC
            | wgpu::Features::TEXTURE_BINDING_ARRAY
            | wgpu::Features::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING
            | wgpu::Features::PARTIALLY_BOUND_BINDING_ARRAY
            | wgpu::Features::FLOAT32_FILTERABLE
            | wgpu::Features::TEXTURE_FORMAT_16BIT_NORM
            | wgpu::Features::RG11B10UFLOAT_RENDERABLE
            | wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
            | wgpu::Features::DEPTH_CLIP_CONTROL
            | wgpu::Features::SHADER_EARLY_DEPTH_TEST
            | wgpu::Features::IMMEDIATES;
        let missing = needed - adapter.features();
        if !missing.is_empty() {
            return Err(Unsupported(format!("it lacks {missing}")));
        }
        let cache = adapter.features() & wgpu::Features::PIPELINE_CACHE;
        let most = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("game"),
            required_features: needed | cache,
            required_limits: wgpu::Limits {
                max_buffer_size: most.max_buffer_size.min(2 << 30),
                max_storage_buffer_binding_size: most.max_storage_buffer_binding_size.min(2 << 30),
                max_texture_dimension_2d: 16384,
                max_binding_array_elements_per_shader_stage: 256,
                max_sampled_textures_per_shader_stage: 64,
                max_storage_buffers_per_shader_stage: 16,
                max_storage_textures_per_shader_stage: 8,
                max_compute_workgroup_storage_size: 32768,
                max_immediate_size: IMMEDIATES,
                max_color_attachment_bytes_per_sample: 64,
                ..wgpu::Limits::default()
            },
            memory_hints: wgpu::MemoryHints::Performance,
            ..Default::default()
        }))
        .map_err(|error| Unsupported(error.to_string()))?;
        let info = adapter.get_info();
        let gpu = Self { cache: pipeline_cache(&device, &info), name: info.name, device, queue, sender: Sender::new() };
        Ok((gpu, surface.map(|surface| (surface, adapter))))
    }

    /// Waits until the last frame is sent.
    pub fn settle(&self) {
        self.sender.settle();
    }

    /// What the card gets to do. Whatever is written belongs to the next commands that are sent, so a frame that is still
    /// on its way goes first.
    pub fn queue(&self) -> &wgpu::Queue {
        self.sender.settle();
        &self.queue
    }

    /// Sends a frame, and then does `after`, without waiting for it. Much of the work on a frame is only done when it is
    /// sent, and the game can go on with the next one meanwhile.
    pub fn send(&self, encoder: wgpu::CommandEncoder, after: impl FnOnce(&wgpu::Queue) + Send + 'static) {
        let (device, queue) = (self.device.clone(), self.queue.clone());
        self.sender.start(Box::new(move || {
            queue.submit([encoder.finish()]);
            after(&queue);
            // Says what the card has done since then, and it only fails if the card is gone.
            let _ = device.poll(wgpu::PollType::Poll);
        }));
    }

    /// Milliseconds that it took to send the last frame.
    pub fn sending(&self) -> f32 {
        self.sender.settle();
        f32::from_bits(self.sender.took.load(Ordering::Relaxed))
    }

    /// Compiled pipelines are kept between runs, so the second start is quick.
    pub fn keep_cache(&self) {
        let Some(data) = self.cache.as_ref().and_then(|cache| cache.get_data()) else { return };
        let path = cache_file();
        let fresh = path.with_extension("new");
        // A cache that can't be written only costs time at the next start.
        let _ = path.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&fresh, data).and_then(|()| std::fs::rename(&fresh, &path));
    }

    pub fn wait(&self) {
        self.sender.settle();
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("the graphics card stopped");
    }

    pub fn encoder(&self, label: &str) -> wgpu::CommandEncoder {
        self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) })
    }

    pub fn buffer(&self, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: size.next_multiple_of(16).max(16),
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub fn filled<T: NoUninit>(&self, label: &str, data: &[T], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        if data.is_empty() {
            return self.buffer(label, 64, usage);
        }
        self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(data),
            usage: usage | wgpu::BufferUsages::COPY_DST,
        })
    }

    pub fn write<T: NoUninit>(&self, buffer: &wgpu::Buffer, data: &[T]) {
        if !data.is_empty() {
            self.queue().write_buffer(buffer, 0, bytemuck::cast_slice(data));
        }
    }

    /// Writes from so many bytes on.
    pub fn write_at<T: NoUninit>(&self, buffer: &wgpu::Buffer, start: u64, data: &[T]) {
        self.queue().write_buffer(buffer, start, bytemuck::cast_slice(data));
    }

    pub fn texture(&self, label: &str, size: [u32; 2], format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> Texture {
        self.texture_with(label, [size[0], size[1], 1], 1, wgpu::TextureDimension::D2, format, usage)
    }

    pub fn texture_with(
        &self,
        label: &str,
        size: [u32; 3],
        mips: u32,
        dimension: wgpu::TextureDimension,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> Texture {
        self.texture_from(label, size, mips, dimension, format, usage, 1)
    }

    /// One picture with several samples for each pixel.
    pub fn texture_of(
        &self,
        label: &str,
        size: [u32; 2],
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
        samples: u32,
    ) -> Texture {
        self.texture_from(label, [size[0], size[1], 1], 1, wgpu::TextureDimension::D2, format, usage, samples)
    }

    #[allow(clippy::too_many_arguments)]
    fn texture_from(
        &self,
        label: &str,
        size: [u32; 3],
        mips: u32,
        dimension: wgpu::TextureDimension,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
        samples: u32,
    ) -> Texture {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: size[0].max(1), height: size[1].max(1), depth_or_array_layers: size[2].max(1) },
            mip_level_count: mips,
            sample_count: samples,
            dimension,
            format,
            usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Texture { texture, view }
    }

    /// Fills one mip level of a texture, layer by layer.
    pub fn upload(&self, texture: &wgpu::Texture, mip: u32, layer: u32, size: [u32; 2], bytes: &[u8]) {
        let format = texture.format();
        let block = format.block_copy_size(None).expect("a plain format");
        let (wide, high) = format.block_dimensions();
        self.queue().write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: mip,
                origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size[0].div_ceil(wide) * block),
                rows_per_image: Some(size[1].div_ceil(high)),
            },
            wgpu::Extent3d { width: size[0].next_multiple_of(wide), height: size[1].next_multiple_of(high), depth_or_array_layers: 1 },
        );
    }

    /// Fills a part of a layer of a texture without mips, from a corner on.
    pub fn upload_part(&self, texture: &wgpu::Texture, layer: u32, [x, y]: [u32; 2], [width, height]: [u32; 2], bytes: &[u8]) {
        let pixel = texture.format().block_copy_size(None).expect("a plain format");
        self.queue().write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: layer },
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * pixel), rows_per_image: None },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
    }

    pub fn sampler(&self, address: wgpu::AddressMode, filter: wgpu::FilterMode, anisotropy: u16) -> wgpu::Sampler {
        self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: None,
            address_mode_u: address,
            address_mode_v: address,
            address_mode_w: address,
            mag_filter: filter,
            min_filter: filter,
            mipmap_filter: match filter {
                wgpu::FilterMode::Linear => wgpu::MipmapFilterMode::Linear,
                wgpu::FilterMode::Nearest => wgpu::MipmapFilterMode::Nearest,
            },
            anisotropy_clamp: anisotropy,
            ..Default::default()
        })
    }

    /// Reads a buffer back. This waits for the card, so it is only for tools.
    pub fn read<T: Pod>(&self, buffer: &wgpu::Buffer, count: usize) -> Vec<T> {
        let size = (count * size_of::<T>()) as u64;
        let copy = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read back"),
            size: size.next_multiple_of(4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.encoder("read back");
        encoder.copy_buffer_to_buffer(buffer, 0, &copy, 0, size.next_multiple_of(4));
        self.queue().submit([encoder.finish()]);
        copy.slice(..).map_async(wgpu::MapMode::Read, |_| ());
        self.wait();
        let bytes = copy.slice(..).get_mapped_range().expect("mapped");
        bytemuck::pod_collect_to_vec(&bytes[..size as usize])
    }
}

/// Sends frames on a thread of its own, one at a time.
struct Sender {
    jobs: mpsc::Sender<Box<dyn FnOnce() + Send>>,
    done: Mutex<mpsc::Receiver<()>>,
    /// Whether nobody has waited for the last one yet.
    busy: AtomicBool,
    /// Milliseconds of the last one, as bits.
    took: Arc<AtomicU32>,
}

impl Sender {
    fn new() -> Self {
        let (jobs, all) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
        let (tell, done) = mpsc::channel();
        let took = Arc::new(AtomicU32::new(0));
        let time = took.clone();
        let work = move || {
            for job in all {
                let start = Instant::now();
                job();
                time.store((start.elapsed().as_secs_f32() * 1000.0).to_bits(), Ordering::Relaxed);
                if tell.send(()).is_err() {
                    break;
                }
            }
        };
        std::thread::Builder::new().name("frames".into()).spawn(work).expect("a thread");
        Self { jobs, done: Mutex::new(done), busy: AtomicBool::new(false), took }
    }

    fn start(&self, job: Box<dyn FnOnce() + Send>) {
        self.settle();
        self.busy.store(true, Ordering::Release);
        self.jobs.send(job).expect("the thread that sends frames stopped");
    }

    /// Waits until the last one is done. It costs nothing if there is none.
    fn settle(&self) {
        if self.busy.load(Ordering::Acquire) {
            let done = self.done.lock().expect("nobody stops while waiting");
            if self.busy.load(Ordering::Acquire) {
                done.recv().expect("the thread that sends frames stopped");
                self.busy.store(false, Ordering::Release);
            }
        }
    }
}

fn cache_file() -> std::path::PathBuf {
    let home = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("XDG_CACHE_HOME"));
    let folder = home.map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    folder.join("DragonMMO").join("pipelines.bin")
}

fn pipeline_cache(device: &wgpu::Device, info: &wgpu::AdapterInfo) -> Option<wgpu::PipelineCache> {
    if !device.features().contains(wgpu::Features::PIPELINE_CACHE) {
        return None;
    }
    let _ = wgpu::util::pipeline_cache_key(info)?;
    let data = std::fs::read(cache_file()).ok();
    // SAFETY: The data comes from `get_data`. With `fallback`, a file from another card or driver
    // is recognised by its header and ignored.
    Some(unsafe {
        device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor { label: Some("pipelines"), data: data.as_deref(), fallback: true })
    })
}

#[derive(Clone)]
pub struct Texture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

impl Texture {
    pub fn mip(&self, level: u32) -> wgpu::TextureView {
        self.texture.create_view(&wgpu::TextureViewDescriptor { base_mip_level: level, mip_level_count: Some(1), ..Default::default() })
    }

    pub fn layer(&self, layer: u32) -> wgpu::TextureView {
        self.texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2),
            base_array_layer: layer,
            array_layer_count: Some(1),
            ..Default::default()
        })
    }

    pub fn size(&self) -> [u32; 2] {
        [self.texture.width(), self.texture.height()]
    }
}

const MOST_TIMES: u32 = 64;
const WAITING: usize = 4;

/// Measures how long the card works on each pass. Results arrive a few frames later.
pub struct Timers {
    marks: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    waiting: Vec<Waiting>,
    names: Vec<&'static str>,
    /// Milliseconds of each pass, in order, averaged over some frames.
    pub times: Vec<(&'static str, f32)>,
    /// The same for the last measured frame alone.
    pub last: Vec<(&'static str, f32)>,
    /// The scale that this frame was drawn with.
    pub scale: f32,
    /// How many frames were measured so far.
    pub measured: u32,
    period: f32,
}

struct Waiting {
    buffer: wgpu::Buffer,
    names: Vec<&'static str>,
    scale: f32,
    ready: Arc<AtomicBool>,
    busy: bool,
}

impl Timers {
    pub fn new(gpu: &Gpu) -> Self {
        let size = u64::from(MOST_TIMES) * 8;
        let waiting = (0..WAITING).map(|_| Waiting {
            buffer: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("times"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
            names: Vec::new(),
            scale: 0.0,
            ready: Arc::new(AtomicBool::new(false)),
            busy: false,
        });
        Self {
            marks: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("times"),
                ty: wgpu::QueryType::Timestamp,
                count: MOST_TIMES,
            }),
            resolved: gpu.buffer("times", size, wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            waiting: waiting.collect(),
            names: Vec::new(),
            times: Vec::new(),
            last: Vec::new(),
            scale: 0.0,
            measured: 0,
            period: gpu.queue().get_timestamp_period(),
        }
    }

    pub fn begin(&mut self, encoder: &mut wgpu::CommandEncoder) {
        self.names.clear();
        encoder.write_timestamp(&self.marks, 0);
    }

    /// Everything since the last mark counts as `name`.
    pub fn mark(&mut self, encoder: &mut wgpu::CommandEncoder, name: &'static str) {
        if (self.names.len() as u32) < MOST_TIMES - 1 {
            self.names.push(name);
            encoder.write_timestamp(&self.marks, self.names.len() as u32);
        }
    }

    /// Call it before the commands are sent, with the scale of the picture. Returns which buffer to wait for, if one is free.
    pub fn finish(&mut self, encoder: &mut wgpu::CommandEncoder, scale: f32) -> Option<usize> {
        let count = self.names.len() as u32 + 1;
        encoder.resolve_query_set(&self.marks, 0..count, &self.resolved, 0);
        let slot = self.waiting.iter().position(|waiting| !waiting.busy)?;
        let waiting = &mut self.waiting[slot];
        encoder.copy_buffer_to_buffer(&self.resolved, 0, &waiting.buffer, 0, u64::from(count) * 8);
        waiting.names.clone_from(&self.names);
        waiting.scale = scale;
        waiting.busy = true;
        waiting.ready.store(false, Ordering::Relaxed);
        Some(slot)
    }

    /// What to do right after the commands were sent, with what [`Self::finish`] said.
    pub fn ask(&self, sent: Option<usize>) -> impl FnOnce() + Send + 'static {
        let asked = sent.map(|slot| (self.waiting[slot].buffer.clone(), self.waiting[slot].ready.clone()));
        move || {
            if let Some((buffer, ready)) = asked {
                buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| ready.store(result.is_ok(), Ordering::Release));
            }
        }
    }

    /// Takes the times that have arrived.
    pub fn collect(&mut self) {
        for slot in 0..self.waiting.len() {
            let waiting = &mut self.waiting[slot];
            if !waiting.busy || !waiting.ready.load(Ordering::Acquire) {
                continue;
            }
            if let Ok(bytes) = waiting.buffer.slice(..).get_mapped_range() {
                let marks: Vec<u64> = bytemuck::pod_collect_to_vec(&bytes[..(waiting.names.len() + 1) * 8]);
                let spans = marks.windows(2).map(|pair| pair[1].saturating_sub(pair[0]) as f32 * self.period / 1e6);
                self.last = waiting.names.iter().copied().zip(spans).collect();
                self.scale = waiting.scale;
                self.measured = self.measured.wrapping_add(1);
            }
            waiting.buffer.unmap();
            waiting.busy = false;
            let same = self.times.iter().map(|time| time.0).eq(self.last.iter().map(|time| time.0));
            if same {
                for (time, last) in self.times.iter_mut().zip(&self.last) {
                    time.1 += (last.1 - time.1) * 0.05;
                }
            } else {
                self.times.clone_from(&self.last);
            }
        }
    }
}
