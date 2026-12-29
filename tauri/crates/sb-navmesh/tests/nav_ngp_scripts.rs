//! Compares the edits, checks and drawings of NGP files with the Navigation tool's (tauri/parity, MaptoolsNavNgpScripts.cs).

mod common;

use std::collections::BTreeMap;

use common::*;
use sb_containers::{write_file, DcxType};
use sb_io::Vector3;
use sb_nav::ngp::{ids, Mesh, NgpVersion, SplitNode};
use sb_nav::Ngp;
use sb_navmesh::nav_model::overlay::OverlayLayer;
use sb_navmesh::nav_model::EditError;
use sb_navmesh::nav_ngp::flags::ColorBy;
use sb_navmesh::nav_ngp::strips::{self, DropParameters, Strip};
use sb_navmesh::nav_ngp::{self, overlay, NgpMap, Part};
use serde_json::{json, Value};

fn file(world: &str) -> Vec<u8> {
    std::fs::read(path(&format!("nav_ngp/{world}.script.ngp"))).unwrap()
}

fn indices(value: &Value) -> Vec<usize> {
    value.as_array().unwrap().iter().map(|index| index.as_u64().unwrap() as usize).collect()
}

fn faces(faces: &[(usize, usize)]) -> Value {
    let hash = faces.iter().fold(Hash::new(), |hash, &(mesh, face)| {
        hash.bytes(&(mesh as i32).to_le_bytes()).bytes(&(face as i32).to_le_bytes())
    });
    json!({ "Count": faces.len(), "Hash": hash.to_string() })
}

/// The first leaf of a tree that has faces.
fn leaf(mut node: &mut SplitNode) -> &mut Vec<i16> {
    while node.face_indices.as_ref().is_none_or(Vec::is_empty) {
        let SplitNode { left, right, .. } = node;
        node = left.as_deref_mut().or(right.as_deref_mut()).unwrap();
    }
    node.face_indices.as_mut().unwrap()
}

fn unlist(node: &mut SplitNode, face: i16) {
    if let Some(faces) = &mut node.face_indices {
        faces.retain(|&f| f != face);
    }
    for child in [&mut node.left, &mut node.right].into_iter().flatten() {
        unlist(child, face);
    }
}

fn spoil(ngp: &mut Ngp, args: &Value) {
    let [m, i] = ["Mesh", "I"].map(|name| args[name].as_u64().unwrap() as usize);
    let value = args["Value"].as_i64().unwrap() as i32;
    let short = value as i16;
    let mesh = &mut ngp.meshes[m];
    match args["Kind"].as_i64().unwrap() {
        0 => {
            ngp.version = match ngp.version {
                NgpVersion::Vanilla => NgpVersion::Scholar,
                NgpVersion::Scholar => NgpVersion::Vanilla,
            }
        }
        1 => (),
        2 => ngp.map_id ^= value as u32 & 0xFF_FFFF,
        3 => mesh.id = mesh.id.wrapping_add_signed(value),
        4 => _ = mesh.face_flags.pop(),
        5 => mesh.bounding_box_max.x += value as f32 * 0.0004,
        6 => mesh.faces[i].v2 = short,
        7 => mesh.face_flags[i] = value as u32,
        8 => mesh.faces[i].half_edge2 = value as u16,
        9 => mesh.edges[i].vertex_b = short,
        10 => mesh.edges[i].face1 = short,
        11 => leaf(&mut mesh.split_tree_root).push(short),
        12 => {
            let face = leaf(&mut mesh.split_tree_root)[0];
            unlist(&mut mesh.split_tree_root, face);
        }
        13 => ngp.gates[i].mesh_b_id = ids::mesh(10, value as u32 & 0x7F),
        14 => ngp.gates[i].id = ngp.gates[i].id.wrapping_add_signed(value),
        15 => ngp.gates[i].edge_count = value,
        16 if value > 5 => ngp.gate_edge_refs[i] ^= 0x8000,
        16 => {
            let edge = &mut ngp.gate_edge_refs[i];
            *edge = ids::edge_ref(10, ids::mesh_of(*edge), value as u32 & 0x7FFF);
        }
        17 => ngp.mesh_gate_indices[i] = short,
        18 => {
            if value == 0 {
                mesh.gate_count = 0;
            }
            mesh.gate_start = short;
        }
        19 => ngp.gate_links[i].target_gate = value,
        20 => ngp.gates[i].link_count = short,
        21 => ngp.gates[i].link_start = short,
        22 => ngp.gates[i].side_b_edge_start = short,
        23 => mesh.vertices[i].y += value as f32 * 0.01,
        24 => _ = ngp.gates.remove(i),
        _ => {
            let mesh = ngp.meshes[2].clone();
            ngp.meshes.extend(std::iter::repeat_n(mesh, 125));
        }
    }
}

