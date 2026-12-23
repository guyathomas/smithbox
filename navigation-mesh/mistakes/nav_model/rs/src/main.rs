use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sb_containers::{write_file, DcxType};
use sb_havok::{profile, HavokDocument, HavokProfile};
use sb_hkgeom::nav::NavMesh;
use sb_io::{Error, Matrix4x4, Vector3, Vector4};
use sb_nav::nva::Navmesh;
use sb_navmesh::nav_model::edit::{self, ModelEdit};
use sb_navmesh::nav_model::gates::{self, GateEdit, GateState, GateStatus};
use sb_navmesh::nav_model::overlay::{self, Overlay, OverlayLayer, OverlayLayers};
use sb_navmesh::nav_model::*;
use sb_navmesh::nav_model::{setups, tree};
use serde_json::{json, Value};

fn b(f: f32) -> u32 {
    if f.is_nan() { 0x7FC0_0000 } else { f.to_bits() }
}

struct Hash(u64);
impl Hash {
    fn new() -> Self { Self(0xcbf2_9ce4_8422_2325) }
    fn bytes(mut self, bytes: &[u8]) -> Self {
        for &x in bytes { self.0 = (self.0 ^ u64::from(x)).wrapping_mul(0x100_0000_01b3); }
        self
    }
    fn f(self, f: f32) -> Self { self.bytes(&b(f).to_le_bytes()) }
    fn int(self, i: i32) -> Self { self.bytes(&i.to_le_bytes()) }
    fn point(self, v: Vector3) -> Self { self.f(v.x).f(v.y).f(v.z) }
    fn text(&self) -> String { format!("{:016x}", self.0) }
}

fn doc_hash(d: &HavokDocument) -> String { Hash::new().bytes(&d.write().unwrap()).text() }
fn bits(v: Vector3) -> Value { json!([v.x, v.y, v.z].map(|x| b(x) as i32)) }
fn matrix_bits(m: &Matrix4x4) -> Value { json!(m.rows().map(|r| [r.x, r.y, r.z, r.w].map(|x| b(x) as i32)).concat()) }
fn index(i: Option<usize>) -> Value { json!(i.map_or(-1, |i| i as i64)) }
fn f(v: &Value) -> f32 { f32::from_bits(v.as_i64().unwrap() as i32 as u32) }
fn point(v: &Value) -> Vector3 { Vector3::new(f(&v[0]), f(&v[1]), f(&v[2])) }
fn matrix(v: &Value) -> Matrix4x4 {
    let row = |i: usize| Vector4::new(f(&v[4 * i]), f(&v[4 * i + 1]), f(&v[4 * i + 2]), f(&v[4 * i + 3]));
    Matrix4x4::from_rows([row(0), row(1), row(2), row(3)])
}

fn havok_profile(game: &str) -> &'static HavokProfile {
    [&profile::ER, &profile::NR, &profile::DB_NT, &profile::AC6, &profile::DS3, &profile::BB, &profile::SDT]
        .into_iter().find(|p| p.game == game).unwrap()
}

fn read_map(dir: &Path, header: &Value) -> NavigationMap {
    let nvcs: Vec<String> = header["Nvcs"].as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_owned()).collect();
    let read_file = |name: &str| {
        let path = PathBuf::from(format!("{}{name}", dir.display()));
        Ok(path.exists().then(|| std::fs::read(path).unwrap()))
    };
    read(header["MapId"].as_str().unwrap(), havok_profile(header["Game"].as_str().unwrap()), &Default::default(), &nvcs, &read_file).unwrap().unwrap()
}

fn canon(map: &mut NavigationMap) {
    for e in &mut map.nva.navmeshes.as_mut().unwrap().entries {
        for g in &mut e.gate_nodes {
            let p = &mut g.position;
            *p = Vector3::new(f32::from_bits(b(p.x)), f32::from_bits(b(p.y)), f32::from_bits(b(p.z)));
        }
    }
}

fn state(map: &mut NavigationMap) -> String {
    canon(map);
    let hash = Hash::new().bytes(&write_file(&map.nva, DcxType::None).unwrap());
    map.nvcs.iter().fold(hash, |h, n| h.bytes(&write_file(&n.nvc, DcxType::None).unwrap())).text()
}

