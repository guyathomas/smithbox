//! That a frame is drawn in the right order, that what is drawn later finds the copies it reads, and what a click hits.
//! `src/scene_pipeline/parity_tests.rs` has what can be compared with the C#.
//!
//! The camera does nothing here: x and y go from -1 to 1 over the picture, and what has the larger z is in front.

mod common;

use std::sync::{Arc, Mutex};

use common::gpu;
use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_render::gpu_core::*;
use sb_render::presenter::TARGET_FORMAT;
use sb_render::scene_core::*;
use sb_render::scene_pipeline::SHADERS;
use sb_render::scene_pipeline::*;
use sb_render::textures::TableSizes;
use sb_settings::{RenderFilter, ViewportSettings};
use sb_viewport::{BoundingBox, CameraView, ViewMode, ViewportRect};
use wgpu::{BlendState, IndexFormat, TextureFormat};

const FILES: ShaderFiles = &[
    (
        "Thing.wgsl",
        "#include \"SceneParams.wgsl\"
        #include \"SceneTextures.wgsl\"
        #include \"InstanceData.wgsl\"
        @id(0) override kind: u32 = 0;
        @id(1) override reach: u32 = 0;
        @id(97) override linearOutput: bool = false;
        @group(4) @binding(0) var<storage, read> materials: array<vec4<f32>>;

        struct Varyings {
            @builtin(position) position: vec4<f32>,
            @location(0) @interpolate(flat) colour: vec4<f32>,
            @location(1) @interpolate(flat) entity: u32,
        }
        struct Targets {
            @location(0) colour: vec4<f32>,
            @location(1) surface: vec4<f32>,
            @location(2) indirect: vec4<f32>,
            @location(3) reflection: vec4<f32>,
            @location(4) glow: vec4<f32>,
        }

        @vertex fn vs_main(@location(0) position: vec3<f32>, @builtin(instance_index) index: u32) -> Varyings {
            let instance = idata[index];
            let at = sceneparam.projection * sceneparam.view * instance.world * vec4<f32>(position, 1.0);
            return Varyings(at, materials[instance.materialID.x], instance.materialID.w);
        }

        fn Colour(in: Varyings) -> vec4<f32> {
            let pixel = vec2<i32>(in.position.xy);
            switch kind {
                // How near what is behind it is
                case 1u: { return vec4<f32>(textureLoad(sceneDepth, pixel, 0), f32(sceneparam.sceneDepthTexture), 0.0, 1.0); }
                // The other colour of what is behind it
                case 2u: { return vec4<f32>(1.0 - textureLoad(sceneColor, pixel, 0).rgb, 1.0); }
                default: { return select(in.colour, in.colour * in.colour, linearOutput); }
            }
        }

        @fragment fn fs_main(in: Varyings) -> Targets {
            if kind == 5u {
                return Targets(Colour(in), vec4<f32>(1.0,0.0,0.0,1.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
            }
            return Targets(Colour(in), vec4<f32>(0.25, 0.5, 0.75, 1.0), vec4<f32>(1.0), vec4<f32>(0.5), in.colour);
        }
        @fragment fn fs_overlay(in: Varyings) -> @location(0) vec4<f32> { return Colour(in); }
        @fragment fn fs_pick(in: Varyings) -> @location(0) vec2<u32> { return vec2<u32>(in.entity, reach); }",
    ),
    (
        "Effect.wgsl",
        "#include \"FullScreen.wgsl\"
        @group(0) @binding(0) var source: texture_2d<f32>;
        @id(0) override factor: f32 = 1.0;
        @id(1) override added: f32 = 0.0;
        @fragment fn fs_main(in: FullScreenVertex) -> @location(0) vec4<f32> {
            return textureLoad(source, vec2<i32>(in.position.xy), 0) * factor + added;
        }",
    ),
];

const SIZE: u32 = 16;

/// All that draws a scene, and the scene
struct Stage {
    gpu: Arc<Gpu>,
    resources: Arc<SceneResources>,
    layout: Arc<ViewLayout>,
    square: GeometrySlot,
    scene: RenderScene,
    slots: Vec<BufferSlot>,
    settings: ViewportSettings,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain = 0,
    ShowsDepth = 1,
    Inverts = 2,
    Depth = 3,
    Collision = 4,
    Mirror = 5,
}

impl Stage {
    fn new(gpu: &Arc<Gpu>) -> Self {
        let textures = TableSizes { textures: 64, cubes: 4, volumes: 4, fill_up: false };
        let sizes = SceneSizes { instances: 1 << 14, grass: 960, materials: 1 << 12, bones: 1 << 10, textures };
        let resources = SceneResources::new(gpu, sizes, &[SHADERS, FILES]).unwrap();
        let layout = Arc::new(ViewLayout::new(&resources).unwrap());
        let corners = [[-1f32, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]];
        let vertices = corners.iter().flatten().flat_map(|number| number.to_le_bytes()).collect();
        let indices = [0u16, 1, 2, 0, 2, 3].iter().flat_map(|index| index.to_le_bytes()).collect();
        let square = resources.geometry.add(vertices, 12, indices).unwrap();
        resources.geometry.flush();
        let settings =
            ViewportSettings { Viewport_Bg_Color: sb_settings::Vector3::new(0.0, 0.0, 0.4), ..Default::default() };
        Self { gpu: gpu.clone(), resources, layout, square, scene: RenderScene::new(), slots: Vec::new(), settings }
    }

    fn pipeline(
        &self,
        entry: &'static str,
        kind: Kind,
        reach: u32,
        targets: Vec<Option<wgpu::ColorTargetState>>,
    ) -> wgpu::RenderPipeline {
        let constants = Constants::new().with(0, kind as u32).with(1, reach);
        let constants = if entry == "fs_main" { constants.with(LINEAR_OUTPUT, true) } else { constants };
        let desc = RenderPipelineDesc {
            constants,
            fragment: (entry != "depth").then_some(entry),
            vertices: Some(VertexLayout {
                stride: 12,
                step: wgpu::VertexStepMode::Vertex,
                attributes: wgpu::vertex_attr_array![0 => Float32x3].to_vec(),
            }),
            depth: Some(depth_state(true)),
            targets,
            ..RenderPipelineDesc::new(ShaderKey::new("Thing"), self.layout.all(&self.resources), TARGET_FORMAT)
        };
        self.resources.pipelines.render(&desc).unwrap()
    }

    /// Puts a square over the pixels from `from` up to `to`, which selects `number`
    fn add(
        &mut self,
        set: RenderSet,
        number: u64,
        [from, to]: [[f32; 2]; 2],
        z: f32,
        colour: [f32; 4],
        look: (Kind, DrawOrder, u32),
    ) {
        let (kind, order, reach) = look;
        let place = |pixel: f32| pixel * 2.0 / SIZE as f32 - 1.0;
        let (left, right, top, bottom) = (place(from[0]), place(to[0]), -place(from[1]), -place(to[1]));
        let scale = Vector3::new((right - left) / 2.0, (top - bottom) / 2.0, 1.0);
        let middle = Vector3::new((left + right) / 2.0, (top + bottom) / 2.0, z);
        let world = Matrix4x4::from_scale(scale) * Matrix4x4::from_translation(middle);

        let instance = self.resources.instances.allocate(InstanceData::SIZE, InstanceData::SIZE).unwrap();
        let material = self.resources.materials.allocate(16, 16).unwrap();
        material.write(&colour.map(f32::to_le_bytes).concat());
        let instances = Instances::all_in(InstancePool::Meshes, &instance);
        let mesh = MeshDraw::new(&self.square, 12, IndexFormat::Uint16, 0..6, instances).unwrap();
        let main = match set {
            RenderSet::Scene => {
                let is_opaque = order == DrawOrder::Opaque;
                let blend = (!is_opaque).then_some(BlendState::ALPHA_BLENDING);
                self.pipeline("fs_main", kind, 0, scene_targets(blend, is_opaque))
            }
            RenderSet::Overlay => self.pipeline("fs_overlay", kind, 0, overlay_targets(None)),
        };
        let mut pipelines = MeshPipelines::from(main);
        if number != 0 {
            pipelines.picking = Some(self.pipeline("fs_pick", kind, reach, picking_targets()));
        }
        if matches!(kind, Kind::Depth | Kind::Collision) {
            pipelines.depth = Some(self.pipeline("depth", kind, 0, vec![]));
            if kind == Kind::Depth {
                pipelines.shadow = pipelines.depth.clone();
            }
        }
        let unit = Vector3::new(1.0, 1.0, 0.0);
        let mut renderable = Renderable::new(BoundingBox::new(-unit, unit).transform(&world), mesh, pipelines);
        renderable.order = order;
        if kind == Kind::Depth {
            renderable.filter = RenderFilter::MapPiece;
        } else if kind == Kind::Collision {
            renderable.filter = RenderFilter::Collision;
        }
        renderable.can_glow = true;
        renderable.selects = (number != 0).then_some(SelectableId(number));
        let id = self.scene.add(set, renderable);
        let data = InstanceData { material: material.index(16), entity: id.entity(), ..InstanceData::new(world) };
        instance.write(&data.to_bytes());
        self.slots.extend([instance, material]);
    }

    fn with_input<T>(&self, size: u32, then: impl FnOnce(&FrameInput) -> T) -> T {
        let identity = Matrix4x4::IDENTITY;
        then(&FrameInput {
            view: CameraView {
                mode: ViewMode::Orthographic,
                rect: ViewportRect { x: 0, y: 0, width: size as i32, height: size as i32 },
                position: Vector3::new(0.0, 0.0, 1.0),
                forward: -Vector3::UNIT_Z,
                view: identity,
                drawn_view: identity,
                projection: identity,
                view_projection: identity,
                is_slicing: false,
            },
            focus_distance: 1.0,
            settings: &self.settings,
            game: ProjectType::ER,
            is_map_editor: true,
            lighting: None,
            part_lighting: &[],
            lights: &[],
            tables: LightTables::default(),
            material_time: 0.0,
            nav_volume_slice: NavVolumeSlice::default(),
            env_map: 0,
            cube_texture: &|_| None,
        })
    }

    fn pipeline_of(&self) -> ScenePipeline {
        ScenePipeline::new(&self.resources, &self.layout).unwrap()
    }

    fn draw(&self, pipeline: &mut ScenePipeline, size: u32) -> Picture {
        self.draw_with(pipeline, size, None)
    }

    fn draw_with(&self, pipeline: &mut ScenePipeline, size: u32, lighting: Option<&MapLighting>) -> Picture {
        let target = presenter_target(&self.gpu, size);
        let view = target.create_view(&Default::default());
        assert!(self.with_input(size, |input| pipeline.draw(&self.scene, &FrameInput { lighting, ..*input }, &view)));
        Picture(read_texture(&self.gpu, &target).unwrap())
    }

    /// The unit quad covers this camera at z=0. The depth is 0.1 there and 0 at infinity.
    fn perspective(&self, pipeline: &mut ScenePipeline, size: u32, lighting: &MapLighting) -> Picture {
        let target = presenter_target(&self.gpu, size);
        let output = target.create_view(&Default::default());
        self.with_input(size, |input| {
            let mut view = input.view;
            view.mode = ViewMode::Perspective;
            view.view = Matrix4x4::from_translation(-Vector3::UNIT_Z);
            view.drawn_view = view.view;
            view.projection.m33 = 0.0;
            view.projection.m34 = -1.0;
            view.projection.m43 = 0.1;
            view.projection.m44 = 0.0;
            view.view_projection = view.view * view.projection;
            let input = FrameInput { view, lighting: Some(lighting), ..*input };
            assert!(pipeline.draw(&self.scene, &input, &output));
        });
        Picture(read_texture(&self.gpu, &target).unwrap())
    }

    fn pick(&self, pipeline: &mut ScenePipeline, cursor: [i32; 2], from: PickFrom) -> Option<(Option<u64>, f32)> {
        let picked = self.with_input(SIZE, |input| pipeline.pick(&self.scene, input, cursor, from));
        picked.map(|picked| (picked.selects.map(|id| id.0), picked.depth))
    }
}

fn presenter_target(gpu: &Gpu, size: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TARGET_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

struct Picture(Image);

impl Picture {
    /// The colour of a pixel, in hundredths
    fn at(&self, x: u32, y: u32) -> [u32; 3] {
        let start = ((y * self.0.width + x) * 4) as usize;
        [0, 1, 2].map(|channel| (f32::from(self.0.bytes[start + channel]) / 2.55).round() as u32)
    }
}

const PLAIN: (Kind, DrawOrder, u32) = (Kind::Plain, DrawOrder::Opaque, 0);
const BACKGROUND: [u32; 3] = [0, 0, 40];

#[test]
fn a_frame_is_drawn_in_order() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu);
    use RenderSet::{Overlay, Scene};
    // The nearer one is in front, whichever comes first
    stage.add(Scene, 1, [[0.0, 0.0], [8.0, 8.0]], 0.75, [1.0, 0.2, 0.0, 1.0], PLAIN);
    stage.add(Scene, 2, [[4.0, 0.0], [12.0, 8.0]], 0.5, [0.0, 1.0, 0.0, 1.0], PLAIN);
    let mut pipeline = stage.pipeline_of();
    let picture = stage.draw(&mut pipeline, SIZE);
    assert_eq!([picture.at(1, 1), picture.at(6, 6), picture.at(10, 2)], [[100, 20, 0], [100, 20, 0], [0, 100, 0]]);
    assert_eq!(picture.at(14, 14), BACKGROUND);

    // What effects read of the surface
    let target = pipeline.target().unwrap();
    let half = |view: &wgpu::TextureView, x: usize, y: usize| {
        let bytes = read_texture(&gpu, view.texture()).unwrap().bytes;
        let start = (y * SIZE as usize + x) * 8;
        [0, 2, 4, 6].map(|i| u16::from_le_bytes([bytes[start + i], bytes[start + i + 1]]))
    };
    assert_eq!(half(target.surface(), 1, 1), [0x3400, 0x3800, 0x3A00, 0x3C00]);
    assert_eq!(half(target.surface(), 14, 14), [0, 0, 0xBC00, 0]);
    assert!(target.previous_depth_copy().is_none());

    // Half of it, over the light behind. It leaves the surface as it is, and finds the depth of what is opaque
    let transparent = |kind| (kind, DrawOrder::Transparent, 0);
    stage.add(Scene, 3, [[0.0, 4.0], [2.0, 12.0]], 0.9, [1.0, 1.0, 1.0, 0.5], transparent(Kind::Plain));
    stage.add(Scene, 4, [[2.0, 4.0], [4.0, 12.0]], 0.9, [0.0; 4], transparent(Kind::ShowsDepth));
    // It sees all of that, but not what is drawn later
    let last = (Kind::Inverts, DrawOrder::ScreenEffect, 0);
    stage.add(Scene, 5, [[0.0, 6.0], [4.0, 12.0]], 0.95, [0.0; 4], last);
    // Behind everything, but over the finished picture, with its colour as it is
    stage.add(Overlay, 6, [[6.0, 6.0], [10.0, 10.0]], 0.1, [0.5, 0.5, 0.5, 1.0], PLAIN);
    let picture = stage.draw(&mut pipeline, SIZE);
    // The alpha is squared with the colour
    let over = |behind: f32| ((0.25 + 0.75 * behind).sqrt() * 100.0).round() as u32;
    assert_eq!(picture.at(1, 5), [over(1.0), over(0.04), over(0.0)]);
    let near = (0.75f32.sqrt() * 100.0).round() as u32;
    assert_eq!(picture.at(3, 5), [near, 100, 0]);
    // Its depth there is that of what it covers, not its own or that of the transparent ones
    assert_eq!(picture.at(3, 7), [50, 0, 100]);
    let inverted = |behind: f32| ((1.0 - (0.25 + 0.75 * behind)).sqrt() * 100.0).round() as u32;
    assert_eq!(picture.at(1, 10), [inverted(0.0), inverted(0.0), inverted(0.16)]);
    assert_eq!([picture.at(7, 7), picture.at(9, 9), picture.at(11, 7)], [[50; 3], [50; 3], [0, 100, 0]]);
    let target = pipeline.target().unwrap();
    assert_eq!(half(target.surface(), 1, 5), [0x3400, 0x3800, 0x3A00, 0x3C00]);
    assert!(target.previous_depth_copy().is_some());

    // Another size begins anew
    let picture = stage.draw(&mut pipeline, 2 * SIZE);
    assert_eq!([picture.at(2, 2), picture.at(15, 15), picture.at(30, 30)], [[100, 20, 0], [50; 3], BACKGROUND]);
    assert!(pipeline.target().unwrap().previous_depth_copy().is_none());
}

type Seen = Arc<Mutex<Vec<String>>>;

#[test]
fn snap_reduces_visible_surfaces_and_hidden_collision_to_planes() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu);
    stage.add(RenderSet::Scene, 42, [[0.0, 0.0], [8.0, 16.0]], 0.65, [0.5; 4], (Kind::Depth, DrawOrder::Opaque, 0));
    stage.add(
        RenderSet::Scene,
        43,
        [[8.0, 0.0], [16.0, 16.0]],
        0.35,
        [0.5; 4],
        (Kind::Collision, DrawOrder::Opaque, 0),
    );
    stage.scene.show(RenderFilter::Collision, false);
    let pipeline = stage.pipeline_of();
    let snap =
        |request: &SnapDepthRequest| stage.with_input(SIZE, |input| pipeline.snap_depth(&stage.scene, input, request));
    let bounds = |x| {
        let center = Vector3::new(x, 0.0, 0.0);
        BoundingBox::new(center - Vector3::splat(0.1), center + Vector3::splat(0.1))
    };
    let mut request = SnapDepthRequest {
        direction: Vector3::UNIT_Z,
        max_distance: 5.0,
        groups: vec![bounds(-0.5), bounds(0.5)],
        target_meshes: true,
        ..Default::default()
    };
    let first = snap(&request).unwrap();
    assert!((first[0].unwrap() - 0.65).abs() < 1e-4);
    assert_eq!(first[1], None);
    request.max_distance = 0.1;
    request.groups[1] = BoundingBox::new(Vector3::UNIT_Z, Vector3::UNIT_Z);
    assert_eq!(snap(&request).unwrap(), vec![None; 2]);
    request.max_distance = 5.0;
    request.groups[1] = bounds(0.5);
    request.target_collision = true;
    request.excluded.insert(SelectableId(42));
    let next = snap(&request).unwrap();
    assert_eq!(next[0], None);
    assert!((next[1].unwrap() - 0.35).abs() < 1e-4);
    request.target_meshes = false;
    request.target_collision = false;
    assert_eq!(snap(&request).unwrap(), vec![None; 2]);
    request.direction.x = f32::NAN;
    assert!(snap(&request).is_err());
}

