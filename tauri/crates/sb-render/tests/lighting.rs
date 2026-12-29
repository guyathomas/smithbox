//! That the clusters of a view list what the C# lists, and that shaders find all lights and light volumes in them that they
//! would find in the whole tables. Also what is in the tables. The files are made by `parity-app/Generators/RendererLighting.cs`.

mod common;

use std::sync::{Arc, Mutex};

use common::{gpu, TestGpu};
use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_render::gpu_core::{read_buffer, Constants, RenderPipelineDesc, ShaderFiles, ShaderKey};
use sb_render::lighting::*;
use sb_render::presenter::TARGET_FORMAT;
use sb_render::scene_core::{RenderScene, SceneResources, SceneSizes};
use sb_render::scene_pipeline::*;
use sb_render::textures::TableSizes;
use sb_render::{lighting, scene_pipeline};
use sb_settings::ViewportSettings;
use sb_viewport::{CameraView, ViewMode, ViewportRect};
use serde_json::Value;
use wgpu::{BufferUsages, TextureFormat};

macro_rules! lines {
    ($name:literal) => {
        include_str!(concat!("fixtures/lighting/", $name, ".jsonl"))
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
    };
}

const CLUSTERS: usize = 16 * 9 * 24;
/// Rows of 16 bytes in a cluster, and where its volumes are
const STRIDE: usize = 21;
const VOLUMES: usize = 17;
const OVERFLOW: u32 = u32::MAX;
const SIZE: u32 = 64;

/// Each pixel goes through the lights and the volumes of a point of the world, once in the lists and once in the whole tables. Red
/// and green are what it finds there of the lights, or of the volumes, blue and alpha how many there were to go through.
const FILES: ShaderFiles = &[(
    "Probe.wgsl",
    "#include \"FullScreen.wgsl\"
    #include \"SceneLights.wgsl\"
    @id(0) override volumes: bool = false;

    fn Point(at: vec2<f32>) -> vec3<f32> {
        let pixel = vec2<u32>(at);
        let depth = exp2(f32(pixel.x * 7u + pixel.y * 13u) % 53.0 / 53.0 * 8.0 - 1.0);
        // A little of it is outside of the view
        let ndc = (at / 64.0 * 2.0 - 1.0) * 1.1;
        let sight = vec3<f32>(ndc / vec2<f32>(sceneparam.projection[0][0], sceneparam.projection[1][1]), -1.0) * depth;
        let view = mat3x3<f32>(sceneparam.view[0].xyz, sceneparam.view[1].xyz, sceneparam.view[2].xyz);
        return sceneparam.eye.xyz + transpose(view) * sight;
    }

    // Depends on the order too
    fn Mix(found: u32, i: u32) -> u32 { return found * 31u + i + 1u; }

    fn Reaches(i: u32, P: vec3<f32>) -> bool {
        if volumes {
            let volume = LightVolumeEntry(i);
            return all(P >= volume.boundsMin.xyz) && all(P <= volume.boundsMax.xyz);
        }
        let light = MapLightEntry(i).light;
        return light.positionRange.w <= 0.0 || light.directionType.w < 0.5
            || distance(P, light.positionRange.xyz) <= light.positionRange.w;
    }

    @fragment fn fs_main(in: FullScreenVertex) -> @location(0) vec4<u32> {
        let P = Point(in.position.xy);
        var list = MapLightsAt(P);
        var all = sceneparam.mapLightCount;
        if volumes {
            list = LightVolumesAt(P);
            all = sceneparam.irradianceVolumeCount;
        }
        var found = vec2<u32>(0u);
        for (var n = 0u; n < list.count; n++) {
            let i = InList(list, n);
            if Reaches(i, P) { found.x = Mix(found.x, i); }
        }
        for (var i = 0u; i < all; i++) {
            if Reaches(i, P) { found.y = Mix(found.y, i); }
        }
        return vec4<u32>(found, list.count, all);
    }",
)];

