#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-gparam/merge", ed_gparam::merge::register);
}

mod world;

use std::fs;
use std::path::Path;

use sb_contract::services::full_mod_merger::{FullModMerger, MergeInput, ModFile};
use sb_contract::TaskContext;
use sb_io::SoulsFile;
use sb_scripts::gparam::{Field, FieldValues, Gparam, GparamVersion, Param};
use serde_json::{json, Value as Json};
use world::{sample, values, World, MAP};

fn incoming() -> Gparam {
    let mut file = sample(GparamVersion::V5);
    let depth = &mut file.params[0].fields[1];
    depth.values = FieldValues::Float(values(&[(3, 0., 4.), (3, 6.5, 5.), (4, 0., 6.), (4, 8., 7.), (10, 0., 8.)]));
    depth.sync_capacity();
    file
}

fn analyse(world: &World, path: &Path, folder: bool, removals: bool) -> Json {
    let kind = if folder { "Folder" } else { "File" };
    let args = json!({"view":0,"from":{"kind":kind,"path":path},"conflicts":"AskEach","removals":removals});
    world.run("gparam/merge/analyse", args).unwrap();
    world.call("gparam/merge/state", json!({"view":0}))
}

fn file(world: &World, theirs: &Gparam) -> std::path::PathBuf {
    let path = world.folder.join("m11_00_0000.gparam");
    fs::write(&path, theirs.to_bytes().unwrap()).unwrap();
    path
}

fn rows(world: &World, state: &Json, filter: &str) -> Vec<Json> {
    let args = json!({"view":0,"run":state["run"],"group":state["groups"][0]["id"],"filter":filter});
    world.rows_of(&world.list_with("merge", args))
}

#[test]
fn review_groups_keyframes_by_id_and_keeps_edits_made_after_analysis() {
    let world = World::new();
    world.show(MAP, 0, 1);
    let path = file(&world, &incoming());
    let state = analyse(&world, &path, false, false);
    assert_eq!(state["unresolved"], 1);
    let entries = rows(&world, &state, "All");
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["cells"][0], "Conflict");
    assert_eq!(entries[0]["cells"][2], "SeaWave:Editor → depth → 3");
    assert_eq!(entries[1]["cells"][0], "Changed");
    assert_eq!(entries[2]["cells"][0], "Added");
    let run = &state["run"];
    let apply = json!({"view":0,"run":run});
    assert!(world.run("gparam/merge/apply", apply.clone()).is_err());
    for (choice, last) in [("Theirs", json!(4294967295u32)), ("Unresolved", entries[1]["id"].clone())] {
        let invalid = json!({"view":0,"run":run,"items":[entries[0]["id"],last],"choice":choice});
        assert!(world.try_call("gparam/merge/choose", invalid).is_err());
        assert_eq!(rows(&world, &state, "All"), entries);
    }
    world.call("gparam/merge/choose", json!({"view":0,"run":run,"items":[entries[0]["id"]],"choice":"Theirs"}));
    world.set(2, "Value", json!(["22"]));
    let before = world.values();
    let changes = world.run("gparam/merge/apply", apply.clone()).unwrap();
    assert_eq!(changes["messages"].as_array().unwrap().len(), 2);
    assert_eq!(
        world.values(),
        [["3", "0", "4"], ["3", "6.5", "5"], ["4", "0", "6"], ["4", "8", "7"], ["10", "0", "22"]]
    );
    assert!(world.run("gparam/merge/apply", apply).is_err());
    assert!(world.call("gparam/merge/state", json!({"view":0})).is_null());
    world.undo();
    assert_eq!(world.values(), before);
    world.call("edit/redo", json!({"editor":"gparam","view":0}));
    assert_eq!(world.values()[2], ["4", "0", "6"]);
}

