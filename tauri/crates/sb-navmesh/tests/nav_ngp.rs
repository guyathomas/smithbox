//! Compares the edits, checks and drawings of NGP files with the Navigation tool's (tauri/parity, MaptoolsNavNgp.cs).

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::*;
use sb_containers::{write_file, DcxType};
use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_nav::ngp::{ids, Mesh, NgpVersion, SplitNode};
use sb_nav::Ngp;
use sb_navmesh::nav_model::overlay::{Overlay, OverlayLayer};
use sb_navmesh::nav_model::EditError;
use sb_navmesh::nav_ngp::flags::NgpColorBy;
use sb_navmesh::nav_ngp::geometry::{self, NgpVertexFile, PlacedBox};
use sb_navmesh::nav_ngp::strips::{self, DropSettings, Strip};
use sb_navmesh::nav_ngp::{self, models, overlay, rebuild, validator, NgpGameProfile, NgpMap, NgpPart};
use serde_json::{json, Value};

fn file(world: &str) -> Vec<u8> {
    std::fs::read(path(&format!("nav_ngp/{world}.script.ngp"))).unwrap()
}

fn hash_of(points: impl IntoIterator<Item = Vector3>) -> String {
    points.into_iter().fold(Hash::new(), Hash::point).to_string()
}

fn points(value: &Value) -> Vec<Vector3> {
    value.as_array().unwrap().iter().map(point).collect()
}

fn indices(value: &Value) -> Vec<usize> {
    value.as_array().unwrap().iter().map(|index| index.as_u64().unwrap() as usize).collect()
}

fn batches(overlay: &Overlay) -> Value {
    let batches = overlay.batches().iter().map(|batch| {
        let points = batch.lines.iter().flatten().chain(batch.triangles.iter().flatten());
        json!({
            "Layer": format!("{:?}", batch.layer), "Key": batch.key, "FaceCount": batch.face_count,
            "Lines": batch.lines.len(), "Hash": hash_of(points.copied()),
        })
    });
    batches.collect()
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
        return Some(models::moved(&ngp.meshes[from as usize], point(&args["By"])));
    }
    let polygons: Vec<_> = args["Polygons"].as_array().unwrap().iter().map(points).collect();
    models::from_polygons(&polygons, args["Slot"].as_i64().unwrap() as i32)
}

fn strip(strip: &Strip) -> Value {
    let mesh = |mesh: Option<usize>| mesh.map_or(-1, |mesh| mesh as i32);
    // C# doesn't say the upper mesh of a drop
    let top = strip.top_mesh.filter(|_| strip.bottom_points == 0);
    let heights = [strip.bottom, strip.top, strip.min_slope].map(f32::to_le_bytes);
    json!({
        "Mesh": strip.mesh, "Changed": strip.changed, "Meshes": [mesh(strip.bottom_mesh), mesh(top)],
        "StripFaces": strip.strip_faces, "LandingFaces": strip.landing_faces, "Facing": strip.facing,
        "BottomPoints": strip.bottom_points, "Notes": strip.notes, "Heights": Hash::of(&heights.concat()),
        "Joined": [strip.bottom_mesh.is_some(), strip.top_mesh.is_some()],
    })
}

