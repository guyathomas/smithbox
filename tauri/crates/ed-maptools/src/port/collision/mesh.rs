//! One input collision becomes one file in the target's Havok dialect. If both use
//! the same FromSoftware shape, preserve its BVH and body transform. Otherwise rebuild
//! the triangles in world space from compressed meshes or the older hkp storages.
use super::super::config::Surfaces;
use sb_collision::shapes;
use sb_contract::{AppError, Result};
use sb_havok::{HavokDocument, Record};
use sb_hkgeom::{builders::hkp, collision, shapes::CompressedMesh};
use sb_io::Vector3;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vector3>,
    pub materials: Vec<u32>,
}

impl Mesh {
    pub fn read(doc: &HavokDocument, include_legacy: bool) -> Result<Self> {
        let mut result = Self::default();
        let graph = &doc.objects;
        for body in collision::bodies(graph)? {
            let Some(id) = body.shape else { continue };
            result.append(graph, id, body.transform(), include_legacy)?;
        }
        Ok(result)
    }
    pub fn append(
        &mut self,
        graph: &sb_havok::ObjectGraph,
        id: sb_havok::ObjectId,
        transform: sb_io::Matrix4x4,
        include_legacy: bool,
    ) -> Result<()> {
        if include_legacy {
            if let Some(mesh) = hkp::read(graph, id)? {
                for storage in mesh.storages {
                    for tri in storage.triangles {
                        for index in tri {
                            let v = storage
                                .vertices
                                .get(index as usize)
                                .ok_or_else(|| AppError::invalid("Invalid collision triangle index."))?;
                            self.vertices.push(v.transform(&transform));
                        }
                        self.materials.push(storage.material);
                    }
                }
                return Ok(());
            }
        }
        if !shapes::is_decodable_mesh(graph, id) {
            if include_legacy {
                let mut triangles = vec![];
                collision::append_triangles(graph, id, &transform, &mut triangles)?;
                self.materials.resize(self.materials.len() + triangles.len() / 3, 0);
                self.vertices.extend(triangles);
            }
            return Ok(());
        }
        let mesh = CompressedMesh::read(graph, id)?;
        let materials = shapes::materials_by_key(graph, id, mesh.bits_per_key)?;
        let shift = 32u32.wrapping_sub(mesh.bits_per_key as u32);
        for tri in collision::compressed_triangles(&mesh)? {
            self.vertices.extend(tri.vertices.map(|v| v.transform(&transform)));
            self.materials.push(materials.get(&tri.key.wrapping_shr(shift)).copied().unwrap_or_default());
        }
        Ok(())
    }
    pub fn bounds(&self) -> Result<(Vector3, Vector3)> {
        let (mut low, mut high) = (Vector3::splat(f32::MAX), Vector3::splat(f32::MIN));
        if self.vertices.is_empty() {
            return Err(AppError::invalid("No collision triangles."));
        }
        for &v in &self.vertices {
            if ![v.x, v.y, v.z].iter().all(|n| n.is_finite()) {
                return Err(AppError::invalid("Non-finite collision bounds."));
            }
            low = low.min(v);
            high = high.max(v);
        }
        Ok((low, high))
    }

    pub fn build(&self, doc: &mut HavokDocument, name: &str) -> Result<()> {
        if !self.vertices.len().is_multiple_of(3)
            || self.materials.len() != self.vertices.len() / 3
            || self.vertices.len() > i32::MAX as usize
        {
            return Err(AppError::invalid("Invalid collision mesh dimensions."));
        }
        let triangles = (0..self.vertices.len() as i32).step_by(3).map(|i| [i, i + 1, i + 2]).collect::<Vec<_>>();
        let mesh = shapes::Mesh { vertices: &self.vertices, triangles: &triangles, materials: &self.materials };
        if !shapes::make_new_collision(&mut doc.objects, name, mesh, None)? {
            return Err(AppError::invalid("The collision builder refused this mesh."));
        }
        Ok(())
    }
}

