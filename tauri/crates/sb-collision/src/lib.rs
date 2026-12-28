//! The geometry behind collision editing, for every game alike.
//!
//! - [`mesh`] has a body's collision as vertices to move and triangles to repaint.
//! - [`brush`] picks, moves and repaints placed collision bodies.
//! - [`shapes`] tells what a body's shape is, and makes new ones in its place.
//! - [`subtract`] cuts a box out of a mesh, and [`simplify`] reduces the detail of one.
//! - [`plane`] fits a plane to points, for the Smooth brushes.
//! - [`fall_walls`] finds where fall protection walls go, and [`fall_shapes`] makes the bodies of them.
//! - [`flver`] reads the triangles of a model to make collision of, and [`weld`] makes one mesh of them.
//! - [`naming`] has how each game names collision files, bodies and parts.
//!
//! Meshes are vertices with triangles of three indices each, and a collision material per triangle.

pub mod brush;
pub mod fall_shapes;
pub mod fall_walls;
pub mod flver;
pub mod mesh;
pub mod naming;
pub mod plane;
pub mod shapes;
pub mod simplify;
pub mod subtract;
pub mod weld;
pub mod world;

use std::cmp::Ordering;

use sb_io::{Error, Result, Vector3};

/// The order .NET sorts floats in: NaN comes before everything else.
fn compare(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()))
}

/// A triangle's corners as indices into a mesh of so many vertices, or an error if one isn't in it.
fn corners(triangle: [i32; 3], vertex_count: usize) -> Result<[usize; 3]> {
    let corners = triangle.map(|index| usize::try_from(index).unwrap_or(usize::MAX));
    if corners.iter().any(|&corner| corner >= vertex_count) {
        return Err(Error::invalid_data(format!("The triangle {triangle:?} isn't among {vertex_count} vertices.")));
    }
    Ok(corners)
}

/// The vertices that triangles use, in the order of their first use, and the triangles as indices into those.
fn pack(
    triangles: impl Iterator<Item = [usize; 3]>,
    vertex_count: usize,
    position: impl Fn(usize) -> Vector3,
) -> (Vec<Vector3>, Vec<[i32; 3]>) {
    let mut vertices = Vec::new();
    let mut places = vec![None; vertex_count];
    let mut place = |vertex: usize| {
        *places[vertex].get_or_insert_with(|| {
            vertices.push(position(vertex));
            vertices.len() as i32 - 1
        })
    };
    let triangles = triangles.map(|triangle| triangle.map(&mut place)).collect();
    (vertices, triangles)
}
