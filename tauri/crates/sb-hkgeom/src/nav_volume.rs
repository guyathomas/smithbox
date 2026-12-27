//! Nav volumes, `hkaiNavVolume`: where AC6 can be flown through (`.nvva`), as boxes on a grid.

use sb_havok::{ObjectGraph, ObjectId, Record};
use sb_io::{Error, Result, Vector3};

use crate::nav::{edge_flags, Aabb};
use crate::object;

/// A volume, without its user edges and streaming sets, which stay in the object
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NavVolume {
    pub cells: Vec<NavCell>,
    pub edges: Vec<NavCellEdge>,
    pub aabb: Aabb,
    /// How large a step of the grid is
    pub scale: Vector3,
    /// Where the grid starts
    pub offset: Vector3,
    /// How many steps the grid has
    pub resolution: [i32; 3],
}

/// `hkaiNavVolume::Cell`: a box that can be flown through, in steps of the grid
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NavCell {
    pub min: [u16; 3],
    pub max: [u16; 3],
    pub start_edge_index: i32,
    pub num_edges: i16,
}

/// `hkaiNavVolume::Edge`: from a cell to one next to it
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NavCellEdge {
    pub opposite_cell: u32,
    /// See [`edge_flags`]
    pub flags: u8,
}

/// A side of a cell
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellSide {
    /// Its place in [`NavVolume::cells`]
    pub cell: usize,
    /// 0 to 2
    pub axis: usize,
    /// The side at the cell's maximum
    pub is_max: bool,
}

impl NavVolume {
    pub fn read(graph: &ObjectGraph, volume: ObjectId) -> Result<Self> {
        let record = object(graph, volume)?;
        let cell = |record: &Record| {
            Ok(NavCell {
                min: array(record, "min")?,
                max: array(record, "max")?,
                start_edge_index: record.int("startEdgeIndex")?,
                num_edges: record.int("numEdges")?,
            })
        };
        let edge = |record: &Record| {
            Ok(NavCellEdge { opposite_cell: record.int("oppositeCell")?, flags: record.int("flags")? })
        };
        Ok(Self {
            cells: record.list::<Record>("cells")?.iter().map(cell).collect::<Result<_>>()?,
            edges: record.list::<Record>("edges")?.iter().map(edge).collect::<Result<_>>()?,
            aabb: Aabb::read(record.record("aabb")?)?,
            scale: record.vector4("quantizationScale")?.xyz(),
            offset: record.vector4("quantizationOffset")?.xyz(),
            resolution: array(record, "res")?,
        })
    }

    /// The sides of all cells that don't lead only into other cells
    pub fn open_sides(&self) -> Result<Vec<CellSide>> {
        let mut sides = Vec::new();
        for cell in 0..self.cells.len() {
            for side in 0..6 {
                let side = CellSide { cell, axis: side / 2, is_max: side % 2 == 1 };
                if !self.is_covered(side)? {
                    sides.push(side);
                }
            }
        }
        Ok(sides)
    }

    fn is_covered(&self, side: CellSide) -> Result<bool> {
        let cell = &self.cells[side.cell];
        let (u, w) = ((side.axis + 1) % 3, (side.axis + 2) % 3);
        let length = |axis: usize| i64::from(cell.max[axis]) - i64::from(cell.min[axis]);
        let plane = self.plane(side);
        let mut covered = 0;
        for number in 0..i32::from(cell.num_edges) {
            let place = usize::try_from(cell.start_edge_index.wrapping_add(number)).ok();
            let edge = place.and_then(|place| self.edges.get(place));
            let edge = edge.ok_or_else(|| Error::invalid_data("A nav volume's cell goes past its edges."))?;
            // These lead out of the volume, or are connections somebody made, and not to a cell next to this one
            if edge.flags & (edge_flags::EXTERNAL_OPPOSITE | edge_flags::USER) != 0 {
                continue;
            }
            let Some(other) = self.cells.get(edge.opposite_cell as usize) else { continue };
            let touches = if side.is_max { other.min[side.axis] } else { other.max[side.axis] };
            if touches != plane {
                continue;
            }
            let shared = |axis: usize| {
                i64::from(cell.max[axis].min(other.max[axis])) - i64::from(cell.min[axis].max(other.min[axis]))
            };
            // Cells don't overlap, so what they cover adds up
            covered += shared(u).max(0) * shared(w).max(0);
        }
        Ok(covered >= length(u) * length(w))
    }

    /// Where a side is on its axis, in steps of the grid
    fn plane(&self, side: CellSide) -> u16 {
        let cell = &self.cells[side.cell];
        if side.is_max {
            cell.max[side.axis]
        } else {
            cell.min[side.axis]
        }
    }

    /// Whether a side is on the edge of the grid. It only ends the volume there: nothing has to be in the way.
    pub fn is_on_edge(&self, side: CellSide) -> bool {
        let plane = self.plane(side);
        plane == 0 || i32::from(plane) == self.resolution[side.axis]
    }

    /// The corners of a side, once around it
    pub fn corners(&self, side: CellSide) -> [Vector3; 4] {
        let cell = &self.cells[side.cell];
        let at = |steps: [u16; 3]| {
            let place = |offset: f32, step: u16, scale: f32| offset + f32::from(step) * scale;
            let (offset, scale) = (self.offset, self.scale);
            Vector3::new(
                place(offset.x, steps[0], scale.x),
                place(offset.y, steps[1], scale.y),
                place(offset.z, steps[2], scale.z),
            )
        };
        let (u, w) = ((side.axis + 1) % 3, (side.axis + 2) % 3);
        [(false, false), (true, false), (true, true), (false, true)].map(|(far_u, far_w)| {
            let mut steps = cell.min;
            steps[side.axis] = self.plane(side);
            if far_u {
                steps[u] = cell.max[u];
            }
            if far_w {
                steps[w] = cell.max[w];
            }
            at(steps)
        })
    }
}

fn array<T: sb_havok::Element + Copy>(record: &Record, field: &str) -> Result<[T; 3]> {
    let values = record.list::<T>(field)?;
    values.try_into().map_err(|_| Error::invalid_data(format!("{field} has {} numbers instead of 3.", values.len())))
}
