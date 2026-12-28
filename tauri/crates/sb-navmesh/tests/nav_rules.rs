//! Compares the checks, links, cost graphs, clearances and vertex edits with the Navigation tool's (tauri/parity,
//! MaptoolsNavRules.cs).

mod common;

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use common::*;
use sb_havok::HavokDocument;
use sb_hkgeom::nav::{self, ClearanceCache, DirectedGraph, NavMesh};
use sb_hkgeom::nav_volume::{NavCell, NavVolume};
use sb_io::Vector3;
use sb_navmesh::nav_model::{EditError, NavigationMap, NavmeshFile};
use sb_navmesh::nav_rules::blocker::NavBlocker;
use sb_navmesh::nav_rules::face_add::{self, FaceCorner};
use sb_navmesh::nav_rules::user_edges::{self, EdgeMoves, UserEdgeLink};
use sb_navmesh::nav_rules::vertex_edit::{self, VertexFile};
use sb_navmesh::nav_rules::{clearance, cost_graph, face_remove, validator, volume_envelope};
use sb_navmesh::nav_stitch::{segment_distance, EdgeFit};
use serde_json::{json, Value};

fn hash_of(points: impl IntoIterator<Item = Vector3>) -> String {
    points.into_iter().fold(Hash::new(), Hash::point).to_string()
}

fn points(value: &Value) -> Vec<Vector3> {
    value.as_array().unwrap().iter().map(point).collect()
}

fn check_issues(world: &str) {
    let read = |id: &str| {
        let mut other = read_world(world);
        other
            .nva
            .entries11
            .iter_mut()
            .flat_map(|section| section.entries.first_mut())
            .for_each(|entry| entry.unk00 += 7);
        NavigationMap::new(id, other.nva, other.files, Vec::new(), other.profile)
    };
    for (i, line) in lines(&format!("nav_rules/{world}.issues.jsonl")).iter().enumerate() {
        let mut map = read_world(world);
        line["Changes"].as_array().unwrap().iter().for_each(|change| spoil(&mut map, change));
        let others: BTreeMap<_, _> = (map.nvcs.iter().map(|nvc| nvc.opposite(&map.map_id).to_owned()))
            .filter(|_| line["HasNeighbours"] == true)
            .map(|id| (id.clone(), read(&id)))
            .collect();
        let issues = validator::validate(&map, &|id| others.get(id)).unwrap();
        let mut codes = BTreeMap::<_, usize>::new();
        let texts = issues.iter().map(|issue| {
            *codes.entry(format!("{:?}", issue.code)).or_default() += 1;
            let text = |value: Option<String>| value.unwrap_or_default();
            format!(
                "{:?} {:?} {} {} {} {} {} {} {}",
                issue.severity,
                issue.code,
                issue.file,
                issue.args.join(","),
                text(issue.map_id.clone()),
                text(issue.name_id.map(|id| id.to_string())),
                text(issue.face.map(|face| face.to_string())),
                text(issue.gate.map(|gate| gate.to_string())),
                text(issue.room.map(|room| room.to_string())),
            )
        });
        let texts: Vec<_> = texts.collect();
        assert_eq!(json!(codes), line["Codes"], "{world} {i}: {line} {texts:#?}");
        assert_eq!(json!(texts[texts.len().saturating_sub(3)..]), line["Some"], "{world} {i}");
        assert_eq!(json!(Hash::of(texts.join("\n").as_bytes())), line["Hash"], "{world} {i}: {texts:#?}");

        // The game's own files have them too
        let mut inherited = issues.clone();
        validator::mark_inherited(&mut inherited, &issues[..issues.len() / 2]);
        let key = |i: usize| (issues[i].code, &issues[i].file, &issues[i].args);
        for (k, issue) in inherited.iter().enumerate() {
            assert_eq!(issue.is_inherited, (0..issues.len() / 2).any(|i| key(i) == key(k)));
        }
    }
}

