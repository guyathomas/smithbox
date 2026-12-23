//! The geometry in Havok files, for every SDK alike: what collision shapes look like as triangles, and navigation
//! meshes as plain structs to edit and write back.
//!
//! - [`shapes`] reads a shape object into a [`Shape`](shapes::Shape), whatever SDK it is from.
//! - [`collision`] finds the bodies of a file and turns their shapes into triangles.
//! - [`hull`] makes the convex hull of points.
//! - [`nav`] reads and writes navigation meshes, their face trees, clearance caches, user edges and cost graphs.
//!
//! ```
//! use sb_havok::{profile, HavokDocument};
//!
//! fn triangle_count(data: &[u8]) -> sb_io::Result<usize> {
//!     let document = HavokDocument::read(data, &profile::ER, None)?;
//!     let collision = sb_hkgeom::collision::submeshes(&document.objects);
//!     Ok(collision.meshes.iter().map(|mesh| mesh.len() / 3).sum())
//! }
//! ```

pub mod collision;
pub mod hull;
pub mod nav;
pub mod shapes;

use sb_havok::{ObjectGraph, ObjectId, Record};
use sb_io::{Error, Result};

/// The object an id refers to, or an error if there is none.
fn object(graph: &ObjectGraph, id: ObjectId) -> Result<&Record> {
    graph.get(id).ok_or_else(|| Error::invalid_operation(format!("The file has no object {}.", id.0)))
}

fn object_mut(graph: &mut ObjectGraph, id: ObjectId) -> Result<&mut Record> {
    graph.get_mut(id).ok_or_else(|| Error::invalid_operation(format!("The file has no object {}.", id.0)))
}
