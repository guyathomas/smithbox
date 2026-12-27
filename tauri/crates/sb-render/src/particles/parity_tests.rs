//! That particles look as those of the C#, on the same software card. The files are made by `parity-app/Generators/RendererParticles.cs`.

use std::sync::Arc;

use sb_contract::ProjectType;
use sb_io::{Vector2, Vector3, Vector4};
use sb_viewport::{BoundingBox, CameraView, ViewMode, ViewportRect};
use serde_json::Value;
use wgpu::{BufferUsages, Face, IndexFormat, RenderPipeline};

use super::billboards::BillboardRecord;
use super::models::ModelRecord;
use super::*;
use crate::basic_shaders;
use crate::flver_geometry::VertexFormat;
use crate::gpu_core::{
    self, check_shader, layouts_of, memory_tests, read_texture, Constants, Gpu, ShaderFiles, ShaderKey,
};
use crate::mesh_proxies::MeshPart;
use crate::parity_pictures::*;
use crate::scene_core::{RenderSet, SceneResources, SceneSizes};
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
    let records = [
        ("FxBillboard", "fxMaterial", BillboardRecord::fields(), BillboardRecord::SIZE),
        ("FxModel", "fxModelMaterial", ModelRecord::fields(), ModelRecord::SIZE),
    ];
    for (shader, name, fields, size) in records {
        check_shader(&files, &ShaderKey::new(shader)).unwrap();
        let layouts = layouts_of(&files, &ShaderKey::new(shader)).unwrap();
        let (members, theirs) = &layouts[name];
        let starts: Vec<u64> = members.iter().map(|member| member.1).collect();
        assert_eq!(fields.iter().map(|field| field.1).collect::<Vec<_>>(), starts, "{name}: {members:?}");
        assert_eq!(size, *theirs, "{name}");
    }
    for (shader, name, size) in
        [("FxBillboard", "fxParticle", Quad::PARTICLE_SIZE), ("FxModel", "fxModelParticle", ModelShape::PARTICLE_SIZE)]
    {
        assert_eq!(layouts_of(&files, &ShaderKey::new(shader)).unwrap()[name].1, size, "{name}");
    }
}

fn layer(value: &Value) -> TextureLayer {
    let Vector4 { x, y, z, w } = vector4(value);
    TextureLayer { offset: Vector2::new(x, y), scale: Vector2::new(z, w) }
}

fn billboard(kind: &str, value: &Value) -> Billboard {
    let of = |name: &str| number(&value[name]);
    match kind {
        "Segments" => {
            let end = |name: &str| SegmentEnd {
                position: vector3(&value[name]),
                half_width: vector3(&value[format!("Half{name}")]),
                color: vector4(&value[format!("Color{name}")]),
            };
            Billboard::from(&Segment {
                ends: [end("A"), end("B")],
                frame: of("Frame"),
                cut_below: of("Cut"),
                fade_below: of("Fade"),
                layer: layer(&value["Layer"]),
            })
        }
        "Flares" => Billboard::from(&Flare {
            source: vector3(&value["Source"]),
            source_diameter: of("Diameter"),
            size: vector2(&value["Size"]),
            color: vector4(&value["Color"]),
            offset: of("Offset"),
            reflection: Reflection::from_file(whole(&value["Reflection"])),
            fade_radius: of("Radius"),
        }),
        _ => {
            let Vector4 { x: intensity, y: radius, z: angle, w: blur } = vector4(&value["Layers"][2]);
            let shows_scene = matches!(kind, "Distortion" | "RadialBlur");
            Billboard::from(&Sprite {
                center: vector3(&value["Center"]),
                size: vector2(&value["Size"]),
                turn: vector3(&value["Turn"]),
                color: vector4(&value["Color"]),
                frame: of("Frame"),
                cut_below: of("Cut"),
                fade_below: of("Fade"),
                depth_offset: of("Forward"),
                layers: std::array::from_fn(|at| layer(&value["Layers"][at])),
                layer_colors: std::array::from_fn(|at| vector4(&value["Colors"][at])),
                strength: shows_scene.then_some(EffectStrength { intensity, radius, angle, blur }),
                node_right: vector3(&value["Right"]),
                node_up: vector3(&value["Up"]),
            })
        }
    }
}

/// And the numbers of its textures, which can only be loaded from files otherwise
fn billboard_material(kind: &str, value: &Value, textures: [u32; 3]) -> (BillboardMaterial, [u32; 4]) {
    let bulges = whole(&value["Shape"]) != 0;
    let effect = match kind {
        "Layers" => {
            let opacity = LayerOpacity::from_file(whole(&value["Opacity"]));
            BillboardEffect::Layers { second: None, third: None, opacity }
        }
        "Distortion" => {
            BillboardEffect::Distortion { how: Distortion::from_file(whole(&value["How"])), normal_map: None, bulges }
        }
        "RadialBlur" => BillboardEffect::RadialBlur { iterations: whole(&value["Blurs"]) as u32, bulges },
        _ => BillboardEffect::None,
    };
    let material = BillboardMaterial {
        facing: match kind {
            "Segments" => Facing::Segments,
            "Flares" => Facing::Flares,
            _ => Facing::from_file(whole(&value["Orientation"])),
        },
        blend: ParticleBlend::from_file(whole(&value["Blend"])),
        texture: None,
        columns: whole(&value["Columns"]) as u32,
        frames: whole(&value["Frames"]) as u32,
        blends_frames: is(&value["BlendsFrames"]),
        depth_fade: if is(&value["Fades"]) { number(&value["FadeDistance"]) } else { 0.0 },
        multiplies_opacity: is(&value["Premultiplies"]),
        stretches_last: is(&value["StretchesLast"]),
        is_plain: is(&value["IsPlain"]),
        effect,
        brightness: number(&value["Brightness"]),
    };
    let has = [
        is(&value["HasTexture"]),
        is(&value["HasSecond"]) && matches!(kind, "Layers" | "Distortion"),
        is(&value["HasThird"]) && kind == "Layers",
    ];
    let [a, b, c] = std::array::from_fn(|at| if has[at] { textures[at] } else { 0 });
    (material, [a, b, c, 0])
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
}

