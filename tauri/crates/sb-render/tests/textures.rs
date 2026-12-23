//! Textures: what is made of those of the games, compared with what the C# program puts on the graphics card
//! (parity-app/Generators/RendererTextures.cs), and the tables that shaders read them from.

mod common;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;

use common::{gpu, TestGpu};
use sb_assets::tpf::{Dds, DxgiFormat, HeaderDxt10, PixelFormat, Platform, TexHeader, TexType, Texture};
use sb_render::gpu_core::{read_buffer, read_texture, Pipelines, RenderPipelineDesc, Samplers, ShaderKey, Shaders};
use sb_render::textures::*;
use wgpu::{BufferUsages, ShaderStages, TextureFormat, TextureUsages};

/// SplitMix64, as in the generator
fn noise(seed: u64, length: usize) -> Vec<u8> {
    let mut state = seed;
    let next = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let mut bytes: Vec<u8> = std::iter::repeat_with(next).take(length.div_ceil(8)).flat_map(u64::to_le_bytes).collect();
    bytes.truncate(length);
    bytes
}

/// FNV-1a, folded to 32 bits
fn hash(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    format!("{:08x}", (hash ^ hash >> 32) as u32)
}

/// Vulkan's name of a format, as the C# has it
fn vulkan_name(format: TextureFormat) -> &'static str {
    match format {
        TextureFormat::Rgba8Unorm => "R8G8B8A8Unorm",
        TextureFormat::Rgba8UnormSrgb => "R8G8B8A8Srgb",
        TextureFormat::Bgra8Unorm => "B8G8R8A8Unorm",
        TextureFormat::Bgra8UnormSrgb => "B8G8R8A8Srgb",
        TextureFormat::Rgba16Float => "R16G16B16A16Sfloat",
        TextureFormat::Bc1RgbaUnorm => "Bc1RgbaUnormBlock",
        TextureFormat::Bc1RgbaUnormSrgb => "Bc1RgbaSrgbBlock",
        TextureFormat::Bc2RgbaUnorm => "Bc2UnormBlock",
        TextureFormat::Bc2RgbaUnormSrgb => "Bc2SrgbBlock",
        TextureFormat::Bc3RgbaUnorm => "Bc3UnormBlock",
        TextureFormat::Bc3RgbaUnormSrgb => "Bc3SrgbBlock",
        TextureFormat::Bc4RUnorm => "Bc4UnormBlock",
        TextureFormat::Bc4RSnorm => "Bc4SnormBlock",
        TextureFormat::Bc5RgUnorm => "Bc5UnormBlock",
        TextureFormat::Bc5RgSnorm => "Bc5SnormBlock",
        TextureFormat::Bc6hRgbUfloat => "Bc6hUfloatBlock",
        TextureFormat::Bc6hRgbFloat => "Bc6hSfloatBlock",
        TextureFormat::Bc7RgbaUnorm => "Bc7UnormBlock",
        TextureFormat::Bc7RgbaUnormSrgb => "Bc7SrgbBlock",
        other => panic!("{other:?}"),
    }
}

/// A line of the fixture: what a texture is made of, and what the C# made of it
struct Case<'a> {
    texture: Texture,
    sizes: Sizes,
    expected: Vec<&'a str>,
}

impl<'a> Case<'a> {
    fn new(line: &'a str, data: &[u8]) -> Self {
        let (input, expected) = line.split_once(" | ").unwrap();
        let words: Vec<&str> = input.split(' ').collect();
        let number = |index: usize| words[index].parse::<i64>().unwrap() as u32;
        let platform = match words[0] {
            "PC" => Platform::Pc,
            "PS3" => Platform::Ps3,
            "PS4" => Platform::Ps4,
            "NintendoSwitch2" => Platform::NintendoSwitch2,
            "Xbox360" => Platform::Xbox360,
            "Xbone" => Platform::Xbone,
            "PS5" => Platform::Ps5,
            other => panic!("{other}"),
        };
        let [format, kind, width, height, count, mips, dxgi_format, flags] = [1, 2, 3, 4, 5, 6, 7, 8].map(number);
        let four_cc = u32::from_str_radix(words[9], 16).unwrap();
        let four_cc: String = four_cc.to_be_bytes().map(char::from).iter().collect();
        let [bits, red, alpha, caps2, dimension] = [10, 11, 12, 13, 14].map(number);
        let name = words[15];

        let mut bytes = data[..number(17) as usize].to_vec();
        if platform == Platform::Pc {
            let dxgi_format = DxgiFormat(dxgi_format);
            let header10 = HeaderDxt10 { dxgi_format, resource_dimension: dimension, ..Default::default() };
            let dds = Dds {
                dw_width: width as i32,
                dw_height: height as i32,
                dw_depth: count as i32,
                dw_mip_map_count: mips as i32,
                dw_caps2: caps2,
                header10: (four_cc == "DX10").then_some(header10),
                ddspf: PixelFormat {
                    dw_flags: flags,
                    dw_four_cc: four_cc,
                    dw_rgb_bit_count: bits as i32,
                    dw_r_bit_mask: red,
                    dw_a_bit_mask: alpha,
                    ..Default::default()
                },
                ..Default::default()
            };
            bytes = dds.write(&bytes).unwrap();
        }
        let header = TexHeader {
            width: width as i16,
            height: height as i16,
            texture_count: count as i32,
            dxgi_format: dxgi_format as i32,
            ..Default::default()
        };
        let texture = Texture {
            name: if name == "-" { String::new() } else { name.to_owned() },
            platform,
            format: format as u8,
            r#type: TexType::try_from(kind as u8).unwrap(),
            mipmaps: mips as u8,
            bytes: bytes.into(),
            header: Some(header),
            ..Default::default()
        };
        let sizes = if number(16) == 1 { Sizes::WholeBlocks } else { Sizes::Any };
        Self { texture, sizes, expected: expected.split(' ').collect() }
    }
}

