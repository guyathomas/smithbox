//! Compares with what the C# library reads and writes (tauri/parity, HavokGeometryRead.cs).

use std::path::PathBuf;

use sb_havok::{profile, HavokDocument, HavokProfile, ObjectGraph, ObjectId, Record};
use sb_hkgeom::collision::{self, BodyRef};
use sb_hkgeom::nav::{self, edge_flags, user_edge_direction, ClearanceCache, DirectedGraph, FaceTree, NavMesh};
use sb_hkgeom::{hull, shapes};
use sb_io::{Matrix4x4, Vector3, Vector4};
use serde_json::{json, Value};

fn fixture(name: &str) -> Vec<u8> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", name].iter().collect();
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The values a fixture lists, in order.
struct Values<'a>(&'a [u8]);

impl Values<'_> {
    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        let (&bytes, rest) = self.0.split_first_chunk().expect("the fixture is too short");
        self.0 = rest;
        bytes
    }

    fn int(&mut self) -> i32 {
        i32::from_le_bytes(self.bytes())
    }

    fn vector(&mut self) -> [f32; 3] {
        [0; 3].map(|_| f32::from_le_bytes(self.bytes()))
    }

    fn string(&mut self) -> String {
        let [length] = self.bytes();
        String::from_utf8((0..length).map(|_| self.bytes::<1>()[0]).collect()).unwrap()
    }
}

/// In the order of classes.json.
const PROFILES: [&HavokProfile; 14] = [
    &profile::DES,
    &profile::DES_51,
    &profile::DS1,
    &profile::DS1R,
    &profile::DS2,
    &profile::DS2S,
    &profile::BB,
    &profile::DS3,
    &profile::SDT,
    &profile::ER,
    &profile::NR,
    &profile::DB_NT,
    &profile::DB,
    &profile::AC6,
];

const FILES: [(&str, &HavokProfile); 28] = [
    ("ds3_0", &profile::DS3),
    ("ds3_1", &profile::DS3),
    ("ds3_2", &profile::DS3),
    ("ds3_special", &profile::DS3),
    ("sdt_0", &profile::SDT),
    ("sdt_1", &profile::SDT),
    ("sdt_2", &profile::SDT),
    ("er_0", &profile::ER),
    ("er_1", &profile::ER),
    ("er_2", &profile::ER),
    ("er_special", &profile::ER),
    ("ac6_0", &profile::AC6),
    ("ac6_1", &profile::AC6),
    ("ac6_2", &profile::AC6),
    ("des_map", &profile::DES),
    ("des_object", &profile::DES),
    ("des_round", &profile::DES),
    ("ds1_map", &profile::DS1),
    ("ds1_object", &profile::DS1),
    ("ds2_map", &profile::DS2),
    ("ds2_object", &profile::DS2),
    ("ds2_round", &profile::DS2),
    ("ds2s_map", &profile::DS2S),
    ("ds2s_object", &profile::DS2S),
    ("ds2s_round", &profile::DS2S),
    ("ds2s_special", &profile::DS2S),
    ("ds1r_map", &profile::DS1R),
    ("ds1r_object", &profile::DS1R),
];

/// The place of an object among those that can be referenced, which is how the fixtures name them.
fn referenced(graph: &ObjectGraph, id: ObjectId) -> i32 {
    graph.objects_of("hkReferencedObject").position(|(other, _)| other == id).unwrap() as i32
}

/// Bit for bit, but for shapes made with the C runtime's sines, which differ between platforms.
fn assert_points(context: &str, actual: &[Vector3], expected: &[[f32; 3]], is_round: bool) {
    assert_eq!(actual.len(), expected.len(), "{context}: number of points");
    for (i, (a, e)) in actual.iter().zip(expected).enumerate() {
        let same = [a.x, a.y, a.z].iter().zip(e).all(|(a, e)| {
            a.to_bits() == e.to_bits() || (a.is_nan() && e.is_nan()) || (is_round && (a - e).abs() < 1e-4)
        });
        assert!(same, "{context}: point {i} is {e:?} in C#, {a:?} here");
    }
}

