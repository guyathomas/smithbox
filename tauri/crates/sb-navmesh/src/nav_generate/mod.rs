//! Build walkable surfaces from collision. The polygon pipeline feeds all three mesh families. Havok files
//! additionally need welded topology, optional user links and the tree or cost graph from a game-specific template.

mod boundary;
mod build;
mod contour;
mod file;
mod geometry;
pub mod links;
pub mod ngp;
mod recast;
pub mod regenerate;
mod simplify;
mod surface;
mod triangles;

use crate::nav_model::{EditError, EditResult, NavFaceShape, NavGenParameters, NavMeshExt};
use crate::nav_rules::{
    user_edges::{self, MeshState},
    NavBlocker,
};
pub use file::{build_file, find_template};
use sb_hkgeom::nav::NavMesh;
use sb_io::{Error, Result, Vector3};
use surface::Surface;

pub type Polygon = Vec<Vector3>;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerateStats {
    pub input_triangles: usize,
    pub snapped_vertices: usize,
    pub spilled_vertices: usize,
    pub border_vertices: usize,
    pub clipped_faces: usize,
    pub contoured_faces: usize,
    pub simplified_vertices: usize,
    pub flipped_edges: usize,
    pub refined_edges: usize,
    pub inside_cut: usize,
    pub dropped_faces: usize,
    pub jump_links: usize,
    pub fall_links: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedPolygons {
    pub polygons: Vec<Polygon>,
    pub cuts: Vec<NavBlocker>,
    pub blocker_triangles: Vec<Vector3>,
    pub stats: GenerateStats,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedMesh {
    pub mesh: NavMesh,
    pub stats: GenerateStats,
}

const NO_COLLISION: EditError = EditError::Refused("MAP_Navigation_Generate_Error_No_Collision");
const RECAST: EditError = EditError::Refused("MAP_Navigation_Generate_Error_Recast");
const EMPTY: EditError = EditError::Refused("MAP_Navigation_Generate_Error_Empty");

fn finite(v: Vector3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

/// Havok packs the index into 22 bits. Check while subdividing so a bad size cannot cause unbounded growth.
fn check_count(n: usize) -> Result<()> {
    if n > 1 << 22 {
        Err(Error::invalid_data("Navigation mesh exceeds packed index range"))
    } else {
        Ok(())
    }
}

fn valid(p: &NavGenParameters) -> bool {
    [
        p.cell_size,
        p.cell_height,
        p.max_slope,
        p.agent_height,
        p.agent_radius,
        p.max_climb,
        p.min_region_area,
        p.merge_region_area,
        p.max_edge_length,
        p.max_edge_error,
        p.face_size,
        p.triangle_edge,
        p.contour_error,
        p.contour_min_edge,
        p.simplify_error,
        p.spill,
        p.jump_height,
        p.fall_height,
        p.link_reach,
    ]
    .into_iter()
    .all(f32::is_finite)
        && p.cell_size > 0.
        && p.cell_height > 0.
        && p.agent_height >= 0.
        && p.agent_radius >= 0.
        && p.max_climb >= 0.
        && p.agent_height / p.cell_height < 65536.
        && p.max_climb / p.cell_height < 65536.
        && p.agent_radius / p.cell_size < 65536.
        && p.borders.iter().all(|&(a, b)| finite(a) && finite(b))
}

fn clip(polygons: Vec<Polygon>, cut: &NavBlocker, stats: &mut GenerateStats) -> Result<Vec<Polygon>> {
    let mut next = Vec::with_capacity(polygons.len());
    for face in polygons {
        let Some(pieces) = cut.clip(&face) else {
            if face.len() >= 3 && geometry::area(&face) > 1e-4 {
                next.push(face)
            }
            continue;
        };
        stats.clipped_faces += 1;
        for part in pieces {
            if part.len() < 3 || geometry::area(&part) <= 1e-4 {
                continue;
            }
            if geometry::convex(&part) {
                next.push(part)
            } else {
                next.extend(geometry::ear_clip(part))
            }
        }
        check_count(next.len())?;
    }
    Ok(next)
}

/// Inputs are unindexed triangles in mesh space. Each blocker contributes solid triangles and a widened exclusion.
pub fn generate_polygons(
    collision: &[Vector3],
    p: &NavGenParameters,
    blockers: &[NavBlocker],
) -> EditResult<GeneratedPolygons> {
    if collision.len() < 3 {
        return Err(NO_COLLISION);
    }
    let collision = &collision[..collision.len() / 3 * 3];
    if !valid(p) || !collision.iter().copied().all(finite) {
        return Err(RECAST);
    }
    let cuts: Vec<_> = blockers.iter().map(|b| b.widened(p.agent_radius, p.max_climb)).collect();
    let blocker_triangles: Vec<_> = blockers.iter().flat_map(NavBlocker::triangles).collect();
    if !blocker_triangles.iter().copied().all(finite) || !cuts.iter().flat_map(NavBlocker::corners).all(finite) {
        return Err(RECAST);
    }
    let poly = recast::rasterize(collision, &blocker_triangles, &cuts, p).map_err(|_| RECAST)?;
    if poly.npolys() == 0 {
        return Err(EMPTY);
    }
    let range = p.max_climb + 2. * p.cell_height;
    let grid = std::cell::OnceCell::new();
    let snap = p.snap_to_collision.then(|| grid.get_or_init(|| Surface::new(collision)));
    let (mut polygons, snapped_vertices) = recast::polygons(&poly, snap, range);
    let mut stats = GenerateStats { input_triangles: collision.len() / 3, snapped_vertices, ..Default::default() };
    let triangles = p.shape == NavFaceShape::Triangles;
    if triangles {
        polygons = triangles::refine(polygons, snap, p, &mut stats)?;
    } else if p.face_size > 0. {
        polygons = geometry::split_by_grid(polygons, p.face_size.max(0.25))?;
        if let Some(surface) = snap {
            for v in polygons.iter_mut().flatten() {
                *v = surface.snap(*v, range)
            }
        }
    }
    if let Some(surface) = snap.filter(|_| p.contour_error > 0.) {
        polygons = contour::run(polygons, surface, p, &mut stats)?;
        if triangles && stats.contoured_faces > 0 {
            polygons = triangles::flip(triangles::triangulate(polygons), snap, p, &mut stats);
        }
    }
    if p.spill > 0. {
        let surface = grid.get_or_init(|| Surface::new(collision));
        let solids = [collision, &blocker_triangles].concat();
        polygons = boundary::spill(polygons, surface, &solids, p, &mut stats);
    }
    if !p.borders.is_empty() {
        polygons = boundary::borders(polygons, p, &mut stats)
    }
    for cut in &cuts {
        polygons = clip(polygons, cut, &mut stats)?
    }
    if triangles {
        polygons = triangles::triangulate(polygons)
    }
    if p.simplify && !polygons.is_empty() {
        let surface = grid.get_or_init(|| Surface::new(collision));
        polygons = simplify::run(polygons, surface, p, &mut stats);
    }
    if polygons.is_empty() {
        return Err(EMPTY);
    }
    check_count(polygons.len())?;
    Ok(GeneratedPolygons { polygons, cuts, blocker_triangles, stats })
}

/// Build Havok topology, including optional jump and fall edges, before writing to a template document.
pub fn generate(
    collision: &[Vector3],
    p: &NavGenParameters,
    template: Option<&NavMesh>,
    blockers: &[NavBlocker],
) -> EditResult<GeneratedMesh> {
    let GeneratedPolygons { polygons, cuts, blocker_triangles, mut stats } = generate_polygons(collision, p, blockers)?;
    let triangles = p.triangles_only || p.shape == NavFaceShape::Triangles;
    let (mut mesh, dropped) = build::mesh(polygons, template, triangles)?;
    stats.dropped_faces = dropped;
    if !cuts.is_empty() {
        let inside = |q| cuts.iter().any(|cut| cut.contains(q, -0.01));
        stats.inside_cut = mesh.vertices.iter().filter(|v| inside(v.xyz())).count();
        for f in 0..mesh.faces.len() {
            stats.inside_cut += usize::from(inside(mesh.face_centre(f)?))
        }
    }
    if p.links {
        let solids = [&collision[..collision.len() / 3 * 3], &blocker_triangles].concat();
        let found = links::find(&mesh, &solids, p)?;
        if !found.links.is_empty() {
            let mut state = MeshState { mesh, caches: Vec::new() };
            user_edges::add_all(&mut state, &found.links)?;
            stats.jump_links = found.jumps;
            stats.fall_links = found.falls;
            mesh = state.mesh;
        }
    }
    Ok(GeneratedMesh { mesh, stats })
}