/// What the C# has in all layers of a level. It copies the six faces of a cube at once, as if those of a level were next to
/// each other. But a face has all of its levels first, so with several levels only the first face is right.
fn csharp_level(data: &TextureData, level: u32) -> Vec<u8> {
    let all: Vec<u8> = (0..data.layers()).flat_map(|layer| chain(data, layer)).collect();
    let start: usize = (0..level).map(|level| data.level(0, level).len()).sum();
    all[start..start + data.level(0, level).len() * data.layers() as usize].to_vec()
}

fn chain(data: &TextureData, layer: u32) -> Vec<u8> {
    (0..data.levels).flat_map(|level| data.level(layer, level)).copied().collect()
}

/// The bytes in the format of the C#, B5G5R5A1, for which there is none in wgpu
fn to_bgr5a1(rgba: &[u8]) -> Vec<u8> {
    let pack = |&[r, g, b, a]: &[u8; 4]| {
        let [r, g, b, a] = [r >> 3, g >> 3, b >> 3, a >> 7].map(u16::from);
        (a << 15 | r << 10 | g << 5 | b).to_le_bytes()
    };
    rgba.as_chunks().0.iter().flat_map(pack).collect()
}

/// As the fixture describes a texture that was uploaded
fn describe(data: &TextureData, is_bgr5a1: bool) -> Vec<String> {
    let kind = match data.kind {
        TextureKind::D2 => "2D",
        TextureKind::Cube => "Cube",
        TextureKind::Volume => "Volume",
    };
    let size = data.size();
    // The table, then the shape of the texture
    let mut words = vec![kind.to_owned(); 2];
    words.extend([size.width, size.height, size.depth_or_array_layers].map(|side| side.to_string()));
    words.push(if is_bgr5a1 { "B5G5R5A1UnormPack16" } else { vulkan_name(data.format) }.to_owned());
    words.push(u32::from(data.legacy_srgb_bc1).to_string());
    words.extend((0..data.levels).map(|level| {
        let bytes = csharp_level(data, level);
        hash(&if is_bgr5a1 { to_bgr5a1(&bytes) } else { bytes })
    }));
    words
}

/// What the C# can't do, and this can: PS4 formats whose block size it doesn't know, and uncompressed textures there other
/// than tables for colour grading
fn is_beyond_csharp(texture: &Texture) -> bool {
    let is_table = texture.header.as_ref().is_some_and(|header| header.width == 16) && texture.mipmaps == 1;
    texture.platform == Platform::Ps4
        && (matches!(texture.format, 24 | 33 | 38 | 112 | 113) || (texture.format == 105 && !is_table))
}

/// The words that can be compared. Of a texture that isn't in whole blocks, the C# shows levels whose data doesn't fit them.
fn comparable(texture: &Texture, actual: &[String], expected: &[&str]) -> usize {
    let dds = Dds::from_bytes(&texture.bytes);
    let is_cut = dds.is_ok_and(|dds| (dds.dw_width | dds.dw_height) % 4 != 0) && actual[5].starts_with("Bc");
    if is_cut {
        actual.len().min(expected.len())
    } else {
        expected.len()
    }
}

