//! That a pipeline is what its description says, and that the card is asked for all that the passes of the C# need.

mod common;

use common::{gpu, TestGpu};
use sb_render::gpu_core::*;
use wgpu::util::DeviceExt;
use wgpu::{ShaderStages, TextureDimension, TextureFormat, TextureViewDimension};

fn pipelines(gpu: &TestGpu, files: &'static [ShaderFile]) -> Pipelines {
    Pipelines::new(gpu, Shaders::new(gpu, &[SHADERS, files]))
}

/// The one row of pixels in each target after drawing three vertices
fn draw(
    gpu: &TestGpu,
    pipeline: &wgpu::RenderPipeline,
    groups: &[&wgpu::BindGroup],
    width: u32,
    targets: usize,
) -> Vec<Vec<[u8; 4]>> {
    let textures: Vec<_> = (0..targets).map(|_| gpu.target(width, 1, TextureFormat::Rgba8Unorm)).collect();
    let views: Vec<_> = textures.iter().map(|texture| texture.create_view(&Default::default())).collect();
    let attachment = |view| {
        Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: Default::default() })
    };
    let mut encoder = gpu.encoder();
    {
        let color_attachments: Vec<_> = views.iter().map(attachment).collect();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &color_attachments,
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        for (index, group) in (0..).zip(groups) {
            pass.set_bind_group(index, *group, &[]);
        }
        pass.draw(0..3, 0..1);
    }
    gpu.submit(encoder);
    let read = |texture| read_texture(gpu, texture).unwrap().bytes;
    textures.iter().map(|texture| read(texture).chunks(4).map(|pixel| pixel.try_into().unwrap()).collect()).collect()
}

#[test]
fn a_pipeline_has_all_of_its_description() {
    let Some(gpu) = gpu() else { return };
    const FILES: ShaderFiles = &[(
        "Two.wgsl",
        "#include \"FullScreen.wgsl\"
        struct Targets { @location(0) first: vec4<f32>, @location(1) second: vec4<f32> }
        @vertex fn vs_nothing() -> @builtin(position) vec4<f32> { return vec4<f32>(2.0, 2.0, 0.0, 1.0); }
        @fragment fn fs_main() -> @location(0) vec4<f32> { return vec4<f32>(1.0); }
        @fragment fn fs_two() -> Targets { return Targets(vec4<f32>(1.0, 0.0, 0.0, 1.0), vec4<f32>(0.0, 1.0, 0.0, 1.0)); }",
    )];
    let pipelines = pipelines(&gpu, FILES);
    let mut desc = RenderPipelineDesc::full_screen(ShaderKey::new("Two"), vec![], TextureFormat::Rgba8Unorm);
    desc.fragment = Some("fs_two");
    desc.targets = vec![Some(TextureFormat::Rgba8Unorm.into()); 2];
    let drawn = |desc: &RenderPipelineDesc| -> Vec<[u8; 4]> {
        let targets = draw(&gpu, &pipelines.render(desc).unwrap(), &[], 1, 2);
        targets.iter().map(|pixels| pixels[0]).collect()
    };
    assert_eq!(drawn(&desc), [[255, 0, 0, 255], [0, 255, 0, 255]]);

    // One of the two sides is left out
    desc.primitive.cull_mode = Some(wgpu::Face::Back);
    let sides = [wgpu::FrontFace::Cw, wgpu::FrontFace::Ccw].map(|front| {
        desc.primitive.front_face = front;
        drawn(&desc)[0][0]
    });
    assert!(sides == [255, 0] || sides == [0, 255], "{sides:?}");

    desc.primitive.cull_mode = None;
    desc.vertex = "vs_nothing";
    assert_eq!(drawn(&desc), [[0; 4]; 2]);
}

