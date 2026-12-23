use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sb_core::app_host::crash::guarded;
use wgpu::{Backend, Backends, DeviceType, DownlevelFlags, Features, InstanceFlags, Limits};

/// What the 3D view can't do without. The C# asks for more: 16-bit storage and 64-bit integers, which only its own shaders
/// needed.
const REQUIRED: Features = Features::TEXTURE_BINDING_ARRAY
    .union(Features::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING)
    .union(Features::INDIRECT_FIRST_INSTANCE)
    .union(Features::RG11B10UFLOAT_RENDERABLE);

/// Used where the card has it. Ask [`Gpu::has`] before relying on one.
const OPTIONAL: Features = Features::PARTIALLY_BOUND_BINDING_ARRAY
    .union(Features::TEXTURE_COMPRESSION_BC)
    .union(Features::TEXTURE_COMPRESSION_BC_SLICED_3D)
    .union(Features::TEXTURE_FORMAT_16BIT_NORM)
    .union(Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
    .union(Features::FLOAT32_FILTERABLE)
    .union(Features::DEPTH_CLIP_CONTROL)
    .union(Features::SHADER_BARYCENTRICS)
    .union(Features::MULTI_DRAW_INDIRECT_COUNT)
    .union(Features::TIMESTAMP_QUERY)
    .union(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);

const REQUIRED_FLAGS: DownlevelFlags = DownlevelFlags::COMPUTE_SHADERS
    .union(DownlevelFlags::FRAGMENT_WRITABLE_STORAGE)
    .union(DownlevelFlags::INDIRECT_EXECUTION)
    .union(DownlevelFlags::BASE_VERTEX)
    .union(DownlevelFlags::INDEPENDENT_BLEND)
    .union(DownlevelFlags::VERTEX_STORAGE)
    .union(DownlevelFlags::FRAGMENT_STORAGE);

/// Set 0 to 7, as in the C# shaders
const BIND_GROUPS: u32 = 8;
/// The C# tables of 2D, cube and 3D textures
const TABLE_TEXTURES: u32 = 32_768 + 500 + 2_048;
/// Colour, surface, indirect, reflection and glow are drawn at once, and count 8 bytes each
const COLOR_BYTES: u32 = 40;
/// The FLVER shader passes locations 0 to 18
const VARYINGS: u32 = 19;

#[derive(Debug, Clone, Copy)]
pub struct GpuOptions {
    pub backends: Backends,
    /// Check what is sent to the driver. Slow, so by default only in debug builds
    pub validation: bool,
}

impl Default for GpuOptions {
    /// `WGPU_BACKEND` (vulkan, dx12, metal) chooses the backend, to compare them or to get around a driver's fault
    fn default() -> Self {
        Self { backends: Backends::PRIMARY.with_env(), validation: cfg!(debug_assertions) }
    }
}

/// A graphics card that was found but can't be used, and why
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedGpu {
    pub name: String,
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum GpuError {
    #[error("No graphics card can draw the 3D view. It may be too old, or its driver out of date.{}", describe(.0))]
    NoneUsable(Vec<RejectedGpu>),
}

fn describe(rejected: &[RejectedGpu]) -> String {
    rejected.iter().map(|gpu| format!("\n{}: missing {}", gpu.name, gpu.missing.join(", "))).collect()
}

/// The graphics card everything is drawn with
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
    problems: Arc<Problems>,
    /// Larger buffers can't be made
    #[cfg(test)]
    pub(crate) largest_buffer: std::sync::atomic::AtomicU64,
    /// No texture can be made
    #[cfg(test)]
    pub(crate) no_textures: std::sync::atomic::AtomicBool,
    /// Features that the card is said not to have
    #[cfg(test)]
    pub(crate) hidden: Mutex<Features>,
}

#[derive(Default)]
struct Problems {
    lost: OnceLock<String>,
    errors: Mutex<Vec<String>>,
}

/// Errors kept by [`Gpu::errors`]
const MAX_ERRORS: usize = 50;

impl Problems {
    /// Logs an error the first time. The same mistake is usually made again in every frame.
    fn report(&self, error: String) {
        // Whatever is tried then fails too, and says nothing new
        if self.lost.get().is_some() {
            return;
        }
        let mut errors = self.errors.lock();
        if errors.len() < MAX_ERRORS && !errors.contains(&error) {
            tracing::error!("3D view: {error}");
            errors.push(error);
        }
    }
}

impl Gpu {
    /// Opens the best card that has all that is needed: discrete ones first, as the C# does, software last.
    pub fn open(options: GpuOptions) -> Result<Arc<Self>, GpuError> {
        // Without its check of indirect draws wgpu also ignores their first instance and base vertex on DX12. Elsewhere the
        // check is only a cost, of a third of a millisecond for 10,000 draws.
        let dx12 = (Backends::DX12, InstanceFlags::VALIDATION_INDIRECT_CALL);
        let others = (!Backends::DX12, InstanceFlags::empty());
        let mut adapters = Vec::new();
        for (backends, release) in [others, dx12] {
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            descriptor.backends = options.backends & backends;
            if descriptor.backends.is_empty() {
                continue;
            }
            descriptor.flags = if options.validation { InstanceFlags::debugging() } else { release }.with_env();
            let backends = descriptor.backends;
            adapters.extend(pollster::block_on(wgpu::Instance::new(descriptor).enumerate_adapters(backends)));
        }
        adapters.sort_by_key(|adapter| rank(&adapter.get_info()));

        let mut rejected = Vec::new();
        for adapter in adapters {
            let info = adapter.get_info();
            let missing = missing(adapter.features(), &adapter.limits(), adapter.get_downlevel_capabilities().flags);
            let reason = if missing.is_empty() {
                match open_device(&adapter) {
                    Ok((device, queue)) => return Ok(Arc::new(Self::new(device, queue, info))),
                    Err(error) => vec![error.to_string()],
                }
            } else {
                missing
            };
            rejected.push(RejectedGpu { name: format!("{} ({})", info.name, info.backend), missing: reason });
        }
        Err(GpuError::NoneUsable(rejected))
    }

    fn new(device: wgpu::Device, queue: wgpu::Queue, info: wgpu::AdapterInfo) -> Self {
        let problems = Arc::new(Problems::default());
        // Without a handler wgpu panics
        let handler = problems.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| handler.report(error.to_string())));
        let handler = problems.clone();
        device.set_device_lost_callback(move |reason, message| {
            // Nobody has to be told when it was asked for
            if reason != wgpu::DeviceLostReason::Destroyed {
                tracing::error!("The graphics card stopped answering: {message}");
            }
            let _ = handler.lost.set(message);
        });
        // Which of the two has the version depends on the backend
        let driver = [info.driver.as_str(), info.driver_info.as_str()].join(" ");
        tracing::info!("3D view: {} ({}, driver {})", info.name, info.backend, driver.trim());
        Self {
            device,
            queue,
            info,
            problems,
            #[cfg(test)]
            largest_buffer: u64::MAX.into(),
            #[cfg(test)]
            no_textures: false.into(),
            #[cfg(test)]
            hidden: Features::empty().into(),
        }
    }

    /// Whether a feature that not every card has can be used
    pub fn has(&self, feature: Features) -> bool {
        #[cfg(test)]
        if self.hidden.lock().intersects(feature) {
            return false;
        }
        self.device.features().contains(feature)
    }

    /// Why the card is gone, if it is: a crashed or updated driver, or one unplugged. Everything made with this `Gpu` is
    /// then dead, and a new one has to be opened.
    pub fn lost(&self) -> Option<&str> {
        self.problems.lost.get().map(String::as_str)
    }

    /// The distinct errors so far, the first [`MAX_ERRORS`]. Each is a mistake in the renderer or lack of memory.
    pub fn errors(&self) -> Vec<String> {
        self.problems.errors.lock().clone()
    }

    pub(crate) fn report(&self, error: String) {
        self.problems.report(error);
    }

    /// Waits until everything submitted so far is done. False if the card is gone. Use it instead of `device.poll`, which
    /// panics then.
    pub fn wait(&self) -> bool {
        self.poll(wgpu::PollType::wait_indefinitely())
    }

    /// As [`Gpu::wait`], for one submission. Other threads can go on submitting.
    pub fn wait_for(&self, submission: wgpu::SubmissionIndex) -> bool {
        self.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: None })
    }

    fn poll(&self, what: wgpu::PollType) -> bool {
        matches!(guarded(|| self.device.poll(what)), Some(Ok(_)))
    }

    /// Makes a buffer, or `None` when there is no memory for it.
    ///
    /// Only map it at creation if it has `MAP_WRITE`. For others wgpu adds a buffer to map, and gives up the whole card if
    /// there is no memory for that one.
    pub(crate) fn create_buffer(&self, descriptor: &wgpu::BufferDescriptor) -> Option<wgpu::Buffer> {
        #[cfg(test)]
        if descriptor.size > self.largest_buffer.load(std::sync::atomic::Ordering::SeqCst) {
            return None;
        }
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let buffer = self.device.create_buffer(descriptor);
        pollster::block_on(scope.pop()).is_none().then_some(buffer)
    }

    /// Makes a texture, or `None` when there is no memory for it.
    pub(crate) fn create_texture(&self, descriptor: &wgpu::TextureDescriptor) -> Option<wgpu::Texture> {
        #[cfg(test)]
        if self.no_textures.load(std::sync::atomic::Ordering::SeqCst) {
            return None;
        }
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let texture = self.device.create_texture(descriptor);
        pollster::block_on(scope.pop()).is_none().then_some(texture)
    }
}

