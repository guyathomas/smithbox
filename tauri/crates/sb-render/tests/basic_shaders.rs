//! That collision, navmeshes, markers, grids and untextured models look as in the C#, and can be clicked where they could be
//! there. `parity-app/Generators/RendererShadersBasic.cs` drew the same triangles with the shaders of the C#.

mod common;

use common::{gpu, is_metal, TestGpu};
use sb_io::{Matrix4x4, Vector4};
use sb_render::basic_shaders::{self, *};
use sb_render::gpu_core::*;
use sb_render::scene_core::*;
use sb_render::scene_pipeline::{self, *};
use sb_render::textures::TableSizes;
use serde_json::Value;
use wgpu::util::DeviceExt;
use wgpu::{BufferUsages, TextureFormat};

const SIZE: u32 = 32;
const PIXELS: usize = (SIZE * SIZE) as usize;
const CASES: &str = include_str!("fixtures/basic_shaders/cases.jsonl");
const PICTURES: &[u8] = include_bytes!("fixtures/basic_shaders/pictures.bin");
const FILES: &[ShaderFiles] = &[scene_pipeline::SHADERS, basic_shaders::SHADERS];

/// The shader and entry points for one of the C#
fn shader(name: &str) -> (ShaderKey, &'static str, &'static str) {
    let mut parts = name.split('_');
    let file = match parts.next().unwrap() {
        "Collision" => "Collision",
        "NavSolid" => "NavSolid",
        "NavWire" => "NavWire",
        "DebugWire" => "DebugWire",
        "ViewportGrid" => "ViewportGrid",
        "SimpleFlver" => "SimpleFlver",
        other => panic!("{other}"),
    };
    let start = (ShaderKey::new(file), "vs_main", "fs_main");
    parts.fold(start, |(key, vertex, fragment), part| match part {
        "selected" => (key.with(SELECTED), vertex, fragment),
        "focus" => (key.with(FOCUS), vertex, fragment),
        "wire" => (key.with(WIREFRAME), vertex, fragment),
        "Outline" => (key, "vs_outline", "fs_outline"),
        other => panic!("{other}"),
    })
}

fn numbers<const N: usize>(value: &Value) -> [f32; N] {
    let numbers: Vec<f32> = value.as_array().unwrap().iter().map(|number| number.as_f64().unwrap() as f32).collect();
    numbers.try_into().unwrap()
}

fn matrix(value: &Value) -> Matrix4x4 {
    let n = numbers::<16>(value);
    let row = |at: usize| Vector4::new(n[at], n[at + 1], n[at + 2], n[at + 3]);
    Matrix4x4::from_rows([row(0), row(4), row(8), row(12)])
}

fn whole(value: &Value) -> u32 {
    value.as_u64().unwrap() as u32
}

fn bytes(value: &Value) -> Vec<u8> {
    let digits = value.as_str().unwrap();
    (0..digits.len()).step_by(2).map(|at| u8::from_str_radix(&digits[at..at + 2], 16).unwrap()).collect()
}

fn params(values: &Value) -> SceneParams {
    let vector = |name: &str| {
        let [x, y, z, w] = numbers(&values[name]);
        Vector4::new(x, y, z, w)
    };
    let number = |name: &str| numbers::<1>(&values[name])[0];
    let mut params = SceneParams::new(matrix(&values["Projection"]), matrix(&values["View"]), vector("EyePosition"));
    params.simple_flver_brightness = number("SimpleFlver_Brightness");
    params.simple_flver_saturation = number("SimpleFlver_Saturation");
    params.selection_color = vector("SelectionColor");
    params.outline_color = vector("OutlineColor");
    params.enable_dithering = number("EnableDithering") as u32;
    params.enable_tinting = number("EnableTinting") as u32;
    params.dither_opacity = number("DitherOpacity");
    params.collision_opacity = number("CollisionOpacity");
    params.nav_volume_slice_height = number("NavVolumeSliceHeight");
    params.nav_volume_slice_flags = number("NavVolumeSliceFlags") as u32;
    params.camera_clip = vector("CameraClip");
    params.wireframe_color = vector("WireframeColor");
    params.wireframe_params = vector("WireframeParams");
    params
}

