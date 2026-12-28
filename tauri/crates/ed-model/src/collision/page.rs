//! A small view of the active brushes. No FLVER, Havok graphs, vertex
//! buffers or topology cross the command boundary.
use super::{
    brush::Mode,
    create::{BodyOption, SourceMesh},
    files::Layer,
    preview::ShapeHint,
    work::{Pick, Work},
    Display, Session,
};
use sb_contract::{DocId, Result};
use sb_io::Vector3;
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    id: DocId,
    version: u32,
    display: Display,
    layers: Vec<LayerPage>,
    changed: bool,
    selected: Option<Face>,
    meshes: Option<Vec<SourceMesh>>,
    preview: Option<Preview>,
}

#[derive(Serialize, TS)]
struct Preview {
    before: usize,
    triangles: usize,
    shapes: Vec<ShapeHint>,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct LayerPage {
    layer: Layer,
    name: String,
    path: Option<String>,
    dirty: bool,
    exists: bool,
    error: Option<String>,
    choices: Vec<BodyOption>,
    bodies: usize,
    triangles: usize,
    vertices: usize,
    moved: usize,
    painted: usize,
    counts: Vec<Surface>,
}
#[derive(Serialize, TS)]
struct Surface {
    material: u32,
    faces: usize,
    color: [u8; 3],
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
pub struct Face {
    pub pick: Pick,
    pub material: u32,
    pub original: u32,
    pub key: u32,
    pub center: [f32; 3],
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
pub struct Hover {
    pub position: [f32; 3],
    pub face: Face,
    pub vertices: usize,
    pub mode: Mode,
}

impl Face {
    pub fn of(work: &Work, pick: Pick) -> Option<Self> {
        let b = work.body(pick).ok()?;
        let [a, c, d] = b.triangle(pick.triangle)?;
        let Vector3 { x, y, z } = ((a + c + d) / 3.).transform(b.transform());
        Some(Self {
            pick,
            material: b.materials()[pick.triangle],
            original: b.original_materials()[pick.triangle],
            key: b.keys()[pick.triangle],
            center: [x, y, z],
        })
    }
}

impl Session {
    pub fn page(&self) -> Result<Page> {
        let mut layers = Vec::new();
        for layer in &self.work.layers {
            let slot = self.work.files.slot(layer.layer)?;
            let mut error = layer.error.clone();
            let choices = layer.choices(&self.work.files).unwrap_or_else(|e| {
                error = Some(e.to_string());
                Vec::new()
            });
            layers.push(LayerPage {
                layer: layer.layer,
                name: slot.name.clone(),
                path: slot.path.as_ref().map(ToString::to_string),
                dirty: slot.dirty(),
                exists: layer.source.is_some(),
                error,
                choices,
                bodies: layer.bodies.len(),
                triangles: layer.bodies.iter().map(|b| b.triangles().len()).sum(),
                vertices: layer.bodies.iter().map(|b| b.vertices().len()).sum(),
                moved: layer.moved(),
                painted: layer.bodies.iter().map(|b| b.repainted_count()).sum(),
                counts: layer
                    .counts()
                    .into_iter()
                    .map(|(material, faces)| Surface {
                        material,
                        faces,
                        color: sb_collision::brush::material_color(material),
                    })
                    .collect(),
            })
        }
        Ok(Page {
            id: self.id,
            version: self.version,
            display: self.display.clone(),
            layers,
            changed: self.work.changed(),
            selected: self.selected.and_then(|pick| Face::of(&self.work, pick)),
            meshes: self.source.as_ref().map(|s| s.list()),
            preview: self.geometry.as_ref().map(|g| Preview {
                before: g.before,
                triangles: g.triangles.len(),
                shapes: self.convex.iter().map(|c| c.hint.clone()).collect(),
            }),
        })
    }
}
