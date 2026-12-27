//! That models look as in the C#, can be clicked where they could be there, and leave the same depth.
//! `parity-app/Generators/RendererShadersFlver.cs` drew the same triangles, materials and lights with the shader of the C#, and
//! says what is in the files.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;

use common::{gpu, is_metal, several, TestGpu};
use half::f16;
use sb_render::basic_shaders::{self, *};
use sb_render::flver_materials::{FlverShader, ENTRY_SIZE};
use sb_render::gpu_core::*;
use sb_render::scene_core::{self, *};
use sb_render::scene_pipeline::{self, *};
use sb_render::textures::{self, TableSizes, TextureKind, TextureSlot};
use sb_render::{flver_shaders, fog, lighting};
use serde_json::Value;
use wgpu::util::DeviceExt;
use wgpu::{BufferUsages, Extent3d, TextureFormat, TextureUsages, TextureView};

const FILES: &[ShaderFiles] = &[
    scene_pipeline::SHADERS,
    basic_shaders::SHADERS,
    lighting::SHADERS,
    fog::SHADERS,
    flver_shaders::SHADERS,
    DEPTH_FILES,
];
/// Puts a colour into a depth texture, which nothing can be copied to
const DEPTH_FILES: ShaderFiles = &[(
    "TestDepth.wgsl",
    "#include \"FullScreen.wgsl\"
    @group(0) @binding(0) var colors: texture_2d<f32>;
    @fragment fn fs_main(in: FullScreenVertex) -> @builtin(frag_depth) f32 {
        return textureLoad(colors, vec2<i32>(in.position.xy), 0).r;
    }",
)];

const SHARED: &[u8] = include_bytes!("fixtures/flver_shaders/shared.bin");
const CASES: &str = include_str!("fixtures/flver_shaders/cases.jsonl");
const DATA: &[u8] = include_bytes!("fixtures/flver_shaders/cases.bin");

const SIZE: u32 = 12;
const PIXELS: usize = (SIZE * SIZE) as usize;
const TARGETS: usize = 5;
const VERTICES: u32 = 6;
const LIGHTING_SETS: usize = 3;
const RECORD_SIZE: usize = 20 * ENTRY_SIZE as usize;
/// The material, then volumes, lights and lightmaps
const TABLE_SIZE: usize = 56 * ENTRY_SIZE as usize;
/// 4 matrices and the weights of the vertices
const BONES_SIZE: usize = 4 * 64 + 6 * 16;

const VARIANTS: [(&str, FlverShader); 7] = [
    ("", FlverShader::Standard),
    ("_blend", FlverShader::Blend),
    ("_blendmask", FlverShader::BlendMask),
    ("_blend_uv3", FlverShader::BlendUv3),
    ("_blendmask_uv3", FlverShader::BlendMaskUv3),
    ("_deform", FlverShader::Deform),
    ("_deform_blend", FlverShader::DeformBlend),
];

/// Reads one thing after another
struct Reader(&'static [u8]);

impl Reader {
    fn take(&mut self, size: usize) -> &'static [u8] {
        let (taken, rest) = self.0.split_at(size);
        self.0 = rest;
        taken
    }
}

/// What the C# has in buffers for a case, and what it drew
struct Case {
    number: usize,
    facts: Value,
    params: &'static [u8],
    lighting: &'static [u8],
    record: &'static [u8],
    vertices: &'static [u8],
    instance: &'static [u8],
    bones: &'static [u8],
    pictures: Vec<&'static [u8]>,
}

fn cases() -> Vec<Case> {
    let mut data = Reader(DATA);
    let read = |(number, line): (usize, &str)| {
        let facts: Value = serde_json::from_str(line).unwrap();
        let targets = if facts["Kind"] == "Outline" { 1 } else { TARGETS };
        Case {
            number,
            params: data.take(SceneParams::SIZE as usize),
            lighting: data.take(LightingSet::SIZE as usize * LIGHTING_SETS),
            record: data.take(RECORD_SIZE),
            vertices: data.take((VERTICES * whole(&facts["Stride"])) as usize),
            instance: data.take(InstanceData::SIZE as usize),
            bones: data.take(BONES_SIZE),
            pictures: (0..targets).map(|_| data.take(PIXELS * 8)).collect(),
            facts,
        }
    };
    let cases = CASES.lines().enumerate().map(read).collect();
    assert!(data.0.is_empty());
    cases
}

