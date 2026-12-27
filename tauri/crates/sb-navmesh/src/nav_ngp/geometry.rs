//! The faces of an NGP's meshes, moving their vertices, and choosing faces by where they are.

use sb_io::{Matrix4x4, Vector3};
use sb_nav::ngp::{Face, Mesh};

use super::flags::TYPE_MASK;
use super::NgpMap;
use crate::nav_model::max;
use crate::nav_model::overlay::pick_triangle;
use crate::nav_rules::moving::{MovingVertices, VertexHit};

pub fn vertices_of(face: &Face) -> [i16; 3] {
    [face.v1, face.v2, face.v3]
}

/// The corners of a face, among a mesh's vertices or other places for them. `None` if one isn't there.
pub fn corners(face: &Face, vertices: &[Vector3]) -> Option<[Vector3; 3]> {
    let [a, b, c] = vertices_of(face).map(|v| vertices.get(usize::try_from(v).ok()?).copied());
    Some([a?, b?, c?])
}

/// How steep a triangle is, in degrees. `None` if it has no area.
pub fn slope([a, b, c]: [Vector3; 3]) -> Option<f32> {
    let normal = (b - a).cross(c - a);
    let length = normal.length();
    let degrees = || (normal.y.abs() / length).clamp(0.0, 1.0).acos() * 180.0 / std::f32::consts::PI;
    (length >= 1e-6 || length.is_nan()).then(degrees)
}

/// A box that is somewhere in the world, such as the bounds of an object's model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedBox {
    pub world: Matrix4x4,
    pub min: Vector3,
    pub max: Vector3,
}

/// The faces with their centre in one of some boxes, or no farther from it than a margin in metres: the mesh and the face.
pub fn faces_in_boxes(map: &NgpMap, boxes: &[PlacedBox], margin: f32) -> Vec<(usize, usize)> {
    let placed: Vec<_> = (boxes.iter())
        .filter_map(|placed| {
            let inverse = placed.world.invert()?;
            // In the box's own space the margin is smaller by its size
            let [x, y, z, _] = placed.world.rows().map(|row| margin / max(row.xyz().length(), 1e-6));
            let margin = Vector3::new(x, y, z);
            Some((inverse, placed.min - margin, placed.max + margin))
        })
        .collect();
    let is_in = |centre: Vector3| {
        placed.iter().any(|(inverse, low, high)| {
            let at = centre.transform(inverse);
            at.x >= low.x && at.x <= high.x && at.y >= low.y && at.y <= high.y && at.z >= low.z && at.z <= high.z
        })
    };
    choose(map, &|_| true, |_, _, [a, b, c]| is_in(map.place((a + b + c) / 3.0)))
}

/// The faces of a type in the shown meshes that are at least so steep, in degrees.
pub fn steep_faces(map: &NgpMap, min_slope: f32, kind: u32, is_shown: &dyn Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let is_steep = |mesh: &Mesh, f: usize, corners| {
        mesh.face_flags.get(f).is_some_and(|flags| flags & TYPE_MASK == kind)
            && slope(corners).unwrap_or(-1.0) >= min_slope
    };
    choose(map, is_shown, is_steep)
}

fn choose(
    map: &NgpMap,
    is_shown: &dyn Fn(usize) -> bool,
    is_chosen: impl Fn(&Mesh, usize, [Vector3; 3]) -> bool,
) -> Vec<(usize, usize)> {
    let mut chosen = Vec::new();
    for (m, mesh) in map.shown(is_shown) {
        let faces = mesh.faces.iter().enumerate();
        let faces = faces.filter(|&(f, face)| corners(face, &mesh.vertices).is_some_and(|at| is_chosen(mesh, f, at)));
        chosen.extend(faces.map(|(f, _)| (m, f)));
    }
    chosen
}

/// The vertices of a mesh while they are being moved.
#[derive(Debug, Clone)]
pub struct NgpVertexFile {
    pub mesh: usize,
    faces: Vec<Face>,
    pub vertices: MovingVertices,
}

impl NgpVertexFile {
    /// `None` for a mesh that isn't there.
    pub fn new(map: &NgpMap, mesh: usize) -> Option<Self> {
        let Mesh { vertices, faces, .. } = map.ngp.meshes.get(mesh)?;
        Some(Self { mesh, faces: faces.clone(), vertices: MovingVertices::new(vertices.clone(), &map.world) })
    }

    /// The first face on a ray in the world.
    pub fn ray_cast(&self, origin: Vector3, direction: Vector3) -> Option<VertexHit> {
        let (world, inverse) = self.vertices.placement();
        let faces = self.faces.iter().map(|face| corners(face, self.vertices.now()));
        let hit = pick_triangle(faces, world, inverse, origin, direction)?;
        Some(VertexHit { face: hit.face, distance: hit.distance, point: hit.point })
    }

    /// The corner of a face that is nearest to a point in the world.
    pub fn nearest_corner(&self, face: usize, point: Vector3) -> Option<usize> {
        let corners = vertices_of(self.faces.get(face)?).into_iter().map(usize::try_from);
        self.vertices.nearest(corners.flatten().filter(|&v| v < self.vertices.now().len()), point)
    }
}
