//! The tables that shaders read textures from, and what they show of those of the games

mod common;
#[path = "common/textures.rs"]
mod files;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{gpu, TestGpu};
use files::{cube, dx10, noise, pc, read};
use sb_assets::tpf::{Dds, Texture};
use sb_render::gpu_core::{read_buffer, read_texture, Pipelines, RenderPipelineDesc, Samplers, ShaderKey, Shaders};
use sb_render::textures::*;
use wgpu::{BufferUsages, ShaderStages, TextureFormat, TextureUsages};

/// One pixel to draw: what a shader reads from a table, at a place and level
#[derive(Debug, Clone, Copy)]
struct Probe {
    kind: TextureKind,
    index: u32,
    at: [f32; 3],
    level: f32,
}

fn probe(slot: &TextureSlot, at: [f32; 3], level: u32) -> Probe {
    Probe { kind: slot.kind(), index: slot.index().into(), at, level: level as f32 }
}

fn probe_index(kind: TextureKind, index: u32) -> Probe {
    Probe { kind, index, at: [0.5; 3], level: 0.0 }
}

/// Draws probes, as different pixels of one triangle
struct Viewer<'a> {
    gpu: &'a TestGpu,
    tables: Arc<TextureTables>,
    pipelines: [wgpu::RenderPipeline; 4],
    probe_layout: wgpu::BindGroupLayout,
    samplers: Samplers,
}

const FILES: sb_render::gpu_core::ShaderFiles = &[(
    "Probe.wgsl",
    r#"#include "TexturePools.wgsl"
    struct Probe { at: vec3<f32>, level: f32, kind: u32, index: u32 }
    @group(0) @binding(0) var<storage, read> probes: array<Probe>;
    @group(1) @binding(0) var linearSampler: sampler;
    struct Pixel {
        @builtin(position) position: vec4<f32>,
        @location(0) @interpolate(flat) color: vec4<f32>,
    }

    fn look(probe: Probe) -> vec4<f32> {
        switch probe.kind {
            case 0u: { return SampleTextureLevel(probe.index, linearSampler, probe.at.xy, probe.level); }
            case 1u: { return SampleCubeTextureLevel(probe.index, linearSampler, probe.at, probe.level); }
            default: { return SampleVolumeTextureLevel(probe.index, linearSampler, probe.at, probe.level); }
        }
    }

    #ifdef IN_VERTEX
    // A quad for each probe
    @vertex fn vs_main(@builtin(vertex_index) vertex: u32) -> Pixel {
        let count = f32(arrayLength(&probes));
        let probe = vertex / 6u;
        let corner = array(vec2(0, 0), vec2(1, 0), vec2(0, 1), vec2(1, 0), vec2(1, 1), vec2(0, 1))[vertex % 6u];
        let x = (f32(probe) + f32(corner.x)) / count;
        return Pixel(vec4<f32>(x * 2.0 - 1.0, f32(corner.y) * 2.0 - 1.0, 0.0, 1.0), look(probes[probe]));
    }
    @fragment fn fs_main(in: Pixel) -> @location(0) vec4<f32> { return in.color; }
    #else
    @vertex fn vs_main(@builtin(vertex_index) index: u32) -> Pixel {
        let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
        return Pixel(vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0), vec4<f32>(0.0));
    }
    #ifdef EVERY_FUNCTION
    @fragment fn fs_main(in: Pixel) -> @location(0) vec4<f32> {
        let pixel = u32(in.position.x);
        let probe = probes[pixel];
        let results = array(
            SampleTexture(probe.index, linearSampler, probe.at.xy),
            SampleTextureGrad(probe.index, linearSampler, probe.at.xy, vec2<f32>(probe.at.z, 0.0), vec2<f32>(0.0)),
            SampleTextureGrad(probe.index, linearSampler, probe.at.xy, vec2<f32>(0.0), vec2<f32>(0.0, probe.at.z)),
            LoadTexture(probe.index, vec2<i32>(probe.at.xy), i32(probe.level)),
            vec4<f32>(vec2<f32>(TextureSize(probe.index)), 0.0, 1.0),
            vec4<f32>(vec3<f32>(VolumeTextureSize(probe.index)), 1.0),
        );
        return results[pixel];
    }
    #else
    #ifdef CHECKED_INDEX
    @fragment fn fs_main(in: Pixel) -> @location(0) vec4<f32> {
        let probe = probes[u32(in.position.x)];
        let indices = vec3(TextureIndex(probe.index), CubeTextureIndex(probe.index), VolumeTextureIndex(probe.index));
        return vec4<f32>(f32(indices[probe.kind]), 0.0, 0.0, 1.0);
    }
    #else
    @fragment fn fs_main(in: Pixel) -> @location(0) vec4<f32> { return look(probes[u32(in.position.x)]); }
    #endif
    #endif
    #endif
    "#,
)];

impl<'a> Viewer<'a> {
    fn new(gpu: &'a TestGpu, sizes: TableSizes) -> Self {
        let tables = TextureTables::new(gpu, sizes).unwrap();
        let pipelines = Pipelines::new(gpu, Shaders::new(gpu, &[SHADERS, FILES]));
        let samplers = Samplers::new(gpu);
        let entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let probe_layout = pipelines.layout("probes", &[entry]);
        let shader = || ShaderKey::new("Probe");
        let shaders =
            [shader(), shader().with("IN_VERTEX"), shader().with("EVERY_FUNCTION"), shader().with("CHECKED_INDEX")];
        let pipelines = shaders.map(|shader| {
            let layouts = vec![
                probe_layout.clone(),
                samplers.layout.clone(),
                tables.texture_layout().clone(),
                tables.cube_and_volume_layout().clone(),
            ];
            pipelines.render(&RenderPipelineDesc::new(shader, layouts, TextureFormat::Rgba32Float)).unwrap()
        });
        Self { gpu, tables, pipelines, probe_layout, samplers }
    }