/// As shadows and decals are drawn: no colour, the depth moved, and here one vertex buffer element for each instance
#[test]
fn depth_can_be_drawn_alone_and_moved() {
    let Some(gpu) = gpu() else { return };
    const FILES: ShaderFiles = &[(
        "Depth.wgsl",
        "@vertex fn vs_main(@location(0) place: vec2<f32>, @builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
            var corners = array<vec2<f32>, 3>(vec2<f32>(-0.4, -4.0), vec2<f32>(0.4, -4.0), vec2<f32>(0.0, 4.0));
            return vec4<f32>(corners[index] + vec2<f32>(place.x, 0.0), place.y, 1.0);
        }",
    )];
    let pipelines = pipelines(&gpu, FILES);
    let format = TextureFormat::Depth32Float;
    let mut desc = RenderPipelineDesc::new(ShaderKey::new("Depth"), vec![], TextureFormat::Rgba8Unorm);
    desc.fragment = None;
    desc.targets.clear();
    desc.vertices = Some(VertexLayout {
        stride: 8,
        step: wgpu::VertexStepMode::Instance,
        attributes: wgpu::vertex_attr_array![0 => Float32x2].to_vec(),
    });
    desc.depth = Some(wgpu::DepthStencilState {
        format,
        depth_write_enabled: Some(true),
        depth_compare: Some(wgpu::CompareFunction::Always),
        stencil: Default::default(),
        bias: Default::default(),
    });
    let places = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&[-0.5f32, 0.25, 0.5, 0.5]),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let drawn = |desc: &RenderPipelineDesc| -> Vec<f32> {
        let target = gpu.target(2, 1, format);
        let pipeline = pipelines.render(desc).unwrap();
        let mut encoder = gpu.encoder();
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.create_view(&Default::default()),
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&pipeline);
            pass.set_vertex_buffer(0, places.slice(..));
            pass.draw(0..3, 0..2);
        }
        gpu.submit(encoder);
        bytemuck::pod_collect_to_vec(&read_texture(&gpu, &target).unwrap().bytes)
    };
    assert_eq!(drawn(&desc), [0.25, 0.5]);

    // Counted in the smallest steps that a depth of this size can have, here 2^-25 and 2^-24
    desc.depth.as_mut().unwrap().bias.constant = 1 << 21;
    let moved = drawn(&desc);
    assert!((moved[0] - 0.3125).abs() < 0.001 && (moved[1] - 0.625).abs() < 0.001, "{moved:?}");
}

