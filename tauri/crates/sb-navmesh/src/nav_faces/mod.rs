//! Single face insertion and removal for Havok and legacy NVM meshes. The change maps old face and edge
//! indices into the new files so callers can remap NVA node banks, connectors and NVC links atomically.

mod cache;
mod havok;
mod legacy;

pub use havok::{add, face_vertices, remove};
pub use legacy::{add_nvm, remove_nvm};

use sb_io::Vector3;

use crate::nav_model::{EditError, EditResult};
use crate::nav_rules::{clearance::ClearanceResult, user_edges::EdgeEdit};

pub const MIN_AREA: f32 = 1e-3;

const BAD_FILE: EditError = EditError::Refused("MAP_Navigation_Face_Error_File");
const BAD_FACE: EditError = EditError::Refused("MAP_Navigation_Face_Error_Face");
const BAD_VERTEX: EditError = EditError::Refused("MAP_Navigation_Face_Error_Vertex");
const DEGENERATE: EditError = EditError::Refused("MAP_Navigation_Face_Error_Degenerate");
const LAST_FACE: EditError = EditError::Refused("MAP_Navigation_Face_Error_Last");
const EDGE_TAKEN: EditError = EditError::Refused("MAP_Navigation_Face_Error_Edge_Taken");
const BAD_CACHE: EditError = EditError::Refused("MAP_Navigation_Face_Error_Cache");

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Corner {
    Existing(usize),
    New(Vector3),
}

#[derive(Debug, Clone, Default)]
pub struct Change {
    pub face: usize,
    pub joined: usize,
    pub new_vertices: usize,
    pub data_from: Option<usize>,
    pub graph_rebuilt: bool,
    pub clearance: ClearanceResult,
    /// First ordinary edge of the inserted face.
    pub first_edge: Option<usize>,
    pub vertices_removed: usize,
    pub opened: usize,
    removed_face: bool,
    removed_edges: Option<std::ops::Range<i32>>,
    links: Vec<EdgeEdit>,
}

impl Change {
    pub fn links_removed(&self) -> usize {
        self.links.len()
    }

    pub fn edge_map(&self, mut index: i32) -> i32 {
        if let Some(first) = self.first_edge {
            return if index >= first as i32 { index.wrapping_add(3) } else { index };
        }
        if let Some(range) = &self.removed_edges {
            for link in &self.links {
                index = link.edge_map(index)
            }
            if index < 0 || range.contains(&index) {
                return -1;
            }
            if index >= range.end {
                index -= range.end - range.start
            }
        }
        index
    }

    pub fn face_map(&self, index: i32) -> i32 {
        if !self.removed_face || index < self.face as i32 {
            index
        } else if index == self.face as i32 {
            -1
        } else {
            index - 1
        }
    }
}

/// Projected winding in the X/Z plane. Use double precision for widely offset meshes.
pub fn winding_sum([a, b, c]: [Vector3; 3]) -> f64 {
    let cross = |p: Vector3, q: Vector3| p.x as f64 * q.z as f64 - q.x as f64 * p.z as f64;
    cross(a, b) + cross(b, c) + cross(c, a)
}

fn points(corners: &[Corner; 3], vertex: impl Fn(usize) -> Option<Vector3>) -> EditResult<[Vector3; 3]> {
    let mut points = [Vector3::ZERO; 3];
    for (i, &corner) in corners.iter().enumerate() {
        let point = match corner {
            Corner::Existing(v) => vertex(v).ok_or(BAD_VERTEX)?,
            Corner::New(p) => p,
        };
        if !point.x.is_finite() || !point.y.is_finite() || !point.z.is_finite() {
            return Err(BAD_VERTEX);
        }
        if points[..i].iter().any(|p| p.distance_squared(point) < 1e-8) {
            return Err(DEGENERATE);
        }
        points[i] = point;
    }
    Ok(points)
}
