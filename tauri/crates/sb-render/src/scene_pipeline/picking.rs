use sb_io::Matrix4x4;
use wgpu::{ColorTargetState, CommandEncoder, RenderPass, TextureFormat, TextureUsages, TextureView};

use super::target::{attachment, depth_attachment, texture};
use super::view_group::buffer;
use super::DEPTH_FORMAT;
use crate::gpu_core::{Gpu, OutOfMemory};
use crate::scene_core::SelectableId;

/// Two numbers: the [entity](crate::scene_core::RenderableId::entity), and how many pixels it may be away from the cursor to
/// be clicked. That is 0 for surfaces and up to [`PICKING_REACH`] for thin lines.
pub const PICKING_FORMAT: TextureFormat = TextureFormat::Rg32Uint;

pub const PICKING_REACH: u32 = 4;

/// The targets of a pipeline for picking. Its depth is [`depth_state(true)`](super::depth_state).
pub fn picking_targets() -> Vec<Option<ColorTargetState>> {
    vec![Some(PICKING_FORMAT.into())]
}

/// Which of the two sets of a scene a click can hit
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickFrom {
    All,
    Overlay,
}

/// What is under the cursor
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picked {
    /// `None` if it can't be selected
    pub selects: Option<SelectableId>,
    /// From 0, the farthest, to 1
    pub depth: f32,
}

const SIDE: u32 = 2 * PICKING_REACH + 1;
/// Rows are copied with a multiple of this
const ROW: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
/// Of the numbers, and then of the depth
const BYTES: u64 = (ROW * SIDE) as u64 * 2;

/// A small picture around the cursor. The C# has every shader compare its pixel with the cursor and write to a buffer, where
/// two pixels that are drawn at once can come between each other.
pub(super) struct Picking {
    entities: TextureView,
    depth: TextureView,
    bytes: wgpu::Buffer,
}

impl Picking {
    pub fn new(gpu: &Gpu) -> Result<Self, OutOfMemory> {
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
        let make = |format| {
            texture(gpu, "picking", [SIDE; 2], format, usage).ok_or_else(|| OutOfMemory {
                label: "picking".to_owned(),
                wanted: BYTES,
                limit: gpu.device.limits().max_buffer_size,
            })
        };
        Ok(Self {
            entities: make(PICKING_FORMAT)?,
            depth: make(DEPTH_FORMAT)?,
            bytes: buffer(gpu, "picking", BYTES, wgpu::BufferUsages::COPY_SRC)?,
        })
    }

    /// Begins a pass where the picture of the camera is moved so that `cursor` is in the middle. Shaders draw as always, but
    /// their pixels are counted from another place.
    pub fn begin<'e>(&self, encoder: &'e mut CommandEncoder, cursor: [i32; 2], size: [u32; 2]) -> RenderPass<'e> {
        let nothing = wgpu::Color { r: f64::from(u32::MAX), g: 0.0, b: 0.0, a: 0.0 };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("picking"),
            color_attachments: &[Some(attachment(&self.entities, Some(nothing)))],
            depth_stencil_attachment: Some(depth_attachment(&self.depth, true)),
            ..Default::default()
        });
        let [x, y] = cursor.map(|cursor| PICKING_REACH as f32 - cursor as f32);
        pass.set_viewport(x, y, size[0] as f32, size[1] as f32, 0.0, 1.0);
        pass
    }

    pub fn copy(&self, encoder: &mut CommandEncoder) {
        for (number, texture) in [&self.entities, &self.depth].into_iter().enumerate() {
            let texture = texture.texture();
            let layout = wgpu::TexelCopyBufferLayout {
                offset: number as u64 * BYTES / 2,
                bytes_per_row: Some(ROW),
                rows_per_image: None,
            };
            let to = wgpu::TexelCopyBufferInfo { buffer: &self.bytes, layout };
            encoder.copy_texture_to_buffer(texture.as_image_copy(), to, texture.size());
        }
    }

    pub fn bytes(&self) -> (&wgpu::Buffer, std::ops::Range<u64>) {
        (&self.bytes, 0..BYTES)
    }
}

/// The nearest entity of those that reach the cursor, and its depth
pub(super) fn nearest(bytes: &[u8]) -> Option<(u32, f32)> {
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let (entities, depths) = (0, BYTES as usize / 2);
    let pixels = (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y)));
    let hits = pixels.filter_map(|(x, y)| {
        let row = (y * ROW) as usize;
        let at = entities + row + x as usize * 8;
        let (entity, reach) = (word(at), word(at + 4));
        let away = x.abs_diff(PICKING_REACH).max(y.abs_diff(PICKING_REACH));
        let depth = f32::from_bits(word(depths + row + x as usize * 4));
        (entity != u32::MAX && away <= reach).then_some((entity, depth, away))
    });
    let best = hits.max_by(|a, b| a.1.total_cmp(&b.1).then(b.2.cmp(&a.2)));
    best.map(|(entity, depth, _)| (entity, depth))
}

/// From the world to the small picture, to leave out what isn't near the cursor
pub(super) fn around(view_projection: &Matrix4x4, cursor: [i32; 2], size: [u32; 2]) -> Matrix4x4 {
    let [(x, scale_x), (y, scale_y)] = [0, 1].map(|axis| {
        // The middle of the pixel, from -1 to 1
        let middle = (cursor[axis] as f32 + 0.5) * 2.0 / size[axis] as f32 - 1.0;
        (middle, size[axis] as f32 / SIDE as f32)
    });
    let mut zoom = Matrix4x4::IDENTITY;
    (zoom.m11, zoom.m22) = (scale_x, scale_y);
    // Pixels are counted downwards
    (zoom.m41, zoom.m42) = (-x * scale_x, y * scale_y);
    *view_projection * zoom
}
