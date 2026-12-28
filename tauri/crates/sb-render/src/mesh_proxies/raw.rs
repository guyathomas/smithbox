//! Meshes that are made at run time, in one colour

use std::sync::Arc;

use sb_io::Vector3;
use sb_viewport::BoundingBox;
use wgpu::{IndexFormat, PrimitiveTopology};

use super::{MeshPart, Outline};
use crate::basic_shaders::{corner_vertices, line_vertices};
use crate::gpu_core::{OutOfMemory, ShaderKey};
use crate::scene_core::SceneResources;

/// Flat triangles, seen from both sides. `indices` are three for each, and triangles with one that isn't there are left out.
///
/// They are drawn after the next [flush](crate::gpu_core::GeometryPool::flush).
pub fn triangle_part(
    scene: &SceneResources,
    positions: &[Vector3],
    indices: &[u32],
    color: [u8; 4],
) -> Result<Arc<MeshPart>, OutOfMemory> {
    let position = |index: &u32| positions.get(*index as usize).copied();
    let corners =
        indices.as_chunks::<3>().0.iter().filter_map(|[a, b, c]| Some([position(a)?, position(b)?, position(c)?]));
    let corners: Vec<_> = corners.collect();
    let mut vertices = Vec::with_capacity(corners.len() * 72);
    for [a, b, c] in &corners {
        let normal = (*b - *a).cross(*c - *a);
        let normal = if normal.length_squared() > 0.0 { normal.normalize() } else { Vector3::new(0.0, 1.0, 0.0) };
        let normal = [normal.x, normal.y, normal.z].map(|number| (number * 127.0) as i8 as u8);
        for (position, corner) in [(a, [0, 0]), (b, [1, 0]), (c, [0, 1])] {
            vertices.extend([position.x, position.y, position.z].iter().flat_map(|number| number.to_le_bytes()));
            vertices.extend([normal[0], normal[1], normal[2], 0]);
            vertices.extend(color);
            vertices.extend([corner[0], corner[1], 0, 0]);
        }
    }
    let layout = corner_vertices();
    let numbers = (0..corners.len() as u32 * 3).flat_map(u32::to_le_bytes).collect();
    let geometry = Arc::new(scene.geometry.add(vertices, layout.stride, numbers)?);
    let bounds = BoundingBox::from_points(corners.into_iter().flatten()).unwrap_or_default();
    Ok(Arc::new(MeshPart {
        outline: Outline::Replaces,
        ..MeshPart::new(ShaderKey::new("NavSolid"), geometry, layout, IndexFormat::Uint32, bounds)
    }))
}

/// Lines, which can't be clicked. `indices` are two for each, and lines with one that isn't there are left out.
///
/// They are drawn after the next [flush](crate::gpu_core::GeometryPool::flush).
pub fn line_part(
    scene: &SceneResources,
    positions: &[Vector3],
    indices: &[u32],
    color: [u8; 4],
) -> Result<Arc<MeshPart>, OutOfMemory> {
    let (vertices, indices, bounds) = line_data(positions, indices, color);
    let layout = line_vertices();
    let geometry = Arc::new(scene.geometry.add(vertices, layout.stride, indices)?);
    Ok(Arc::new(MeshPart {
        topology: PrimitiveTopology::LineList,
        has_selected_look: false,
        can_be_clicked: false,
        outline: Outline::None,
        ..MeshPart::new(ShaderKey::new("NavWire"), geometry, layout, IndexFormat::Uint32, bounds)
    }))
}

pub(crate) fn line_data(positions: &[Vector3], indices: &[u32], color: [u8; 4]) -> (Vec<u8>, Vec<u8>, BoundingBox) {
    let vertex = |position: &Vector3| {
        let [x, y, z] = [position.x, position.y, position.z].map(f32::to_le_bytes);
        [x, y, z, color].into_iter().flatten()
    };
    let is_there = |line: &&[u32; 2]| line.iter().all(|index| (*index as usize) < positions.len());
    let numbers = indices.as_chunks::<2>().0.iter().filter(is_there).flatten().flat_map(|index| index.to_le_bytes());
    let vertices = positions.iter().flat_map(vertex).collect();
    let bounds = BoundingBox::from_points(positions.iter().copied()).unwrap_or_default();
    (vertices, numbers.collect(), bounds)
}