/// The step of a line, and what it gives.
fn step(map: &mut NgpMap, parts: &[NgpPart], op: &str, args: &Value) -> Result<Value, EditError> {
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
        "Validate" => {
            let issues = validator::validate(map);
            let mut codes = BTreeMap::<_, usize>::new();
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
            rebuild::set_vertices(&mut map.ngp, &vertices)?;
            Value::Null
        }
        "AddMesh" => {
            let mesh = made(&map.ngp, args);
            let is_made = mesh.is_some();
            mesh.map_or(Ok(()), |mesh| models::add_mesh(&mut map.ngp, mesh))?;
            json!(is_made)
        }
        "ReplaceMesh" => {
            let mesh = made(&map.ngp, &args["With"]);
            let is_made = mesh.is_some();
            mesh.map_or(Ok(()), |mesh| models::replace_mesh(&mut map.ngp, index("Mesh"), mesh))?;
            json!(is_made)
        }
        "RemoveMesh" => {
            models::remove_mesh(&mut map.ngp, index("Mesh"))?;
            Value::Null
        }
        "Rebuild" => {
            let meshes: BTreeSet<_> = indices(&args["Meshes"]).into_iter().collect();
            rebuild::rebuild(&mut map.ngp, &meshes, args["Keeps"].as_bool().unwrap())?;
            Value::Null
        }
        "Ladder" => {
            let [foot, forward] = ["Foot", "Forward"].map(|name| point(&args[name]));
            let fallback = usize::try_from(args["Fallback"].as_i64().unwrap()).ok();
            strip(&strips::add_ladder(&mut map.ngp, foot, forward, number(&args["Top"]), fallback)?)
        }
        "Drop" => {
            let [run, min_drop, max_drop, snap] = ["Run", "Min", "Max", "Snap"].map(|name| number(&args[name]));
            let settings = DropSettings { run, min_drop, max_drop, snap };
            strip(&strips::add_drop(&mut map.ngp, index("Mesh"), [index("A"), index("B")], &settings)?)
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
            let names = models::new_names(map, &taken);
            map.parts = whole;
            json!(names)
        }
        "Vertices" => {
            let mut file = NgpVertexFile::new(map, index("Mesh")).unwrap();
            let near = file.vertices.falloff(point(&args["Near"]), 1.0, 3.0);
            file.vertices.move_by(&near, point(&args["By"]));
            let hit = file.ray_cast(point(&args["Origin"]), point(&args["Direction"]));
            let mut result = json!({
                "MovedCount": file.vertices.moved_count(), "Hash": hash_of(file.vertices.now().iter().copied()),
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
                "Flags" => NgpColorBy::Flags,
                "Type" => NgpColorBy::Type,
                "Level" => NgpColorBy::Level,
                _ => NgpColorBy::Attributes,
            };
            let gate = usize::try_from(args["Gate"].as_i64().unwrap()).ok();
            batches(&overlay::build(map, layers, color_by, &moved, &is_shown, gate))
        }
        "Pick" => {
            let hit = overlay::pick(map, point(&args["Origin"]), point(&args["Direction"]), &moved, &is_shown);
            json!(hit.map(|hit| json!({
                "Mesh": hit.entry, "Face": hit.face,
                "Hash": Hash::new().bytes(&hit.distance.to_le_bytes()).point(hit.point).to_string(),
                "Outline": batches(&overlay::highlight(map, hit.entry, hit.face, moved(hit.entry))),
            })))
        }
        "PickGate" => {
            let ray = [point(&args["Origin"]), point(&args["Direction"])];
            let gate = overlay::pick_gate(map, ray[0], ray[1], number(&args["Within"]));
            json!(gate.map_or(-1, |gate| gate as i32))
        }
        "Boxes" => {
            let placed = |world: &Value| PlacedBox {
                world: matrix(world),
                min: Vector3::new(-2.0, -1.0, -1.0),
                max: Vector3::new(1.0, 2.0, 3.0),
            };
            let boxes: Vec<_> = args["Boxes"].as_array().unwrap().iter().map(placed).collect();
            faces(&geometry::faces_in_boxes(map, &boxes, number(&args["Margin"])))
        }
        "Steep" => {
            let kind = args["Type"].as_u64().unwrap() as u32;
            faces(&geometry::steep_faces(map, number(&args["Slope"]), kind, &is_shown))
        }
        op => panic!("{op}"),
    })
}

fn matrix(bits: &Value) -> Matrix4x4 {
    let value = |i: usize| f32::from_bits(bits[i].as_i64().unwrap() as i32 as u32);
    let row = |row: usize| Vector4::new(value(row), value(row + 1), value(row + 2), value(row + 3));
    Matrix4x4::from_rows([row(0), row(4), row(8), row(12)])
}

fn check_groups(args: &Value, result: &Value) {
    let [sources, used] =
        ["Sources", "Used"].map(|name| serde_json::from_value::<Vec<[u32; 4]>>(args[name].clone()).unwrap());
    let (bit, is_from_sources) = match models::new_group_bit(&sources, &used) {
        Some((bit, is_from_sources)) => (Some(bit), is_from_sources),
        None => (None, false),
    };
    let groups = bit.map(models::group_of).unwrap_or_default();
    let bit = bit.map_or(-1, |bit| bit as i32);
    assert_eq!(json!({ "Bit": bit, "FromSources": is_from_sources, "Groups": groups }), *result);
}

fn check(world: &str) {
    let mut read = None;
    let mut map = None;
    for (i, line) in lines(&format!("nav_ngp/{world}.jsonl")).iter().enumerate() {
        let (op, args) = (line["Op"].as_str().unwrap(), &line["Args"]);
        let result = match op {
            "Groups" => {
                check_groups(args, &line["Result"]);
                continue;
            }
            "Read" => {
                let profile = NgpGameProfile::of_game(args["Game"].as_str().unwrap()).unwrap();
                let parts: Vec<[String; 2]> = serde_json::from_value(args["Parts"].clone()).unwrap();
                let parts: Vec<_> = parts.into_iter().map(|[name, model]| NgpPart { name, model }).collect();
                let (id, offset) = (args["MapId"].as_str().unwrap(), point(&args["Offset"]));
                let files = |path: &str| Ok((path == format!("/map/{id}/{id}.ngp")).then(|| file(world)));
                let options = Default::default();
                let made = nav_ngp::read(id, profile, &options, parts.clone(), offset, &files).unwrap().unwrap();
                assert!(nav_ngp::read(id, profile, &options, parts, offset, &|_| Ok(None)).unwrap().is_none());
                read = Some(made.clone());
                let labels = (0..made.ngp.meshes.len()).map(|mesh| made.label(mesh)).collect::<Vec<_>>();
                map = Some(made);
                Ok(json!(labels))
            }
            "Reset" => {
                map = read.clone();
                Ok(Value::Null)
            }
            _ => step(map.as_mut().unwrap(), &read.as_ref().unwrap().parts, op, args),
        };
        match result {
            Ok(result) => assert_eq!(result, line["Result"], "{world} {i}: {line}"),
            Err(EditError::Refused(error)) => assert_eq!(json!(error), line["Error"], "{world} {i}: {line}"),
            Err(EditError::Failed(error)) => panic!("{world} {i}: {error} {line}"),
        }
        // Files with too few flags can't be written
        let state = write_file(&map.as_ref().unwrap().ngp, DcxType::None).ok().map(|file| Hash::of(&file));
        assert_eq!(json!(state), line["State"], "{world} {i}: {line}");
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
