//! Making collision shapes that the games accept, from points and triangles.
//!
//! - [`convex`] makes convex shapes of hknp files (2014 to 2019).
//! - [`polytope`] and [`mass`] work out what those store besides: which edges meet, and the mass properties.
//! - [`compressed_mesh`] makes the tree and packed triangles of a compressed mesh, and [`mesh_shape`] the shape around it.
//! - [`materials`] names the collision materials.
//! - [`mopp`] writes the code of a MOPP tree, and [`hkp`] puts changed triangles into the shapes of hkp files.
//! - [`primitives`] makes the triangles of simple shapes.

pub mod compressed_mesh;
pub mod convex;
pub mod hkp;
pub mod mass;
pub mod materials;
pub mod mesh_shape;
pub mod mopp;
pub mod polytope;
pub mod primitives;