#[test]
fn collision_matches() {
    for (name, game) in FILES {
        let document = HavokDocument::read(&fixture(&format!("collision/{name}.hkx")), game, None).unwrap();
        let graph = &document.objects;
        let is_round = name.ends_with("round");
        let data = fixture(&format!("collision/{name}.bin"));
        let mut expected = Values(&data);
        let index = |id: Option<ObjectId>| id.map_or(-1, |id| referenced(graph, id));

        let bodies = collision::bodies(graph).unwrap();
        assert_eq!(bodies.len(), expected.int() as usize, "{name}: number of bodies");
        for body in &bodies {
            let context = format!("{name}: {body:?}");
            assert_eq!(index(body.shape), expected.int(), "{context}: shape");
            assert_points(&context, &[body.position], &[expected.vector()], false);
            let q = body.orientation;
            let bits = [q.x, q.y, q.z, q.w].map(f32::to_bits);
            assert_eq!(bits, [0; 4].map(|_| expected.int() as u32), "{context}: orientation");
            let (has_name, name) = (expected.bytes() == [1], expected.string());
            assert_eq!(body.name.as_deref(), has_name.then_some(&*name), "{context}: name");
            assert!(body.at.record(graph).is_some(), "{context}: record");
        }

        let submeshes = collision::submeshes(graph);
        assert_eq!(submeshes.meshes.len(), expected.int() as usize, "{name}: submeshes, {:?}", submeshes.errors);
        for (i, mesh) in submeshes.meshes.iter().enumerate() {
            let points: Vec<_> = (0..expected.int()).map(|_| expected.vector()).collect();
            assert_points(&format!("{name}: submesh {i}"), mesh, &points, is_round);
        }
        let errors: Vec<i32> = (0..expected.int()).map(|_| expected.int()).collect();
        let actual: Vec<i32> = submeshes.errors.iter().map(|(shape, _)| index(*shape)).collect();
        assert_eq!(actual, errors, "{name}: shapes that fail");

        for (id, _) in graph.objects_of("hknpCompressedMeshShape") {
            let mesh = shapes::CompressedMesh::read(graph, id).unwrap();
            let count = expected.int();
            let Ok(triangles) = collision::compressed_triangles(&mesh) else {
                assert_eq!(count, -1, "{name}: mesh {id:?} fails");
                continue;
            };
            assert_eq!(triangles.len() as i32, count, "{name}: triangles of mesh {id:?}");
            for triangle in triangles {
                assert_eq!(triangle.key, expected.int() as u32, "{name}: key in mesh {id:?}");
                let points = [0; 3].map(|_| expected.vector());
                assert_points(&format!("{name}: mesh {id:?}"), &triangle.vertices, &points, false);
            }
        }
        assert!(expected.0.is_empty(), "{name}: the fixture has more than was compared");
    }
}

/// Every game has the classes and fields the views look for, whether the other fixtures have a file of it or not.
#[test]
fn classes_match() {
    let classes: Vec<Value> = serde_json::from_slice(&fixture("classes.json")).unwrap();
    assert_eq!(classes.len(), PROFILES.len());
    for (game, expected) in PROFILES.iter().zip(classes) {
        let mut graph = ObjectGraph::new(game.registry());
        let mut shapes = Vec::new();
        for ty in game.registry().types() {
            let Ok(id) = graph.create(&ty.to_string()) else { continue };
            if collision::append_triangles(&graph, id, &Matrix4x4::IDENTITY, &mut Vec::new()).unwrap() {
                shapes.push(ty.to_string());
            }
            let is = |identity: &str| graph[id].ty().is_a(identity);
            if is("hkaiNavMesh") {
                NavMesh::read(&graph, id).unwrap().write(&mut graph, id).unwrap();
            } else if is("hkaiNavMeshClearanceCache") {
                ClearanceCache::read(&graph, id).unwrap().write(&mut graph, id).unwrap();
            } else if is("hkaiDirectedGraphExplicitCost") {
                DirectedGraph::read(&graph, id).unwrap().write(&mut graph, id).unwrap();
            } else if is("hkcdStaticAabbTree") {
                assert!(FaceTree::read(&graph, id).unwrap().is_none());
            }
        }
        shapes.sort();
        assert_eq!(expected["Shapes"], json!(shapes), "{}", game.game);

        // A file of a face tree and a query mediator
        let mut graph = ObjectGraph::new(game.registry());
        let root = graph.create("hkRootLevelContainer").unwrap();
        for (identity, view) in
            [("hkcdStaticAabbTree", "LooseTree"), ("hkaiStaticTreeNavMeshQueryMediator", "Mediator")]
        {
            let Ok(id) = graph.create(identity) else {
                assert_eq!(expected[view], false, "{}: {view}", game.game);
                continue;
            };
            let mut variant = graph.new_record("hkRootLevelContainer::NamedVariant").unwrap();
            variant.set("variant", id).unwrap();
            graph[root].list_mut::<Record>("namedVariants").unwrap().push(variant);
            let found = if view == "Mediator" {
                nav::query_mediators(&graph)
            } else {
                nav::loose_face_trees(&graph, root).unwrap()
            };
            assert_eq!(expected[view], !found.is_empty(), "{}: {view}", game.game);
        }
    }
}

