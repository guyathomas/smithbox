//! Shadows, rain masking, snapping and icon visibility over a floor with a partial roof.
//! `scene_pipeline/depth/parity_tests.rs` compares the projections with the C# references.

mod common;
#[path = "common/stage.rs"]
#[allow(dead_code)]
mod stage;

use std::collections::HashSet;
use std::sync::{mpsc, Arc, Mutex};

use common::gpu;
use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_render::gpu_core::{read_texture, Gpu, Image, ShaderFile, ShaderKey};
use sb_render::mesh_proxies::*;
use sb_render::scene_core::*;
use sb_render::scene_pipeline::*;
use sb_settings::RenderFilter;
use sb_viewport::{BoundingBox, CameraView, ViewMode};
use stage::{Stage, SIZE};

/// A model that is white all over, with the entry points of `FlverShader`
const PLATE: ShaderFile = (
    "Plate.wgsl",
    "#include \"SceneParams.wgsl\"
    #include \"InstanceData.wgsl\"
    @vertex fn vs_main(@location(0) position: vec3<f32>, @builtin(instance_index) index: u32) -> @builtin(position) vec4<f32> {
        return sceneparam.projection * sceneparam.view * idata[index].world * vec4<f32>(position, 1.0);
    }
    struct Targets {
        @location(0) color: vec4<f32>,
        @location(1) surface: vec4<f32>,
        @location(2) indirect: vec4<f32>,
        @location(3) reflection: vec4<f32>,
        @location(4) glow: vec4<f32>,
    }
    @fragment fn fs_main() -> Targets {
        let zero = vec4<f32>(0.0);
        return Targets(vec4<f32>(1.0), zero, zero, zero, zero);
    }
    @fragment fn fs_depth() {}",
);

const EYE: Vector3 = Vector3::new(0.0, 6.0, -12.0);
const ROOF: f32 = 3.0;

/// What the last frame gave to shaders
#[derive(Default)]
struct Seen {
    params: Option<SceneParams>,
    textures: ViewTextures,
}

struct Look(Arc<Mutex<Seen>>);

impl ScenePass for Look {
    fn name(&self) -> &'static str {
        "look"
    }

    fn prepare(&mut self, frame: &mut Frame, _scene: &RenderScene, textures: &mut ViewTextures) {
        *self.0.lock().unwrap() = Seen { params: Some(frame.params), textures: textures.clone() };
    }
}

struct World {
    stage: Stage,
    seen: Arc<Mutex<Seen>>,
    floor: MeshProxy,
    roof: MeshProxy,
    eye: Vector3,
    lighting: Option<MapLighting>,
}

impl World {
    fn new(gpu: &Arc<Gpu>) -> Self {
        let mut stage = Stage::with_shaders(gpu, RenderSet::Scene, &[&[PLATE]]);
        stage.settings.Viewport_Render_Mode = 1;
        stage.settings.Viewport_Shadow_Resolution = 256;
        stage.settings.Viewport_Shadows = true;
        let seen = Arc::new(Mutex::new(Seen::default()));
        stage.pipeline.add_pass(Box::new(Look(seen.clone())));

        let floor = plate(&stage, PartKind::Model { has_opacity_limit: false }, 20.0, 0.0, 1);
        let roof = plate(&stage, PartKind::Model { has_opacity_limit: false }, 2.0, ROOF, 2);
        stage.until("both are there", |_| floor.is_complete() && roof.is_complete());
        Self { stage, seen, floor, roof, eye: EYE, lighting: None }
    }

    fn view(&self) -> CameraView {
        // Ahead is along z, with perspective, and the depth goes from 1 half a metre away to 0
        let mut projection = Matrix4x4::ZERO;
        (projection.m11, projection.m22, projection.m34, projection.m43) = (1.0, 1.0, 1.0, 0.5);
        let view = Matrix4x4::from_translation(-self.eye);
        let mut result = self.stage_view();
        (result.mode, result.position, result.forward) = (ViewMode::Perspective, self.eye, Vector3::UNIT_Z);
        (result.view, result.drawn_view, result.projection) = (view, view, projection);
        result.view_projection = view * projection;
        result
    }

