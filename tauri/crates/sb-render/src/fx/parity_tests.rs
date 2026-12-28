//! That particles look as those of the C#, on the same software card. The files are made by `parity-app/Generators/RendererParticles.cs`.

use std::sync::Arc;

use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};
use sb_viewport::{BoundingBox, CameraView, ViewMode, ViewportRect};
use serde_json::Value;
use wgpu::{BufferUsages, IndexFormat, RenderPipeline};

use super::*;
use crate::basic_shaders;
use crate::flver_geometry::VertexFormat;
use crate::gpu_core::{self, check_shader, layouts_of, memory_tests, read_texture, Gpu, ShaderFiles, ShaderKey};

use crate::parity_pictures::*;
use crate::scene_core::{scene_changes, RenderSet, SceneResources, SceneSizes};
use crate::scene_pipeline::{
    self, create_buffer, Frame, FrameInput, LightTables, LightingBuffer, NavVolumeSlice, Record, SceneTarget,
    ViewGroup, ViewLayout, ViewTextures, SCENE_FORMATS,
};
use crate::textures::{self, TableSizes};

const WIDTH: u32 = 32;
const HEIGHT: u32 = 20;
const FILES: &[ShaderFiles] = &[scene_pipeline::SHADERS, basic_shaders::SHADERS, SHADERS, TEST_FILES];

#[test]
fn shaders_read_what_is_written() {
    let files = [&[gpu_core::SHADERS, textures::SHADERS, crate::scene_core::SHADERS], FILES].concat();
    for shader in ["FxBillboard", "FxModel"] {
        let key = ShaderKey::new(shader);
        check_shader(&files, &key).unwrap();
        let layouts = layouts_of(&files, &key).unwrap();
        let (members, size) = &layouts["FxMaterial"];
        assert_eq!(members.iter().map(|entry| entry.1).collect::<Vec<_>>(), [0, 16, 32, 48]);
        assert_eq!(*size, Material::SIZE);
    }
}

// These are already in the coordinate system and angle units used by the GPU.
fn billboard(kind: &str, value: &Value) -> Billboard {
    let of = |name: &str| number(&value[name]);
    let mut item = match kind {
        "Segments" => {
            let mut item = Billboard::new(vector3(&value["A"]), Vector2::ONE, vector4(&value["ColorA"]));
            item.rows[4] = vector4(&value["Layer"]);
            item.rows[5] = vector3(&value["HalfA"]).extend(0.);
            item.rows[6] = vector3(&value["HalfB"]).extend(0.);
            item.rows[7] = vector4(&value["ColorB"]);
            item.rows[10] = vector3(&value["B"]).extend(0.);
            item
        }
        "Flares" => {
            let mut item = Billboard::new(vector3(&value["Source"]), vector2(&value["Size"]), vector4(&value["Color"]));
            item.rows[3] = Vector4::new(of("Offset"), of("Reflection"), 0., of("Radius"));
            item.rows[6] = Vector4::new(of("Diameter"), 0., 0., 0.);
            return item;
        }
        _ => {
            let mut item = Billboard::new(vector3(&value["Center"]), vector2(&value["Size"]), vector4(&value["Color"]));
            let turn = vector3(&value["Turn"]);
            item.rows[0].w = turn.z;
            item.rows[3] = Vector4::new(turn.x, turn.y, 0., of("Forward"));
            for i in 0..3 {
                item.rows[4 + i] = vector4(&value["Layers"][i]);
                item.rows[7 + i] = vector4(&value["Colors"][i]);
            }
            item.rows[10] = vector3(&value["Right"]).extend(0.);
            item.rows[11] = vector3(&value["Up"]).extend(0.);
            item
        }
    };
    item.rows[1].z = of("Frame");
    item.set_thresholds(of("Cut"), of("Fade"));
    item
}

