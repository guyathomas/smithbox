use std::sync::Arc;

use wgpu::{
    BlendState, ColorTargetState, ColorWrites, CompareFunction, DepthStencilState, Extent3d, RenderPass,
    RenderPassColorAttachment, RenderPassDepthStencilAttachment, Texture, TextureFormat, TextureUsages, TextureView,
};

use crate::gpu_core::Gpu;
use crate::presenter;

/// Depth is reversed: 1 is the nearest and 0 the farthest, for the scene, the overlay and shadows
pub const DEPTH_FORMAT: TextureFormat = TextureFormat::Depth32Float;

/// The constant of the scene's shaders that is true when they draw into the [`SceneTarget`], where they give linear light.
/// On the overlay they give colours as they are shown.
pub const LINEAR_OUTPUT: u16 = 97;

/// What the scene is drawn into. The first gets the light, and the others only what opaque models write for effects.
pub const SCENE_FORMATS: [TextureFormat; 5] = [
    // Linear light
    TextureFormat::Rgba16Float,
    // The surface. xy: the normal as an octahedron, z: roughness, or -1 where no model is, w: the largest channel of the
    // specular colour
    TextureFormat::Rgba16Float,
    // The light from around that the surface took, which ambient occlusion takes away again
    TextureFormat::Rg11b10Ufloat,
    // The reflection of the environment, which that of the screen replaces
    TextureFormat::Rg11b10Ufloat,
    // The light that the surface gives off itself
    TextureFormat::Rg11b10Ufloat,
];

/// The targets of a pipeline that draws into the scene. `writes_surface` is for shaders that give all five; others only have
/// the first.
pub fn scene_targets(blend: Option<BlendState>, writes_surface: bool) -> Vec<Option<ColorTargetState>> {
    let extra = if writes_surface { ColorWrites::ALL } else { ColorWrites::empty() };
    let target = |(number, format)| match number {
        0 => ColorTargetState { format, blend, write_mask: ColorWrites::ALL },
        _ => ColorTargetState { format, blend: None, write_mask: extra },
    };
    (0..).zip(SCENE_FORMATS).map(target).map(Some).collect()
}

/// The target of a pipeline that draws on the overlay
pub fn overlay_targets(blend: Option<BlendState>) -> Vec<Option<ColorTargetState>> {
    vec![Some(ColorTargetState { format: presenter::TARGET_FORMAT, blend, write_mask: ColorWrites::ALL })]
}