struct DepthRead {
    tester: IconOcclusion,
    answer: Arc<Mutex<Vec<bool>>>,
}

impl ScenePass for DepthRead {
    fn name(&self) -> &'static str {
        "Read depths"
    }
    fn prepare(&mut self, frame: &mut Frame, _scene: &RenderScene, textures: &mut ViewTextures) {
        if !frame.input.settings.Viewport_Shadows {
            assert!(textures.shadow_map.is_none() && textures.rain_map.is_none());
            return;
        }
        assert!(textures.shadow_map.is_some());
        assert_eq!(frame.params.shadow_texture, 1);
        assert_eq!(frame.params.shadow_cascade_count, 1);
        assert_eq!(frame.depth.cascade_count, 1);
        assert_eq!(frame.depth.ends[0], frame.params.shadow_splits.x);
        assert!(textures.rain_map.is_some());
        assert_eq!(frame.params.rain_texture, 1);
        assert_eq!(frame.depth.rain.unwrap().1, 1);
    }
    fn report(&self, frame: &Frame, look: &mut FrameLook) {
        if frame.input.settings.Viewport_Shadows {
            assert_eq!(look.shadow_ends, [frame.depth.ends[0]]);
            let (center, drawn) = look.rain.unwrap();
            assert_eq!([center.x, center.z], frame.depth.rain.unwrap().0);
            assert_eq!(drawn, 1);
        }
    }
    fn after_scene(&mut self, draw: &mut SceneDraw) {
        let answer = self.answer.clone();
        let points = [
            Vector4::new(0.25, 0.5, 0.4, 0.0),
            Vector4::new(0.25, 0.5, 0.8, 0.0),
            Vector4::new(0.49, 0.5, 0.4, 2.0),
            Vector4::new(0.75, 0.5, 0.4, 0.0),
        ];
        assert!(self.tester.test(draw, &points, move |flags| *answer.lock().unwrap() = flags));
    }
}

