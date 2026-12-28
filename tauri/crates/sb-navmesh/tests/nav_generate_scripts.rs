//! Compares generated navmeshes with the Navigation tool's (tauri/parity, MaptoolsNavGenerateScripts.cs).

mod common;

use std::collections::BTreeMap;

use common::*;
use sb_hkgeom::nav::NavMesh;
use sb_io::{Vector3, Vector4};
use sb_navmesh::nav_generate;
use sb_navmesh::nav_generate::regenerate::{self, Input, SetReport};
use sb_navmesh::nav_model::{
    entry_to_map, EditError, NavFaceShape, NavGenParameters, NavMeshExt, NavigationMap, NavmeshSet,
};
use sb_navmesh::nav_rules::NavBlocker;
use serde_json::{json, Value};

const WORLD_NAMES: [&str; 8] = ["er", "er_tile", "nr", "db_nt", "ac6", "ds3", "bb", "sdt"];

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The settings of the n set with some changed.
fn parameters(changes: &Value, links: bool) -> NavGenParameters {
    let mut p = NavGenParameters { links, ..NavGenParameters::default_n() };
    for (name, value) in changes.as_object().unwrap() {
        let number = value.as_f64().unwrap_or_default() as f32;
        let is_on = value == true;
        match name.as_str() {
            "CellSize" => p.cell_size = number,
            "CellHeight" => p.cell_height = number,
            "MaxSlope" => p.max_slope = number,
            "AgentHeight" => p.agent_height = number,
            "AgentRadius" => p.agent_radius = number,
            "MaxClimb" => p.max_climb = number,
            "MinRegionArea" => p.min_region_area = number,
            "MergeRegionArea" => p.merge_region_area = number,
            "MaxEdgeLength" => p.max_edge_length = number,
            "MaxEdgeError" => p.max_edge_error = number,
            "MaxVerticesPerFace" => p.max_vertices_per_face = number as i32,
            "SnapToCollision" => p.snap_to_collision = is_on,
            "FaceSize" => p.face_size = number,
            "Shape" => p.shape = NavFaceShape::Triangles,
            "TriangleEdge" => p.triangle_edge = number,
            "ContourError" => p.contour_error = number,
            "ContourMinEdge" => p.contour_min_edge = number,
            "Simplify" => p.simplify = is_on,
            "SimplifyError" => p.simplify_error = number,
            "TrianglesOnly" => p.triangles_only = is_on,
            "Spill" => p.spill = number,
            "Links" => p.links = is_on,
            "JumpHeight" => p.jump_height = number,
            "FallHeight" => p.fall_height = number,
            "LinkReach" => p.link_reach = number,
            name => panic!("{name}"),
        }
    }
    p
}

/// A box from its first corner and those next to it.
fn boxed(corners: &Value) -> NavBlocker {
    let at = |i: usize| point(&corners[i]);
    let [origin, x, y, z] = [at(0), at(1), at(2), at(3)];
    let [x, y, z] = [x - origin, y - origin, z - origin];
    NavBlocker { origin, axes: [x, y, z] }
}

fn whole(value: &Value) -> i64 {
    value.as_i64().unwrap()
}

fn ground(line: &Value) -> Vec<Vector3> {
    let size = whole(&line["Size"]) as usize;
    let cell = line["Cell"].as_f64().unwrap() as f32;
    let at = |x: usize, z: usize| {
        let height = line["Heights"][z * (size + 1) + x].as_i64()?;
        Some(Vector3::new(x as f32 * cell, height as f32 / 10.0, z as f32 * cell))
    };
    let mut triangles = Vec::new();
    for i in 0..size * size {
        let (x, z) = (i % size, i / size);
        if let (Some(a), Some(b), Some(c), Some(d)) = (at(x, z), at(x + 1, z), at(x + 1, z + 1), at(x, z + 1)) {
            triangles.extend([a, c, b, a, d, c]);
        }
    }
    triangles.extend(list(&line["Boxes"]).iter().flat_map(|corners| boxed(corners).triangles()));
    triangles
}

fn int(hash: Hash, value: i32) -> Hash {
    hash.bytes(&value.to_le_bytes())
}

fn vector(hash: Hash, v: Vector4) -> Hash {
    hash.point(v.xyz()).bytes(&v.w.to_le_bytes())
}