fn billboard_material(kind: &str, value: &Value, textures: [u32; 3]) -> Material {
    let of = |name: &str| whole(&value[name]) as u32;
    let flag = |name: &str, mask| if is(&value[name]) { mask } else { 0 };
    let flags = flag("BlendsFrames", Material::INTERPOLATE)
        | flag("Fades", Material::DEPTH_BLEND)
        | flag("Premultiplies", Material::PREMULTIPLY)
        | flag("StretchesLast", Material::ROTATE_BEFORE_SCALE)
        | flag("IsPlain", Material::SOLID)
        | match kind {
            "Layers" => Material::MULTI_TEXTURE,
            "Distortion" => Material::DISTORTION,
            "RadialBlur" => Material::RADIAL_BLUR,
            "Flares" => Material::LENS_FLARE,
            _ => 0,
        };
    let has = [
        is(&value["HasTexture"]),
        is(&value["HasSecond"]) && matches!(kind, "Layers" | "Distortion"),
        is(&value["HasThird"]) && kind == "Layers",
    ];
    Material {
        textures: std::array::from_fn(|at| if has[at] { textures[at] } else { 0 }),
        layers: if kind == "Layers" { 3 } else { 1 },
        columns: of("Columns"),
        total_frames: of("Frames"),
        flags,
        orientation: match kind {
            "Segments" => 100,
            "Flares" => 101,
            _ => of("Orientation"),
        },
        blend: of("Blend"),
        opacity_mode: of("Opacity"),
        screen_params: of("How") | (of("Shape") << 4) | (of("Blurs") << 8),
        brightness: number(&value["Brightness"]),
        depth_fade: number(&value["FadeDistance"]),
    }
}

/// What a batch is drawn with
struct Draw {
    pipeline: RenderPipeline,
    vertices: wgpu::Buffer,
    count: u32,
    first: u32,
    particles: u32,
    _slots: [crate::gpu_core::BufferSlot; 2],
}

struct Bench {
    gpu: Arc<Gpu>,
    resources: Arc<SceneResources>,
    layout: Arc<ViewLayout>,
    pictures: Pictures,
    quad: Quad,
    scene: Arc<MeshScene>,
}

impl Bench {
    fn new(gpu: &Arc<Gpu>) -> Self {
        let textures = TableSizes { textures: 8, cubes: 4, volumes: 4, fill_up: false };
        let sizes = SceneSizes { instances: 8, grass: 8, materials: 256, bones: 8, textures };
        let resources = SceneResources::new(gpu, sizes, FILES).unwrap();
        let layout = Arc::new(ViewLayout::new(&resources).unwrap());
        let scene = MeshScene::new(&resources, &layout, RenderSet::Scene, scene_changes().0);
        Self {
            gpu: gpu.clone(),
            layout,
            pictures: Pictures::new(&resources),
            quad: Quad::new(&scene).unwrap(),
            scene,
            resources,
        }
    }

    fn prepare<T>(
        &self,
        shape: Geometry,
        material: Material,
        particles: &[T],
        write: fn(&T, &mut Vec<u8>, u32),
        vertices: &[u8],
    ) -> Draw {
        let resources = &self.resources;
        let desc = shape.describe(&self.scene, shape.style(material));
        let constants = resources.materials.allocate(Material::SIZE, Material::SIZE).unwrap();
        constants.write(&material.to_bytes());
        let mut bytes = Vec::new();
        particles.iter().for_each(|particle| write(particle, &mut bytes, constants.index(Material::SIZE)));
        let slot = resources.instances.allocate(bytes.len() as u64, shape.stride).unwrap();
        slot.write(&bytes);
        let buffer = create_buffer(&self.gpu, "test", vertices.len() as u64, BufferUsages::VERTEX).unwrap();
        self.gpu.queue.write_buffer(&buffer, 0, vertices);
        Draw {
            count: vertices.len() as u32 / desc.vertices.as_ref().unwrap().stride as u32,
            pipeline: resources.pipelines.render(&desc).unwrap(),
            vertices: buffer,
            first: slot.index(shape.stride),
            particles: particles.len() as u32,
            _slots: [slot, constants],
        }
    }

