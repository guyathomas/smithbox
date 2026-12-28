//! The top air band of Armored Core VI flight volumes. Each tile counts a height as free when at least half its
//! columns are free there. Air below solid terrain does not belong to the flight envelope.

use sb_havok::Record;
use sb_io::{Error, Result, Vector3};

use super::corner;

pub const MAX_TILES: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub min: [u16; 3],
    pub max: [u16; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Volume {
    pub resolution: [i32; 3],
    pub scale: Vector3,
    pub offset: Vector3,
    pub cells: Vec<Cell>,
}

fn invalid() -> Error {
    Error::invalid_data("Invalid navigation volume dimensions")
}

impl Volume {
    pub fn read(record: &Record) -> Result<Self> {
        let mut cells = Vec::new();
        for cell in record.list::<Record>("cells")? {
            cells.push(Cell {
                min: cell.list::<u16>("min")?.try_into().map_err(|_| invalid())?,
                max: cell.list::<u16>("max")?.try_into().map_err(|_| invalid())?,
            });
        }
        Ok(Self {
            resolution: record.list::<i32>("res")?.try_into().map_err(|_| invalid())?,
            scale: record.vector4("quantizationScale")?.xyz(),
            offset: record.vector4("quantizationOffset")?.xyz(),
            cells,
        })
    }

    /// The shell, outline and twelve box edges in map space. Column coverage is accumulated by differences so
    /// large cells cost two updates per tile, independently of height.
    pub fn envelope(&self, max_tiles: usize) -> Result<Vec<[Vector3; 2]>> {
        let mut lines = Vec::new();
        if self.resolution.iter().any(|&n| n <= 0) || self.cells.is_empty() {
            return Ok(lines);
        }
        if max_tiles == 0 {
            return Err(invalid());
        }
        let [rx, ry, rz] = self.resolution.map(|n| n as usize);
        let tile = rx.max(rz).div_ceil(max_tiles);
        let (nx, nz) = (rx.div_ceil(tile), rz.div_ceil(tile));
        let size = nx.checked_mul(nz).and_then(|n| n.checked_mul(ry + 1)).ok_or_else(invalid)?;
        if size > 32 * 1024 * 1024 {
            return Err(invalid());
        }
        let mut cover = vec![0i64; size];
        let index = |x: usize, z: usize| (x * nz + z) * (ry + 1);
        for cell in &self.cells {
            let [x0, y0, z0] = cell.min.map(usize::from);
            let [x1, y1, z1] = cell.max.map(usize::from);
            if x1 > rx || y1 > ry || z1 > rz || x0 > x1 || y0 > y1 || z0 > z1 {
                return Err(invalid());
            }
            if x0 == x1 || y0 == y1 || z0 == z1 {
                continue;
            }
            for x in x0 / tile..=(x1 - 1) / tile {
                let width = x1.min((x + 1) * tile) - x0.max(x * tile);
                for z in z0 / tile..=(z1 - 1) / tile {
                    let depth = z1.min((z + 1) * tile) - z0.max(z * tile);
                    let i = index(x, z);
                    cover[i + y0] += (width * depth) as i64;
                    cover[i + y1] -= (width * depth) as i64;
                }
            }
        }
        let mut bands = vec![None; nx * nz];
        for x in 0..nx {
            for z in 0..nz {
                let cols = (rx.min((x + 1) * tile) - x * tile) * (rz.min((z + 1) * tile) - z * tile);
                let at = index(x, z);
                let mut coverage = 0;
                let mut band = None;
                for (y, &delta) in cover[at..at + ry].iter().enumerate() {
                    coverage += delta;
                    if coverage * 2 >= cols as i64 {
                        let bottom = match band {
                            Some((lo, hi)) if hi == y => lo,
                            _ => y,
                        };
                        band = Some((bottom, y + 1));
                    }
                }
                bands[x * nz + z] = band;
            }
        }
        let world = |x: f32, y: f32, z: f32| self.offset + Vector3::new(x, y, z) * self.scale;
        let centre = |x: usize, z: usize, y: usize| {
            world(
                (x * tile + rx.min((x + 1) * tile)) as f32 / 2.0,
                y as f32,
                (z * tile + rz.min((z + 1) * tile)) as f32 / 2.0,
            )
        };
        for x in 0..nx {
            for z in 0..nz {
                let Some((lo, hi)) = bands[x * nz + z] else { continue };
                let mut edge = false;
                for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                    let (i, j) = (x.wrapping_add_signed(dx), z.wrapping_add_signed(dz));
                    let Some((a, b)) = (i < nx && j < nz).then(|| bands[i * nz + j]).flatten() else {
                        edge = true;
                        continue;
                    };
                    if dx < 0 || dz < 0 {
                        continue;
                    }
                    if lo != 0 || a != 0 {
                        lines.push([centre(x, z, lo), centre(i, j, a)])
                    }
                    if hi != ry || b != ry {
                        lines.push([centre(x, z, hi), centre(i, j, b)])
                    }
                }
                if edge {
                    lines.push([centre(x, z, lo), centre(x, z, hi)])
                }
            }
        }
        let lo = world(0.0, 0.0, 0.0);
        let hi = world(rx as f32, ry as f32, rz as f32);
        for i in 0..8 {
            for bit in [1, 2, 4] {
                if i & bit == 0 {
                    lines.push([corner(lo, hi, i), corner(lo, hi, i | bit)]);
                }
            }
        }
        Ok(lines)
    }
}
