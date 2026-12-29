//! What the rest of the renderer is built on: the graphics card, memory shared by many meshes and materials, shaders and
//! pipelines.
//!
//! Any thread allocates from the pools and writes to its slots, at any time. The render thread first decides what the frame
//! draws, then calls [`BufferPool::update`] with the frame's encoder, and then records the draws. The other way round, a
//! mesh that a loading thread adds in between is drawn with what was in its slots before.
//!
//! A card can be lost at any time ([`Gpu::lost`]). Everything here then does nothing, without a panic, until all of it is
//! made again with a new [`Gpu`].

mod buffer_pool;
mod compute;
mod device;
mod free_list;
mod geometry_pool;
#[cfg(test)]
pub(crate) mod memory_tests;
#[cfg(test)]
mod pipeline_tests;
mod pipelines;
mod preprocess;
mod readback;
mod samplers;
mod shaders;
mod submission;

use sb_core::app_host::crash::guarded;

pub use buffer_pool::{BufferPool, BufferSlot, PoolStats};
pub use compute::ComputePass;
pub use device::{Gpu, GpuError, GpuOptions, RejectedGpu};
pub use free_list::FreeList;
pub use geometry_pool::{GeometryBuffers, GeometryPool, GeometrySlot};
pub use pipelines::{Constants, PipelineError, PipelineState, Pipelines, RenderPipelineDesc, VertexLayout};
pub use preprocess::{ShaderFile, ShaderFiles};
pub use readback::{read_buffer, read_texture, Image, ReadError};
pub use samplers::Samplers;
#[cfg(test)]
pub(crate) use shaders::layouts_of;
pub use shaders::{check_shader, Shader, ShaderError, ShaderKey, Shaders};
pub(crate) use submission::stop_waits_on_close;

/// The shader files of this package, for [`Shaders::new`]
pub const SHADERS: &[ShaderFile] = &[("FullScreen.wgsl", include_str!("shaders/FullScreen.wgsl"))];

type Callback = Box<dyn FnOnce() + Send>;

/// Calls all of them, also when one panics
fn call(gpu: &Gpu, callbacks: Vec<Callback>) {
    for callback in callbacks {
        if guarded(callback).is_none() {
            gpu.report("a callback panicked".to_owned());
        }
    }
}

/// Memory that can't be had: the graphics card is out of it, or has a limit
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("there is no video memory for {wanted} bytes of {label} (the card allows {limit} in one buffer)")]
pub struct OutOfMemory {
    pub label: String,
    pub wanted: u64,
    pub limit: u64,
}
