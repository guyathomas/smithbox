use std::sync::Arc;

use wgpu::{
    BindGroup, BindGroupLayout, BindingType, Buffer, BufferBindingType, BufferUsages, ShaderStages, TextureFormat,
    TextureSampleType, TextureUsages, TextureView, TextureViewDimension,
};

use super::record::Record;
use super::target::texture;
use super::{LightingSet, SceneParams, DEPTH_FORMAT};
use crate::gpu_core::{Gpu, OutOfMemory};
use crate::scene_core::SceneResources;

/// The layout of group 0, the view, which all shaders of a scene have. Make it once for a graphics card.
pub struct ViewLayout {
    gpu: Arc<Gpu>,
    layout: BindGroupLayout,
    /// In place of textures that aren't there
    no_depth: TextureView,
    no_color: TextureView,
    no_volume: TextureView,
    no_clusters: Buffer,
}

/// The textures beside the params, all of them drawn in the frame itself, and the light clusters. `None` binds an empty one.
///
/// Whoever sets one also sets the field of [`SceneParams`] that says so.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewTextures {
    /// Of what is opaque, for what is drawn after it
    pub scene_depth: Option<TextureView>,
    /// Of all before the screen effects, for those
    pub scene_color: Option<TextureView>,
    pub shadow_map: Option<TextureView>,
    pub rain_map: Option<TextureView>,
    /// `Rgba16Float`, in three dimensions
    pub fog_volume: Option<TextureView>,
    /// Rows of 16 bytes, see [`LightClusters`](crate::lighting::LightClusters)
    pub light_clusters: Option<Buffer>,
}

impl ViewLayout {
    pub fn new(resources: &SceneResources) -> Result<Self, OutOfMemory> {
        let gpu = &resources.gpu;
        let buffer_type = |ty| BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let texture_2d = |sample_type| BindingType::Texture {
            sample_type,
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        };
        let color = TextureSampleType::Float { filterable: true };
        let types = [
            buffer_type(BufferBindingType::Uniform),
            buffer_type(BufferBindingType::Storage { read_only: true }),
            texture_2d(TextureSampleType::Depth),
            texture_2d(color),
            texture_2d(TextureSampleType::Depth),
            texture_2d(TextureSampleType::Depth),
            BindingType::Texture { sample_type: color, view_dimension: TextureViewDimension::D3, multisampled: false },
            buffer_type(BufferBindingType::Storage { read_only: true }),
        ];
        let entries: Vec<_> = (0..)
            .zip(types)
            .map(|(binding, ty)| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: ShaderStages::VERTEX_FRAGMENT | ShaderStages::COMPUTE,
                ty,
                count: None,
            })
            .collect();