/// The mesh that a step makes.
fn made(ngp: &Ngp, args: &Value) -> Option<Mesh> {
    if let Some(from) = args["From"].as_u64() {
        return Some(nav_ngp::moved(&ngp.meshes[from as usize], point(&args["By"])));
    }
    let polygons: Vec<_> = args["Polygons"].as_array().unwrap().iter().map(read_points).collect();
    nav_ngp::from_polygons(&polygons, args["Slot"].as_i64().unwrap() as i32)
}

fn strip(strip: &Strip) -> Value {
    let mesh = |mesh: Option<usize>| mesh.map_or(-1, |mesh| mesh as i32);
    // C# doesn't say the upper mesh of a drop
    let top = strip.top_mesh.filter(|_| strip.bottom_points == 0);
    // Converting acosf to degrees can vary by two ULPs across C libraries. The two heights and the NGP bytes stay exact.
    let slope = strip.min_slope;
    let heights = [slope.next_down().next_down(), slope.next_down(), slope, slope.next_up(), slope.next_up().next_up()]
        .map(|angle| Hash::of(&[strip.bottom, strip.top, angle].map(f32::to_le_bytes).concat()));
    json!({
        "Mesh": strip.mesh, "Changed": strip.changed, "Meshes": [mesh(strip.bottom_mesh), mesh(top)],
        "StripFaces": strip.strip_faces, "LandingFaces": strip.landing_faces, "Facing": strip.facing,
        "BottomPoints": strip.bottom_points, "Notes": strip.notes, "Heights": heights,
        "Joined": [strip.bottom_joined, strip.top_joined],
    })
}

