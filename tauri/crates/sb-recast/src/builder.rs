use crate::{
    build_contours, build_distance_field, build_poly_mesh, build_regions, erode_walkable_area, filter_ledge_spans,
    filter_low_hanging_walkable_obstacles, filter_walkable_low_height_spans, mark_convex_poly_area, CompactHeightfield,
    Config, ConvexVolume, Heightfield, PolyMesh,
};
use sb_io::Result;

/// `RcBuilder.Build` for watershed regions and no detail mesh: the polygons of what can be walked on in a heightfield,
/// after the areas inside the volumes were changed.
pub fn build(volumes: &[ConvexVolume], config: &Config, mut solid: Heightfield) -> Result<PolyMesh> {
    if config.filter_low_hanging_obstacles {
        filter_low_hanging_walkable_obstacles(config.walkable_climb, &mut solid);
    }
    if config.filter_ledge_spans {
        filter_ledge_spans(config.walkable_height, config.walkable_climb, &mut solid);
    }
    if config.filter_walkable_low_height_spans {
        filter_walkable_low_height_spans(config.walkable_height, &mut solid);
    }

    let mut compact = CompactHeightfield::new(config.walkable_height, config.walkable_climb, &solid)?;
    drop(solid);
    erode_walkable_area(config.walkable_radius, &mut compact)?;
    for volume in volumes {
        mark_convex_poly_area(&volume.verts, volume.hmin, volume.hmax, volume.area_mod, &mut compact)?;
    }
    build_distance_field(&mut compact)?;
    build_regions(&mut compact, config.min_region_area, config.merge_region_area)?;
    let contours = build_contours(&compact, config.max_simplification_error, config.max_edge_len)?;
    drop(compact);
    build_poly_mesh(&contours, config.max_verts_per_poly)
}