#[test]
fn nested_mod_folder_reports_duplicates_rejects_old_plans_and_adds_only_known_stored_paths() {
    let world = World::new();
    let root = world.folder.join("mod");
    let nested = root.join("param/drawparam");
    fs::create_dir_all(nested.join("unpacked")).unwrap();
    fs::write(root.join(MAP), incoming().to_bytes().unwrap()).unwrap();
    fs::write(nested.join("unpacked/m11_00_0000.gparam"), b"ignored").unwrap();
    let new = "param/drawparam/m77_00_1111.gparam.dcx";
    let bytes = sb_containers::write_file(&incoming(), sb_containers::DcxType::DcxDflt10000_44_9).unwrap();
    fs::write(root.join(new), &bytes).unwrap();
    fs::write(nested.join("m88.gparam"), b"invalid").unwrap();
    let old = analyse(&world, &nested, true, false);
    let state = analyse(&world, &nested, true, false);
    assert_eq!(state["groups"].as_array().unwrap().len(), 1);
    assert_eq!(state["notices"].as_array().unwrap().len(), 2);
    assert!(world
        .try_call(
            "gparam/merge/include",
            json!({"view":0,"run":old["run"],"group":old["groups"][0]["id"],"included":false})
        )
        .is_err());
    let run = &state["run"];
    let group = &state["groups"][0]["id"];
    world.call("gparam/merge/include", json!({"view":0,"run":run,"group":group,"included":false}));
    assert_eq!(world.call("gparam/merge/state", json!({"view":0}))["unresolved"], 0);
    assert_eq!(state["extras"], json!([format!("/{new}")]));
    let add = json!({"view":0,"run":run,"paths":[format!("/{new}"),"/not-a-source.bin"]});
    let outcome = world.run("gparam/merge/add-files", add).unwrap();
    assert_eq!(outcome["messages"].as_array().unwrap().len(), 2);
    assert!(!world.folder.join("project/not-a-source.bin").exists());
    assert_eq!(fs::read(world.folder.join("project").join(new)).unwrap(), bytes);
    assert!(world.cells("files", 2).contains(&"m77_00_1111".into()));
    assert_eq!(world.call("gparam/merge/state", json!({"view":0}))["extras"], json!([]));
}

#[test]
fn a_partial_transfer_never_deletes_unexported_groups_or_fields() {
    let world = World::new();
    world.show(MAP, 0, 1);
    world.set(2, "Value", json!(["99"]));
    let path = world.folder.join("field.json");
    world.run("gparam/transfer/export", json!({"view":0,"kind":"Field","path":path})).unwrap();
    world.undo();
    let state = analyse(&world, &path, false, true);
    assert_eq!(rows(&world, &state, "All").len(), 1);
    assert_eq!(rows(&world, &state, "Removed").len(), 0);
    world.run("gparam/merge/apply", json!({"view":0,"run":state["run"]})).unwrap();
    assert_eq!(world.values()[2], ["10", "0", "99"]);
    assert_eq!(world.rows("fields").len(), 3);
    world.undo();
    assert_eq!(world.values()[2], ["10", "0", "3.5"]);
}

#[test]
fn changed_entries_are_never_initially_marked_for_removal() {
    let world = World::new();
    let mut theirs = sample(GparamVersion::V5);
    theirs.params[0].fields.clear();
    let state = analyse(&world, &file(&world, &theirs), false, true);
    let entries = rows(&world, &state, "Removed");
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["cells"][1], "Theirs");
    assert_eq!(entries[1]["cells"][1], "Mine");
    assert_eq!(entries[2]["cells"][1], "Theirs");
    world.run("gparam/merge/apply", json!({"view":0,"run":state["run"]})).unwrap();
    world.show(MAP, 0, 0);
    assert_eq!(world.panel()["field"]["key"], "depth");
    assert_eq!(world.rows("fields").len(), 1);
    world.undo();
    assert_eq!(world.rows("fields").len(), 3);
}

