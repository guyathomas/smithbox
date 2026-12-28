//! Generating navmeshes from collision.
//!
//! [`polygons`] has Recast find where one can walk, and makes that into faces that follow the ground. It does not know of
//! Havok, so the other games' files can be made with it too. [`mesh`](fn@mesh) makes a Havok navmesh of them, [`links`] adds the
//! jumps and falls, and [`file`] puts it into a file. [`regenerate`] does all of it for a whole map.

mod border;
pub mod file;
mod grid;
pub mod links;
mod mesh;
mod polygon;
mod refine;
pub mod regenerate;
mod simplify;

use sb_hkgeom::nav::NavMesh;
use sb_io::{Result, Vector3};
use sb_recast::{AreaModification, Config, ConvexVolume, Heightfield, PolyMesh, Settings, NULL_AREA};

use crate::nav_model::{max, min, EditError, EditResult, NavFaceShape, NavGenParameters, NavMeshExt};
use crate::nav_rules::blocker::NavBlocker;
use crate::nav_rules::user_edges;
pub use grid::{Surface, Triangle};
pub use polygon::Polygon;

/// The faces of a navmesh that isn't made yet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Generated {
    pub polygons: Vec<Polygon>,
    /// The blockers with their margins, that nothing is left in
    pub cuts: Vec<NavBlocker>,
    pub counts: GeneratedCounts,
}

/// What was done while a navmesh was generated, for its report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GeneratedCounts {
    /// Corners put at the height of the collision
    pub snapped: usize,
    /// Corners moved past a ledge
    pub spilled: usize,
    /// Corners moved onto the border with another map
    pub bordered: usize,
    /// Faces that a blocker cut
    pub clipped: usize,
    /// Faces that were split to follow the ground
    pub contoured: usize,
    /// Corners taken out to have fewer faces
    pub simplified: usize,
    /// Edges between triangles that were turned
    pub turned: usize,
    /// Edges that were halved, being too long
    pub halved: usize,
}

const NO_FACES: EditError = EditError::Refused("MAP_Navigation_Generate_Error_Empty");

/// Generates the faces of a navmesh over the triangles of the collision, and none in the blockers.
pub fn polygons(
    triangles: &[Triangle],
    parameters: &NavGenParameters,
    blockers: &[NavBlocker],
) -> EditResult<Generated> {
    if triangles.is_empty() {
        return Err(EditError::Refused("MAP_Navigation_Generate_Error_No_Collision"));
    }
    let p = parameters;
    let cuts: Vec<_> = blockers.iter().map(|blocker| blocker.widened(p.agent_radius, p.max_climb)).collect();
    let mut solids = triangles.to_vec();
    solids.extend(blockers.iter().flat_map(NavBlocker::triangles));
    let walkable = walkable_polygons(&solids, triangles.len(), &cuts, p);
    let walkable = walkable.map_err(|_| EditError::Refused("MAP_Navigation_Generate_Error_Recast"))?;
    if walkable.npolys() == 0 {
        return Err(NO_FACES);
    }

    let mut counts = GeneratedCounts::default();
    let range = p.surface_range();
    let ground = Surface::new(triangles);
    let surface = p.snap_to_collision.then_some(&ground);
    let mut points: Vec<_> = walkable
        .verts
        .iter()
        .map(|&[x, y, z]| {
            let (low, cs, ch) = (walkable.bmin, walkable.cs, walkable.ch);
            Vector3::new(low.x + x as f32 * cs, low.y + y as f32 * ch, low.z + z as f32 * cs)
        })
        .collect();
    if let Some(surface) = surface {
        for point in &mut points {
            if let Some(y) = surface.nearest(*point, range) {
                point.y = y;
                counts.snapped += 1;
            }
        }
    }
    let mut polygons = facing_up(&walkable, &points);

    let is_triangles = p.shape == NavFaceShape::Triangles;
    if is_triangles {
        (polygons, [counts.halved, counts.turned]) = refine::refine(polygons, surface, p);
    } else if p.face_size > 0.0 {
        polygons = polygon::split_by_grid(&polygons, max(0.25, p.face_size));
        if let Some(surface) = surface {
            for corner in polygons.iter_mut().flatten() {
                *corner = surface.drop_onto(*corner, range);
            }
        }
    }
    if let Some(surface) = surface.filter(|_| p.contour_error > 0.0) {
        (polygons, counts.contoured) = refine::follow_ground(polygons, surface, p);
        if is_triangles && counts.contoured > 0 {
            // Faces that were split around their centres are slivers
            let turned;
            (polygons, turned) = refine::flip(&refine::triangulate(polygons), Some(surface), p);
            counts.turned += turned;
        }
    }
    // Before the cut, so that a blocker still cuts what goes past a ledge
    if p.spill > 0.0 {
        (polygons, counts.spilled) = border::spill_over_ledges(polygons, &ground, &solids, p);
    }
    if !p.borders.is_empty() {
        (polygons, counts.bordered) = border::snap_to_borders(polygons, p);
    }
    // The last step that moves anything, so that nothing goes back into a box
    for cut in &cuts {
        polygons = cut_out(polygons, cut, &mut counts.clipped);
    }
    if is_triangles {
        polygons = refine::triangulate(polygons);
    }
    if p.simplify && !polygons.is_empty() {
        let turned;
        (polygons, [counts.simplified, turned]) = simplify::simplify(&polygons, &ground, p);
        counts.turned += turned;
    }
    if polygons.is_empty() {
        return Err(NO_FACES);
    }
    Ok(Generated { polygons, cuts, counts })
}