/// Lower is better
fn rank(info: &wgpu::AdapterInfo) -> (u8, u8) {
    let kind = match info.device_type {
        DeviceType::DiscreteGpu => 0,
        DeviceType::IntegratedGpu => 1,
        DeviceType::VirtualGpu => 2,
        DeviceType::Other => 3,
        DeviceType::Cpu => 4,
    };
    // The C# program only has Vulkan, so that is what is known to work
    (kind, u8::from(info.backend == Backend::Dx12))
}

fn missing(features: Features, limits: &Limits, flags: DownlevelFlags) -> Vec<String> {
    let mut missing: Vec<String> = (REQUIRED - features).iter_names().map(|(name, _)| name.to_owned()).collect();
    missing.extend((REQUIRED_FLAGS - flags).iter_names().map(|(name, _)| name.to_owned()));
    let defaults = Limits::defaults();
    let needs = [
        ("bind groups", limits.max_bind_groups.into(), BIND_GROUPS.into()),
        ("textures in a table", limits.max_binding_array_elements_per_shader_stage.into(), TABLE_TEXTURES.into()),
        ("bytes of colour per pixel", limits.max_color_attachment_bytes_per_sample.into(), COLOR_BYTES.into()),
        ("values from vertex to pixel", limits.max_inter_stage_shader_variables.into(), VARYINGS.into()),
        ("bytes in a buffer", limits.max_buffer_size, defaults.max_buffer_size),
        ("bytes of storage", limits.max_storage_buffer_binding_size, defaults.max_storage_buffer_binding_size),
    ];
    missing.extend(
        needs
            .iter()
            .filter(|(_, has, needed)| has < needed)
            .map(|(what, has, needed)| format!("{needed} {what} (has {has})")),
    );
    missing
}