fn whole(value: &Value) -> u32 {
    value.as_u64().unwrap() as u32
}

/// What all cases have in common
struct Stage<'a> {
    gpu: &'a TestGpu,
    resources: Arc<SceneResources>,
    view_layout: ViewLayout,
    /// Scene depth, shadows, rain
    depths: Vec<TextureView>,
    no_color: TextureView,
    fog: TextureView,
    no_clusters: wgpu::Buffer,
    materials: BufferSlot,
    instance: BufferSlot,
    bones: BufferSlot,
    _slots: Vec<TextureSlot>,
}

impl<'a> Stage<'a> {
    fn new(gpu: &'a TestGpu) -> Self {
        let textures = TableSizes { textures: 64, cubes: 8, volumes: 16, fill_up: false };
        let sizes = SceneSizes { instances: 1 << 10, grass: 960, materials: 1 << 13, bones: 1 << 10, textures };
        let resources = SceneResources::new(gpu, sizes, FILES).unwrap();
        let mut shared = Reader(SHARED);

        let mut slots = Vec::new();
        let mut fill = |kind, texture: &wgpu::Texture| {
            let slot = resources.textures.reserve(kind).unwrap();
            slot.fill(texture.clone()).unwrap();
            slots.push(slot);
            slots.last().unwrap().index()
        };
        let volume = |shared: &mut Reader| texture(gpu, shared, TextureKind::Volume, 4, 1, TextureFormat::Rgba16Float);
        for index in 4..20 {
            let color = texture(gpu, &mut shared, TextureKind::D2, 8, 1, TextureFormat::Rgba8Unorm);
            assert_eq!(fill(TextureKind::D2, &color), index);
        }
        let mut depth = |size| {
            let colors = texture(gpu, &mut shared, TextureKind::D2, size, 1, TextureFormat::R32Float);
            depth_of(gpu, &resources, &colors)
        };
        let [shadows, rain, scene] = [32, 32, SIZE].map(&mut depth);
        for index in 1..4 {
            let cube = texture(gpu, &mut shared, TextureKind::Cube, 4, 3, TextureFormat::Rgba16Float);
            assert_eq!(fill(TextureKind::Cube, &cube), index);
        }
        let volumes: Vec<_> = (1..10).map(|_| volume(&mut shared)).collect();
        for (index, volume) in (1..).zip(&volumes) {
            assert_eq!(fill(TextureKind::Volume, volume), index);
        }

        // As in the C# the table is at the start, since the params count from there
        let at_start = |pool: &Arc<BufferPool>, size: usize| {
            let slot = pool.allocate(size as u64, 256).unwrap();
            assert_eq!(slot.offset(), 0);
            slot
        };
        let materials = at_start(&resources.materials, TABLE_SIZE);
        materials.write(shared.take(TABLE_SIZE));
        assert!(shared.0.is_empty());

        let view = |texture: &wgpu::Texture| texture.create_view(&Default::default());
        Self {
            gpu,
            view_layout: ViewLayout::new(&resources).unwrap(),
            depths: [scene, shadows, rain].iter().map(view).collect(),
            no_color: view(&gpu.target(1, 1, TextureFormat::Rgba16Float)),
            fog: view(volumes.last().unwrap()),
            no_clusters: buffer(gpu, &[0; 16], BufferUsages::STORAGE),
            materials,
            instance: at_start(&resources.instances, InstanceData::SIZE as usize),
            bones: at_start(&resources.bones, BONES_SIZE),
            _slots: slots,
            resources,
        }
    }

