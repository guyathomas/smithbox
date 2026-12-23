//! What tables of textures cost. wgpu goes through a whole table for each pass that uses it, so this decides how large
//! they may be.

use std::num::NonZero;
use std::time::{Duration, Instant};

use sb_render::gpu_core::*;
use sb_render::wgpu;
use serde::Serialize;
use ts_rs::TS;

const SHADERS: &[ShaderFile] = &[(
    "Table.wgsl",
    "enable wgpu_binding_array;
    #include \"FullScreen.wgsl\"
    @group(0) @binding(0) var table: binding_array<texture_2d<f32>>;
    @fragment fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
        return textureLoad(table[u32(in.position.x)], vec2<i32>(0), 0);
    }",
)];

/// Times are in milliseconds, the best of several. There are none if the card refuses a table
#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TableSpeed {
    textures: u32,
    make: Option<f64>,
    one_pass: Option<f64>,
    eight_passes: Option<f64>,
}

pub fn measure(gpu: &std::sync::Arc<Gpu>) -> Vec<TableSpeed> {
    let shaders = Shaders::new(gpu, &[sb_render::gpu_core::SHADERS, SHADERS]);
    let pipelines = Pipelines::new(gpu, shaders);
    let texture = |usage| {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: 4, height: 4, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        texture.create_view(&Default::default())
    };
    let target = texture(wgpu::TextureUsages::RENDER_ATTACHMENT);
    let views: Vec<_> = (0..32_768).map(|_| texture(wgpu::TextureUsages::TEXTURE_BINDING)).collect();
    let speeds = [1024, 4096, 16_384, 32_768].map(|textures| {
        let layout = pipelines.layout(
            "table",
            &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: NonZero::new(textures),
            }],
        );
        let desc = RenderPipelineDesc::full_screen(
            ShaderKey::new("Table"),
            vec![layout.clone()],
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let Ok(pipeline) = pipelines.render(&desc) else {
            return TableSpeed { textures, make: None, one_pass: None, eight_passes: None };
        };
        let entries: Vec<_> = views[..textures as usize].iter().collect();
        let make = || {
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureViewArray(&entries),
                }],
            })
        };
        let table = make();
        let draw = |passes| {
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            for _ in 0..passes {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: Default::default(),
                    })],
                    ..Default::default()
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &table, &[]);
                for _ in 0..100 {
                    pass.draw(0..3, 0..1);
                }
            }
            gpu.queue.submit([encoder.finish()]);
        };
        TableSpeed {
            textures,
            make: Some(best(gpu, || drop(make()))),
            one_pass: Some(best(gpu, || draw(1))),
            eight_passes: Some(best(gpu, || draw(8))),
        }
    });
    speeds.into()
}

fn best(gpu: &Gpu, mut work: impl FnMut()) -> f64 {
    let mut best = Duration::MAX;
    for _ in 0..10 {
        let begun = Instant::now();
        work();
        best = best.min(begun.elapsed());
        gpu.wait();
    }
    best.as_secs_f64() * 1000.0
}
