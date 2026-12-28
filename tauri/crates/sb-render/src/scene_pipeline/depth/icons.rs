//! Visibility of region icons against the opaque depth buffer. A readback is in flight
//! for at most one frame at a time. No lock or device wait on the render thread.
use super::super::{PipelineError, SceneDraw};
use super::reduce::Reduction;
use crate::gpu_core::OutOfMemory;
use crate::scene_core::SceneResources;
use sb_io::Vector4;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use wgpu::{Buffer, BufferUsages};

pub const MAX_ICON_POINTS: usize = 4096;

pub struct IconOcclusion {
    reduction: Reduction,
    readback: Buffer,
    busy: Arc<AtomicBool>,
}

impl IconOcclusion {
    pub fn new(resources: &SceneResources) -> Result<Self, PipelineError> {
        let name = "IconOcclusion";
        let reduction = Reduction::new(resources, name, MAX_ICON_POINTS, (1 + MAX_ICON_POINTS) * 16)?;
        let size = MAX_ICON_POINTS as u64 * 4;
        let readback = resources
            .gpu
            .create_buffer(&wgpu::BufferDescriptor {
                label: Some(name),
                size,
                usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
            .ok_or_else(|| OutOfMemory {
                label: name.into(),
                wanted: size,
                limit: resources.gpu.device.limits().max_buffer_size,
            })?;
        Ok(Self { reduction, readback, busy: Default::default() })
    }

    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }

    /// Input xy is the fractional viewport position in the steady view, z is reversed depth,
    /// and w is the sample radius in texels. The callback receives one flag per point up to
    /// MAX_ICON_POINTS. Returns false for an empty request, a missing depth copy or a busy readback.
    pub fn test(
        &self,
        draw: &mut SceneDraw,
        points: &[Vector4],
        answer: impl FnOnce(Vec<bool>) + Send + 'static,
    ) -> bool {
        let Some(depth) = draw.target.depth_copy() else { return false };
        let count = points.len().min(MAX_ICON_POINTS);
        if count == 0 || self.busy.swap(true, Ordering::AcqRel) {
            return false;
        }
        let mut data = Vec::with_capacity((count + 1) * 16);
        data.extend([count as u32, 0, 0, 0].into_iter().flat_map(u32::to_le_bytes));
        // The depth copy follows temporal jitter. Convert clip-space displacement to texture coordinates.
        let [dx, dy] = draw.frame.jitter_offset();
        for p in &points[..count] {
            data.extend([p.x + dx * 0.5, p.y - dy * 0.5, p.z, p.w].into_iter().flat_map(f32::to_le_bytes));
        }
        self.reduction.dispatch(draw.resources, draw.encoder, depth, &data, [count as u32, 1, 1]);
        let bytes = count as u64 * 4;
        draw.encoder.copy_buffer_to_buffer(&self.reduction.result, 0, &self.readback, 0, bytes);
        let mapped = self.readback.clone();
        let busy = self.busy.clone();
        draw.encoder.map_buffer_on_submit(&self.readback, wgpu::MapMode::Read, 0..bytes, move |result| {
            let flags = if result.is_ok() {
                let flags = mapped
                    .get_mapped_range(0..bytes)
                    .ok()
                    .map(|values| values.as_chunks::<4>().0.iter().map(|v| u32::from_le_bytes(*v) != 0).collect());
                mapped.unmap();
                flags
            } else {
                None
            };
            // On a failed read keep the icons pickable. Do not let a newer result overtake
            // the callback currently publishing its visibility set.
            answer(flags.unwrap_or_else(|| vec![true; count]));
            busy.store(false, Ordering::Release);
        });
        true
    }
}
