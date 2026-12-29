//! DS2 and DS2 Scholar. Mesh coordinates share one map placement and their order is the MSB navmesh part order.

pub mod flags;
mod model;
pub mod overlay;
mod rebuild;
pub mod strips;
mod validate;
pub use validate::{unused_shared_edges, validate, UnusedBoundary};

pub use model::*;
pub(crate) use rebuild::apply as rebuild_owned;
pub use rebuild::{build_edges, build_tree, rebuild, rebuild_mesh};

use sb_containers::{dcx, ReadOptions};
use sb_io::{Error, Matrix4x4, Result, SoulsFile, Vector3};
use sb_nav::ngp::{Edge, Face, Mesh, NgpVersion};
use sb_nav::Ngp;

use crate::nav_rules::vertex::VertexEdit;

pub const GATE_TOLERANCE: f32 = 0.05;
pub const LADDER_MIN_SLOPE: f32 = 80.;
pub const DROP_MIN_SLOPE: f32 = 20.;

pub fn profile(game: &str) -> Option<NgpVersion> {
    match game {
        "DS2" => Some(NgpVersion::Vanilla),
        "DS2S" => Some(NgpVersion::Scholar),
        _ => None,
    }
}

pub fn ngp_path(map_id: &str) -> String {
    format!("/map/{map_id}/{map_id}.ngp")
}
pub fn msb_path(map_id: &str) -> String {
    format!("/map/{map_id}/{map_id}.msb")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub model: String,
    pub object: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NgpMap {
    pub map_id: String,
    pub profile: NgpVersion,
    pub ngp: Ngp,
    pub parts: Vec<Part>,
    pub world: Matrix4x4,
}

impl NgpMap {
    pub fn label(&self, mesh: usize) -> String {
        self.parts.get(mesh).map_or_else(|| format!("#{mesh}"), |p| p.name.clone())
    }

    pub fn vertex_edit(&self, mesh: usize) -> Option<VertexEdit> {
        let mesh = self.ngp.meshes.get(mesh)?;
        let triangles = mesh.faces.iter().map(|f| indices(f).map(|i| i as usize));
        VertexEdit::triangles(&mesh.vertices, triangles, self.world).ok()
    }
}

pub fn read(
    map_id: &str,
    profile: NgpVersion,
    options: &ReadOptions,
    read: impl Fn(&str) -> Result<Option<Vec<u8>>>,
    parts: impl FnOnce(&[u8]) -> Result<(Vec<Part>, Vector3)>,
) -> Result<Option<NgpMap>> {
    let Some(bytes) = read(&ngp_path(map_id))? else { return Ok(None) };
    let ngp = Ngp::from_bytes(&dcx::unwrap_dcx(&bytes, options)?.0)?;
    let (parts, offset) = if let Some(msb) = read(&msb_path(map_id))? {
        parts(&dcx::unwrap_dcx(&msb, options)?.0)?
    } else {
        (Vec::new(), Vector3::ZERO)
    };
    Ok(Some(NgpMap { map_id: map_id.to_owned(), profile, ngp, parts, world: Matrix4x4::from_translation(offset) }))
}

pub fn with_flags(ngp: &Ngp, changes: impl IntoIterator<Item = ((usize, usize), u32)>) -> Ngp {
    let mut copy = ngp.clone();
    for ((mesh, face), flags) in changes {
        if let Some(target) = copy.meshes.get_mut(mesh).and_then(|m| m.face_flags.get_mut(face)) {
            *target = flags
        }
    }
    copy
}

pub fn with_vertices<'a>(ngp: &Ngp, changes: impl IntoIterator<Item = (usize, &'a [Vector3])>) -> Result<Ngp> {
    let mut copy = ngp.clone();
    let mut changed = Vec::new();
    for (i, positions) in changes {
        let mesh = copy.meshes.get_mut(i).ok_or_else(|| Error::invalid_data("Mesh outside NGP"))?;
        if positions.len() != mesh.vertices.len() {
            return Err(Error::invalid_data("NGP vertex count changed since editing began"));
        }
        for (v, &p) in mesh.vertices.iter_mut().zip(positions) {
            if !finite(p) {
                return Err(Error::invalid_data("Non-finite NGP vertex"));
            }
            *v = p;
        }
        changed.push(i);
    }
    rebuild::apply(copy, &changed, true)
}

fn finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}
pub fn indices(f: &Face) -> [i16; 3] {
    [f.v1, f.v2, f.v3]
}
pub fn half_edges(f: &Face) -> [u16; 3] {
    [f.half_edge1, f.half_edge2, f.half_edge3]
}
pub fn edge_of(half_edge: u16) -> usize {
    (half_edge >> 1) as usize
}
pub fn side_of(half_edge: u16) -> usize {
    (half_edge & 1) as usize
}
pub fn corners(mesh: &Mesh, face: usize) -> Option<[Vector3; 3]> {
    triangle(mesh.faces.get(face)?, &mesh.vertices)
}
fn triangle(f: &Face, vertices: &[Vector3]) -> Option<[Vector3; 3]> {
    let [a, b, c] = indices(f).map(|i| vertices.get(i as usize).copied());
    Some([a?, b?, c?])
}
fn ends(mesh: &Mesh, edge: &Edge) -> Option<[Vector3; 2]> {
    Some([*mesh.vertices.get(edge.vertex_a as usize)?, *mesh.vertices.get(edge.vertex_b as usize)?])
}
pub fn slope(mesh: &Mesh, face: usize) -> f32 {
    let Some([a, b, c]) = corners(mesh, face) else { return -1. };
    let normal = (b - a).cross(c - a);
    let length = normal.length();
    if length < 1e-6 {
        -1.
    } else {
        (normal.y.abs() / length).clamp(0., 1.).acos() * 180. / std::f32::consts::PI
    }
}

pub fn faces_in_boxes(
    map: &NgpMap,
    boxes: impl IntoIterator<Item = (Matrix4x4, Vector3, Vector3)>,
    margin: f32,
) -> Vec<(usize, usize)> {
    let placed: Vec<_> = boxes
        .into_iter()
        .filter_map(|(world, min, max)| {
            let inverse = world.invert()?;
            let [x, y, z, _] = world.rows().map(|v| margin / v.xyz().length().max(1e-6));
            let m = Vector3::new(x, y, z);
            Some((inverse, min - m, max + m))
        })
        .collect();
    let mut result = Vec::new();
    if placed.is_empty() {
        return result;
    }
    for (m, mesh) in map.ngp.meshes.iter().enumerate() {
        for f in 0..mesh.faces.len() {
            let Some([a, b, c]) = corners(mesh, f) else { continue };
            let centre = ((a + b + c) / 3.).transform(&map.world);
            if placed.iter().any(|(inverse, lo, hi)| {
                let p = centre.transform(inverse);
                p.x >= lo.x && p.y >= lo.y && p.z >= lo.z && p.x <= hi.x && p.y <= hi.y && p.z <= hi.z
            }) {
                result.push((m, f))
            }
        }
    }
    result
}

pub fn steep_faces(map: &NgpMap, min_slope: f32, of_type: u32, include: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let mut result = Vec::new();
    for (m, mesh) in map.ngp.meshes.iter().enumerate().filter(|(m, _)| include(*m)) {
        for (f, &flags) in mesh.face_flags.iter().enumerate().take(mesh.faces.len()) {
            if flags & flags::TYPE == of_type && corners(mesh, f).is_some() && slope(mesh, f) >= min_slope {
                result.push((m, f))
            }
        }
    }
    result
}