    /// With the tables as of the last update
    fn record(&self, probes: &[Probe], pipeline: usize) -> (wgpu::CommandEncoder, wgpu::Texture) {
        let target = self.gpu.target(probes.len() as u32, 1, TextureFormat::Rgba32Float);
        let words = probes.iter().flat_map(|probe| {
            let [x, y, z] = probe.at.map(f32::to_bits);
            [x, y, z, probe.level.to_bits(), probe.kind as u32, probe.index, 0, 0]
        });
        let bytes: Vec<u8> = words.flat_map(u32::to_le_bytes).collect();
        let buffer = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probes"),
            size: bytes.len() as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.gpu.queue.write_buffer(&buffer, 0, &bytes);
        let probe_group = self.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.probe_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
        });
        let mut encoder = self.gpu.encoder();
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
        pass.set_pipeline(&self.pipelines[pipeline]);
        pass.set_bind_group(0, &probe_group, &[]);
        pass.set_bind_group(1, &self.samplers.bind_group, &[]);
        pass.set_bind_group(2, &self.tables.texture_group(), &[]);
        pass.set_bind_group(3, &self.tables.cube_and_volume_group(), &[]);
        pass.draw(0..if pipeline == 1 { probes.len() as u32 * 6 } else { 3 }, 0..1);
        drop(pass);
        (encoder, target)
    }

    fn finish(&self, (encoder, target): (wgpu::CommandEncoder, wgpu::Texture)) -> Vec<[f32; 4]> {
        self.gpu.submit(encoder);
        let image = read_texture(self.gpu, &target).unwrap();
        image.bytes.as_chunks::<16>().0.iter().map(|pixel| bytemuck::pod_read_unaligned(pixel)).collect()
    }

    /// Draws them in a new frame, in both stages
    fn look(&self, probes: &[Probe]) -> Vec<[f32; 4]> {
        self.tables.update();
        let colors = self.finish(self.record(probes, 0));
        assert_eq!(colors, self.finish(self.record(probes, 1)));
        colors
    }

    fn load(&self, texture: &Texture) -> TextureSlot {
        TextureResource::load(&self.tables, texture, Sizes::Any).unwrap().slot
    }
}

const SMALL: TableSizes = TableSizes { textures: 64, cubes: 16, volumes: 16, fill_up: false };
const GREY: [f32; 4] = [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0];

#[track_caller]
fn assert_colors(actual: &[[f32; 4]], expected: &[[f32; 4]]) {
    let is_near = |(a, b): (&[f32; 4], &[f32; 4])| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.003);
    let wrong = actual.iter().zip(expected).position(|pair| !is_near(pair));
    assert!(actual.len() == expected.len() && wrong.is_none(), "{wrong:?}: {actual:?} instead of {expected:?}");
}

