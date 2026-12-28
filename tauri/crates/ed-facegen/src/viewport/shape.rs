//! Keep the original packed vertex bytes of the private face meshes. Each
//! update starts from these, never from the result of the previous slider.
use std::collections::HashMap;
use std::sync::Arc;

use ed_preview::composition::{FaceGenFiles, BUNDLE_HEAD};
use sb_containers::ReadOptions;
use sb_facegen::Egm;
use sb_io::Vector3;
use sb_project::{project_model::ProjectModel, vfs::VfsPath};
use sb_render::{
    flver_geometry::{from_flver0, from_flver2, GeometryOptions},
    flver_model::{ModelData, ModelResource},
    gpu_core::GeometrySlot,
    scene_pipeline::RenderProfile,
};

use super::{mapping, seam};

pub struct Part<'a> {
    pub name: &'a str,
    pub path: Option<VfsPath>,
    pub model: &'a ModelResource,
}

pub struct Shape(Vec<Mesh>);
struct Mesh {
    egm: Arc<Egm>,
    indices: Vec<i16>,
    snaps: HashMap<usize, Vector3>,
    stride: usize,
    bytes: Vec<u8>,
    slot: Arc<GeometrySlot>,
}

impl Shape {
    pub fn new(
        project: &ProjectModel,
        files: &FaceGenFiles,
        options: &ReadOptions,
        parts: &[Part<'_>],
        warnings: &mut Vec<String>,
    ) -> Self {
        let geometry = GeometryOptions {
            has_speed_tree_vertices: RenderProfile::of(project.descriptor.project_type).has_speed_tree_vertices,
            all_face_sets: false,
        };
        let body =
            parts.iter().find(|p| p.name.to_ascii_lowercase().starts_with("fc_")).and_then(|p| p.model.data.as_ref());
        let mut surface = None;
        let mut meshes = Vec::new();
        for part in parts {
            let name = part.name.to_ascii_lowercase();
            if !name.starts_with("fg_a_") && name != BUNDLE_HEAD {
                continue;
            }
            let Some(data) = part.model.data.as_ref() else { continue };
            let entries = match mapping::read(project, files, options, &name, part.path.as_ref(), data) {
                Ok(entries) if entries.is_empty() => continue,
                Ok(entries) => entries,
                Err(error) => {
                    warnings.push(format!("{} – {error}", part.name));
                    continue;
                }
            };
            let needs: Vec<_> = part.model.materials.iter().map(|m| m.material().needs.clone()).collect();
            let packed = match data {
                ModelData::Flver0(model) => from_flver0(model, &needs),
                ModelData::Flver2(model) => from_flver2(model, &needs, geometry),
            };
            let packed = match packed {
                Ok(g) => g,
                Err(error) => {
                    warnings.push(format!("{} – {error}", part.name));
                    continue;
                }
            };
            let source = entries.into_iter().zip(packed.meshes).zip(&part.model.meshes);
            for (index, ((mapping, mesh), gpu)) in source.enumerate() {
                let Some(egm) = mapping.egm else { continue };
                if mesh.format != gpu.format || mesh.vertices.len() as u64 != gpu.geometry.vertex_size() {
                    continue;
                }
                let snaps = match data {
                    ModelData::Flver2(model) if name.starts_with("fg_a_01") => {
                        let triangles = surface.get_or_insert_with(|| body.map(seam::body).unwrap_or_default());
                        seam::snaps(&model.meshes[index], triangles)
                    }
                    _ => HashMap::new(),
                };
                meshes.push(Mesh {
                    egm,
                    indices: mapping.indices,
                    snaps,
                    stride: mesh.format.size(),
                    bytes: mesh.vertices,
                    slot: gpu.geometry.clone(),
                });
            }
        }
        Self(meshes)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Compute on the editor worker. Only the transfer needs a resident slot.
    pub fn prepare(&self, coefficients: &[f32]) -> Upload {
        let mut deltas = HashMap::new();
        let mut pending = Vec::new();
        for mesh in &self.0 {
            let delta = deltas.entry(Arc::as_ptr(&mesh.egm)).or_insert_with(|| {
                // F2TR indices are signed 16-bit. An inconsistent EGM vertex count
                // shouldn't cause an allocation for unaddressable vertices.
                let count = (mesh.egm.vertex_count as usize).min(i16::MAX as usize + 1);
                let mut delta = vec![Vector3::ZERO; count];
                mesh.egm.apply(&mut delta, coefficients, &[]);
                delta
            });
            let mut bytes = mesh.bytes.clone();
            displace(&mut bytes, mesh.stride, &mesh.indices, delta, &mesh.snaps);
            pending.push((mesh.slot.clone(), bytes));
        }
        Upload(pending)
    }
}

#[derive(Default)]
pub struct Upload(Vec<(Arc<GeometrySlot>, Vec<u8>)>);
impl Upload {
    pub fn pending(&self) -> bool {
        !self.0.is_empty()
    }
    /// Whether another frame is needed for outstanding model uploads.
    pub fn update(&mut self) -> bool {
        self.0.retain(|(slot, bytes)| !slot.failed() && !slot.update_vertices(bytes));
        !self.0.is_empty()
    }
}

fn displace(bytes: &mut [u8], stride: usize, indices: &[i16], delta: &[Vector3], snaps: &HashMap<usize, Vector3>) {
    if stride < 12 {
        return;
    }
    for (j, (bytes, &index)) in bytes.chunks_exact_mut(stride).zip(indices).enumerate() {
        let mut movement = delta.get(index as usize).map(|d| Vector3::new(d.x, d.y, -d.z)).unwrap_or_default();
        if let Some(&offset) = snaps.get(&j) {
            movement += offset;
        }
        if movement == Vector3::ZERO {
            continue;
        }
        for (out, d) in bytes[..12].as_chunks_mut::<4>().0.iter_mut().zip([movement.x, movement.y, movement.z]) {
            *out = (f32::from_le_bytes(*out) + d).to_le_bytes();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displacement_keeps_packed_attributes_and_pulls_even_unmapped_edges() {
        let mut bytes: Vec<u8> =
            [1., 2., 3., 77., 5., 6., 7., 88., 9., 10., 11., 99.].into_iter().flat_map(f32::to_le_bytes).collect();
        let snaps = HashMap::from([(1, Vector3::new(0.5, 1., 2.))]);
        displace(&mut bytes, 16, &[0, -1, 9], &[Vector3::new(2., 3., 4.)], &snaps);
        let vertex: Vec<_> = bytes.as_chunks::<4>().0.iter().copied().map(f32::from_le_bytes).collect();
        assert_eq!(vertex, [3., 5., -1., 77., 5.5, 7., 9., 88., 9., 10., 11., 99.]);
    }
}