    fn stage_view(&self) -> CameraView {
        let rect = sb_viewport::ViewportRect { x: 0, y: 0, width: SIZE as i32, height: SIZE as i32 };
        CameraView {
            mode: ViewMode::Perspective,
            rect,
            position: Vector3::ZERO,
            forward: Vector3::UNIT_Z,
            view: Matrix4x4::IDENTITY,
            drawn_view: Matrix4x4::IDENTITY,
            projection: Matrix4x4::IDENTITY,
            view_projection: Matrix4x4::IDENTITY,
            is_slicing: false,
        }
    }

    fn draw(&mut self) {
        self.draw_with_view(self.view());
    }

    fn draw_with_view(&mut self, view: CameraView) {
        self.stage.queue.run(&mut self.stage.scene, &self.stage.resources);
        let format = sb_render::presenter::TARGET_FORMAT;
        let target = self.stage.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let output = target.create_view(&Default::default());
        let lighting = self.lighting.as_ref();
        self.stage.with_input(|pipeline, scene, input| {
            let input = FrameInput { view, lighting, ..*input };
            assert!(pipeline.draw(scene, &input, &output));
        });
        assert!(self.stage.gpu.wait());
    }

    fn snap(&mut self, request: &SnapDepthRequest) -> sb_contract::Result<Vec<Option<f32>>> {
        let view = self.view();
        self.stage
            .with_input(|pipeline, scene, input| pipeline.snap_depth(scene, &FrameInput { view, ..*input }, request))
    }

    fn params(&self) -> SceneParams {
        self.seen.lock().unwrap().params.unwrap()
    }

    fn map(&self, of: impl Fn(&ViewTextures) -> Option<wgpu::TextureView>) -> Option<Map> {
        let view = of(&self.seen.lock().unwrap().textures)?;
        Some(Map(read_texture(&self.stage.gpu, view.texture()).unwrap()))
    }
}

struct Map(Image);

impl Map {
    /// Whether something is nearer than `at`, which goes from -1 to 1 over a square of the map
    fn covers(&self, at: Vector3, first: [u32; 2], size: u32, margin: f32) -> bool {
        let texel = |at: f32, first: u32| ((at * 0.5 + 0.5) * size as f32) as u32 + first;
        let (x, y) = (texel(at.x, first[0]), texel(at.y, first[1]));
        let start = (y * self.0.width + x) as usize * 4;
        let stored = f32::from_le_bytes(self.0.bytes[start..start + 4].try_into().unwrap());
        assert!(stored > 0.0, "nothing is drawn at {x}, {y}");
        stored > at.z + margin
    }
}

/// A square that lies at a height
fn plate(stage: &Stage, kind: PartKind, half: f32, height: f32, number: u64) -> MeshProxy {
    let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let corners = corners.map(|[x, z]| Vector3::new(x * half, height, z * half));
    let part = triangle_part(&stage.resources, &corners, &[0, 2, 1, 0, 3, 2], [255; 4]).unwrap();
    let mut part = Arc::into_inner(part).unwrap();
    (part.kind, part.shader, part.can_be_clicked) = (kind, ShaderKey::new("Plate"), false);
    stage.resources.geometry.flush();
    let filter = if kind == PartKind::Collision { RenderFilter::Collision } else { RenderFilter::MapPiece };
    let look = MeshLook { selects: Some(SelectableId(number)), filter, ..Default::default() };
    MeshProxy::new(&stage.meshes, [MeshSource::parts([Arc::new(part)])], look)
}

/// Points of the floor, some metres apart
fn floor() -> impl Iterator<Item = Vector3> {
    (-9..=9).flat_map(|x| (-9..=9).map(move |z| Vector3::new(x as f32 * 0.97 + 0.1, 0.0, z as f32 * 0.97 + 0.1)))
}

/// Whether a point of the floor is under the roof, seen against `direction`, and `None` near the edge of its shadow
fn is_under(point: Vector3, direction: Vector3, offset: f32, blur: f32) -> Option<bool> {
    let at = point - direction * (ROOF / -direction.y);
    let away = (at.x - offset).abs().max(at.z.abs()) - 2.0;
    (away.abs() > blur).then_some(away < 0.0)
}

