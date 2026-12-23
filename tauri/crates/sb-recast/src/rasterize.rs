use crate::{AreaModification, Heightfield, Span, MAX_HEIGHT};
use sb_io::{Error, Result, Vector3};

/// The smallest box around all vertices, as `RcSampleInputGeomProvider` has it. A coordinate that isn't a number starts it
/// anew: what came before is forgotten.
pub fn bounds(verts: &[Vector3]) -> Result<(Vector3, Vector3)> {
    let Some(&first) = verts.first() else {
        return Err(Error::invalid_operation("There are no vertices."));
    };
    Ok(verts.iter().fold((first, first), |(min, max), &v| (min3(min, v), max3(max, v))))
}

/// The areas of triangles: `area_mod` applied to those less steep than the slope, 0 for the others.
pub fn mark_walkable_triangles(
    walkable_slope_angle: f32,
    verts: &[Vector3],
    tris: &[[u32; 3]],
    area_mod: AreaModification,
) -> Result<Vec<i32>> {
    let threshold = (walkable_slope_angle / 180.0 * std::f32::consts::PI).cos();
    tris.iter()
        .map(|&tri| {
            let [a, b, c] = corners(verts, tri)?;
            Ok(if normal_y(a, b, c) > threshold { area_mod.apply(0) } else { 0 })
        })
        .collect()
}

fn corners(verts: &[Vector3], tri: [u32; 3]) -> Result<[Vector3; 3]> {
    let corner = |i: u32| {
        let missing = || Error::invalid_data(format!("A triangle uses vertex {i} of {}.", verts.len()));
        verts.get(i as usize).copied().ok_or_else(missing)
    };
    Ok([corner(tri[0])?, corner(tri[1])?, corner(tri[2])?])
}

/// The height of a triangle's normal of length 1. NaN for one without an area.
fn normal_y(a: Vector3, b: Vector3, c: Vector3) -> f32 {
    let (e0x, e0y, e0z) = (b.x - a.x, b.y - a.y, b.z - a.z);
    let (e1x, e1y, e1z) = (c.x - a.x, c.y - a.y, c.z - a.z);
    let x = e0y * e1z - e0z * e1y;
    let y = e0z * e1x - e0x * e1z;
    let z = e0x * e1y - e0y * e1x;
    y * (1.0 / (x * x + y * y + z * z).sqrt())
}

/// Adds triangles to the heightfield, in order. `areas` has one area for each.
pub fn rasterize_triangles(
    verts: &[Vector3],
    tris: &[[u32; 3]],
    areas: &[i32],
    heightfield: &mut Heightfield,
    flag_merge_threshold: i32,
) -> Result<()> {
    if areas.len() != tris.len() {
        return Err(Error::invalid_operation(format!("{} triangles have {} areas.", tris.len(), areas.len())));
    }
    for (&tri, &area) in tris.iter().zip(areas) {
        rasterize_tri(corners(verts, tri)?, area, heightfield, flag_merge_threshold)?;
    }
    Ok(())
}

/// Room for four polygons of seven corners, which the clipping moves between.
type Clipped = [f32; 84];

fn overflow() -> Error {
    Error::invalid_data("A triangle has more corners in one cell than fit.")
}

