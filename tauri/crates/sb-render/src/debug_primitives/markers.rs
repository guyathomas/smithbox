//! What the markers of the editors look like

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_io::{Matrix4x4, Vector3};
use sb_settings::{GraphicsSettings, ViewportSettings};

use super::{Arrow, Primitive, PrimitiveLook, PrimitiveProxy, Shape};
use crate::gpu_core::OutOfMemory;
use crate::mesh_proxies::MeshScene;
use crate::scene_core::{DrawOrder, RenderSet, SceneResources};
use crate::scene_pipeline::LightKind;

/// Something that is shown by a marker. Most have two: the lines, and a faint surface (`…Fill`) that is there while it is selected, or
/// always where [`PrimitiveLook::visible`] is set from the start.
///
/// Except for those with a size of their own they are one unit large, and get their size with their place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Marker {
    BoxRegion,
    BoxRegionFill,
    CylinderRegion,
    CylinderRegionFill,
    SphereRegion,
    SphereRegionFill,
    PointRegion,
    PointRegionFill,

    /// Of a part of a map that has no model to show
    Part,
    PartFill,
    Enemy,
    EnemyFill,
    Player,
    PlayerFill,
    /// An object that is only there to be used
    Interactable,
    InteractableFill,
    /// A tree that is made by SpeedTree, whose models can't be shown
    SpeedTree,

    /// What it shines on. Its size is a [`light_shape`].
    Light(LightKind),
    /// Only where it is, for views where the light itself is seen
    LightPlace(LightKind),
    LightFill,
    LightProbe,

    /// A dummy polygon of a model: the long arrow shows where it faces, and the short one what is up
    Dummy,
    /// A bone of a model, with an arrow to where its children usually are
    Bone,

    AutoInvadePoint,
    LevelConnector,
    MultiplayerWall,
    MultiplayerWallFill,
    MapLimit,
    MapLimitFill,
    /// The box of a volume of fog
    FogVolume,
    FogVolumeFill,

    /// Where something will be put
    Placement,
    EdgeStart,
    EdgeEnd,
    EdgePull,
    /// Of the EDGE editor: a cylinder for a ledge, a wall or a pull line, otherwise a point
    Edge {
        is_cylinder: bool,
        color: [u8; 3],
        on_top: bool,
    },
    EdgeFill {
        is_cylinder: bool,
        color: [u8; 3],
    },
    /// How far an enemy sees or hears
    Detection([u8; 3]),
    DetectionFill([u8; 3]),
    /// Around the origin, for whatever has a size
    UnitBox([u8; 3]),
    UnitBoxFill([u8; 3]),
}

/// The shapes that markers share
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MarkerShape {
    /// On y = 0, as regions are
    Box,
    BoxFill,
    /// As high as a person
    TallBox,
    TallBoxFill,
    /// Around the origin
    CenteredBox,
    CenteredBoxFill,
    Cylinder,
    CylinderFill,
    Sphere,
    SphereFill,
    Point,
    PointFill,
    LightCone,
    LightProbe,
    Tree,
    /// Small and solid, for points that can be moved
    Handle,
    Dummy,
    Bone,
}

/// How a [`Marker`] is made
#[derive(Debug, Clone)]
pub struct MarkerLook {
    pub shape: MarkerShape,
    /// Which set of the scene it belongs in
    pub set: RenderSet,
    pub look: PrimitiveLook,
}

/// Makes markers, whose shapes are put on the graphics card when they are first needed
pub struct Markers {
    resources: Arc<SceneResources>,
    /// With the size they were made for
    shapes: Mutex<HashMap<MarkerShape, (f32, Arc<Primitive>)>>,
}

const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const CYAN: [u8; 3] = [0, 255, 255];
const YELLOW: [u8; 3] = [255, 255, 0];
const PURPLE: [u8; 3] = [128, 0, 128];
const LIGHT_BLUE: [u8; 3] = [173, 216, 230];
const DARK_RED: [u8; 3] = [139, 0, 0];
const DARK_BLUE: [u8; 3] = [0, 0, 139];
const DARK_CYAN: [u8; 3] = [0, 139, 139];

/// The colours of settings go from 0 to 1, but their opacity from 0 to 100
fn with_opacity(color: sb_settings::Vector3, opacity: f32) -> [u8; 4] {
    let [r, g, b] = [color.x, color.y, color.z].map(|part| (part * 255.0) as u8);
    [r, g, b, (255.0 * (opacity / 100.0)) as u8]
}

fn setting(color: [u8; 3]) -> sb_settings::Vector3 {
    let [r, g, b] = color.map(|part| f32::from(part) / 255.0);
    sb_settings::Vector3::new(r, g, b)
}

