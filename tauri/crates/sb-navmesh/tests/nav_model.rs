//! Compares with what the Navigation tool reads from the test maps and does to them (tauri/parity, MaptoolsNavModel.cs).

mod common;

use std::sync::Arc;

use common::*;
use sb_containers::{write_file, DcxType};
use sb_hkgeom::nav::NavMesh;
use sb_io::{Matrix4x4, Vector3};
use sb_navmesh::nav_model::edit::{self, ModelEdit};
use sb_navmesh::nav_model::gates::{self, GateEdit, GateState, GateStatus};
use sb_navmesh::nav_model::overlay::{self, Overlay, OverlayLayer, OverlayLayers};
use sb_navmesh::nav_model::profile::{self, NavGameProfile};
use sb_navmesh::nav_model::*;
use sb_navmesh::nav_model::{setups, tree};
use serde_json::{json, Value};

const PROFILES: [&NavGameProfile; 7] =
    [&profile::ER, &profile::NR, &profile::DB_NT, &profile::AC6, &profile::DS3, &profile::BB, &profile::SDT];

fn strings(value: &Value) -> Vec<&str> {
    value.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect()
}

/// A position that is -1 for none.
fn index(value: Option<usize>) -> Value {
    json!(value.map_or(-1, |i| i as i64))
}

fn number(value: &Value) -> f32 {
    match value.as_str() {
        Some(name) => {
            name.parse().unwrap_or_else(|_| if name == "-Infinity" { f32::NEG_INFINITY } else { f32::INFINITY })
        }
        None => value.as_f64().unwrap() as f32,
    }
}

#[test]
fn rules() {
    let rules: Value = serde_json::from_str(&text("nav_model/rules.json")).unwrap();
    let maps = strings(&rules["Maps"]);
    for (profile, expected) in PROFILES.into_iter().zip(rules["Profiles"].as_array().unwrap()) {
        let name_ids = maps.iter().flat_map(|map| {
            [(0, 0), (17, 1000), (300, 999_999), (4, 1_000_000), (5, -1)]
                .map(|(position, model_id)| profile.expected_name_id(map, position, model_id))
        });
        let actual = json!({
            "Game": profile.game,
            "Sets": profile.sets().len(),
            "Slots": ([0, 3, 40].map(|count| profile.gate_cost_slots(count))),
            "Folders": maps.iter().map(|map| profile.map_folder(map)).collect::<Vec<_>>(),
            "NameIds": name_ids.collect::<Vec<_>>(),
            "Mirrors": ([0, 1_010_000_000, u32::MAX].map(|id| [profile.mirror_of(id), profile.unmirror_of(id)]).concat()),
        });
        assert_eq!(&actual, expected);
    }
    let games = ["DS1", "DB", "SDT", "", "NR"].map(|game| NavGameProfile::of_game(game).game);
    assert_eq!(json!(games), rules["For"]);

    for name in rules["Names"].as_array().unwrap() {
        let text = name["Name"].as_str().unwrap();
        let kind = BinderKind::of_name(text);
        assert_eq!(json!(kind.map(|kind| kind.to_string())), name["Kind"], "{text}");
        assert_eq!(json!(kind.map(|kind| kind.ids().start)), name["Range"], "{text}");
        assert_eq!(json!(model_id_of_name(text)), name["ModelId"], "{text}");
    }
    for id in rules["Ids"].as_array().unwrap() {
        let kind = BinderKind::of_id(id["Id"].as_i64().unwrap() as i32);
        assert_eq!(json!(kind.map(|kind| kind.to_string())), id["Kind"], "{id}");
    }
    for map in rules["Packed"].as_array().unwrap() {
        assert_eq!(json!(packed_map_id(map["Map"].as_str().unwrap())), map["Id"], "{map}");
    }
    for cost in rules["Costs"].as_array().unwrap() {
        assert_eq!(json!(gates::encode_cost(number(&cost["Metres"]))), cost["Cost"], "{cost}");
    }
    for cost in rules["Metres"].as_array().unwrap() {
        let metres = gates::cost_metres(cost["Cost"].as_i64().unwrap() as i16);
        assert_eq!(metres, cost["Metres"].as_f64().map(|metres| metres as f32), "{cost}");
    }
    let bits = |bits: &[(u32, &str)]| {
        json!(bits.iter().map(|(bit, name)| json!({ "Bit": bit, "Name": name })).collect::<Vec<_>>())
    };
    assert_eq!(bits(&FACE_DATA_BITS), rules["FaceBits"]);
    assert_eq!(bits(&EDGE_DATA_BITS), rules["EdgeBits"]);

    let coarse = NavGenParameters { contour_error: 0.3, ..NavGenParameters::default_o() };
    let parameters = [
        NavGenParameters::default(),
        NavGenParameters::default_o(),
        NavGenParameters::default_n().with_shape(NavFaceShape::Triangles),
        coarse.with_shape(NavFaceShape::Triangles),
    ];
    for (actual, expected) in parameters.iter().zip(rules["Parameters"].as_array().unwrap()) {
        assert_parameters(actual, expected);
    }

    let names = [
        "m60_44_36_10_m60_44_37_00",
        "m60_43_36_00_m60_44_36_10",
        "m60_44_36_00_m60_44_36_01",
        "m60_44_36_10",
        "m60_44_36_10_m60_44_37_000",
    ];
    assert_eq!(json!(nvc_names_for("m60_44_36_10", names)), rules["NvcNames"]);
}