fn from_srgb(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// A block of BC6H of one color: mode 11, whose two endpoints have 10 bits per channel
fn bc6h_block(color: [u128; 3]) -> [u8; 16] {
    let ends = (0..6).map(|index| color[index % 3] << (5 + 10 * index)).sum::<u128>();
    (ends | 0b00011).to_le_bytes()
}

fn from_half(bits: u32) -> f32 {
    (1.0 + (bits & 0x3FF) as f32 / 1024.0) * 2f32.powi((bits >> 10) as i32 - 15)
}

/// A block of BC7 of one color: mode 6, whose two endpoints have 7 bits per channel and one more for all
fn bc7_block(color: [u128; 4]) -> [u8; 16] {
    let ends = (0..8).map(|index| color[index / 2] >> 1 << (7 + 7 * index)).sum::<u128>();
    (ends | 1 << 6 | ((color[0] & 1) * 3) << 63).to_le_bytes()
}

#[test]
fn every_format_has_its_colors() {
    let Some(gpu) = gpu() else { return };
    let viewer = Viewer::new(&gpu, SMALL);
    let of_255 = |value: f32| value / 255.0;
    let srgb = |value: f32| from_srgb(value / 255.0);
    // Red 31, green 32 of 63, blue 0
    let color_block = [0x00, 0xFC, 0, 0, 0, 0, 0, 0];
    let green = 32.0 / 63.0;
    let alpha_block = [64, 0, 0, 0, 0, 0, 0, 0];
    let with_color = |first: [u8; 8]| [first, color_block].concat();
    // How the format says that ends of 10 bits become half floats
    let bc6h = [300, 495, 600].map(|end: u32| from_half(((((end << 16) + 0x8000) >> 10) * 31) >> 6));
    let bc6h_signed = [150, 247, 300].map(|end: u32| from_half(((((end << 15) + 0x4000) >> 9) * 31) >> 5));

    let cases: [(u32, Vec<u8>, [f32; 4]); 19] = [
        (28, vec![255, 128, 0, 64], [1.0, of_255(128.0), 0.0, of_255(64.0)]),
        (29, vec![255, 128, 0, 64], [1.0, srgb(128.0), 0.0, of_255(64.0)]),
        (87, vec![0, 128, 255, 64], [1.0, of_255(128.0), 0.0, of_255(64.0)]),
        (91, vec![0, 128, 255, 64], [1.0, srgb(128.0), 0.0, of_255(64.0)]),
        // Red 31, green 16 of 31
        (86, vec![0x00, 0xFE], [1.0, of_255(132.0), 0.0, 1.0]),
        (71, color_block.into(), [1.0, green, 0.0, 1.0]),
        (72, color_block.into(), [1.0, from_srgb(green), 0.0, 1.0]),
        (74, with_color([0x44; 8]), [1.0, green, 0.0, of_255(68.0)]),
        (75, with_color([0x44; 8]), [1.0, from_srgb(green), 0.0, of_255(68.0)]),
        (77, with_color(alpha_block), [1.0, green, 0.0, of_255(64.0)]),
        (78, with_color(alpha_block), [1.0, from_srgb(green), 0.0, of_255(64.0)]),
        (80, alpha_block.into(), [of_255(64.0), 0.0, 0.0, 1.0]),
        (81, alpha_block.into(), [64.0 / 127.0, 0.0, 0.0, 1.0]),
        (83, [alpha_block, [128, 0, 0, 0, 0, 0, 0, 0]].concat(), [of_255(64.0), of_255(128.0), 0.0, 1.0]),
        (84, [alpha_block, [0xC0, 0xC0, 0, 0, 0, 0, 0, 0]].concat(), [64.0 / 127.0, -64.0 / 127.0, 0.0, 1.0]),
        (95, bc6h_block([300, 495, 600]).into(), [bc6h[0], bc6h[1], bc6h[2], 1.0]),
        (96, bc6h_block([150, 247, 300]).into(), [bc6h_signed[0], bc6h_signed[1], bc6h_signed[2], 1.0]),
        (98, bc7_block([255, 129, 1, 65]).into(), [1.0, of_255(129.0), of_255(1.0), of_255(65.0)]),
        (99, bc7_block([255, 129, 1, 65]).into(), [1.0, srgb(129.0), srgb(1.0), of_255(65.0)]),
    ];
    let slots: Vec<_> = cases
        .iter()
        .map(|(format, pixels, _)| {
            // A block of 4 x 4 pixels
            let pixels = if pixels.len() < 8 { pixels.repeat(16) } else { pixels.clone() };
            viewer.load(&dx10(*format, [4, 4, 1], 1, &pixels))
        })
        .collect();
    let probes: Vec<_> = slots.iter().map(|slot| probe(slot, [0.6, 0.3, 0.0], 0)).collect();
    let expected: Vec<_> = cases.iter().map(|&(_, _, color)| color).collect();
    assert_colors(&viewer.look(&probes), &expected);

    // The only file with half floats that is shown is one with an old header
    let mut half_floats = Dds { dw_width: 1, dw_height: 1, ..Default::default() };
    half_floats.ddspf.dw_four_cc = "q\0\0\0".to_owned();
    let pixel: Vec<u8> = [0x3E00u16, 0xC000, 0x3400, 0x3C00].iter().flat_map(|half| half.to_le_bytes()).collect();
    let slot = viewer.load(&pc(&half_floats, &pixel));
    assert_colors(&viewer.look(&[probe(&slot, [0.5; 3], 0)]), &[[1.5, -2.0, 0.25, 1.0]]);
}

#[test]
fn levels_faces_and_slices_are_where_they_belong() {
    let Some(gpu) = gpu() else { return };
    let viewer = Viewer::new(&gpu, SMALL);
    // The red of a pixel says its level, the green its face or slice, and the blue its column
    let pixels = |[width, height, depth]: [u32; 3], layers: u32, levels: u32| -> Vec<u8> {
        let mut pixels = Vec::new();
        for layer in 0..layers {
            for level in 0..levels {
                let side = |side: u32| (side >> level).max(1);
                for slice in 0..side(depth) {
                    for pixel in 0..side(width) * side(height) {
                        pixels.extend(
                            [level * 10, layer * 10 + slice * 10, pixel % side(width) * 10, 255].map(|v| v as u8),
                        );
                    }
                }
            }
        }
        pixels
    };
    let color = |level: u32, layer: u32, column: u32| {
        [level as f32 * 10.0 / 255.0, layer as f32 * 10.0 / 255.0, column as f32 * 10.0 / 255.0, 1.0]
    };

    let flat = viewer.load(&dx10(28, [8, 4, 1], 4, &pixels([8, 4, 1], 1, 4)));
    // In the middle of the last column
    let probes = [(0, 7.5 / 8.0), (1, 3.5 / 4.0), (2, 1.5 / 2.0), (3, 0.5)];
    let probes = probes.map(|(level, x)| probe(&flat, [x, 0.5, 0.0], level));
    let expected = [color(0, 0, 7), color(1, 0, 3), color(2, 0, 1), color(3, 0, 0)];
    assert_colors(&viewer.look(&probes), &expected);

    let faces = viewer.load(&cube(dx10(28, [4, 4, 1], 3, &pixels([4, 4, 1], 6, 3))));
    let directions =
        [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];
    for level in 0..3 {
        let colors = viewer.look(&directions.map(|direction| probe(&faces, direction, level)));
        let expected = [0, 1, 2, 3, 4, 5].map(|face| color(level, face, 0));
        let red_and_green = |colors: &[[f32; 4]]| colors.iter().map(|&[r, g, _, a]| [r, g, 0.0, a]).collect::<Vec<_>>();
        assert_colors(&red_and_green(&colors), &expected);
    }

    let volume = viewer.load(&dx10(28, [4, 2, 8], 4, &pixels([4, 2, 8], 1, 4)));
    let probes = [
        (0, [3.5 / 4.0, 7.5 / 8.0]),
        (0, [3.5 / 4.0, 3.5 / 8.0]),
        (1, [1.5 / 2.0, 3.5 / 4.0]),
        (2, [0.5, 1.5 / 2.0]),
        (3, [0.5, 0.5]),
    ];
    let probes = probes.map(|(level, [x, z])| probe(&volume, [x, 0.5, z], level));
    let expected = [color(0, 7, 3), color(0, 3, 3), color(1, 3, 1), color(2, 1, 0), color(3, 0, 0)];
    assert_colors(&viewer.look(&probes), &expected);
}

#[test]
fn every_function_of_the_include_reads_its_texture() {
    let Some(gpu) = gpu() else { return };
    let viewer = Viewer::new(&gpu, SMALL);
    // The first level is red, the second green
    let pixels = [[255, 0, 0, 255].repeat(8 * 4), [0, 255, 0, 255].repeat(4 * 2)].concat();
    let flat = viewer.load(&dx10(28, [8, 4, 1], 2, &pixels));
    let volume = viewer.load(&dx10(28, [4, 2, 3], 1, &[0; 4 * 2 * 3 * 4]));
    let probes = [
        probe(&flat, [0.5, 0.5, 0.0], 0),
        // Two pixels of the first level between those that are drawn
        probe(&flat, [0.5, 0.5, 2.0 / 8.0], 0),
        probe(&flat, [0.5, 0.5, 2.0 / 4.0], 0),
        probe(&flat, [3.0, 1.0, 0.0], 1),
        probe(&flat, [0.0; 3], 0),
        probe(&volume, [0.0; 3], 0),
    ];
    viewer.tables.update();
    let [red, green] = [[1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0]];
    let expected = [red, green, green, green, [8.0, 4.0, 0.0, 1.0], [4.0, 2.0, 3.0, 1.0]];
    assert_colors(&viewer.finish(viewer.record(&probes, 2)), &expected);

    // And none of them past the end
    let outside = probes.map(|probe| Probe { index: 1 << 20, at: [0.0; 3], level: 0.0, ..probe });
    let expected = [GREY, GREY, GREY, GREY, [1.0, 1.0, 0.0, 1.0], [1.0; 4]];
    assert_colors(&viewer.finish(viewer.record(&outside, 2)), &expected);
}

/// Reads a level of a layer, or all slices of a volume, back
fn read_level(gpu: &TestGpu, texture: &wgpu::Texture, layer: u32, level: u32) -> Vec<u8> {
    let format = texture.format();
    let size = texture.size().mip_level_size(level, texture.dimension()).physical_size(format);
    let (block, _) = format.block_dimensions();
    let row = size.width / block * format.block_copy_size(None).unwrap();
    let (padded, rows) = (row.next_multiple_of(256), size.height / block);
    let slices = if texture.dimension() == wgpu::TextureDimension::D3 { size.depth_or_array_layers } else { 1 };
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("level"),
        size: u64::from(padded * rows * slices),
        usage: BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let from = wgpu::TexelCopyTextureInfo {
        texture,
        mip_level: level,
        origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
        aspect: wgpu::TextureAspect::All,
    };
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(rows) };
    let mut encoder = gpu.encoder();
    let to = wgpu::TexelCopyBufferInfo { buffer: &buffer, layout };
    encoder.copy_texture_to_buffer(from, to, wgpu::Extent3d { depth_or_array_layers: slices, ..size });
    gpu.submit(encoder);
    let bytes = read_buffer(gpu, &buffer, 0..buffer.size()).unwrap();
    bytes.chunks(padded as usize).flat_map(|line| &line[..row as usize]).copied().collect()
}