pub struct Built {
    pub bytes: Vec<u8>,
    pub bounds: (Vector3, Vector3),
    pub copied: bool,
    pub rows: BTreeMap<u32, usize>,
    pub changed: BTreeMap<(u32, u32), usize>,
    pub triangles: usize,
}

/// Return None for a source that must be rebuilt in the destination registry.
fn copy(doc: &HavokDocument, to: &mut HavokDocument, number: &str, surfaces: &Surfaces) -> Result<bool> {
    let graph = &doc.objects;
    let bodies = collision::bodies(graph)?;
    let [from] = bodies.as_slice() else { return Ok(false) };
    let Some(id) = from.shape.filter(|&id| shapes::is_compressed_mesh(graph, id)) else {
        return Ok(false);
    };
    let Some(target) = shapes::template_body(&to.objects)? else {
        return Ok(false);
    };
    let Some(source) = from.at.record(graph) else { return Ok(false) };
    let id = hkp::copy_object(graph, id, &mut to.objects)?;
    if let Some(param) = to.objects.get(id).and_then(|s| s.pointer("pParam").ok().flatten()) {
        let data = to.objects.get_mut(param).ok_or_else(|| AppError::invalid("Missing collision parameter data."))?;
        for group in data.list_mut::<Record>("primitiveDataArray")? {
            let old = group.int::<u32>("materialNameData")?;
            group.set("materialNameData", surfaces.map(old).0)?;
        }
    }
    if !shapes::set_shape(&mut to.objects, target.at, id)? {
        return Ok(false);
    }
    let Some(body) = target.at.record_mut(&mut to.objects) else { return Ok(false) };
    body.set("position", source.vector4("position")?)?;
    body.set("orientation", source.quaternion("orientation")?)?;
    if let Some(name) = body.str("name")? {
        if let Some(prefix) = name
            .len()
            .checked_sub(number.len())
            .and_then(|i| name.get(..i))
            .filter(|prefix| name[prefix.len()..].bytes().all(|b| b.is_ascii_digit()))
        {
            body.set("name", format!("{prefix}{number}"))?;
        }
    }
    Ok(true)
}

fn checked(doc: HavokDocument, expected: &[u32]) -> Result<Vec<u8>> {
    let data = doc.write()?;
    let back = HavokDocument::read(&data, doc.profile, doc.compendium.as_ref())?;
    let mut materials = Mesh::read(&back, false)?.materials;
    materials.sort_unstable();
    if collision::bodies(&back.objects)?.len() != 1 || materials != expected {
        return Err(AppError::invalid(format!(
            "Target collision read back with {} of {} triangles or different materials.",
            materials.len(),
            expected.len()
        )));
    }
    Ok(data)
}

pub fn convert(
    source: &HavokDocument,
    template: &HavokDocument,
    number: &str,
    surfaces: &Surfaces,
    legacy: bool,
) -> Result<Built> {
    let mut mesh = Mesh::read(source, legacy)?;
    let bounds = mesh.bounds()?;
    let mut rows = BTreeMap::new();
    let mut changed = BTreeMap::new();
    for m in &mut mesh.materials {
        let (mapped, needs_row) = surfaces.map(*m);
        if needs_row {
            *rows.entry(*m % 100).or_default() += 1;
        }
        if mapped != *m {
            *changed.entry((*m % 100, mapped % 100)).or_default() += 1;
        }
        *m = mapped;
    }
    let mut expected = mesh.materials.clone();
    expected.sort_unstable();
    let preserved = if !legacy {
        let mut doc = template.clone();
        if copy(source, &mut doc, number, surfaces).unwrap_or(false) {
            checked(doc, &expected).ok()
        } else {
            None
        }
    } else {
        None
    };
    let copied = preserved.is_some();
    let bytes = if let Some(data) = preserved {
        data
    } else {
        let mut doc = template.clone();
        mesh.build(&mut doc, number)?;
        checked(doc, &expected)?
    };
    Ok(Built { bytes, bounds, copied, rows, changed, triangles: expected.len() })
}
