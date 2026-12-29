//! The maps that NavWorld.cs made, and what the tests of all packages need to compare with the C# library.

// Not every test file needs all of it
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::Arc;

use sb_containers::{write_file, DcxType};
use sb_havok::{profile, HavokDocument, HavokProfile, ObjectId};
use sb_hkgeom::nav::DirectedGraph;
use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_nav::nva::NavMeshConnection;
use sb_navmesh::nav_model::{self, NavIssue, NavigationMap, NavmeshSet};
use sb_navmesh::nav_stitch;
use serde_json::{json, Value};

pub fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

pub fn text(name: &str) -> String {
    let path = path(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn havok_profile(game: &str) -> &'static HavokProfile {
    let profiles =
        [&profile::ER, &profile::NR, &profile::DB_NT, &profile::AC6, &profile::DS3, &profile::BB, &profile::SDT];
    profiles.into_iter().find(|profile| profile.game == game).unwrap()
}

/// Reads a map of a world from its folder.
pub fn read_map(world: &str, game: &str, map_id: &str, nvcs: &[String]) -> NavigationMap {
    let root = path("maps").join(world);
    let read = |name: &str| {
        let path = root.join(name.trim_start_matches('/'));
        Ok(path.exists().then(|| std::fs::read(path).unwrap()))
    };
    nav_model::read(map_id, havok_profile(game), &Default::default(), nvcs, &read).unwrap().unwrap()
}

/// FNV-1a over little-endian values.
pub struct Hash(u64);

impl Hash {
    pub fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub fn of(bytes: &[u8]) -> String {
        Self::new().bytes(bytes).to_string()
    }

    pub fn bytes(mut self, bytes: &[u8]) -> Self {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
        self
    }

    pub fn point(self, v: Vector3) -> Self {
        // The NaN of 0 / 0 is negative on x86, where the fixtures were made, and positive on ARM
        let is_arm = cfg!(target_arch = "aarch64");
        let bytes = |x: f32| if is_arm && x.is_nan() { 0xffc0_0000_u32.to_le_bytes() } else { x.to_le_bytes() };
        self.bytes(&bytes(v.x)).bytes(&bytes(v.y)).bytes(&bytes(v.z))
    }
}

impl std::fmt::Display for Hash {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

pub fn document_hash(document: &HavokDocument) -> String {
    Hash::of(&document.write().unwrap())
}

pub fn bits(v: Vector3) -> Value {
    json!([v.x, v.y, v.z].map(|x| x.to_bits() as i32))
}

pub fn point(value: &Value) -> Vector3 {
    let at = |i: usize| value[i].as_f64().unwrap() as f32;
    Vector3::new(at(0), at(1), at(2))
}

pub fn point_of_bits(value: &Value) -> Vector3 {
    let at = |i: usize| f32::from_bits(value[i].as_i64().unwrap() as i32 as u32);
    Vector3::new(at(0), at(1), at(2))
}

pub fn matrix_bits(m: &Matrix4x4) -> Value {
    json!(m.rows().map(|row| [row.x, row.y, row.z, row.w].map(|x| x.to_bits() as i32)).concat())
}

/// A number, or the name of one that JSON has none for.
pub fn number(value: &Value) -> f32 {
    match value.as_str() {
        Some(name) => {
            name.parse().unwrap_or_else(|_| if name == "-Infinity" { f32::NEG_INFINITY } else { f32::INFINITY })
        }
        None => value.as_f64().unwrap() as f32,
    }
}

/// The matrix of [`matrix_bits`].
pub fn matrix(value: &Value) -> Matrix4x4 {
    let row = |i: usize| {
        let at = |k: usize| f32::from_bits(value[4 * i + k].as_i64().unwrap() as i32 as u32);
        Vector4::new(at(0), at(1), at(2), at(3))
    };
    Matrix4x4::from_rows([row(0), row(1), row(2), row(3)])
}

pub fn set(value: &Value) -> NavmeshSet {
    if value == "O" {
        NavmeshSet::O
    } else {
        NavmeshSet::N
    }
}

/// The spoiled values of MaptoolsNavRulesScripts.cs.
pub fn spoil(map: &mut NavigationMap, change: &Value) {
    let int = |name: &str| change[name].as_i64().unwrap() as i32;
    let [i, j, k] = ["I", "J", "K"].map(|name| int(name) as usize);
    let value = int("Value");
    let name = change["Name"].as_str().unwrap_or_default();
    let set_connection = |c: &mut NavMeshConnection| match k {
        0 => c.face_index = value,
        1 => c.edge_index = value,
        2 => c.opposite_face_index = value,
        _ => c.opposite_edge_index = value,
    };
    let (nva, nvcs, files) = (&mut map.nva, &mut map.nvcs, &mut map.files);
    let navmeshes = nva.navmeshes.as_mut().unwrap();
    let connectors = &mut nva.connectors.as_mut().unwrap().entries;
    let banks = &mut nva.node_banks.as_mut().unwrap().entries;
    match change["What"].as_str().unwrap() {
        "ModelId" => navmeshes.entries[i].model_id = value,
        "NameId" => navmeshes.entries[i].name_id = value,
        "FaceCount" => navmeshes.entries[i].face_count = value,
        "FaceDataIndex" => navmeshes.entries[i].face_data_index = value,
        "Unk4C" => navmeshes.entries[i].unk4c = value,
        "Unk50" => navmeshes.entries[i].unk50 = value,
        "Move" => {
            let by = [int("J"), int("K"), value].map(|by| by as f32 / 16.0);
            navmeshes.entries[i].position += Vector3::new(by[0], by[1], by[2]);
        }
        "Version" => navmeshes.version = value,
        "Uid" => nva.entries11.iter_mut().for_each(|section| section.entries.clear()),
        "GateTarget" => navmeshes.entries[i].gate_nodes[j].connected_navmesh_index = value as i16,
        "GateSub" => navmeshes.entries[i].gate_nodes[j].node_sub_id = value as i16,
        "GateCost" => navmeshes.entries[i].gate_nodes[j].neighbour_gate_node_costs[k] = value as i16,
        "GateCosts" => _ = navmeshes.entries[i].gate_nodes[j].neighbour_gate_node_costs.remove(0),
        "CopyGate" => {
            for n in 1..=value {
                let mut copy = navmeshes.entries[i].gate_nodes[0].clone();
                copy.position += Vector3::new(n as f32, 0.0, n as f32);
                navmeshes.entries[i].gate_nodes.push(copy);
            }
        }
        "BankFace" => banks[i].faces[j].face_index = value,
        "BankName" => banks[i].faces[j].collision_id = value,
        "Main" => connectors[i].main_name_id = value,
        "Target" => connectors[i].target_name_id = value,
        "NvcMain" => nvcs[i].nvc.connectors[j].main_name_id = value,
        "NvcTarget" => nvcs[i].nvc.connectors[j].target_name_id = value,
        "NvcUid" => nvcs[i].nvc.map_uid = value as u32,
        "NvcOtherUid" => nvcs[i].nvc.opposite_map_uid = value as u32,
        "Connection" => set_connection(&mut connectors[i].nav_mesh_connections[j]),
        "NvcConnection" => set_connection(&mut nvcs[i].nvc.connectors[j].nav_mesh_connections[0]),
        "RemoveConnection" => _ = connectors[i].nav_mesh_connections.remove(j),
        "NvcName" => nvcs[i].name = name.to_owned(),
        "BinderId" => files[name].binder_id = Some(value),
        "NoMediator" => files[name].has_mediator = false,
        "NoFile" => _ = files.shift_remove(name),
        "Graph" => {
            let mut document = files[name].document.as_ref().clone();
            let id = graph_id(&document).unwrap();
            let mut graph = DirectedGraph::read(&document.objects, id).unwrap();
            let last = graph.nodes.len() - 1;
            match i {
                0 => _ = graph.nodes.pop(),
                1 => _ = graph.positions.pop(),
                2 => graph.edges.last_mut().unwrap().target = int("J") as u32,
                3 => graph.nodes[last].start_edge_index = int("J"),
                _ => graph.edges[0].target = graph.edges[1].target,
            }
            graph.write(&mut document.objects, id).unwrap();
            files[name].document = Arc::new(document);
        }
        what => panic!("{what}"),
    }
    *map = NavigationMap::new(&map.map_id, map.nva.clone(), map.files.clone(), map.nvcs.clone(), map.profile);
}

/// The cost graph of a navmesh file.
pub fn graph_id(document: &HavokDocument) -> Option<ObjectId> {
    document.objects.objects_of("hkaiDirectedGraphExplicitCost").map(|(id, _)| id).next()
}

/// The lines of a script.
pub fn lines(name: &str) -> Vec<Value> {
    text(name).lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

/// A hash of the files that hold a map's navmesh list and connections.
pub fn state(map: &NavigationMap) -> String {
    let hash = Hash::new().bytes(&write_file(&map.nva, DcxType::None).unwrap());
    let nvcs = map.nvcs.iter();
    nvcs.fold(hash, |hash, nvc| hash.bytes(nvc.name.as_bytes()).bytes(&write_file(&nvc.nvc, DcxType::None).unwrap()))
        .to_string()
}

/// The map as one next to it, whose navmeshes begin where the map's end, or are in the same place.
pub fn other(source: &str, id: &str, is_over: bool) -> NavigationMap {
    let mut map = world(source);
    let offset = nav_stitch::tile_offset(&map.map_id, id).unwrap_or_default();
    let side = if is_over {
        Vector3::ZERO
    } else if offset.z != 0.0 && offset.x == 0.0 {
        Vector3::new(0.0, 0.0, 24.0 * offset.z.signum())
    } else {
        Vector3::new(if offset.x < 0.0 { -24.0 } else { 24.0 }, 0.0, 0.0)
    };
    for entry in &mut map.nva.navmeshes.as_mut().unwrap().entries {
        entry.position += side - offset;
    }
    map.nva.entries11.iter_mut().flat_map(|section| section.entries.first_mut()).for_each(|entry| entry.unk00 += 7);
    let files = map.files.into_iter().map(|(name, file)| (format!("{}{}{}", &name[..1], &id[1..], &name[12..]), file));
    NavigationMap::new(id, map.nva, files.collect(), Vec::new(), map.profile)
}

pub fn world(name: &str) -> NavigationMap {
    let header: Value = serde_json::from_str(text(&format!("nav_model/{name}.jsonl")).lines().next().unwrap()).unwrap();
    let nvcs = serde_json::from_value::<Vec<String>>(header["Nvcs"].clone()).unwrap();
    read_map(name, header["Game"].as_str().unwrap(), header["MapId"].as_str().unwrap(), &nvcs)
}

pub fn points(points: impl IntoIterator<Item = Vector3>) -> String {
    points.into_iter().fold(Hash::new(), Hash::point).to_string()
}

pub fn read_points(value: &Value) -> Vec<Vector3> {
    value.as_array().unwrap().iter().map(point).collect()
}

/// The legacy scripts hash all overlay geometry together, in drawing order.
pub fn script_batches(overlay: &sb_navmesh::nav_model::overlay::Overlay) -> Value {
    overlay
        .batches()
        .iter()
        .map(|batch| {
            let positions = batch.lines.iter().flatten().chain(batch.triangles.iter().flatten());
            json!({
                "Layer": format!("{:?}", batch.layer), "Key": batch.key, "FaceCount": batch.face_count,
                "Lines": batch.lines.len(), "Hash": points(positions.copied()),
            })
        })
        .collect()
}

/// Diagnostic order, counts and the last three messages from both legacy editors.
pub fn script_issues(issues: &[NavIssue]) -> Value {
    let mut codes = std::collections::BTreeMap::<_, usize>::new();
    let texts = issues.iter().map(|issue| {
        *codes.entry(format!("{:?}", issue.code)).or_default() += 1;
        let number = |value: Option<usize>| value.map(|value| value.to_string()).unwrap_or_default();
        let (severity, map_id) = (issue.severity, issue.map_id.as_deref().unwrap_or_default());
        let args = issue.args.join("|");
        let (code, face, room) = (issue.code, number(issue.face), number(issue.room));
        format!("{severity:?} {code:?} {} {args} {map_id} {face} {room}", issue.file)
    });
    let texts: Vec<_> = texts.collect();
    let some = &texts[texts.len().saturating_sub(3)..];
    json!({ "Codes": codes, "Some": some, "Hash": Hash::of(texts.join("\n").as_bytes()) })
}

pub fn issues(issues: &[NavIssue]) -> String {
    let lines = issues
        .iter()
        .map(|issue| {
            let mut parts = vec![format!("{:?}", issue.severity), format!("{:?}", issue.code), issue.file.clone()];
            parts.extend(issue.args.clone());
            if issue.args.is_empty() {
                parts.push(String::new())
            }
            parts.extend([
                issue.map_id.clone().unwrap_or_default(),
                issue.name_id.map(|n| n.to_string()).unwrap_or_default(),
                issue.face.map(|n| n.to_string()).unwrap_or_default(),
                issue.gate.map(|n| n.to_string()).unwrap_or_default(),
                issue.room.map(|n| n.to_string()).unwrap_or_default(),
            ]);
            parts.join("|")
        })
        .collect::<Vec<_>>()
        .join("\n");
    Hash::of(lines.as_bytes())
}

pub fn batches(overlay: &sb_navmesh::nav_model::overlay::Overlay) -> Value {
    Value::Array(
        overlay
            .batches()
            .iter()
            .map(|b| {
                json!({
                    "Layer": format!("{:?}", b.layer), "Key": b.key, "FaceCount": b.face_count,
                    "Lines": points(b.lines.iter().flatten().copied()),
                    "Triangles": points(b.triangles.iter().flatten().copied())
                })
            })
            .collect(),
    )
}

pub fn hash_file(file: &impl sb_io::SoulsFile) -> String {
    Hash::of(&file.to_bytes().unwrap())
}

pub fn legacy_mesh(big_endian: bool, padding: f32) -> sb_nav::Nvm {
    let v = |x: i32, z: i32| Vector3::new(x as f32 * 1.375 - 0.3, z as f32 * 0.17, z as f32 * 1.1 - 0.6);
    let mut cells = Vec::new();
    for x in 0..5 {
        for z in 0..4 {
            cells.push(vec![v(x, z), v(x + 1, z), v(x + 1, z), v(x + 1, z + 1), v(x, z + 1)]);
        }
    }
    sb_navmesh::nav_nvm::from_polygons(&cells, big_endian, padding).unwrap()
}

pub fn legacy_map(big: bool) -> sb_navmesh::nav_nvm::NvmMap {
    use sb_nav::{mcp, Mcg, Mcp};
    use sb_navmesh::nav_nvm::*;

    let id = "m12_03_00_00";
    let profile = if big { Profile::Des } else { Profile::Ds1r };
    let uid = nav_model::packed_map_id(id).unwrap();
    let (a, b) = (legacy_mesh(big, 0.5), legacy_mesh(big, 0.));
    let world = Matrix4x4::from_translation(Vector3::new(6.875, 0., 0.));
    let (lo, hi) = boxes::room_box(&a, &Matrix4x4::IDENTITY, 0.25, 2.);
    let mut mcp = Mcp { big_endian: big, unk04: 77, ..Default::default() };
    mcp.rooms.push(mcp::Room {
        map_id: uid,
        local_index: 0,
        bounding_box_min: lo,
        bounding_box_max: hi,
        connected_room_indices: vec![2],
    });
    let (lo, hi) = boxes::room_box(&b, &world, 1., 1.);
    mcp.rooms.push(mcp::Room {
        map_id: uid,
        local_index: 1,
        bounding_box_min: lo,
        bounding_box_max: hi,
        connected_room_indices: vec![],
    });
    mcp.rooms.push(mcp::Room {
        map_id: uid + 1,
        local_index: 0,
        bounding_box_min: lo,
        bounding_box_max: hi,
        connected_room_indices: vec![0],
    });
    let mut graph = Mcg { big_endian: big, unk04: 123, ..Default::default() };
    for i in 0..4 {
        graph = with_node(&graph, Vector3::new(6.56, 0.18 * i as f32, 1.12 * i as f32)).unwrap();
    }
    graph = with_node(&graph, Vector3::new(46., 3., -20.)).unwrap();
    let suffix = if big { "" } else { "A12" };
    let parts = vec![
        Part { name: "first".into(), model: "n0001B3".into(), object: None, world: Matrix4x4::IDENTITY },
        Part { name: "second".into(), model: "N0002b3".into(), object: None, world },
    ];
    let mut map = NvmMap::build(
        id,
        profile,
        [(format!("n0001B3{suffix}"), a), (format!("n0002B3{suffix}"), b)],
        parts,
        Some(mcp),
        None,
    );
    let (updates, marked) = mark_gates(&map, 0, 0.02).unwrap();
    assert_eq!(marked, 8);
    map.files.extend(updates);
    let first = map.rooms[0].file.clone().unwrap();
    map.files[&first] = with_entity(&map.files[&first], None, 3914, Some(&[9, 10, 2, 9, 3])).unwrap();
    graph = with_edge(&map, &graph, 1, 0, 0, 9.).unwrap();
    graph = with_edge(&map, &graph, 0, 3, 1, 11.).unwrap();
    graph = with_edge(&map, &graph, 4, 2, 2, 50.).unwrap();
    map.mcg = Some(graph);
    map
}