#[test]
fn bodies_can_be_edited() {
    for (name, game) in [("collision/er_0.hkx", &profile::ER), ("collision/ds1_object.hkx", &profile::DS1)] {
        let mut document = HavokDocument::read(&fixture(name), game, None).unwrap();
        let body = collision::bodies(&document.objects).unwrap().swap_remove(1);
        let record = body.at.record_mut(&mut document.objects).unwrap();
        match body.at {
            BodyRef::System { .. } => record.set("position", Vector4::new(1.0, 2.0, 3.0, 0.0)).unwrap(),
            BodyRef::RigidBody(_) => {
                let state = record.record_mut("motion").unwrap().record_mut("motionState").unwrap();
                let mut transform = *state.matrix4("transform").unwrap();
                transform[3] = Vector4::new(1.0, 2.0, 3.0, 0.0);
                state.set("transform", transform).unwrap();
            }
        }
        let written = HavokDocument::read(&document.write().unwrap(), game, None).unwrap();
        let moved = collision::bodies(&written.objects).unwrap().swap_remove(1);
        assert_eq!(moved.position, Vector3::new(1.0, 2.0, 3.0), "{name}");
    }
}

#[test]
fn hulls_match() {
    let data = fixture("hulls.bin");
    let mut expected = Values(&data);
    let mut set = 0;
    while !expected.0.is_empty() {
        let points: Vec<_> = (0..expected.int()).map(|_| expected.vector()).collect();
        let points: Vec<_> = points.into_iter().map(|[x, y, z]| Vector3::new(x, y, z)).collect();
        let faces: Vec<[usize; 3]> = (0..expected.int()).map(|_| [0; 3].map(|_| expected.int() as usize)).collect();
        assert_eq!(hull::convex_hull(&points), faces, "hull {set}");
        set += 1;
    }
    assert_eq!(set, 60);
}

#[test]
fn shape_keys_match() {
    let keys: Vec<Value> = serde_json::from_slice(&fixture("shape_keys.json")).unwrap();
    for case in keys {
        let int = |name: &str| case[name].as_i64().unwrap();
        let key = collision::shape_key(
            int("Bits") as i32,
            int("Section") as usize,
            int("Primitive") as i32,
            int("Half") as u32,
        );
        assert_eq!(i64::from(key), int("Key"), "{case}");
    }
}

const NAV_FILES: [(&str, &HavokProfile); 4] =
    [("ds3", &profile::DS3), ("sdt", &profile::SDT), ("er", &profile::ER), ("ac6", &profile::AC6)];

struct NavFile {
    document: HavokDocument,
    mesh: ObjectId,
    graph: ObjectId,
    setups: ObjectId,
    trees: Vec<ObjectId>,
}

impl NavFile {
    fn open(name: &str, game: &'static HavokProfile) -> Self {
        let document = HavokDocument::read(&fixture(&format!("nav/{name}.hkx")), game, None).unwrap();
        let graph = &document.objects;
        let find = |identity: &str| {
            let ids: Vec<_> = graph.objects_of(identity).map(|(id, _)| id).collect();
            assert_eq!(ids.len(), 1, "{name}: {identity}");
            ids[0]
        };
        let mesh = find("hkaiNavMesh");
        let mut trees = nav::loose_face_trees(graph, document.root).unwrap();
        for mediator in nav::query_mediators(graph) {
            assert_eq!(nav::mediator_nav_mesh(graph, mediator).unwrap(), Some(mesh), "{name}");
            trees.extend(nav::mediator_face_tree(graph, mediator).unwrap());
        }
        trees.extend(nav::cached_face_tree(graph, mesh).unwrap());
        let (costs, setups) = (find("hkaiDirectedGraphExplicitCost"), find("hkaiUserEdgeSetupArray"));
        Self { mesh, graph: costs, setups, trees, document }
    }