impl Marker {
    pub fn look(self, viewport: &ViewportSettings, graphics: &GraphicsSettings) -> MarkerLook {
        let v = viewport;
        let made = |shape, look| MarkerLook { shape, set: RenderSet::Scene, look };
        let lines = |shape, color, highlight| {
            let opacity = graphics.GFX_Renderable_Default_Wireframe_Alpha;
            let look = PrimitiveLook::new(with_opacity(color, opacity));
            made(shape, PrimitiveLook { highlight: with_opacity(highlight, opacity), ..look })
        };
        let line_colors = |shape, color, highlight| lines(shape, setting(color), setting(highlight));
        // While something is selected
        let fill = |shape, color| {
            let look = PrimitiveLook::new(with_opacity(color, v.Viewport_Region_Selection_Fill_Alpha));
            made(shape, PrimitiveLook { order: DrawOrder::Transparent, can_be_clicked: false, visible: false, ..look })
        };
        let highlighted_fill = |shape, color, highlight| {
            let mut made = fill(shape, color);
            made.look.highlight = with_opacity(highlight, v.Viewport_Region_Selection_Fill_Alpha);
            made
        };
        // Always there and clicked as the lines are, for what is small or has nothing else to click on
        let body = |shape, color, highlight| {
            let mut made = highlighted_fill(shape, color, highlight);
            (made.look.visible, made.look.can_be_clicked) = (true, true);
            made
        };
        let body_colors = |shape, color, highlight| body(shape, setting(color), setting(highlight));
        // Always there, but not in the way of a click
        let shown = |mut made: MarkerLook| {
            made.look.visible = true;
            made
        };
        let not_clicked = |mut made: MarkerLook| {
            made.look.can_be_clicked = false;
            made
        };
        let handle = |color| {
            let look = PrimitiveLook::new(with_opacity(setting(color), 25.0));
            made(MarkerShape::Handle, PrimitiveLook { order: DrawOrder::OnTop, ..look })
        };
        let in_overlay = |made| MarkerLook { set: RenderSet::Overlay, ..made };
        let light_highlight = |kind| match kind {
            LightKind::Spot => v.Viewport_Spot_Light_Highlight_Color,
            LightKind::Directional => v.Viewport_Directional_Light_Highlight_Color,
            LightKind::Point => v.Viewport_Point_Light_Highlight_Color,
        };

        match self {
            Self::BoxRegion => {
                lines(MarkerShape::Box, v.Viewport_Box_Region_Base_Color, v.Viewport_Box_Region_Highlight_Color)
            }
            Self::BoxRegionFill => fill(MarkerShape::BoxFill, v.Viewport_Box_Region_Highlight_Color),
            Self::CylinderRegion => lines(
                MarkerShape::Cylinder,
                v.Viewport_Cylinder_Region_Base_Color,
                v.Viewport_Cylinder_Region_Highlight_Color,
            ),
            Self::CylinderRegionFill => fill(MarkerShape::CylinderFill, v.Viewport_Cylinder_Region_Highlight_Color),
            Self::SphereRegion => lines(
                MarkerShape::Sphere,
                v.Viewport_Sphere_Region_Base_Color,
                v.Viewport_Sphere_Region_Highlight_Color,
            ),
            Self::SphereRegionFill => fill(MarkerShape::SphereFill, v.Viewport_Sphere_Region_Highlight_Color),
            Self::PointRegion => {
                lines(MarkerShape::Point, v.Viewport_Point_Region_Base_Color, v.Viewport_Point_Region_Highlight_Color)
            }
            Self::PointRegionFill => fill(MarkerShape::PointFill, v.Viewport_Point_Region_Highlight_Color),

            Self::Part => line_colors(MarkerShape::TallBox, DARK_CYAN, CYAN),
            Self::PartFill => body_colors(MarkerShape::TallBoxFill, DARK_CYAN, CYAN),
            Self::Enemy => line_colors(MarkerShape::TallBox, DARK_RED, RED),
            Self::EnemyFill => body_colors(MarkerShape::TallBoxFill, DARK_RED, RED),
            Self::Player => line_colors(MarkerShape::TallBox, DARK_BLUE, BLUE),
            Self::PlayerFill => body_colors(MarkerShape::TallBoxFill, DARK_BLUE, BLUE),
            Self::Interactable => line_colors(MarkerShape::Sphere, BLUE, LIGHT_BLUE),
            Self::InteractableFill => body_colors(MarkerShape::SphereFill, BLUE, LIGHT_BLUE),
            Self::SpeedTree => {
                let look = PrimitiveLook::new(with_opacity(v.Viewport_Box_Region_Base_Color, 50.0));
                let highlight = with_opacity(v.Viewport_Box_Region_Highlight_Color, 50.0);
                made(MarkerShape::Tree, PrimitiveLook { highlight, ..look })
            }

            Self::Light(kind) => {
                let shape = if kind == LightKind::Point { MarkerShape::Sphere } else { MarkerShape::LightCone };
                lines(shape, setting(YELLOW), light_highlight(kind))
            }
            Self::LightPlace(kind) => lines(MarkerShape::Point, setting(YELLOW), light_highlight(kind)),
            Self::LightFill => fill(MarkerShape::PointFill, setting(YELLOW)),
            Self::LightProbe => lines(
                MarkerShape::LightProbe,
                graphics.GFX_Renderable_LightProbeSphere_BaseColor,
                graphics.GFX_Renderable_LightProbeSphere_HighlightColor,
            ),

            Self::Dummy => in_overlay(lines(
                MarkerShape::Dummy,
                v.Viewport_Dummy_Polygon_Base_Color,
                v.Viewport_Dummy_Polygon_Highlight_Color,
            )),
            Self::Bone => in_overlay(lines(
                MarkerShape::Bone,
                v.Viewport_Bone_Marker_Base_Color,
                v.Viewport_Bone_Marker_Highlight_Color,
            )),

            Self::AutoInvadePoint => lines(
                MarkerShape::Sphere,
                v.Viewport_Auto_Invade_Marker_Base_Color,
                v.Viewport_Auto_Invade_Marker_Highlight_Color,
            ),
            Self::LevelConnector => lines(
                MarkerShape::Sphere,
                v.Viewport_Level_Connector_Marker_Base_Color,
                v.Viewport_Level_Connector_Marker_Highlight_Color,
            ),
            Self::MultiplayerWall => lines(
                MarkerShape::Box,
                v.Viewport_MultiPlayer_Wall_Base_Color,
                v.Viewport_MultiPlayer_Wall_Highlight_Color,
            ),
            Self::MultiplayerWallFill => body(
                MarkerShape::BoxFill,
                v.Viewport_MultiPlayer_Wall_Base_Color,
                v.Viewport_MultiPlayer_Wall_Highlight_Color,
            ),
            Self::MapLimit => {
                lines(MarkerShape::Box, v.Viewport_Map_Limit_Wall_Base_Color, v.Viewport_Map_Limit_Wall_Highlight_Color)
            }
            Self::MapLimitFill => body(
                MarkerShape::BoxFill,
                v.Viewport_Map_Limit_Wall_Base_Color,
                v.Viewport_Map_Limit_Wall_Highlight_Color,
            ),
            // The fog itself is always there, and these while it is selected
            Self::FogVolume => {
                let mut made = lines(
                    MarkerShape::CenteredBox,
                    v.Viewport_Fog_Volume_Base_Color,
                    v.Viewport_Fog_Volume_Highlight_Color,
                );
                made.look.visible = false;
                made
            }
            Self::FogVolumeFill => highlighted_fill(
                MarkerShape::CenteredBoxFill,
                v.Viewport_Fog_Volume_Base_Color,
                v.Viewport_Fog_Volume_Highlight_Color,
            ),

            Self::Placement => handle(PURPLE),
            Self::EdgeStart => handle(BLUE),
            Self::EdgeEnd => handle(RED),
            Self::EdgePull => handle(YELLOW),
            Self::Edge { is_cylinder, color, on_top } => {
                let shape = if is_cylinder { MarkerShape::Cylinder } else { MarkerShape::Point };
                let mut made = not_clicked(line_colors(shape, color, color));
                if on_top {
                    made.look.order = DrawOrder::OnTop;
                }
                made
            }
            Self::EdgeFill { is_cylinder, color } => shown(fill(
                if is_cylinder { MarkerShape::CylinderFill } else { MarkerShape::PointFill },
                setting(color),
            )),
            Self::Detection(color) => not_clicked(line_colors(MarkerShape::Sphere, color, color)),
            Self::DetectionFill(color) => shown(fill(MarkerShape::SphereFill, setting(color))),
            Self::UnitBox(color) => not_clicked(line_colors(MarkerShape::CenteredBox, color, color)),
            Self::UnitBoxFill(color) => shown(fill(MarkerShape::CenteredBoxFill, setting(color))),
        }
    }
}