        // wgpu fills them with zeros: the farthest depth, black, and nothing of the fog
        let no_memory = || out_of_memory(gpu, "an empty texture", 4);
        let empty = |format| {
            texture(gpu, "none", [1, 1], format, TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT)
        };
        let volume = gpu.create_texture(&wgpu::TextureDescriptor {
            label: Some("no volume"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Ok(Self {
            gpu: gpu.clone(),
            layout: resources.pipelines.layout("view", &entries),
            no_depth: empty(DEPTH_FORMAT).ok_or_else(no_memory)?,
            no_color: empty(TextureFormat::Rgba16Float).ok_or_else(no_memory)?,
            no_volume: volume.ok_or_else(no_memory)?.create_view(&Default::default()),
            no_clusters: buffer(gpu, "no light clusters", 16, BufferUsages::STORAGE)?,
        })
    }

    pub(crate) fn gpu(&self) -> &Arc<Gpu> {
        &self.gpu
    }

    /// Of group 0
    pub(crate) fn layout(&self) -> &BindGroupLayout {
        &self.layout
    }

    /// The groups of every pipeline that draws a renderable, for [`RenderPipelineDesc`](crate::gpu_core::RenderPipelineDesc)
    pub fn all(&self, resources: &SceneResources) -> Vec<BindGroupLayout> {
        resources.layouts(&self.layout)
    }
}

/// The lightings of a viewport, for all of its [`ViewGroup`]s
#[derive(Debug, Clone)]
pub struct LightingBuffer(Buffer);

impl LightingBuffer {
    pub fn new(gpu: &Gpu) -> Result<Self, OutOfMemory> {
        let size = LightingSet::SIZE * LightingSet::MAX as u64;
        buffer(gpu, "lightings", size, BufferUsages::STORAGE).map(Self)
    }

    pub fn write(&self, gpu: &Gpu, sets: &[LightingSet]) {
        let mut bytes = Vec::with_capacity(LightingSet::SIZE as usize * sets.len());
        sets.iter().take(LightingSet::MAX).for_each(|set| set.write(&mut bytes));
        gpu.queue.write_buffer(&self.0, 0, &bytes);
    }
}

/// Group 0 of one way to look at a scene: that of the camera, or of a pass that looks from elsewhere, such as from the sun
pub struct ViewGroup {
    params: Buffer,
    lighting: LightingBuffer,
    bound: ViewTextures,
    group: BindGroup,
}

impl ViewGroup {
    /// Without any textures, as a pass needs it that draws one of them
    pub fn new(layout: &ViewLayout, lighting: &LightingBuffer) -> Result<Self, OutOfMemory> {
        let params = buffer(&layout.gpu, "params of the scene", SceneParams::SIZE, BufferUsages::UNIFORM)?;
        let bound = ViewTextures::default();
        let group = bind(layout, &params, lighting, &bound);
        Ok(Self { params, lighting: lighting.clone(), bound, group })
    }

    /// For the next submit. All draws of that see the same params.
    pub fn write(&self, gpu: &Gpu, params: &SceneParams) {
        gpu.queue.write_buffer(&self.params, 0, &params.to_bytes());
    }

    /// The group with these textures
    pub fn with(&mut self, layout: &ViewLayout, textures: &ViewTextures) -> &BindGroup {
        if self.bound != *textures {
            self.group = bind(layout, &self.params, &self.lighting, textures);
            self.bound = textures.clone();
        }
        &self.group
    }

    /// The group as it was last asked for
    pub fn group(&self) -> &BindGroup {
        &self.group
    }
}

fn bind(layout: &ViewLayout, params: &Buffer, lighting: &LightingBuffer, textures: &ViewTextures) -> BindGroup {
    let view = |texture: &Option<TextureView>, none: &TextureView| texture.as_ref().unwrap_or(none).clone();
    let views = [
        view(&textures.scene_depth, &layout.no_depth),
        view(&textures.scene_color, &layout.no_color),
        view(&textures.shadow_map, &layout.no_depth),
        view(&textures.rain_map, &layout.no_depth),
        view(&textures.fog_volume, &layout.no_volume),
    ];
    let buffers = [params, &lighting.0].map(Buffer::as_entire_binding);
    let clusters = textures.light_clusters.as_ref().unwrap_or(&layout.no_clusters).as_entire_binding();
    let resources = buffers.into_iter().chain(views.iter().map(wgpu::BindingResource::TextureView)).chain([clusters]);
    let entries: Vec<_> =
        (0..).zip(resources).map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
    layout.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("view"),
        layout: &layout.layout,
        entries: &entries,
    })
}

pub(crate) fn buffer(gpu: &Gpu, label: &str, size: u64, usage: BufferUsages) -> Result<Buffer, OutOfMemory> {
    let descriptor = wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: usage | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    };
    gpu.create_buffer(&descriptor).ok_or_else(|| out_of_memory(gpu, label, size))
}

fn out_of_memory(gpu: &Gpu, label: &str, wanted: u64) -> OutOfMemory {
    OutOfMemory { label: label.to_owned(), wanted, limit: gpu.device.limits().max_buffer_size }
}