#[test]
fn sun_rain_and_icon_depth_passes_run_and_allow_partial_icon_visibility() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu);
    stage.add(RenderSet::Scene, 42, [[0.0, 0.0], [8.0, 16.0]], 0.65, [0.5; 4], (Kind::Depth, DrawOrder::Opaque, 0));
    stage.settings.Viewport_Render_Mode = 1;
    stage.settings.Viewport_Map_Lighting = true;
    stage.settings.Viewport_Post_Effects = true;
    stage.settings.Viewport_Shadows = true;
    stage.settings.Viewport_Shadow_Resolution = 256;
    stage.settings.Viewport_Post_Wet = true;
    stage.settings.Viewport_Post_Wet_Rain_Mask = true;
    let mut light = MapLighting { exposure: 1.0, ..Default::default() };
    light.sun.diffuse.w = 1.0;
    light.post_effects.wet.wetness = 1.0;
    light.post_effects.wet.albedo_rate = 1.0;
    let mut pipeline = stage.pipeline_of();
    let answer = Arc::new(Mutex::new(vec![]));
    let tester = IconOcclusion::new(&stage.resources).unwrap();
    pipeline.add_pass(Box::new(DepthRead { tester, answer: answer.clone() }));
    for _ in 0..2 {
        stage.draw_with(&mut pipeline, SIZE, Some(&light));
        assert_eq!(*answer.lock().unwrap(), vec![false, true, true, true]);
        assert!(!pipeline.look().shadow_ends.is_empty() && pipeline.look().shadow_ends.is_sorted());
        answer.lock().unwrap().clear();
    }
    stage.settings.Viewport_Shadows = false;
    stage.settings.Viewport_Post_Wet_Rain_Mask = false;
    stage.draw_with(&mut pipeline, SIZE, Some(&light));
    assert!(pipeline.look().shadow_ends.is_empty() && pipeline.look().rain.is_none());
}

