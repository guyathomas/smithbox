use sb_havok::Record;
use sb_io::{Error, Result, Vector3};

use super::{Corner, Surface};

struct Cell {
    min: [i32; 3],
    max: [i32; 3],
    start: i32,
    count: i32,
}

fn triple<T: Copy>(values: &[T]) -> Result<[T; 3]> {
    values.try_into().map_err(|_| Error::invalid_data("A volume coordinate needs three components."))
}

impl Cell {
    fn read(cell: &Record) -> Result<Self> {
        Ok(Self {
            min: triple(cell.list::<u16>("min")?)?.map(i32::from),
            max: triple(cell.list::<u16>("max")?)?.map(i32::from),
            start: cell.int("startEdgeIndex")?,
            count: cell.int("numEdges")?,
        })
    }

    /// The neighbours don't overlap. Adjacent cells can be of different sizes, so a single face can
    /// be completely covered by several smaller ones.
    fn covered(&self, cells: &[Cell], edges: &[Option<usize>], axis: usize, high: bool) -> Result<bool> {
        let (u, w) = ((axis + 1) % 3, (axis + 2) % 3);
        let area = i64::from(self.max[u] - self.min[u]) * i64::from(self.max[w] - self.min[w]);
        let plane = if high { self.max[axis] } else { self.min[axis] };
        let mut covered = 0;
        for offset in 0..self.count {
            let index = self.start.wrapping_add(offset) as usize;
            let edge =
                edges.get(index).ok_or_else(|| Error::invalid_data("A navigation volume cell goes past its edges."))?;
            let Some(other) = edge.and_then(|i| cells.get(i)) else { continue };
            if (if high { other.min[axis] } else { other.max[axis] }) != plane {
                continue;
            }
            let overlap = |a: usize| self.max[a].min(other.max[a]) - self.min[a].max(other.min[a]);
            let (du, dw) = (overlap(u), overlap(w));
            if du > 0 && dw > 0 {
                covered += i64::from(du) * i64::from(dw)
            }
        }
        Ok(covered >= area)
    }
}

/// Faces of the flyable space of an AC6 NVVA, without interior faces. The outer grid remains in the
/// geometry with a flag. The shader can then fill a cross-section at any altitude without rebuilding it.
pub fn volume_mesh(volume: &Record) -> Result<Surface> {
    let cells = volume.list::<Record>("cells")?.iter().map(Cell::read).collect::<Result<Vec<_>>>()?;
    let mut edges = Vec::new();
    for edge in volume.list::<Record>("edges")? {
        let ignore = edge.int::<u32>("flags")? & (16 | 64) != 0; // user, external
        edges.push((!ignore).then_some(edge.int::<u32>("oppositeCell")? as usize));
    }
    let res = triple(volume.list::<i32>("res")?)?;
    let components = |v: sb_io::Vector4| [v.x, v.y, v.z];
    let scale = components(volume.vector4("quantizationScale")?);
    let offset = components(volume.vector4("quantizationOffset")?);
    let mut surface = Surface::default();
    let mut visited = 0usize;
    for cell in &cells {
        // Damaged files can reuse one very long range of edges for many cells.
        visited = visited.saturating_add(cell.count.max(0) as usize);
        if visited > (1 << 25) {
            return Err(Error::invalid_data("Too many navigation volume edges."));
        }
        for axis in 0..3 {
            let (u, w) = ((axis + 1) % 3, (axis + 2) % 3);
            for high in [false, true] {
                if cell.covered(&cells, &edges, axis, high)? {
                    continue;
                }
                let plane = if high { cell.max[axis] } else { cell.min[axis] };
                let mut normal = [0; 3];
                normal[axis] = if high { 127 } else { -127 };
                let color = match (axis, high) {
                    (1, true) => [40, 90, 200, 255],
                    (1, false) => [80, 220, 255, 255],
                    _ => [50, 160, 230, 255],
                };
                let flags = if plane == 0 || plane == res[axis] { 3 } else { 1 };
                let start = surface.vertices.len() as u32;
                if start >= 1 << 24 {
                    return Err(Error::invalid_data("Too many navigation volume faces."));
                }
                for (i, barycentric) in [[0, 0], [1, 0], [0, 0], [0, 1]].into_iter().enumerate() {
                    let mut p = cell.min;
                    p[axis] = plane;
                    if i == 1 || i == 2 {
                        p[u] = cell.max[u]
                    }
                    if i >= 2 {
                        p[w] = cell.max[w]
                    }
                    let pos = |a: usize| offset[a] + p[a] as f32 * scale[a];
                    let position = Vector3::new(pos(0), pos(1), pos(2));
                    surface.vertices.push(Corner { position, normal, color, barycentric, flags });
                }
                surface.indices.extend([0, 1, 3, 1, 2, 3].map(|i| start + i));
            }
        }
    }
    Ok(surface)
}