#[test]
fn light_probes_keep_half_precision_colours_and_slice_order() {
    let Some(gpu) = gpu() else { return };
    let colours = std::array::from_fn::<_, 12, _>(|i| [i as f32, -1.0, 0.125, 1.0]);
    let data = TextureData::volume([3, 2, 2], &colours);
    assert_eq!(data.kind, TextureKind::Volume);
    assert_eq!(data.format, TextureFormat::Rgba16Float);
    let texture = upload(&gpu, "light probes", &data).unwrap();
    let bytes = read_level(&gpu, &texture, 0, 0);
    let decoded: Vec<_> = bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|sample| std::array::from_fn(|i| half::f16::from_le_bytes([sample[i * 2], sample[i * 2 + 1]]).to_f32()))
        .collect();
    assert_eq!(decoded, colours);
}

/// Of every size and block, on the graphics card as they were in memory
#[test]
fn uploads_keep_every_byte() {
    let Some(gpu) = gpu() else { return };
    let bytes = noise(4, 0x40000);
    let mut uploaded = 0;
    for format in [28, 87, 71, 77, 83, 95, 98] {
        for (size, levels) in [([1, 1, 1], 1), ([5, 3, 1], 1), ([64, 64, 1], 7), ([60, 100, 1], 7), ([62, 33, 1], 1)] {
            for texture in [dx10(format, size, levels, &bytes), dx10(format, [size[0], size[1], 7], levels, &bytes)] {
                let mut textures = vec![texture];
                if size[0] == size[1] {
                    textures.push(cube(textures[0].clone()));
                }
                for texture in textures {
                    let data = read(&texture);
                    assert_eq!(data.levels, levels as u32);
                    let texture = upload(&gpu, "test", &data).unwrap();
                    for (layer, level) in (0..data.layers()).flat_map(|layer| (0..data.levels).map(move |l| (layer, l)))
                    {
                        let is_same = read_level(&gpu, &texture, layer, level) == data.level(layer, level);
                        assert!(is_same, "format {format}, {size:?}, layer {layer}, level {level}");
                    }
                    uploaded += 1;
                }
            }
        }
    }
    assert_eq!(uploaded, 7 * (5 * 2 + 2 * 2));
}

#[test]
fn a_texture_the_card_does_not_take_is_an_error() {
    let Some(gpu) = gpu() else { return };
    let limit = gpu.device.limits().max_texture_dimension_2d;
    let data = read(&dx10(28, [limit as i32 + 1, 1, 1], 1, &vec![0; (limit as usize + 1) * 4]));
    assert_eq!(upload(&gpu, "test", &data).err(), Some(UploadError::TooLarge { side: limit + 1, limit }));
    let limit = gpu.device.limits().max_texture_dimension_3d;
    let data = read(&dx10(28, [1, 1, limit as i32 + 1], 1, &vec![0; (limit as usize + 1) * 4]));
    assert_eq!(upload(&gpu, "test", &data).err(), Some(UploadError::TooLarge { side: limit + 1, limit }));
}