/// A navmesh file whose mesh and caches are being edited.
struct Mesh {
    document: HavokDocument,
    mesh: NavMesh,
    caches: Vec<ClearanceCache>,
}

impl Mesh {
    fn new(document: HavokDocument) -> Self {
        let objects = &document.objects;
        let id = Self::id(&document);
        let caches = nav::clearance_caches(objects, id).unwrap();
        let caches = caches.into_iter().map(|cache| ClearanceCache::read(objects, cache).unwrap()).collect();
        Self { mesh: NavMesh::read(objects, id).unwrap(), caches, document }
    }

    fn id(document: &HavokDocument) -> sb_havok::ObjectId {
        document.objects.objects_of("hkaiNavMesh").next().unwrap().0
    }

    fn write(&mut self) -> &HavokDocument {
        let id = Self::id(&self.document);
        let objects = &mut self.document.objects;
        self.mesh.write(objects, id).unwrap();
        for (cache, id) in self.caches.iter().zip(nav::clearance_caches(objects, id).unwrap()) {
            cache.write(objects, id).unwrap();
        }
        &self.document
    }

    fn shift(&mut self, moves: &[(usize, Vector3)]) -> NavMesh {
        let before = self.mesh.clone();
        for &(vertex, by) in moves {
            self.mesh.vertices[vertex] += by.extend(0.0);
        }
        before
    }

    fn graph(&self) -> (sb_havok::ObjectId, DirectedGraph) {
        let id = graph_id(&self.document).unwrap();
        (id, DirectedGraph::read(&self.document.objects, id).unwrap())
    }
}

fn link(args: &Value) -> UserEdgeLink {
    let face = |name: &str| args[name].as_u64().unwrap() as usize;
    UserEdgeLink {
        from_face: face("From"),
        from: point(&args["A"]),
        to_face: face("To"),
        to: point(&args["B"]),
        is_bidirectional: args["Both"] == true,
        edge_data: args["Data"].as_i64().unwrap() as i32,
        clearance: args["Clearance"].as_u64().unwrap() as u8,
    }
}

fn moved(moves: &EdgeMoves, count: usize) -> String {
    (0..count as i32).fold(Hash::new(), |hash, edge| hash.bytes(&moves.map(edge).to_le_bytes())).to_string()
}

fn moves(args: &Value) -> Vec<(usize, Vector3)> {
    let moves = args["Moves"].as_array().unwrap();
    moves.iter().map(|by| (by["Vertex"].as_u64().unwrap() as usize, point(&by["By"]))).collect()
}

fn edited(file: &VertexFile) -> Value {
    let file = &file.vertices;
    let (low, high) = file.world_bounds();
    json!({
        "Revision": file.revision(), "MovedCount": file.moved_count(), "IsEdited": file.is_edited(),
        "Hash": hash_of(file.now().iter().copied().chain([low, high])),
    })
}

fn graph_state(mesh: &Mesh) -> Value {
    let (_, graph) = mesh.graph();
    let faces = cost_graph::node_faces(&graph, &mesh.mesh).unwrap();
    let faces =
        faces.iter().fold(Hash::new(), |hash, face| hash.bytes(&face.map_or(-1, |face| face as i32).to_le_bytes()));
    let mut state = json!({ "Faces": faces.to_string() });
    if let Some(problem) = cost_graph::check(&graph, &mesh.mesh).unwrap() {
        state["Problem"] = json!(problem);
    }
    state
}