fn mesh_hash(mesh: &NavMesh) -> String {
    let mut hash = mesh.vertices.iter().copied().fold(Hash::new(), vector);
    for e in &mesh.edges {
        let ints = [e.a, e.b, e.opposite_edge as i32, e.opposite_face as i32, i32::from(e.flags)];
        hash = ints.into_iter().fold(hash, int);
    }
    for f in &mesh.faces {
        let users = [f.start_user_edge_index, i32::from(f.num_user_edges), i32::from(f.cluster_index)];
        hash = [f.start_edge_index, i32::from(f.num_edges)].into_iter().chain(users).fold(hash, int);
    }
    hash = mesh.face_data.iter().chain(&mesh.edge_data).copied().fold(hash, int);
    hash = [mesh.aabb.min, mesh.aabb.max].into_iter().fold(hash, vector);
    hash = [mesh.face_data_striding, mesh.edge_data_striding].into_iter().fold(hash, int);
    hash.bytes(&mesh.erosion_radius.to_le_bytes()).to_string()
}

fn error<T>(result: &Result<T, EditError>) -> Value {
    match result {
        Ok(_) => Value::Null,
        Err(EditError::Refused(why)) => json!(why),
        Err(error) => panic!("{error:?}"),
    }
}

fn check_grounds(world: &str) {
    let map = common::world(world);
    let template = nav_generate::find_template(&map).unwrap();
    let id = template.objects.objects_of("hkaiNavMesh").next().unwrap().0;
    let template_mesh = NavMesh::read(&template.objects, id).unwrap();
    for (i, line) in lines(&format!("nav_generate/{world}.grounds.jsonl")).iter().enumerate() {
        let triangles = ground(line);
        let mut p = parameters(&line["Parameters"], false);
        p.borders = list(&line["Borders"]).iter().map(|ends| (point(&ends[0]), point(&ends[1]))).collect();
        let blockers: Vec<_> = list(&line["Blockers"]).iter().map(boxed).collect();

        let polygons = nav_generate::generate_polygons(&triangles, &p, &blockers);
        assert_eq!(error(&polygons), line["Error"], "{world} {i}: {line}");
        let Ok(generated) = polygons else { continue };
        let c = generated.stats;
        let counts = [
            c.snapped_vertices,
            c.spilled_vertices,
            c.border_vertices,
            c.clipped_faces,
            c.contoured_faces,
            c.simplified_vertices,
            c.flipped_edges,
            c.refined_edges,
        ];
        assert_eq!(json!(counts), line["Counts"], "{world} {i}: {line}");
        let hash = generated.polygons.iter().fold(Hash::new(), |hash, polygon| {
            polygon.iter().copied().fold(int(hash, polygon.len() as i32), Hash::point)
        });
        assert_eq!(json!(generated.polygons.len()), line["Polygons"], "{world} {i}: {line}");
        assert_eq!(json!(hash.to_string()), line["PolygonHash"], "{world} {i}: {line}");

        let made = nav_generate::generate(&triangles, &p, Some(&template_mesh), &blockers).unwrap();
        let mesh = &made.mesh;
        let numbers = [made.stats.inside_cut, made.stats.dropped_faces, made.stats.jump_links, made.stats.fall_links];
        assert_eq!(json!(numbers), line["Made"], "{world} {i}: {line}");
        assert_eq!(json!([mesh.faces.len(), mesh.edges.len()]), json!([line["Faces"], line["Edges"]]), "{world} {i}");
        assert_eq!(json!(mesh_hash(mesh)), line["MeshHash"], "{world} {i}: {line}");
        let document = nav_generate::build_file(template, mesh).unwrap().unwrap();
        assert_eq!(json!(document_hash(&document)), line["File"], "{world} {i}: {line}");
    }
}