    #[track_caller]
    fn assert_writes(&self, name: &str) {
        let (written, expected) = (self.document.write().unwrap(), fixture(&format!("nav/{name}.hkx")));
        let first = written.iter().zip(&expected).position(|(a, b)| a != b);
        assert_eq!((first, written.len()), (None, expected.len()), "{name}: first different byte, and length");
    }
}

fn bits(points: &[Vector3]) -> Value {
    points.iter().flat_map(|p| [p.x, p.y, p.z]).map(|v| v.to_bits() as i32).collect::<Vec<_>>().into()
}

#[test]
fn navigation_reads_match() {
    for (name, game) in NAV_FILES {
        let file = NavFile::open(name, game);
        let graph = &file.document.objects;
        let expected: Value = serde_json::from_slice(&fixture(&format!("nav/{name}.json"))).unwrap();

        let variants: Vec<Value> = nav::named_variants(graph, file.document.root)
            .unwrap()
            .into_iter()
            .map(|v| {
                let object = v.variant.map_or(-1, |id| referenced(graph, id));
                json!({ "Name": v.name, "ClassName": v.class_name, "Object": object })
            })
            .collect();
        assert_eq!(expected["Variants"], json!(variants), "{name}: variants");

        let mesh = NavMesh::read(graph, file.mesh).unwrap();
        let faces: Vec<Value> = mesh
            .faces
            .iter()
            .map(|f| {
                json!([
                    f.start_edge_index,
                    f.start_user_edge_index,
                    f.num_edges,
                    f.num_user_edges,
                    f.cluster_index,
                    f.padding
                ])
            })
            .collect();
        assert_eq!(expected["Faces"], json!(faces), "{name}: faces");
        let edges: Vec<Value> = mesh
            .edges
            .iter()
            .map(|e| json!([e.a, e.b, e.opposite_edge, e.opposite_face, e.flags, e.user_edge_cost.to_bits() as i32]))
            .collect();
        assert_eq!(expected["Edges"], json!(edges), "{name}: edges");

        assert_eq!(expected["HasClearanceSeeding"], nav::has_clearance_seeding(graph, file.mesh).unwrap(), "{name}");
        let caches = nav::clearance_caches(graph, file.mesh).unwrap();
        assert_eq!(
            expected["Caches"],
            json!(caches.iter().map(|&id| referenced(graph, id)).collect::<Vec<_>>()),
            "{name}: caches"
        );
        let mcp: Vec<Vec<[u8; 2]>> = caches
            .iter()
            .map(|&id| ClearanceCache::read(graph, id).unwrap())
            .map(|cache| cache.mcp_data.iter().map(|m| [m.interpolant, m.clearance]).collect())
            .collect();
        assert_eq!(expected["Mcp"], json!(mcp), "{name}: clearance data");

        let trees: Vec<Vec<[u16; 5]>> = file
            .trees
            .iter()
            .map(|&id| FaceTree::read(graph, id).unwrap().unwrap())
            .map(|tree| {
                let node = |n: &nav::NavTreeNode| {
                    let [x, y, z] = n.xyz.map(u16::from);
                    [x, y, z, n.hi_data.into(), n.lo_data]
                };
                tree.nodes.iter().map(node).collect()
            })
            .collect();
        assert_eq!(expected["Trees"], json!(trees), "{name}: face trees");

        let setups = nav::user_edge_setups(graph, file.setups).unwrap();
        let directions = ["Blocked", "AToB", "BToA", "Bidirectional"];
        let actual: Vec<_> = setups.iter().map(|s| directions[usize::from(s.direction)]).collect();
        assert_eq!(expected["Directions"], json!(actual), "{name}: directions");
        assert_eq!(expected["WorldSpace"], json!(setups.iter().map(|s| s.world_space).collect::<Vec<_>>()), "{name}");

        assert_eq!(expected["Triangles"], bits(&collision::nav_mesh_triangles(&mesh).unwrap()), "{name}: triangles");
        let costs = DirectedGraph::read(graph, file.graph).unwrap();
        assert_eq!(expected["Segments"], bits(&collision::graph_segments(&costs).unwrap()), "{name}: segments");
    }
}