fn check_meshes(world: &str) {
    let data = std::fs::read(path(&format!("nav_rules/{world}.hkx"))).unwrap();
    let game = WORLDS.iter().find(|(name, ..)| *name == world).unwrap().1;
    let read = || Mesh::new(HavokDocument::read(&data, havok_profile(game), None).unwrap());
    let mut now = read();
    let mut unlinked = now.mesh.clone();
    let mut file = None;
    for (i, line) in lines(&format!("nav_rules/{world}.meshes.jsonl")).iter().enumerate() {
        let args = &line["Args"];
        let count = now.mesh.edges.len();
        let vertex_file = || file.as_ref().unwrap();
        let result: Result<Value, EditError> = match line["Op"].as_str().unwrap() {
            "Reset" => {
                now = read();
                Ok(Value::Null)
            }
            "SpoilCache" => {
                let at = |name: &str| args[name].as_u64().unwrap() as usize;
                let cache = &mut now.caches[at("Cache")];
                match at("What") {
                    0 => _ = cache.mcp_data.pop(),
                    1 => _ = cache.vertex_clearances.pop(),
                    2 => cache.face_offsets[at("Face")] = u32::MAX,
                    3 => cache.clearance_ceiling = 0.0,
                    4 => cache.vertex_clearances.iter_mut().step_by(2).for_each(|clearance| *clearance = 0xFF),
                    _ => cache.edge_pair_clearances.extend([3, 4]),
                }
                Ok(Value::Null)
            }
            "Add" => user_edges::add(&mut now.mesh, &mut now.caches, &link(args))
                .map(|(edges, moves)| json!({ "Edges": edges, "Map": moved(&moves, count) })),
            "Remove" => {
                let edge = args["Edge"].as_i64().unwrap() as i32;
                let owner = user_edges::owner_of_user_edge(&now.mesh, edge);
                user_edges::remove(&mut now.mesh, &mut now.caches, edge)
                    .map(|moves| json!({ "Owner": owner, "Map": moved(&moves, count) }))
            }
            "AddFace" => {
                let corner = |corner: &Value| match usize::try_from(corner["V"].as_i64().unwrap()) {
                    Ok(vertex) => FaceCorner::Existing(vertex),
                    Err(_) => FaceCorner::New(point(&corner["P"])),
                };
                let corners = args["Corners"].as_array().unwrap().iter().map(corner).collect::<Vec<_>>();
                let connected = args["Connected"].as_i64().unwrap() as i32;
                face_add::add(now.write(), &corners.try_into().unwrap(), &|edge| edge == connected).map(|added| {
                    now = Mesh::new(added.document);
                    json!({
                        "Face": added.face, "Joined": added.joined, "NewVertices": added.new_vertices,
                        "DataFrom": added.data_from.map_or(-1, |face| face as i32),
                        "GraphRebuilt": added.is_graph_rebuilt, "FirstEdge": added.first_edge,
                        "Map": moved(&added.edges, count), "Clearance": clearance_value(&added.clearance),
                    })
                })
            }
            "RemoveFace" => {
                let face = args["Face"].as_i64().unwrap() as usize;
                let faces = now.mesh.faces.len() as i32;
                face_remove::remove(now.write(), face).map(|removed| {
                    now = Mesh::new(removed.document);
                    let map = |other: i32| face_remove::moved_face(face, other).to_le_bytes();
                    let faces = (0..faces).fold(Hash::new(), |hash, other| hash.bytes(&map(other)));
                    json!({
                        "LinksRemoved": removed.links_removed, "VerticesRemoved": removed.vertices_removed,
                        "Opened": removed.opened, "GraphRebuilt": removed.is_graph_rebuilt,
                        "Map": moved(&removed.edges, count), "Faces": faces.to_string(),
                        "Clearance": clearance_value(&removed.clearance),
                    })
                })
            }
            "Strip" => {
                now = read();
                while now.mesh.edges.len() > user_edges::original_edge_count(&now.mesh) as usize {
                    let last = now.mesh.edges.len() as i32 - 1;
                    user_edges::remove(&mut now.mesh, &mut now.caches, last).unwrap();
                }
                now.write();
                let id = Mesh::id(&now.document);
                nav::drop_clearance_seeding(&mut now.document.objects, id).unwrap();
                let bytes = now.document.write().unwrap();
                now = Mesh::new(HavokDocument::read(&bytes, havok_profile(game), None).unwrap());
                Ok(Value::Null)
            }
            "AddAll" => {
                unlinked = now.mesh.clone();
                let links: Vec<_> = args["Links"].as_array().unwrap().iter().map(link).collect();
                user_edges::add_all(&mut now.mesh, !now.caches.is_empty(), &links).map(|edges| {
                    let mut all = edges.concat();
                    all.sort_unstable();
                    json!({ "Edges": all })
                })
            }
            "Unlink" => {
                now.mesh = unlinked.clone();
                Ok(Value::Null)
            }
            "Rebuild" => {
                let graph = cost_graph::rebuild(&mut now.mesh, args["Size"].as_u64().unwrap() as usize).unwrap();
                let id = now.graph().0;
                graph.write(&mut now.document.objects, id).unwrap();
                Ok(graph_state(&now))
            }
            "Follow" => {
                let before = now.shift(&moves(args));
                let (id, mut graph) = now.graph();
                cost_graph::follow_moved_vertices(&mut graph, &now.mesh, &before).unwrap();
                graph.write(&mut now.document.objects, id).unwrap();
                Ok(graph_state(&now))
            }
            "Recalculate" => {
                let moves = moves(args);
                let before = now.shift(&moves);
                let moved: HashSet<_> = moves.iter().map(|&(vertex, _)| vertex as i32).collect();
                let changed = clearance::recalculate(&now.mesh, &mut now.caches, &before, &moved).unwrap();
                Ok(clearance_value(&changed))
            }
            "Edit" => {
                let mut map = read_world(world);
                let entry =
                    map.navmeshes().iter().position(|e| map.file_of(e).is_some_and(|file| file.face_count() > 0));
                let entry = entry.unwrap();
                let name = map.file_name_of(&map.navmeshes()[entry]);
                map.files[&name] = NavmeshFile::new(&name, Arc::new(now.document.clone())).unwrap();
                assert!(VertexFile::new(&map, 900, &matrix(&args["World"])).is_none());
                let made = VertexFile::new(&map, entry, &matrix(&args["World"])).unwrap();
                file = Some(made);
                Ok(edited(file.as_ref().unwrap()))
            }
            "MoveWorld" => {
                let near =
                    vertex_file().vertices.falloff(point(&args["At"]), number(&args["Inner"]), number(&args["Radius"]));
                file.as_mut().unwrap().vertices.move_by(&near, point(&args["By"]));
                let hash = near.iter().fold(Hash::new().bytes(&(near.len() as i32).to_le_bytes()), |hash, near| {
                    hash.bytes(&(near.0 as i32).to_le_bytes()).bytes(&near.1.to_le_bytes())
                });
                Ok(json!({ "Near": hash.to_string(), "File": edited(file.as_ref().unwrap()) }))
            }
            "OffsetWorld" => {
                file.as_mut().unwrap().vertices.move_each(&moves(args));
                Ok(edited(file.as_ref().unwrap()))
            }
            "RayCast" => {
                let hit = vertex_file().ray_cast(point(&args["Origin"]), point(&args["Direction"]));
                Ok(json!(hit.map(|hit| {
                    let hash = Hash::new().bytes(&hit.distance.to_le_bytes()).point(hit.point);
                    let corner = vertex_file().nearest_corner(hit.face, hit.point);
                    json!({ "Face": hit.face, "Corner": corner, "Hash": hash.to_string() })
                })))
            }
            "ResetVertices" => {
                file.as_mut().unwrap().vertices.reset();
                Ok(edited(file.as_ref().unwrap()))
            }
            "Build" => {
                let vertices = vertex_file().vertices.now();
                assert!(vertex_edit::build(&now.document, &vertices[1..]).unwrap().is_none());
                let (built, changed) = vertex_edit::build(&now.document, vertices).unwrap().unwrap();
                let mut result = clearance_value(&changed);
                result["File"] = json!(document_hash(&built));
                Ok(result)
            }
            op => panic!("{op}"),
        };
        match result {
            Ok(result) => assert_eq!(result, line["Result"], "{world} {i}: {line}"),
            Err(EditError::Refused(error)) => assert_eq!(json!(error), line["Error"], "{world} {i}: {line}"),
            Err(EditError::Failed(error)) => panic!("{world} {i}: {error} {line}"),
        }
        assert_eq!(json!(document_hash(now.write())), line["State"], "{world} {i}: {line}");
    }
}

