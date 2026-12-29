//! Pending brushes are a private copy per view. Commit and material remap
//! rebuild every edited body before publishing one model history entry.
use super::{
    create::BodyOption,
    files::{stale, Files, Layer, Slot},
};
use sb_collision::{mesh::CollisionBody, shapes};
use sb_contract::{AppError, Result, TaskContext};
use sb_havok::HavokDocument;
use sb_hkgeom::{builders::hkp, collision::bodies};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Pick {
    pub layer: Layer,
    pub body: usize,
    pub triangle: usize,
}

#[derive(Clone)]
pub struct LayerData {
    pub layer: Layer,
    pub source: Option<Arc<HavokDocument>>,
    pub bodies: Vec<Arc<CollisionBody>>,
    pub error: Option<String>,
}

impl LayerData {
    fn new(slot: &Slot) -> Self {
        let source = slot.document();
        let mut error = slot.error.clone();
        let mut decoded = Vec::new();
        if let Some(doc) = &source {
            let decode = || -> Result<Vec<Arc<CollisionBody>>> {
                let mut result = Vec::new();
                for body in bodies(&doc.objects)? {
                    if let Some(mesh) = CollisionBody::decode(&doc.objects, &body)? {
                        result.push(Arc::new(mesh))
                    }
                }
                Ok(result)
            };
            match decode() {
                Ok(parts) => decoded = parts,
                Err(e) => error = Some(e.to_string()),
            }
        }
        Self { layer: slot.layer, source, bodies: decoded, error }
    }

    fn matches(&self, slot: &Slot) -> bool {
        self.layer == slot.layer
            && match (&self.source, slot.document()) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, &b),
                (None, None) => self.error == slot.error,
                _ => false,
            }
    }
    pub fn changed(&self) -> bool {
        self.bodies.iter().any(|b| b.is_edited())
    }

    pub fn choices(&self, files: &Files) -> Result<Vec<BodyOption>> {
        if let Some(doc) = &self.source {
            bodies(&doc.objects)?.iter().map(|b| BodyOption::of(&doc.objects, b)).collect()
        } else if self.error.is_none() && files.slot(self.layer)?.path.is_some() {
            let Some(other) = files.slot(self.layer.other())?.original() else { return Ok(Vec::new()) };
            let Some(body) = shapes::replaceable_body(&other.objects)? else { return Ok(Vec::new()) };
            Ok(vec![BodyOption::of(&other.objects, &body)?])
        } else {
            Ok(Vec::new())
        }
    }

    pub fn counts(&self) -> BTreeMap<u32, usize> {
        let mut materials = BTreeMap::new();
        for body in &self.bodies {
            for (&material, &count) in body.material_counts() {
                *materials.entry(material).or_default() += count
            }
        }
        materials
    }

    pub fn moved(&self) -> usize {
        self.bodies
            .iter()
            .filter(|b| b.is_geometry_edited())
            .map(|b| b.vertices().iter().zip(b.original_vertices()).filter(|(a, b)| a != b).count())
            .sum()
    }

    fn rebuild(&self, cx: &TaskContext, name: &str) -> Result<HavokDocument> {
        let mut doc = self.source.as_deref().ok_or_else(stale)?.clone();
        let graph = &mut doc.objects;
        let failed = || AppError::refused(format!("Could not rebuild the collision mesh in {name}"));
        for body in self.bodies.iter().filter(|b| b.is_edited()) {
            cx.check()?;
            let input = body.build_input();
            if input.triangles.is_empty() {
                return Err(AppError::refused(format!("No triangles left in {name}")));
            }
            if input.vertices.iter().any(|p| !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite()) {
                return Err(failed());
            }
            let shape =
                bodies(graph)?.into_iter().find(|b| b.at == body.body()).and_then(|b| b.shape).ok_or_else(stale)?;
            let built = if body.repainted_count() == 0 && hkp::is_supported(graph, shape) {
                shapes::move_hkp_vertices(graph, shape, &input.vertices, &input.triangles, &input.keys)?
            } else {
                shapes::build_mesh(graph, shape, input.mesh())?
            }
            .ok_or_else(failed)?;
            if built.keys.len() != input.triangles.len()
                || built.keys.iter().all(Option::is_none)
                || !shapes::set_shape(graph, body.body(), built.shape)?
            {
                return Err(failed());
            }
        }
        Ok(doc)
    }
}