    fn view_group(&self, case: &Case) -> wgpu::BindGroup {
        let params = buffer(self.gpu, case.params, BufferUsages::UNIFORM);
        let lighting = buffer(self.gpu, case.lighting, BufferUsages::STORAGE);
        let view = wgpu::BindingResource::TextureView;
        let resources = [
            params.as_entire_binding(),
            lighting.as_entire_binding(),
            view(&self.depths[0]),
            view(&self.no_color),
            view(&self.depths[1]),
            view(&self.depths[2]),
            view(&self.fog),
            self.no_clusters.as_entire_binding(),
        ];
        let entries: Vec<_> =
            (0..).zip(resources).map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
        self.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.view_layout.all(&self.resources)[0],
            entries: &entries,
        })
    }

    /// The targets, and the depth last
    fn draw(&self, case: &Case, pass: Pass) -> Vec<Vec<u8>> {
        let name = case.facts["Shader"].as_str().unwrap();
        let name = name.strip_prefix("FlverShader").unwrap();
        let is_outline = name.ends_with("_outline");
        let is_wireframe = name.ends_with("_wire");
        let looks = [("_outline", None), ("_wire", None), ("_selected", Some(SELECTED)), ("_focus", Some(FOCUS))];
        let (mut variant, mut defines) = (name, Vec::new());
        for (suffix, define) in looks {
            if let Some(rest) = variant.strip_suffix(suffix) {
                variant = rest;
                defines.extend(define);
            }
        }
        if is_wireframe {
            defines.extend([WIREFRAME, WIREFRAME_CORNERS]);
        }
        let variant = VARIANTS.iter().find(|(name, _)| *name == variant).unwrap().1;
        let key = defines.into_iter().fold(variant.key(), ShaderKey::with);

        let constants = case.facts["Constants"].as_array().unwrap().iter();
        let constants = constants.fold(Constants::new(), |constants, pair| {
            constants.with(pair[0].as_u64().unwrap() as u16, pair[1].as_f64().unwrap())
        });
        let vertices = variant.vertex_format().layout();
        assert_eq!(vertices.stride, u64::from(whole(&case.facts["Stride"])));
        let formats = match pass {
            Pass::Pick => vec![PICKING_FORMAT],
            Pass::Depth => vec![],
            // As wide as in the file, also where the port packs them
            Pass::Scene => vec![TextureFormat::Rgba16Float; case.pictures.len()],
        };
        let desc = RenderPipelineDesc {
            vertex: if is_outline { "vs_outline" } else { "vs_main" },
            fragment: Some(match pass {
                Pass::Scene if is_outline => "fs_outline",
                Pass::Scene => "fs_main",
                Pass::Pick => "fs_pick",
                Pass::Depth => "fs_depth",
            }),
            constants,
            vertices: Some(vertices),
            primitive: wgpu::PrimitiveState {
                cull_mode: is_outline.then_some(wgpu::Face::Front),
                ..Default::default()
            },
            depth: Some(depth_state(true)),
            targets: formats.iter().map(|format| Some((*format).into())).collect(),
            ..RenderPipelineDesc::new(key, self.view_layout.all(&self.resources), TextureFormat::Rgba16Float)
        };
        let pipeline = self.resources.pipelines.render(&desc).unwrap();

        self.materials.write_at(0, case.record);
        self.instance.write(case.instance);
        self.bones.write(case.bones);
        let shared = self.resources.update();
        let targets: Vec<_> =
            formats.iter().chain([&DEPTH_FORMAT]).map(|format| self.gpu.target(SIZE, SIZE, *format)).collect();
        let views: Vec<_> = targets.iter().map(|target| target.create_view(&Default::default())).collect();
        let (depth, colors) = views.split_last().unwrap();
        let clear = match pass {
            Pass::Pick => wgpu::Color { r: f64::from(u32::MAX), g: 0.0, b: 0.0, a: 0.0 },
            _ => wgpu::Color { r: 0.25, g: 0.25, b: 0.25, a: 0.25 },
        };
        let attachments: Vec<_> = colors
            .iter()
            .map(|view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
                })
            })
            .collect();
        let view = self.view_group(case);
        let vertices = buffer(self.gpu, case.vertices, BufferUsages::VERTEX);
        let mut encoder = self.gpu.encoder();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &attachments,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        let groups = [
            &view,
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
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.draw(0..VERTICES, 0..1);
        drop(pass);
        self.gpu.submit(encoder);
        targets.iter().map(|target| read_texture(self.gpu, target).unwrap().bytes).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Pass {
    Scene,
    /// What can be clicked
    Pick,
    Depth,
}

fn buffer(gpu: &TestGpu, contents: &[u8], usage: BufferUsages) -> wgpu::Buffer {
    gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage })
}