/// Rows are padded to 256 bytes on their way to the card, so these take 64 times as much there as in the file
#[test]
fn a_texture_without_memory_is_an_error_and_the_next_one_is_not() {
    let Some(gpu) = gpu() else { return };
    let limits = gpu.device.limits();
    let height = u64::from(limits.max_texture_dimension_3d);
    let depth = (limits.max_buffer_size / 256 + 1).div_ceil(height);
    if depth > height {
        eprintln!("left out: this card has room for everything");
        return;
    }
    let too_much = dx10(28, [1, height as i32, depth as i32], 1, &vec![0; (height * depth * 4) as usize]);
    let error = UploadError::NoMemory(1, height as u32);
    assert_eq!(upload(&gpu, "test", &read(&too_much)).err(), Some(error.clone()));

    let tables = TextureTables::new(&gpu, SMALL).unwrap();
    let loaded = TextureResource::load(&tables, &too_much, Sizes::Any).err().unwrap();
    assert!(matches!(&loaded, LoadError::Upload(actual) if *actual == error) && !loaded.is_expected());
    assert_eq!(tables.stats(TextureKind::Volume).taken, 1);
    TextureResource::load(&tables, &dot(1, 1), Sizes::Any).unwrap();
}

/// One pixel of a color
fn dot(red: u8, green: u8) -> Texture {
    dx10(28, [1, 1, 1], 1, &[red, green, 0, 255])
}

fn dot_color(red: u8, green: u8) -> [f32; 4] {
    [f32::from(red) / 255.0, f32::from(green) / 255.0, 0.0, 1.0]
}

#[test]
fn defaults_stand_for_what_is_not_there() {
    let Some(gpu) = gpu() else { return };
    for fill_up in [false, true] {
        let viewer = Viewer::new(&gpu, TableSizes { fill_up, ..SMALL });
        let flat_normal = [127.0 / 255.0, 127.0 / 255.0, 0.0, 1.0];
        let defaults = [
            (TextureTables::GREY, GREY),
            (TextureTables::FLAT_NORMAL, flat_normal),
            (TextureTables::BLACK, [0.0, 0.0, 0.0, 1.0]),
            (TextureTables::WHITE, [1.0; 4]),
        ];
        let (cube, volume) = ([0.5, 0.5, 0.5, 1.0], [0.5; 4]);
        let probes = defaults.map(|(index, _)| probe_index(TextureKind::D2, index.into()));
        assert_colors(&viewer.look(&probes), &defaults.map(|(_, color)| color));

        // Slots that are free, taken but empty, between filled ones, and past the end of the table
        let empty = viewer.tables.reserve(TextureKind::D2).unwrap();
        let filled = viewer.load(&dot(9, 9));
        assert_eq!((empty.index(), filled.index()), (4, 5));
        let indices = [4, 6, 63, 64, 65_535, 65_536, 1 << 31, u32::MAX];
        let probes: Vec<_> = indices
            .iter()
            .flat_map(|&index| [TextureKind::D2, TextureKind::Cube, TextureKind::Volume].map(|k| probe_index(k, index)))
            .collect();
        assert_colors(&viewer.look(&probes), &[GREY, cube, volume].repeat(indices.len()));
        assert_colors(&viewer.look(&[probe(&filled, [0.5; 3], 0)]), &[dot_color(9, 9)]);

        let bound = viewer.tables.stats(TextureKind::D2).bound;
        assert_eq!(bound, if fill_up { 64 } else { 6 });
    }
}

/// What a card reads past the bound textures can look like the default, so this asks for the index itself
#[test]
fn no_index_leaves_the_bound_textures() {
    let Some(gpu) = gpu() else { return };
    let check = |viewer: &Viewer, bound: [u32; 3]| {
        viewer.tables.update();
        for (kind, bound) in [TextureKind::D2, TextureKind::Cube, TextureKind::Volume].into_iter().zip(bound) {
            assert_eq!(viewer.tables.stats(kind).bound, bound);
            let indices = [0, bound - 1, bound, bound + 1, SMALL.textures, 65_535, 1 << 31, u32::MAX];
            let checked = viewer.finish(viewer.record(&indices.map(|index| probe_index(kind, index)), 3));
            let expected = indices.map(|index| [if index < bound { index as f32 } else { 0.0 }, 0.0, 0.0, 1.0]);
            assert_eq!(checked, expected, "{kind:?}");
        }
    };
    // Every slot can be read in tables that are filled up
    check(&Viewer::new(&gpu, TableSizes { fill_up: true, ..SMALL }), [64, 16, 16]);

    let viewer = Viewer::new(&gpu, SMALL);
    check(&viewer, [4, 1, 1]);
    let flat = [1, 2, 3].map(|green| viewer.load(&dot(0, green)));
    let cubes = [(); 2].map(|_| viewer.load(&cube(dx10(28, [1, 1, 1], 1, &[0; 6 * 4]))));
    let volumes = [(); 5].map(|_| viewer.load(&dx10(28, [1, 1, 2], 1, &[0; 2 * 4])));
    check(&viewer, [7, 3, 6]);
    drop((flat, volumes));
    check(&viewer, [4, 3, 1]);
    drop(cubes);
    check(&viewer, [4, 1, 1]);
}

#[test]
fn tables_grow_and_shrink() {
    let Some(gpu) = gpu() else { return };
    let viewer = Viewer::new(&gpu, TableSizes::default());
    let mut slots = Vec::new();
    let check = |slots: &[TextureSlot]| {
        let probes: Vec<_> = slots.iter().step_by(7).map(|slot| probe(slot, [0.5; 3], 0)).collect();
        let expected: Vec<_> = (0..slots.len()).step_by(7).map(|i| dot_color((i >> 8) as u8, i as u8)).collect();
        assert_colors(&viewer.look(&probes), &expected);
    };
    for count in [1, 2, 60, 700, 2000] {
        while slots.len() < count {
            slots.push(viewer.load(&dot((slots.len() >> 8) as u8, slots.len() as u8)));
        }
        check(&slots);
        assert_eq!(viewer.tables.stats(TextureKind::D2).bound as usize, count + 4);
    }
    slots.truncate(100);
    check(&slots);
    let stats = TableStats { size: 32_768, taken: 104, bound: 104 };
    assert_eq!(viewer.tables.stats(TextureKind::D2), stats);
}

