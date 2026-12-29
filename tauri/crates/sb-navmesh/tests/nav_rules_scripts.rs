//! Compares the checks, links, cost graphs, clearances and vertex edits with the Navigation tool's (tauri/parity,
//! MaptoolsNavRulesScripts.cs).

mod common;

use std::collections::HashSet;

use common::*;
use sb_havok::HavokDocument;
use sb_hkgeom::nav::{self, DirectedGraph};
use sb_io::Vector3;
use sb_navmesh::nav_faces::{self, Corner as FaceCorner};
use sb_navmesh::nav_model::EditError;
use sb_navmesh::nav_rules::user_edges::{self, MeshState, UserLink};
use sb_navmesh::nav_rules::vertex::{self, VertexEdit};
use sb_navmesh::nav_rules::volume::{Cell as NavCell, Volume as NavVolume};
use sb_navmesh::nav_rules::NavBlocker;
use sb_navmesh::nav_rules::{clearance, cost_graph};
use sb_navmesh::nav_stitch::{fit, segment_distance};
use serde_json::{json, Value};

/// A navmesh file whose mesh and caches are being edited.
struct Mesh {
    document: HavokDocument,
    state: MeshState,
}

impl Mesh {
    fn new(document: HavokDocument) -> Self {
        Self { state: MeshState::read(&document).unwrap(), document }
    }

    fn id(document: &HavokDocument) -> sb_havok::ObjectId {
        document.objects.objects_of("hkaiNavMesh").next().unwrap().0
    }

    fn write(&mut self) -> &HavokDocument {
        self.state.write(&mut self.document).unwrap();
        &self.document
    }

    fn shift(&mut self, moves: &[(usize, Vector3)]) -> Vec<Vector3> {
        let before = self.state.mesh.vertices.iter().map(|v| v.xyz()).collect();
        for &(vertex, by) in moves {
            self.state.mesh.vertices[vertex] += by.extend(0.0);
        }
        before
    }

    fn graph(&self) -> (sb_havok::ObjectId, DirectedGraph) {
        let id = graph_id(&self.document).unwrap();
        (id, DirectedGraph::read(&self.document.objects, id).unwrap())
    }
}

fn link(args: &Value) -> UserLink {
    let face = |name: &str| args[name].as_u64().unwrap() as usize;
    UserLink {
        from_face: face("From"),
        from_point: point(&args["A"]),
        to_face: face("To"),
        to_point: point(&args["B"]),
        bidirectional: args["Both"] == true,
        edge_data: args["Data"].as_i64().unwrap() as i32,
        clearance: args["Clearance"].as_u64().unwrap() as u8,
    }
}

fn moved(moves: impl Fn(i32) -> i32, count: usize) -> String {
    (0..count as i32).fold(Hash::new(), |hash, edge| hash.bytes(&moves(edge).to_le_bytes())).to_string()
}

fn moves(args: &Value) -> Vec<(usize, Vector3)> {
    let moves = args["Moves"].as_array().unwrap();
    moves.iter().map(|by| (by["Vertex"].as_u64().unwrap() as usize, point(&by["By"]))).collect()
}

fn edited(file: &VertexEdit) -> Value {
    let (low, high) = file.world_bounds();
    json!({
        "Revision": file.revision(), "MovedCount": file.moved_count(), "IsEdited": file.is_edited(),
        "Hash": points(file.vertices().iter().copied().chain([low, high])),
    })
}

fn graph_state(mesh: &Mesh) -> Value {
    let (_, graph) = mesh.graph();
    let faces = cost_graph::node_faces(&graph, &mesh.state.mesh, None).unwrap();
    let faces =
        faces.iter().fold(Hash::new(), |hash, face| hash.bytes(&face.map_or(-1, |face| face as i32).to_le_bytes()));
    let mut state = json!({ "Faces": faces.to_string() });
    if let Some(problem) = cost_graph::check(&graph, &mesh.state.mesh).unwrap() {
        state["Problem"] = json!(problem);
    }
    state
}