/// The collision of the parts of a map: the faces of its navmeshes, some of which moved or went.
fn regen_input(map: &NavigationMap, line: &Value) -> Input {
    let flag = |i: usize| line["Flags"][i] == true;
    let mut input = Input {
        seeds: list(&line["Seeds"]).iter().map(point).collect(),
        n: parameters(&line["N"], false),
        o: parameters(&line["O"], false),
        seed_from_current: flag(0),
        keep_face_data: flag(1),
        derive_face_data: flag(2),
        keep_models: flag(3),
        reach_over_links: flag(4),
        keep_links: flag(5),
        stitch_neighbours: flag(6),
        snap_borders: flag(7),
        current_face_height: line["CurrentFaceHeight"].as_f64().unwrap() as f32,
        ..Input::default()
    };
    let model = |value: &Value| whole(value) as i32;
    for part in list(&line["Parts"]) {
        let up = Vector3::new(0.0, part[2].as_f64().unwrap() as f32, 0.0);
        for (_, entry) in map.entries_of(NavmeshSet::N) {
            let Some(mesh) = map.mesh_of(entry) else { continue };
            if part[1].is_null() || i64::from(entry.model_id) != whole(&part[0]) {
                continue;
            }
            let mut ground = Vec::new();
            for f in 0..mesh.faces.len() {
                let corners = mesh.face_corners(f).unwrap();
                let corners: Vec<_> = corners.iter().map(|at| at.transform(&entry_to_map(entry)) + up).collect();
                ground.extend((2..corners.len()).map(|k| [corners[0], corners[k - 1], corners[k]]));
            }
            let materials = (0..ground.len().saturating_sub(3)).map(|t| [7, 1, 43, 146, 2007, 5][t / 9 % 6]);
            input.add(ground.as_flattened(), model(&part[1]), &materials.collect::<Vec<_>>());
        }
    }
    assert_eq!(json!(input.sources.len()), line["Input"]);
    for part in list(&line["Boxes"]) {
        input.add(&boxed(&part["Edges"]).triangles(), model(&part["Model"]), &[]);
    }
    input
}

fn report(r: &SetReport) -> Value {
    json!({
        "Generated": r.generated, "Kept": r.kept, "SeedsPlaced": r.seeds_placed, "Seeds": r.seeds, "Models": r.models,
        "UnderAssetsOnly": r.under_assets_only, "Links": r.links, "LinksAcrossModels": r.links_across_models,
        "LandingFacesMoved": r.landing_faces_moved, "LinksKept": r.links_kept, "LinksGenerated": r.links_generated,
        "LinkErrors": r.link_errors, "LinksNoFace": r.links_no_face, "LinksSameFace": r.links_same_face,
        "LinksPruned": r.links_pruned, "CutEdges": r.cut_edges, "FaceDataKept": r.face_data_kept,
        "FaceDataDerived": r.face_data_derived, "Borders": r.borders, "BorderVertices": r.border_vertices,
    })
}

/// Puts the meshes where their entries place them, and the entries at the origin, as nearly all of Elden Ring's are.
fn settle(map: &mut NavigationMap) {
    let mut entries = map.navmeshes().to_vec();
    for entry in &mut entries {
        let (name, to_map) = (map.file_name_of(entry), entry_to_map(entry));
        let mesh = map.files.get_mut(&name).and_then(|file| file.mesh.as_mut());
        for vertex in mesh.into_iter().flat_map(|mesh| &mut mesh.vertices) {
            *vertex = vertex.xyz().transform(&to_map).extend(vertex.w);
        }
        (entry.position, entry.rotation, entry.scale) = (Vector3::ZERO, Vector3::ZERO, Vector3::ONE);
    }
    map.nva.navmeshes.as_mut().unwrap().entries = entries;
}

