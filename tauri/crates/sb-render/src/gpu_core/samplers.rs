use wgpu::{
    AddressMode, BindingType, FilterMode, MipmapFilterMode, SamplerBindingType, SamplerDescriptor, ShaderStages,
};

use super::Gpu;

/// The samplers every material shader uses: binding 0 linear, 1 linear and anisotropic, both repeating, and 2 the nearest
/// texel, clamped to the edge. The last is for depth, which not every card can filter.
pub struct Samplers {
    pub layout: wgpu::BindGroupLayout,
    pub bind_group: wgpu::BindGroup,
}

impl Samplers {
    pub fn new(gpu: &Gpu) -> Self {
        let repeat = SamplerDescriptor {
            label: Some("linear"),
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            address_mode_w: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            lod_max_clamp: 15.0,
            ..Default::default()
        };
        let anisotropic = SamplerDescriptor { label: Some("anisotropic"), anisotropy_clamp: 16, ..repeat.clone() };
        let point = SamplerDescriptor { label: Some("point"), lod_max_clamp: 0.0, ..Default::default() };
        let samplers = [
            (repeat, SamplerBindingType::Filtering),
            (anisotropic, SamplerBindingType::Filtering),
            (point, SamplerBindingType::NonFiltering),
        ]
        .map(|(descriptor, kind)| (gpu.device.create_sampler(&descriptor), kind));

        let entries = [0, 1, 2].map(|binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: BindingType::Sampler(samplers[binding as usize].1),
            count: None,
        });
        let layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("samplers"), entries: &entries });
        let entries = [0, 1, 2].map(|binding: u32| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::Sampler(&samplers[binding as usize].0),
        });
        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("samplers"),
            layout: &layout,
            entries: &entries,
        });
        Self { layout, bind_group }
    }
}