fn assert_parameters(p: &NavGenParameters, expected: &Value) {
    let floats = [
        ("CellSize", p.cell_size),
        ("CellHeight", p.cell_height),
        ("MaxSlope", p.max_slope),
        ("AgentHeight", p.agent_height),
        ("AgentRadius", p.agent_radius),
        ("MaxClimb", p.max_climb),
        ("MinRegionArea", p.min_region_area),
        ("MergeRegionArea", p.merge_region_area),
        ("MaxEdgeLength", p.max_edge_length),
        ("MaxEdgeError", p.max_edge_error),
        ("FaceSize", p.face_size),
        ("TriangleEdge", p.triangle_edge),
        ("ContourError", p.contour_error),
        ("ContourMinEdge", p.contour_min_edge),
        ("SimplifyError", p.simplify_error),
        ("Spill", p.spill),
        ("JumpHeight", p.jump_height),
        ("FallHeight", p.fall_height),
        ("LinkReach", p.link_reach),
    ];
    for (name, value) in floats {
        assert_eq!(value, number(&expected[name]), "{name}");
    }
    assert_eq!(json!(p.max_vertices_per_face), expected["MaxVerticesPerFace"]);
    assert_eq!(json!(format!("{:?}", p.shape)), expected["Shape"]);
    let switches = [
        ("SnapToCollision", p.snap_to_collision),
        ("Simplify", p.simplify),
        ("TrianglesOnly", p.triangles_only),
        ("Links", p.links),
    ];
    for (name, value) in switches {
        assert_eq!(json!(value), expected[name], "{name}");
    }
    let borders = usize::from(expected.get("Borders").is_some());
    assert_eq!(
        (p.borders.len(), expected.as_object().unwrap().len()),
        (0, floats.len() + switches.len() + 2 + borders)
    );
}

/// A map and the steps that were done to it.
struct Script {
    world: &'static str,
    header: Value,
    map: NavigationMap,
}

#[test]
fn er() {
    run("er");
}

#[test]
fn er_tile() {
    run("er_tile");
}

#[test]
fn nr() {
    run("nr");
}

#[test]
fn db_nt() {
    run("db_nt");
}

#[test]
fn ac6() {
    run("ac6");
}

#[test]
fn ds3() {
    run("ds3");
}

#[test]
fn bb() {
    run("bb");
}

#[test]
fn sdt() {
    run("sdt");
}

fn run(world: &'static str) {
    let text = text(&format!("nav_model/{world}.jsonl"));
    let mut lines = text.lines().map(|line| serde_json::from_str::<Value>(line).unwrap());
    let header = lines.next().unwrap();
    let map = read(world, &header);
    assert_read(&map, &header);
    let mut script = Script { world, header, map };
    for (i, step) in lines.enumerate() {
        script.step(&step, &format!("{world}, line {}: {} {}", i + 2, step["Op"], step["Args"]));
    }
}

fn read(world: &str, header: &Value) -> NavigationMap {
    let nvcs: Vec<_> = strings(&header["Nvcs"]).into_iter().map(str::to_owned).collect();
    read_map(world, header["Game"].as_str().unwrap(), header["MapId"].as_str().unwrap(), &nvcs)
}