/// For drawing what is as near as what is there, or nearer
pub fn depth_state(writes: bool) -> DepthStencilState {
    DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(writes),
        depth_compare: Some(CompareFunction::GreaterEqual),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

/// What a viewport draws its scene into, all of one size. When that changes, there is another one.
pub struct SceneTarget {
    pub size: [u32; 2],
    /// In the order of [`SCENE_FORMATS`]
    colors: [TextureView; 5],
    pub depth: TextureView,
    depth_copies: [TextureView; 2],
    /// How many copies of the depth were made
    copied: u64,
    /// Made when it is first needed
    color_copy: Option<TextureView>,
}

impl SceneTarget {
    /// `None` without memory for it
    pub(super) fn new(gpu: &Arc<Gpu>, size: [u32; 2]) -> Option<Self> {
        let drawn = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC;
        let color = |number: usize| texture(gpu, "scene", size, SCENE_FORMATS[number], drawn);
        // wgpu makes the usage that a copy to a depth texture needs out of COPY_DST
        let copy = || {
            let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC | TextureUsages::COPY_DST;
            texture(gpu, "copy of the depth", size, DEPTH_FORMAT, usage)
        };
        Some(Self {
            size,
            colors: [color(0)?, color(1)?, color(2)?, color(3)?, color(4)?],
            depth: texture(gpu, "depth of the scene", size, DEPTH_FORMAT, drawn)?,
            depth_copies: [copy()?, copy()?],
            copied: 0,
            color_copy: None,
        })
    }

    /// With pictures of a test, in the order of [`SCENE_FORMATS`]
    #[cfg(test)]
    pub fn of(gpu: &Arc<Gpu>, colors: [TextureView; 5]) -> Self {
        let size = [colors[0].texture().width(), colors[0].texture().height()];
        Self { colors, ..Self::new(gpu, size).unwrap() }
    }

    /// With the depth of one frame or of more, the last of which is this one
    #[cfg(test)]
    pub fn with_depths(mut self, depths: &[TextureView]) -> Self {
        self.copied = depths.len() as u64;
        for (number, depth) in (1..).zip(depths) {
            self.depth_copies[number % 2] = depth.clone();
        }
        self
    }

    pub fn color(&self) -> &TextureView {
        &self.colors[0]
    }

    /// See [`SCENE_FORMATS`]
    pub fn surface(&self) -> &TextureView {
        &self.colors[1]
    }

    pub fn indirect(&self) -> &TextureView {
        &self.colors[2]
    }

    pub fn reflection(&self) -> &TextureView {
        &self.colors[3]
    }

    pub fn glow(&self) -> &TextureView {
        &self.colors[4]
    }

    /// The depth of what is opaque, as of this frame's copy
    pub fn depth_copy(&self) -> Option<&TextureView> {
        (self.copied > 0).then(|| &self.depth_copies[self.copied as usize % 2])
    }

    /// The one of the frame before, unless the size was another one then
    pub fn previous_depth_copy(&self) -> Option<&TextureView> {
        (self.copied > 1).then(|| &self.depth_copies[(self.copied as usize + 1) % 2])
    }

    pub(super) fn copy_depth(&mut self, encoder: &mut wgpu::CommandEncoder) {
        self.copied += 1;
        copy(encoder, &self.depth, &self.depth_copies[self.copied as usize % 2]);
    }

    /// `None` without memory for it
    pub(super) fn copy_color(&mut self, gpu: &Arc<Gpu>, encoder: &mut wgpu::CommandEncoder) -> Option<&TextureView> {
        if self.color_copy.is_none() {
            let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
            self.color_copy = texture(gpu, "copy of the scene", self.size, SCENE_FORMATS[0], usage);
        }
        let to = self.color_copy.as_ref()?;
        copy(encoder, &self.colors[0], to);
        Some(to)
    }

    /// Begins a pass that draws into all of it. With a `background` it is emptied before.
    /// To draw over all of the scene, without what is in front of it
    pub(crate) fn begin_without_depth<'e>(&self, encoder: &'e mut wgpu::CommandEncoder, label: &str) -> RenderPass<'e> {
        let attachments = [0, 1, 2, 3, 4].map(|number| Some(attachment(&self.colors[number], None)));
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &attachments,
            ..Default::default()
        })
    }

    pub(crate) fn begin<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        label: &str,
        background: Option<[f32; 3]>,
    ) -> RenderPass<'e> {
        let color = |[r, g, b, a]: [f64; 4]| wgpu::Color { r, g, b, a };
        let [r, g, b] = background.unwrap_or_default().map(f64::from);
        let black = color([0.0, 0.0, 0.0, 1.0]);
        let empty = [color([r, g, b, 1.0]), color([0.0, 0.0, -1.0, 0.0]), black, black, black];
        let attachments = [0, 1, 2, 3, 4].map(|number| {
            let clear = background.map(|_| empty[number]);
            Some(attachment(&self.colors[number], clear))
        });
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &attachments,
            depth_stencil_attachment: Some(depth_attachment(&self.depth, background.is_some())),
            ..Default::default()
        })
    }
}

pub(super) fn attachment(view: &TextureView, clear: Option<wgpu::Color>) -> RenderPassColorAttachment<'_> {
    let load = clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear);
    RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
    }
}

pub(crate) fn depth_attachment(view: &TextureView, clears: bool) -> RenderPassDepthStencilAttachment<'_> {
    let load = if clears { wgpu::LoadOp::Clear(0.0) } else { wgpu::LoadOp::Load };
    RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations { load, store: wgpu::StoreOp::Store }),
        stencil_ops: None,
    }
}

/// A texture with one level, or `None` without memory for it
pub(crate) fn texture(
    gpu: &Gpu,
    label: &str,
    size: [u32; 2],
    format: TextureFormat,
    usage: TextureUsages,
) -> Option<TextureView> {
    Some(texture_with_levels(gpu, label, size, 1, format, usage)?.create_view(&Default::default()))
}

/// `None` without memory for it
pub(crate) fn texture_with_levels(
    gpu: &Gpu,
    label: &str,
    [width, height]: [u32; 2],
    levels: u32,
    format: TextureFormat,
    usage: TextureUsages,
) -> Option<Texture> {
    gpu.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn copy(encoder: &mut wgpu::CommandEncoder, from: &TextureView, to: &TextureView) {
    let from = from.texture();
    encoder.copy_texture_to_texture(from.as_image_copy(), to.texture().as_image_copy(), from.size());
}