#[test]
fn textures_become_what_csharp_makes_of_them() {
    let data = noise(1, 0x100000);
    let mut wrong = Vec::new();
    let mut same = BTreeMap::<String, usize>::new();
    for line in include_str!("fixtures/textures/tpf.txt").lines() {
        let Case { texture, sizes, expected } = Case::new(line, &data);
        let actual = match TextureData::from_tpf(&texture, sizes) {
            Ok(data) => describe(&data, expected.get(5) == Some(&"B5G5R5A1UnormPack16")),
            Err(error) => vec![error.to_string()],
        };
        let is_same = match expected[..] {
            // It logs an error or says nothing. Here there is a reason for both
            ["error" | "nothing"] => actual.len() == 1,
            _ => {
                actual.len() > 1 && {
                    let count = comparable(&texture, &actual, &expected);
                    actual.len() >= count && actual[..count] == expected[..count]
                }
            }
        };
        if is_same {
            *same.entry(format!("{:?} {}", texture.platform, expected[0])).or_default() += 1;
        } else if !is_beyond_csharp(&texture) || actual.len() == 1 {
            wrong.push(format!("{line}\n    {}", actual.join(" ")));
        }
    }
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong[..wrong.len().min(20)].join("\n"));
    let enough = [
        ("Pc 2D", 300),
        ("Pc Cube", 70),
        ("Pc Volume", 40),
        ("Pc nothing", 200),
        ("Ps3 2D", 100),
        ("Ps3 Cube", 40),
        ("Ps3 Volume", 2),
        ("Ps4 2D", 300),
        ("Ps4 Cube", 15),
        ("NintendoSwitch2 2D", 40),
        ("NintendoSwitch2 Cube", 13),
    ];
    for (what, count) in enough {
        assert!(same.get(what).is_some_and(|&same| same >= count), "{what}: {same:?}");
    }
}

/// A PC texture with the header of DirectX 10
fn dx10(dxgi_format: u32, [width, height, depth]: [i32; 3], levels: i32, pixels: &[u8]) -> Texture {
    let resource_dimension = if depth > 1 { HeaderDxt10::TEXTURE3D } else { HeaderDxt10::TEXTURE2D };
    let dds = Dds {
        dw_width: width,
        dw_height: height,
        dw_depth: depth,
        dw_mip_map_count: levels,
        ddspf: PixelFormat { dw_flags: PixelFormat::DDPF_FOURCC, dw_four_cc: "DX10".to_owned(), ..Default::default() },
        header10: Some(HeaderDxt10 { dxgi_format: DxgiFormat(dxgi_format), resource_dimension, ..Default::default() }),
        ..Default::default()
    };
    pc(&dds, pixels)
}

fn pc(dds: &Dds, pixels: &[u8]) -> Texture {
    Texture { name: "texture".to_owned(), bytes: dds.write(pixels).unwrap().into(), ..Default::default() }
}

fn cube(mut texture: Texture) -> Texture {
    let mut dds = Dds::from_bytes(&texture.bytes).unwrap();
    dds.dw_caps2 = Dds::DDSCAPS2_CUBEMAP_ALLFACES;
    texture.bytes = dds.write(&texture.bytes[dds.data_offset()..]).unwrap().into();
    texture
}

fn read(texture: &Texture) -> TextureData {
    TextureData::from_tpf(texture, Sizes::Any).unwrap()
}

#[test]
fn damaged_textures_are_errors() {
    let error = |texture: &Texture| TextureData::from_tpf(texture, Sizes::Any).err().unwrap().to_string();
    let bytes = noise(1, 0x4000);
    assert!(error(&dx10(28, [4, 4, 1], 1, &bytes[..63])).contains("63 bytes"));
    assert!(error(&dx10(28, [0, 4, 1], 1, &bytes)).contains("0 x 4"));
    assert!(error(&dx10(28, [4, -4, 1], 1, &bytes)).contains("4 x -4"));
    assert!(error(&dx10(71, [i32::MAX, i32::MAX, i32::MAX], 1, &bytes)).contains("size"));
    assert!(error(&cube(dx10(28, [4, 8, 1], 1, &bytes))).contains("4 x 8"));
    assert!(error(&dx10(40, [4, 4, 1], 1, &bytes)).contains("DXGI format 40"));
    let mut file = dx10(28, [4, 4, 1], 1, &bytes);
    file.bytes = file.bytes[..100].into();
    assert!(matches!(TextureData::from_tpf(&file, Sizes::Any), Err(TextureError::File(_))));
    file.platform = Platform::Ps4;
    file.bytes = [1; 100].into();
    assert!(matches!(TextureData::from_tpf(&file, Sizes::Any), Err(TextureError::File(_))));

    let level = |data: &TextureData, layer, level| data.level(layer, level).len();
    let data = read(&dx10(28, [4, 4, 1], 2, &bytes));
    assert_eq!([level(&data, 0, 0), level(&data, 0, 1), level(&data, 0, 2), level(&data, 1, 0)], [64, 16, 0, 0]);
}

