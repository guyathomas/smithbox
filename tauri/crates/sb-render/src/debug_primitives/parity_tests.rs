//! That markers have the shapes and the colours of the C#, and are put into a scene in the same way. The files are made by
//! `parity-app/Generators/RendererDebugPrimitives.cs`. `tests/debug_primitives.rs` has the pictures.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_settings::{GraphicsSettings, RenderFilter, ViewportSettings};
use sb_viewport::BoundingBox;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use wgpu::CompareFunction;

use super::*;
use crate::basic_shaders::{self, DebugMaterial};
use crate::gpu_core::memory_tests::gpu;
use crate::gpu_core::RenderPipelineDesc;
use crate::mesh_proxies::MeshScene;
use crate::scene_core::{scene_changes, DrawOrder, RenderScene, RenderSet, SceneResources, SceneSizes};
use crate::scene_pipeline::{self, LightKind, ViewLayout};
use crate::textures::TableSizes;

macro_rules! lines {
    ($name:literal) => {
        lines(include_str!(concat!("../../tests/fixtures/debug_primitives/", $name, ".jsonl")))
    };
}

fn lines<T: DeserializeOwned>(text: &str) -> Vec<T> {
    text.lines().map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {line}"))).collect()
}

fn points(words: &[u32]) -> Vec<Vector3> {
    words
        .as_chunks::<3>()
        .0
        .iter()
        .map(|point| point.map(f32::from_bits))
        .map(|[x, y, z]| Vector3::new(x, y, z))
        .collect()
}

fn bounds(words: [u32; 6]) -> BoundingBox {
    let points = points(&words);
    BoundingBox::new(points[0], points[1])
}

fn matrix(words: [u32; 16]) -> Matrix4x4 {
    let rows = words.map(f32::from_bits);
    let row = |row: usize| Vector4::new(rows[row * 4], rows[row * 4 + 1], rows[row * 4 + 2], rows[row * 4 + 3]);
    Matrix4x4::from_rows([row(0), row(1), row(2), row(3)])
}

fn is_near(a: Vector3, b: Vector3) -> bool {
    a.distance(b) <= 1e-5 * a.length().max(1.0)
}