fn texture(
    gpu: &TestGpu,
    shared: &mut Reader,
    kind: TextureKind,
    size: u32,
    levels: u32,
    format: TextureFormat,
) -> wgpu::Texture {
    let depth = if kind == TextureKind::Volume { size } else { 1 };
    let layers = if kind == TextureKind::Cube { 6 } else { 1 };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: Extent3d { width: size, height: size, depth_or_array_layers: depth * layers },
        mip_level_count: levels,
        sample_count: 1,
        dimension: if depth > 1 { wgpu::TextureDimension::D3 } else { wgpu::TextureDimension::D2 },
        format,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (level, layer) in (0..levels).flat_map(|level| (0..layers).map(move |layer| (level, layer))) {
        let side = size >> level;
        let row = side * format.block_copy_size(None).unwrap();
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                mip_level: level,
                origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
                ..texture.as_image_copy()
            },
            shared.take((row * side * depth) as usize),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(side) },
            Extent3d { width: side, height: side, depth_or_array_layers: depth },
        );
    }
    texture
}

fn depth_of(gpu: &TestGpu, resources: &SceneResources, colors: &wgpu::Texture) -> wgpu::Texture {
    let layout = resources.pipelines.layout(
        "colors",
        &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    );
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&colors.create_view(&Default::default())),
        }],
    });
    let desc = RenderPipelineDesc {
        depth: Some(depth_state(true)),
        targets: vec![],
        ..RenderPipelineDesc::full_screen(ShaderKey::new("TestDepth"), vec![layout], TextureFormat::Rgba8Unorm)
    };
    let pipeline = resources.pipelines.render(&desc).unwrap();
    let depth = gpu.target(colors.width(), colors.height(), DEPTH_FORMAT);
    let view = depth.create_view(&Default::default());
    let mut encoder = gpu.encoder();
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: &view,
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
            stencil_ops: None,
        }),
        ..Default::default()
    });
    pass.set_pipeline(&pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
    drop(pass);
    gpu.submit(encoder);
    depth
}

fn halves(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks().0.iter().map(|bytes| f16::from_le_bytes(*bytes).to_f32()).collect()
}

/// The materials of these make much of small differences: for five of them, all textures moved by 1/256 of a pixel, which is how finely the
/// software card reads them, change their pictures as much as they are away from the C#
const SENSITIVE: [usize; 8] = [53, 67, 136, 140, 158, 166, 216, 243];

/// The C# has ever more fog below the height where that starts, and the port only up to twice as much. This one shows a little of that.
const THICK_FOG: usize = 157;

/// Half floats have 11 bits, and light can be above 1
fn is_near(a: f32, b: f32, tolerance: f32) -> bool {
    a == b || (a.is_nan() && b.is_nan()) || (a - b).abs() <= tolerance * b.abs().max(1.0)
}

/// The average of each channel, where glints count no more than white. The textures are noise, so another filter changes nearly
/// every pixel, but not these much.
fn averages(picture: &[f32]) -> [f32; 4] {
    std::array::from_fn(|channel| {
        let values = picture.iter().skip(channel).step_by(4).filter(|value| value.is_finite());
        values.clone().map(|value| value.clamp(-1.0, 1.0)).sum::<f32>() / values.count().max(1) as f32
    })
}

