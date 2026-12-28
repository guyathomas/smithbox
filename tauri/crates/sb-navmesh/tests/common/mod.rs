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
use sb_navmesh::nav_model::{self, NavigationMap, NavmeshSet};
use sb_navmesh::nav_stitch::plan;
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

/// The spoiled values of MaptoolsNavRules.cs.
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

/// The maps of [`NavWorld`](common), with their game and NVC files.
pub const WORLDS: [(&str, &str, &str, &[&str]); 8] = [
    ("er", "ER", "m10_01_00_00", &[]),
    ("er_tile", "ER", "m60_44_36_10", &["m60_44_36_10_m60_44_37_00", "m60_43_36_00_m60_44_36_10"]),
    ("nr", "NR", "m60_44_36_20", &["m60_44_36_20_m60_45_36_00"]),
    ("db_nt", "DB_NT", "m12_00_00_00", &[]),
    ("ac6", "AC6", "m01_10_00_00", &[]),
    ("ds3", "DS3", "m31_00_00_00", &[]),
    ("bb", "BB", "m24_01_00_00", &[]),
    ("sdt", "SDT", "m11_02_00_00", &[]),
];

pub fn read_world(world: &str) -> NavigationMap {
    let (_, game, map_id, nvcs) = WORLDS.into_iter().find(|(name, ..)| *name == world).unwrap();
    read_map(world, game, map_id, &nvcs.iter().map(|&name| name.to_owned()).collect::<Vec<_>>())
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
pub fn other(world: &str, id: &str, is_over: bool) -> NavigationMap {
    let mut map = read_world(world);
    let offset = plan::tile_offset(&map.map_id, id).unwrap_or_default();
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
