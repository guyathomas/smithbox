//! Compares with fixtures written by the C# library (tauri/parity).

use sb_io::{SoulsFile, Vector4};
use sb_nav::{mcg, mcp, ngp, nva, nvm, Mcg, Mcp, Ngp, Nva, Nvc, Nvm};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::fmt::Debug;
use std::path::PathBuf;

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn json(name: &str) -> Value {
    serde_json::from_slice(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn load<T: SoulsFile>(name: &str) -> T {
    T::from_bytes(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// What C# has as properties and this crate doesn't.
const ONLY_CSHARP: [&str; 2] = ["compression", "mapindex"];

fn normalize(key: &str) -> String {
    key.replace('_', "").to_lowercase()
}

/// Lists the differences between two JSON values. Names only differ in case and underscores.
fn compare(expected: &Value, actual: &Value, path: &str, differences: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) => {
            for (key, value) in expected {
                let name = normalize(key);
                match actual.iter().find(|(key, _)| normalize(key) == name) {
                    Some((_, actual)) => compare(value, actual, &format!("{path}.{key}"), differences),
                    // The file name of an NVM is always null when read
                    None if ONLY_CSHARP.contains(&name.as_str()) || name == "filename" && value.is_null() => {}
                    None => differences.push(format!("{path}.{key}: only in C#")),
                }
            }
            for key in actual.keys() {
                if !expected.keys().any(|k| normalize(k) == normalize(key)) {
                    differences.push(format!("{path}.{key}: not in C#"));
                }
            }
        }
        (Value::Array(expected), Value::Array(actual)) if expected.len() == actual.len() => {
            for (i, (expected, actual)) in expected.iter().zip(actual).enumerate() {
                compare(expected, actual, &format!("{path}[{i}]"), differences);
            }
        }
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            // By their bits, as 0 and -0 are not the same in a file
            let bits = |number: &serde_json::Number| number.as_f64().map(|v| (v as f32).to_bits());
            if bits(a) != bits(b) {
                differences.push(format!("{path}: {a} in C#, {b} here"));
            }
        }
        // C# has no array if there is nothing in it
        (Value::Null, Value::Array(actual)) if path == ".TrailingData" && actual.is_empty() => (),
        _ if expected != actual => differences.push(format!("{path}: {expected} in C#, {actual} here")),
        _ => (),
    }
}

fn assert_same<T: Serialize>(name: &str, expected: &Value, actual: T) {
    let mut differences = Vec::new();
    compare(expected, &serde_json::to_value(actual).unwrap(), "", &mut differences);
    let first = &differences[..differences.len().min(20)];
    assert!(first.is_empty(), "{name}: {} differ: {first:#?}", differences.len());
}

fn assert_bytes(name: &str, expected: &[u8], actual: &[u8]) {
    if expected != actual {
        let first = expected.iter().zip(actual).position(|(a, b)| a != b);
        panic!("{name}: {} bytes in C#, {} here; first difference at {first:X?}", expected.len(), actual.len());
    }
}

/// Reads every file of a folder, compares its values and what is written with C#'s, and returns their names.
/// `differs` lists those where this crate is meant to do something else.
fn check_files<T: SoulsFile + Serialize + DeserializeOwned + PartialEq + Debug>(
    folder: &str,
    differs: &[&str],
) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(path(folder))
        .unwrap()
        .filter_map(|entry| entry.unwrap().file_name().into_string().unwrap().strip_suffix(".json").map(String::from))
        .collect();
    names.sort();
    for short_name in &names {
        let name = format!("{folder}/{short_name}");
        let expected = json(&format!("{name}.json"));
        let can_read = expected["canRead"] == true && expected["canWrite"] == true;
        assert_eq!(can_read, !differs.contains(&short_name.as_str()), "{name} in C#");
        let data = fixture(&format!("{name}.bin"));
        assert_eq!(T::is(&data), expected["matches"], "{name}");
        if expected["canWrite"] == false {
            assert!(T::from_bytes(&data).is_err(), "{name}");
            continue;
        }

        let file = T::from_bytes(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_same(&name, &expected["value"], &file);
        let text = serde_json::to_string(&file).unwrap();
        assert_eq!(serde_json::from_str::<T>(&text).unwrap(), file, "{name} from JSON");
        let changed = path(&format!("{name}.written"));
        let expected = if changed.exists() { std::fs::read(changed).unwrap() } else { data };
        assert_bytes(&name, &expected, &file.to_bytes().unwrap_or_else(|e| panic!("{name}: {e}")));
    }
    names
}

#[test]
fn nva_files() {
    // C# reads it, but without its connections, and then can't write it
    let names = check_files::<Nva>("nva", &["connections_missing"]);
    assert_eq!(names.len(), 7 * 5 + 4 + 15);
    let default = Nva::default().to_bytes().unwrap();
    assert_bytes("nva/default", &fixture("nva/default.bin"), &default);

    let navmesh = nva::Navmesh { connected_navmeshes: vec![5], ..Default::default() };
    let navmeshes = Some(nva::Section { version: 4, entries: vec![navmesh] });
    let new = Nva { navmeshes, ..Nva::without_sections(nva::NvaVersion::EldenRing) }.to_bytes().unwrap();
    assert_bytes("nva/new_navmesh", &fixture("nva/new_navmesh.bin"), &new);
}

#[test]
fn nvc_files() {
    assert_eq!(check_files::<Nvc>("nvc", &[]).len(), 8);
    assert_bytes("nvc/empty", &fixture("nvc/empty.bin"), &Nvc::default().to_bytes().unwrap());
}

#[test]
fn nvm_files() {
    assert_eq!(check_files::<Nvm>("nvm", &[]).len(), 18);
}

#[test]
fn mcp_files() {
    assert_eq!(check_files::<Mcp>("mcp", &[]).len(), 10);
    assert_bytes("mcp/le_empty", &fixture("mcp/le_empty.bin"), &Mcp::default().to_bytes().unwrap());
}

#[test]
fn mcg_files() {
    assert_eq!(check_files::<Mcg>("mcg", &[]).len(), 16);
    let mcg = Mcg { nodes: vec![mcg::Node::default()], ..Mcg::default() };
    assert_bytes("mcg/le_only_nodes", &fixture("mcg/le_only_nodes.bin"), &mcg.to_bytes().unwrap());
}

#[test]
fn ngp_files() {
    // C# writes these, but takes them for little-endian ones
    let differs = ["Scholar_be", "Scholar_be_default", "Scholar_be_empty", "Scholar_be_empty_leaf"];
    assert_eq!(check_files::<Ngp>("ngp", &differs).len(), 17);
    assert_eq!(load::<Ngp>("ngp/Scholar_le.bin").map_index(), 12);

    let ngp = Ngp {
        gates: vec![ngp::Gate::default()],
        gate_links: vec![ngp::GateLink::default()],
        meshes: vec![ngp::Mesh {
            vertices: vec![Default::default()],
            face_flags: vec![0],
            faces: vec![ngp::Face::default()],
            edges: vec![ngp::Edge::default()],
            ..ngp::Mesh::default()
        }],
        ..Ngp::default()
    };
    assert_bytes("ngp/Scholar_le_default", &fixture("ngp/Scholar_le_default.bin"), &ngp.to_bytes().unwrap());
}

#[test]
fn ngp_ids() {
    for case in json("ngp_ids.json").as_array().unwrap() {
        let number = |name: &str| case[name].as_u64().unwrap() as u32;
        let (map, a, b, index) = (number("map") as u8, number("a"), number("b"), number("index"));
        let edge = ngp::ids::edge_ref(map, a, index);
        let results = [
            ngp::ids::map(map),
            ngp::ids::mesh(map, a),
            edge,
            ngp::ids::gate(map, a, b, index),
            ngp::ids::map_of(edge).into(),
            ngp::ids::mesh_of(edge),
            ngp::ids::index_of(edge),
        ];
        assert_eq!(case["results"], serde_json::json!(results));
    }
}

/// What C# checks before writing, or can't write in a way that could be read again.
#[test]
fn files_that_cannot_be_written() {
    let fails = |file: &dyn Fn() -> sb_io::Result<Vec<u8>>| assert!(file().is_err());

    let navmesh = |version, section, change: &dyn Fn(&mut nva::Navmesh)| {
        let mut navmesh = nva::Navmesh::default();
        change(&mut navmesh);
        let navmeshes = nva::Section { version: section, entries: vec![navmesh] };
        Nva { navmeshes: Some(navmeshes), ..Nva::without_sections(version) }.to_bytes()
    };
    let connected = |count| move |navmesh: &mut nva::Navmesh| navmesh.connected_navmeshes = vec![1; count];
    let costs = |count| {
        move |navmesh: &mut nva::Navmesh| {
            navmesh.gate_nodes = vec![nva::GateNode { neighbour_gate_node_costs: vec![1; count], ..Default::default() }]
        }
    };
    use nva::NvaVersion::{ArmoredCore6, DarkSouls3, EldenRing, Sekiro};
    assert!(navmesh(DarkSouls3, 2, &connected(16)).is_ok());
    fails(&|| navmesh(DarkSouls3, 2, &connected(17)));
    fails(&|| navmesh(EldenRing, 4, &connected(13)));
    fails(&|| navmesh(ArmoredCore6, 3, &connected(13)));
    assert!(navmesh(Sekiro, 4, &connected(17)).is_ok());
    fails(&|| navmesh(EldenRing, 4, &costs(17)));
    assert!(navmesh(Sekiro, 4, &costs(17)).is_ok());
    let gate_nodes = |navmesh: &mut nva::Navmesh| navmesh.gate_nodes = vec![nva::GateNode::default(); 0x8000];
    fails(&|| navmesh(Sekiro, 4, &gate_nodes));

    let faces = vec![nva::NodeBankFace::default(); 65];
    let node_banks = nva::Section { version: 1, entries: vec![nva::NodeBank { faces, ..Default::default() }] };
    fails(&|| Nva { node_banks: Some(node_banks.clone()), ..Nva::default() }.to_bytes());
    let list = nva::PointList { header: vec![0; nva::POINT_LIST_HEADER], points: vec![Vector4::default()] };
    let lists = Some(nva::Section { version: 1, entries: vec![list] });
    let duskbloods = Nva::without_sections(nva::NvaVersion::Duskbloods);
    assert!(Nva { point_lists12: lists.clone(), ..duskbloods.clone() }.to_bytes().is_ok());
    fails(&|| Nva { point_lists13: lists.clone(), ..duskbloods.clone() }.to_bytes());

    let room = mcp::Room { connected_room_indices: vec![1], ..Default::default() };
    fails(&|| Mcp { rooms: vec![room.clone()], ..Default::default() }.to_bytes());
    let mcg = load::<Mcg>("mcg/le.bin");
    let changed = |change: &dyn Fn(&mut Mcg)| {
        let mut mcg = mcg.clone();
        change(&mut mcg);
        mcg.to_bytes()
    };
    fails(&|| changed(&|mcg| mcg.nodes[0].connected_node_indices[0] = -1));
    fails(&|| changed(&|mcg| mcg.nodes[0].connected_edge_indices[0] = 3));
    fails(&|| changed(&|mcg| mcg.nodes[0].connected_edge_indices.push(0)));
    fails(&|| changed(&|mcg| mcg.edges[0].node_index_a = 5));
    fails(&|| changed(&|mcg| mcg.edges[0].node_index_b = -1));

    let mesh = |change: &dyn Fn(&mut ngp::Mesh)| {
        let mut mesh = ngp::Mesh::default();
        change(&mut mesh);
        Ngp { meshes: vec![mesh], ..Ngp::default() }.to_bytes()
    };
    let leaf = |count| Some(Box::new(ngp::SplitNode { face_indices: Some(vec![1; count]), ..Default::default() }));
    let faces = |count| {
        mesh(&|mesh| {
            mesh.faces = vec![ngp::Face::default(); count];
            mesh.face_flags = vec![0; count];
        })
    };
    assert!(faces(0x7FFF).is_ok());
    fails(&|| faces(0x8000));
    fails(&|| mesh(&|mesh| mesh.faces = vec![ngp::Face::default()]));
    fails(&|| mesh(&|mesh| mesh.face_flags = vec![0]));
    fails(&|| mesh(&|mesh| mesh.edges = vec![ngp::Edge::default(); 0x8000]));
    fails(&|| mesh(&|mesh| mesh.split_tree_root.left = leaf(0x8000)));
    let deep = |levels| {
        (0..levels).fold(ngp::SplitNode::default(), |node, _| ngp::SplitNode {
            left: Some(Box::new(node)),
            ..Default::default()
        })
    };
    assert!(mesh(&|mesh| mesh.split_tree_root = deep(99)).is_ok());
    fails(&|| mesh(&|mesh| mesh.split_tree_root = deep(100)));

    // The index of the leaf's faces is unsigned, so there can be more of them than of anything else
    let leaves = |count| {
        let node = ngp::SplitNode { left: leaf(0x7FFF), right: leaf(0x7FFF), ..Default::default() };
        let root = ngp::SplitNode { left: Some(Box::new(node)), right: leaf(count), ..Default::default() };
        Ngp { meshes: vec![ngp::Mesh { split_tree_root: root, ..Default::default() }], ..Ngp::default() }
    };
    assert_eq!(Ngp::from_bytes(&leaves(9).to_bytes().unwrap()).unwrap(), leaves(9));
}

/// SoulsFormats lets a count that doesn't fit change the flags.
#[test]
fn obstacle_counts_do_not_change_flags() {
    let file = |obstacle_count| {
        let triangle = nvm::Triangle { obstacle_count, flags: nvm::triangle_flags::DISABLE, ..Default::default() };
        Nvm { triangles: vec![triangle], ..Nvm::default() }
    };
    let most = file(nvm::MAX_OBSTACLES);
    assert_eq!(Nvm::from_bytes(&most.to_bytes().unwrap()).unwrap(), most);
    assert!(file(nvm::MAX_OBSTACLES + 1).to_bytes().is_err());
    assert!(file(-1).to_bytes().is_err());
}

/// A gate node index without gate nodes is only kept while there are none.
#[test]
fn empty_gate_node_index() {
    let mut file = load::<Nva>("nva/DarkSouls3_2.bin");
    let index_of = |file: &Nva, i: usize| {
        let data = file.to_bytes().unwrap();
        let section = data.windows(4).position(|w| w == 7i32.to_le_bytes()).unwrap() + 4;
        i16::from_le_bytes([data[section + i * 0x90 + 0x48], data[section + i * 0x90 + 0x49]])
    };
    assert_eq!(index_of(&file, 2), -7);
    file.navmeshes.as_mut().unwrap().entries[2].gate_nodes.push(nva::GateNode::default());
    assert_eq!(index_of(&file, 2), 3);
    file.navmeshes.as_mut().unwrap().entries[2].gate_nodes.clear();
    assert_eq!(index_of(&file, 2), -7);
}

/// Lists the lines of a fixture by the file they are about, which is in a line of its own.
fn by_file(list: &str) -> Vec<(&str, Vec<(&str, &str)>)> {
    let mut files: Vec<(&str, Vec<(&str, &str)>)> = Vec::new();
    for line in list.lines() {
        match line.strip_prefix('>') {
            Some(name) => files.push((name, Vec::new())),
            None => files.last_mut().unwrap().1.push(line.split_once(' ').unwrap()),
        }
    }
    files
}

/// Edits a file as the generator does, and compares what is written with C#'s by its hash.
fn check_edits<T: SoulsFile>(name: &str, edits: &[(&str, &str)], apply: impl Fn(&mut T, &str)) {
    for &(edit, expected) in edits {
        let mut file: T = load(&format!("{name}.bin"));
        apply(&mut file, edit);
        let actual = file.to_bytes().map_or("unwritable".to_owned(), |data| {
            format!("{:08X}", data.iter().fold(2166136261u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(16777619)))
        });
        assert_eq!(actual, expected, "{name} {edit}");
    }
}

/// Also what a file loses when it is saved as another version.
#[test]
fn edited_files() {
    let edit_nva = |nva: &mut Nva, edit: &str| {
        let navmeshes = &mut nva.navmeshes.as_mut().unwrap().entries;
        match edit {
            "clear_gate_nodes" => navmeshes.iter_mut().for_each(|navmesh| navmesh.gate_nodes.clear()),
            "insert_navmesh" => {
                navmeshes.insert(0, nva::Navmesh { gate_nodes: vec![Default::default()], ..Default::default() })
            }
            "add_navmesh" => navmeshes.push(nva::Navmesh::default()),
            "remove_connectors" => nva.connectors = None,
            "toggle_section12" => nva.has_section12 = !nva.has_section12,
            _ => {
                let version = edit.strip_prefix("short_").unwrap_or(edit);
                if version != edit {
                    for navmesh in navmeshes {
                        navmesh.connected_navmeshes.truncate(12);
                        navmesh.gate_nodes.iter_mut().for_each(|node| node.neighbour_gate_node_costs.truncate(16));
                    }
                }
                nva.version = serde_json::from_value(version.into()).unwrap();
            }
        }
    };
    let edit_nvc = |nvc: &mut Nvc, edit: &str| match edit {
        "version_1" => nvc.version = 1,
        "remove_first" => drop(nvc.connectors.remove(0)),
        "add" => {
            nvc.connectors.push(nva::Connector { graph_connections: vec![Default::default()], ..Default::default() })
        }
        _ => panic!("{edit}"),
    };
    let edit_nvm = |nvm: &mut Nvm, edit: &str| match edit {
        "byte_order" => nvm.big_endian = !nvm.big_endian,
        "remove_entity" => drop(nvm.entities.remove(2)),
        "clear_root" => nvm.root_box.triangle_indices.clear(),
        _ => panic!("{edit}"),
    };
    let edit_mcp = |mcp: &mut Mcp, edit: &str| match edit {
        "byte_order" => mcp.big_endian = !mcp.big_endian,
        "add" => mcp.rooms.push(mcp::Room::default()),
        "remove_last" => mcp.rooms.truncate(3),
        "remove_used" => mcp.rooms.truncate(2),
        _ => panic!("{edit}"),
    };
    let edit_mcg = |mcg: &mut Mcg, edit: &str| match edit {
        "byte_order" => mcg.big_endian = !mcg.big_endian,
        "add" => {
            mcg.nodes.push(mcg::Node::default());
            mcg.edges.push(mcg::Edge::default());
        }
        "remove_last" => mcg.edges.truncate(2),
        "remove_used" => mcg.edges.truncate(1),
        _ => panic!("{edit}"),
    };
    let edit_ngp = |ngp: &mut Ngp, edit: &str| match edit {
        "byte_order" => ngp.big_endian = !ngp.big_endian,
        "version" if ngp.version == ngp::NgpVersion::Vanilla => ngp.version = ngp::NgpVersion::Scholar,
        "version" => ngp.version = ngp::NgpVersion::Vanilla,
        "add_mesh" => ngp.meshes.push(ngp::Mesh::default()),
        "swap_children" => {
            for ngp::Mesh { split_tree_root: root, .. } in &mut ngp.meshes {
                std::mem::swap(&mut root.left, &mut root.right);
            }
        }
        _ => panic!("{edit}"),
    };

    let list = String::from_utf8(fixture("changed.txt")).unwrap();
    let files = by_file(&list);
    assert_eq!(files.len(), 5 + 1 + 6 + 2);
    for (name, edits) in files {
        match name.split('/').next().unwrap() {
            "nva" => check_edits(name, &edits, edit_nva),
            "nvc" => check_edits(name, &edits, edit_nvc),
            "nvm" => check_edits(name, &edits, edit_nvm),
            "mcp" => check_edits(name, &edits, edit_mcp),
            "mcg" => check_edits(name, &edits, edit_mcg),
            "ngp" => check_edits(name, &edits, edit_ngp),
            _ => panic!("{name} has no type"),
        }
    }
}

/// The start of a file is told by its magic, and an NVC also by its length.
#[test]
fn starts_of_files() {
    let list = String::from_utf8(fixture("matches.txt")).unwrap();
    for line in list.lines() {
        let (name, expected) = line.split_once(' ').unwrap();
        let data = fixture(&format!("{name}.bin"));
        for (length, expected) in expected.bytes().enumerate() {
            let start = &data[..length];
            let actual = match name.split('/').next().unwrap() {
                "nva" => Nva::is(start),
                "nvc" => Nvc::is(start),
                _ => Ngp::is(start),
            };
            assert_eq!(actual, expected == b'1', "{name} with {length} bytes");
        }
    }
}