fn full(files: &[Gparam], take: bool) -> (Gparam, Vec<String>) {
    let world = World::new();
    let cx = TaskContext::detached(&world.host, Some(world.id));
    let merger = world.host.shared.service::<dyn FullModMerger>().unwrap();
    assert!(merger.takes("param/a.GPARAM"));
    assert!(merger.takes("filter/a.fltparam.dcx"));
    assert!(!merger.takes("a.gparambnd"));
    let bytes: Vec<_> = files.iter().map(|file| file.to_bytes().unwrap()).collect();
    let mods: Vec<_> = bytes[1..].iter().map(|bytes| ModFile { name: "mod", bytes }).collect();
    let input = MergeInput { path: MAP, vanilla: Some(&bytes[0]), mods: &mods };
    let mut conflicts = vec![];
    let out = merger
        .merge_with(&cx, input, &mut |item| {
            conflicts.push(item.path.to_owned());
            take
        })
        .unwrap();
    assert_eq!(out.conflicts.len(), conflicts.len());
    assert!(world.panel()["file"].is_null());
    (Gparam::from_bytes(&out.bytes).unwrap(), conflicts)
}

#[test]
fn full_mod_merges_unsorted_ids_slot_keys_headers_and_type_changes_without_deletions() {
    let mut base = sample(GparamVersion::V5);
    let duplicate = base.params[0].fields[1].clone();
    base.params[0].fields.push(duplicate);
    let mut mine = base.clone();
    let FieldValues::Float(mine_rows) = &mut mine.params[0].fields[1].values else { unreachable!() };
    mine_rows[0].value = 32.;
    let mut theirs = base.clone();
    theirs.unk40 = 0.25;
    theirs.params[0].comments.push("added".into());
    theirs.params[0].fields[1] = incoming().params[0].fields[1].clone();
    theirs.params[0].fields[3] = Field::new("depth", "depth", FieldValues::Int(values(&[(4, 0., 42)])));
    theirs.params.remove(1);
    theirs.params.insert(1, Param { key: "new".into(), name: "New".into(), ..Default::default() });
    let (merged, conflicts) = full(&[base.clone(), mine.clone(), theirs.clone()], false);
    assert_eq!(conflicts, ["SeaWave:Editor → depth → 3"]);
    assert_eq!(merged.unk40, 0.25);
    assert_eq!(merged.params[0].comments, ["added"]);
    assert_eq!(
        merged.params.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(),
        ["SeaWave:Editor", "new", "colors", "empty"]
    );
    assert_eq!(merged.params[0].fields[3].values, theirs.params[0].fields[3].values);
    let FieldValues::Float(rows) = &merged.params[0].fields[1].values else { unreachable!() };
    assert_eq!(rows.iter().map(|row| row.value).collect::<Vec<_>>(), [32., 2.5, 6., 7., 8.]);
    let (merged, _) = full(&[base, mine, theirs.clone()], true);
    assert_eq!(merged.params[0].fields[1].values, theirs.params[0].fields[1].values);
}

#[test]
fn partial_exports_preserve_repeated_fields_and_reject_ambiguous_subsets() {
    let world = World::new();
    world.show(MAP, 0, 1);
    world.set(2, "Value", json!(["99"]));
    let path = world.folder.join("field.json");
    world.run("gparam/transfer/export", json!({"view":0,"kind":"Field","path":path})).unwrap();
    world.undo();
    let original = fs::read(&path).unwrap();
    let mut value: Json = serde_json::from_slice(&original).unwrap();
    let list = value["Items"].as_array_mut().unwrap();
    list.push(list[0].clone());
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    let state = analyse(&world, &path, false, true);
    assert_eq!(rows(&world, &state, "All").len(), 2);
    world.run("gparam/merge/apply", json!({"view":0,"run":state["run"]})).unwrap();
    assert_eq!(world.rows("fields").len(), 4);
    fs::write(&path, original).unwrap();
    let args = json!({"view":0,"from":{"kind":"File","path":path},"conflicts":"KeepMine","removals":false});
    let error = world.run("gparam/merge/analyse", args).unwrap_err();
    assert!(error.contains("Repeated GPARAM key"));
}