#[test]
fn navigation_is_unchanged_by_reading_and_writing() {
    for (name, game) in NAV_FILES {
        let mut file = NavFile::open(name, game);
        file.assert_writes(&format!("{name}_same"));

        let graph = &mut file.document.objects;
        NavMesh::read(graph, file.mesh).unwrap().write(graph, file.mesh).unwrap();
        DirectedGraph::read(graph, file.graph).unwrap().write(graph, file.graph).unwrap();
        for cache in nav::clearance_caches(graph, file.mesh).unwrap() {
            ClearanceCache::read(graph, cache).unwrap().write(graph, cache).unwrap();
        }
        for &tree in &file.trees {
            FaceTree::read(graph, tree).unwrap().unwrap().write(graph, tree).unwrap();
        }
        file.assert_writes(&format!("{name}_same"));
    }
}

/// Makes the edits WriteNavigation makes in C#.
#[test]
fn navigation_edits_match() {
    for (name, game) in NAV_FILES {
        let mut file = NavFile::open(name, game);
        let root = file.document.root;
        let graph = &mut file.document.objects;

        let mut mesh = NavMesh::read(graph, file.mesh).unwrap();
        mesh.faces.remove(1);
        mesh.edges.drain(4..7);
        mesh.faces.push(nav::NavFace {
            start_edge_index: 21,
            start_user_edge_index: -1,
            num_edges: 3,
            cluster_index: 9,
            ..Default::default()
        });
        for i in 0..3 {
            let edge = nav::NavEdge {
                a: i,
                b: i + 1,
                opposite_edge: u32::MAX,
                opposite_face: 7,
                flags: edge_flags::ORIGINAL | edge_flags::USER,
                user_edge_cost: 1.5 + i as f32,
                ..Default::default()
            };
            mesh.edges.insert(2 * i as usize, edge);
        }
        mesh.edges[10].flags &= !edge_flags::ORIGINAL;
        mesh.vertices.iter_mut().for_each(|v| *v += Vector4::ONE);
        mesh.vertices.push(Vector4::new(1.0, 2.0, 3.0, 4.0));
        mesh.face_data.remove(1);
        mesh.face_data.push(-5);
        mesh.edge_data = vec![1, 2, 3];
        mesh.edge_data_striding = 2;
        mesh.flags = 3;
        mesh.erosion_radius = 0.7;
        mesh.user_data = u64::MAX;
        mesh.aabb.min = Vector4::new(-1.0, -2.0, -3.0, 0.0);
        mesh.write(graph, file.mesh).unwrap();
        nav::clear_streaming_sets(graph, file.mesh).unwrap();

        if let Some(&id) = nav::clearance_caches(graph, file.mesh).unwrap().first() {
            let mut cache = ClearanceCache::read(graph, id).unwrap();
            cache.face_offsets.push(12);
            cache.mcp_data.remove(0);
            cache.mcp_data.push(nav::NavMcp::default());
            cache.vertex_clearances = vec![9, 8];
            cache.uncalculated_faces_lower_bound = 1;
            cache.write(graph, id).unwrap();
        }

        for &id in &file.trees {
            let old = FaceTree::read(graph, id).unwrap().unwrap();
            let added = nav::NavTreeNode { xyz: [1, 2, 3], hi_data: 4, lo_data: 500 };
            let domain = nav::Aabb { min: Vector4::new(0.0, 1.0, 2.0, 3.0), max: Vector4::new(4.0, 5.0, 6.0, 7.0) };
            let nodes = old.nodes.into_iter().rev().skip(2).chain([added]).collect();
            FaceTree { domain, nodes }.write(graph, id).unwrap();
        }

        nav::remove_user_edge_setup(graph, file.setups, 1).unwrap();
        let setups = nav::user_edge_setups(graph, file.setups).unwrap();
        let first = nav::UserEdgeSetup { cost_a_to_b: 4.0, world_space: true, ..setups[0].clone() };
        nav::add_user_edge_setup(graph, file.setups, &first).unwrap();
        let direction = user_edge_direction::BIDIRECTIONAL;
        let second = nav::UserEdgeSetup { user_data_b: 9, world_space: false, direction, ..setups[1].clone() };
        nav::add_user_edge_setup(graph, file.setups, &second).unwrap();
        nav::translate_user_edge_setups(graph, file.setups, Vector3::new(10.0, 20.5, -3.0)).unwrap();

        // C# only edits the cost graphs of 2014 and 2016
        if name == "ds3" || name == "sdt" {
            let mut positions = DirectedGraph::read(graph, file.graph).unwrap().positions;
            positions.push(Vector4::new(9.0, 9.0, 9.0, 1.0));
            let edges = [vec![(1, 2.5), (2, 0.1)], vec![], vec![(0, 7.0)], vec![(4, 1.0), (1, 1.0), (0, 1.0)], vec![]];
            let mut costs = DirectedGraph::new(positions, &edges);
            costs.edges[2].cost = 8.25;
            costs.write(graph, file.graph).unwrap();
        }
        nav::add_user_edge_setups(graph, root, "more", "hkaiUserEdgeSetupArray").unwrap();
        nav::add_user_edge_setups(graph, root, "hkaiUserEdgeSetupArray", "hkaiUserEdgeSetupArray").unwrap();
        file.assert_writes(&format!("{name}_edited"));

        let graph = &mut file.document.objects;
        nav::drop_clearance_seeding(graph, file.mesh).unwrap();
        assert!(!nav::has_clearance_seeding(graph, file.mesh).unwrap());
        let is_mesh =
            |graph: &ObjectGraph, id: Option<ObjectId>| id.is_none_or(|id| graph[id].ty().is_a("hkaiNavMesh"));
        let expected = nav::named_variants(graph, root).unwrap().iter().filter(|v| !is_mesh(graph, v.variant)).count();
        assert_eq!(nav::keep_only_variants(graph, root, is_mesh).unwrap(), expected, "{name}");
        file.assert_writes(&format!("{name}_kept"));
    }
}