/// Whatever is in a file, it is an error or a texture whose levels are all there
#[test]
fn no_header_is_too_strange() {
    // Those of the Switch 2 become PC files, and sb-assets tests what it does with damaged ones
    const PLATFORMS: [Platform; 3] = [Platform::Pc, Platform::Ps3, Platform::Ps4];
    let bytes = noise(2, 0x4000);
    let numbers = noise(3, 6_000 * 64);
    let mut loaded = [0; 3];
    for (index, numbers) in numbers.as_chunks::<64>().0.iter().enumerate() {
        let numbers: Vec<u32> = numbers.as_chunks().0.iter().map(|&word| u32::from_le_bytes(word)).collect();
        // Of any size, but often small, which gets further
        let number = |index: usize| (numbers[index] >> [28, 26, 24, 16, 0][numbers[index] as usize % 5]) as i32;
        let format = [28, 71, 86, 98, numbers[4] % 116][numbers[4] as usize % 5];
        let pixels = &bytes[..numbers[0] as usize % bytes.len()];
        let size = [number(1), number(2), number(3)];
        let mut texture = dx10(format, size, number(5), pixels);
        if numbers[6].is_multiple_of(4) {
            texture = cube(texture);
        }
        texture.platform = PLATFORMS[index % 3];
        texture.header = Some(TexHeader {
            width: size[0] as i16,
            height: size[1] as i16,
            texture_count: number(7) >> 16,
            unk2: number(8) >> 28,
            dxgi_format: format as i32,
            ..Default::default()
        });
        if texture.platform != Platform::Pc {
            texture.bytes = pixels.into();
        }
        texture.format = numbers[9] as u8;
        texture.mipmaps = number(10) as u8;
        texture.r#type = TexType::try_from(numbers[11] as u8 % 4).unwrap();
        if let Ok(data) = TextureData::from_tpf(&texture, Sizes::Any) {
            loaded[index % 3] += 1;
            assert!(data.levels > 0);
            assert!((0..data.layers()).all(|layer| (0..data.levels).all(|level| !data.level(layer, level).is_empty())));
        }
    }
    assert!(loaded.iter().all(|&loaded| loaded > 100), "{loaded:?}");
}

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
        probe(&flat, [3.0, 1.0, 0.0], 1),
        probe(&flat, [0.0; 3], 0),
        probe(&volume, [0.0; 3], 0),
    ];
    viewer.tables.update();
    let [red, green] = [[1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0]];
    let expected = [red, green, green, [8.0, 4.0, 0.0, 1.0], [4.0, 2.0, 3.0, 1.0]];
    assert_colors(&viewer.finish(viewer.record(&probes, 2)), &expected);

    // And none of them past the end
    let outside = probes.map(|probe| Probe { index: 1 << 20, at: [0.0; 3], level: 0.0, ..probe });
    let expected = [GREY, GREY, GREY, [1.0, 1.0, 0.0, 1.0], [1.0; 4]];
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
        assert!(viewer.tables.update());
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
    assert!(!tables.has_changes() && !tables.update());
    let reserve = || tables.reserve(TextureKind::D2);
    let slots: Vec<_> = std::iter::from_fn(reserve).collect();
    assert_eq!(slots.iter().map(TextureSlot::index).collect::<Vec<_>>(), [4, 5, 6]);
    assert_eq!(tables.stats(TextureKind::D2), TableStats { size: 7, taken: 7, bound: 4 });
    let error = TextureResource::load(&tables, &dot(1, 1), Sizes::Any).err().unwrap();
    assert!(matches!(error, LoadError::Full(TextureKind::D2)) && !error.is_expected());

    // Nothing that shaders see has changed
    let [first, second, third]: [TextureSlot; 3] = slots.try_into().ok().unwrap();
    drop((third, first));
    assert!(!tables.has_changes() && !tables.update());
    assert_eq!([reserve(), reserve()].map(|slot| slot.unwrap().index()), [4, 6]);

    let texture = |slot: &TextureSlot| slot.texture();
    assert_eq!(texture(&second), None);
    let first_texture = upload(&gpu, "test", &read(&dot(1, 1))).unwrap();
    second.fill(first_texture.clone()).unwrap();
    assert_eq!(texture(&second), Some(first_texture));
    assert!(tables.has_changes() && tables.update());
    assert!(!tables.has_changes() && !tables.update());
    // In its place
    second.fill(upload(&gpu, "test", &read(&dot(2, 2))).unwrap()).unwrap();
    assert!(tables.update());
    drop(second);
    assert!(tables.update());

    // Too small for the defaults, and larger than an index can be
    let least = TextureTables::new(&gpu, TableSizes { textures: 0, cubes: 0, volumes: 0, fill_up: true }).unwrap();
    let kinds = [TextureKind::D2, TextureKind::Cube, TextureKind::Volume];
    assert_eq!(kinds.map(|kind| least.stats(kind).size), [4, 1, 1]);
    let error = TextureTables::new(&gpu, TableSizes { textures: u32::MAX, ..SMALL }).err().unwrap().to_string();
    assert!(error.contains("65536"), "{error}");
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
    assert!(tables.update());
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