fn tree_of(mesh: &NavMesh) -> Value {
    let Ok(t) = tree::build(mesh) else { return json!("THREW") };
    let (min, max) = (t.domain.min, t.domain.max);
    let hash = Hash::new().f(min.x).f(min.y).f(min.z).f(min.w).f(max.x).f(max.y).f(max.z);
    json!(t.nodes.iter().fold(hash, |h, n| h.bytes(&n.xyz).bytes(&[n.hi_data]).int(i32::from(n.lo_data))).text())
}

fn info(map: &NavigationMap) -> Value {
    let files: Vec<_> = map.files.values().map(|file| json!({
        "Name": file.name, "BinderId": file.binder_id, "HasMediator": file.has_mediator, "FaceCount": file.face_count(),
        "Trees": file.mesh_id.map_or(-1, |id| tree::trees_of(&file.document, id).unwrap().len() as i32),
        "Tree": file.mesh.as_ref().map(tree_of), "Written": doc_hash(&file.document),
        "Setups": setups::setups_of(&file.document.objects).unwrap().len(),
        "Empty": doc_hash(&edit::empty_copy(&file.document).unwrap()),
    })).collect();
    let entries: Vec<_> = map.navmeshes().iter().enumerate().map(|(i, e)| json!({
        "Set": format!("{:?}", set_of(e, map.profile)), "Quarter": quarter_of(e, map.profile).map_or(-1, i32::from), "File": map.file_name_of(e),
        "FileFromEntry": file_name_from_entry(&map.map_id, e, map.profile, map.files.keys().map(String::as_str)),
        "InSets": ([NavmeshSet::N, NavmeshSet::O].map(|s| index(entry_in_set(map.navmeshes(), i, s, map.profile)))),
        "ToMap": matrix_bits(&entry_to_map(e)), "IsPlaced": entry_placement(e).is_some(), "Find": index(map.find_navmesh(e.name_id)),
    })).collect();
    let views = connections(map).fold(Hash::new(), |h, c| {
        h.int(c.main_name_id).int(c.target_name_id).int(c.nvc.map_or(-1, |i| i as i32)).int(c.connection.edge_index).int(c.connection.opposite_face_index)
    }).text();
    let mut result = json!({ "Files": files, "Entries": entries, "Views": views });
    if let Some(uid) = map_uid(&map.nva) { result["Uid"] = json!(uid as i32); }
    result
}

fn overlay_value(o: &Overlay) -> Value {
    let batches: Vec<_> = o.batches().iter().map(|b| {
        let h = b.lines.iter().flatten().fold(Hash::new(), |h, &p| h.point(p));
        let h = b.triangles.iter().flatten().fold(h, |h, &p| h.point(p));
        json!({ "Layer": b.layer as u8, "Key": b.key, "Lines": b.lines.len(), "Triangles": b.triangles.len(), "FaceCount": b.face_count, "Hash": h.text() })
    }).collect();
    json!({ "Without": o.user_edges_without_target, "Batches": batches })
}

fn gate_edit(r: EditResult<GateEdit>) -> Result<Value, Error> {
    match r {
        Ok(e) => Ok(json!({ "Added": e.added, "Removed": e.removed, "Touched": e.touched })),
        Err(EditError::Refused(why)) => Ok(json!({ "Added": 0, "Removed": 0, "Touched": [], "Error": why })),
        Err(EditError::Failed(e)) => Err(e),
    }
}

fn changes(files: &[FileChange]) -> Value {
    json!(files.iter().map(|c| {
        let mut v = json!({ "Name": c.name });
        if let Some(d) = &c.before { v["Before"] = json!(doc_hash(d)); }
        if let Some(d) = &c.after { v["After"] = json!(doc_hash(d)); }
        v
    }).collect::<Vec<_>>())
}

fn model_edit(map: &mut NavigationMap, r: EditResult<ModelEdit>) -> Result<Value, Error> {
    match r {
        Ok(e) => {
            let mut v = json!({ "Nvcs": e.changes.nvcs_changed, "Files": changes(&e.files) });
            if let Some((n, o)) = e.added { v["Added"] = json!([n as i64, o.map_or(-1, |o| o as i64)]); }
            map.replace_files(&e.files)?;
            Ok(v)
        }
        Err(EditError::Refused(why)) => Ok(json!({ "Nvcs": [], "Files": [], "Error": why })),
        Err(EditError::Failed(e)) => Err(e),
    }
}

