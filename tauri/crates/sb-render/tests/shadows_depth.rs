//! That the maps of the depth have what the sun and the rain reach, and that the answers about surfaces and points are right. A floor
//! has a roof over a part of it. `src/shadows_depth/parity_tests.rs` has what can be compared with the C#.

mod common;
#[path = "common/stage.rs"]
#[allow(dead_code)]
mod stage;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use common::gpu;
use sb_io::{Matrix4x4, Vector3};
use sb_render::gpu_core::{read_texture, Gpu, Image, ShaderFile, ShaderKey};
use sb_render::mesh_proxies::*;
use sb_render::scene_core::*;
use sb_render::scene_pipeline::*;
use sb_render::shadows_depth::{
    self, PointDepth, PointProbe, RainMap, ScreenPoint, SnapDepth, SnapProbe, SnapRequest, SunShadows,
};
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
    snap: SnapProbe,
    points: PointProbe,
    floor: MeshProxy,
    roof: MeshProxy,
    eye: Vector3,
    lighting: Option<MapLighting>,
}

impl World {
    fn new(gpu: &Arc<Gpu>) -> Self {
        let mut stage = Stage::with_shaders(gpu, RenderSet::Scene, &[shadows_depth::SHADERS, &[PLATE]]);
        stage.settings.Viewport_Render_Mode = 1;
        stage.settings.Viewport_Shadow_Resolution = 256;
        let layout = ViewLayout::new(&stage.resources).unwrap();
        let lighting = stage.pipeline.lighting().clone();
        let seen = Arc::new(Mutex::new(Seen::default()));
        stage.pipeline.add_pass(Box::new(SunShadows::new(&stage.resources, &layout, &lighting).unwrap()));
        stage.pipeline.add_pass(Box::new(RainMap::new(&stage.resources, &layout, &lighting).unwrap()));
        let (pass, snap) = SnapDepth::new(&stage.resources, &layout, &lighting).unwrap();
        stage.pipeline.add_pass(Box::new(pass));
        let (pass, points) = PointDepth::new(&stage.resources).unwrap();
        stage.pipeline.add_pass(Box::new(pass));
        stage.pipeline.add_pass(Box::new(Look(seen.clone())));

        let floor = plate(&stage, PartKind::Model { has_opacity_limit: false }, 20.0, 0.0, 1);
        let roof = plate(&stage, PartKind::Model { has_opacity_limit: false }, 2.0, ROOF, 2);
        stage.until("both are there", |_| floor.is_complete() && roof.is_complete());
        Self { stage, seen, snap, points, floor, roof, eye: EYE, lighting: None }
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
        let (view, lighting) = (self.view(), self.lighting.clone());
        self.stage.with_input(|pipeline, scene, input| {
            let input = FrameInput { view, lighting: lighting.as_ref(), ..*input };
            assert!(pipeline.draw(scene, &input, &output));
        });
        assert!(self.stage.gpu.wait());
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
fn the_sun_doesnt_reach_what_is_under_a_roof() {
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
fn it_is_dry_under_a_roof_and_the_map_is_kept() {
    let Some(gpu) = gpu() else { return };
    let mut world = World::new(&gpu);
    let mut lighting = MapLighting::default();
    lighting.post_effects.wet.wetness = 1.0;
    lighting.post_effects.wet.shininess_rate = 1.0;
    world.lighting = Some(lighting);
    world.stage.settings.Viewport_Map_Lighting = true;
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
    let mut request = SnapRequest {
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
        meshes: true,
        collision: false,
    };
    let mut ask = |request: &SnapRequest| {
        let answer = world.snap.ask(request.clone());
        assert!(world.snap.is_waiting());
        world.draw();
        assert!(!world.snap.is_waiting());
        let answer = answer.try_recv().unwrap();
        // To a tenth of a millimetre
        answer.into_iter().map(|plane| plane.map(|plane| (plane * 1e4).round() / 1e4 + 0.0)).collect::<Vec<_>>()
    };
    // As the direction is down, a height is the negative of it
    // The one under the roof finds nothing, as another is over it, and then only the roof is in the map.
    assert_eq!(ask(&request), [Some(-3.0), Some(0.0), None, None, Some(0.0)]);
    request.excluded.insert(SelectableId(2));
    assert_eq!(ask(&request), [Some(0.0), Some(0.0), Some(0.0), None, Some(0.0)]);
    // Collision is found while it is hidden
    request.collision = true;
    assert_eq!(ask(&request), [Some(-1.0), Some(-1.0), Some(-1.0), None, Some(-1.0)]);
    request.meshes = false;
    request.excluded.insert(SelectableId(3));
    assert_eq!(ask(&request), [None; 5]);
    // Too far away
    request = SnapRequest { max_distance: 1.0, meshes: true, collision: false, excluded: HashSet::new(), ..request };
    request.groups.truncate(1);
    assert_eq!(ask(&request), [None]);
    request.direction = Vector3::ZERO;
    assert_eq!(ask(&request), [None]);

    // The later one counts
    let first = world.snap.ask(request.clone());
    let second = world.snap.ask(request);
    assert!(first.recv().is_err());
    world.draw();
    assert_eq!(second.recv().unwrap(), [None]);
    drop(world.floor);
}

#[test]
fn points_behind_a_surface_are_hidden() {
    let Some(gpu) = gpu() else { return };
    let mut world = World::new(&gpu);
    // Seen from above and before, so that there is floor all around
    world.eye = Vector3::new(0.0, 6.0, -12.0);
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
            points.push(ScreenPoint { at: [x * 0.5 + 0.5, 0.5 - y * 0.5], depth: clip.z / clip.w, radius: 0.0 });
            expected.push(is_visible && at_roof > 2.0);
        }
    }
    let count = |of: bool| expected.iter().filter(|&&visible| visible == of).count();
    assert!(count(true) > 20 && count(false) > 20, "{expected:?}");
    let answer = world.points.ask(points.clone());
    world.draw();
    assert_eq!(answer.try_recv().unwrap(), expected);

    // An icon that reaches past what hides it is seen
    let hidden: Vec<ScreenPoint> =
        points.iter().zip(&expected).filter(|(_, visible)| !**visible).map(|(p, _)| *p).collect();
    let near = hidden.iter().map(|point| ScreenPoint { radius: 40.0, depth: 0.03, ..*point }).collect();
    let answer = world.points.ask(near);
    world.draw();
    assert!(answer.try_recv().unwrap().contains(&true));

    let answer = world.points.ask(Vec::new());
    world.draw();
    assert!(answer.try_recv().unwrap().is_empty());
    let too_many = vec![points[0]; PointDepth::MAX_POINTS + 10];
    let answer = world.points.ask(too_many);
    world.draw();
    assert_eq!(answer.try_recv().unwrap().len(), PointDepth::MAX_POINTS);
}