fn assert_read(map: &NavigationMap, expected: &Value) {
    assert_eq!(json!(map.name_base), expected["NameBase"]);
    assert_eq!(json!(map_uid(&map.nva)), expected["MapUid"]);
    assert_eq!(state(map), expected["State"]);
    assert_eq!(json!(connections(map).count()), expected["Connections"]);
    assert_eq!(json!(connections(map).filter(|c| c.is_cross_map()).count()), expected["CrossMap"]);

    let files = map.files.values().map(|file| {
        let mesh = file.mesh.as_ref().unwrap();
        json!({
            "Name": file.name, "BinderId": file.binder_id, "HasMediator": file.has_mediator, "FaceCount": file.face_count(),
            "Trees": tree::trees_of(&file.document, file.mesh_id.unwrap()).unwrap().len(),
            "Tree": tree_hash(mesh),
            "Written": document_hash(&file.document),
        })
    });
    assert_eq!(json!(files.collect::<Vec<_>>()), expected["Files"]);

    let entries = map.navmeshes().iter().enumerate().map(|(i, entry)| {
        json!({
            "Set": format!("{:?}", set_of(entry, map.profile)), "Quarter": quarter_of(entry, map.profile), "File": map.file_name_of(entry),
            "FileFromEntry": file_name_from_entry(&map.map_id, entry, map.profile, map.files.keys().map(String::as_str)),
            "InSets": ([NavmeshSet::N, NavmeshSet::O].map(|set| index(entry_in_set(map.navmeshes(), i, set, map.profile)))),
            "ToMap": matrix_bits(&entry_to_map(entry)), "IsPlaced": entry_placement(entry).is_some(),
        })
    });
    for ((i, actual), expected) in entries.enumerate().zip(expected["Entries"].as_array().unwrap()) {
        let quarter = actual["Quarter"].is_null().then_some(&Value::Null);
        assert_eq!(quarter.or(actual.get("Quarter")), Some(&expected["Quarter"]), "entry {i}");
        for name in ["Set", "File", "FileFromEntry", "InSets", "ToMap", "IsPlaced"] {
            assert_eq!(actual[name], expected[name], "entry {i}, {name}");
        }
    }
}

fn tree_hash(mesh: &NavMesh) -> String {
    let tree = tree::build(mesh).unwrap();
    let corner = |v: sb_io::Vector4| sb_io::Vector3::new(v.x, v.y, v.z);
    let hash = Hash::new().point(corner(tree.domain.min)).point(corner(tree.domain.max));
    let hash = hash.bytes(&tree.domain.min.w.to_le_bytes()).bytes(&tree.domain.max.w.to_le_bytes());
    let node = |hash: Hash, node: &sb_hkgeom::nav::NavTreeNode| {
        hash.bytes(&node.xyz).bytes(&[node.hi_data]).bytes(&i32::from(node.lo_data).to_le_bytes())
    };
    tree.nodes.iter().fold(hash, node).to_string()
}

/// The hash of the map's NVA and NVC files.
fn state(map: &NavigationMap) -> String {
    let hash = Hash::new().bytes(&write_file(&map.nva, DcxType::None).unwrap());
    map.nvcs.iter().fold(hash, |hash, nvc| hash.bytes(&write_file(&nvc.nvc, DcxType::None).unwrap())).to_string()
}

fn overlay_value(overlay: &Overlay) -> Value {
    let batches = overlay.batches().iter().map(|batch| {
        let hash = batch.lines.iter().flatten().fold(Hash::new(), |hash, &point| hash.point(point));
        let hash = batch.triangles.iter().flatten().fold(hash, |hash, &point| hash.point(point));
        json!({
            "Layer": batch.layer as u8, "Key": batch.key, "Lines": batch.lines.len(), "Triangles": batch.triangles.len(),
            "FaceCount": batch.face_count, "Hash": hash.to_string(),
        })
    });
    json!({ "UserEdgesWithoutTarget": overlay.user_edges_without_target, "Batches": batches.collect::<Vec<_>>() })
}

fn matrix(value: &Value) -> Matrix4x4 {
    let row = |i: usize| {
        let at = |k: usize| f32::from_bits(value[4 * i + k].as_i64().unwrap() as i32 as u32);
        sb_io::Vector4::new(at(0), at(1), at(2), at(3))
    };
    Matrix4x4::from_rows([row(0), row(1), row(2), row(3)])
}

