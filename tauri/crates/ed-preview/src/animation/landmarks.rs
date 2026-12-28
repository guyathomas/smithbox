//! Non-selectable bone and attachment markers in animation previews.
use sb_contract::{AppError, Result};
use sb_io::{Matrix4x4, Vector3};
use sb_render::{
    animation::ModelAnimator,
    debug_primitives::{Marker, Markers, PrimitiveProxy},
    scene_core::RenderSet,
    viewport_host::Stage,
};
use sb_resources::animation_data::ModelRig;
use sb_settings::{Settings, ViewportSettings};
use serde::Serialize;
use ts_rs::TS;

#[derive(Clone, Serialize, TS)]
pub struct RigLabel {
    pub position: [f32; 3],
    pub text: String,
    pub selected: bool,
    pub dummy: bool,
}

struct Point {
    name: String,
    proxy: PrimitiveProxy,
    rest: Matrix4x4,
    node: Option<usize>,
    local: Matrix4x4,
    dummy: bool,
}

pub struct Landmarks(Vec<Point>);

// Size the sphere and its arrows inside the pose, so changing size leaves the
// label anchor, actor, camera and active animation alone.
fn marker_sizes(viewport: &ViewportSettings) -> (Matrix4x4, Matrix4x4) {
    let scale = |size| Matrix4x4::from_scale(Vector3::splat(size));
    (scale(viewport.NodeMeshSize), scale(viewport.DummyMeshSize))
}

impl Landmarks {
    pub fn new(stage: &Stage, rig: &ModelRig, settings: &Settings) -> Result<Self> {
        let parts = Markers::new(&stage.card.resources);
        let unit = ViewportSettings { NodeMeshSize: 1., DummyMeshSize: 1., ..settings.viewport.clone() };
        let mut points = Vec::with_capacity(rig.nodes().len() + rig.dummies.len());
        let add = |marker| {
            parts
                .add(
                    |set| match set {
                        RenderSet::Scene => &stage.scene,
                        RenderSet::Overlay => &stage.overlay,
                    },
                    marker,
                    &unit,
                    &settings.graphics,
                    |look| {
                        look.visible = false;
                        look.can_be_clicked = false
                    },
                )
                .map_err(|error| AppError::refused(error.to_string()))
        };
        for (index, bone) in rig.nodes().iter().enumerate() {
            points.push(Point {
                name: bone.name.clone(),
                proxy: add(Marker::Bone)?,
                rest: bone.reference_world,
                node: Some(index),
                local: Matrix4x4::IDENTITY,
                dummy: false,
            });
        }
        for dummy in &rig.dummies {
            let local = dummy.offset;
            let rest = dummy.node.and_then(|i| rig.nodes().get(i)).map_or(local, |bone| local * bone.reference_world);
            points.push(Point {
                name: dummy.reference_id.to_string(),
                proxy: add(Marker::Dummy)?,
                rest,
                node: dummy.node,
                local,
                dummy: true,
            });
        }
        Ok(Self(points))
    }

    pub fn show(
        &self,
        animator: Option<&ModelAnimator>,
        world: Matrix4x4,
        nodes: bool,
        dummies: bool,
        settings: &Settings,
    ) {
        let viewport = &settings.viewport;
        let (node_size, dummy_size) = marker_sizes(viewport);
        let [node, dummy] = [Marker::Bone, Marker::Dummy].map(|marker| marker.look(viewport, &settings.graphics).look);
        for point in &self.0 {
            let (visible, shape, colors) =
                if point.dummy { (dummies, dummy_size, &dummy) } else { (nodes, node_size, &node) };
            let old = point.proxy.look();
            if !visible && !old.visible {
                continue;
            }
            let bone = point.node.and_then(|i| animator?.nodes().get(i));
            let posed = bone.map_or(point.rest, |bone| point.local * *bone) * world;
            if old.visible != visible
                || old.world != posed
                || old.shape != shape
                || old.material.color != colors.material.color
                || old.highlight != colors.highlight
            {
                point.proxy.change(|l| {
                    l.visible = visible;
                    l.shape = shape;
                    l.material.color = colors.material.color;
                    l.highlight = colors.highlight;
                    l.world = posed
                });
            }
        }
    }
    pub fn labels(&self, nodes: bool, dummies: bool) -> Vec<RigLabel> {
        if !nodes && !dummies {
            return vec![];
        }
        self.0
            .iter()
            .filter_map(|p| {
                if !(if p.dummy { dummies } else { nodes }) {
                    return None;
                }
                let look = p.proxy.look();
                let v = look.world.translation();
                look.visible.then(|| RigLabel {
                    text: p.name.clone(),
                    position: [v.x, v.y, v.z],
                    selected: false,
                    dummy: p.dummy,
                })
            })
            .collect()
    }
}

#[test]
fn changing_marker_sizes_matches_rebuilt_spheres_and_arrows_without_moving_labels() {
    use sb_render::debug_primitives::MarkerShape;

    let unit = ViewportSettings { NodeMeshSize: 1., DummyMeshSize: 1., ..Default::default() };
    let anchor = Vector3::new(3., 4., 5.);
    let world = Matrix4x4::from_translation(anchor);
    for (node, dummy) in [(0.25, 0.125), (0.5, 0.0625)] {
        let viewport = ViewportSettings { NodeMeshSize: node, DummyMeshSize: dummy, ..Default::default() };
        let (nodes, dummies) = marker_sizes(&viewport);
        for (marker, shape) in [(MarkerShape::Bone, nodes), (MarkerShape::Dummy, dummies)] {
            assert_eq!((shape * world).translation(), anchor);
            let points: Vec<_> = marker.shape(&unit).points.iter().map(|p| p.transform(&shape)).collect();
            assert_eq!(points, marker.shape(&viewport).points);
        }
    }
}
