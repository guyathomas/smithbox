//! Walkable polygons from triangles: a port of DotRecast.Recast 2026.3.1, the library the C# application generates
//! navmeshes with. Only what `NavigationGenerator` runs: one heightfield without tiles, watershed regions, no detail
//! mesh.
//!
//! The steps, in order: [`mark_walkable_triangles`], [`rasterize_triangles`] into a [`Heightfield`], then [`build`],
//! which runs the rest and returns a [`PolyMesh`]. Each step is public too, so tests can compare them one by one.
//!
//! The result is the same as the C#'s down to the order of vertices and polygons, which later steps build on. For that
//! the arithmetic is the C#'s: `f32` in the same order, integers that wrap, and .NET's unstable sort. Where the C#
//! throws, these functions return an error.
//!
//! This is an altered version of DotRecast, which is a port of Recast. Used under the zlib license, see LICENSE.txt.

mod areas;
mod builder;
mod compact;
mod config;
mod contours;
mod filters;
mod heightfield;
mod mesh;
mod rasterize;
mod regions;
mod sort;

pub use areas::{erode_walkable_area, mark_convex_poly_area};
pub use builder::build;
pub use compact::{CompactHeightfield, CompactSpan, NOT_CONNECTED};
pub use config::{AreaModification, Config, ConvexVolume, Settings};
pub use contours::{build_contours, Contour, ContourSet, AREA_BORDER, BORDER_VERTEX};
pub use filters::{filter_ledge_spans, filter_low_hanging_walkable_obstacles, filter_walkable_low_height_spans};
pub use heightfield::{Column, Heightfield, Span};
pub use mesh::{build_poly_mesh, PolyMesh, MESH_NULL_IDX};
pub use rasterize::{bounds, mark_walkable_triangles, rasterize_triangles};
pub use regions::{build_distance_field, build_regions};
pub use sort::sort_unstable_dotnet;

use sb_io::{Error, Result};

/// The area of what can't be walked on.
pub const NULL_AREA: i32 = 0;

/// The area of what can.
pub const WALKABLE_AREA: i32 = 63;

/// Set in the region of a span on the heightfield's border.
pub const BORDER_REG: i32 = 0x8000;

/// The highest a span can be.
pub(crate) const MAX_HEIGHT: i32 = 0xFFFFF;

/// The step to the neighbour in a direction: left, up, right, down.
pub(crate) const DIR_OFFSET_X: [i32; 4] = [-1, 0, 1, 0];
pub(crate) const DIR_OFFSET_Z: [i32; 4] = [0, 1, 0, -1];

/// The longest array C# can have.
pub(crate) const MAX_ARRAY: usize = 0x7FFF_FFC7;

/// An array, or an error where the memory isn't there: one stray vertex makes a heightfield of any size. Zeros come from
/// the system without being written, so an empty heightfield takes next to no memory, as in C#.
pub(crate) fn filled<T: Clone>(value: T, length: usize) -> Result<Vec<T>> {
    let mut probe = Vec::<T>::new();
    probe.try_reserve_exact(length).map_err(|_| out_of_memory())?;
    // Without this the compiler leaves the unused probe out
    drop(std::hint::black_box(probe));
    Ok(vec![value; length])
}

pub(crate) fn push<T>(items: &mut Vec<T>, item: T) -> Result<()> {
    items.try_reserve(1).map_err(|_| out_of_memory())?;
    items.push(item);
    Ok(())
}

pub(crate) fn out_of_memory() -> Error {
    Error::invalid_data("The heightfield is too large for the memory.")
}