fn check_meshes(world: &str) {
    let data = std::fs::read(path(&format!("nav_rules/{world}.hkx"))).unwrap();
    let game = common::world(world).profile.game;
    let read = || Mesh::new(HavokDocument::read(&data, havok_profile(game), None).unwrap());
    let mut now = read();
    let mut unlinked = now.state.mesh.clone();
    let mut file = None;
    for (i, line) in lines(&format!("nav_rules/{world}.meshes.jsonl")).iter().enumerate() {
        let args = &line["Args"];
        let count = now.state.mesh.edges.len();
        let vertex_file = || file.as_ref().unwrap();
        let result: Result<Value, EditError> = match line["Op"].as_str().unwrap() {
            "Reset" => {
                now = read();
                Ok(Value::Null)
            }
            "SpoilCache" => {
                let at = |name: &str| args[name].as_u64().unwrap() as usize;
                let cache = &mut now.state.caches[at("Cache")];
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
            "Add" => user_edges::add(&mut now.state, &link(args))
                .map(|edit| json!({ "Edges": edit.edges, "Map": moved(|i| edit.edge_map(i), count) })),
            "Remove" => {
                let edge = args["Edge"].as_i64().unwrap() as i32;
                let owner = user_edges::owner(&now.state.mesh, edge as usize).map_or(-1, |v| v as i32);
                user_edges::remove(&mut now.state, edge as usize)
                    .map(|moves| json!({ "Owner": owner, "Map": moved(|i| moves.edge_map(i), count) }))
            }
            "AddFace" => {
                let corner = |corner: &Value| match usize::try_from(corner["V"].as_i64().unwrap()) {
                    Ok(vertex) => FaceCorner::Existing(vertex),
                    Err(_) => FaceCorner::New(point(&corner["P"])),
                };
                let corners = args["Corners"].as_array().unwrap().iter().map(corner).collect::<Vec<_>>();
                let connected = args["Connected"].as_i64().unwrap() as i32;
                nav_faces::add(now.write(), corners.try_into().unwrap(), |edge| edge as i32 == connected).map(
                    |(document, added)| {
                        now = Mesh::new(document);
                        json!({
                            "Face": added.face, "Joined": added.joined, "NewVertices": added.new_vertices,
                            "DataFrom": added.data_from.map_or(-1, |face| face as i32),
                            "GraphRebuilt": added.graph_rebuilt, "FirstEdge": added.first_edge,
                            "Map": moved(|i|added.edge_map(i), count), "Clearance": clearance_value(&added.clearance),
                        })
                    },
                )
            }
            "RemoveFace" => {
                let face = args["Face"].as_i64().unwrap() as usize;
                let faces = now.state.mesh.faces.len() as i32;
                nav_faces::remove(now.write(), face).map(|(document, removed)| {
                    now = Mesh::new(document);
                    let map = |other: i32| removed.face_map(other).to_le_bytes();
                    let faces = (0..faces).fold(Hash::new(), |hash, other| hash.bytes(&map(other)));
                    json!({
                        "LinksRemoved": removed.links_removed(), "VerticesRemoved": removed.vertices_removed,
                        "Opened": removed.opened, "GraphRebuilt": removed.graph_rebuilt,
                        "Map": moved(|i|removed.edge_map(i), count), "Faces": faces.to_string(),
                        "Clearance": clearance_value(&removed.clearance),
                    })
                })
            }
            "Strip" => {
                now = read();
                while now.state.mesh.edges.len() > user_edges::original_edge_count(&now.state.mesh) {
                    let last = now.state.mesh.edges.len() - 1;
                    user_edges::remove(&mut now.state, last).unwrap();
                }
                now.write();
                let id = Mesh::id(&now.document);
                nav::drop_clearance_seeding(&mut now.document.objects, id).unwrap();
                let bytes = now.document.write().unwrap();
                now = Mesh::new(HavokDocument::read(&bytes, havok_profile(game), None).unwrap());
                Ok(Value::Null)
            }
            "AddAll" => {
                unlinked = now.state.mesh.clone();
                let links: Vec<_> = args["Links"].as_array().unwrap().iter().map(link).collect();
                user_edges::add_all(&mut now.state, &links).map(|edges| {
                    let mut all = edges;
                    all.sort_unstable();
                    json!({ "Edges": all })
                })
            }
            "Unlink" => {
                now.state.mesh = unlinked.clone();
                Ok(Value::Null)
            }
            "Rebuild" => {
                let graph = cost_graph::rebuild(&mut now.state.mesh, args["Size"].as_u64().unwrap() as usize).unwrap();
                let id = now.graph().0;
                graph.write(&mut now.document.objects, id).unwrap();
                Ok(graph_state(&now))
            }
            "Follow" => {
                let before = now.shift(&moves(args));
                let (id, mut graph) = now.graph();
                cost_graph::follow_moved_vertices(&mut graph, &now.state.mesh, &before).unwrap();
                graph.write(&mut now.document.objects, id).unwrap();
                Ok(graph_state(&now))
            }
            "Recalculate" => {
                let moves = moves(args);
                let before = now.shift(&moves);
                let moved: HashSet<_> = moves.iter().map(|&(vertex, _)| vertex as i32).collect();
                let changed = clearance::recalculate(&now.state.mesh, &mut now.state.caches, &before, &moved).unwrap();
                Ok(clearance_value(&changed))
            }
            "Edit" => {
                let made = VertexEdit::new(&now.state.mesh, matrix(&args["World"])).unwrap();
                file = Some(made);
                Ok(edited(file.as_ref().unwrap()))
            }
            "MoveWorld" => {
                let near = vertex_file().falloff(point(&args["At"]), number(&args["Inner"]), number(&args["Radius"]));
                file.as_mut().unwrap().move_world(&near, point(&args["By"])).unwrap();
                let hash = near.iter().fold(Hash::new().bytes(&(near.len() as i32).to_le_bytes()), |hash, near| {
                    hash.bytes(&(near.0 as i32).to_le_bytes()).bytes(&near.1.to_le_bytes())
                });
                Ok(json!({ "Near": hash.to_string(), "File": edited(file.as_ref().unwrap()) }))
            }
            "OffsetWorld" => {
                file.as_mut().unwrap().offset_world(&moves(args)).unwrap();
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
                file.as_mut().unwrap().reset();
                Ok(edited(file.as_ref().unwrap()))
            }
            "Build" => {
                let vertices = vertex_file().vertices();
                assert!(vertex::build(&now.document, &vertices[1..]).unwrap().is_none());
                let (built, changed) = vertex::build(&now.document, vertices).unwrap().unwrap();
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
        let blocker = NavBlocker::from_corners(&read_points(&case["Corners"]).try_into().unwrap());
        assert_eq!(json!(points(blocker.triangles())), case["Triangles"], "{case}");
        let wide = blocker.widened(number(&case["Margin"]), number(&case["Below"]));
        assert_eq!(json!(points(wide.corners())), case["Wide"], "{case}");
        let polygon = read_points(&case["Polygon"]);
        let outside = wide.outside(&polygon);
        assert_eq!(json!(outside.iter().map(Vec::len).collect::<Vec<_>>()), case["Outside"], "{case}");
        assert_eq!(json!(points(outside.concat())), case["OutsideHash"], "{case}");
    }
    for case in shapes["Volumes"].as_array().unwrap() {
        let ints = |value: &Value| [0, 1, 2].map(|i| value[i].as_i64().unwrap() as i32);
        let cells = case["Cells"].as_array().unwrap().iter().map(|cell| NavCell {
            min: ints(&cell["Min"]).map(|at| at as u16),
            max: ints(&cell["Max"]).map(|at| at as u16),
        });
        let volume = NavVolume {
            cells: cells.collect(),
            scale: point(&case["Scale"]),
            offset: point(&case["Offset"]),
            resolution: ints(&case["Size"]),
        };
        let lines = volume.envelope(case["Tiles"].as_u64().unwrap() as usize).unwrap();
        assert_eq!(json!(lines.len()), case["Lines"], "{case}");
        assert_eq!(json!(points(lines.concat())), case["Hash"], "{case}");
    }
    for case in shapes["Edges"].as_array().unwrap() {
        let [a0, a1, b0, b1] = read_points(&case["Points"]).try_into().unwrap();
        let fit = fit(a0, a1, b0, b1);
        let distance = segment_distance(a0, a1, b0, b1);
        let hash = [fit.alignment, fit.separation, fit.overlap, fit.step, distance]
            .into_iter()
            .fold(Hash::new(), |hash, value| hash.bytes(&value.to_le_bytes()));
        assert_eq!(json!(hash.to_string()), case["Hash"], "{case} {fit:?} {distance}");
    }
}