#[track_caller]
fn assert_bounds(what: &str, ours: BoundingBox, theirs: BoundingBox) {
    assert!(is_near(ours.min, theirs.min) && is_near(ours.max, theirs.max), "{what}: {ours:?} {theirs:?}");
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TheirShape {
    name: String,
    lines: bool,
    points: Vec<u32>,
    bounds: [u32; 6],
    framing: [u32; 6],
}

/// The names that the C# has for the shapes of markers
const SHAPES: [(&str, MarkerShape); 23] = [
    ("_regionBox", MarkerShape::Box),
    ("_regionSolidBox", MarkerShape::BoxFill),
    ("_placeholderBox", MarkerShape::TallBox),
    ("_regionSolidBox_Default", MarkerShape::TallBoxFill),
    ("_regionSolidBox_Enemy", MarkerShape::TallBoxFill),
    ("_regionSolidBox_Player", MarkerShape::TallBoxFill),
    ("_fogVolumeBox", MarkerShape::CenteredBox),
    ("_fogVolumeSolidBox", MarkerShape::CenteredBoxFill),
    ("_regionCylinder", MarkerShape::Cylinder),
    ("_regionSolidCylinder", MarkerShape::CylinderFill),
    ("_regionSphere", MarkerShape::Sphere),
    ("_lightSphere", MarkerShape::Sphere),
    ("_regionSolidSphere", MarkerShape::SphereFill),
    ("_regionSolidSphere_Interactable", MarkerShape::SphereFill),
    ("_regionPoint", MarkerShape::Point),
    ("_regionSolidPoint", MarkerShape::PointFill),
    ("_lightCone", MarkerShape::LightCone),
    ("_lightProbe", MarkerShape::LightProbe),
    ("_modelMarkerTree", MarkerShape::Tree),
    ("_placementOrb", MarkerShape::Handle),
    ("_dmyPoint", MarkerShape::Dummy),
    ("_jointSphere", MarkerShape::Bone),
    // The fog itself
    ("_fogVolumeFogBox", MarkerShape::CenteredBoxFill),
];

/// Those that no marker has
const UNUSED: [&str; 7] = [
    "_modelMarkerChr",
    "_modelMarkerObj",
    "_modelMarkerPlayer",
    "_modelMarkerOther",
    "_modelMarkerBush",
    "_autoInvadeSphere",
    "_dmySphereFwdUp",
];

fn shape_of(name: &str) -> Option<MarkerShape> {
    let handle = name.starts_with("_edgePoint_").then_some(MarkerShape::Handle);
    SHAPES.iter().find(|(theirs, _)| *theirs == name).map(|(_, shape)| *shape).or(handle)
}

#[test]
fn shapes_have_the_lines_and_triangles_of_the_original() {
    let settings = ViewportSettings { DummyMeshSize: 0.07, NodeMeshSize: 0.03, ..Default::default() };
    for theirs in lines!("shapes") as Vec<TheirShape> {
        let name = theirs.name.as_str();
        let their_points = points(&theirs.points);
        let ours = match name {
            "dome" => Shape::wire_capsule(CapsulePart::Dome),
            "tube" => Shape::wire_capsule(CapsulePart::Tube),
            "solid dome" => Shape::solid_capsule(CapsulePart::Dome),
            "solid tube" => Shape::solid_capsule(CapsulePart::Tube),
            "grid" => Shape::grid(),
            "cursor" => Shape::wire_sphere(1.0, 8, 12),
            "joint" => Shape::solid_sphere(1.0, 6, 8),
            "lines" => Shape::lines(their_points.as_chunks().0.iter().copied()),
            "triangles" => Shape::triangles(their_points.as_chunks().0.iter().copied()),
            _ => match shape_of(name) {
                Some(shape) => shape.shape(&settings),
                None => {
                    assert!(UNUSED.contains(&name), "{name}");
                    continue;
                }
            },
        };
        assert_eq!(ours.kind == ShapeKind::Lines, theirs.lines, "{name}");
        assert_bounds(name, ours.framing, bounds(theirs.framing));
        if matches!(name, "lines" | "triangles" | "grid" | "dome" | "solid dome" | "tube" | "solid tube") {
            assert_bounds(name, ours.bounds(), bounds(theirs.bounds));
        }

        // Each of theirs is one of ours, in whatever order, also of the points of a triangle
        let corners = if theirs.lines { 2 } else { 3 };
        assert_eq!(ours.points.len(), their_points.len(), "{name}");
        let mut rest: Vec<_> = ours.points.chunks(corners).collect();
        for theirs in their_points.chunks(corners) {
            let is_same = |ours: &&[Vector3]| {
                let has = |points: &[Vector3], point: &Vector3| points.iter().any(|other| is_near(*point, *other));
                ours.iter().all(|point| has(theirs, point)) && theirs.iter().all(|point| has(ours, point))
            };
            let found = rest.iter().position(is_same).unwrap_or_else(|| panic!("{name}: {theirs:?}"));
            rest.swap_remove(found);
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Settings {
    viewport: HashMap<String, serde_json::Value>,
    graphics: HashMap<String, serde_json::Value>,
    color: [u8; 3],
    markers: HashMap<String, TheirMarker>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TheirMarker {
    shape: String,
    in_overlay: bool,
    color: [u8; 4],
    highlight: [u8; 4],
    visible: bool,
    pickable: bool,
    translucent: bool,
    on_top: bool,
    others: bool,
}

macro_rules! fill {
    ($type:ident, $from:expr; $($name:ident,)*) => {
        $type { $($name: serde_json::from_value($from[stringify!($name)].clone()).unwrap(),)* ..Default::default() }
    };
}

impl Settings {
    /// Those that markers have
    fn read(&self) -> (ViewportSettings, GraphicsSettings) {
        let viewport = fill! { ViewportSettings, self.viewport;
            Viewport_Auto_Invade_Marker_Base_Color,
            Viewport_Auto_Invade_Marker_Highlight_Color,
            Viewport_Bone_Marker_Base_Color,
            Viewport_Bone_Marker_Highlight_Color,
            Viewport_Box_Region_Base_Color,
            Viewport_Box_Region_Highlight_Color,
            Viewport_Cylinder_Region_Base_Color,
            Viewport_Cylinder_Region_Highlight_Color,
            Viewport_Directional_Light_Highlight_Color,
            Viewport_Dummy_Polygon_Base_Color,
            Viewport_Dummy_Polygon_Highlight_Color,
            Viewport_Fog_Volume_Base_Color,
            Viewport_Fog_Volume_Highlight_Color,
            Viewport_Level_Connector_Marker_Base_Color,
            Viewport_Level_Connector_Marker_Highlight_Color,
            Viewport_Map_Limit_Wall_Base_Color,
            Viewport_Map_Limit_Wall_Highlight_Color,
            Viewport_MultiPlayer_Wall_Base_Color,
            Viewport_MultiPlayer_Wall_Highlight_Color,
            Viewport_Point_Light_Highlight_Color,
            Viewport_Point_Region_Base_Color,
            Viewport_Point_Region_Highlight_Color,
            Viewport_Region_Selection_Fill_Alpha,
            Viewport_Sphere_Region_Base_Color,
            Viewport_Sphere_Region_Highlight_Color,
            Viewport_Spot_Light_Highlight_Color,
        };
        let graphics = fill! { GraphicsSettings, self.graphics;
            GFX_Renderable_Default_Wireframe_Alpha,
            GFX_Renderable_LightProbeSphere_BaseColor,
            GFX_Renderable_LightProbeSphere_HighlightColor,
        };
        (viewport, graphics)
    }
}

fn marker(name: &str, color: [u8; 3]) -> Marker {
    use LightKind::{Directional, Point, Spot};
    match name {
        "BoxRegion" => Marker::BoxRegion,
        "BoxRegionFill" => Marker::BoxRegionFill,
        "CylinderRegion" => Marker::CylinderRegion,
        "CylinderRegionFill" => Marker::CylinderRegionFill,
        "SphereRegion" => Marker::SphereRegion,
        "SphereRegionFill" => Marker::SphereRegionFill,
        "PointRegion" => Marker::PointRegion,
        "PointRegionFill" => Marker::PointRegionFill,
        "Part" => Marker::Part,
        "PartFill" => Marker::PartFill,
        "Enemy" => Marker::Enemy,
        "EnemyFill" => Marker::EnemyFill,
        "Player" => Marker::Player,
        "PlayerFill" => Marker::PlayerFill,
        "Interactable" => Marker::Interactable,
        "InteractableFill" => Marker::InteractableFill,
        "SpeedTree" => Marker::SpeedTree,
        "PointLight" => Marker::Light(Point),
        "SpotLight" => Marker::Light(Spot),
        "DirectionalLight" => Marker::Light(Directional),
        "PointLightPlace" => Marker::LightPlace(Point),
        "SpotLightPlace" => Marker::LightPlace(Spot),
        "DirectionalLightPlace" => Marker::LightPlace(Directional),
        "LightFill" => Marker::LightFill,
        "LightProbe" => Marker::LightProbe,
        "Dummy" => Marker::Dummy,
        "Bone" => Marker::Bone,
        "AutoInvadePoint" => Marker::AutoInvadePoint,
        "LevelConnector" => Marker::LevelConnector,
        "MultiplayerWall" => Marker::MultiplayerWall,
        "MultiplayerWallFill" => Marker::MultiplayerWallFill,
        "MapLimit" => Marker::MapLimit,
        "MapLimitFill" => Marker::MapLimitFill,
        "FogVolume" => Marker::FogVolume,
        "FogVolumeFill" => Marker::FogVolumeFill,
        "Placement" => Marker::Placement,
        "EdgeStart" => Marker::EdgeStart,
        "EdgeEnd" => Marker::EdgeEnd,
        "EdgePull" => Marker::EdgePull,
        "Edge" => Marker::Edge { is_cylinder: false, color, on_top: false },
        "EdgeOnTop" => Marker::Edge { is_cylinder: true, color, on_top: true },
        "EdgeFill" => Marker::EdgeFill { is_cylinder: false, color },
        "EdgeCylinderFill" => Marker::EdgeFill { is_cylinder: true, color },
        "Detection" => Marker::Detection(color),
        "DetectionFill" => Marker::DetectionFill(color),
        "UnitBox" => Marker::UnitBox(color),
        "UnitBoxFill" => Marker::UnitBoxFill(color),
        other => panic!("{other}"),
    }
}

#[test]
fn markers_look_as_in_the_original() {
    for settings in lines!("markers") as Vec<Settings> {
        let (viewport, graphics) = settings.read();
        assert_eq!(settings.markers.len(), 47);
        for (name, theirs) in &settings.markers {
            let MarkerLook { shape, set, look } = marker(name, settings.color).look(&viewport, &graphics);
            assert_eq!(Some(shape), shape_of(&theirs.shape), "{name}");
            assert_eq!(set == RenderSet::Overlay, theirs.in_overlay, "{name}");
            assert_eq!([look.material.color, look.highlight], [theirs.color, theirs.highlight], "{name}");
            assert_eq!((look.visible, look.can_be_clicked), (theirs.visible, theirs.pickable), "{name}");
            assert_eq!(look.order, order(theirs.translucent, false, theirs.on_top), "{name}");
            assert!(!theirs.others && !look.only_hidden && look.shape == Matrix4x4::IDENTITY);
        }
    }
}

/// What the switches of the C# come to
fn order(is_translucent: bool, before_translucents: bool, on_top: bool) -> DrawOrder {
    match (is_translucent, before_translucents, on_top) {
        (true, true, _) => DrawOrder::BeforeTransparent,
        (true, false, _) => DrawOrder::Transparent,
        (false, _, true) => DrawOrder::OnTop,
        (false, _, false) => DrawOrder::Opaque,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TheirLight {
    kind: String,
    radius: u32,
    horizontal: u32,
    vertical: u32,
    shape: [u32; 16],
}

#[test]
fn lights_have_the_size_of_the_original() {
    for theirs in lines!("lights") as Vec<TheirLight> {
        let kind = match theirs.kind.as_str() {
            "Point" => LightKind::Point,
            "Spot" => LightKind::Spot,
            "Directional" => LightKind::Directional,
            other => panic!("{other}"),
        };
        let [radius, horizontal, vertical] = [theirs.radius, theirs.horizontal, theirs.vertical].map(f32::from_bits);
        let ours = light_shape(kind, radius, horizontal, vertical);
        assert_matrix(&ours, &matrix(theirs.shape));
    }
}

#[track_caller]
fn assert_matrix(ours: &Matrix4x4, theirs: &Matrix4x4) {
    for (ours, theirs) in ours.rows().iter().zip(theirs.rows()) {
        assert!((ours.w - theirs.w).abs() < 1e-6 && is_near(ours.xyz(), theirs.xyz()), "{ours:?} {theirs:?}");
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    kind: String,
    points: Vec<u32>,
    overlay: bool,
    world: [u32; 16],
    shape: [u32; 16],
    color: [u8; 4],
    highlight: [u8; 4],
    cells: u32,
    fade: u32,
    axis_lines: bool,
    major: u16,
    offset: [f32; 2],
    width: u32,
    pickable: bool,
    visible: bool,
    filter: i32,
    selected: bool,
    out_of_focus: bool,
    translucent: bool,
    before_translucents: bool,
    only_hidden: bool,
    on_top: bool,

    order: String,
    bounds: [u32; 6],
    world_bounds: [u32; 6],
    local_bounds: [u32; 6],
    framing: [u32; 6],
    seen_visible: bool,
    seen_filter: i32,
    index_count: u32,
    instance_count: u32,
    slot: u32,
    main: Pipeline,
    picking: Pipeline,
    instance: Vec<u32>,
    material: Vec<u32>,
    material_index: u32,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
struct Pipeline {
    shader: String,
    constants: Vec<[u32; 2]>,
    color: String,
    alpha: String,
    blend_enabled: bool,
    writes_others: bool,
    targets: usize,
    depth_test: bool,
    depth_write: bool,
    compare: String,
    cull: String,
    bias: [f32; 2],
    topology: String,
}

impl Pipeline {
    fn check(&self, ours: &RenderPipelineDesc) {
        assert_eq!(
            ours.shader,
            crate::gpu_core::ShaderKey::new(if self.shader == "ViewportGrid" { "ViewportGrid" } else { "DebugWire" })
        );
        // Those that say which pass it is are entry points here
        let theirs =
            self.constants.iter().filter(|[id, _]| *id < 98).map(|[id, value]| (*id as u16, f64::from(*value)));
        assert_eq!(ours.constants.iter().collect::<Vec<_>>(), theirs.collect::<Vec<_>>());
        let depth = ours.depth.as_ref().unwrap();
        let compare = match self.compare.as_str() {
            "GreaterOrEqual" => CompareFunction::GreaterEqual,
            "Less" => CompareFunction::Less,
            other => panic!("{other}"),
        };
        assert!(self.depth_test && self.bias == [0.0; 2] && depth.bias == Default::default());
        assert_eq!((depth.depth_compare, depth.depth_write_enabled), (Some(compare), Some(self.depth_write)));
        assert!(self.cull == "None" && ours.primitive.cull_mode.is_none());
        assert_eq!(format!("{:?}", ours.primitive.topology), self.topology);

        assert_eq!(ours.targets.len(), self.targets);
        let mut targets = ours.targets.iter().flatten();
        let first = targets.next().unwrap();
        let of =
            |part: wgpu::BlendComponent| format!("{:?} {:?} {:?}", part.src_factor, part.dst_factor, part.operation);
        let blend = first.blend.map(|blend| [of(blend.color), of(blend.alpha)]);
        assert!(self.blend_enabled && first.write_mask == wgpu::ColorWrites::ALL);
        assert_eq!(blend, Some([self.color.clone(), self.alpha.clone()]));
        assert!(targets.all(|target| target.write_mask.is_empty() != self.writes_others));
    }
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)).collect()
}

impl Case {
    fn look(&self) -> PrimitiveLook {
        PrimitiveLook {
            world: matrix(self.world),
            shape: matrix(self.shape),
            material: DebugMaterial {
                color: self.color,
                grid_cells: f32::from_bits(self.cells),
                fade_distance: f32::from_bits(self.fade),
                axis_lines: self.axis_lines,
                major_interval: self.major,
                offset: self.offset,
                line_width: f32::from_bits(self.width),
            },
            highlight: self.highlight,
            visible: self.visible,
            filter: RenderFilter(self.filter),
            groups: None,
            selects: None,
            can_be_clicked: self.pickable,
            selected: self.selected,
            out_of_focus: self.out_of_focus,
            order: order(self.translucent, self.before_translucents, self.on_top),
            only_hidden: self.only_hidden,
        }
    }

    fn check(&self, resources: &Arc<SceneResources>, view: &ViewLayout) {
        let points = points(&self.points);
        let shape = match self.kind.as_str() {
            "Lines" => Shape::lines(points.as_chunks().0.iter().copied()),
            "Triangles" => Shape::triangles(points.as_chunks().0.iter().copied()),
            _ => Shape::grid(),
        };
        let primitive = Primitive::new(resources, &shape).unwrap();
        resources.geometry.flush();
        let set = if self.overlay { RenderSet::Overlay } else { RenderSet::Scene };
        let (changes, mut queue) = scene_changes();
        let meshes = MeshScene::new(resources, view, set, changes);
        let mut scene = RenderScene::new();
        let proxy = PrimitiveProxy::new(&meshes, &primitive, self.look());
        let end = Instant::now() + Duration::from_secs(20);
        while !proxy.is_there() {
            assert!(Instant::now() < end, "it never came");
            queue.run(&mut scene, resources);
            std::thread::sleep(Duration::from_millis(1));
        }

        for (what, ours, theirs) in [
            ("world", proxy.bounds(), self.world_bounds),
            ("local", proxy.local_bounds(), self.local_bounds),
            ("framing", proxy.framing(), self.framing),
        ] {
            assert_bounds(what, ours, bounds(theirs));
        }
        let seen = proxy.seen();
        let renderable = scene.get(seen.id).unwrap();
        assert_bounds("drawn", renderable.bounds, bounds(self.bounds));
        assert_eq!(format!("{:?}", renderable.order), self.order);
        assert_eq!((renderable.visible, renderable.filter), (self.seen_visible, RenderFilter(self.seen_filter)));
        assert!(!renderable.can_glow && !renderable.hidden_in_wireframe);
        let draw = &renderable.mesh.arguments;
        assert_eq!([draw.index_count, draw.instance_count], [self.index_count, self.instance_count]);

        self.main.check(&seen.main);
        assert_eq!(seen.picking.is_some(), renderable.pipelines.picking.is_some());
        // What can't be clicked is drawn as always there
        assert_eq!(seen.picking.is_some(), self.picking != self.main);

        assert_eq!(words(&seen.material), self.material);
        let (ours, mut theirs) = (words(&seen.instance), self.instance.clone());
        assert_eq!((theirs[16], theirs[19] & 0x3FFF_FFFF), (self.material_index, self.slot));
        (theirs[16], theirs[19]) = (seen.material_index, seen.id.entity());
        assert_matrix(&matrix(*ours.first_chunk().unwrap()), &matrix(*theirs.first_chunk().unwrap()));
        assert_eq!(ours[16..], theirs[16..]);
    }
}

#[test]
fn markers_are_put_into_a_scene_as_by_the_original() {
    let Some((_alone, gpu)) = gpu() else { return };
    let textures = TableSizes { textures: 16, cubes: 4, volumes: 4, fill_up: false };
    let sizes = SceneSizes { instances: 1 << 12, grass: 1 << 12, materials: 1 << 12, bones: 1 << 12, textures };
    let resources = SceneResources::new(&gpu, sizes, &[scene_pipeline::SHADERS, basic_shaders::SHADERS]).unwrap();
    let view = ViewLayout::new(&resources).unwrap();
    let cases: Vec<Case> = lines!("proxies");
    assert!(cases.len() >= 100);
    for (number, case) in cases.iter().enumerate() {
        let run = std::panic::AssertUnwindSafe(|| case.check(&resources, &view));
        if let Err(error) = std::panic::catch_unwind(run) {
            eprintln!("case {number}: {}", case.kind);
            std::panic::resume_unwind(error);
        }
    }
}
