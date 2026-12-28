//! Triangles stay in the space of their new HKX, including when several selected
//! parts contribute meshes. The anchor keeps its placement and bakes its scale.
use super::{models::Sources, stale};
use crate::point_shape::Snapshot;
use sb_collision::{shapes::Mesh, simplify, weld::WeldedMesh};
use sb_contract::{AppError, Result};
use sb_hkgeom::builders::{materials, primitives};
use sb_io::{Matrix4x4, Vector3};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum CreationShape {
    Square { width: f32, length: f32 },
    Triangle { size: f32 },
    Circle { radius: f32, segments: u32 },
    SemiCircle { radius: f32, segments: u32 },
    SelectedFlver { source: u32, included: Vec<Vec<usize>>, simplify: Option<Reduce> },
    UserDefined { version: u32 },
}

#[derive(Serialize, Deserialize, TS)]
pub struct Reduce {
    target: f32,
    error: f32,
    locked: bool,
}

pub struct Geometry {
    pub vertices: Vec<Vector3>,
    pub triangles: Vec<[i32; 3]>,
    pub materials: Vec<u32>,
    pub before: usize,
}

fn positive(size: f32) -> Result<f32> {
    if !size.is_finite() || size < 0.01 {
        return Err(AppError::invalid("Shape dimensions must be at least 0.01 m"));
    }
    Ok(size)
}

fn count(n: u32) -> Result<u32> {
    // A task must bound memory before reserving several arrays for an IPC fan.
    (n <= 1_000_000).then_some(n).ok_or_else(|| AppError::invalid("Too many circle segments"))
}