struct Stage {
    resources: Arc<SceneResources>,
    pipeline: ScenePipeline,
    scene: RenderScene,
    lights: MapLightTable,
    volumes: LightVolumeTable,
    settings: ViewportSettings,
    seen: Arc<Mutex<Seen>>,
    /// By the lights and by the volumes
    found: [wgpu::Buffer; 2],
    gpu: TestGpu,
}

/// What the last frame had
#[derive(Default)]
struct Seen {
    clusters: Option<wgpu::Buffer>,
    is_built: bool,
}

/// Runs the probe after the clusters are there
struct Probe {
    pipelines: [wgpu::RenderPipeline; 2],
    targets: [wgpu::Texture; 2],
    /// What was drawn, for reading
    found: [wgpu::Buffer; 2],
    seen: Arc<Mutex<Seen>>,
}

impl ScenePass for Probe {
    fn name(&self) -> &'static str {
        "probe"
    }

    fn prepare(&mut self, frame: &mut Frame, _scene: &RenderScene, textures: &mut ViewTextures) {
        let mut seen = self.seen.lock().unwrap();
        seen.clusters = textures.light_clusters.clone();
        seen.is_built = frame.params.light_clusters_built == 1;
    }

    fn before_scene(&mut self, draw: &mut SceneDraw) {
        for ((pipeline, target), found) in self.pipelines.iter().zip(&self.targets).zip(&self.found) {
            let view = target.create_view(&Default::default());
            let mut pass = draw.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Default::default(),
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            let groups = draw.groups;
            let all = [
                draw.view,
                &groups.instances,
                &groups.textures,
                &groups.cubes_and_volumes,
                &groups.materials,
                &groups.samplers,
                &groups.bones,
            ];
            (0..).zip(all).for_each(|(i, group)| pass.set_bind_group(i, group, &[]));
            pass.draw(0..3, 0..1);
            drop(pass);
            let layout =
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE * 16), rows_per_image: None };
            let to = wgpu::TexelCopyBufferInfo { buffer: found, layout };
            draw.encoder.copy_texture_to_buffer(target.as_image_copy(), to, target.size());
        }
    }
}