/// A frame that isn't done, or not even submitted, shows what was in the tables when it was recorded
#[test]
fn a_slot_can_be_reused_while_an_old_frame_is_drawn() {
    let Some(gpu) = gpu() else { return };
    let viewer = Viewer::new(&gpu, SMALL);
    let kinds: [fn(Texture) -> Texture; 2] = [|texture| texture, cube];
    for shape in kinds {
        let many_faces = |red: u8, green: u8| {
            let mut texture = dot(red, green);
            let header = texture.bytes.len() - 4;
            texture.bytes = [&texture.bytes[..header], &texture.bytes[header..].repeat(6)].concat().into();
            shape(texture)
        };
        let old = viewer.load(&many_faces(200, 0));
        let last = viewer.load(&many_faces(0, 200));
        let probes = [&old, &last].map(|slot| probe(slot, [0.5; 3], 0));
        viewer.tables.update();
        let frame = viewer.record(&probes, 0);

        // The last texture goes too, so that fewer are bound in the next frame
        let index = old.index();
        drop((old, last));
        let new = viewer.load(&many_faces(7, 8));
        assert_eq!(new.index(), index);
        viewer.tables.update();
        let next_frame = viewer.record(&probes, 0);
        gpu.wait();

        assert_colors(&viewer.finish(next_frame)[..1], &[dot_color(7, 8)]);
        assert_colors(&viewer.finish(frame), &[dot_color(200, 0), dot_color(0, 200)]);
    }
}

#[test]
fn slots_are_given_out_from_the_lowest() {
    let Some(gpu) = gpu() else { return };
    let tables = TextureTables::new(&gpu, TableSizes { textures: 7, ..SMALL }).unwrap();
    assert!(!tables.has_changes(0) && tables.update() == 0);
    let reserve = || tables.reserve(TextureKind::D2);
    let slots: Vec<_> = std::iter::from_fn(reserve).collect();
    assert_eq!(slots.iter().map(TextureSlot::index).collect::<Vec<_>>(), [4, 5, 6]);
    assert_eq!(tables.stats(TextureKind::D2), TableStats { size: 7, taken: 7, bound: 4 });
    let error = TextureResource::load(&tables, &dot(1, 1), Sizes::Any).err().unwrap();
    assert!(matches!(error, LoadError::Full(TextureKind::D2)) && !error.is_expected());

    // Nothing that shaders see has changed
    let [first, second, third]: [TextureSlot; 3] = slots.try_into().ok().unwrap();
    drop((third, first));
    assert!(!tables.has_changes(0) && tables.update() == 0);
    assert_eq!([reserve(), reserve()].map(|slot| slot.unwrap().index()), [4, 6]);

    let texture = |slot: &TextureSlot| slot.texture();
    assert_eq!(texture(&second), None);
    let first_texture = upload(&gpu, "test", &read(&dot(1, 1))).unwrap();
    second.fill(first_texture.clone()).unwrap();
    assert_eq!(texture(&second), Some(first_texture));
    assert!(tables.has_changes(0));
    let filled = tables.update();
    assert!(!tables.has_changes(filled) && tables.update() == filled);
    // In its place
    second.fill(upload(&gpu, "test", &read(&dot(2, 2))).unwrap()).unwrap();
    assert!(tables.has_changes(filled));
    let replaced = tables.update();
    drop(second);
    assert!(tables.has_changes(replaced));
    let emptied = tables.update();
    // A viewport that has drawn none of it yet, or only the first
    assert!(tables.has_changes(0) && tables.has_changes(filled) && !tables.has_changes(emptied));

    // Too small for the defaults, and larger than an index can be
    let least = TextureTables::new(&gpu, TableSizes { textures: 0, cubes: 0, volumes: 0, fill_up: true }).unwrap();
    let kinds = [TextureKind::D2, TextureKind::Cube, TextureKind::Volume];
    assert_eq!(kinds.map(|kind| least.stats(kind).size), [4, 1, 1]);
    let limit = gpu.device.limits().max_binding_array_elements_per_shader_stage;
    let TableSizes { textures, cubes, volumes, .. } = TableSizes::default();
    for (textures, sum) in [(u32::MAX, 65_536 + 16 + 16), (limit - 31, limit + 1)] {
        let error = TextureTables::new(&gpu, TableSizes { textures, ..SMALL }).err().unwrap().to_string();
        assert!(error.contains(&format!("{sum} textures are more than the {limit} ")), "{error}");
    }
    assert_eq!(textures + cubes + volumes, limit);
}

#[test]
fn every_viewport_learns_of_changes() {
    let Some(gpu) = gpu() else { return };
    let tables = TextureTables::new(&gpu, SMALL).unwrap();
    let pixel = [0; 6 * 4];
    let mut drawn = [0; 2];
    // A change of any table counts
    let mut slots = Vec::new();
    for texture in [dot(1, 1), cube(dx10(28, [1, 1, 1], 1, &pixel)), dx10(28, [1, 1, 2], 1, &pixel)] {
        slots.push(TextureResource::load(&tables, &texture, Sizes::Any).unwrap().slot);
        for drawn in &mut drawn {
            assert!(tables.has_changes(*drawn), "{:?}", texture.name);
            *drawn = tables.update();
            assert!(!tables.has_changes(*drawn));
        }
    }
    while slots.pop().is_some() {
        for drawn in &mut drawn {
            assert!(tables.has_changes(*drawn));
            *drawn = tables.update();
            assert!(!tables.has_changes(*drawn));
        }
    }
}