/// Runs Recast. The first `walkable` triangles are the collision and the others those of blockers, which nothing walks on.
fn walkable_polygons(
    solids: &[Triangle],
    walkable: usize,
    cuts: &[NavBlocker],
    parameters: &NavGenParameters,
) -> Result<PolyMesh> {
    let p = parameters;
    let vertices = solids.concat();
    let faces: Vec<_> = (0..solids.len() as u32).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect();
    let volumes = cuts.iter().filter_map(|cut| {
        let corners = cut.corners();
        let outline = polygon::outline(&corners, p.cell_size);
        let heights = || corners.iter().map(|corner| corner.y);
        (outline.len() >= 3).then(|| ConvexVolume {
            verts: outline.iter().map(|at| Vector3::new(at.x, 0.0, at.y)).collect(),
            hmin: heights().fold(f32::INFINITY, min) - p.cell_height,
            hmax: heights().fold(f32::NEG_INFINITY, max) + p.cell_height,
            area_mod: AreaModification::NULL,
        })
    });
    let volumes: Vec<_> = volumes.collect();
    let cells = |area: f32| ((area.sqrt() / p.cell_size).round_ties_even() as i32).max(1);
    let config = Config::new(&Settings {
        cell_size: p.cell_size,
        cell_height: p.cell_height,
        agent_max_slope: p.max_slope,
        agent_height: p.agent_height,
        agent_radius: p.agent_radius,
        agent_max_climb: p.max_climb,
        region_min_size: cells(p.min_region_area),
        region_merge_size: cells(p.merge_region_area),
        edge_max_len: p.max_edge_length,
        edge_max_error: p.max_edge_error,
        verts_per_poly: if p.shape == NavFaceShape::Triangles { 3 } else { p.max_vertices_per_face.clamp(3, 6) },
    });

    // Around the collision, with room above and below for blockers
    let (floor, blockers) = vertices.split_at(walkable * 3);
    let (mut low, mut high) = sb_recast::bounds(floor)?;
    for corner in blockers {
        if !(corner.x < low.x || corner.x > high.x || corner.z < low.z || corner.z > high.z) {
            low.y = min(low.y, corner.y);
            high.y = max(high.y, corner.y);
        }
    }
    let size = Heightfield::grid_size(low, high, config.cs);
    let mut solid = Heightfield::new(size, low, high, config.cs, config.ch, 0)?;
    let mut areas = sb_recast::mark_walkable_triangles(
        config.walkable_slope_angle,
        &vertices,
        &faces[..walkable],
        config.walkable_area_mod,
    )?;
    areas.resize(faces.len(), NULL_AREA);
    sb_recast::rasterize_triangles(&vertices, &faces, &areas, &mut solid, config.walkable_climb)?;
    sb_recast::build(&volumes, &config, solid)
}

