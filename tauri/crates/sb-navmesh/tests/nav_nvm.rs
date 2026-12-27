//! Compares the edits, checks and drawings of NVM, MCP and MCG files with the Navigation tool's (tauri/parity,
//! MaptoolsNavNvm.cs).

mod common;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use common::*;
use sb_containers::binder::Bnd3;
use sb_containers::{read_file, write_file, DcxType};
use sb_io::Vector3;
use sb_nav::Nvm;
use sb_navmesh::nav_model::overlay::{Overlay, OverlayLayer};
use sb_navmesh::nav_model::EditError;
use sb_navmesh::nav_nvm::faces::NvmVertexFile;
use sb_navmesh::nav_nvm::overlay::NvmSelection;
use sb_navmesh::nav_nvm::{self, edit, faces, models, overlay, part_world, validator, NvmGameProfile, NvmMap, NvmPart};
use sb_navmesh::nav_rules::face_add::FaceCorner;
use serde_json::{json, Value};

fn file(world: &str, extension: &str) -> Vec<u8> {
    std::fs::read(path(&format!("nav_nvm/{world}.{extension}"))).unwrap()
}

fn bytes_of(nvm: &Nvm) -> Vec<u8> {
    write_file(nvm, DcxType::None).unwrap()
}

fn state(map: &NvmMap) -> String {
    let mut hash = Hash::new();
    for file in &map.files {
        hash = hash.bytes(file.name.as_bytes()).bytes(&bytes_of(&file.nvm));
    }
    if let Some(mcp) = &map.mcp {
        hash = hash.bytes(&write_file(mcp, DcxType::None).unwrap());
    }
    if let Some(mcg) = &map.mcg {
        hash = hash.bytes(&write_file(mcg, DcxType::None).unwrap());
    }
    hash.to_string()
}

fn hash_of(points: impl IntoIterator<Item = Vector3>) -> String {
    points.into_iter().fold(Hash::new(), Hash::point).to_string()
}

fn points(value: &Value) -> Vec<Vector3> {
    value.as_array().unwrap().iter().map(point).collect()
}

fn int(value: &Value) -> i32 {
    value.as_i64().unwrap() as i32
}

fn ints(value: &Value) -> Vec<i32> {
    value.as_array().unwrap().iter().map(int).collect()
}

fn names(value: &Value) -> Vec<String> {
    value.as_array().unwrap().iter().map(|name| name.as_str().unwrap().to_owned()).collect()
}

