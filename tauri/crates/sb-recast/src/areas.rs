use crate::compact::{CompactHeightfield, Place};
use crate::rasterize::{max3, min3};
use crate::{filled, AreaModification, NULL_AREA};
use sb_io::{Error, Result, Vector3};

/// Makes spans unwalkable that are within a radius (in cells) of a wall or an edge.
pub fn erode_walkable_area(erosion_radius: i32, compact: &mut CompactHeightfield) -> Result<()> {
    let mut dist = filled(0xFF, compact.spans.len())?;
    for place in compact.places() {
        let open = compact.areas[place.index] != NULL_AREA
            && (0..4)
                .all(|dir| compact.neighbour(place, dir).is_some_and(|next| compact.areas[next.index] != NULL_AREA));
        if !open {
            dist[place.index] = 0;
        }
    }
    spread_distances(compact, &mut dist);

    let threshold = erosion_radius.wrapping_mul(2);
    for (area, dist) in compact.areas.iter_mut().zip(dist) {
        if dist < threshold {
            *area = NULL_AREA;
        }
    }
    Ok(())
}

/// Lowers every distance to that of a neighbour and the step from there: 2 across a side, 3 across a corner.
pub(crate) fn spread_distances(compact: &CompactHeightfield, dist: &mut [i32]) {
    let mut lower = |place: Place, side: usize, corner: usize| {
        let Some(beside) = compact.neighbour(place, side) else { return };
        dist[place.index] = dist[place.index].min(dist[beside.index] + 2);
        if let Some(across) = compact.neighbour(beside, corner) {
            dist[place.index] = dist[place.index].min(dist[across.index] + 3);
        }
    };
    for place in compact.places() {
        lower(place, 0, 3);
        lower(place, 3, 2);
    }
    for z in (0..compact.height).rev() {
        for x in (0..compact.width).rev() {
            for index in compact.cell(x, z) {
                let place = Place { x, z, index };
                lower(place, 2, 1);
                lower(place, 1, 0);
            }
        }
    }
}

/// Changes the area of the walkable spans inside an upright prism.
pub fn mark_convex_poly_area(
    verts: &[Vector3],
    min_y: f32,
    max_y: f32,
    area_mod: AreaModification,
    compact: &mut CompactHeightfield,
) -> Result<()> {
    let Some(&first) = verts.first() else {
        return Err(Error::invalid_operation("The outline of a volume has no corners."));
    };
    let bmin = verts.iter().fold(first, |min, &v| min3(min, v));
    let bmax = verts.iter().fold(first, |max, &v| max3(max, v));

    let CompactHeightfield { width, height, bmin: origin, cs, ch, .. } = *compact;
    let min_x = ((bmin.x - origin.x) / cs) as i32;
    let min_y = ((min_y - origin.y) / ch) as i32;
    let min_z = ((bmin.z - origin.z) / cs) as i32;
    let max_x = ((bmax.x - origin.x) / cs) as i32;
    let max_y = ((max_y - origin.y) / ch) as i32;
    let max_z = ((bmax.z - origin.z) / cs) as i32;
    if max_x < 0 || min_x >= width || max_z < 0 || min_z >= height {
        return Ok(());
    }
    for z in min_z.max(0)..=max_z.min(height - 1) {
        for x in min_x.max(0)..=max_x.min(width - 1) {
            let point = (origin.x + (x as f32 + 0.5) * cs, origin.z + (z as f32 + 0.5) * cs);
            if !point_in_poly(verts, point) {
                continue;
            }
            for index in compact.cell(x, z) {
                let y = compact.spans[index].y;
                let area = &mut compact.areas[index];
                if *area != NULL_AREA && y >= min_y && y <= max_y {
                    *area = area_mod.apply(*area);
                }
            }
        }
    }
    Ok(())
}

fn point_in_poly(verts: &[Vector3], (x, z): (f32, f32)) -> bool {
    let mut inside = false;
    let mut previous = verts[verts.len() - 1];
    for &v in verts {
        if (v.z > z) != (previous.z > z) {
            let crossing = (previous.x - v.x) * (z - v.z) / (previous.z - v.z) + v.x;
            // As in C#, what can't be compared counts as inside
            if x < crossing || x.is_nan() || crossing.is_nan() {
                inside = !inside;
            }
        }
        previous = v;
    }
    inside
}