fn rasterize_tri(tri: [Vector3; 3], area: i32, hf: &mut Heightfield, flag_merge_threshold: i32) -> Result<()> {
    let (hf_min, hf_max) = (hf.bmin, hf.bmax);
    let tri_min = min3(min3(tri[0], tri[1]), tri[2]);
    let tri_max = max3(max3(tri[0], tri[1]), tri[2]);
    let overlaps = tri_min.x <= hf_max.x
        && tri_max.x >= hf_min.x
        && tri_min.y <= hf_max.y
        && tri_max.y >= hf_min.y
        && tri_min.z <= hf_max.z
        && tri_max.z >= hf_min.z;
    if !overlaps {
        return Ok(());
    }

    let (width, height) = (hf.width, hf.height);
    let by = hf_max.y - hf_min.y;
    let inverse_cs = 1.0 / hf.cs;
    let inverse_ch = 1.0 / hf.ch;

    // C#'s Math.Clamp throws if there is no row to clamp to
    if height < 1 {
        return Err(Error::invalid_data("The heightfield has no rows."));
    }
    let z0 = (((tri_min.z - hf_min.z) * inverse_cs) as i32).clamp(-1, height - 1);
    let z1 = (((tri_max.z - hf_min.z) * inverse_cs) as i32).clamp(0, height - 1);

    let mut buffer: Clipped = [0.0; 84];
    for (i, v) in tri.iter().enumerate() {
        buffer[i * 3..i * 3 + 3].copy_from_slice(&[v.x, v.y, v.z]);
    }
    let (mut rest, mut row, mut cell, mut row_rest) = (0, 21, 42, 63);
    let mut rest_count = 3;
    for z in z0..=z1 {
        // What is in this row, and what is left for the next
        let cell_z = hf_min.z + z as f32 * hf.cs;
        let (row_count, next_count) = divide_poly(&mut buffer, rest, rest_count, row, cell, cell_z + hf.cs, 2)?;
        rest_count = next_count;
        std::mem::swap(&mut rest, &mut cell);
        if row_count < 3 || z < 0 {
            continue;
        }

        let (mut min_x, mut max_x) = (at(&buffer, row)?, at(&buffer, row)?);
        for i in 1..row_count {
            let x = at(&buffer, row + i * 3)?;
            min_x = min(min_x, x);
            max_x = max(max_x, x);
        }
        let x0 = ((min_x - hf_min.x) * inverse_cs) as i32;
        let x1 = ((max_x - hf_min.x) * inverse_cs) as i32;
        if x1 < 0 || x0 >= width {
            continue;
        }
        if width < 1 {
            return Err(Error::invalid_data("The heightfield has no columns."));
        }
        let x0 = x0.clamp(-1, width - 1);
        let x1 = x1.clamp(0, width - 1);

        let mut row_rest_count = row_count;
        for x in x0..=x1 {
            // What is in this cell, and what is left of the row
            let cell_x = hf_min.x + x as f32 * hf.cs;
            let (count, next_count) = divide_poly(&mut buffer, row, row_rest_count, cell, row_rest, cell_x + hf.cs, 0)?;
            row_rest_count = next_count;
            std::mem::swap(&mut row, &mut row_rest);
            if count < 3 || x < 0 {
                continue;
            }

            let (mut span_min, mut span_max) = (at(&buffer, cell + 1)?, at(&buffer, cell + 1)?);
            for i in 1..count {
                let y = at(&buffer, cell + i * 3 + 1)?;
                span_min = min(span_min, y);
                span_max = max(span_max, y);
            }
            span_min -= hf_min.y;
            span_max -= hf_min.y;
            if span_max < 0.0 || span_min > by {
                continue;
            }
            if span_min < 0.0 {
                span_min = 0.0;
            }
            if span_max > by {
                span_max = by;
            }

            let smin = ((span_min * inverse_ch).floor() as i32).clamp(0, MAX_HEIGHT);
            // C#'s Math.Clamp throws for a span at the very top, which has no room above
            if smin == MAX_HEIGHT {
                return Err(Error::invalid_data("A triangle is too high above the bottom of the heightfield."));
            }
            let smax = ((span_max * inverse_ch).ceil() as i32).clamp(smin + 1, MAX_HEIGHT);
            hf.add_span(x, z, Span { smin, smax, area }, flag_merge_threshold)?;
        }
    }
    Ok(())
}

/// Splits a polygon at `offset` along an axis, and gives the number of corners below and above it. Corners on the line
/// are in both.
fn divide_poly(
    buffer: &mut Clipped,
    input: usize,
    count: usize,
    out1: usize,
    out2: usize,
    offset: f32,
    axis: usize,
) -> Result<(usize, usize)> {
    let mut delta = [0f32; 12];
    for i in 0..count {
        *delta.get_mut(i).ok_or_else(overflow)? = offset - at(buffer, input + i * 3 + axis)?;
    }

    let (mut count1, mut count2) = (0, 0);
    let mut b = count.wrapping_sub(1);
    for a in 0..count {
        let d = delta[a];
        if (d >= 0.0) != (delta[b] >= 0.0) {
            let s = delta[b] / (delta[b] - d);
            for k in 0..3 {
                let from = at(buffer, input + b * 3 + k)?;
                let value = from + (at(buffer, input + a * 3 + k)? - from) * s;
                *buffer.get_mut(out1 + count1 * 3 + k).ok_or_else(overflow)? = value;
            }
            copy(buffer, out2 + count2 * 3, out1 + count1 * 3)?;
            count1 += 1;
            count2 += 1;
            // A corner on the line itself is the one just added
            if d > 0.0 {
                copy(buffer, out1 + count1 * 3, input + a * 3)?;
                count1 += 1;
            } else if d < 0.0 {
                copy(buffer, out2 + count2 * 3, input + a * 3)?;
                count2 += 1;
            }
        } else {
            if d >= 0.0 {
                copy(buffer, out1 + count1 * 3, input + a * 3)?;
                count1 += 1;
            }
            if d <= 0.0 || d.is_nan() {
                copy(buffer, out2 + count2 * 3, input + a * 3)?;
                count2 += 1;
            }
        }
        b = a;
    }
    Ok((count1, count2))
}

fn at(buffer: &Clipped, i: usize) -> Result<f32> {
    buffer.get(i).copied().ok_or_else(overflow)
}

/// Copies one value after the other, as C# does: the places can overlap when a polygon has too many corners.
fn copy(buffer: &mut Clipped, to: usize, from: usize) -> Result<()> {
    for k in 0..3 {
        *buffer.get_mut(to + k).ok_or_else(overflow)? = at(buffer, from + k)?;
    }
    Ok(())
}

/// `RcVec3f.Min` and `Max`: the second value where one isn't a number.
fn min3(a: Vector3, b: Vector3) -> Vector3 {
    let min = |a: f32, b: f32| if a < b { a } else { b };
    Vector3::new(min(a.x, b.x), min(a.y, b.y), min(a.z, b.z))
}

fn max3(a: Vector3, b: Vector3) -> Vector3 {
    let max = |a: f32, b: f32| if a > b { a } else { b };
    Vector3::new(max(a.x, b.x), max(a.y, b.y), max(a.z, b.z))
}

/// .NET's `Math.Min` and `Max`: NaN if either value is.
fn min(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else {
        a.min(b)
    }
}

fn max(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else {
        a.max(b)
    }
}
