//! The convex previews use the very hull and box fitter the Havok builders
//! use. Corners belong to the model and follow its display rotation.
use super::create::{Geometry, Kind};
use sb_contract::Result;
use sb_hkgeom::hull::Hull;
use sb_io::Vector3;
use serde::Serialize;
use std::collections::HashSet;
use ts_rs::TS;

#[derive(Clone, Serialize, TS)]
#[serde(tag = "kind")]
pub enum ShapeHint {
    Flat,
    Box { exact: bool, dimensions: [f32; 3] },
    TooMany { vertices: usize },
    Hull { vertices: usize, faces: usize },
}

pub struct Convex {
    pub shape: Kind,
    pub hint: ShapeHint,
    pub triangles: Vec<[Vector3; 3]>,
}

impl Convex {
    pub fn new(geometry: &Geometry, kinds: &[Kind]) -> Result<Vec<Self>> {
        if kinds.iter().all(|k| *k == Kind::CompressedMesh) {
            return Ok(Vec::new());
        }
        let mut used = HashSet::new();
        let vertices = geometry
            .triangles
            .iter()
            .flatten()
            .filter(|&&i| used.insert(i))
            .map(|&i| geometry.vertices[i as usize])
            .collect::<Vec<_>>();
        let hull = Hull::build(&vertices)?;
        let mut previews = Vec::new();
        for &shape in kinds {
            if shape == Kind::CompressedMesh || previews.iter().any(|p: &Self| p.shape == shape) {
                continue;
            }
            let mut preview = Self { shape, hint: ShapeHint::Flat, triangles: Vec::new() };
            if let Some(source) = &hull {
                if shape == Kind::Box {
                    let cuboid = source.as_box();
                    let exact = cuboid.is_some();
                    if let Some(b) = if exact { cuboid } else { source.fit_box()? } {
                        preview.hint = ShapeHint::Box { exact, dimensions: b.half.map(|v| v * 2.0) };
                        preview.triangles = b.to_hull().triangles().collect()
                    }
                } else if source.vertices.len() > 255 {
                    preview.hint = ShapeHint::TooMany { vertices: source.vertices.len() }
                } else {
                    preview.hint = ShapeHint::Hull { vertices: source.vertices.len(), faces: source.faces.len() };
                    preview.triangles = source.triangles().collect();
                }
            }
            previews.push(preview)
        }
        Ok(previews)
    }
}