fn part(value: &Value) -> NvmPart {
    let text = |name: &str| value[name].as_str().unwrap().to_owned();
    let [position, rotation, scale] = ["Position", "Rotation", "Scale"].map(|name| point(&value[name]));
    NvmPart { name: text("Name"), model: text("Model"), position, rotation, scale }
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

fn spoil(map: &mut NvmMap, args: &Value) {
    let [i, room] = ["I", "Room"].map(|name| args[name].as_u64().unwrap() as usize);
    let value = int(&args["Value"]);
    let file = map.rooms[room].file.unwrap();
    let nvm = Arc::make_mut(&mut map.files[file].nvm);
    let (mcp, mcg) = (map.mcp.as_mut().unwrap(), map.mcg.as_mut().unwrap());
    match int(&args["Kind"]) {
        0 => nvm.triangles[i].vertex_index2 = value,
        1 => nvm.triangles[i].edge_index3 = value,
        2 => nvm.entities[i].triangle_indices.push(value),
        3 => {
            let far = nvm.root_box.child_box2.as_mut().unwrap().child_box3.as_mut().unwrap();
            far.child_box1.as_mut().unwrap().triangle_indices.push(value);
        }
        4 => nvm.root_box.max_value_corner -= Vector3::splat(value as f32),
        5 => mcp.rooms[i].connected_room_indices.push(value),
        6 => mcp.rooms[i].local_index = value,
        7 => mcp.rooms[i].map_id = mcp.rooms[i].map_id.wrapping_add_signed(value),
        8 => mcp.rooms[i].bounding_box_min.y -= value as f32,
        9 => mcg.edges[i].node_index_b = value,
        10 => mcg.edges[i].mcp_room_index = value,
        11 => mcg.edges[i].unk_indices_a.push(value),
        12 => mcg.edges[i].map_id = map.map_uid.wrapping_add_signed(value),
        13 => mcg.nodes[i].position.x += value as f32 * 1.37,
        14 => mcg.nodes[i].connected_edge_indices[0] = value,
        _ => mcg.nodes[i].connected_node_indices[0] = value,
    }
}

/// The step of a line, and what it gives.
fn step(map: &mut NvmMap, world: &str, op: &str, args: &Value) -> Result<Value, EditError> {
    let index = |name: &str| args[name].as_u64().unwrap() as usize;
    let room = || index("Room");
    // What is hidden, and the vertices that are elsewhere
    let hidden = args["Hidden"].as_array().map(|_| ints(&args["Hidden"])).unwrap_or_default();
    let is_shown = |r: usize| !hidden.contains(&(r as i32));
    let moved_room = args["Moved"].as_i64().and_then(|r| usize::try_from(r).ok());
    let elsewhere: Option<Vec<_>> = moved_room.and_then(|r| {
        let vertices = &map.nvm(r)?.vertices;
        Some(vertices.iter().map(|&vertex| vertex + Vector3::new(0.5, 1.0, 0.0)).collect())
    });
    let moved = |r: usize| elsewhere.as_deref().filter(|_| moved_room == Some(r));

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
            spoil(map, args);
            Value::Null
        }
        "Move" => {
            let file = map.rooms[room()].file.unwrap();
            let before = map.files[file].nvm.clone();
            let mut vertices = before.vertices.clone();
            for by in args["Moves"].as_array().unwrap() {
                vertices[by["Vertex"].as_u64().unwrap() as usize] += point(&by["By"]);
            }
            assert_eq!(edit::with_vertices(&before, &vertices[1..]), None);
            map.files[file].nvm = Arc::new(edit::with_vertices(&before, &vertices).unwrap());
            let rooms = (0..map.rooms.len()).filter(|&r| map.rooms[r].file == Some(file));
            let rooms: Vec<_> = rooms.map(|r| (r, &*before)).collect();
            let nodes = edit::follow_gates(map, &rooms.iter().copied().collect::<HashMap<_, _>>());
            json!({ "Nodes": nodes, "Boxes": edit::fit_room_boxes(map, &rooms) })
        }
        "Entity" => {
            let file = map.rooms[room()].file.unwrap();
            let entity = usize::try_from(args["Entity"].as_i64().unwrap()).unwrap_or(usize::MAX);
            let nvm = Arc::make_mut(&mut map.files[file].nvm);
            edit::set_entity(nvm, entity, int(&args["Id"]), &ints(&args["Triangles"]));
            Value::Null
        }
        "MoveNode" => {
            edit::move_node(map.mcg.as_mut().unwrap(), index("Node"), point(&args["To"]));
            Value::Null
        }
        "RemoveEdge" => {
            edit::remove_edge(map.mcg.as_mut().unwrap(), index("Edge"));
            Value::Null
        }
        "AddEdge" => {
            edit::add_edge(map, [index("A"), index("B")], room(), number(&args["Cost"]));
            Value::Null
        }
        "Gate" => {
            let near = edit::gate_triangles_near(map, room(), point(&args["At"]));
            let node: Vec<_> = edit::node_triangles(map, index("Node")).iter().map(|&(r, t)| [r as i32, t]).collect();
            json!({ "Near": near, "Node": node })
        }
        "AddNode" => {
            models::add_node(map.mcg.as_mut().unwrap(), point(&args["At"]));
            Value::Null
        }
        "RemoveNode" => {
            models::remove_node(map.mcg.as_mut().unwrap(), index("Node"));
            Value::Null
        }
        "AddFace" => {
            let corner = |corner: &Value| match usize::try_from(corner["V"].as_i64().unwrap()) {
                Ok(vertex) => FaceCorner::Existing(vertex),
                Err(_) => FaceCorner::New(point(&corner["P"])),
            };
            let corners: Vec<_> = args["Corners"].as_array().unwrap().iter().map(corner).collect();
            let file = map.rooms[room()].file.unwrap();
            let nvm = Arc::make_mut(&mut map.files[file].nvm);
            let added = faces::add(nvm, &corners.try_into().unwrap())?;
            json!({
                "Face": nvm.triangles.len() - 1, "Joined": added.joined, "NewVertices": added.new_vertices,
                "DataFrom": added.data_from.map_or(-1, |face| face as i32),
            })
        }
        "RemoveFace" => {
            let removed = faces::remove(map, room(), index("Face"))?;
            json!({ "VerticesRemoved": removed.vertices_removed, "Opened": removed.opened })
        }
        "MarkGates" => json!(models::mark_gates(map, room(), number(&args["Tolerance"]))),
        "FindGates" => {
            models::find_edge_gates(map, room());
            Value::Null
        }
        "NodesOnGates" => json!(models::nodes_on_gates(map, room(), number(&args["Within"]))),
        "Link" => json!(models::link_room(map, room(), number(&args["Within"]))),
        "AddRoom" => {
            let nvm = map.files[map.rooms[room()].file.unwrap()].nvm.clone();
            let world = part_world(point(&args["Position"]), point(&args["Rotation"]), Vector3::ONE);
            models::add_room(map, &nvm, &world);
            Value::Null
        }
        "RemoveRoom" => {
            models::remove_room(map, room());
            Value::Null
        }
        "Overlay" => {
            let layers = names(&args["Layers"]);
            let layers = OverlayLayer::ALL.into_iter().filter(|layer| layers.contains(&format!("{layer:?}"))).collect();
            let chosen = |name: &str| usize::try_from(args[name].as_i64().unwrap()).ok();
            let selection = NvmSelection {
                entity: chosen("Entity").map(|entity| (room(), entity)),
                node: chosen("Node"),
                edge: chosen("Edge"),
            };
            batches(&overlay::build(map, layers, &moved, &is_shown, &selection))
        }
        "Pick" => {
            let hit = overlay::pick(map, point(&args["Origin"]), point(&args["Direction"]), &moved, &is_shown);
            json!(hit.map(|hit| json!({
                "Room": hit.entry, "Triangle": hit.face,
                "Hash": Hash::new().bytes(&hit.distance.to_le_bytes()).point(hit.point).to_string(),
                "Outline": batches(&overlay::highlight(map, hit.entry, hit.face, moved(hit.entry))),
            })))
        }
        "PickNode" => {
            let ray = [point(&args["Origin"]), point(&args["Direction"])];
            let node = overlay::pick_node(map, ray[0], ray[1], number(&args["Within"]));
            json!(node.map_or(-1, |node| node as i32))
        }
        "Vertices" => {
            let mut file = NvmVertexFile::new(map, room()).unwrap();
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
        "UpdateBinder" => {
            let mut binder = read_file::<Bnd3>(&file(world, "nvmbnd")).unwrap().0;
            match args["Order"].as_str().unwrap() {
                "Reversed" => binder.files.reverse(),
                "Empty" => binder.files.clear(),
                _ => (),
            }
            for name in names(&args["Fresh"]) {
                let end = format!("\\{name}.nvm");
                binder.files.retain(|file| !file.name.as_ref().unwrap().ends_with(&end));
            }
            let [edited, added, removed] = ["Edited", "Added", "Removed"].map(|name| names(&args[name]));
            models::update_binder(&mut binder, map, &edited, &added, &removed).unwrap();
            let files = binder.files.iter().map(|file| format!("{} {}", file.id, file.name.as_ref().unwrap()));
            let hash = binder.files.iter().fold(Hash::new(), |hash, file| hash.bytes(&file.bytes));
            json!({ "Files": files.collect::<Vec<_>>(), "Hash": hash.to_string() })
        }
        "NewNames" => match models::new_names(map, &names(&args["Taken"])) {
            Some((model, file)) => json!([model, file]),
            None => json!([null, null]),
        },
        op => panic!("{op}"),
    })
}

