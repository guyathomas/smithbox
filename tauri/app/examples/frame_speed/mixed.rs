//! Whether a card reads the right texture when one draw uses many of a table. The shader has to say that the index isn't the
//! same for all pixels, and only the driver of a real card shows whether that arrives.

use std::num::NonZero;
use std::sync::Arc;

use sb_render::gpu_core::*;
use sb_render::wgpu;
use wgpu::{BindGroupLayoutEntry, BindingType, TextureFormat, TextureUsages};

const TEXTURES: u32 = 1024;
/// Of the picture. Each texture has a place of 8 x 8 pixels, so that pixels of several are drawn together
const SIDE: u32 = 256;

const SHADERS: &[ShaderFile] = &[(
    "Mixed.wgsl",
    "enable wgpu_binding_array;
    @group(0) @binding(0) var table: binding_array<texture_2d<f32>>;
    @group(1) @binding(0) var linear: sampler;
    struct Mixed { @builtin(position) position: vec4<f32>, @location(0) @interpolate(flat) index: u32 }
    @vertex fn vs_main(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> Mixed {
        let corner = vec2(vertex & 1u, vertex >> 1u);
        // Neighbours have indices far apart
        let place = (instance * 37u) % 1024u;
        let at = vec2<f32>(vec2(place % 32u, place / 32u) + corner) / 16.0 - 1.0;
        return Mixed(vec4(at.x, -at.y, 0.0, 1.0), instance);
    }
    @fragment fn fs_main(in: Mixed) -> @location(0) vec4<f32> {
        return textureSample(table[in.index], linear, vec2(0.5));
    }",
)];

fn color(index: u32) -> [u8; 4] {
    [index as u8, (index >> 8) as u8 * 60, 255 - index as u8, 255]
}

/// How many of the pixels show another texture. `None` if nothing could be drawn
pub fn wrong_pixels(gpu: &Arc<Gpu>) -> Option<u32> {
    let pipelines = Pipelines::new(gpu, Shaders::new(gpu, &[SHADERS]));
    let samplers = Samplers::new(gpu);
    let texture = |side, usage| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    let views: Vec<_> = (0..TEXTURES)
        .map(|index| {
            let texture = texture(1, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST);
            let row = wgpu::TexelCopyBufferLayout { bytes_per_row: Some(4), ..Default::default() };
            gpu.queue.write_texture(texture.as_image_copy(), &color(index), row, texture.size());
            texture.create_view(&Default::default())
        })
        .collect();
    let layout = pipelines.layout(
        "mixed",
        &[BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: NonZero::new(TEXTURES),
        }],
    );
    let views: Vec<_> = views.iter().collect();
    let table = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureViewArray(&views) }],
    });
    let layouts = vec![layout, samplers.layout.clone()];
    let mut desc = RenderPipelineDesc::new(ShaderKey::new("Mixed"), layouts, TextureFormat::Rgba8Unorm);
    desc.primitive.topology = wgpu::PrimitiveTopology::TriangleStrip;
    let pipeline = pipelines.render(&desc).ok()?;

    let target = texture(SIDE, TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let view = target.create_view(&Default::default());
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: Default::default(),
        })],
        ..Default::default()
    });
    pass.set_pipeline(&pipeline);
    pass.set_bind_group(0, &table, &[]);
    pass.set_bind_group(1, &samplers.bind_group, &[]);
    pass.draw(0..4, 0..TEXTURES);
    drop(pass);
    gpu.queue.submit([encoder.finish()]);

    let image = read_texture(gpu, &target).ok()?;
    let mut expected = vec![[0; 4]; (SIDE * SIDE) as usize];
    for index in 0..TEXTURES {
        let place = index * 37 % TEXTURES;
        for pixel in 0..64 {
            let (x, y) = (place % 32 * 8 + pixel % 8, place / 32 * 8 + pixel / 8);
            expected[(y * SIDE + x) as usize] = color(index);
        }
    }
    let (drawn, _) = image.bytes.as_chunks::<4>();
    Some(drawn.iter().zip(&expected).filter(|(drawn, expected)| drawn != expected).count() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pixel_has_its_texture() {
        match Gpu::open(GpuOptions::default()) {
            Ok(gpu) => assert_eq!(wrong_pixels(&gpu.into()), Some(0)),
            Err(error) => assert!(std::env::var("SMITHBOX_REQUIRE_GPU").is_err(), "{error}"),
        }
    }
}
