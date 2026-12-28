//! The ledges of a collision or object of Sekiro, and where the grappling hook goes. C#: the display half of `EdgeBank`.

use std::f32::consts::PI;

use sb_containers::binder::Bnd4;
use sb_containers::read_file;
use sb_contract::Result;
use sb_io::{Matrix4x4, Quaternion, SoulsFile, Vector3};
use sb_mapfiles::edge::EdgeType;
use sb_mapfiles::Edge;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::ViewportSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeMarkerKind {
    Point,
    /// Where the player is pulled to
    Pull,
    Segment,
    PullLine,
}

/// Something that is shown for an entry of an EDGE file. An entry can have several.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeMarker {
    pub kind: EdgeMarkerKind,
    pub r#type: EdgeType,
    pub entry: usize,
    /// The same twice for a point
    pub ends: [Vector3; 2],
    pub is_selected: bool,
}

/// `selected` is the entry that the EDGE editor has selected
pub fn edge_markers(edge: &Edge, selected: Option<usize>) -> Vec<EdgeMarker> {
    let mut markers = Vec::with_capacity(edge.edges.len());
    for (index, entry) in edge.edges.iter().enumerate() {
        let is_selected = selected == Some(index);
        let mut mark = |kind, ends| {
            markers.push(EdgeMarker { kind, r#type: entry.r#type, entry: index, ends, is_selected });
        };
        let [start, end, pull] = [entry.v1, entry.v2, entry.v3];
        if entry.r#type == EdgeType::Grapple {
            mark(EdgeMarkerKind::Point, [start; 2]);
            // Some have no place to pull to
            if pull != Vector3::ZERO {
                mark(EdgeMarkerKind::Pull, [pull; 2]);
                if pull != start {
                    mark(EdgeMarkerKind::PullLine, [start, pull]);
                }
            }
        } else if start == end {
            // It has no direction to be drawn in
            mark(EdgeMarkerKind::Point, [start; 2]);
        } else {
            mark(EdgeMarkerKind::Segment, [start, end]);
        }
    }
    markers
}

impl EdgeMarker {
    /// Whether it is a line, which is drawn as a thin cylinder
    pub fn is_line(&self) -> bool {
        matches!(self.kind, EdgeMarkerKind::Segment | EdgeMarkerKind::PullLine)
    }

    /// Places a point or a cylinder of a metre. The selected one is a little larger.
    pub fn place(&self, settings: &ViewportSettings) -> Matrix4x4 {
        let grow = if self.is_selected { 1.4 } else { 1.0 };
        let size = settings.Viewport_Edge_Point_Size.max(0.01);
        let radius = settings.Viewport_Edge_Segment_Radius.max(0.005);
        let point = |size: f32| Matrix4x4::from_scale(Vector3::splat(size)) * Matrix4x4::from_translation(self.ends[0]);
        match self.kind {
            EdgeMarkerKind::Point => point(size * grow),
            EdgeMarkerKind::Pull => point(size * 0.6 * grow),
            EdgeMarkerKind::Segment => segment(self.ends, radius * grow),
            EdgeMarkerKind::PullLine => segment(self.ends, radius * 0.4 * grow),
        }
    }

    pub fn color(&self, settings: &ViewportSettings) -> [u8; 3] {
        let color = match (self.kind, self.r#type) {
            _ if self.is_selected => settings.Viewport_Edge_Selected_Color,
            (EdgeMarkerKind::Pull | EdgeMarkerKind::PullLine, _) => settings.Viewport_Edge_Pull_Color,
            (_, EdgeType::Grapple) => settings.Viewport_Edge_Grapple_Color,
            (_, EdgeType::Hang) => settings.Viewport_Edge_Hang_Color,
            _ => settings.Viewport_Edge_Hug_Color,
        };
        [color.x, color.y, color.z].map(|part| part as u8)
    }
}

/// Places a cylinder of a metre along y between two points that aren't the same
pub fn segment([start, end]: [Vector3; 2], radius: f32) -> Matrix4x4 {
    let axis = start - end;
    let length = axis.length();
    let direction = axis / length;
    let dot = Vector3::UNIT_Y.dot(direction);
    // Straight down there is no axis to turn around
    let rotation = if dot < -0.9999 {
        Quaternion::from_axis_angle(Vector3::UNIT_X, PI)
    } else {
        let Vector3 { x, y, z } = Vector3::UNIT_Y.cross(direction);
        Quaternion { x, y, z, w: 1.0 + dot }.normalize()
    };
    Matrix4x4::from_scale(Vector3::new(radius, length, radius))
        * Matrix4x4::from_quaternion(rotation)
        * Matrix4x4::from_translation(end)
}

/// The edges of an object, which are in its own binder. `None` for one without any.
pub fn read_object_edges(project: &ProjectModel, path: &VfsPath) -> Result<Option<Edge>> {
    let binder: Bnd4 = read_file(&project.files.fs().read(path)?)?.0;
    let is_edge = |name: &String| name.to_ascii_lowercase().ends_with(".edge");
    let file = binder.files.iter().find(|file| file.name.as_ref().is_some_and(is_edge));
    Ok(file.map(|file| Edge::from_bytes(&file.bytes)).transpose()?)
}