fn check(world: &str) {
    let mut read = None;
    let mut map = None;
    for (i, line) in lines(&format!("nav_nvm/{world}.jsonl")).iter().enumerate() {
        let (op, args) = (line["Op"].as_str().unwrap(), &line["Args"]);
        let result = match op {
            "FromPolygons" => {
                let polygons: Vec<_> = args["Polygons"].as_array().unwrap().iter().map(points).collect();
                let nvm = models::from_polygons(&polygons, world == "des", number(&args["Padding"]));
                assert_eq!(json!(Hash::of(&bytes_of(&nvm))), line["Result"], "{world} {i}");
                continue;
            }
            "Facing" => {
                let mut triangles = points(args);
                models::facing_up(&mut triangles);
                assert_eq!(json!(hash_of(triangles)), line["Result"], "{world} {i}");
                continue;
            }
            "Read" => {
                let profile = NvmGameProfile::of_game(args["Game"].as_str().unwrap()).unwrap();
                let parts: Vec<_> = args["Parts"].as_array().unwrap().iter().map(part).collect();
                let id = args["MapId"].as_str().unwrap();
                let files = |path: &str| {
                    // The compressed binder isn't there, but one without compression is
                    let extension = path.strip_prefix(&format!("/map/{id}/{id}.")).unwrap();
                    Ok((extension != "nvmbnd.dcx").then(|| file(world, extension)))
                };
                let made = nav_nvm::read(id, profile, &Default::default(), &parts, &files).unwrap().unwrap();
                assert!(nav_nvm::read(id, profile, &Default::default(), &parts, &|_| Ok(None)).unwrap().is_none());
                read = Some(made.clone());
                map = Some(made);
                let map = map.as_ref().unwrap();
                let rooms = map.rooms.iter().map(|room| {
                    let mut value = json!({ "World": matrix_bits(&room.world) });
                    if let Some(file) = room.file {
                        value["File"] = json!(map.files[file].name);
                    }
                    value
                });
                Ok(rooms.collect())
            }
            "Reset" => {
                map = read.clone();
                Ok(Value::Null)
            }
            _ => step(map.as_mut().unwrap(), world, op, args),
        };
        match result {
            Ok(result) => assert_eq!(result, line["Result"], "{world} {i}: {line}"),
            Err(EditError::Refused(error)) => assert_eq!(json!(error), line["Error"], "{world} {i}: {line}"),
            Err(EditError::Failed(error)) => panic!("{world} {i}: {error} {line}"),
        }
        assert_eq!(json!(state(map.as_ref().unwrap())), line["State"], "{world} {i}: {line}");
    }
}

#[test]
fn des() {
    check("des");
}

#[test]
fn ds1() {
    check("ds1");
}

#[test]
fn ds1r() {
    check("ds1r");
}