fn apply(map: &mut NavigationMap, op: &str, args: &Value) -> Result<Value, Error> {
    let at = |name: &str| args[name].as_u64().unwrap() as usize;
    let world = args.get("W").map(matrix);
    let to_map = |_: usize, e: &Navmesh| match &world { Some(w) => entry_to_map(e) * *w, None => entry_to_map(e) };
    let indices = |name: &str| -> Vec<usize> { args[name].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as usize).collect() };
    let which_set = || if args["Set"] == "O" { NavmeshSet::O } else { NavmeshSet::N };
    Ok(match op {
        "Status" => json!((0..map.navmeshes().len()).map(|owner| {
            let n = map.navmeshes()[owner].gate_nodes.len();
            use GateStatus::*;
            json!({
                "Gates": (0..n).map(|g| [Paired, UnpairedFull, Unpaired, Broken].iter().position(|&s| s == gates::status(map, owner, g)).unwrap()).collect::<Vec<_>>(),
                "Partners": (0..n).map(|g| gates::partner(map, owner, g).map_or([-1, -1], |(e, g)| [e as i64, g as i64])).collect::<Vec<_>>(),
                "Neighbours": gates::neighbours(map, owner),
            })
        }).collect::<Vec<_>>()),
        "Rebuild" => gate_edit(gates::rebuild(map, &indices("Owners"), &to_map, f(&args["Join"])).map_err(EditError::from))?,
        "RebuildPairs" => {
            let pairs: Vec<(usize, usize)> = serde_json::from_value(args["Pairs"].clone()).unwrap();
            gate_edit(gates::rebuild_pairs(map, &pairs, &to_map, gates::DEFAULT_RUN_JOIN).map_err(EditError::from))?
        }
        "AddGate" => { let near = args.get("Near").map(point); gate_edit(gates::add(map, at("Owner"), at("Target"), near, &to_map))? }
        "RemoveGate" => gate_edit(Ok(gates::remove(map, at("Owner"), at("Gate"))))?,
        "MoveGate" => gate_edit(gates::move_to(map, at("Owner"), at("Gate"), point(&args["To"]), &to_map))?,
        "DragGate" => gates::drag_to(map, at("Owner"), at("Gate"), point(&args["To"]), &to_map)?.map_or(Value::Null, bits),
        "SetCost" => { gates::set_cost(map, at("Owner"), at("A"), at("B"), args["Cost"].as_i64().unwrap() as i16); Value::Null }
        "RecomputeCosts" => { gates::recompute_costs(map, at("Owner"), &to_map)?; Value::Null }
        "Models" => {
            let entries = |m: Vec<NavmeshModel>| m.iter().map(|m| m.n_entry).collect::<Vec<_>>();
            let mut v = json!({
                "All": map.models().iter().map(|m| json!({ "Id": m.model_id, "N": m.n_entry, "O": index(m.o_entry), "Quarters": m.quarters, "IsPlaceholder": map.is_placeholder(m) })).collect::<Vec<_>>(),
                "Removable": entries(edit::removable(map)), "Free": entries(edit::free_slots(map)),
                "NextId": edit::next_free_model_id(map, args["From"].as_i64().unwrap() as i32),
            });
            if let Some(why) = edit::why_not_add(map) { v["CanAdd"] = json!(why); }
            v
        }
        "RemoveModel" | "Duplicate" | "Generate" | "AddModel" => {
            let model = |name: &str| map.models().into_iter().find(|m| m.n_entry == at(name)).unwrap();
            let document = |name: &str| Some(map.files[args.get(name)?.as_str().unwrap()].document.clone());
            let id = args.get("ModelId").map(|i| i.as_i64().unwrap() as i32);
            let (n, o) = (document("N"), document("O"));
            let r = match op {
                "RemoveModel" => { let m = model("Model"); edit::remove(map, &m) }
                "Duplicate" => { let (s, t) = (model("Source"), model("Slot")); edit::duplicate(map, &s, &t, point(&args["Offset"])) }
                "Generate" => { let t = model("Target"); edit::generate(map, &t, &n.unwrap(), o.as_ref(), id) }
                _ => edit::add(map, id.unwrap(), &n.unwrap(), o.as_ref(), args.get("PlacedAs").map(|e| e.as_u64().unwrap() as usize)),
            };
            model_edit(map, r)?
        }
        "AddSetup" | "RemoveSetup" => {
            let file = &map.files[args["File"].as_str().unwrap()];
            let mut v = json!({});
            let r = if op == "AddSetup" {
                let s = setups::make(file.mesh.as_ref().unwrap(), at("Face"), point(&args["From"]), point(&args["To"]), args["BothWays"].as_bool().unwrap(), map.profile)?;
                if let Some(s) = &s { v["Made"] = matrix_bits(&s.transform_a); v["MadeB"] = matrix_bits(&s.transform_b); }
                setups::add(file, s.as_ref())
            } else { setups::remove(file, at("Index")) };
            match r {
                Ok(change) => { v["Files"] = changes(&[change.clone()]); map.replace_files(&[change])?; }
                Err(EditError::Refused(why)) => { v["Files"] = json!([]); v["Error"] = json!(why); }
                Err(EditError::Failed(e)) => return Err(e),
            }
            v
        }
        "Remap" => {
            let name_id = map.navmeshes()[at("Entry")].name_id;
            let mode = at("Mode");
            let mapping = |i: i32, k: i32| match mode {
                0 => if i == k { -1 } else if i > k { i - 1 } else { i },
                1 => if i % 3 == 0 { -1 } else { i },
                2 => i ^ k,
                _ => i,
            };
            let (p, q) = (at("P") as i32, at("Q") as i32);
            let r = remap_navmesh(map, name_id, &|i| mapping(i, p), &|i| mapping(i, q));
            json!({ "Changed": r.changed, "Dropped": r.dropped, "NvaChanged": r.is_nva_changed, "Nvcs": r.nvcs_changed })
        }
        "Overlay" => {
            let layers: OverlayLayers = args["Layers"].as_array().unwrap().iter().map(|l| OverlayLayer::ALL[l.as_u64().unwrap() as usize]).collect();
            let only = args.get("Only").map(|o| o.as_u64().unwrap() as usize);
            overlay_value(&overlay::build(map, which_set(), &to_map, &matrix(&args["World"]), layers, &|i, _| only.is_none_or(|o| o == i))?)
        }
        "Pick" => {
            let (from, direction) = (point(&args["From"]), point(&args["Direction"]));
            let mut v = json!({});
            if let Some(hit) = overlay::pick_face(map, which_set(), from, direction, &to_map)? {
                v["Hit"] = json!({ "Entry": hit.entry, "Face": hit.face, "Distance": b(hit.distance) as i32, "Point": bits(hit.point) });
                let e = &map.navmeshes()[hit.entry];
                v["Highlight"] = overlay_value(&overlay::highlight_face(map.mesh_of(e).unwrap(), hit.face, &to_map(hit.entry, e))?);
            }
            if let Some(g) = overlay::pick_gate(map, which_set(), from, direction, &matrix(&args["World"])) { v["Gate"] = json!(g); }
            v
        }
        "HighlightGates" => {
            let selected = usize::try_from(args["Gate"].as_i64().unwrap()).ok();
            overlay_value(&overlay::highlight_gates(&map.navmeshes()[at("Owner")], selected, &matrix(&args["World"]), args["Costs"].as_bool().unwrap()))
        }
        _ => panic!("{op}"),
    })
}