impl MarkerShape {
    /// The size that a setting gives it, or 0 if it always has the same
    fn size(self, settings: &ViewportSettings) -> f32 {
        match self {
            Self::Dummy => settings.DummyMeshSize,
            Self::Bone => settings.NodeMeshSize,
            _ => 0.0,
        }
    }

    pub fn shape(self, settings: &ViewportSettings) -> Shape {
        let on_ground = |height| (Vector3::new(-0.5, 0.0, -0.5), Vector3::new(0.5, height, 0.5));
        let centered = (Vector3::splat(-0.5), Vector3::splat(0.5));
        let wire = |(min, max)| Shape::wire_box(min, max);
        let solid = |(min, max)| Shape::solid_box(min, max);
        let arrow = |direction, length, head| Arrow { direction, length, head };
        let (forward, up) = (arrow(Vector3::UNIT_Z, 3.5, 0.9), arrow(Vector3::UNIT_Y, 2.2, 0.6));
        match self {
            Self::Box => wire(on_ground(1.0)),
            Self::BoxFill => solid(on_ground(1.0)),
            Self::TallBox => wire(on_ground(2.0)),
            Self::TallBoxFill => solid(on_ground(2.0)),
            Self::CenteredBox => wire(centered),
            Self::CenteredBoxFill => solid(centered),
            Self::Cylinder => Shape::wire_cylinder(12),
            Self::CylinderFill => Shape::solid_cylinder(12),
            Self::Sphere => Shape::wire_sphere(1.0, 11, 12),
            Self::SphereFill => Shape::solid_sphere(1.0, 11, 12),
            Self::Point => Shape::wire_sphere(1.0, 1, 4),
            Self::PointFill => Shape::solid_sphere(1.0, 1, 4),
            Self::LightCone => Shape::light_cone(),
            Self::LightProbe => Shape::wire_sphere(0.1, 2, 2),
            Self::Tree => Shape::tree(6.0, 0.5, 3.0),
            Self::Handle => Shape::solid_sphere(0.1, 11, 12),
            Self::Dummy => Shape::sphere_with_arrows(self.size(settings), 6, 6, &[forward, up]),
            // Four in five bones of characters in ER and DS3 have their children along x
            Self::Bone => Shape::sphere_with_arrows(self.size(settings), 6, 6, &[arrow(Vector3::UNIT_X, 3.5, 0.9)]),
        }
    }
}