fn set(value: &Value) -> NavmeshSet {
    if value == "O" {
        NavmeshSet::O
    } else {
        NavmeshSet::N
    }
}

fn gate_edit(edit: &GateEdit) -> Value {
    json!({ "Added": edit.added, "Removed": edit.removed, "Touched": edit.touched })
}

/// What an edit returned, or the name of the text that says why not.
fn split<T>(result: EditResult<T>) -> (Option<T>, Value) {
    match result {
        Ok(value) => (Some(value), Value::Null),
        Err(EditError::Refused(reason)) => (None, json!(reason)),
        Err(EditError::Failed(error)) => panic!("{error}"),
    }
}

impl Script {
    fn step(&mut self, step: &Value, what: &str) {
        let (args, map) = (&step["Args"], &mut self.map);
        let at = |name: &str| args[name].as_u64().unwrap() as usize;
        let to_map = |_: usize, entry: &sb_nav::nva::Navmesh| entry_to_map(entry);
        let before = map.clone();
        let mut files = None;
        let mut error = Value::Null;

        let mut gates_result = |result: EditResult<GateEdit>| {
            let (edit, refused) = split(result);
            error = refused;
            // C# also returns what it did when that is nothing
            gate_edit(&edit.unwrap_or_default())
        };

        let result = match step["Op"].as_str().unwrap() {
            "Reset" => {
                *map = read(self.world, &self.header);
                Value::Null
            }
            "Spoil" => {
                args["Changes"].as_array().unwrap().iter().for_each(|change| spoil(map, change));
                Value::Null
            }
            "Status" => {
                let entries = (0..map.navmeshes().len()).map(|owner| {
                    let gates = 0..map.navmeshes()[owner].gate_nodes.len();
                    json!({
                        "Gates": gates.clone().map(|gate| status_number(gates::status(map, owner, gate))).collect::<Vec<_>>(),
                        "Partners": gates.map(|gate| gates::partner(map, owner, gate)).collect::<Vec<_>>(),
                        "Neighbours": gates::neighbours(map, owner),
                    })
                });
                json!(entries.collect::<Vec<_>>())
            }
            "Rebuild" => {
                let owners: Vec<usize> = serde_json::from_value(args["Owners"].clone()).unwrap();
                gate_edit(&gates::rebuild(map, &owners, &to_map, number(&args["Join"])).unwrap())
            }
            "RebuildPairs" => {
                let pairs: Vec<(usize, usize)> = serde_json::from_value(args["Pairs"].clone()).unwrap();
                gate_edit(&gates::rebuild_pairs(map, &pairs, &to_map, gates::DEFAULT_RUN_JOIN).unwrap())
            }
            "AddGate" => {
                let near = args.get("Near").map(point);
                gates_result(gates::add(map, at("Owner"), at("Target"), near, &to_map))
            }
            "RemoveGate" => gate_edit(&gates::remove(map, at("Owner"), at("Gate"))),
            "MoveGate" => gates_result(gates::move_to(map, at("Owner"), at("Gate"), point(&args["To"]), &to_map)),
            "DragGate" => {
                let to = gates::drag_to(map, at("Owner"), at("Gate"), point(&args["To"]), &to_map).unwrap();
                to.map_or(Value::Null, bits)
            }
            "SetCost" => {
                gates::set_cost(map, at("Owner"), at("A"), at("B"), args["Cost"].as_i64().unwrap() as i16);
                Value::Null
            }
            "RecomputeCosts" => {
                gates::recompute_costs(map, at("Owner"), &to_map).unwrap();
                Value::Null
            }
            "Models" => {
                let model = |model: &NavmeshModel| {
                    json!({
                        "Id": model.model_id, "N": model.n_entry, "O": index(model.o_entry), "Quarters": model.quarters,
                        "IsPlaceholder": map.is_placeholder(model),
                    })
                };
                let entries = |models: Vec<NavmeshModel>| models.iter().map(|model| model.n_entry).collect::<Vec<_>>();
                let mut result = json!({
                    "All": map.models().iter().map(model).collect::<Vec<_>>(),
                    "Removable": entries(edit::removable(map)), "Free": entries(edit::free_slots(map)),
                    "NextId": edit::next_free_model_id(map, args["From"].as_i64().unwrap() as i32),
                });
                if let Some(reason) = edit::why_not_add(map) {
                    result["CanAdd"] = json!(reason);
                }
                result
            }
            op @ ("RemoveModel" | "Duplicate" | "Generate" | "AddModel") => {
                let model = |name: &str| map.models().into_iter().find(|m| m.n_entry == at(name)).unwrap();
                let document = |name: &str| Some(map.files[args.get(name)?.as_str().unwrap()].document.clone());
                let model_id = args.get("ModelId").map(|id| id.as_i64().unwrap() as i32);
                let (n, o) = (document("N"), document("O"));
                let result = match op {
                    "RemoveModel" => edit::remove(map, &model("Model")),
                    "Duplicate" => edit::duplicate(map, &model("Source"), &model("Slot"), point(&args["Offset"])),
                    "Generate" => edit::generate(map, &model("Target"), &n.unwrap(), o.as_ref(), model_id),
                    _ => {
                        let placed_as = args.get("PlacedAs").map(|entry| entry.as_u64().unwrap() as usize);
                        edit::add(map, model_id.unwrap(), &n.unwrap(), o.as_ref(), placed_as)
                    }
                };
                let (edit, refused) = split(result);
                error = refused;
                let edit = edit.unwrap_or_default();
                let result = model_edit(&edit);
                files = Some(edit.files);
                result
            }
            op @ ("AddSetup" | "RemoveSetup") => {
                let file = &map.files[args["File"].as_str().unwrap()];
                let result = if op == "AddSetup" {
                    let (from, to) = (point(&args["From"]), point(&args["To"]));
                    let is_both_ways = args["BothWays"].as_bool().unwrap();
                    let mesh = file.mesh.as_ref().unwrap();
                    let setup = setups::make(mesh, at("Face"), from, to, is_both_ways, map.profile).unwrap();
                    setups::add(file, setup.as_ref())
                } else {
                    setups::remove(file, at("Index"))
                };
                let (change, refused) = split(result);
                error = refused;
                files = change.map(|change| vec![change]);
                Value::Null
            }
            "Remap" => {
                let name_id = map.navmeshes()[at("Entry")].name_id;
                let without = |gone: i32| {
                    move |i: i32| match i.cmp(&gone) {
                        std::cmp::Ordering::Less => i,
                        std::cmp::Ordering::Equal => -1,
                        std::cmp::Ordering::Greater => i - 1,
                    }
                };
                let result = remap_navmesh(map, name_id, &without(at("Face") as i32), &without(at("Edge") as i32));
                json!({
                    "Changed": result.changed, "Dropped": result.dropped, "NvaChanged": result.is_nva_changed,
                    "Nvcs": result.nvcs_changed,
                })
            }
            "Overlay" => {
                let world = matrix(&args["World"]);
                let layers: Vec<u8> = serde_json::from_value(args["Layers"].clone()).unwrap();
                let layers: OverlayLayers = layers.into_iter().map(|layer| OverlayLayer::ALL[layer as usize]).collect();
                let only = args.get("Only").map(|only| only.as_u64().unwrap() as usize);
                let place = |_: usize, entry: &sb_nav::nva::Navmesh| entry_to_map(entry) * world;
                let filter = |i: usize, _: &sb_nav::nva::Navmesh| only.is_none_or(|only| only == i);
                overlay_value(&overlay::build(map, set(&args["Set"]), &place, &world, layers, &filter).unwrap())
            }
            "Pick" => {
                let (set, world) = (set(&args["Set"]), matrix(&args["World"]));
                let (from, direction) = (point_of_bits(&args["From"]), point_of_bits(&args["Direction"]));
                let place = |_: usize, entry: &sb_nav::nva::Navmesh| entry_to_map(entry) * world;
                let mut result = json!({});
                if let Some(hit) = overlay::pick_face(map, set, from, direction, &place).unwrap() {
                    let entry = &map.navmeshes()[hit.entry];
                    result["Face"] = json!({
                        "Entry": hit.entry, "Face": hit.face, "Distance": hit.distance.to_bits() as i32, "Point": bits(hit.point),
                    });
                    let place = entry_to_map(entry) * world;
                    let mesh = map.mesh_of(entry).unwrap();
                    result["Highlight"] = overlay_value(&overlay::highlight_face(mesh, hit.face, &place).unwrap());
                }
                if let Some(gate) = overlay::pick_gate(map, set, from, direction, &world) {
                    result["Gate"] = json!(gate);
                }
                result
            }
            "HighlightGates" => {
                let selected = args["Gate"].as_i64().and_then(|gate| usize::try_from(gate).ok());
                let entry = &map.navmeshes()[at("Owner")];
                let with_costs = args["Costs"].as_bool().unwrap();
                overlay_value(&overlay::highlight_gates(entry, selected, &matrix(&args["World"]), with_costs))
            }
            op => panic!("{op}"),
        };

        assert_eq!(error, step["Error"], "{what}");
        assert_eq!(result, step["Result"], "{what}");
        assert_eq!(state(map), step["State"], "{what}");
        if !error.is_null() {
            assert_eq!(state(map), state(&before), "{what}");
        }

        let hash = |document: &Option<Arc<_>>| document.as_ref().map(|document| document_hash(document));
        let changes = files.iter().flatten().map(|change| {
            let mut value = json!({ "Name": change.name });
            for (name, document) in [("Before", &change.before), ("After", &change.after)] {
                if let Some(hash) = hash(document) {
                    value[name] = json!(hash);
                }
            }
            value
        });
        let changes: Vec<_> = changes.collect();
        let expected = step["Files"].as_array().cloned().unwrap_or_default();
        assert_eq!(changes, expected, "{what}");
        map.replace_files(&files.unwrap_or_default()).unwrap();
        self.undo_and_redo(&before, what);
    }

