//! The triangles of simple flat shapes about the origin, in the XZ plane (`HavokShapeGenerator`).
//!
//! Each gives its vertices and the indices of its triangles. They face down: turn them with [`flip_winding`] for ground
//! to stand on.

use std::f32::consts::PI;

use sb_io::{Error, Result, Vector3};

pub type Triangles = (Vec<Vector3>, Vec<[i32; 3]>);

/// A rectangle, `width` along X and `length` along Z. The editor starts with 1 for both.
pub fn square(width: f32, length: f32) -> Result<Triangles> {
    check_size("width", width)?;
    check_size("length", length)?;
    let (x, z) = (width * 0.5, length * 0.5);
    let vertices = [(-x, -z), (x, -z), (x, z), (-x, z)].map(|(x, z)| Vector3::new(x, 0.0, z));
    Ok((vertices.to_vec(), vec![[0, 1, 2], [0, 2, 3]]))
}

/// An equilateral triangle with one corner towards +Z. The size is how far the corners are from the centre: the editor
/// starts with 1.
pub fn triangle(size: f32) -> Result<Triangles> {
    check_size("size", size)?;
    let corner = |i: u8| on_circle(size, PI / 2.0 + f32::from(i) * (2.0 * PI / 3.0));
    Ok(([0, 1, 2].map(corner).to_vec(), vec![[0, 1, 2]]))
}

/// A circle of at least 3 segments, as a fan around its centre. The editor starts with a radius of 1 and 24 segments.
pub fn circle(radius: f32, segments: u32) -> Result<Triangles> {
    check_size("radius", radius)?;
    if segments < 3 {
        return Err(Error::invalid_operation("A circle needs at least 3 segments."));
    }
    fan(radius, segments, 2.0 * PI / segments as f32, true)
}

/// The half of a circle towards +Z, of at least 1 segment. The editor starts with a radius of 1 and 24 segments.
pub fn semi_circle(radius: f32, segments: u32) -> Result<Triangles> {
    check_size("radius", radius)?;
    if segments < 1 {
        return Err(Error::invalid_operation("A half circle needs at least 1 segment."));
    }
    fan(radius, segments, PI / segments as f32, false)
}

/// Triangles from the origin to an arc. In a closed one, the last ends on the arc's first point.
fn fan(radius: f32, segments: u32, step: f32, closed: bool) -> Result<Triangles> {
    let too_many = || Error::invalid_operation("The shape has too many segments.");
    // C# makes a list of all indices, which an int must be able to count
    let count = i32::try_from(segments).ok().filter(|count| count.checked_mul(3).is_some()).ok_or_else(too_many)?;
    let points = if closed { count } else { count + 1 };
    let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
    vertices.try_reserve_exact(points as usize + 1).map_err(|_| too_many())?;
    triangles.try_reserve_exact(count as usize).map_err(|_| too_many())?;
    vertices.push(Vector3::ZERO);
    vertices.extend((0..points).map(|i| on_circle(radius, i as f32 * step)));
    triangles.extend((0..count).map(|i| [0, 1 + i, 1 + (i + 1) % points]));
    Ok((vertices, triangles))
}

fn on_circle(radius: f32, angle: f32) -> Vector3 {
    Vector3::new(radius * angle.cos(), 0.0, radius * angle.sin())
}

fn check_size(name: &str, size: f32) -> Result<()> {
    if size <= 0.0 {
        return Err(Error::invalid_operation(format!("The shape's {name} must be more than 0.")));
    }
    Ok(())
}

/// Makes every triangle face the other way.
pub fn flip_winding(triangles: &mut [[i32; 3]]) {
    triangles.iter_mut().for_each(|corners| corners.swap(1, 2));
}