/// The step of a line, and what it gives.
fn step(map: &mut NgpMap, parts: &[Part], op: &str, args: &Value) -> Result<Value, EditError> {
    let index = |name: &str| args[name].as_u64().unwrap() as usize;
    let hidden = args["Hidden"].as_array().map(|_| indices(&args["Hidden"])).unwrap_or_default();
    let is_shown = |m: usize| !hidden.contains(&m);
    let moved_mesh = args["Moved"].as_i64().and_then(|m| usize::try_from(m).ok());
    let elsewhere: Option<Vec<_>> = moved_mesh.map(|m| {
        let vertices = &map.ngp.meshes[m].vertices;
        vertices.iter().map(|&vertex| vertex + Vector3::new(0.5, 1.0, 0.0)).collect()
    });
    let moved = |m: usize| elsewhere.as_deref().filter(|_| moved_mesh == Some(m));

    Ok(match op {
        "Validate" => script_issues(&nav_ngp::validate(map)),
        "Spoil" => {
            spoil(&mut map.ngp, args);
            map.parts.truncate(index("Parts"));
            Value::Null
        }
        "Move" => {
            let mut vertices = BTreeMap::new();
            for by in args["Moves"].as_array().unwrap() {
                let [mesh, vertex] = ["Mesh", "Vertex"].map(|name| by[name].as_u64().unwrap() as usize);
                let vertices = vertices.entry(mesh).or_insert_with(|| map.ngp.meshes[mesh].vertices.clone());
                vertices[vertex] += point(&by["By"]);
            }
            map.ngp = nav_ngp::with_vertices(&map.ngp, vertices.iter().map(|(i, v)| (*i, v.as_slice())))?;
            Value::Null
        }
        "AddMesh" => {
            let mesh = made(&map.ngp, args);
            let is_made = mesh.is_some();
            if let Some(mesh) = mesh {
                map.ngp = nav_ngp::with_mesh_added(&map.ngp, mesh)?;
            }
            json!(is_made)
        }
        "ReplaceMesh" => {
            let mesh = made(&map.ngp, &args["With"]);
            let is_made = mesh.is_some();
            if let Some(mesh) = mesh {
                map.ngp = nav_ngp::with_mesh_replaced(&map.ngp, index("Mesh"), mesh)?;
            }
            json!(is_made)
        }
        "RemoveMesh" => {
            map.ngp = nav_ngp::with_mesh_removed(&map.ngp, index("Mesh"))?;
            Value::Null
        }
        "Rebuild" => {
            let meshes = indices(&args["Meshes"]);
            map.ngp = nav_ngp::rebuild(&map.ngp, &meshes, args["Keeps"].as_bool().unwrap())?;
            Value::Null
        }
        "Ladder" => {
            let [foot, forward] = ["Foot", "Forward"].map(|name| point(&args[name]));
            let fallback = usize::try_from(args["Fallback"].as_i64().unwrap()).ok();
            let (edited, ladder) = strips::with_ladder(&map.ngp, foot, forward, number(&args["Top"]), fallback)?;
            map.ngp = edited;
            strip(&ladder)
        }
        "Drop" => {
            let [run, min_drop, max_drop, snap] = ["Run", "Min", "Max", "Snap"].map(|name| number(&args[name]));
            let settings = DropParameters { run, min_drop, max_drop, snap };
            let (edited, drop) = strips::with_drop(&map.ngp, index("Mesh"), index("A"), index("B"), settings)?;
            map.ngp = edited;
            strip(&drop)
        }
        "Edges" => {
            let tries = args.as_array().unwrap().iter().map(|at| {
                let mesh = at["Mesh"].as_u64().unwrap() as usize;
                strips::nearest_open_edge(&map.ngp, mesh, point(&at["Point"]), number(&at["Within"]))
            });
            json!(tries.collect::<Vec<_>>())
        }
        "NewNames" => {
            let whole = map.parts.clone();
            map.parts = parts[..index("Parts")].to_vec();
            let taken: Vec<String> = serde_json::from_value(args["Taken"].clone()).unwrap();
            let names = nav_ngp::new_names(map, &taken);
            map.parts = whole;
            json!(names)
        }
        "Vertices" => {
            let mut file = map.vertex_edit(index("Mesh")).unwrap();
            let near = file.falloff(point(&args["Near"]), 1.0, 3.0);
            file.move_world(&near, point(&args["By"]))?;
            let hit = file.ray_cast(point(&args["Origin"]), point(&args["Direction"]));
            let mut result = json!({
                "MovedCount": file.moved_count(), "Hash": points(file.vertices().iter().copied()),
            });
            if let Some(hit) = hit {
                result["Hit"] = json!({
                    "Face": hit.face, "Corner": file.nearest_corner(hit.face, hit.point),
                    "Hash": Hash::new().bytes(&hit.distance.to_le_bytes()).point(hit.point).to_string(),
                });
            }
            result
        }
        "Overlay" => {
            let layers: Vec<String> = serde_json::from_value(args["Layers"].clone()).unwrap();
            let layers = OverlayLayer::ALL.into_iter().filter(|layer| layers.contains(&format!("{layer:?}"))).collect();
            let color_by = match args["ColorBy"].as_str().unwrap() {
                "Flags" => ColorBy::Flags,
                "Type" => ColorBy::Type,
                "Level" => ColorBy::Level,
                _ => ColorBy::Attributes,
            };
            let gate = usize::try_from(args["Gate"].as_i64().unwrap()).ok();
            script_batches(&overlay::build(map, layers, color_by, Some(&is_shown), gate, Some(&moved)))
        }
        "Pick" => {
            let hit =
                overlay::pick(map, point(&args["Origin"]), point(&args["Direction"]), Some(&is_shown), Some(&moved));
            json!(hit.map(|hit| json!({
                "Mesh": hit.entry, "Face": hit.face,
                "Hash": Hash::new().bytes(&hit.distance.to_le_bytes()).point(hit.point).to_string(),
                "Outline": script_batches(&overlay::highlight(map, hit, moved(hit.entry))),
            })))
        }
        "PickGate" => {
            let ray = [point(&args["Origin"]), point(&args["Direction"])];
            let gate = overlay::pick_gate(map, ray[0], ray[1], number(&args["Within"]));
            json!(gate.map_or(-1, |gate| gate as i32))
        }
        "Boxes" => {
            let placed = |world: &Value| (matrix(world), Vector3::new(-2.0, -1.0, -1.0), Vector3::new(1.0, 2.0, 3.0));
            let boxes: Vec<_> = args["Boxes"].as_array().unwrap().iter().map(placed).collect();
            faces(&nav_ngp::faces_in_boxes(map, boxes, number(&args["Margin"])))
        }
        "Steep" => {
            let kind = args["Type"].as_u64().unwrap() as u32;
            faces(&nav_ngp::steep_faces(map, number(&args["Slope"]), kind, is_shown))
        }
        op => panic!("{op}"),
    })
}

