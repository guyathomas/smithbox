//! Copies of meshes whose triangles share no vertices, for the wireframe view on cards that can't tell shaders where the edges of a
//! triangle are. The corners are then known by the number of the vertex.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;

use sb_core::app_host::crash::guarded;
use wgpu::{IndexFormat, PrimitiveTopology};

use super::MeshPart;
use crate::gpu_core::{read_buffer, GeometrySlot};
use crate::scene_core::SceneResources;

/// How many are made before they are sent to the card and drawn
const AT_ONCE: usize = 64;

/// The copy of a mesh, once somebody has asked for it
#[derive(Default)]
pub(super) enum Copy {
    #[default]
    None,
    Making(Vec<Box<dyn FnOnce() + Send>>),
    Made(CopiedMesh),
    Failed,
}

/// Its indices are the numbers of its vertices
#[derive(Clone)]
pub(super) struct CopiedMesh {
    pub geometry: Arc<GeometrySlot>,
    pub index_count: u32,
}

impl CopiedMesh {
    pub const INDEX_FORMAT: IndexFormat = IndexFormat::Uint32;
}

/// Makes copies on a thread of its own, which reads the meshes back from the card. It begins with the first one.
#[derive(Default)]
pub(super) struct Copier(OnceLock<Option<Sender<Arc<MeshPart>>>>);

impl Copier {
    /// The copy if it is there. If not it is made, and `when_made` is called then, whether that worked or not.
    pub fn get(
        &self,
        scene: &Arc<SceneResources>,
        part: &Arc<MeshPart>,
        when_made: impl FnOnce() + Send + 'static,
    ) -> Option<CopiedMesh> {
        let mut copy = part.copy.lock();
        match &mut *copy {
            Copy::Made(made) => return Some(made.clone()),
            Copy::Failed => return None,
            Copy::Making(waiting) => {
                waiting.push(Box::new(when_made));
                return None;
            }
            Copy::None => {}
        }
        let start = || {
            let (sender, parts) = channel();
            let scene = scene.clone();
            let thread = thread::Builder::new().name("wireframe copies".to_owned());
            thread.spawn(move || work(&scene, &parts)).ok().map(|_| sender)
        };
        let is_sent = self.0.get_or_init(start).as_ref().is_some_and(|sender| sender.send(part.clone()).is_ok());
        *copy = if is_sent { Copy::Making(vec![Box::new(when_made)]) } else { Copy::Failed };
        None
    }
}

fn work(scene: &SceneResources, parts: &Receiver<Arc<MeshPart>>) {
    while let Ok(first) = parts.recv() {
        let parts: Vec<_> = std::iter::once(first).chain(parts.try_iter().take(AT_ONCE - 1)).collect();
        let copies: Vec<_> = parts.iter().map(|part| guarded(|| make(scene, part)).flatten()).collect();
        scene.geometry.flush();
        for (part, copy) in parts.iter().zip(copies) {
            let made = copy.map_or(Copy::Failed, Copy::Made);
            let before = std::mem::replace(&mut *part.copy.lock(), made);
            if let Copy::Making(waiting) = before {
                waiting.into_iter().for_each(|call| call());
            }
        }
    }
}

fn make(scene: &SceneResources, part: &MeshPart) -> Option<CopiedMesh> {
    let (mesh, stride) = (&part.geometry, part.vertices.stride);
    let buffers = mesh.buffers()?;
    let start = u64::from(part.first_vertex()) * stride;
    let vertices = read_buffer(&scene.gpu, &buffers.vertices, start..start + mesh.vertex_size()).ok()?;

    let size = part.index_format.byte_size() as u64;
    let start = u64::from(mesh.first_index(part.index_format) + part.indices.start) * size;
    let end = start + part.indices.len() as u64 * size;
    // It reads in steps of 4 bytes
    let from = start - start % 4;
    let bytes = read_buffer(&scene.gpu, &buffers.indices, from..end.next_multiple_of(4)).ok()?;
    let bytes = &bytes[(start - from) as usize..(end - from) as usize];
    let indices: Vec<u32> = match part.index_format {
        IndexFormat::Uint16 => bytes
            .as_chunks()
            .0
            .iter()
            .map(|bytes| match u16::from_le_bytes(*bytes) {
                u16::MAX => u32::MAX,
                index => index.into(),
            })
            .collect(),
        IndexFormat::Uint32 => bytes.as_chunks().0.iter().map(|bytes| u32::from_le_bytes(*bytes)).collect(),
    };

    let vertex = |index: u32| vertices.chunks_exact(stride as usize).nth(index as usize);
    let triangles =
        triangles(&indices, part.topology).filter_map(|[a, b, c]| Some([vertex(a)?, vertex(b)?, vertex(c)?]));
    let copy = triangles.flatten().flatten().copied().collect::<Vec<u8>>();
    let index_count = (copy.len() as u64 / stride) as u32;
    let numbers = (0..index_count).flat_map(u32::to_le_bytes).collect();
    // With a stride of three vertices, the number of the first one is a multiple of 3
    let geometry = scene.geometry.add(copy, stride * 3, numbers).ok()?;
    Some(CopiedMesh { geometry: Arc::new(geometry), index_count })
}

/// The corners of the triangles, in the order that shows from which side they are seen. A strip starts again after the highest number.
fn triangles(indices: &[u32], topology: PrimitiveTopology) -> Box<dyn Iterator<Item = [u32; 3]> + '_> {
    if topology != PrimitiveTopology::TriangleStrip {
        return Box::new(indices.as_chunks().0.iter().copied());
    }
    Box::new(indices.split(|index| *index == u32::MAX).flat_map(|strip| {
        let triangle = |(number, corners): (usize, &[u32])| match number % 2 {
            0 => [corners[0], corners[1], corners[2]],
            _ => [corners[1], corners[0], corners[2]],
        };
        strip.windows(3).enumerate().map(triangle).filter(|[a, b, c]| a != b && b != c && a != c)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangles_of_strips_keep_their_side() {
        let all = |indices: &[u32], topology| triangles(indices, topology).collect::<Vec<_>>();
        let strip = [0, 1, 2, 3, u32::MAX, 4, 5, u32::MAX, 6, 7, 8, 8, 9, 10];
        let expected = [[0, 1, 2], [2, 1, 3], [6, 7, 8], [9, 8, 10]];
        assert_eq!(all(&strip, PrimitiveTopology::TriangleStrip), expected);
        assert_eq!(all(&[0, 1, 2, 2, 1, 3, 4], PrimitiveTopology::TriangleList), [[0, 1, 2], [2, 1, 3]]);
    }
}