/// The polygons that Recast found, wound so that their normals point up.
fn facing_up(mesh: &PolyMesh, points: &[Vector3]) -> Vec<Polygon> {
    let polygons = (0..mesh.npolys()).filter_map(|i| {
        let mut corners: Polygon = mesh.poly(i).iter().map(|&v| points[v as usize]).collect();
        let (&first, others) = corners.split_first().filter(|(_, others)| others.len() >= 2)?;
        let normal = others.windows(2).fold(Vector3::ZERO, |sum, pair| sum + (pair[0] - first).cross(pair[1] - first));
        if normal.y < 0.0 {
            corners.reverse();
        }
        Some(corners)
    });
    polygons.collect()
}

/// Cuts a box out of the polygons, and counts those it touches.
fn cut_out(polygons: Vec<Polygon>, cut: &NavBlocker, clipped: &mut usize) -> Vec<Polygon> {
    let mut result = Vec::with_capacity(polygons.len());
    for polygon in polygons {
        match cut.outside(&polygon) {
            None if polygon::area(&polygon) > 1e-4 => result.push(polygon),
            None => (),
            Some(pieces) => {
                *clipped += 1;
                // A piece of a face that isn't flat can bend in
                for piece in pieces.into_iter().filter(|piece| piece.len() >= 3 && polygon::area(piece) > 1e-4) {
                    polygon::push_convex(&mut result, piece);
                }
            }
        }
    }
    result
}

/// A generated navmesh.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedMesh {
    pub mesh: NavMesh,
    pub counts: GeneratedCounts,
    /// Vertices and centres of faces that are in a blocker. There should be none
    pub in_blockers: usize,
    /// Faces that had to be left out, being upside down
    pub left_out: usize,
    pub jumps: usize,
    pub falls: usize,
}

/// Generates a navmesh. What says nothing about its shape is taken from a navmesh of the game, if there is one.
pub fn mesh(
    triangles: &[Triangle],
    parameters: &NavGenParameters,
    template: Option<&NavMesh>,
    blockers: &[NavBlocker],
) -> EditResult<GeneratedMesh> {
    let Generated { polygons, cuts, counts } = polygons(triangles, parameters, blockers)?;
    let only_triangles = parameters.triangles_only || parameters.shape == NavFaceShape::Triangles;
    let (mut mesh, left_out) = mesh::build(&polygons, template, only_triangles);

    let is_in = |at: Vector3| cuts.iter().any(|cut| cut.contains(at, -0.01));
    let mut in_blockers = mesh.vertices.iter().filter(|vertex| is_in(vertex.xyz())).count();
    for f in 0..mesh.faces.len() {
        in_blockers += usize::from(is_in(mesh.face_centre(f)?));
    }
    let (mut jumps, mut falls) = (0, 0);
    if parameters.links {
        let mut solids = triangles.to_vec();
        solids.extend(blockers.iter().flat_map(NavBlocker::triangles));
        let found = links::find(&mesh, &solids, parameters)?;
        if !found.links.is_empty() && user_edges::add_all(&mut mesh, false, &found.links).is_ok() {
            (jumps, falls) = (found.jumps, found.falls);
        }
    }
    Ok(GeneratedMesh { mesh, counts, in_blockers, left_out, jumps, falls })
}