/// Says when it was called, and draws the shadow map that the scene can read
struct Notes {
    seen: Seen,
    name: &'static str,
    shadows: Option<wgpu::TextureView>,
}

impl Notes {
    fn note(&self, what: &str) {
        self.seen.lock().unwrap().push(format!("{} {what}", self.name));
    }
}

impl ScenePass for Notes {
    fn name(&self) -> &'static str {
        self.name
    }

    fn prepare(&mut self, frame: &mut Frame, scene: &RenderScene, textures: &mut ViewTextures) {
        frame.params.collision_opacity = 0.5;
        textures.shadow_map = self.shadows.clone().or(textures.shadow_map.take());
        self.note(&format!("prepares {}", scene.iter(RenderSet::Scene).count()));
    }

    fn before_scene(&mut self, draw: &mut SceneDraw) {
        if let Some(shadows) = &self.shadows {
            draw.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: shadows,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.5), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
        }
        self.note(&format!("before, {} {}", draw.frame.params.collision_opacity, draw.target.depth_copy().is_some()));
    }

    fn after_opaque(&mut self, draw: &mut SceneDraw) {
        self.note(&format!("opaque, {}", draw.target.depth_copy().is_some()));
    }

    fn after_scene(&mut self, _draw: &mut SceneDraw) {
        self.note("after");
    }
}

#[test]
fn passes_run_around_the_scene_in_the_order_they_were_added() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu);
    stage.add(RenderSet::Scene, 1, [[0.0, 0.0], [8.0, 8.0]], 0.75, [1.0, 0.0, 0.0, 1.0], PLAIN);
    let mut pipeline = stage.pipeline_of();
    let seen = Seen::default();
    let shadows = gpu.target(8, 8, TextureFormat::Depth32Float).create_view(&Default::default());
    pipeline.add_pass(Box::new(Notes { seen: seen.clone(), name: "a", shadows: Some(shadows) }));
    pipeline.add_pass(Box::new(Notes { seen: seen.clone(), name: "b", shadows: None }));
    assert_eq!(stage.draw(&mut pipeline, SIZE).at(1, 1), [100, 0, 0]);
    let expected = [
        "a prepares 1",
        "b prepares 1",
        "a before, 0.5 false",
        "b before, 0.5 false",
        "a opaque, true",
        "b opaque, true",
        "a after",
        "b after",
    ];
    assert_eq!(*seen.lock().unwrap(), expected);
}

/// Multiplies the picture, or adds to it
struct Effect {
    kind: PostKind,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    /// The light that is added
    light: wgpu::TextureView,
    name: &'static str,
    is_debug: bool,
    jitters: bool,
    seen: Seen,
}

impl Effect {
    fn new(stage: &Stage, seen: &Seen, name: &'static str, kind: PostKind, factor: f32, added: f32) -> Box<Self> {
        let entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let pipelines = &stage.resources.pipelines;
        let layout = pipelines.layout("effect", &[entry]);
        let desc = RenderPipelineDesc {
            constants: Constants::new().with(0, factor).with(1, added),
            ..RenderPipelineDesc::full_screen(ShaderKey::new("Effect"), vec![layout.clone()], POST_FORMAT)
        };
        let light = stage.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: 2, height: 2, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: POST_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Box::new(Self {
            kind,
            pipeline: pipelines.render(&desc).unwrap(),
            layout,
            light: light.create_view(&Default::default()),
            name,
            is_debug: false,
            jitters: false,
            seen: seen.clone(),
        })
    }
}

impl PostPass for Effect {
    fn name(&self) -> &'static str {
        self.name
    }

    fn kind(&self) -> PostKind {
        self.kind
    }

    fn is_debug_view(&self) -> bool {
        self.is_debug
    }

    fn is_active(&self, _frame: &Frame) -> bool {
        true
    }

    fn needs_jitter(&self) -> bool {
        self.jitters
    }

    fn run(&mut self, draw: &mut PostDraw) -> Option<Addition> {
        let writes = draw.destination.is_some();
        self.seen.lock().unwrap().push(format!("{}{}", self.name, if writes { " writes" } else { "" }));
        if self.kind == PostKind::Measures {
            assert!(!writes);
            return None;
        }
        let group = draw.resources.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(draw.source) }],
        });
        // What is left to the end is a plain light here
        let load = wgpu::LoadOp::Clear(wgpu::Color { r: 0.125, g: 0.125, b: 0.125, a: 1.0 });
        let mut pass = draw.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: draw.destination.unwrap_or(&self.light),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        if writes {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        (!writes).then(|| Addition { texture: self.light.clone(), scale: 2.0 })
    }
}