/// Shapes that hold themselves, which C# can't survive.
#[test]
fn endless_shapes_are_an_error() {
    let mut document = HavokDocument::read(&fixture("collision/ds2s_object.hkx"), &profile::DS2S, None).unwrap();
    let graph = &mut document.objects;
    let list = graph.create("hkpListShape").unwrap();
    for _ in 0..8 {
        let mut child = graph.new_record("hkpListShapeChildInfo").unwrap();
        child.set("shape", list).unwrap();
        graph[list].list_mut::<Record>("childInfo").unwrap().push(child);
    }
    let result = collision::append_triangles(graph, list, &Matrix4x4::IDENTITY, &mut Vec::new());
    assert!(result.is_err());
}

/// Damaged files give errors or other geometry, but never a panic or an endless loop.
#[test]
fn damaged_files_are_survived() {
    let files = FILES.iter().map(|(name, game)| (format!("collision/{name}.hkx"), *game));
    let mut read = 0;
    for (name, game) in files.chain(NAV_FILES.iter().map(|(name, game)| (format!("nav/{name}.hkx"), *game))) {
        let data = fixture(&name);
        let mut state = 1u64;
        let mut random = |below: usize| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as usize % below
        };
        for _ in 0..60 {
            let mut damaged = data.clone();
            for _ in 0..1 + random(6) {
                let at = random(data.len());
                damaged[at] = [0, 1, 0x7F, 0x80, 0xFF, damaged[at] ^ 1 << random(8)][random(6)];
            }
            let Ok(document) = HavokDocument::read(&damaged, game, None) else { continue };
            read += 1;
            let graph = &document.objects;
            collision::submeshes(graph);
            for (id, _) in graph.objects_of("hkaiNavMesh") {
                if let Ok(mesh) = NavMesh::read(graph, id) {
                    let _ = collision::nav_mesh_triangles(&mesh);
                }
                for cache in nav::clearance_caches(graph, id).unwrap_or_default() {
                    let _ = ClearanceCache::read(graph, cache);
                }
            }
            for (id, _) in graph.objects_of("hkaiDirectedGraphExplicitCost") {
                let _ = DirectedGraph::read(graph, id).map(|costs| collision::graph_segments(&costs));
            }
            for (id, _) in graph.objects_of("hkcdStaticAabbTree") {
                let _ = FaceTree::read(graph, id);
            }
        }
    }
    assert!(read > 100, "only {read} damaged files could be read");
}