#[test]
fn roof_casts_shadows_across_sun_cascades() {
    let Some(gpu) = gpu() else { return };
    let mut world = World::new(&gpu);
    let direction = Vector3::new(0.4, -1.0, 0.3);
    world.stage.settings.Viewport_Scene_Light_Direction = sb_settings::Vector3::new(0.4, -1.0, 0.3);
    world.draw();
    let params = world.params();
    assert_eq!((params.shadow_texture, params.shadow_cascade_count, params.shadow_map_size), (1, 4, 512.0));
    let map = world.map(|textures| textures.shadow_map.clone()).unwrap();
    assert_eq!((map.0.width, map.0.height), (512, 512));

    // Each part has the same, with larger texels
    let mut counts = [[0; 2]; 2];
    for (part, limit) in [(0u32, 0.5), (1, 2.5)] {
        let texel = params.shadow_texel_sizes;
        let texel = [texel.x, texel.y][part as usize];
        assert!(texel < limit, "{texel}");
        for point in floor() {
            let at = point.transform(&params.shadow_matrix[part as usize]);
            if at.x.abs() > 0.99 || at.y.abs() > 0.99 {
                continue;
            }
            let Some(is_dark) = is_under(point, direction, 0.0, texel * 2.0) else { continue };
            // The roof is 3 metres away, and the slope of the floor within a texel much less
            let margin = [params.shadow_depth_scales.x, params.shadow_depth_scales.y][part as usize] * 1.5;
            assert_eq!(map.covers(at, [part % 2 * 256, 0], 256, margin), is_dark, "part {part}: {point:?}");
            counts[part as usize][usize::from(is_dark)] += 1;
        }
    }
    // The shadow is a few texels wide in the second
    assert!(counts[0].iter().all(|&count| count >= 5) && counts[1][0] >= 5, "{counts:?}");

    // Another size is another map, and without the setting there is none
    world.stage.settings.Viewport_Shadow_Resolution = 300;
    world.draw();
    assert_eq!(world.map(|textures| textures.shadow_map.clone()).unwrap().0.width, 600);
    world.stage.settings.Viewport_Shadows = false;
    world.draw();
    assert_eq!((world.params().shadow_texture, world.params().shadow_cascade_count), (0, 0));
    assert!(world.map(|textures| textures.shadow_map.clone()).is_none());
}

#[test]
fn roof_keeps_floor_dry_and_rain_map_refreshes_on_motion() {
    let Some(gpu) = gpu() else { return };
    let mut world = World::new(&gpu);
    let mut lighting = MapLighting::default();
    lighting.post_effects.wet.wetness = 1.0;
    lighting.post_effects.wet.shininess_rate = 1.0;
    world.lighting = Some(lighting);
    world.stage.settings.Viewport_Map_Lighting = true;
    world.stage.settings.Viewport_Post_Effects = true;
    world.stage.settings.Viewport_Post_Wet = true;
    world.stage.settings.Viewport_Post_Wet_Rain_Mask = true;

    fn check(world: &World, offset: f32) {
        let params = world.params();
        assert_eq!((params.rain_texture, params.rain_map_size), (1, 2048.0));
        let map = world.map(|textures| textures.rain_map.clone()).unwrap();
        for point in floor() {
            let Some(is_dry) = is_under(point, -Vector3::UNIT_Y, offset, 0.2) else { continue };
            let at = point.transform(&params.rain_matrix);
            assert_eq!(map.covers(at, [0, 0], 2048, params.rain_depth_scale), is_dry, "{point:?}");
        }
    }
    world.draw();
    check(&world, 0.0);
    let first = world.params().rain_matrix;

    // Near the middle it is kept
    world.eye = EYE + Vector3::new(20.0, 0.0, 0.0);
    world.draw();
    assert_eq!(world.params().rain_matrix, first);
    check(&world, 0.0);
    // Something that moved is drawn elsewhere, and then the middle is another one too
    world.roof.change(|look| look.world = Matrix4x4::from_translation(Vector3::new(4.0, 0.0, 0.0)));
    world.draw();
    let second = world.params().rain_matrix;
    assert_ne!(second, first);
    check(&world, 4.0);
    // Far from the middle too
    world.eye.x += 33.0;
    world.draw();
    assert_ne!(world.params().rain_matrix, second);
    check(&world, 4.0);

    // Dry weather needs no map
    world.lighting.as_mut().unwrap().post_effects.wet.wetness = 0.0;
    world.draw();
    assert_eq!(world.params().rain_texture, 0);
}

