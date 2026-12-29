//! Feed collision and blockers to the single-tile DotRecast port. Only collision controls the horizontal bounds.

use super::{geometry::outline, surface::Surface, Polygon};
use crate::nav_model::{NavFaceShape, NavGenParameters};
use crate::nav_rules::NavBlocker;
use sb_io::{Error, Result, Vector3};
use sb_recast::{self as rc, AreaModification, Config, ConvexVolume, Heightfield, PolyMesh, Settings};

fn config(p: &NavGenParameters) -> Config {
    let region = |area: f32| ((area.sqrt() / p.cell_size).round_ties_even() as i32).max(1);
    Config::new(&Settings {
        cell_size: p.cell_size,
        cell_height: p.cell_height,
        agent_max_slope: p.max_slope,
        agent_height: p.agent_height,
        agent_radius: p.agent_radius,
        agent_max_climb: p.max_climb,
        region_min_size: region(p.min_region_area),
        region_merge_size: region(p.merge_region_area),
        edge_max_len: p.max_edge_length,
        edge_max_error: p.max_edge_error,
        verts_per_poly: if p.shape == NavFaceShape::Triangles { 3 } else { p.max_vertices_per_face.clamp(3, 6) },
    })
}

pub(super) fn rasterize(
    collision: &[Vector3],
    blockers: &[Vector3],
    cuts: &[NavBlocker],
    p: &NavGenParameters,
) -> Result<PolyMesh> {
    let config = config(p);
    let mut volumes = Vec::new();
    for cut in cuts {
        let corners = cut.corners();
        let verts = outline(&corners, p.cell_size);
        if verts.len() < 3 {
            continue;
        }
        let (min, max) = rc::bounds(&corners)?;
        volumes.push(ConvexVolume {
            verts,
            hmin: min.y - p.cell_height,
            hmax: max.y + p.cell_height,
            area_mod: AreaModification::NULL,
        });
    }
    let (mut lo, mut hi) = rc::bounds(collision)?;
    for b in blockers {
        if b.x < lo.x || b.x > hi.x || b.z < lo.z || b.z > hi.z {
            continue;
        }
        lo.y = lo.y.min(b.y);
        hi.y = hi.y.max(b.y);
    }
    let size = Heightfield::grid_size(lo, hi, config.cs);
    // Reject unbounded single-tile allocations before compact spans and contour buffers multiply the cell count.
    if size.0 <= 0 || size.1 <= 0 || i64::from(size.0) * i64::from(size.1) > 64_000_000 {
        return Err(Error::invalid_data("Invalid navigation heightfield dimensions"));
    }
    let mut solid = Heightfield::new(size, lo, hi, config.cs, config.ch, 0)?;
    let vertices: Vec<_> = collision.iter().chain(blockers).copied().collect();
    let faces: Vec<_> = (0..vertices.len() as u32 / 3).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect();
    let mut areas =
        rc::mark_walkable_triangles(config.walkable_slope_angle, &vertices, &faces, config.walkable_area_mod)?;
    areas[collision.len() / 3..].fill(rc::NULL_AREA);
    rc::rasterize_triangles(&vertices, &faces, &areas, &mut solid, config.walkable_climb)?;
    rc::build(&volumes, &config, solid)
}

pub(super) fn polygons(poly: &PolyMesh, surface: Option<&Surface>, range: f32) -> (Vec<Polygon>, usize) {
    let mut snapped = 0;
    let points: Vec<_> = poly
        .verts
        .iter()
        .map(|&[x, y, z]| {
            let mut p = Vector3::new(
                poly.bmin.x + x as f32 * poly.cs,
                poly.bmin.y + y as f32 * poly.ch,
                poly.bmin.z + z as f32 * poly.cs,
            );
            if let Some(y) = surface.and_then(|s| s.nearest(p, range)) {
                p.y = y;
                snapped += 1
            }
            p
        })
        .collect();
    let mut polygons = Vec::with_capacity(poly.npolys());
    for f in 0..poly.npolys() {
        let mut corners: Polygon = poly.poly(f).iter().map(|&i| points[i as usize]).collect();
        if corners.len() < 3 {
            continue;
        }
        let mut normal = Vector3::ZERO;
        for pair in corners[1..].windows(2) {
            normal += (pair[0] - corners[0]).cross(pair[1] - corners[0]);
        }
        if normal.y < 0. {
            corners.reverse()
        }
        polygons.push(corners);
    }
    (polygons, snapped)
}