fn check_groups(args: &Value, result: &Value) {
    let [sources, used] =
        ["Sources", "Used"].map(|name| serde_json::from_value::<Vec<[u32; 4]>>(args[name].clone()).unwrap());
    let (bit, is_from_sources) = match nav_ngp::new_group_bit(&sources, &used, &[]) {
        Some((bit, is_from_sources)) => (Some(bit), is_from_sources),
        None => (None, false),
    };
    let groups = bit.map(nav_ngp::group_of).unwrap_or_default();
    let bit = bit.map_or(-1, |bit| bit as i32);
    assert_eq!(json!({ "Bit": bit, "FromSources": is_from_sources, "Groups": groups }), *result);
}

fn check(world: &str) {
    let mut read = None;
    let mut map = None;
    let script = lines(&format!("nav_ngp/{world}.jsonl"));
    let mut refused_state = None;
    for (i, line) in script.iter().enumerate() {
        let (op, args) = (line["Op"].as_str().unwrap(), &line["Args"]);
        let result = match op {
            "Groups" => {
                check_groups(args, &line["Result"]);
                continue;
            }
            "Read" => {
                let profile = nav_ngp::profile(args["Game"].as_str().unwrap()).unwrap();
                let parts: Vec<[String; 2]> = serde_json::from_value(args["Parts"].clone()).unwrap();
                let parts: Vec<_> = parts.into_iter().map(|[name, model]| Part { name, model, object: None }).collect();
                let (id, offset) = (args["MapId"].as_str().unwrap(), point(&args["Offset"]));
                let files = |path: &str| {
                    Ok(if path == nav_ngp::ngp_path(id) {
                        Some(file(world))
                    } else if path == nav_ngp::msb_path(id) {
                        Some(vec![0; 16])
                    } else {
                        None
                    })
                };
                let options = Default::default();
                let made = nav_ngp::read(id, profile, &options, files, |_| Ok((parts, offset))).unwrap().unwrap();
                assert!(nav_ngp::read(id, profile, &options, |_| Ok(None), |_| unreachable!()).unwrap().is_none());
                read = Some(made.clone());
                let labels = (0..made.ngp.meshes.len()).map(|mesh| made.label(mesh)).collect::<Vec<_>>();
                map = Some(made);
                Ok(json!(labels))
            }
            "Reset" => {
                refused_state = None;
                map = read.clone();
                Ok(Value::Null)
            }
            _ => step(map.as_mut().unwrap(), &read.as_ref().unwrap().parts, op, args),
        };
        match result {
            Ok(mut result) => {
                let mut expected = line["Result"].clone();
                if let Some(angles) = result["Heights"].as_array() {
                    assert!(angles.contains(&expected["Heights"]), "{world} {i}: {line} {angles:?}");
                    result["Heights"].take();
                    expected["Heights"].take();
                }
                assert_eq!(result, expected, "{world} {i}: {line}");
            }
            Err(EditError::Refused(error)) => assert_eq!(
                json!(format!("MAP_Navigation_Ngp_Strip_Problem_{error}")),
                line["Error"],
                "{world} {i}: {line}"
            ),
            Err(EditError::Failed(error)) if map.as_ref().unwrap().ngp.meshes.len() > nav_ngp::MAX_MESHES => {
                // An NGP only has seven bits per mesh ID. C# overflows those IDs on the deliberately
                // oversized maps. The Rust version must reject those writes and keep the original bytes.
                assert!(matches!(op, "Ladder" | "Drop" | "Move"));
                assert_eq!(error.to_string(), "NGP supports at most 128 meshes");
                refused_state.get_or_insert(&script[i - 1]["State"]);
            }
            Err(EditError::Failed(error)) => panic!("{world} {i}: {error} {line}"),
        }
        // Files with too few flags can't be written
        let state = write_file(&map.as_ref().unwrap().ngp, DcxType::None).ok().map(|file| Hash::of(&file));
        assert_eq!(&json!(state), refused_state.unwrap_or(&line["State"]), "{world} {i}: {line}");
    }
}

#[test]
fn ds2() {
    check("ds2");
}

#[test]
fn ds2s() {
    check("ds2s");
}