#[test]
fn groups_find_the_surface_ahead_of_them() {
    let Some(gpu) = gpu() else { return };
    let mut world = World::new(&gpu);
    let hidden = plate(&world.stage, PartKind::Collision, 20.0, 1.0, 3);
    world.stage.until("it is there", |_| hidden.is_complete());
    world.stage.scene.show(RenderFilter::Collision, false);
    let around = |x, y, z| BoundingBox::around(Vector3::new(x, y, z), Vector3::new(0.5, 0.5, 0.5));
    let mut request = SnapDepthRequest {
        direction: Vector3::new(0.0, -2.0, 0.0),
        max_distance: 50.0,
        // Over the roof, beside it, under it, beside the floor, and a point
        groups: vec![
            around(0.0, 5.0, 0.0),
            around(6.0, 5.0, 1.0),
            around(1.0, 2.0, 1.0),
            around(30.0, 5.0, 0.0),
            BoundingBox::new(Vector3::new(-8.0, 4.0, -8.0), Vector3::new(-8.0, 4.0, -8.0)),
        ],
        excluded: HashSet::new(),
        target_meshes: true,
        target_collision: false,
    };
    let mut ask = |request: &SnapDepthRequest| {
        let answer = world.snap(request).unwrap();
        // To a tenth of a millimetre
        answer.into_iter().map(|plane| plane.map(|plane| (plane * 1e4).round() / 1e4 + 0.0)).collect::<Vec<_>>()
    };
    // As the direction is down, a height is the negative of it
    // The one under the roof finds nothing, as another is over it, and then only the roof is in the map.
    assert_eq!(ask(&request), [Some(-3.0), Some(0.0), None, None, Some(0.0)]);
    request.excluded.insert(SelectableId(2));
    assert_eq!(ask(&request), [Some(0.0), Some(0.0), Some(0.0), None, Some(0.0)]);
    // Collision is found while it is hidden
    request.target_collision = true;
    assert_eq!(ask(&request), [Some(-1.0), Some(-1.0), Some(-1.0), None, Some(-1.0)]);
    request.target_meshes = false;
    request.excluded.insert(SelectableId(3));
    assert_eq!(ask(&request), [None; 5]);
    // Too far away
    request = SnapDepthRequest {
        max_distance: 1.0,
        target_meshes: true,
        target_collision: false,
        excluded: HashSet::new(),
        ..request
    };
    request.groups.truncate(1);
    assert_eq!(ask(&request), [None]);
    request.direction = Vector3::ZERO;
    assert!(world.snap(&request).is_err());
    request.direction = -Vector3::UNIT_Y;
    request.max_distance = 50.0;
    let plane = world.snap(&request).unwrap()[0].unwrap();
    assert!((plane + ROOF).abs() < 5e-5, "{plane}");
    drop(world.floor);
}

struct IconTest {
    tester: IconOcclusion,
    requests: mpsc::Receiver<Vec<Vector4>>,
    answers: mpsc::Sender<Vec<bool>>,
}

fn test_icons(stage: &mut Stage) -> (mpsc::Sender<Vec<Vector4>>, mpsc::Receiver<Vec<bool>>) {
    let (send, requests) = mpsc::channel();
    let (answers, receive) = mpsc::channel();
    let tester = IconOcclusion::new(&stage.resources).unwrap();
    stage.pipeline.add_pass(Box::new(IconTest { tester, requests, answers }));
    (send, receive)
}

impl ScenePass for IconTest {
    fn name(&self) -> &'static str {
        "Icon depth test"
    }

    fn after_opaque(&mut self, draw: &mut SceneDraw) {
        let points = self.requests.try_recv().unwrap();
        let answers = self.answers.clone();
        let submitted = self.tester.test(draw, &points, move |flags| answers.send(flags).unwrap());
        assert_eq!(submitted, !points.is_empty());
        if submitted {
            assert!(self.tester.busy());
            assert!(!self.tester.test(draw, &points, |_| panic!("second readback while one is pending")));
        }
    }
}

#[test]
fn points_behind_a_surface_are_hidden() {
    check_icons(false);
}

#[test]
fn icon_depth_follows_temporal_jitter() {
    check_icons(true);
}