#[test]
fn effects_follow_each_other_and_what_adds_light_waits_for_the_end() {
    use PostKind::{Adds, Measures, Rewrites};
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu);
    // 0.04 of light
    stage.add(RenderSet::Scene, 1, [[0.0, 0.0], [8.0, 8.0]], 0.75, [0.2, 0.2, 0.2, 1.0], PLAIN);
    let seen = Seen::default();
    let mut pipeline = stage.pipeline_of();
    pipeline.add_effect(Effect::new(&stage, &seen, "adds first", Adds, 1.0, 0.06));
    pipeline.add_effect(Effect::new(&stage, &seen, "doubles", Rewrites, 2.0, 0.0));
    pipeline.add_effect(Effect::new(&stage, &seen, "measures", Measures, 0.0, 0.0));
    pipeline.add_effect(Effect::new(&stage, &seen, "adds last", Adds, 1.0, 0.9));
    let took = || std::mem::take(&mut *seen.lock().unwrap());
    let shown = |light: f32| [(light.sqrt() * 100.0).round() as u32; 3];

    // Not in Editor mode, nor in Game mode with the effects off
    assert_eq!(stage.draw(&mut pipeline, SIZE).at(1, 1), [20; 3]);
    stage.settings.Viewport_Render_Mode = 1;
    stage.settings.Viewport_Post_Effects = false;
    assert_eq!(stage.draw(&mut pipeline, SIZE).at(1, 1), [20; 3]);
    assert_eq!(took(), Vec::<String>::new());
    assert!(pipeline.effects().is_empty());

    stage.settings.Viewport_Post_Effects = true;
    let order = ["adds first writes", "doubles writes", "measures", "adds last"];
    // (0.04 + 0.06) * 2, and 0.125 twice
    assert_eq!(stage.draw(&mut pipeline, SIZE).at(1, 1), shown(0.45));
    assert_eq!(took(), order);
    let names = ["adds first", "doubles", "measures", "adds last"];
    assert!(pipeline.effects().windows(names.len()).any(|effects| effects == names));
    // As in the frame before, also from the other of the two textures and in another size
    pipeline.add_effect(Effect::new(&stage, &seen, "adds more", Adds, 1.0, 0.9));
    pipeline.add_effect(Effect::new(&stage, &seen, "adds too much", Adds, 1.0, 0.05));
    assert_eq!(stage.draw(&mut pipeline, 2 * SIZE).at(1, 1), shown(0.75));
    assert_eq!(took(), [&order[..], &["adds more", "adds too much writes"]].concat());

    // What shows something for finding mistakes also does in Editor mode
    stage.settings.Viewport_Render_Mode = 0;
    let mut view = Effect::new(&stage, &seen, "shows", Rewrites, 0.0, 0.25);
    view.is_debug = true;
    pipeline.add_effect(view);
    assert_eq!(stage.draw(&mut pipeline, SIZE).at(1, 1), [50; 3]);
    assert_eq!(took(), ["shows writes"]);
    assert_eq!(pipeline.effects(), ["shows"]);
}

#[test]
fn only_the_scene_is_moved_by_parts_of_a_pixel() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu);
    stage.settings.Viewport_Render_Mode = 1;
    stage.settings.Viewport_Post_Effects = true;
    // Observe raw jitter with the test pass, before the real TAA resolve blends its neighbours.
    stage.settings.Viewport_Post_Taa = false;
    // Its left edge is on the middle of a pixel, so that the smallest move changes it
    stage.add(RenderSet::Scene, 1, [[4.51, 0.0], [12.0, 8.0]], 0.5, [1.0, 1.0, 1.0, 1.0], PLAIN);
    stage.add(RenderSet::Overlay, 2, [[4.51, 8.0], [12.0, 16.0]], 0.5, [1.0, 1.0, 1.0, 1.0], PLAIN);
    let mut pipeline = stage.pipeline_of();
    let mut smooths = Effect::new(&stage, &Seen::default(), "smooths", PostKind::Rewrites, 1.0, 0.0);
    smooths.jitters = true;
    pipeline.add_effect(smooths);
    let edges: Vec<[bool; 2]> = (0..8)
        .map(|_| {
            let picture = stage.draw(&mut pipeline, SIZE);
            [4, 12].map(|y| picture.at(4, y) == [100; 3])
        })
        .collect();
    // Halton of 2, less a half: 0, -1/4, 1/4, -3/8, 1/8, -1/8, 3/8, -7/16
    assert_eq!(
        edges.iter().map(|edge| edge[0]).collect::<Vec<_>>(),
        [false, true, false, true, false, true, false, true]
    );
    assert!(edges.iter().all(|edge| !edge[1]));
    // A click goes by where things are
    assert_eq!(stage.pick(&mut pipeline, [4, 4], PickFrom::All), None);
    assert_eq!(stage.pick(&mut pipeline, [5, 4], PickFrom::All), Some((Some(1), 0.5)));
}

#[test]
fn a_click_hits_what_is_in_front_and_lines_that_are_near() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu);
    use RenderSet::{Overlay, Scene};
    let white = [1.0; 4];
    stage.add(Scene, 1, [[0.0, 0.0], [10.0, 10.0]], 0.5, white, PLAIN);
    stage.add(Scene, 2, [[3.0, 3.0], [6.0, 6.0]], 0.75, white, PLAIN);
    // It covers a corner, but clicks go through it
    stage.add(Scene, 0, [[0.0, 0.0], [2.0, 2.0]], 0.9, white, PLAIN);
    let mut pipeline = stage.pipeline_of();
    // Every pixel, and also before the first frame
    for (x, y) in (0..16).flat_map(|y| (0..16).map(move |x| (x, y))) {
        let is_in = |from: i32, to: i32| (from..to).contains(&x) && (from..to).contains(&y);
        let expected = match () {
            () if is_in(3, 6) => Some((Some(2), 0.75)),
            () if is_in(0, 10) => Some((Some(1), 0.5)),
            () => None,
        };
        assert_eq!(stage.pick(&mut pipeline, [x, y], PickFrom::All), expected, "{x} {y}");
    }
    for outside in [[-1, 5], [5, -1], [16, 5], [5, 16]] {
        assert_eq!(stage.pick(&mut pipeline, outside, PickFrom::All), None);
    }
    assert_eq!(stage.pick(&mut pipeline, [4, 4], PickFrom::Overlay), None);

    // A line one pixel wide in column 13, behind everything
    let line = (Kind::Plain, DrawOrder::Opaque, PICKING_REACH);
    stage.add(Scene, 7, [[13.0, 0.0], [14.0, 16.0]], 0.25, white, line);
    let at = |pipeline: &mut ScenePipeline, x| stage.pick(pipeline, [x, 5], PickFrom::All);
    assert_eq!([12, 13, 15].map(|x| at(&mut pipeline, x)), [Some((Some(7), 0.25)); 3]);
    // The surface under the cursor is nearer to the camera
    assert_eq!(at(&mut pipeline, 9), Some((Some(1), 0.5)));

    // The overlay is asked for with the rest and alone, and what can't be selected still says how far away it is
    stage.add(Overlay, 8, [[0.0, 12.0], [4.0, 16.0]], 0.5, white, PLAIN);
    assert_eq!(stage.pick(&mut pipeline, [1, 13], PickFrom::Overlay), Some((Some(8), 0.5)));
    assert_eq!(stage.pick(&mut pipeline, [1, 13], PickFrom::All), Some((Some(8), 0.5)));
    assert_eq!(stage.pick(&mut pipeline, [13, 13], PickFrom::Overlay), None);
    let ids: Vec<RenderableId> = stage.scene.iter(Overlay).map(|(id, _)| id).collect();
    stage.scene.update(ids[0], |renderable| renderable.selects = None);
    assert_eq!(stage.pick(&mut pipeline, [1, 13], PickFrom::All), Some((None, 0.5)));
}