/// The material of the C#, by its meaning
fn material(bytes: &[u8]) -> DebugMaterial {
    let word = |at: usize| <[u8; 4]>::try_from(&bytes[at..at + 4]).unwrap();
    let (float, flags) = (|at| f32::from_le_bytes(word(at)), u32::from_le_bytes(word(12)));
    DebugMaterial {
        color: word(0),
        grid_cells: float(4),
        fade_distance: float(8),
        axis_lines: flags & 1 != 0,
        major_interval: (flags >> 16) as u16,
        offset: [float(16), float(20)],
        line_width: float(24),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Look {
    Usual,
    /// With [`WIREFRAME_CORNERS`]
    Corners,
    /// What can be clicked, in place of the colours
    Picking,
}

/// One case, ready to be drawn
struct Drawing<'a> {
    gpu: &'a TestGpu,
    resources: &'a SceneResources,
    case: &'a Value,
    view_layout: wgpu::BindGroupLayout,
    view: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    first_instance: u32,
    skin: u32,
    _slots: [BufferSlot; 3],
}

impl<'a> Drawing<'a> {
    fn new(gpu: &'a TestGpu, resources: &'a SceneResources, case: &'a Value) -> Self {
        let material_bytes = bytes(&case["Material"]);
        let material_slot = resources.materials.allocate(DebugMaterial::SIZE, DebugMaterial::SIZE).unwrap();
        let written = material(&material_bytes).to_bytes();
        assert_eq!(written, *material_bytes);
        material_slot.write(&written);

        let bone_bytes = bytes(&case["Bones"]);
        let bones = resources.bones.allocate(bone_bytes.len() as u64, 64).unwrap();
        bones.write(&bone_bytes);

        // Weights come after the bones, in the same slot here
        let skin = whole(&case["Skin"]);
        let is_weighted = skin >> 31 == 1;
        let tint = [0, 1].map(|at| whole(&case["Tint"][at]));
        let data = InstanceData {
            material: material_slot.index(DebugMaterial::SIZE),
            first_bone: bones.index(64),
            skin: if is_weighted { skin + bones.index(16) } else { skin },
            entity: whole(&case["Entity"]),
            tint,
            ..InstanceData::new(matrix(&case["World"]))
        };
        let instance = resources.instances.allocate(InstanceData::SIZE, InstanceData::SIZE).unwrap();
        instance.write(&data.to_bytes());

        let entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let view_layout = resources.pipelines.layout("view", &[entry]);
        let buffer = |contents: &[u8], usage| {
            gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage })
        };
        let scene = buffer(&params(&case["Params"]).to_bytes(), BufferUsages::UNIFORM);
        let view = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &view_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: scene.as_entire_binding() }],
        });
        Self {
            gpu,
            resources,
            case,
            view_layout,
            view,
            vertices: buffer(&bytes(&case["Vertices"]), BufferUsages::VERTEX),
            first_instance: instance.index(InstanceData::SIZE),
            skin,
            _slots: [material_slot, bones, instance],
        }
    }

    fn vertex_layout(&self, file: &str) -> VertexLayout {
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Sint8x4];
        let layout = |count: usize| VertexLayout {
            stride: u64::from(whole(&self.case["Stride"])),
            step: wgpu::VertexStepMode::Vertex,
            attributes: attributes[..count].to_vec(),
        };
        let own = match file.split('_').next().unwrap() {
            "Collision" | "NavSolid" => corner_vertices(),
            "NavWire" => line_vertices(),
            "SimpleFlver" => layout(2),
            _ => layout(1),
        };
        assert_eq!(own.stride, u64::from(whole(&self.case["Stride"])));
        own
    }

    /// The colours and the depth
    fn draw(&self, look: Look) -> [Vec<u8>; 2] {
        let name = self.case["Shader"].as_str().unwrap();
        let (mut key, vertex, fragment) = shader(name);
        if look == Look::Corners {
            key = key.with(WIREFRAME_CORNERS);
        }
        let picking = look == Look::Picking;
        let format = if picking { PICKING_FORMAT } else { TextureFormat::Rgba8Unorm };
        let is_lines = self.case["IsLines"].as_bool().unwrap();
        let desc = RenderPipelineDesc {
            vertex,
            fragment: Some(if picking { "fs_pick" } else { fragment }),
            constants: Constants::new()
                .with(LINEAR_OUTPUT, self.case["IsLinear"].as_bool().unwrap())
                .with(NORMAL_W_BONE, self.skin == 1),
            vertices: Some(self.vertex_layout(name)),
            primitive: wgpu::PrimitiveState {
                topology: if is_lines {
                    wgpu::PrimitiveTopology::LineList
                } else {
                    wgpu::PrimitiveTopology::TriangleList
                },
                cull_mode: (vertex == "vs_outline").then_some(wgpu::Face::Front),
                ..Default::default()
            },
            depth: Some(depth_state(true)),
            ..RenderPipelineDesc::new(key, self.resources.layouts(&self.view_layout), format)
        };
        let pipeline = self.resources.pipelines.render(&desc).unwrap();

        let shared = self.resources.update();
        let targets = [format, DEPTH_FORMAT].map(|format| self.gpu.target(SIZE, SIZE, format));
        let [color, depth] = targets.each_ref().map(|target| target.create_view(&Default::default()));
        let clear = if picking {
            wgpu::Color { r: f64::from(u32::MAX), g: 0.0, b: 0.0, a: 0.0 }
        } else {
            wgpu::Color { r: 0.2, g: 0.4, b: 0.6, a: 0.0 }
        };
        let mut encoder = self.gpu.encoder();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        let groups = [
            &self.view,
            &shared.instances,
            &shared.textures,
            &shared.cubes_and_volumes,
            &shared.materials,
            &shared.samplers,
            &shared.bones,
        ];
        for (number, group) in (0..).zip(groups) {
            pass.set_bind_group(number, group, &[]);
        }
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        let count = self.vertices.size() / u64::from(whole(&self.case["Stride"]));
        pass.draw(0..count as u32, self.first_instance..self.first_instance + 1);
        drop(pass);
        self.gpu.submit(encoder);
        targets.map(|target| read_texture(self.gpu, &target).unwrap().bytes)
    }
}