    fn billboards(&self, kind: &str, case: &Value, textures: [u32; 3]) -> Draw {
        let material = billboard_material(kind, &case["Material"], textures);
        let particles: Vec<_> =
            case["Particles"].as_array().unwrap().iter().map(|value| billboard(kind, value)).collect();
        let [a, b, c, d] = [[-0.5f32, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
        let corners: Vec<_> = [a, b, c, a, c, d].into_iter().flatten().flat_map(f32::to_le_bytes).collect();
        self.prepare((&self.quad).into(), material, &particles, Billboard::write, &corners)
    }

    fn models(&self, case: &Value, texture: u32, vertices: &[u8]) -> Draw {
        let value = &case["Material"];
        // The mesh has other attributes after these three
        let mut layout = VertexFormat::Standard.layout();
        layout.stride = 20;
        layout.attributes.truncate(3);
        let geometry = self.resources.geometry.add(vertices.to_vec(), 20, vec![0; 6]).unwrap();
        let nowhere = BoundingBox { min: Vector3::ZERO, max: Vector3::ZERO };
        let part = Submesh {
            number: 0,
            geometry: geometry.into(),
            vertices: layout,
            indices: 0..24,
            index_format: IndexFormat::Uint16,
            strip: false,
            cull_back: is(&value["Culls"]),
            opaque: is(&value["IsOpaque"]),
            uv_scale_1024: is(&value["Has1024"]),
            local_transform: Matrix4x4::IDENTITY,
            bounds: nowhere,
        };
        let material = Material {
            blend: whole(&value["Blend"]) as u32,
            textures: [if is(&value["HasTexture"]) { texture } else { 0 }, 0, 0],
            columns: whole(&value["Columns"]) as u32,
            total_frames: whole(&value["Frames"]) as u32,
            flags: if is(&value["IsLit"]) { Material::LIT } else { 0 },
            brightness: number(&value["Brightness"]),
            ..Default::default()
        };
        let particle = |value: &Value| ModelParticle {
            world: matrix(&value["World"]),
            color: vector4(&value["Color"]),
            uv_offset: vector2(&value["Offset"]),
            frame: number(&value["Frame"]),
        };
        let particles: Vec<_> = case["Particles"].as_array().unwrap().iter().map(particle).collect();
        self.prepare((&part).into(), material, &particles, ModelParticle::write, vertices)
    }
}

#[test]
fn particles_look_as_in_the_csharp() {
    let Some((_alone, gpu)) = memory_tests::gpu() else { return };
    let bench = Bench::new(&gpu);
    let Bench { resources, layout, pictures, .. } = &bench;
    let settings = Default::default();
    let mut bytes = include_bytes!("../../tests/fixtures/particles/cases.bin").as_slice();
    let mut take = |size: u32| {
        let (part, rest) = bytes.split_at(size as usize);
        bytes = rest;
        part
    };
    let mut wrong = Vec::new();
    let mut seen = std::collections::BTreeMap::new();
    for (line, case) in (1..).zip(include_str!("../../tests/fixtures/particles/cases.jsonl").lines()) {
        let case: Value = serde_json::from_str(case).unwrap();
        let kind = case["Kind"].as_str().unwrap();
        let pixels = WIDTH * HEIGHT;
        let (light, depth) = (take(pixels * 8), take(pixels * 4));
        let slots = [(); 3].map(|()| pictures.texture([WIDTH, HEIGHT], take(pixels * 4)));
        let numbers = std::array::from_fn(|at| slots[at].index().into());
        let draw = match kind {
            "Models" => bench.models(&case, numbers[0], take(24 * 20)),
            _ => bench.billboards(kind, &case, numbers),
        };
        let expected = take(pixels * 8);
        // The C# looks for the source of a flare in the wrong half of the depth
        let mirrored = depth.rchunks(WIDTH as usize * 4).flatten().copied().collect::<Vec<u8>>();
        let depth = if kind == "Flares" { &mirrored } else { depth };

        let (view, projection) = (matrix(&case["View"]), matrix(&case["Projection"]));
        let input = FrameInput {
            view: CameraView {
                mode: ViewMode::Perspective,
                rect: ViewportRect { x: 0, y: 0, width: WIDTH as i32, height: HEIGHT as i32 },
                position: vector3(&case["Eye"]),
                forward: Vector3::UNIT_Z,
                view,
                drawn_view: view,
                projection,
                view_projection: view * projection,
                is_slicing: false,
            },
            focus_distance: 1.0,
            settings: &settings,
            game: ProjectType::ER,
            is_map_editor: false,
            lighting: None,
            part_lighting: &[],
            lights: &[],
            tables: LightTables::default(),
            material_time: 0.0,
            nav_volume_slice: NavVolumeSlice::default(),
            env_map: 0,
            cube_texture: &|_| None,
        };
        let mut frame = Frame::new(&input);
        frame.params.scene_depth_texture = is(&case["HasDepth"]).into();
        let lighting = LightingBuffer::new(&gpu).unwrap();
        lighting.write(&gpu, &frame.lighting_sets);
        let groups = resources.update();
        let mut main = ViewGroup::new(layout, &lighting).unwrap();
        main.write(&gpu, &frame.params);
        let textures = ViewTextures {
            scene_depth: Some(pictures.depth([WIDTH, HEIGHT], depth)),
            scene_color: Some(pictures.upload(SCENE_FORMATS[0], [WIDTH, HEIGHT], light)),
            ..Default::default()
        };
        let view = main.with(layout, &textures).clone();
        let empty = vec![0; expected.len()];
        let colors = std::array::from_fn(|at| {
            let size = SCENE_FORMATS[at].block_copy_size(None).unwrap() * pixels;
            let bytes = if at == 0 { light } else { &empty[..size as usize] };
            pictures.upload(SCENE_FORMATS[at], [WIDTH, HEIGHT], bytes)
        });
        let target = SceneTarget::of(&gpu, colors);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let mut pass = target.begin(&mut encoder, "particles", None);
        pass.set_pipeline(&draw.pipeline);
        let shared =
            [&groups.instances, &groups.textures, &groups.cubes_and_volumes, &groups.materials, &groups.samplers];
        pass.set_bind_group(0, &view, &[]);
        for (at, group) in (1..).zip(shared) {
            pass.set_bind_group(at, group, &[]);
        }
        pass.set_bind_group(6, &groups.bones, &[]);
        pass.set_vertex_buffer(0, draw.vertices.slice(..));
        pass.draw(0..draw.count, draw.first..draw.first + draw.particles);
        drop(pass);
        gpu.queue.submit([encoder.finish()]);
        let ours = read_texture(&gpu, target.color().texture()).unwrap().bytes;
        let apart = differs(&ours, expected, light);
        if apart > 0.01 {
            wrong.push(format!("line {line}, {kind}: {apart}, {} pixels", count_apart(&ours, expected, light)));
        }
        if differs(light, expected, light) > 0.1 {
            *seen.entry(kind.to_owned()).or_insert(0) += 1;
        }
    }
    assert!(bytes.is_empty());
    assert!(wrong.is_empty(), "{}\n{seen:?}", wrong.join("\n"));
    assert!(seen.len() == 7 && seen.values().all(|count| *count >= 7), "{seen:?}");
}

fn count_apart(ours: &[u8], theirs: &[u8], before: &[u8]) -> usize {
    let pixels = ours.chunks(8).zip(theirs.chunks(8)).zip(before.chunks(8));
    pixels.filter(|((ours, theirs), before)| differs(ours, theirs, before) > 0.01).count()
}