impl Geometry {
    pub fn mesh(&self) -> Mesh<'_> {
        Mesh { vertices: &self.vertices, triangles: &self.triangles, materials: &self.materials }
    }
    pub fn corners(&self) -> Vec<Vector3> {
        self.triangles.iter().flat_map(|face| face.map(|i| self.vertices[i as usize])).collect()
    }

    fn uniform((vertices, triangles): primitives::Triangles, material: u32) -> Self {
        let before = triangles.len();
        Self { vertices, triangles, materials: vec![material; before], before }
    }

    fn selected(
        sources: &Sources,
        included: &[Vec<usize>],
        reduce: Option<&Reduce>,
        default_material: u32,
    ) -> Result<Self> {
        if included.len() != sources.parts.len() {
            return Err(stale());
        }
        let (anchor, first) = sources.anchor()?;
        let scale = first.scale;
        let reciprocal = |v: f32| if v.abs() > 1e-6 { 1.0 / v } else { 1.0 };
        let unscaled =
            Matrix4x4::from_scale(Vector3::new(reciprocal(scale.x), reciprocal(scale.y), reciprocal(scale.z)))
                * first.world;
        let inverse = unscaled.invert().ok_or_else(|| AppError::invalid("The anchor has a singular transform"))?;
        let mut mesh = WeldedMesh::default();
        for (index, (part, selected)) in sources.parts.iter().zip(included).enumerate() {
            let transform = if index == anchor { Matrix4x4::from_scale(scale) } else { part.world * inverse };
            let mut use_mesh = vec![false; part.meshes.len()];
            for &i in selected {
                let flag = use_mesh.get_mut(i).ok_or_else(stale)?;
                if *flag {
                    return Err(AppError::invalid("Repeated FLVER mesh index"));
                }
                *flag = true;
            }
            for (entry, active) in part.meshes.iter().zip(use_mesh) {
                if active {
                    mesh.add(
                        &entry.corners,
                        Some(&transform),
                        materials::parse(&entry.material).unwrap_or(default_material),
                    )
                }
            }
        }
        let before = mesh.triangles.len();
        if before == 0 || mesh.vertices.iter().any(|&v| !super::super::finite(v)) {
            return Err(AppError::invalid("No valid triangles in the selected models"));
        }
        if let Some(reduce) = reduce {
            if !(1.0..=100.0).contains(&reduce.target) || !reduce.error.is_finite() || reduce.error < 0.001 {
                return Err(AppError::invalid("Invalid simplification target or error"));
            }
            let settings = simplify::Settings {
                target_ratio: reduce.target / 100.0,
                max_error: reduce.error,
                lock_borders: reduce.locked,
            };
            let result = simplify::simplify(&mesh.vertices, &mesh.triangles, &mesh.materials, &settings)?;
            return Ok(Self {
                vertices: result.vertices,
                triangles: result.triangles,
                materials: result.materials,
                before,
            });
        }
        Ok(Self { vertices: mesh.vertices, triangles: mesh.triangles, materials: mesh.materials, before })
    }

    pub fn new(
        shape: &CreationShape,
        material: u32,
        up: bool,
        sources: Option<&Sources>,
        points: Option<&Snapshot>,
        world: &Matrix4x4,
    ) -> Result<Self> {
        let mut mesh = match *shape {
            CreationShape::Square { width, length } => {
                Self::uniform(primitives::square(positive(width)?, positive(length)?)?, material)
            }
            CreationShape::Triangle { size } => Self::uniform(primitives::triangle(positive(size)?)?, material),
            CreationShape::Circle { radius, segments } => {
                Self::uniform(primitives::circle(positive(radius)?, count(segments)?)?, material)
            }
            CreationShape::SemiCircle { radius, segments } => {
                Self::uniform(primitives::semi_circle(positive(radius)?, count(segments)?)?, material)
            }
            CreationShape::UserDefined { version } => {
                let points = points.filter(|p| p.version == version).ok_or_else(stale)?;
                let mut mesh = Self::uniform(points.geometry()?, material);
                let local =
                    world.invert().ok_or_else(|| AppError::invalid("The target part has a singular transform"))?;
                for v in &mut mesh.vertices {
                    *v = v.transform(&local);
                }
                mesh
            }
            CreationShape::SelectedFlver { source, ref included, ref simplify } => {
                let selected = sources.filter(|s| s.token == source).ok_or_else(stale)?;
                Self::selected(selected, included, simplify.as_ref(), material)?
            }
        };
        // Line, box and polygon windings were already chosen by the point editor.
        if up && !matches!(shape, CreationShape::UserDefined { .. }) {
            primitives::flip_winding(&mut mesh.triangles);
        }
        if mesh.triangles.is_empty()
            || mesh.triangles.len() != mesh.materials.len()
            || mesh.vertices.iter().any(|&p| !super::super::finite(p) || !super::super::finite(p.transform(world)))
            || mesh.triangles.iter().flatten().any(|&i| i as usize >= mesh.vertices.len())
        {
            return Err(AppError::invalid("Invalid collision geometry"));
        }
        Ok(mesh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_and_facing() {
        for (shape, faces) in [
            (CreationShape::Square { width: 1., length: 5. }, 2),
            (CreationShape::Triangle { size: 1. }, 1),
            (CreationShape::Circle { radius: 3., segments: 11 }, 11),
            (CreationShape::SemiCircle { radius: 3., segments: 8 }, 8),
        ] {
            let build = |up| Geometry::new(&shape, 7, up, None, None, &Matrix4x4::IDENTITY).unwrap();
            let up = build(true);
            let down = build(false);
            assert_eq!(up.triangles.len(), faces);
            assert_eq!(up.materials, vec![7; faces]);
            for (a, b) in up.triangles.iter().zip(down.triangles.iter()) {
                let normal = |face: &[i32; 3]| {
                    let [a, b, c] = face.map(|v| up.vertices[v as usize]);
                    (b - a).cross(c - a).y
                };
                assert!(normal(a) * normal(b) < 0.);
            }
        }
        for bad in [
            CreationShape::Triangle { size: f32::NAN },
            CreationShape::Square { width: 1., length: 0. },
            CreationShape::Circle { radius: 1., segments: u32::MAX },
        ] {
            assert!(Geometry::new(&bad, 1, true, None, None, &Matrix4x4::IDENTITY).is_err())
        }
    }
}