#[test]
fn tone_curves_meter_bloom_glow_and_surface_values_reach_the_presenter() {
    let Some(gpu) = gpu() else { return };
    let mut stage = Stage::new(&gpu);
    stage.add(RenderSet::Scene, 1, [[0.0, 0.0], [16.0, 16.0]], 0.75, [0.5, 0.5, 0.5, 1.0], PLAIN);
    let mut pipeline = stage.pipeline_of();
    let mut light = MapLighting { exposure: 1.0, tone_map_mode: 0, ..Default::default() };
    light.post_effects.bloom.is_enabled = false;
    light.post_effects.glow.is_enabled = false;
    light.post_effects.anti_alias.kind = 4;
    stage.settings.Viewport_Map_Lighting = true;
    stage.settings.Viewport_Map_Lighting_Exposure_Scale = 1.0;
    stage.settings.Viewport_Post_Effects = true;
    stage.settings.Viewport_ToneMap_Exposure = 0.25;
    stage.settings.Viewport_ToneMap_White_Point = 3.5;
    let sample = |pipeline: &mut ScenePipeline, stage: &Stage, light: &MapLighting| {
        stage.draw_with(pipeline, SIZE, Some(light)).at(8, 8)
    };

    // Editor mode ignores the game presentation controls, including viewport exposure.
    assert_eq!(sample(&mut pipeline, &stage, &light), [50; 3]);
    assert_eq!(pipeline.look().tone_map, ("Clamp", 3.5));
    assert!(pipeline.effects().is_empty() && !pipeline.look().is_lit_by_map);
    stage.settings.Viewport_Render_Mode = 1;
    assert_eq!(sample(&mut pipeline, &stage, &light), [25; 3]);
    stage.settings.Viewport_ToneMap_Exposure = 1.0;
    light.tone_map_mode = 8;
    light.reinhard_contrast = 2.0;
    light.reinhard_white_balance = 2.0;
    assert_eq!(sample(&mut pipeline, &stage, &light), [45; 3]);
    assert_eq!(pipeline.look().tone_map, ("Reinhard", 4.0));
    assert!(pipeline.look().is_lit_by_map);
    light.tone_map_mode = 7;
    let filmic = (0.25_f32 * (2.51 * 0.25 + 0.03) / (0.25 * (2.43 * 0.25 + 0.59) + 0.14)).sqrt();
    assert_eq!(sample(&mut pipeline, &stage, &light), [(100.0 * filmic).round() as u32; 3]);
    assert_eq!(pipeline.look().tone_map.0, "Filmic");
    light.tone_map_mode = MapLighting::YEBIS_FILMIC;
    let x = 0.246_f32;
    let yebis = x * (6.2 * x + 0.5) / (x * (6.2 * x + 1.7) + 0.06);
    assert_eq!(sample(&mut pipeline, &stage, &light), [(100.0 * yebis).round() as u32; 3]);
    assert_eq!(pipeline.look().tone_map.0, "YebisFilmic");
    light.tone_map_mode = MapLighting::BLOODBORNE;
    let t = 1.0 - (-1.0342_f32 * 0.25).exp();
    let bb = (t * (1.0 + 0.46387 * (t - 1.0)).powi(2)).powf(1.0 / 2.2);
    assert_eq!(sample(&mut pipeline, &stage, &light), [(100.0 * bb).round() as u32; 3]);
    assert_eq!(pipeline.look().tone_map, ("Bloodborne", 3.5));
    light.tone_map_mode = 0;

    // Mean log luminance of this flat field is -2. One stop more light takes 0.25 to 0.5.
    light.auto_exposure = true;
    light.middle_gray = -1.0;
    light.post_effects.auto_exposure.adaption_max = 2.0;
    assert_eq!(sample(&mut pipeline, &stage, &light), [71; 3]);
    let meter = pipeline.exposure().expect("meter has completed before the picture was read");
    assert!(pipeline.effects().contains(&"Auto Exposure"));
    assert!((meter.ev - 1.0).abs() < 0.001 && (meter.mean_log + 2.0).abs() < 0.001 && meter.settled());
    light.auto_exposure = false;
    assert_eq!(sample(&mut pipeline, &stage, &light), [50; 3]);
    assert!(pipeline.exposure().is_none());
    assert!(!pipeline.effects().contains(&"Auto Exposure"));
    light.post_effects.bloom =
        Bloom { is_enabled: true, num_levels: 8, threshold: 0.0, alpha: 1.0, ..Default::default() };
    assert_eq!(sample(&mut pipeline, &stage, &light), [71; 3]);
    light.post_effects.glow = Glow { is_enabled: true, num_levels: 3, blur_rgb_scale: 0.5, ..Default::default() };
    assert_eq!(sample(&mut pipeline, &stage, &light), [87; 3]);
    light.post_effects.bloom.num_levels = 1;
    assert_eq!(stage.draw_with(&mut pipeline, 15, Some(&light)).at(7, 7), [87; 3]);

    // These values are presentation space, so neither the older bank's correction nor exposure applies.
    light.tone_correction =
        ToneCorrection { is_enabled: true, brightness: Vector3::new(1.0, 0.5, 0.0), ..Default::default() };
    stage.settings.Viewport_Post_Tone_Correction = true;
    stage.settings.Viewport_Post_Surface_View = 2;
    assert_eq!(sample(&mut pipeline, &stage, &light), [75; 3]);
    stage.settings.Viewport_Post_Surface_View = 3;
    assert_eq!(sample(&mut pipeline, &stage, &light), [100; 3]);
    stage.settings.Viewport_Post_Surface_View = 0;
    light.post_effects.bloom.is_enabled = false;
    light.post_effects.glow.is_enabled = false;
    assert_eq!(sample(&mut pipeline, &stage, &light), [50, 25, 0]);
}