fn resources(gpu: &TestGpu) -> std::sync::Arc<SceneResources> {
    let textures = TableSizes { textures: 64, cubes: 4, volumes: 4, fill_up: false };
    let sizes = SceneSizes { instances: 1 << 14, grass: 960, materials: 1 << 12, bones: 1 << 14, textures };
    let resources = SceneResources::new(gpu, sizes, FILES).unwrap();
    // So that nothing is at the start of its pool
    for pool in [&resources.instances, &resources.materials, &resources.bones] {
        std::mem::forget(pool.allocate(192, 192).unwrap());
    }
    resources
}

#[test]
fn they_look_as_in_the_c_sharp() {
    let Some(gpu) = gpu() else { return };
    let resources = resources(&gpu);
    let mut wrong = Vec::new();
    let pictures = PICTURES.chunks(PIXELS * 4);
    assert_eq!(pictures.len(), CASES.lines().count());
    for (number, (line, expected)) in CASES.lines().zip(pictures).enumerate() {
        let case: Value = serde_json::from_str(line).unwrap();
        let is_wireframe = case["Shader"].as_str().unwrap().ends_with("_wire");
        let drawing = Drawing::new(&gpu, &resources, &case);
        let mut looks = vec![Look::Usual];
        if is_wireframe {
            looks = vec![Look::Corners];
            looks.extend(has_triangle_edges(&gpu).then_some(Look::Usual));
        }
        for look in looks {
            let [actual, _] = drawing.draw(look);
            let differs = |(a, b): &(&[u8], &[u8])| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 2);
            let count = actual.chunks(4).zip(expected.chunks(4)).filter(differs).count();
            // Cards may disagree on pixels at an edge
            if count > PIXELS / if is_metal(&gpu) { 32 } else { 200 } {
                wrong.push(format!("{number} {} {look:?}: {count} pixels", case["Shader"]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn they_are_clicked_as_in_the_c_sharp() {
    let Some(gpu) = gpu() else { return };
    let resources = resources(&gpu);
    let (mut hits, mut misses) = (0, 0);
    for (number, line) in CASES.lines().enumerate() {
        let case: Value = serde_json::from_str(line).unwrap();
        let picks = case["Picks"].as_array().unwrap();
        if picks.is_empty() {
            continue;
        }
        let [entities, depths] = Drawing::new(&gpu, &resources, &case).draw(Look::Picking);
        let word = |bytes: &[u8], at: usize| u32::from_le_bytes(bytes[at * 4..at * 4 + 4].try_into().unwrap());
        let shader = case["Shader"].as_str().unwrap();
        let reach = if shader == "DebugWire" { PICKING_REACH } else { 0 };
        for pick in picks {
            let [x, y] = [0, 1].map(|axis| whole(&pick["Cursor"][axis]));
            let near = |at: u32| at.saturating_sub(reach)..=(at + reach).min(SIZE - 1);
            let pixels = near(y).flat_map(|y| near(x).map(move |x| (y * SIZE + x) as usize));
            let hit = pixels.filter(|pixel| word(&entities, pixel * 2) != u32::MAX).max_by(|a, b| {
                let depth = |pixel: &usize| f32::from_bits(word(&depths, *pixel));
                depth(a).total_cmp(&depth(b))
            });
            let what = format!("{number} {shader} at {x}, {y}");
            let expected = whole(&pick["Entity"]);
            let Some(pixel) = hit else {
                assert_eq!(expected, u32::MAX, "{what}");
                misses += 1;
                continue;
            };
            assert_eq!([word(&entities, pixel * 2), word(&entities, pixel * 2 + 1)], [expected, reach], "{what}");
            if reach == 0 {
                // In reach of a line the C# can find any of its pixels
                let (depth, expected) = (f32::from_bits(word(&depths, pixel)), pick["Depth"].as_f64().unwrap() as f32);
                assert!((depth - expected).abs() < 1e-4, "{what}: {depth} instead of {expected}");
            }
            hits += 1;
        }
    }
    assert!(hits > 50 && misses > 50, "{hits} hits, {misses} misses");
}

#[test]
fn every_variant_compiles() {
    let packages: Vec<ShaderFiles> = [sb_render::gpu_core::SHADERS, sb_render::scene_core::SHADERS]
        .into_iter()
        .chain(FILES.iter().copied())
        .collect();
    let looks: [&[&'static str]; 3] = [&[], &[SELECTED], &[FOCUS]];
    let all = ["Collision", "NavSolid", "NavWire", "DebugWire", "ViewportGrid", "SimpleFlver"];
    for (name, look) in all.into_iter().flat_map(|name| looks.map(|look| (name, look))) {
        let key = look.iter().fold(ShaderKey::new(name), |key, define| key.with(define));
        check_shader(&packages, &key).unwrap();
        let key = key.with(WIREFRAME);
        check_shader(&packages, &key).unwrap();
        check_shader(&packages, &key.with(WIREFRAME_CORNERS)).unwrap();
    }
}