impl Stage {
    fn new() -> Option<Self> {
        let gpu = gpu()?;
        let textures = TableSizes { textures: 64, cubes: 4, volumes: 4, fill_up: false };
        let sizes = SceneSizes { instances: 1 << 14, grass: 960, materials: 1 << 12, bones: 1 << 10, textures };
        let resources = SceneResources::new(&gpu, sizes, &[lighting::SHADERS, scene_pipeline::SHADERS, FILES]).unwrap();
        let layout = Arc::new(ViewLayout::new(&resources).unwrap());
        let seen = Arc::<Mutex<Seen>>::default();
        let format = TextureFormat::Rgba32Uint;
        let pipelines = [false, true].map(|volumes| {
            let desc = RenderPipelineDesc::full_screen(ShaderKey::new("Probe"), layout.all(&resources), format);
            let desc = RenderPipelineDesc { constants: Constants::new().with(0, volumes), ..desc };
            resources.pipelines.render(&desc).unwrap()
        });
        let targets = [(); 2].map(|()| gpu.target(SIZE, SIZE, format));
        let found = [(); 2].map(|()| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("found"),
                size: u64::from(SIZE * SIZE * 16),
                usage: BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let mut pipeline = ScenePipeline::new(&resources, &layout).unwrap();
        pipeline.add_pass(Box::new(LightClusters::new(&resources).unwrap()));
        pipeline.add_pass(Box::new(Probe { pipelines, targets, found: found.clone(), seen: seen.clone() }));
        Some(Self {
            lights: MapLightTable::new(&resources).unwrap(),
            volumes: LightVolumeTable::new(&resources, LightVolumeTable::CAPACITY).unwrap(),
            pipeline,
            scene: RenderScene::new(),
            settings: ViewportSettings { Viewport_Render_Mode: 1, Viewport_GI_Enable: true, ..Default::default() },
            resources,
            seen,
            found,
            gpu,
        })
    }

    fn draw(&mut self, eye: Vector3, view: Matrix4x4, projection: Matrix4x4) {
        let input = FrameInput {
            view: CameraView {
                mode: ViewMode::Perspective,
                rect: ViewportRect { x: 0, y: 0, width: SIZE as i32, height: SIZE as i32 },
                position: eye,
                forward: -Vector3::UNIT_Z,
                view,
                drawn_view: view,
                projection,
                view_projection: view * projection,
                is_slicing: false,
            },
            focus_distance: 1.0,
            settings: &self.settings,
            game: ProjectType::ER,
            is_map_editor: true,
            lighting: None,
            part_lighting: &[],
            lights: &[],
            tables: LightTables {
                volumes: Some(self.volumes.volumes()),
                lights: Some(self.lights.range()),
                lightmaps: 0,
            },
            material_time: 0.0,
            nav_volume_slice: NavVolumeSlice::default(),
            env_map: 0,
            cube_texture: &|_| None,
        };
        let target = self.gpu.target(SIZE, SIZE, TARGET_FORMAT);
        assert!(self.pipeline.draw(&self.scene, &input, &target.create_view(&Default::default())));
    }

    /// The rows of all clusters
    fn clusters(&self) -> Vec<[u32; 4]> {
        let buffer = self.seen.lock().unwrap().clusters.clone().expect("there are no clusters");
        rows(&read_buffer(&self.gpu, &buffer, 0..buffer.size()).unwrap())
    }
}

fn rows(bytes: &[u8]) -> Vec<[u32; 4]> {
    let word = |bytes: &[u8]| u32::from_le_bytes(bytes.try_into().unwrap());
    bytes.chunks(16).map(|row| [0, 4, 8, 12].map(|at| word(&row[at..at + 4]))).collect()
}

fn numbers(value: &Value) -> Vec<f32> {
    value.as_array().unwrap().iter().map(|number| number.as_f64().unwrap() as f32).collect()
}

fn vector(value: &Value) -> Vector3 {
    let v = numbers(value);
    Vector3::new(v[0], v[1], v[2])
}

fn matrix(value: &Value) -> Matrix4x4 {
    let v = numbers(value);
    Matrix4x4::from_rows([0, 4, 8, 12].map(|i| Vector4::new(v[i], v[i + 1], v[i + 2], v[i + 3])))
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
}

fn light_record(hex: &Value) -> MapLightRecord {
    let v: Vec<f32> =
        bytes(hex.as_str().unwrap()).chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let row = |i: usize| Vector4::new(v[i * 4], v[i * 4 + 1], v[i * 4 + 2], v[i * 4 + 3]);
    let light = LightRecord { position_range: row(0), direction_type: row(1), color_intensity: row(2), spot: row(3) };
    MapLightRecord { light, specular: row(4), shape: row(5) }
}

fn volume(min: Vector3, max: Vector3) -> LightVolumeRecord {
    let mut volume = LightVolumeRecord::EMPTY;
    (volume.bounds_min, volume.bounds_max) = (min.extend(0.0), max.extend(0.0));
    volume
}

/// The numbers a cluster lists, whose rows begin at `first`
fn listed(cluster: &[[u32; 4]], first: usize, count: u32) -> Vec<u32> {
    let one = |i: usize| (cluster[first + i / 8][i % 8 / 2] >> (i % 2 * 16)) & 0xFFFF;
    let numbers: Vec<u32> = (0..count as usize).map(one).collect();
    assert!(numbers.is_sorted_by(|a, b| a < b), "{numbers:?}");
    numbers
}

impl Stage {
    /// Whether the shader finds the same in the lists as in the whole tables. How many lights, and volumes, there were to go through, and
    /// how many there are, in all pixels together.
    #[track_caller]
    fn check_found(&self) -> [[u64; 2]; 2] {
        [0, 1].map(|i| {
            let pixels = rows(&read_buffer(&self.gpu, &self.found[i], 0..self.found[i].size()).unwrap());
            let wrong = pixels.iter().filter(|pixel| pixel[0] != pixel[1]).count();
            assert_eq!(wrong, 0, "pixels that find something else");
            [2, 3].map(|part| pixels.iter().map(|pixel| u64::from(pixel[part])).sum())
        })
    }
}

#[test]
fn clusters_list_what_those_of_the_csharp_do() {
    let Some(mut stage) = Stage::new() else { return };
    // RendererLighting.cs dispatches the cluster shader with the recorded projection.
    // TAA would move the tile boundaries by a different fraction of a pixel in each view.
    stage.settings.Viewport_Post_Taa = false;
    let records: Vec<MapLightRecord> = lines!("lights").map(|light| light_record(&light["Bytes"])).collect();
    let expected = include_bytes!("fixtures/lighting/clusters.bin");
    let expected: Vec<u32> = expected.chunks(4).map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap())).collect();
    let mut entries = [0, 0];
    for (number, (case, expected)) in lines!("views").zip(expected.chunks(CLUSTERS)).enumerate() {
        let chosen = case["Lights"].as_array().unwrap().iter().map(|light| records[light.as_u64().unwrap() as usize]);
        stage.lights.write(&chosen.collect::<Vec<_>>());
        let volumes = case["Volumes"].as_array().unwrap().iter().map(|v| volume(vector(&v[0]), vector(&v[1])));
        stage.volumes.write(&volumes.collect::<Vec<_>>(), 1.0);
        stage.draw(vector(&case["Eye"]), matrix(&case["View"]), matrix(&case["Projection"]));

        let clusters = stage.clusters();
        assert_eq!(clusters.len(), CLUSTERS * STRIDE);
        let mut others = 0;
        for (cluster, expected) in clusters.chunks(STRIDE).zip(expected) {
            let [lights, volumes, ..] = cluster[0];
            let bits = |numbers: Vec<u32>, first: u32| numbers.iter().fold(0, |bits, i| bits | 1u32 << (first + i));
            let ours = bits(listed(cluster, 1, lights), 0) | bits(listed(cluster, VOLUMES, volumes), 24);
            others += (ours ^ expected).count_ones();
            entries[0] += lights;
            entries[1] += volumes;
        }
        // The matrices are inverted elsewhere, so that a light that just touches a cluster can fall on the other side
        assert!(others <= 3, "view {number}: {others} entries differ");
        stage.check_found();
    }
    assert!(entries.iter().all(|&count| count > 2000), "{entries:?}");
}