fn same_nav(a: &NavigationMap, b: &NavigationMap) -> bool {
    let text = |m: &NavigationMap| { let mut m = m.clone(); state(&mut m) };
    text(a) == text(b)
}

fn shorten(v: &Value) -> String { let s = v.to_string(); if s.len() > 1500 { format!("{}...", s.chars().take(1500).collect::<String>()) } else { s } }

fn diff(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) { diff(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &format!("{path}.{k}"), out); }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => { for (i, (x, y)) in x.iter().zip(y).enumerate() { diff(x, y, &format!("{path}[{i}]"), out); } }
        _ => if a != b { out.push(format!("{path}: rust {} / C# {}", shorten(a), shorten(b))); }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let root = PathBuf::from(&args[1]);
    let limit: usize = args.get(2).map_or(20, |a| a.parse().unwrap());
    let mut dirs: Vec<_> = std::fs::read_dir(&root).unwrap().map(|d| d.unwrap().path()).collect();
    dirs.sort_by_key(|d| d.file_name().unwrap().to_str().unwrap()[1..].parse::<u32>().unwrap_or(0));
    std::panic::set_hook(Box::new(|info| eprintln!("   PANIC {info}")));
    let mut counts = BTreeMap::<String, usize>::new();
    let mut steps = BTreeMap::<String, usize>::new();
    let mut shown = 0;
    let odd = std::cell::Cell::new("");
    for dir in dirs {
        let text = std::fs::read_to_string(dir.join("script.jsonl")).unwrap();
        let mut lines = text.lines().map(|l| serde_json::from_str::<Value>(l).unwrap());
        let header = lines.next().unwrap();
        let name = dir.file_name().unwrap().to_str().unwrap().to_owned();
        let mut report = |kind: &str, line: usize, what: String| {
            *counts.entry(format!("MISMATCH {kind}{}", odd.get())).or_default() += 1;
            shown += 1;
            if shown <= limit { println!("{name} {} line {line} {kind}: {what}", header["Game"]); }
        };
        let original = match catch_unwind(AssertUnwindSafe(|| read_map(&dir, &header))) { Ok(m) => m, Err(_) => { report("read panicked", 1, String::new()); continue; } };
        let negative = original.files.values().filter_map(|f| f.mesh.as_ref()).any(|m| m.faces.iter().any(|f| f.num_edges < 0 || f.num_user_edges < 0));
        let wraps = original.files.values().filter_map(|f| f.mesh.as_ref()).any(|m| m.faces.iter().any(|f| f.start_edge_index.checked_add(i32::from(f.num_edges)).is_none()));
        odd.set(match (negative, wraps) { (true, true) => " (negative count and wrapping start in map)", (true, false) => " (negative count in map)", (false, true) => " (wrapping start in map)", _ => " (no odd face)" });
        let mut map = original.clone();
        let mut out = Vec::new();
        if json!(map.name_base) != header["NameBase"] { out.push("name base".into()); }
        match catch_unwind(AssertUnwindSafe(|| info(&map))) { Ok(i) => diff(&i, &header["Info"], "", &mut out), Err(_) => out.push("info panicked".into()) }
        if json!(state(&mut map)) != header["State"] { out.push("state".into()); }
        if !out.is_empty() { report("info", 1, out.join("\n      ")); }
        let mut lost = false;
        for (i, step) in lines.enumerate() {
            let op = step["Op"].as_str().unwrap();
            if op == "Begin" { continue; }
            if op == "Reset" { map = original.clone(); lost = false; continue; }
            if lost { if step.get("Threw").is_some() { map = original.clone(); lost = false; } continue; }
            *steps.entry(format!("step {op}")).or_default() += 1;
            let mut before = map.clone();
            canon(&mut before);
            let threw = step.get("Threw").is_some();
            let result = catch_unwind(AssertUnwindSafe(|| apply(&mut map, op, &step["Args"])));
            match result {
                Err(_) => { report(&format!("{op} panicked (C# threw: {threw})"), i + 2, shorten(&step["Args"])); lost = !threw; if threw { map = original.clone(); } continue; }
                Ok(Err(e)) => {
                    if !same_nav(&map, &before) { report(&format!("{op} failed and changed the map"), i + 2, e.to_string()); }
                    if threw { map = original.clone(); } else { report(&format!("{op} failed, C# didn't"), i + 2, format!("{e} {}", shorten(&step["Args"]))); lost = true; }
                    continue;
                }
                Ok(Ok(_)) if threw => { report(&format!("{op} worked, C# threw"), i + 2, shorten(&step["Args"])); map = original.clone(); continue; }
                Ok(Ok(value)) => {
                    let mut out = Vec::new();
                    diff(&value, &step["Result"], "", &mut out);
                    if json!(state(&mut map)) != step["State"] { out.push("state".into()); }
                    if !value["Error"].is_null() && !same_nav(&map, &before) { out.push("refused, but changed".into()); }
                    if !out.is_empty() { report(op, i + 2, format!("{}\n      {}", shorten(&step["Args"]), out.join("\n      "))); lost = true; continue; }
                }
            }
            // Undo and redo
            let after = map.clone();
            for (state, expected) in [(edit::ModelState::new(&before), &before), (edit::ModelState::new(&after), &after)] {
                state.restore(&mut map);
                if !same_nav(&map, expected) { report("undo", i + 2, op.into()); }
            }
            if before.navmeshes().len() == after.navmeshes().len() && op.contains("Gate") {
                for (state, expected) in [(GateState::new(&before), &before), (GateState::new(&after), &after)] {
                    state.restore(&mut map);
                    if !same_nav(&map, expected) { report("undo gates", i + 2, op.into()); }
                }
            }
        }
    }
    let _: Option<Arc<HavokDocument>> = None;
    for (k, v) in steps.into_iter().chain(counts) { println!("{k}: {v}"); }
}