fn effects_stage(gpu: &Arc<Gpu>) -> (Stage, MapLighting) {
    let mut stage = Stage::new(gpu);
    stage.settings.Viewport_Render_Mode = 1;
    stage.settings.Viewport_Map_Lighting = true;
    stage.settings.Viewport_Map_Lighting_Exposure_Scale = 1.0;
    stage.settings.Viewport_Post_Effects = true;
    stage.settings.Viewport_Post_Taa = false;
    stage.settings.Viewport_Post_Fxaa = false;
    stage.settings.Viewport_Post_Auto_Exposure = false;
    stage.settings.Viewport_ToneMap_Exposure = 1.0;
    let mut light = MapLighting { exposure: 1.0, tone_map_mode: 0, ..Default::default() };
    light.post_effects.bloom.is_enabled = false;
    light.post_effects.glow.is_enabled = false;
    light.post_effects.light_shaft.is_enabled = false;
    light.post_effects.volumetric_fog.is_enabled = false;
    (stage, light)
}

#[test]
fn half_size_occlusion_is_upsampled_and_applied_to_indirect_light() {
    let Some(gpu) = gpu() else { return };
    let (mut stage, mut light) = effects_stage(&gpu);
    stage.add(RenderSet::Scene, 1, [[0.0, 0.0], [16.0, 16.0]], 0.0, [1.0; 4], PLAIN);
    let mut pipeline = stage.pipeline_of();
    let config = &mut light.post_effects.ssao;
    config.scale = 0.0;
    config.offset = 0.5;
    // Constant 50% visibility, including the last pixel of an odd-sized target.
    stage.settings.Viewport_Post_Surface_View = 5;
    assert_eq!(stage.perspective(&mut pipeline, 17, &light).at(16, 16), [50; 3]);
    assert!(pipeline.effects().contains(&"Surface View"));
    stage.settings.Viewport_Post_Surface_View = 0;
    let color = stage.perspective(&mut pipeline, 17, &light).at(8, 8);
    assert!((70..=71).contains(&color[0]), "{color:?}");
    stage.settings.Viewport_Post_Ssao = false;
    assert_eq!(stage.perspective(&mut pipeline, 17, &light).at(8, 8), [100; 3]);
    stage.settings.Viewport_Post_Surface_View = 5;
    assert_eq!(stage.perspective(&mut pipeline, 17, &light).at(8, 8), [10; 3]);
}

#[test]
fn reflections_find_the_red_surface_and_replace_environment_only_on_a_hit() {
    let Some(gpu) = gpu() else { return };
    let (mut stage, light) = effects_stage(&gpu);
    stage.settings.Viewport_Post_Ssao = false;
    // The left surface has a +X normal. Its reflected ray from pixel 4 crosses the
    // plane of the right red surface just before the centre of pixel 8.
    stage.add(
        RenderSet::Scene,
        1,
        [[0.0, 0.0], [8.0, 16.0]],
        0.0,
        [0.0, 0.0, 0.0, 1.0],
        (Kind::Mirror, DrawOrder::Opaque, 0),
    );
    stage.add(RenderSet::Scene, 2, [[8.0, -16.0], [32.0, 32.0]], -1.32, [1.0, 0.0, 0.0, 1.0], PLAIN);
    let mut pipeline = stage.pipeline_of();
    stage.settings.Viewport_Post_Surface_View = 7;
    let trace = stage.perspective(&mut pipeline, SIZE, &light);
    let hit = trace.at(4, 8);
    assert!(hit[0] > 30 && hit[1] == 0 && hit[2] == 0, "{hit:?}");
    assert_eq!(trace.at(12, 8), [0; 3]);
    stage.settings.Viewport_Post_Surface_View = 0;
    assert!(stage.perspective(&mut pipeline, SIZE, &light).at(4, 8)[0] > 20);
    stage.settings.Viewport_Post_Ssr = false;
    assert_eq!(stage.perspective(&mut pipeline, SIZE, &light).at(4, 8), [0; 3]);
}

#[test]
fn sun_light_uses_the_sky_mask_and_temporal_history_resets_on_size_changes() {
    let Some(gpu) = gpu() else { return };
    let (mut stage, mut light) = effects_stage(&gpu);
    stage.settings.Viewport_Post_Ssao = false;
    stage.settings.Viewport_Post_Ssr = false;
    stage.add(RenderSet::Scene, 1, [[0.0, 0.0], [8.0, 16.0]], 0.0, [0.0, 1.0, 0.0, 1.0], PLAIN);
    let mut pipeline = stage.pipeline_of();
    let shaft = &mut light.post_effects.light_shaft;
    shaft.is_enabled = true;
    shaft.angle = sb_io::Vector2::ZERO;
    shaft.sky_add_color = Vector4::new(1.0, 0.0, 0.0, 1.0);
    shaft.fade_out_begin_angle = 2.0;
    shaft.fade_out_end_angle = 3.0;
    shaft.blur_count = 4;
    shaft.blur_range_parallel = 0.0;
    let rays = stage.perspective(&mut pipeline, SIZE, &light);
    assert!(pipeline.effects().contains(&"Light Shafts"));
    assert_eq!(rays.at(3, 8)[0], 0);
    assert!(rays.at(10, 8)[0] > 35, "{:?}", rays.at(10, 8));
    light.post_effects.light_shaft.is_enabled = false;
    stage.settings.Viewport_Post_Taa = true;
    stage.settings.Viewport_Post_Fxaa = true;
    light.post_effects.anti_alias.sharpen_intensity = 0.0;
    let mut values = Vec::new();
    for _ in 0..8 {
        let image = stage.perspective(&mut pipeline, SIZE, &light);
        assert_eq!(image.at(2, 8), [0, 100, 0]);
        let edge = image.at(7, 8)[1];
        assert!((55..=100).contains(&edge), "edge {edge}");
        values.push(edge);
    }
    assert!(values.windows(2).any(|w| w[0] != w[1]), "{values:?}");
    assert!(pipeline.effects().contains(&"TAA") && !pipeline.effects().contains(&"FXAA"));
    assert_eq!(stage.perspective(&mut pipeline, SIZE * 2, &light).at(2, 8), [0, 100, 0]);
    stage.settings.Viewport_Post_Taa = false;
    stage.perspective(&mut pipeline, SIZE, &light);
    assert_eq!(pipeline.effects().last(), Some(&"FXAA"));
    stage.settings.Viewport_Post_Fxaa = false;
    assert_eq!(stage.perspective(&mut pipeline, SIZE, &light).at(7, 8), [0, 100, 0]);
}