/// Numbers from 0 to 1
struct Random(u64);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    fn place(&mut self, reach: f32) -> Vector3 {
        let mut one = || (self.next() * 2.0 - 1.0) * reach;
        Vector3::new(one(), one(), one())
    }
}

fn light(position: Vector3, range: f32) -> MapLightRecord {
    MapLight::from(SceneLight { position, range, ..Default::default() }).record()
}

/// A camera of 90 degrees at the middle, which looks along -z
fn camera() -> (Vector3, Matrix4x4, Matrix4x4) {
    let near = 0.1;
    let rows = [
        Vector4::new(1.0, 0.0, 0.0, 0.0),
        Vector4::new(0.0, 1.0, 0.0, 0.0),
        Vector4::new(0.0, 0.0, 0.0, -1.0),
        Vector4::new(0.0, 0.0, near, 0.0),
    ];
    (Vector3::ZERO, Matrix4x4::IDENTITY, Matrix4x4::from_rows(rows))
}

#[test]
fn shaders_find_the_same_in_the_lists_as_in_the_whole_tables() {
    let Some(mut stage) = Stage::new() else { return };
    let mut random = Random(1);
    let (eye, view, projection) = camera();
    let lights: Vec<_> = (0..900).map(|_| light(random.place(100.0), 1.0 + random.next() * 12.0)).collect();
    let volumes: Vec<_> = (0..200)
        .map(|_| {
            let (middle, half) = (random.place(100.0), random.place(6.0));
            let half = Vector3::new(half.x.abs(), half.y.abs(), half.z.abs());
            volume(middle - half, middle + half)
        })
        .collect();
    stage.lights.write(&lights);
    stage.volumes.write(&volumes, 1.0);
    stage.draw(eye, view, projection);
    let look = stage.pipeline.look();
    assert_eq!(look.lights, 900);
    assert_eq!(look.volumes, (200, 1.0));
    for [gone_through, all] in stage.check_found() {
        // The pixels at the edge go through all
        assert!(gone_through * 3 < all, "{gone_through} of {all}");
    }

    // More than a cluster holds, around the camera
    let crowd: Vec<_> = (0..200).map(|_| light(random.place(5.0), 10.0)).chain(lights).collect();
    stage.lights.write(&crowd);
    stage.volumes.write(&vec![volume(-Vector3::ONE * 50.0, Vector3::ONE * 50.0); 40], 1.0);
    stage.draw(eye, view, projection);
    assert_eq!(stage.pipeline.look().lights, MapLightTable::CAPACITY as u32);
    assert_eq!(stage.pipeline.look().volumes.0, 40);
    stage.check_found();
    let counts: Vec<[u32; 4]> = stage.clusters().chunks(STRIDE).map(|cluster| cluster[0]).collect();
    for kind in [0, 1] {
        assert!(counts.iter().any(|count| count[kind] == OVERFLOW) && counts.iter().any(|count| count[kind] < 128));
    }

    // Exactly as many as fit
    stage.lights.write(&vec![light(Vector3::ZERO, 0.0); 128]);
    stage.volumes.write(&vec![volume(-Vector3::ONE * 1e6, Vector3::ONE * 1e6); 32], 1.0);
    stage.draw(eye, view, projection);
    stage.check_found();
    for cluster in stage.clusters().chunks(STRIDE) {
        assert_eq!(cluster[0], [128, 32, 0, 0]);
        assert_eq!(listed(cluster, 1, 128), (0..128).collect::<Vec<_>>());
        assert_eq!(listed(cluster, VOLUMES, 32), (0..32).collect::<Vec<_>>());
    }
}

