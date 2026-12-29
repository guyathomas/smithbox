//! LOD-0 FLVER geometry for placing and dragging EDGE handles. Positions
//! use the same per-vertex node rules as mesh transforms. A broad phase
//! rejects runs of up to 512 faces before the double-sided triangle test.
use crate::{model_core::pose::bone_world_matrices, model_edits::mesh_transform::VertexPlacement};
use sb_assets::flver::flver2::Flver2;
use sb_contract::{ProjectType, Result, TaskContext};
use sb_io::Vector3;
use sb_viewport::{BoundingBox, Ray};

struct Chunk {
    bounds: BoundingBox,
    faces: Vec<[Vector3; 3]>,
}

#[derive(Default)]
pub(in crate::scene) struct Surface(Vec<Chunk>);

fn finite(p: Vector3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

impl Surface {
    pub fn build(cx: &TaskContext, flver: &Flver2) -> Result<Self> {
        let nodes = bone_world_matrices(&flver.nodes);
        let mut chunks = Vec::new();
        for mesh in &flver.meshes {
            cx.check()?;
            if mesh.vertices.is_empty() {
                continue;
            }
            let Some(set) = mesh.face_sets.iter().find(|f| f.flags == 0).or(mesh.face_sets.first()) else { continue };
            let placement = VertexPlacement::new(flver, mesh, ProjectType::SDT);
            let drawn: Vec<_> = mesh
                .vertices
                .iter()
                .map(|v| placement.node(v).and_then(|i| nodes.get(i)).map_or(v.position, |m| v.position.transform(m)))
                .collect();
            let indices = set.triangulate(drawn.len() < usize::from(u16::MAX), false);
            for batch in indices.as_chunks::<3>().0.chunks(512) {
                cx.check()?;
                let faces: Vec<_> = batch
                    .iter()
                    .filter_map(|&[a, b, c]| {
                        let face = [*drawn.get(a as usize)?, *drawn.get(b as usize)?, *drawn.get(c as usize)?];
                        face.into_iter().all(finite).then_some(face)
                    })
                    .collect();
                if let Some(bounds) = BoundingBox::from_points(faces.iter().flatten().copied()) {
                    chunks.push(Chunk { bounds, faces });
                }
            }
        }
        Ok(Self(chunks))
    }

    pub fn hit(&self, ray: Ray) -> Option<f32> {
        self.0
            .iter()
            .filter(|c| ray.hit_box(&c.bounds).is_some())
            .flat_map(|c| &c.faces)
            .filter_map(|&face| intersect(ray, face))
            .min_by(f32::total_cmp)
    }
}

fn intersect(ray: Ray, [a, b, c]: [Vector3; 3]) -> Option<f32> {
    let ab = b - a;
    let ac = c - a;
    let p = ray.direction.cross(ac);
    let det = ab.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1. / det;
    let s = ray.origin - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.).contains(&u) {
        return None;
    }
    let q = s.cross(ab);
    let v = ray.direction.dot(q) * inv;
    if !(v >= 0. && u + v <= 1.) {
        return None;
    }
    let t = ac.dot(q) * inv;
    (t > 1e-5 && t.is_finite()).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_double_sided_triangle_ignores_backwards_and_degenerate_faces() {
        let at = |z| [Vector3::new(0., 0., z), Vector3::new(1., 0., z), Vector3::new(0., 1., z)];
        let mut reverse = at(1.);
        reverse.swap(0, 2);
        let faces = vec![at(2.), at(-0.5), reverse, [Vector3::ZERO; 3]];
        let bounds = BoundingBox::from_points(faces.iter().flatten().copied()).unwrap();
        let surface = Surface(vec![Chunk { bounds, faces }]);
        let fire = |x| surface.hit(Ray::new(Vector3::new(x, 0.25, 0.), Vector3::UNIT_Z));
        assert_eq!(fire(0.25), Some(1.));
        assert_eq!(fire(0.9), None);
        assert_eq!(fire(-1.), None);
        assert_eq!(fire(f32::NAN), None);
    }
}
