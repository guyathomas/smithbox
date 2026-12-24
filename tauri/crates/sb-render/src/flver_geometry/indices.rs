use super::FaceRange;
use sb_assets::flver::flver2::FaceSet;
use sb_io::Vector3;
use wgpu::IndexFormat;

/// The indices of a mesh. A strip starts again after [`RESTART`](Self::RESTART), in both formats.
pub(super) struct IndexList {
    format: IndexFormat,
    indices: Vec<u32>,
    face_sets: Vec<FaceRange>,
}

/// What a mesh adds to the numbers of its model
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Detail {
    pub triangle_count: u32,
    pub surface_area: f32,
    pub bad_triangles: usize,
}

impl IndexList {
    const RESTART: u32 = u32::MAX;

    pub fn new(format: IndexFormat) -> Self {
        Self { format, indices: Vec::new(), face_sets: Vec::new() }
    }

    /// Whether a face set is drawn when only those of full detail are
    pub fn is_full_detail(flags: u32) -> bool {
        matches!(flags, 0 | FaceSet::EDGE_COMPRESSED)
    }

    /// Adds a face set, unless it is empty. With `short_restart` strips also start again after 0xFFFF in a mesh that has a vertex
    /// of that number.
    pub fn add(
        &mut self,
        flags: u32,
        triangle_strip: bool,
        culls_backfaces: bool,
        indices: &[i32],
        short_restart: bool,
    ) {
        if indices.is_empty() {
            return;
        }
        let lod = match flags {
            _ if flags & FaceSet::LOD_LEVEL1 != 0 => 1,
            _ if flags & FaceSet::LOD_LEVEL2 != 0 => 2,
            _ if flags & FaceSet::LOD_LEVEL_EX != 0 => 3,
            _ => 0,
        };
        self.face_sets.push(FaceRange {
            first_index: self.indices.len() as u32,
            index_count: indices.len() as u32,
            is_triangle_strip: triangle_strip,
            culls_backfaces,
            lod,
            is_motion_blur: flags & FaceSet::MOTION_BLUR != 0,
        });
        let short = self.format == IndexFormat::Uint16;
        self.indices.extend(indices.iter().map(|&index| {
            let index = if short { u32::from(index as u16) } else { index as u32 };
            if index == 0xFFFF && (short || short_restart) {
                Self::RESTART
            } else {
                index
            }
        }));
    }

    /// Makes every index one of the mesh's vertices, as the graphics card reads whatever is there otherwise. A strip starts again
    /// at a bad index, and a triangle of a list becomes a point. Returns how many there were.
    pub fn repair(&mut self, vertex_count: usize) -> usize {
        let is_bad = |index: u32| index as usize >= vertex_count;
        let mut repaired = 0;
        for face_set in &self.face_sets {
            let indices = &mut self.indices[face_set.first_index as usize..][..face_set.index_count as usize];
            if face_set.is_triangle_strip {
                for index in indices.iter_mut().filter(|index| **index != Self::RESTART && is_bad(**index)) {
                    *index = Self::RESTART;
                    repaired += 1;
                }
            } else {
                for triangle in indices.as_chunks_mut::<3>().0 {
                    if triangle.iter().any(|&index| is_bad(index)) {
                        *triangle = [0; 3];
                        repaired += 1;
                    }
                }
            }
        }
        repaired
    }

    /// Counts and measures the triangles of full detail. Those without an area only join strips.
    pub fn detail(&self, positions: &[Vector3]) -> Detail {
        let mut detail = Detail::default();
        for face_set in self.face_sets.iter().filter(|f| f.lod == 0 && !f.is_motion_blur) {
            let step = if face_set.is_triangle_strip { 1 } else { 3 };
            let indices = &self.indices[face_set.first_index as usize..][..face_set.index_count as usize];
            for triangle in indices.windows(3).step_by(step) {
                let corner = |i: usize| positions.get(triangle[i] as usize).copied();
                let (Some(a), Some(b), Some(c)) = (corner(0), corner(1), corner(2)) else { continue };
                let area = (b - a).cross(c - a).length() * 0.5;
                if area > 0.0 {
                    detail.triangle_count += 1;
                    detail.surface_area += area;
                }
            }
        }
        detail
    }

    pub fn finish(self) -> (IndexFormat, Vec<u8>, Vec<FaceRange>) {
        let bytes = match self.format {
            IndexFormat::Uint16 => self.indices.iter().flat_map(|&index| (index as u16).to_le_bytes()).collect(),
            IndexFormat::Uint32 => self.indices.iter().flat_map(|&index| index.to_le_bytes()).collect(),
        };
        (self.format, bytes, self.face_sets)
    }
}