fn open_device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue), wgpu::RequestDeviceError> {
    let has = adapter.limits();
    let limits = Limits {
        max_bind_groups: BIND_GROUPS,
        max_binding_array_elements_per_shader_stage: TABLE_TEXTURES,
        max_color_attachment_bytes_per_sample: COLOR_BYTES,
        // How much a pass may bind, and how large. These cost nothing until used
        max_inter_stage_shader_variables: has.max_inter_stage_shader_variables,
        max_texture_dimension_1d: has.max_texture_dimension_1d,
        max_texture_dimension_2d: has.max_texture_dimension_2d,
        max_texture_dimension_3d: has.max_texture_dimension_3d,
        max_buffer_size: has.max_buffer_size,
        max_storage_buffer_binding_size: has.max_storage_buffer_binding_size,
        max_storage_buffers_per_shader_stage: has.max_storage_buffers_per_shader_stage,
        max_storage_buffers_in_vertex_stage: has.max_storage_buffers_in_vertex_stage,
        max_storage_buffers_in_fragment_stage: has.max_storage_buffers_in_fragment_stage,
        max_storage_textures_per_shader_stage: has.max_storage_textures_per_shader_stage,
        max_sampled_textures_per_shader_stage: has.max_sampled_textures_per_shader_stage,
        max_buffers_and_acceleration_structures_per_shader_stage: has
            .max_buffers_and_acceleration_structures_per_shader_stage,
        ..Limits::defaults()
    };
    let mut optional = OPTIONAL;
    if adapter.get_info().backend == Backend::Dx12 {
        // Such draws ignore their first instance there
        optional.remove(Features::MULTI_DRAW_INDIRECT_COUNT);
    }
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("3D view"),
        required_features: REQUIRED | (optional & adapter.features()),
        required_limits: limits,
        ..Default::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good_limits() -> Limits {
        Limits {
            max_bind_groups: BIND_GROUPS,
            max_binding_array_elements_per_shader_stage: TABLE_TEXTURES,
            max_color_attachment_bytes_per_sample: COLOR_BYTES,
            max_inter_stage_shader_variables: VARYINGS,
            ..Limits::defaults()
        }
    }

    #[test]
    fn says_what_a_card_lacks() {
        assert_eq!(missing(REQUIRED, &good_limits(), REQUIRED_FLAGS), Vec::<String>::new());

        let few = Limits { max_bind_groups: 4, ..good_limits() };
        let features = REQUIRED - Features::TEXTURE_BINDING_ARRAY;
        assert_eq!(
            missing(features, &few, REQUIRED_FLAGS - DownlevelFlags::VERTEX_STORAGE),
            ["TEXTURE_BINDING_ARRAY", "VERTEX_STORAGE", "8 bind groups (has 4)"]
        );
    }

    #[test]
    fn the_fastest_card_comes_first() {
        let best = [
            (DeviceType::DiscreteGpu, Backend::Vulkan),
            (DeviceType::DiscreteGpu, Backend::Dx12),
            (DeviceType::IntegratedGpu, Backend::Vulkan),
            (DeviceType::IntegratedGpu, Backend::Dx12),
            (DeviceType::VirtualGpu, Backend::Vulkan),
            (DeviceType::Other, Backend::Vulkan),
            (DeviceType::Cpu, Backend::Vulkan),
            (DeviceType::Cpu, Backend::Dx12),
        ];
        let mut cards = best;
        cards.reverse();
        cards.sort_by_key(|&(kind, backend)| rank(&wgpu::AdapterInfo::new(kind, backend)));
        assert_eq!(cards, best);
    }

    #[test]
    fn repeated_errors_are_reported_once() {
        let problems = Problems::default();
        for i in 0..1000 {
            problems.report(format!("error {}", i % 3));
        }
        assert_eq!(*problems.errors.lock(), ["error 0", "error 1", "error 2"]);
    }
}