impl Markers {
    pub fn new(resources: &Arc<SceneResources>) -> Self {
        Self { resources: resources.clone(), shapes: Mutex::default() }
    }

    /// Those that were made keep their size when the settings change it
    pub fn primitive(&self, shape: MarkerShape, settings: &ViewportSettings) -> Result<Arc<Primitive>, OutOfMemory> {
        let size = shape.size(settings);
        let mut shapes = self.shapes.lock();
        if let Some((_, primitive)) = shapes.get(&shape).filter(|(made_for, _)| *made_for == size) {
            return Ok(primitive.clone());
        }
        let primitive = Primitive::new(&self.resources, &shape.shape(settings))?;
        shapes.insert(shape, (size, primitive.clone()));
        Ok(primitive)
    }

    /// Puts a marker into a scene. `scene` gives the set that it belongs in. Its place comes with [`PrimitiveProxy::change`], or before
    /// it is seen with `change`.
    pub fn add<'a>(
        &self,
        scene: impl FnOnce(RenderSet) -> &'a Arc<MeshScene>,
        marker: Marker,
        viewport: &ViewportSettings,
        graphics: &GraphicsSettings,
        change: impl FnOnce(&mut PrimitiveLook),
    ) -> Result<PrimitiveProxy, OutOfMemory> {
        let MarkerLook { shape, set, mut look } = marker.look(viewport, graphics);
        change(&mut look);
        Ok(PrimitiveProxy::new(scene(set), &self.primitive(shape, viewport)?, look))
    }
}

/// The [`PrimitiveLook::shape`] of a [`Marker::Light`]. The field of view is in degrees.
///
/// - A point is a sphere of its range.
/// - A spot is a cone along z, as long as its range and as wide as it shines. If one of its angles is 0, it is the same as the other.
/// - A directional light has no range, so it is always the same cone along z, which only shows where it shines.
pub fn light_shape(kind: LightKind, range: f32, horizontal_fov: f32, vertical_fov: f32) -> Matrix4x4 {
    const DIRECTIONAL_LENGTH: f32 = 2.0;
    const DIRECTIONAL_HALF_ANGLE: f32 = 20.0;
    let range = range.max(0.1);
    let cone = |length: f32, horizontal: f32, vertical: f32| {
        // A light can have 180 degrees, whose cone has no end
        let spread = |half: f32| (half.abs().clamp(0.5, 85.0) * std::f32::consts::PI / 180.0).tan();
        Matrix4x4::from_scale(Vector3::new(length * spread(horizontal), length * spread(vertical), length))
    };
    match kind {
        LightKind::Point => Matrix4x4::from_scale(Vector3::splat(range)),
        LightKind::Directional => cone(DIRECTIONAL_LENGTH, DIRECTIONAL_HALF_ANGLE, DIRECTIONAL_HALF_ANGLE),
        LightKind::Spot => {
            let vertical = if vertical_fov != 0.0 { vertical_fov } else { horizontal_fov };
            let horizontal = if horizontal_fov != 0.0 { horizontal_fov } else { vertical };
            cone(range, horizontal / 2.0, vertical / 2.0)
        }
    }
}