/// Each sampler, in a volume and in a texture whose levels have other colours
#[test]
fn samplers_do_what_they_are_named_for() {
    let Some(gpu) = gpu() else { return };
    const FILES: ShaderFiles = &[(
        "Sample.wgsl",
        "#include \"FullScreen.wgsl\"
        @group(0) @binding(0) var linearSampler: sampler;
        @group(0) @binding(1) var anisoLinearSampler: sampler;
        @group(0) @binding(2) var pointClampSampler: sampler;
        @group(1) @binding(0) var levels: texture_2d<f32>;
        @group(1) @binding(1) var volume: texture_3d<f32>;
        @fragment fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
            let middle = vec2<f32>(0.5);
            // A pixel covers 16 texels to the right and 1 down
            let steps = vec2<f32>(0.25, 0.015625);
            let slanted = textureSample(levels, anisoLinearSampler, in.position.xy * steps);
            switch u32(in.position.x) {
                case 0u: {
                    return textureSampleGrad(levels, linearSampler, middle, vec2(steps.x, 0.0), vec2(0.0, steps.y));
                }
                case 1u: { return slanted; }
                case 2u: { return textureSampleLevel(levels, linearSampler, middle, 0.5); }
                case 3u: { return textureSampleLevel(levels, anisoLinearSampler, middle, 0.5); }
                case 4u: { return textureSampleLevel(levels, pointClampSampler, middle, 3.0); }
                case 5u: { return textureSampleLevel(volume, linearSampler, vec3<f32>(0.5, 0.5, 1.25), 0.0); }
                case 6u: { return textureSampleLevel(volume, anisoLinearSampler, vec3<f32>(1.25, 0.5, 0.25), 0.0); }
                case 7u: { return textureSampleLevel(volume, linearSampler, vec3<f32>(1.25, 1.25, 0.25), 0.0); }
                default: { return textureSampleLevel(volume, pointClampSampler, vec3<f32>(1.25, 0.6, 0.25), 0.0); }
            }
        }",
    )];
    let pipelines = pipelines(&gpu, FILES);
    let samplers = Samplers::new(&gpu);
    let texture = |label, size, levels, dimension| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: levels,
            sample_count: 1,
            dimension,
            format: TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    let extent = |width, depth_or_array_layers| wgpu::Extent3d { width, height: width, depth_or_array_layers };
    let rows = |bytes_per_row, rows_per_image| wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(bytes_per_row),
        rows_per_image: Some(rows_per_image),
    };
    let levels = texture("levels", extent(64, 1), 7, TextureDimension::D2);
    for level in 0..7u8 {
        let size = 64 >> level;
        let texels = [level * 40, 0, 0, 255].repeat((size * size) as usize);
        let place = wgpu::TexelCopyTextureInfo { mip_level: level.into(), ..levels.as_image_copy() };
        gpu.queue.write_texture(place, &texels, rows(size * 4, size), extent(size, 1));
    }
    // Red grows along x, green along y, blue along z
    let volume = texture("volume", extent(2, 2), 1, TextureDimension::D3);
    let texels: Vec<u8> =
        (0..8u8).flat_map(|index| [(index & 1) * 200, (index >> 1 & 1) * 200, (index >> 2) * 200, 255]).collect();
    gpu.queue.write_texture(volume.as_image_copy(), &texels, rows(8, 2), volume.size());

    let entries = [(0, TextureViewDimension::D2), (1, TextureViewDimension::D3)];
    let layout = pipelines.layout("textures", &entries.map(|(binding, view)| table(binding, view, None)));
    let views = [&levels, &volume].map(|texture| texture.create_view(&Default::default()));
    let bound = |binding: usize| wgpu::BindGroupEntry {
        binding: binding as u32,
        resource: wgpu::BindingResource::TextureView(&views[binding]),
    };
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &layout,
        entries: &[bound(0), bound(1)],
    });
    let layouts = vec![samplers.layout.clone(), layout];
    let desc = RenderPipelineDesc::full_screen(ShaderKey::new("Sample"), layouts, TextureFormat::Rgba8Unorm);
    let drawn = draw(&gpu, &pipelines.render(&desc).unwrap(), &[&samplers.bind_group, &group], 9, 1).remove(0);

    let red = |index: usize| drawn[index][0];
    assert!(red(0).abs_diff(160) < 8, "level 4 for 16 texels: {drawn:?}");
    assert!(red(1) < 20, "level 0, by reading many times: {drawn:?}");
    assert!(red(2).abs_diff(20) < 4 && red(3).abs_diff(20) < 4, "between two levels: {drawn:?}");
    assert_eq!(red(4), 0, "only the first level: {drawn:?}");
    assert!(drawn[5][2] < 100, "repeats along z: {drawn:?}");
    assert!(red(6) < 100 && red(7) < 100 && drawn[7][1] < 100, "repeats along x and y: {drawn:?}");
    assert_eq!(drawn[8][..3], [200, 200, 0], "stays at the border, without a mix: {drawn:?}");
}

fn table(binding: u32, view_dimension: TextureViewDimension, count: Option<u32>) -> wgpu::BindGroupLayoutEntry {
    let sample_type = wgpu::TextureSampleType::Float { filterable: true };
    let ty = wgpu::BindingType::Texture { sample_type, view_dimension, multisampled: false };
    let count = count.and_then(std::num::NonZero::new);
    wgpu::BindGroupLayoutEntry { binding, visibility: ShaderStages::VERTEX_FRAGMENT, ty, count }
}