#[test]
fn without_clusters_shaders_go_through_the_whole_tables() {
    let Some(mut stage) = Stage::new() else { return };
    let (eye, view, projection) = camera();
    // Nothing to list
    stage.draw(eye, view, projection);
    assert!(!stage.seen.lock().unwrap().is_built && stage.seen.lock().unwrap().clusters.is_none());
    assert_eq!(stage.check_found(), [[0; 2]; 2]);

    let mut random = Random(2);
    stage.lights.write(&(0..50).map(|_| light(random.place(10.0), 5.0)).collect::<Vec<_>>());
    stage.draw(eye, view, projection);
    assert!(stage.seen.lock().unwrap().is_built);
    // Each view at the time it is drawn: one that is parallel, and one that is switched off
    let parallel = Matrix4x4::from_scale(Vector3::new(0.1, 0.1, 0.01));
    stage.draw(eye, view, parallel);
    assert!(!stage.seen.lock().unwrap().is_built);
    stage.check_found();
    stage.settings.Viewport_Light_Clusters = false;
    stage.draw(eye, view, projection);
    assert!(!stage.seen.lock().unwrap().is_built);
    let [[gone_through, all], _] = stage.check_found();
    assert_eq!((gone_through, all), (50 * 64 * 64, 50 * 64 * 64));
}