fn check_maps(world: &str) {
    let mut map = common::world(world);
    for (i, line) in lines(&format!("nav_generate/{world}.maps.jsonl")).iter().enumerate() {
        if i == 0 {
            assert_eq!(error(&regenerate::prepare(&map, &Input::default())), line["Error"]);
            continue;
        }
        if line["Reset"].is_array() {
            map = common::world(world);
            for entry in list(&line["Reset"]) {
                map.nva.navmeshes.as_mut().unwrap().entries.remove(whole(entry) as usize);
            }
            settle(&mut map);
            map = NavigationMap::new(&map.map_id, map.nva, map.files, map.nvcs, map.profile);
            assert_eq!(json!(state(&map)), line["State"], "{world} {i}");
            continue;
        }
        let input = regen_input(&map, line);
        let known: Vec<_> = list(&line["Known"]).iter().map(|id| id.as_str().unwrap()).collect();
        let others: BTreeMap<_, _> = known.iter().map(|&id| (id, other(world, id, line["IsOver"] == true))).collect();
        let prepared = regenerate::prepare(&map, &input);
        assert_eq!(error(&prepared), line["Error"], "{world} {i}: {line}");
        let Ok(prepared) = prepared else { continue };
        let reports: BTreeMap<_, _> =
            prepared.sets().iter().map(|(set, report_of_set)| (format!("{set:?}"), report(report_of_set))).collect();
        assert_eq!(json!(reports), line["Reports"], "{world} {i}: {line}");
        let wholes = prepared.whole().values().map(|set| {
            let mut kept: Vec<_> = set.kept.iter().map(|&face| face as i32).collect();
            kept.sort_unstable();
            [mesh_hash(&set.mesh), kept.into_iter().fold(Hash::new(), int).to_string()]
        });
        assert_eq!(json!(wholes.collect::<Vec<_>>()), line["Whole"], "{world} {i}: {line}");

        let result = regenerate::apply(prepared, Some(&|id| others.get(id))).unwrap();
        map = result.map.clone();
        let r = &result;
        let numbers = json!({
            "Replaced": r.replaced, "Added": r.added, "Removed": r.removed, "Skipped": r.skipped,
            "Connections": r.connections, "Gates": r.gates, "NodeBankFacesKept": r.node_bank_faces_kept,
            "NodeBankFacesDropped": r.node_bank_faces_dropped, "CrossMapConnections": r.cross_map_connections,
            "NeighboursNotLoaded": r.neighbours_not_loaded, "Nvcs": r.changes.nvcs_changed,
        });
        assert_eq!(numbers, line["Result"], "{world} {i}: {line}");
        let files = result.files.iter().map(|change| {
            let mut file = json!({ "Name": change.name, "Before": i32::from(change.before.is_some()) });
            if let Some(after) = &change.after {
                file["After"] = json!(document_hash(after));
            }
            file
        });
        assert_eq!(json!(files.collect::<Vec<_>>()), line["Files"], "{world} {i}: {line}");
        assert_eq!(json!(state(&map)), line["State"], "{world} {i}: {line}");
    }
}

#[test]
fn grounds() {
    WORLD_NAMES.into_iter().for_each(check_grounds);
}

#[test]
fn maps() {
    WORLD_NAMES.into_iter().for_each(check_maps);
}

/// The tool leaves the place of the entries as it is, though the new meshes are in the space of the map.
#[test]
fn new_meshes_are_in_their_place() {
    for world in ["er", "ds3"] {
        let mut map = common::world(world);
        let mut input = Input::default();
        let ground = |map: &NavigationMap| {
            let mut ground = Vec::new();
            for (_, entry) in map.entries_of(NavmeshSet::N) {
                let Some(mesh) = map.mesh_of(entry) else { continue };
                for f in 0..mesh.faces.len() {
                    let corners = mesh.face_corners(f).unwrap();
                    let corners: Vec<_> = corners.iter().map(|at| at.transform(&entry_to_map(entry))).collect();
                    ground.extend((2..corners.len()).map(|k| [corners[0], corners[k - 1], corners[k]]));
                }
            }
            ground
        };
        input.add(ground(&map).as_flattened(), -1, &[]);
        let prepared = regenerate::prepare(&map, &input).unwrap();
        let result = regenerate::apply(prepared, None).unwrap();
        map = result.map;
        // Not all: some faces are too steep, or where Recast finds no room
        let kept = [result.node_bank_faces_kept, result.node_bank_faces_dropped];
        assert!(kept[0] > kept[1], "{world}: {kept:?}");
        let bounds = |ground: &[[Vector3; 3]]| {
            let points = || ground.iter().flatten();
            points().fold([Vector3::splat(f32::MAX), Vector3::splat(f32::MIN)], |[low, high], &at| {
                [low.min(at), high.max(at)]
            })
        };
        let (before, after) = (bounds(input.triangles.as_chunks().0), bounds(&ground(&map)));
        assert!((0..2).all(|i| before[i].distance(after[i]) < 1.5), "{world}: {before:?} {after:?}");
    }
}

#[test]
fn maps_that_cannot_be_generated() {
    let mut map = common::world("er");
    let refused = |map: &NavigationMap| error(&regenerate::prepare(map, &Input::default()));
    assert_eq!(refused(&map), "MAP_Navigation_Regenerate_Error_Input");
    map.files.clear();
    assert_eq!(refused(&map), "MAP_Navigation_Regenerate_Error_Template");
}