/// All that a draw of the C# scene pass binds, writes and passes on, at once (docs/map-renderer.md §2.2, §2.3)
#[test]
fn the_card_is_asked_for_what_the_scene_pass_needs() {
    let Some(gpu) = gpu() else { return };
    let varyings: String = (0..19).map(|index| format!("@location({index}) v{index}: vec4<f32>, ")).collect();
    let sum: String = (0..19).map(|index| format!(" + in.v{index}")).collect();
    let text = format!(
        "enable wgpu_binding_array;
        struct Varyings {{ @builtin(position) position: vec4<f32>, {varyings} }}
        struct Targets {{
            @location(0) color: vec4<f32>,
            @location(1) surface: vec4<f32>,
            @location(2) indirect: vec4<f32>,
            @location(3) reflection: vec4<f32>,
            @location(4) glow: vec4<f32>,
        }}
        @group(0) @binding(0) var<uniform> scene: vec4<f32>;
        @group(0) @binding(1) var<storage, read> lighting: array<vec4<f32>>;
        @group(1) @binding(0) var<storage, read> instances: array<vec4<f32>>;
        @group(2) @binding(0) var textures: binding_array<texture_2d<f32>>;
        @group(3) @binding(0) var cubes: binding_array<texture_cube<f32>>;
        @group(3) @binding(1) var volumes: binding_array<texture_3d<f32>>;
        @group(4) @binding(0) var<storage, read> materials: array<vec4<f32>>;
        @group(5) @binding(0) var linearSampler: sampler;
        @group(5) @binding(1) var anisoLinearSampler: sampler;
        @group(5) @binding(2) var pointClampSampler: sampler;
        @group(6) @binding(0) var<storage, read_write> picking: array<u32>;
        @group(7) @binding(0) var<storage, read> bones: array<vec4<f32>>;
        @vertex fn vs_main(@builtin(vertex_index) index: u32) -> Varyings {{
            var out: Varyings;
            out.position = scene + instances[index] + bones[index];
            return out;
        }}
        @fragment fn fs_main(in: Varyings) -> Targets {{
            let index = u32(in.v1.x);
            let color = textureSampleLevel(textures[index], linearSampler, in.v0.xy, 0.0)
                + textureSampleLevel(cubes[index], anisoLinearSampler, in.v0.xyz, 0.0)
                + textureSampleLevel(volumes[index], linearSampler, in.v0.xyz, 0.0)
                + lighting[index] + materials[index]{sum};
            picking[0] = 1u;
            return Targets(color, color, color, color, color);
        }}"
    );
    let files: &'static [ShaderFile] = vec![("ScenePass.wgsl", &*text.leak())].leak();
    let pipelines = pipelines(&gpu, files);
    let buffer = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        // Bindings that a shader writes to can't be seen from vertex shaders
        visibility: match ty {
            wgpu::BufferBindingType::Storage { read_only: false } => ShaderStages::FRAGMENT,
            _ => ShaderStages::VERTEX_FRAGMENT,
        },
        ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    };
    let read = wgpu::BufferBindingType::Storage { read_only: true };
    let write = wgpu::BufferBindingType::Storage { read_only: false };
    let layouts = vec![
        pipelines.layout("scene", &[buffer(0, wgpu::BufferBindingType::Uniform), buffer(1, read)]),
        pipelines.layout("instances", &[buffer(0, read)]),
        pipelines.layout("textures", &[table(0, TextureViewDimension::D2, Some(32_768))]),
        pipelines.layout(
            "cubes and volumes",
            &[table(0, TextureViewDimension::Cube, Some(500)), table(1, TextureViewDimension::D3, Some(2048))],
        ),
        pipelines.layout("materials", &[buffer(0, read)]),
        Samplers::new(&gpu).layout,
        pipelines.layout("picking", &[buffer(0, write)]),
        pipelines.layout("bones", &[buffer(0, read)]),
    ];
    let mut desc = RenderPipelineDesc::new(ShaderKey::new("ScenePass"), layouts, TextureFormat::Rgba16Float);
    let (float, packed) = (TextureFormat::Rgba16Float, TextureFormat::Rg11b10Ufloat);
    desc.targets = [float, float, packed, packed, packed].map(|format| Some(format.into())).to_vec();
    pipelines.render(&desc).unwrap();
}