fn check_icons(taa: bool) {
    let Some(gpu) = gpu() else { return };
    let mut world = World::new(&gpu);
    // Seen from above and before, so that there is floor all around
    world.eye = Vector3::new(0.0, 6.0, -12.0);
    world.stage.settings.Viewport_Post_Effects = true;
    world.stage.settings.Viewport_Post_Taa = taa;
    let view = world.view();
    let mut points = Vec::new();
    let mut expected = Vec::new();
    for point in floor().map(|point| point + Vector3::new(0.0, 1.0, 0.0)) {
        for (point, is_visible) in [(point, true), (point - Vector3::new(0.0, 2.0, 0.0), false)] {
            let clip = point.transform_to_4(&view.view_projection);
            let (x, y) = (clip.x / clip.w, clip.y / clip.w);
            // Where the line to the eye goes through the roof
            let through = world.eye.lerp(point, (world.eye.y - ROOF) / (world.eye.y - point.y));
            let at_roof = through.x.abs().max(through.z.abs());
            // And through the floor
            let at_floor = world.eye.lerp(point, world.eye.y / (world.eye.y - point.y));
            let is_on_floor = at_floor.x.abs().max(at_floor.z.abs()) < 18.0;
            if x.abs() > 0.95 || y.abs() > 0.95 || (at_roof - 2.0).abs() < 0.8 || !is_on_floor {
                continue;
            }
            points.push(Vector4::new(x * 0.5 + 0.5, 0.5 - y * 0.5, clip.z / clip.w, 0.0));
            expected.push(is_visible && at_roof > 2.0);
        }
    }
    let count = |of: bool| expected.iter().filter(|&&visible| visible == of).count();
    assert!(count(true) > 20 && count(false) > 20, "{expected:?}");
    let (send, receive) = test_icons(&mut world.stage);
    send.send(points.clone()).unwrap();
    world.draw();
    assert_eq!(world.params().projection != view.projection, taa);
    let seen = receive.try_recv().unwrap();
    assert_eq!(seen.len(), expected.len());
    for ((visible, expected), point) in seen.iter().zip(&expected).zip(&points) {
        assert_eq!(visible, expected, "icon {point:?}");
    }

    // An icon that reaches past what hides it is seen.
    let hidden = points.iter().zip(&expected).filter(|(_, visible)| !**visible);
    let near = hidden.map(|(point, _)| Vector4::new(point.x, point.y, 0.03, 40.0)).collect();
    send.send(near).unwrap();
    world.draw();
    assert!(receive.try_recv().unwrap().contains(&true));

    send.send(Vec::new()).unwrap();
    world.draw();
    assert_eq!(receive.try_recv(), Err(mpsc::TryRecvError::Empty));
    send.send(vec![points[0]; MAX_ICON_POINTS + 10]).unwrap();
    world.draw();
    assert_eq!(receive.try_recv().unwrap(), vec![expected[0]; MAX_ICON_POINTS]);
}

#[test]
fn orthographic_icons_track_jitter_on_both_axes() {
    let Some(gpu) = gpu() else { return };
    let mut world = World::new(&gpu);
    world.stage.settings.Viewport_Post_Effects = true;
    world.stage.settings.Viewport_Post_Taa = true;
    let (send, receive) = test_icons(&mut world.stage);

    // Look down at the roof. Its edges are 3.625 pixels from the viewport centre.
    let view = Matrix4x4::from_rows([
        Vector4::new(1.0, 0.0, 0.0, 0.0),
        Vector4::new(0.0, 0.0, -1.0, 0.0),
        Vector4::new(0.0, 1.0, 0.0, 0.0),
        Vector4::new(0.0, 0.0, 6.0, 1.0),
    ]);
    let size = SIZE as f32;
    let mut projection = Matrix4x4::from_scale(Vector3::new(3.625 / size, 3.625 / size, -0.1));
    projection.m43 = 1.0;
    let camera = CameraView {
        mode: ViewMode::Orthographic,
        position: Vector3::new(0.0, 6.0, 0.0),
        forward: -Vector3::UNIT_Y,
        view,
        drawn_view: view,
        projection,
        view_projection: view * projection,
        ..world.stage_view()
    };
    // The upper edge moves past the nearest pixel centre on frame one and the right edge on frame two.
    let point = |x: f32, y: f32| Vector4::new(0.5 + x / size, 0.5 + y / size, 0.55, 0.0);
    for _ in 0..2 {
        send.send(vec![point(0.0, -3.1), point(3.1, 0.0), point(5.0, 0.0)]).unwrap();
        world.draw_with_view(camera);
        assert_ne!(world.params().projection, projection);
        assert_eq!(receive.try_recv().unwrap(), [false, false, true]);
    }
}
