//! EDGE display shared by the Map and Model editors. Each segment is a unit-height
//! cylinder with its base at the second point, following MsbEntity.GetEdgeSegmentTransform.
use sb_io::{Matrix4x4, Quaternion, Vector3};
use sb_mapfiles::edge::{Edge, EdgeType};
use sb_render::debug_primitives::Marker;
use sb_settings::ViewportSettings;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Point,
    Pull,
    PullLine,
    Segment,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EdgeMarker {
    pub kind: Kind,
    pub edge_type: EdgeType,
    pub entry: usize,
    pub a: Vector3,
    pub b: Vector3,
    pub selected: bool,
}

/// A grapple at its own pull position still shows both points. A missing pull is zero.
pub fn markers(edge: &Edge, selected: Option<usize>) -> Vec<EdgeMarker> {
    let mut markers = Vec::with_capacity(edge.edges.len());
    for (entry, item) in edge.edges.iter().enumerate() {
        let mut add = |kind, a, b| {
            markers.push(EdgeMarker { kind, edge_type: item.r#type, entry, a, b, selected: selected == Some(entry) })
        };
        if item.r#type == EdgeType::Grapple {
            add(Kind::Point, item.v1, item.v1);
            if item.v3 != Vector3::ZERO {
                add(Kind::Pull, item.v3, item.v3);
                if item.v3 != item.v1 {
                    add(Kind::PullLine, item.v1, item.v3);
                }
            }
        } else if item.v1 == item.v2 {
            add(Kind::Point, item.v1, item.v1);
        } else {
            add(Kind::Segment, item.v1, item.v2);
        }
    }
    markers
}

pub fn segment(start: Vector3, end: Vector3, radius: f32) -> Matrix4x4 {
    let axis = start - end;
    let length = axis.length();
    if length == 0.0 {
        return Matrix4x4::from_scale(Vector3::splat(radius)) * Matrix4x4::from_translation(end);
    }
    let direction = axis / length;
    let dot = direction.y;
    let rotation = if dot < -0.9999 {
        Quaternion::from_axis_angle(Vector3::UNIT_X, std::f32::consts::PI)
    } else {
        let v = Vector3::UNIT_Y.cross(direction);
        Quaternion::new(v.x, v.y, v.z, 1.0 + dot).normalize()
    };
    Matrix4x4::from_scale(Vector3::new(radius, length, radius))
        * Matrix4x4::from_quaternion(rotation)
        * Matrix4x4::from_translation(end)
}

fn rgb(v: sb_settings::settings::Vector3) -> [u8; 3] {
    [v.x as u8, v.y as u8, v.z as u8]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    point: f32,
    radius: f32,
    grapple: [u8; 3],
    hang: [u8; 3],
    hug: [u8; 3],
    pull: [u8; 3],
    selected: [u8; 3],
    hover: [u8; 3],
}

impl From<&ViewportSettings> for Style {
    fn from(v: &ViewportSettings) -> Self {
        Self {
            point: v.Viewport_Edge_Point_Size.max(0.01),
            radius: v.Viewport_Edge_Segment_Radius.max(0.005),
            grapple: rgb(v.Viewport_Edge_Grapple_Color),
            hang: rgb(v.Viewport_Edge_Hang_Color),
            hug: rgb(v.Viewport_Edge_Hug_Color),
            pull: rgb(v.Viewport_Edge_Pull_Color),
            selected: rgb(v.Viewport_Edge_Selected_Color),
            hover: rgb(v.Viewport_Edge_Hover_Color),
        }
    }
}

impl Style {
    pub fn color(&self, marker: EdgeMarker) -> [u8; 3] {
        match marker.kind {
            Kind::Pull | Kind::PullLine => self.pull,
            _ if marker.edge_type == EdgeType::Grapple => self.grapple,
            _ if marker.edge_type == EdgeType::Hang => self.hang,
            _ => self.hug,
        }
    }

    /// The wire and the fill share a placement. A selected wire draws over the scene.
    pub fn pieces(&self, marker: EdgeMarker, hover: bool) -> ([Marker; 2], Matrix4x4) {
        let color = if marker.selected {
            self.selected
        } else if hover {
            self.hover
        } else {
            self.color(marker)
        };
        let grow = if marker.selected || hover { 1.4 } else { 1.0 };
        let point = |scale| {
            Matrix4x4::from_scale(Vector3::splat(self.point * scale * grow)) * Matrix4x4::from_translation(marker.a)
        };
        let (is_cylinder, local) = match marker.kind {
            Kind::Point => (false, point(1.0)),
            Kind::Pull => (false, point(0.6)),
            Kind::Segment => (true, segment(marker.a, marker.b, self.radius * grow)),
            Kind::PullLine => (true, segment(marker.a, marker.b, self.radius * 0.4 * grow)),
        };
        (
            [
                Marker::Edge { is_cylinder, color, on_top: marker.selected || hover },
                Marker::EdgeFill { is_cylinder, color },
            ],
            local,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_mapfiles::edge::EdgeEntry;

    #[test]
    fn downward_vertical_and_sloped_cylinders_run_from_end_to_start() {
        let end = Vector3::new(2.0, 3.0, 1.0);
        for axis in [Vector3::UNIT_Y, -Vector3::UNIT_Y, Vector3::new(-1.0, 0.7, 1.5)] {
            let placement = segment(end + axis, end, 0.1);
            assert_eq!(placement.translation(), end);
            assert!(Vector3::UNIT_Y.transform(&placement).distance(end + axis) < 1e-5);
        }
    }

    #[test]
    fn pull_lines_and_degenerate_entries_have_distinct_markers() {
        let entry = EdgeEntry { r#type: EdgeType::Grapple, v1: Vector3::UNIT_X, ..Default::default() };
        let edge = Edge {
            edges: vec![
                entry,
                EdgeEntry { v3: entry.v1, ..entry },
                EdgeEntry { v3: Vector3::UNIT_Z, ..entry },
                EdgeEntry { r#type: EdgeType::Hang, v2: entry.v1, ..entry },
            ],
            ..Default::default()
        };
        let result = markers(&edge, Some(2));
        assert_eq!(
            result.iter().map(|m| m.kind).collect::<Vec<_>>(),
            [Kind::Point, Kind::Point, Kind::Pull, Kind::Point, Kind::Pull, Kind::PullLine, Kind::Point,]
        );
        let style = Style::from(&ViewportSettings::default());
        let (pair, matrix) = style.pieces(result[5], false);
        assert!(matches!(pair[0], Marker::Edge { is_cylinder: true, on_top: true, .. }));
        assert_eq!(matrix.translation(), Vector3::UNIT_Z);
        assert!((style.pieces(result[4], false).1.m11 - style.point * 1.4 * 0.6).abs() < 1e-5);
    }
}