#[derive(Clone)]
pub struct Work {
    pub files: Arc<Files>,
    pub layers: Vec<LayerData>,
}

impl Work {
    pub fn load(files: Arc<Files>, previous: Option<&Self>) -> Self {
        let layers = files
            .slots
            .iter()
            .map(|slot| {
                previous
                    .and_then(|w| w.layers.iter().find(|d| d.matches(slot)))
                    .cloned()
                    .unwrap_or_else(|| LayerData::new(slot))
            })
            .collect();
        Self { files, layers }
    }
    pub fn matches(&self, files: &Arc<Files>) -> bool {
        Arc::ptr_eq(&self.files, files) && self.layers.iter().zip(&files.slots).all(|(d, s)| d.matches(s))
    }
    pub fn layer(&self, layer: Layer) -> Result<&LayerData> {
        self.layers.iter().find(|d| d.layer == layer).ok_or_else(stale)
    }
    pub fn layer_mut(&mut self, layer: Layer) -> Result<&mut LayerData> {
        self.layers.iter_mut().find(|d| d.layer == layer).ok_or_else(stale)
    }
    pub fn body(&self, pick: Pick) -> Result<&CollisionBody> {
        self.layer(pick.layer)?
            .bodies
            .get(pick.body)
            .filter(|b| pick.triangle < b.triangles().len())
            .map(Arc::as_ref)
            .ok_or_else(stale)
    }
    pub fn assign(&mut self, pick: Pick, material: u32) -> Result<bool> {
        self.body(pick)?;
        let body = &mut self.layer_mut(pick.layer)?.bodies[pick.body];
        Ok(Arc::make_mut(body).set_material(pick.triangle, material))
    }
    pub fn changed(&self) -> bool {
        self.layers.iter().any(LayerData::changed)
    }
    pub fn discard(&mut self) {
        for layer in &mut self.layers {
            for body in layer.bodies.iter_mut().filter(|b| b.is_edited()) {
                Arc::make_mut(body).reset()
            }
        }
    }
    pub fn remap(&mut self, from: u32, to: u32, layers: &[Layer]) -> Result<usize> {
        if self.changed() {
            return Err(AppError::refused("Commit or discard pending brushes before replacing a material"));
        }
        if layers.is_empty() || layers.len() > 2 || layers.len() == 2 && layers[0] == layers[1] || from == to {
            return Err(AppError::invalid("Choose layers and two different collision materials"));
        }
        for &layer in layers {
            self.layer(layer)?;
        }
        let mut changed = 0;
        for &layer in layers {
            for body in &mut self.layer_mut(layer)?.bodies {
                if !body.material_counts().contains_key(&from) {
                    continue;
                }
                let body = Arc::make_mut(body);
                for t in 0..body.triangles().len() {
                    if body.materials()[t] == from && body.set_material(t, to) {
                        changed += 1
                    }
                }
            }
        }
        if changed == 0 {
            return Err(AppError::refused("No faces use this material in the selected layers"));
        }
        Ok(changed)
    }
    pub fn commit(&self, cx: &TaskContext) -> Result<Arc<Files>> {
        if !self.changed() {
            return Err(AppError::refused("No pending collision edits"));
        }
        let mut files = self.files.as_ref().clone();
        for layer in self.layers.iter().filter(|l| l.changed()) {
            let name = &self.files.slot(layer.layer)?.name;
            files.set(layer.layer, layer.rebuild(cx, name)?)?
        }
        Ok(Arc::new(files))
    }
}