fn clearance_value(changed: &clearance::ClearanceResult) -> Value {
    json!({
        "Caches": changed.caches, "Vertices": changed.vertices, "Edges": changed.edges, "Pairs": changed.pairs,
        "Skipped": changed.skipped,
    })
}

macro_rules! worlds {
    ($($world:ident),*) => {
        mod issues {
            $(#[test] fn $world() { super::check_issues(stringify!($world)) })*
        }
        mod meshes {
            $(#[test] fn $world() { super::check_meshes(stringify!($world)) })*
        }
    };
}
worlds!(er, er_tile, nr, db_nt, ac6, ds3, bb, sdt);

#[test]
fn shapes() {
    let shapes: Value = serde_json::from_str(&text("nav_rules/shapes.json")).unwrap();
    assert_eq!(json!(cost_graph::CLUSTER_FACES), shapes["ClusterFaces"]);
    for case in shapes["Blockers"].as_array().unwrap() {
        let blocker = NavBlocker::from_corners(&points(&case["Corners"]).try_into().unwrap());
        assert_eq!(json!(hash_of(blocker.triangles().concat())), case["Triangles"], "{case}");
        let wide = blocker.widened(number(&case["Margin"]), number(&case["Below"]));
        assert_eq!(json!(hash_of(wide.corners())), case["Wide"], "{case}");
        let polygon = points(&case["Polygon"]);
        let outside = wide.outside(&polygon).unwrap_or_else(|| vec![polygon]);
        assert_eq!(json!(outside.iter().map(Vec::len).collect::<Vec<_>>()), case["Outside"], "{case}");
        assert_eq!(json!(hash_of(outside.concat())), case["OutsideHash"], "{case}");
    }
    for case in shapes["Volumes"].as_array().unwrap() {
        let ints = |value: &Value| [0, 1, 2].map(|i| value[i].as_i64().unwrap() as i32);
        let cells = case["Cells"].as_array().unwrap().iter().map(|cell| NavCell {
            min: ints(&cell["Min"]).map(|at| at as u16),
            max: ints(&cell["Max"]).map(|at| at as u16),
            ..NavCell::default()
        });
        let volume = NavVolume {
            cells: cells.collect(),
            scale: point(&case["Scale"]),
            offset: point(&case["Offset"]),
            resolution: ints(&case["Size"]),
            ..NavVolume::default()
        };
        let lines = volume_envelope::build(&volume, case["Tiles"].as_i64().unwrap() as i32);
        assert_eq!(json!(lines.len()), case["Lines"], "{case}");
        assert_eq!(json!(hash_of(lines.concat())), case["Hash"], "{case}");
    }
    for case in shapes["Edges"].as_array().unwrap() {
        let [a0, a1, b0, b1] = points(&case["Points"]).try_into().unwrap();
        let fit = EdgeFit::new([a0, a1], [b0, b1]);
        let distance = segment_distance([a0, a1], [b0, b1]);
        let hash = [fit.alignment, fit.separation, fit.overlap, fit.step, distance]
            .into_iter()
            .fold(Hash::new(), |hash, value| hash.bytes(&value.to_le_bytes()));
        assert_eq!(json!(hash.to_string()), case["Hash"], "{case} {fit:?} {distance}");
    }
}