/// While other viewports update too, so that some groups are older than others when they are done
#[test]
fn what_was_filled_before_an_update_is_in_its_groups() {
    let Some(gpu) = gpu() else { return };
    let viewer = Viewer::new(&gpu, SMALL);
    let textures = [10, 20].map(|red| upload(&gpu, "test", &read(&dot(red, 0))).unwrap());
    let [other, slot] = [(); 2].map(|_| viewer.tables.reserve(TextureKind::D2).unwrap());
    let is_done = AtomicBool::new(false);
    let begun = Instant::now();
    let mut wrong = 0;
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                // It also ends when this test fails
                while !is_done.load(SeqCst) && begun.elapsed() < Duration::from_secs(60) {
                    viewer.tables.update();
                }
            });
        }
        for round in 0..400 {
            let texture = &textures[round % 2];
            // The others begin to make groups for this one, without the next
            other.fill(texture.clone()).unwrap();
            slot.fill(texture.clone()).unwrap();
            let drawn = viewer.tables.update();
            let is_old = viewer.tables.has_changes(drawn);
            let color = viewer.finish(viewer.record(&[probe(&slot, [0.5; 3], 0)], 0))[0];
            wrong += usize::from(is_old || (color[0] - dot_color([10, 20][round % 2], 0)[0]).abs() > 0.003);
        }
        is_done.store(true, SeqCst);
    });
    assert_eq!(wrong, 0, "of 400 frames");
}

#[test]
fn whoever_waits_for_a_texture_is_told_once() {
    let Some(gpu) = gpu() else { return };
    let tables = TextureTables::new(&gpu, SMALL).unwrap();
    let texture = upload(&gpu, "test", &read(&dot(1, 1))).unwrap();
    let slot = tables.reserve(TextureKind::D2).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = || {
        let calls = calls.clone();
        move || {
            calls.fetch_add(1, SeqCst);
        }
    };
    assert!(slot.when_filled(|| panic!("on purpose")));
    assert!(slot.when_filled(count()));
    assert_eq!(calls.load(SeqCst), 0);
    slot.fill(texture.clone()).unwrap();
    assert_eq!(calls.load(SeqCst), 1);
    assert!(!slot.when_filled(count()));
    slot.fill(texture.clone()).unwrap();
    assert_eq!(calls.load(SeqCst), 1);

    // Who gives a slot up is told nothing, and a callback can own the last handle of another slot
    let other = tables.reserve(TextureKind::D2).unwrap();
    let given_up = tables.reserve(TextureKind::D2).unwrap();
    assert!(given_up.when_filled(count()) && given_up.when_filled(move || drop(other)));
    drop(given_up);
    assert_eq!((calls.load(SeqCst), Arc::strong_count(&calls)), (1, 1));
    assert_eq!(tables.stats(TextureKind::D2).taken, 5);
    assert_eq!(gpu.take_errors(), ["a callback panicked"]);
}

#[test]
fn a_table_refuses_what_would_break_it() {
    let Some(gpu) = gpu() else { return };
    let tables = TextureTables::new(&gpu, SMALL).unwrap();
    let texture = |change: &dyn Fn(&mut wgpu::TextureDescriptor)| {
        let mut descriptor = wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: 4, height: 4, depth_or_array_layers: 6 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        };
        change(&mut descriptor);
        gpu.device.create_texture(&descriptor)
    };
    let kinds = [TextureKind::D2, TextureKind::Cube, TextureKind::Volume];
    let slots = kinds.map(|kind| tables.reserve(kind).unwrap());
    let fits = |change: &dyn Fn(&mut wgpu::TextureDescriptor)| {
        slots.each_ref().map(|slot| slot.fill(texture(change)).map_err(|error| error.to_string()).is_ok())
    };
    // An array counts as its first texture
    assert_eq!(fits(&|_| ()), [true, true, false]);
    assert_eq!(fits(&|it| it.size.depth_or_array_layers = 5), [true, false, false]);
    assert_eq!(fits(&|it| it.size.width = 8), [true, false, false]);
    assert_eq!(fits(&|it| it.dimension = wgpu::TextureDimension::D3), [false, false, true]);
    assert_eq!(fits(&|it| it.format = TextureFormat::Depth32Float), [false; 3]);
    assert_eq!(fits(&|it| it.format = TextureFormat::Rgba8Uint), [false; 3]);
    assert_eq!(fits(&|it| it.usage = TextureUsages::RENDER_ATTACHMENT), [false; 3]);
    let samples = |it: &mut wgpu::TextureDescriptor| {
        it.size.depth_or_array_layers = 1;
        it.sample_count = 4;
    };
    assert_eq!(fits(&samples), [false; 3]);

    // One that could not be made or is gone, though it still says how large it is
    let slot = &slots[0];
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let broken = texture(&|it| it.size.width = 1 << 20);
    assert!(pollster::block_on(scope.pop()).is_some());
    let gone = texture(&|_| ());
    gone.destroy();
    for texture in [broken, gone] {
        assert!(slot.fill(texture).unwrap_err().to_string().contains("could not be made"));
    }
    tables.update();
}