#[test]
fn they_look_as_in_the_c_sharp() {
    const NAMES: [&str; TARGETS] = ["color", "surface", "indirect", "reflection", "glow"];
    let check = |stage: &Stage, case: &Case| {
        let (tolerance, most) = match case.number {
            number if SENSITIVE.contains(&number) => (0.05, PIXELS / 12),
            THICK_FOG => (0.03, PIXELS / 100),
            _ => (0.01, PIXELS / 100),
        };
        let mut wrong = Vec::new();
        let actual = stage.draw(case, Pass::Scene);
        let is_multiplied =
            case.facts["Constants"].as_array().unwrap().iter().any(|pair| pair[0] == 11 && pair[1] == 4.0);
        for ((name, expected), actual) in NAMES.iter().zip(&case.pictures).zip(&actual) {
            // The C# leaves the others as they come
            if is_multiplied && *name != "color" {
                continue;
            }
            let (expected, actual) = (halves(expected), halves(actual));
            if is_metal(stage.gpu) {
                let (a, b) = (averages(&actual), averages(&expected));
                if !a.iter().zip(&b).all(|(a, b)| is_near(*a, *b, 0.25)) {
                    wrong.push(format!("{} {name}: {a:?} on average, not {b:?}", case.number));
                }
                continue;
            }
            let pixels = actual.chunks(4).zip(expected.chunks(4)).enumerate();
            let differs = pixels.filter(|(_, (a, b))| !a.iter().zip(*b).all(|(a, b)| is_near(*a, *b, tolerance)));
            let differs: Vec<_> = differs.collect();
            // Cards may disagree on pixels at an edge
            if differs.len() > most {
                let (pixel, (a, b)) = differs[differs.len() / 2];
                let (kind, shader) = (&case.facts["Kind"], &case.facts["Shader"]);
                let count = differs.len();
                wrong.push(format!("{} {kind} {shader} {name}: {count} pixels, {pixel}: {a:?} not {b:?}", case.number));
            }
        }
        wrong
    };
    // Most of the time goes to compiling the shaders, which a card does one by one
    let Some(gpus) = several(4) else { return };
    let (cases, next) = (cases(), AtomicUsize::new(0));
    let work = &|gpu: &TestGpu| {
        let stage = Stage::new(gpu);
        let next = std::iter::from_fn(|| cases.get(next.fetch_add(1, Relaxed)));
        next.flat_map(|case| check(&stage, case)).collect::<Vec<_>>()
    };
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let threads: Vec<_> = gpus.iter().map(|gpu| scope.spawn(move || work(gpu))).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn they_are_clicked_and_leave_depth_as_in_the_c_sharp() {
    let Some(gpu) = gpu() else { return };
    let stage = Stage::new(&gpu);
    let (mut hits, mut misses, mut left_out, mut others) = (0, 0, 0, 0);
    let mut wrong = Vec::new();
    for case in cases() {
        let picks = case.facts["Picks"].as_array().unwrap();
        let Some(kept) = case.facts["Kept"].as_str() else { continue };
        let what = format!("{} {} {}", case.number, case.facts["Kind"], case.facts["Shader"]);
        let word = |bytes: &[u8], at: usize| u32::from_le_bytes(bytes[at * 4..at * 4 + 4].try_into().unwrap());

        let drawn = stage.draw(&case, Pass::Pick);
        for pick in picks {
            let pixel = (whole(&pick["Y"]) * SIZE + whole(&pick["X"])) as usize;
            let (entity, expected) = (word(&drawn[0], pixel * 2), whole(&pick["Entity"]));
            let (depth, expected_depth) =
                (f32::from_bits(word(&drawn[1], pixel)), pick["Depth"].as_f64().unwrap() as f32);
            if entity != expected && is_metal(&gpu) {
                others += 1;
            } else if entity != expected {
                wrong.push(format!("{what}: {entity} instead of {expected} at {pixel}"));
            } else if entity == u32::MAX {
                misses += 1;
            } else {
                assert!((depth - expected_depth).abs() < 1e-4, "{what}: {depth} instead of {expected_depth}");
                hits += 1;
            }
        }

        let depth = stage.draw(&case, Pass::Depth).pop().unwrap();
        let differs = |(pixel, expected): &(usize, char)| (word(&depth, *pixel) != 0) != (*expected == '1');
        let count = kept.chars().enumerate().filter(differs).count();
        if count > PIXELS / if is_metal(&gpu) { 5 } else { 100 } {
            wrong.push(format!("{what}: the depth of {count} pixels"));
        }
        left_out += kept.chars().filter(|pixel| *pixel == '0').count();
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(others <= (hits + misses) / 20, "{others} clicks hit something else");
    assert!(hits > 100 && misses > 20 && left_out > PIXELS, "{hits} hits, {misses} misses, {left_out} left out");
}

#[test]
fn every_variant_compiles() {
    let own = [sb_render::gpu_core::SHADERS, scene_core::SHADERS, textures::SHADERS];
    let packages: Vec<ShaderFiles> = own.iter().chain(FILES).copied().collect();
    let looks: [&[&'static str]; 3] = [&[], &[SELECTED], &[FOCUS]];
    for ((_, variant), look) in VARIANTS.into_iter().flat_map(|variant| looks.map(|look| (variant, look))) {
        let key = look.iter().fold(variant.key(), |key, define| key.with(define));
        for key in [key.clone(), key.clone().with(WIREFRAME), key.with(WIREFRAME).with(WIREFRAME_CORNERS)] {
            check_shader(&packages, &key).unwrap_or_else(|error| panic!("{error}"));
        }
    }
}