#[test]
fn tables_leave_out_what_is_too_much() {
    let Some(stage) = Stage::new() else { return };
    assert_eq!(stage.lights.range().count, 0);
    stage.lights.write(&vec![light(Vector3::ONE, 1.0); 2000]);
    assert_eq!(stage.lights.range().count, 1024);
    stage.lights.write(&[]);
    assert_eq!(stage.lights.range().count, 0);
    let small = LightVolumeTable::new(&stage.resources, 3).unwrap();
    small.write(&[LightVolumeRecord::EMPTY; 5], 0.25);
    assert_eq!((small.volumes().entries.count, small.volumes().auto_exposure), (3, 0.25));

    // What is the same isn't sent again
    stage.resources.update();
    small.write(&[LightVolumeRecord::EMPTY; 4], 0.5);
    assert!(!stage.resources.materials.has_changes());
    small.write(&[LightVolumeRecord::EMPTY; 2], 0.5);
    assert!(stage.resources.materials.has_changes());
}

#[test]
fn lightmaps_are_in_the_table_as_in_that_of_the_csharp() {
    let Some(stage) = Stage::new() else { return };
    for case in lines!("lightmaps") {
        let table = LightmapTable::new(&stage.resources).unwrap();
        let mut there: Vec<LightmapEntry> = Vec::new();
        for step in case["Steps"].as_array().unwrap() {
            if let Some(index) = step["Remove"].as_u64() {
                there.retain(|entry| u64::from(entry.index()) != index);
                continue;
            }
            let uv = numbers(&step["Uv"]);
            let texture = |name: &str| step[name].as_u64().unwrap() as u16;
            let uv = Vector4::new(uv[0], uv[1], uv[2], uv[3]);
            let lightmap = LightmapRecord::new(texture("Color"), texture("Direction"), uv, vector(&step["Hdr"]));
            let entry = table.add(&lightmap).unwrap();
            assert_eq!(Some(u64::from(entry.index())), step["Add"].as_u64());
            there.push(entry);
        }
        assert_eq!((table.count(), Some(there.len() as u64)), (there.len(), case["Count"].as_u64()));
        table.set_globals(LightmapGlobals {
            sharpness_offset: case["Sharpness"].as_f64().unwrap() as f32,
            color: vector(&case["Scale"]),
            missing_light: case["Missing"].as_f64().unwrap() as f32,
        });
        stage.resources.update();
        let expected = bytes(case["Bytes"].as_str().unwrap());
        let start = u64::from(table.start()) * LightmapRecord::SIZE;
        let range = start..start + expected.len() as u64;
        assert_eq!(read_buffer(&stage.gpu, &stage.resources.materials.buffer(), range).unwrap(), expected);
    }
}

#[test]
fn a_part_finds_its_lightmap_by_its_material() {
    let Some(stage) = Stage::new() else { return };
    let table = LightmapTable::new(&stage.resources).unwrap();
    let add = |number| table.add(&LightmapRecord::new(number, 0, Vector4::ONE, Vector3::ONE)).unwrap();
    let one = LightmapBinding::One(add(1));
    let some = LightmapBinding::by_material([("Wall_A", add(2)), ("wall_b", add(3)), ("WALL_a", add(4))]);
    let find = |binding: &LightmapBinding, name| binding.entry(name).map(LightmapEntry::index);
    assert_eq!([find(&one, "anything"), find(&some, "wall_A"), find(&some, "Wall_B")], [Some(1), Some(4), Some(3)]);
    assert_eq!(find(&some, ""), None);
    // The first of the two for the same material was given back
    assert_eq!(table.count(), 3);
    assert_eq!(add(5).index(), 2);
    drop((one, some));
    assert_eq!(table.count(), 0);

    let all: Vec<_> =
        std::iter::from_fn(|| table.add(&LightmapRecord::new(1, 1, Vector4::ONE, Vector3::ONE))).collect();
    assert_eq!(all.len(), LightmapTable::CAPACITY as usize - 1);
}
