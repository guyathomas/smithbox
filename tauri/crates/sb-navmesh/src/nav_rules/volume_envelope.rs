//! The outline of a flying volume: the floor and the ceiling of its air, as lines.

use sb_hkgeom::nav_volume::NavVolume;
use sb_io::Vector3;

/// How many tiles the outline has at most along the longer side.
pub const MAX_TILES: i32 = 128;

/// The lines of the outline. The volume's columns are joined to tiles, and each tile shows its highest layer of air.
pub fn build(volume: &NavVolume, max_tiles: i32) -> Vec<[Vector3; 2]> {
    let mut lines = Vec::new();
    let [rx, ry, rz] = volume.resolution;
    if rx <= 0 || ry <= 0 || rz <= 0 || volume.cells.is_empty() {
        return lines;
    }
    let world = |x: f32, y: f32, z: f32| volume.offset + Vector3::new(x, y, z) * volume.scale;
    let tile = ((rx.max(rz) + max_tiles - 1) / max_tiles).max(1);
    let (width, depth) = ((rx + tile - 1) / tile, (rz + tile - 1) / tile);

    // How many columns of a tile are free at each height
    let index = |x: i32, z: i32| x as usize * depth as usize + z as usize;
    let mut cover = vec![0i32; width as usize * depth as usize * ry as usize];
    for cell in &volume.cells {
        // Cells that leave the grid count only inside of it
        let [min, max] = [cell.min, cell.max].map(|at| at.map(i32::from));
        let shared = |axis: usize, t: i32| max[axis].min((t + 1) * tile) - min[axis].max(t * tile);
        for x in min[0] / tile..=((max[0] - 1) / tile).min(width - 1) {
            for z in min[2] / tile..=((max[2] - 1) / tile).min(depth - 1) {
                let area = shared(0, x) * shared(2, z);
                for y in min[1]..max[1].min(ry) {
                    cover[index(x, z) * ry as usize + y as usize] += area;
                }
            }
        }
    }

    // The highest layer of air of each tile, from its lowest step to above its highest
    let size = |t: i32, resolution: i32| resolution.min((t + 1) * tile) - t * tile;
    let mut air = Vec::with_capacity(width as usize * depth as usize);
    for (i, column) in cover.chunks(ry as usize).enumerate() {
        let (x, z) = (i as i32 / depth, i as i32 % depth);
        let columns = size(x, rx) * size(z, rz);
        let is_air = |y: usize| column[y] * 2 >= columns;
        air.push((0..column.len()).rev().find(|&y| is_air(y)).map(|top| {
            let below = (0..top).rev().take_while(|&y| is_air(y)).count();
            [top - below, top + 1]
        }));
    }
    let air_at = |x: i32, z: i32| {
        if (0..width).contains(&x) && (0..depth).contains(&z) {
            air[index(x, z)]
        } else {
            None
        }
    };

    let centre = |x: i32, z: i32, y: usize| {
        let middle = |t: i32, resolution: i32| (t * tile + resolution.min((t + 1) * tile)) as f32 / 2.0;
        world(middle(x, rx), y as f32, middle(z, rz))
    };
    for x in 0..width {
        for z in 0..depth {
            let Some([floor, ceiling]) = air_at(x, z) else { continue };
            let mut is_edge = false;
            for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let Some([next_floor, next_ceiling]) = air_at(x + dx, z + dz) else {
                    is_edge = true;
                    continue;
                };
                // Each two tiles once
                if dx < 0 || dz < 0 {
                    continue;
                }
                if (floor, next_floor) != (0, 0) {
                    lines.push([centre(x, z, floor), centre(x + dx, z + dz, next_floor)]);
                }
                if (ceiling, next_ceiling) != (ry as usize, ry as usize) {
                    lines.push([centre(x, z, ceiling), centre(x + dx, z + dz, next_ceiling)]);
                }
            }
            if is_edge {
                lines.push([centre(x, z, floor), centre(x, z, ceiling)]);
            }
        }
    }

    // The box around the grid
    let (low, high) = (world(0.0, 0.0, 0.0), world(rx as f32, ry as f32, rz as f32));
    let corner = |i: u32| {
        let on = |bit: u32, low: f32, high: f32| if i & bit != 0 { high } else { low };
        Vector3::new(on(1, low.x, high.x), on(2, low.y, high.y), on(4, low.z, high.z))
    };
    for i in 0..8 {
        lines.extend([1, 2, 4].into_iter().filter(|bit| i & bit == 0).map(|bit| [corner(i), corner(i | bit)]));
    }
    lines
}