#[test]
fn textures_can_be_loaded_on_many_threads() {
    let Some(gpu) = gpu() else { return };
    let viewer = Viewer::new(&gpu, TableSizes::default());
    let slots: Vec<Vec<TextureSlot>> = std::thread::scope(|scope| {
        let load = |thread: u8| {
            let tables = &viewer.tables;
            scope.spawn(move || {
                let mut slots = Vec::new();
                for i in 0..200u8 {
                    let loaded = TextureResource::load(tables, &dot(thread, i), Sizes::Any).unwrap();
                    // Some are given up while others are taken
                    drop(tables.reserve(TextureKind::D2));
                    slots.push(loaded.slot);
                }
                slots
            })
        };
        let threads: Vec<_> = (0..4).map(load).collect();
        // Frames go on meanwhile
        while threads.iter().any(|thread| !thread.is_finished()) {
            viewer.look(&[probe_index(TextureKind::D2, 0)]);
        }
        threads.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    let probes: Vec<_> = slots.iter().flatten().map(|slot| probe(slot, [0.5; 3], 0)).collect();
    let expected: Vec<_> = (0..4).flat_map(|thread| (0..200).map(move |i| dot_color(thread, i))).collect();
    assert_colors(&viewer.look(&probes), &expected);
}

#[test]
fn a_resource_says_what_the_file_does() {
    let Some(gpu) = gpu() else { return };
    let tables = TextureTables::new(&gpu, SMALL).unwrap();
    let mut bc1 = Dds { dw_width: 6, dw_height: 7, ..Default::default() };
    bc1.ddspf.dw_four_cc = "DXT1".to_owned();
    let mut file = pc(&bc1, &[0; 32]);
    let loaded = TextureResource::load(&tables, &file, Sizes::Any).unwrap();
    assert_eq!((loaded.width, loaded.height, loaded.legacy_srgb_bc1), (6, 7, true));
    let texture = loaded.slot.texture().unwrap();
    assert_eq!((texture.width(), texture.height(), texture.format()), (8, 8, TextureFormat::Bc1RgbaUnormSrgb));

    // Without a word, since it is on purpose
    let error = TextureResource::load(&tables, &file, Sizes::WholeBlocks).err().unwrap();
    assert!(error.is_expected() && error.to_string().contains("6 x 7"), "{error}");
    file.format = 108;
    let loaded = TextureResource::load(&tables, &file, Sizes::Any).unwrap();
    assert!(!loaded.legacy_srgb_bc1);
    file.bytes = file.bytes[..150].into();
    let error = TextureResource::load(&tables, &file, Sizes::Any).err().unwrap();
    assert!(!error.is_expected() && error.to_string().contains("22 bytes"), "{error}");
}

#[test]
fn nothing_panics_without_a_card() {
    let Some(gpu) = gpu() else { return };
    let tables = TextureTables::new(&gpu, SMALL).unwrap();
    let slot = tables.reserve(TextureKind::D2).unwrap();
    let texture = upload(&gpu, "test", &read(&dot(1, 1))).unwrap();
    gpu.device.destroy();
    assert_eq!(upload(&gpu, "test", &read(&dot(1, 1))).err(), Some(UploadError::Lost));
    let loaded = TextureResource::load(&tables, &dot(1, 1), Sizes::Any);
    let _ = slot.fill(texture);
    tables.update();
    drop((slot, loaded));
    tables.update();
    drop((tables.texture_group(), tables.cube_and_volume_group()));
    let _ = TextureTables::new(&gpu, SMALL);
    gpu.take_errors();
}

/// Every read of a table must go through the function that checks the index, and be marked as one that differs from pixel to
/// pixel, without which cards read the texture of a neighbour.
#[test]
fn shaders_read_the_tables_safely() {
    use wgpu::naga::{front::wgsl, valid, AddressSpace, Expression, TypeInner};
    let (name, source) = SHADERS[0];
    assert_eq!(name, "TexturePools.wgsl");
    let options = wgsl::Options { parse_doc_comments: false, capabilities: valid::Capabilities::all() };
    let module = wgsl::Frontend::new_with_options(options).parse(source).unwrap();
    let info =
        valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::all()).validate(&module).unwrap();
    let mut reads = 0;
    for (handle, function) in module.functions.iter() {
        for (_, expression) in function.expressions.iter() {
            let Expression::Access { base, index } = *expression else { continue };
            let Expression::GlobalVariable(global) = function.expressions[base] else { continue };
            let global = &module.global_variables[global];
            assert_eq!(global.space, AddressSpace::Handle);
            assert!(matches!(module.types[global.ty].inner, TypeInner::BindingArray { .. }));
            assert!(info[handle][index].uniformity.non_uniform_result.is_some());
            reads += 1;
        }
    }
    assert_eq!(reads, source.matches("(globalTextures").count());
}

/// The shaders of other packages too: whatever is in brackets after a table comes from the function that checks it
#[test]
fn no_shader_reads_a_table_without_a_check() {
    fn files(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "wgsl") {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    files(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
    let mut reads = 0;
    for path in &found {
        let source: String = std::fs::read_to_string(path).unwrap().split_whitespace().collect();
        for (table, check) in [
            ("globalTextures[", "TextureIndex("),
            ("globalTexturesCube[", "CubeTextureIndex("),
            ("globalTexturesVolume[", "VolumeTextureIndex("),
        ] {
            for (place, _) in source.match_indices(table) {
                assert!(source[place + table.len()..].starts_with(check), "{} in {}", table, path.display());
                reads += 1;
            }
        }
    }
    assert!(reads >= 8, "{reads} in {} files", found.len());
}

#[test]
fn generated_probe_grids_preserve_signed_hdr_values_and_interpolate_in_xyz() {
    let Some(gpu) = gpu() else { return };
    let viewer = Viewer::new(&gpu, SMALL);
    let samples: [[f32; 4]; 8] = std::array::from_fn(|i| [(i & 1) as f32, (i & 2) as f32, (i & 4) as f32, -0.25]);
    assert!(viewer.tables.upload_grid("bad grid", [1, 2, 2], &samples).is_err());
    let slot = viewer.tables.upload_grid("probes", [2, 2, 2], &samples).unwrap();
    let probes = [[0.25; 3], [0.5; 3], [0.75; 3], [0.25, 0.75, 0.25]].map(|at| probe(&slot, at, 0));
    assert_colors(&viewer.look(&probes), &[samples[0], [0.5, 1., 2., -0.25], samples[7], samples[2]]);
}

#[test]
fn lightmap_metadata_survives_the_texture_loader() {
    let Some(gpu) = gpu() else {
        return;
    };
    let viewer = Viewer::new(&gpu, SMALL);
    let mut texture = dx10(28, [2, 2, 1], 1, &[0; 16]);
    texture.float_struct = Some(sb_assets::tpf::FloatStruct { unk00: 0, values: vec![2., 4., 3., 1.] });
    let loaded = TextureResource::load(&viewer.tables, &texture, Sizes::Any).unwrap();
    assert_eq!(loaded.hdr_scale, Some(sb_io::Vector3::new(2., 4., 3.)));
}