fn fog_stage(gpu: &Arc<Gpu>) -> (Stage, MapLighting) {
    let (mut stage, light) = effects_stage(gpu);
    stage.settings.Viewport_Post_Ssao = false;
    stage.settings.Viewport_Post_Ssr = false;
    stage.add(RenderSet::Scene, 1, [[0.0, 0.0], [16.0, 16.0]], 0.0, [0.0, 1.0, 0.0, 1.0], PLAIN);
    (stage, light)
}

fn half_fog(color: [u32; 3]) {
    assert!((69..=72).contains(&color[0]) && (69..=72).contains(&color[1]) && color[2] == 0, "{color:?}");
}

#[test]
fn distance_fog_and_transparency_are_absent_from_the_material_buffers() {
    use sb_render::capture::MaterialOracleImages;
    let Some(gpu) = gpu() else { return };
    let (mut stage, mut light) = fog_stage(&gpu);
    let mut pipeline = stage.pipeline_of();
    pipeline.capture_materials(true);
    let config = &mut light.post_effects.distance_fog;
    config.is_enabled = true;
    config.end = 2.0;
    config.color = Vector4::new(1.0, 0.0, 0.0, 1.0);
    stage.add(
        RenderSet::Scene,
        2,
        [[0.0, 0.0], [4.0, 4.0]],
        0.25,
        [0.0, 0.0, 1.0, 1.0],
        (Kind::Plain, DrawOrder::Transparent, 0),
    );
    let image = stage.perspective(&mut pipeline, SIZE, &light);
    half_fog(image.at(8, 8));
    assert_eq!(pipeline.look().fog, Some("Distance Fog"));
    assert_eq!(image.at(1, 1), [0, 0, 100]);
    let data = MaterialOracleImages::read(&gpu, pipeline.target().unwrap()).unwrap();
    for offset in [4 * (16 + 1), 4 * (16 * 8 + 8)] {
        assert_eq!(data.color[offset..offset + 4], [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(data.surface[offset..offset + 4], [0.25, 0.5, 0.75, 1.0]);
    }
    pipeline.capture_materials(false);
    let config = &mut light.post_effects.distance_fog;
    config.is_exponential = true;
    config.density = 1.0;
    half_fog(stage.perspective(&mut pipeline, SIZE, &light).at(8, 8));
    stage.settings.Viewport_Post_Distance_Fog = false;
    assert_eq!(stage.perspective(&mut pipeline, SIZE, &light).at(8, 8), [0, 100, 0]);
}

#[test]
fn volumetric_fog_integrates_to_the_surface_across_the_end_of_the_volume() {
    let Some(gpu) = gpu() else { return };
    let (mut stage, mut light) = fog_stage(&gpu);
    let mut pipeline = stage.pipeline_of();
    let config = &mut light.post_effects.volumetric_fog;
    config.is_enabled = true;
    config.volume_width = 17;
    config.volume_depth = 20;
    config.sample_count = 3;
    config.far_depth = 1.0;
    config.fog_end_depth = 2.0;
    config.fixed_density = std::f32::consts::LN_2 / 0.9;
    config.height_fog_density_scale = 0.0;
    config.sky_start_distance = 0.0;
    config.sky_color = Vector4::new(1.0, 0.0, 0.0, 1.0);
    config.direct_color = Vector4::ZERO;
    config.opposite_color = Vector4::ZERO;
    let first = stage.perspective(&mut pipeline, 17, &light);
    assert!(gpu.errors().is_empty(), "{:?}", gpu.errors());
    half_fog(first.at(8, 8));
    assert_eq!(pipeline.look().fog, Some("Volumetric Fog"));
    let config = &mut light.post_effects.volumetric_fog;
    config.volume_width = 8;
    config.far_depth = 0.2;
    let short = stage.perspective(&mut pipeline, 17, &light).at(8, 8);
    assert!((25..=29).contains(&short[0]), "{short:?}");
    light.post_effects.volumetric_fog.enable_analytical_fog = true;
    half_fog(stage.perspective(&mut pipeline, 17, &light).at(8, 8));
    assert_eq!(stage.draw_with(&mut pipeline, SIZE, Some(&light)).at(8, 8), [0, 100, 0]);
    stage.settings.Viewport_Post_Volumetric_Fog = false;
    assert_eq!(stage.perspective(&mut pipeline, SIZE, &light).at(8, 8), [0, 100, 0]);
    assert_eq!(pipeline.look().fog, None);
}

#[test]
fn a_local_fog_volume_ends_at_opaque_geometry_and_moves_with_its_box() {
    use sb_render::debug_primitives::{FogVolume, FogVolumeSettings, PrimitiveLook, PrimitiveProxy};
    use sb_render::mesh_proxies::MeshScene;
    use std::time::{Duration, Instant};
    let Some(gpu) = gpu() else { return };
    let (mut stage, light) = fog_stage(&gpu);
    let mut pipeline = stage.pipeline_of();
    let (changes, mut queue) = scene_changes();
    let meshes = MeshScene::new(&stage.resources, &stage.layout, RenderSet::Scene, changes.clone());
    stage.scene.show(RenderFilter::FogVolume, true);
    let red = Vector4::new(1.0, 0.0, 0.0, 1.0);
    let settings = FogVolumeSettings {
        directional_light_color: red,
        directional_light_opposite_color: red,
        density_intensity: 4.0,
        perlin_noise_offset: 1.0,
        edge_fade_distance: 0.0,
        ..Default::default()
    };
    let volume = FogVolume { settings, ..Default::default() };
    let fog = PrimitiveProxy::fog_volume(&meshes, PrimitiveLook::default(), volume).unwrap();
    stage.resources.geometry.flush();
    let mut apply = |stage: &mut Stage| {
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            queue.run(&mut stage.scene, &stage.resources);
            if changes.waiting() == 0 && fog.is_there() {
                break;
            }
            assert!(Instant::now() < until, "pipeline did not become ready: {:?}", gpu.errors());
            std::thread::yield_now();
        }
    };
    apply(&mut stage);
    let image = stage.perspective(&mut pipeline, 17, &light);
    let [r, g, b] = image.at(8, 8);
    assert!(r >= 90 && (32..=44).contains(&g) && b == 0, "{r} {g} {b}");
    assert!(sb_render::capture::MaterialOracleImages::read(&gpu, pipeline.target().unwrap()).is_err());
    // Entire box behind the opaque quad.
    fog.change(|look| look.world = Matrix4x4::from_translation(-Vector3::UNIT_Z));
    apply(&mut stage);
    assert_eq!(stage.perspective(&mut pipeline, 17, &light).at(8, 8), [0, 100, 0]);
    // Eye inside the box.
    fog.change(|look| look.world = Matrix4x4::from_translation(Vector3::UNIT_Z));
    apply(&mut stage);
    assert!(stage.perspective(&mut pipeline, 17, &light).at(8, 8)[0] > 88);
    stage.scene.show(RenderFilter::FogVolume, false);
    assert_eq!(stage.perspective(&mut pipeline, 17, &light).at(8, 8), [0, 100, 0]);
}