    /// Goes back to the map before a step and forward again, through each of the states that hold a part of it.
    fn undo_and_redo(&mut self, before: &NavigationMap, what: &str) {
        let after = self.map.clone();
        let models = [edit::ModelState::new(before), edit::ModelState::new(&after)];
        for (undo, expected) in models.iter().zip([before, &after]) {
            undo.restore(&mut self.map);
            assert_eq!(state(&self.map), state(expected), "{what}");
        }
        if before.navmeshes().len() == after.navmeshes().len() {
            let gates = [GateState::new(before), GateState::new(&after)];
            for (state, expected) in gates.iter().zip([before, &after]) {
                state.restore(&mut self.map);
                // As text, since a position may not be a number
                let gates = |map: &NavigationMap| {
                    map.navmeshes().iter().map(|e| format!("{:?}", e.gate_nodes)).collect::<Vec<_>>()
                };
                assert_eq!(gates(&self.map), gates(expected), "{what}");
            }
        }
    }
}

/// Lists as no game has them.
fn spoil(map: &mut NavigationMap, change: &Value) {
    let at = |name: &str| change[name].as_i64().unwrap() as usize;
    let (i, j, value) = (at("I"), at("J"), change["Value"].as_i64().unwrap() as i32);
    let what = change["What"].as_str().unwrap();
    if what == "OtherNvc" {
        map.nvcs[i].name = "m60_00_00_00_m60_01_00_00".to_owned();
        return;
    }
    if let "ClearConnector" | "ConnectionEdge" = what {
        let connections = &mut map.nva.connectors.as_mut().unwrap().entries[i].nav_mesh_connections;
        match what {
            "ClearConnector" => connections.clear(),
            _ => connections[j].edge_index = value,
        }
        return;
    }
    let entries = &mut map.nva.navmeshes.as_mut().unwrap().entries;
    match what {
        "ModelId" => entries[i].model_id = value,
        "NameId" => entries[i].name_id = value,
        "SwapEntries" => entries.swap(i, j),
        "GateNotANumber" => entries[i].gate_nodes[j].position = Vector3::new(f32::from_bits(0xFFC0_0000), 0.0, 0.0),
        "CopyGate" => {
            for k in 1..=value {
                let mut copy = entries[i].gate_nodes[0].clone();
                copy.position += Vector3::new(k as f32, 0.0, k as f32);
                entries[i].gate_nodes.push(copy);
            }
        }
        _ => panic!("{what}"),
    }
}

fn status_number(status: GateStatus) -> usize {
    use GateStatus::*;
    [Paired, UnpairedFull, Unpaired, Broken].iter().position(|&s| s == status).unwrap()
}

fn model_edit(edit: &ModelEdit) -> Value {
    let mut result = json!({ "Nvcs": edit.changes.nvcs_changed });
    if let Some((n, o)) = edit.added {
        result["Added"] = json!([n as i64, o.map_or(-1, |o| o as i64)]);
    }
    result
}