impl Bench {
    fn new(gpu: &Arc<Gpu>) -> Self {
        let textures = TableSizes { textures: 8, cubes: 4, volumes: 4, fill_up: false };
        let sizes = SceneSizes { instances: 8, grass: 8, materials: 256, bones: 8, textures };
        let resources = SceneResources::new(gpu, sizes, FILES).unwrap();
        Self {
            gpu: gpu.clone(),
            layout: Arc::new(ViewLayout::new(&resources).unwrap()),
            pictures: Pictures::new(&resources),
            quad: Quad::new(&resources).unwrap(),
            resources,
        }
    }

    fn prepare<S: ParticleShape>(
        &self,
        shape: &S,
        look: S::Pipelines,
        record: &[u8],
        particles: &[S::Particle],
        vertices: &[u8],
    ) -> Draw {
        let resources = &self.resources;
        let desc = shape.describe(look, RenderSet::Scene, &self.layout.all(resources));
        let material = resources.materials.allocate(S::MATERIAL_SIZE, S::MATERIAL_SIZE).unwrap();
        material.write(record);
        let mut bytes = Vec::new();
        particles.iter().for_each(|particle| shape.write(particle, material.index(S::MATERIAL_SIZE), &mut bytes));
        let slot = resources.instances.allocate(bytes.len() as u64, S::PARTICLE_SIZE).unwrap();
        slot.write(&bytes);
        let buffer = create_buffer(&self.gpu, "test", vertices.len() as u64, BufferUsages::VERTEX).unwrap();
        self.gpu.queue.write_buffer(&buffer, 0, vertices);
        Draw {
            count: vertices.len() as u32 / desc.vertices.as_ref().unwrap().stride as u32,
            pipeline: resources.pipelines.render(&desc).unwrap(),
            vertices: buffer,
            first: slot.index(S::PARTICLE_SIZE),
            particles: particles.len() as u32,
            _slots: [slot, material],
        }
    }

    fn billboards(&self, kind: &str, case: &Value, textures: [u32; 3]) -> Draw {
        let (material, textures) = billboard_material(kind, &case["Material"], textures);
        let mut record = material.record();
        record.textures = textures;
        let particles: Vec<_> =
            case["Particles"].as_array().unwrap().iter().map(|value| billboard(kind, value)).collect();
        let corners = Quad::outline().points.into_iter().flat_map(|corner| [corner.x, corner.y, corner.z]);
        let corners: Vec<u8> = corners.flat_map(f32::to_le_bytes).collect();
        self.prepare(&self.quad, self.quad.pipelines(&material), &record.to_bytes(), &particles, &corners)
    }

    fn models(&self, case: &Value, texture: u32, vertices: &[u8]) -> Draw {
        let value = &case["Material"];
        // The mesh has other attributes after these three
        let mut layout = VertexFormat::Standard.layout();
        layout.stride = 20;
        layout.attributes.truncate(3);
        let geometry = self.resources.geometry.add(vertices.to_vec(), 20, vec![0; 6]).unwrap();
        let nowhere = BoundingBox { min: Vector3::ZERO, max: Vector3::ZERO };
        let shader = ShaderKey::new("FlverShader");
        let mut part = MeshPart::new(shader, geometry.into(), layout, IndexFormat::Uint16, nowhere);
        part.is_transparent = !is(&value["IsOpaque"]);
        part.cull = is(&value["Culls"]).then_some(Face::Back);
        part.constants = Constants::new().with(51, is(&value["Has1024"]));
        let shape = ModelShape::new(part.into()).unwrap();
        let material = ModelMaterial {
            blend: ParticleBlend::from_file(whole(&value["Blend"])),
            albedo: None,
            columns: whole(&value["Columns"]) as u32,
            frames: whole(&value["Frames"]) as u32,
            is_shaded: is(&value["IsLit"]),
            brightness: number(&value["Brightness"]),
        };
        let mut record = material.record();
        record.sheet[0] = if is(&value["HasTexture"]) { texture } else { 0 };
        let particle = |value: &Value| ModelParticle {
            world: matrix(&value["World"]),
            color: vector4(&value["Color"]),
            uv_offset: vector2(&value["Offset"]),
            frame: number(&value["Frame"]),
        };
        let particles: Vec<_> = case["Particles"].as_array().unwrap().iter().map(particle).collect();
        self.prepare(&shape, material.blend, &record.to_bytes(), &particles, vertices)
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
            luts: None,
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
