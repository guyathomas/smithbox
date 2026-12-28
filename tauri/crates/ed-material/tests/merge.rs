#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-material/merge", ed_material::merge::register);
}

mod common;

use std::collections::BTreeMap;

use common::{matbin_param, World};
use ed_material::material::{key_of, Material, MaterialJson, MaterialSource, SetEntryJson, SetJson};
use sb_assets::{matbin::ParamValue::Int, mtd, Matbin, Mtd};
use sb_containers::{binder::FileFlags, BinderFile, Bnd4, DcxType};
use sb_contract::{Descriptor, ErrorCode, ProjectType};
use sb_core::app_host::Projects;
use sb_io::SoulsFile;
use sb_project::vfs::ProjectFiles;
use serde_json::{json, Value as Json};

const PATH: &str = "material/allmaterial.matbinbnd.dcx";

fn file(name: &str) -> Matbin {
    let source_path = format!(r"N:\materials\{name}.matxml");
    Matbin {
        shader_path: "standard.spx".into(),
        key: key_of(&source_path),
        source_path,
        params: vec![matbin_param("A", Int(1)), matbin_param("B", Int(2)), matbin_param("C", Int(3))],
        ..Default::default()
    }
}

fn binder(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let files = files
        .iter()
        .enumerate()
        .map(|(i, (name, bytes))| {
            BinderFile::new(FileFlags::FLAG1, i as i32, Some(format!(r"N:\game\{name}")), bytes.clone())
        })
        .collect();
    sb_containers::write_file(&Bnd4 { files, ..Default::default() }, DcxType::DcxDflt10000_44_9).unwrap()
}

fn world() -> World {
    let game = binder(&[
        ("body.matbin", file("body").to_bytes().unwrap()),
        ("armor.matbin", file("armor").to_bytes().unwrap()),
        ("head.matbin", file("head").to_bytes().unwrap()),
        ("cape.matbin", file("cape").to_bytes().unwrap()),
    ]);
    World::new(ProjectType::ER, &BTreeMap::from([(format!("game/{PATH}"), game)]))
}

fn analyse(w: &World, from: Json, conflicts: &str) -> Json {
    let args = json!({"view":0,"from":from,"conflicts":conflicts,"removals":true});
    w.get("material/merge/analyse", args);
    w.get("material/merge/state", json!({"view":0}))
}

fn loose(w: &World, path: &str, bytes: &[u8], conflicts: &str) -> Json {
    w.put(path, bytes);
    analyse(w, json!({"kind":"File","path":w.folder.join(path)}), conflicts)
}

fn args(plan: &Json) -> Json {
    json!({"view":0,"run":plan["run"],"group":plan["groups"][0]["id"]})
}

fn rows(w: &World, plan: &Json) -> Vec<Json> {
    let mut options = args(plan);
    options["filter"] = json!("All");
    let list = w.get("list/open", json!({"source":"material/merge","args":options}));
    let window = w.get("list/window", json!({"list":list["list"],"first":0,"count":100}));
    window["rows"].as_array().unwrap().clone()
}

fn apply(w: &World, plan: &Json) -> String {
    let result = w.get("material/merge/apply", args(plan));
    result["messages"][0].as_str().unwrap().to_owned()
}

fn edit(w: &World, name: &str, path: &str, value: &str) {
    w.set(w.file(name), json!({"kind":"Set","path":path,"text":[value]})).unwrap();
}

fn body(w: &World) -> Matbin {
    let Material::Matbin(file) = w.material(w.file("body")) else { unreachable!() };
    file
}

fn disk(w: &World, root: &str) -> Vec<u8> {
    std::fs::read(w.folder.join(root).join(PATH)).unwrap()
}

fn files_on_disk(w: &World, root: &str) -> Vec<BinderFile> {
    Bnd4::from_bytes(&common::content(&disk(w, root)).1).unwrap().files
}

fn external_change(w: &World, change: impl FnOnce(&mut Vec<BinderFile>)) -> Vec<u8> {
    let mut files = files_on_disk(w, "game");
    change(&mut files);
    let bytes = sb_containers::write_file(&Bnd4 { files, ..Default::default() }, DcxType::DcxDflt10000_44_9).unwrap();
    w.put(&format!("project/{PATH}"), &bytes);
    bytes
}

fn add_external(w: &World, name: &str) -> Vec<u8> {
    let key = format!(r"N:\game\{name}.matbin");
    let bytes = file("outside").to_bytes().unwrap();
    external_change(w, |files| files.push(BinderFile::new(FileFlags::FLAG1, 99, Some(key), bytes)))
}

fn merge_body(w: &World) {
    let mut theirs = file("body");
    theirs.params[0].value = Int(17);
    let state = loose(w, "body.matbin", &theirs.to_bytes().unwrap(), "TakeTheirs");
    apply(w, &state);
    assert_eq!(body(w), theirs);
}

#[test]
fn saving_a_merge_keeps_extra_untouched_occurrences_across_undo() {
    let w = world();
    merge_body(&w);
    add_external(&w, "head");
    for merged in [true, false] {
        if !merged {
            w.undo();
        }
        assert_eq!(w.save().saved.len(), 1);
        let files = files_on_disk(&w, "project");
        assert_eq!(files.len(), 5);
        assert!((0..).zip(&files).all(|(id, file)| file.id == id));
        let heads: Vec<_> = files.iter().filter(|f| f.name.as_deref() == Some(r"N:\game\head.matbin")).collect();
        assert_eq!(heads.len(), 2);
        assert_eq!(heads[0].bytes, file("head").to_bytes().unwrap());
        assert_eq!(heads[1].bytes, file("outside").to_bytes().unwrap());
        let body = Matbin::from_bytes(&files[0].bytes).unwrap();
        assert_eq!(body.params[0].value, Int(if merged { 17 } else { 1 }));
    }
}

fn refuses_changed_binder(w: &World, before: &[u8]) {
    let report = w.save();
    assert_eq!((report.saved.len(), report.failed.len()), (0, 1));
    assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
    assert_eq!(disk(w, "project"), before);
    assert_eq!(w.unsaved().len(), 1);
}

#[test]
fn a_merge_save_conflicts_if_the_binder_changes_during_publication() {
    let w = world();
    merge_body(&w);
    let outside = add_external(&w, "head");
    w.put(&format!("project/{PATH}"), &disk(&w, "game"));
    w.read(|project, _| {
        let incoming = outside.clone();
        let path = w.folder.join("project").join(PATH);
        project.parts.get::<ProjectFiles>().unwrap().before_write(move |_| {
            std::fs::write(&path, &incoming).unwrap();
            Ok(())
        });
    });
    refuses_changed_binder(&w, &outside);
    w.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().before_write(|_| Ok(())));
    assert_eq!(w.save().saved.len(), 1);
    let files = files_on_disk(&w, "project");
    assert_eq!(files.len(), 5);
    assert_eq!(files[4].bytes, file("outside").to_bytes().unwrap());
}

#[test]
fn a_competing_addition_cannot_be_replaced_by_a_new_merged_material() {
    let w = world();
    let data = binder(&[("new.matbin", file("new").to_bytes().unwrap())]);
    let state = loose(&w, PATH, &data, "TakeTheirs");
    apply(&w, &state);
    assert_eq!(w.material(w.file("new")), Material::Matbin(file("new")));
    for name in ["new", r"other\NEW"] {
        let before = add_external(&w, name);
        refuses_changed_binder(&w, &before);
    }
    // Once the competing file is resolved, the same pending merge can be saved.
    w.put(&format!("project/{PATH}"), &disk(&w, "game"));
    assert_eq!(w.save().saved.len(), 1);
    let files = files_on_disk(&w, "project");
    assert_eq!(files.len(), 5);
    assert_eq!(files[4].bytes, file("new").to_bytes().unwrap());
    // Undo now removes the saved file. A replacement by another program isn't ours to remove.
    w.undo();
    let before = add_external(&w, "new");
    refuses_changed_binder(&w, &before);
}

#[test]
fn saving_a_merge_refuses_a_duplicate_group_that_lost_an_occurrence() {
    let w = world();
    add_external(&w, "head");
    w.load().unwrap();
    merge_body(&w);
    let before = disk(&w, "game");
    w.put(&format!("project/{PATH}"), &before);
    refuses_changed_binder(&w, &before);
}

#[test]
fn saving_a_merge_refuses_ambiguous_changes_to_the_edited_key() {
    for duplicate in [true, false] {
        let w = world();
        merge_body(&w);
        let before = if duplicate {
            add_external(&w, "body")
        } else {
            external_change(&w, |files| files[0].bytes = file("outside").to_bytes().unwrap())
        };
        refuses_changed_binder(&w, &before);
    }
}

fn recover(w: &World) {
    let files = w.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    files.redirect_writes(&w.folder.join("recovery")).unwrap();
}

#[test]
fn recovery_keeps_the_pending_material_when_the_live_copy_changed() {
    let w = world();
    merge_body(&w);
    w.get("material/view/select-file", json!({ "view": 0, "file": w.file("armor") }));
    w.settings(|settings| settings.material_editor.MaterialEditor_Allow_Unmodified_Save = true);
    let outside = file("outside").to_bytes().unwrap();
    let before = external_change(&w, |files| {
        files[0].bytes.clone_from(&outside);
        files[1].bytes.clone_from(&outside);
    });
    refuses_changed_binder(&w, &before);
    recover(&w);
    assert_eq!(w.save().saved.len(), 1);
    assert_eq!(disk(&w, "project"), before);
    let files = files_on_disk(&w, "recovery");
    assert_eq!(Matbin::from_bytes(&files[0].bytes).unwrap(), body(&w));
    assert_eq!(files[1].bytes, outside);
    assert!(w.unsaved().is_empty());
}

#[test]
fn recovery_does_not_guess_a_duplicate_or_unreadable_material() {
    for duplicate in [false, true] {
        let w = world();
        merge_body(&w);
        let before = if duplicate {
            add_external(&w, "body")
        } else {
            external_change(&w, |files| files[0].bytes = b"damaged".to_vec())
        };
        recover(&w);
        refuses_changed_binder(&w, &before);
        assert!(!w.folder.join("recovery").join(PATH).exists());
    }

    // The duplicate was present from the start. Reordering it changes the meaning of each occurrence.
    let w = world();
    add_external(&w, "body");
    w.load().unwrap();
    edit(&w, "body", "Params[0].Value", "17");
    let before = external_change(&w, |files| {
        files.push(files[0].clone());
        files[0].bytes = file("outside").to_bytes().unwrap();
    });
    recover(&w);
    refuses_changed_binder(&w, &before);
    assert!(!w.folder.join("recovery").join(PATH).exists());
}

#[test]
fn merges_per_entry_in_source_order_repairs_taken_keys_and_keeps_the_unsaved_side() {
    let w = world();
    edit(&w, "body", "Params[1].Value", "12");
    let mine = body(&w);
    let mut theirs = file("body");
    theirs.params[1].value = Int(42);
    theirs.params[0].value = Int(4);
    theirs.params[0].key = 0;
    theirs.params.pop();
    theirs.params.insert(1, matbin_param("new", Int(7)));
    theirs.source_path = "other.matxml".into();
    let state = loose(&w, "BODY.matbin", &theirs.to_bytes().unwrap(), "KeepMine");
    let changes = rows(&w, &state);
    assert_eq!(
        changes.iter().map(|row| row["cells"][0].as_str().unwrap()).collect::<Vec<_>>(),
        ["Changed", "Changed", "Added", "Conflict", "Removed"]
    );
    assert_eq!(changes[3]["cells"][1], "Mine");
    assert_eq!(changes[3]["cells"][2], "Params → B");
    apply(&w, &state);
    let merged = body(&w);
    assert_eq!(merged.params, [matbin_param("A", Int(4)), matbin_param("new", Int(7)), matbin_param("B", Int(12))]);
    assert_eq!(merged.key, key_of("other.matxml"));
    w.undo();
    assert_eq!(body(&w), mine);
    w.redo();
    assert_eq!(body(&w), merged);
}

#[test]
fn whole_choices_on_shader_conflict_and_repeated_entries_skip_stale_results() {
    let w = world();
    edit(&w, "body", "ShaderPath", "mine.spx");
    let mut theirs = file("body");
    theirs.shader_path = "theirs.spx".into();
    let state = loose(&w, "body.matbin", &theirs.to_bytes().unwrap(), "TakeTheirs");
    assert_eq!(rows(&w, &state).len(), 1);
    let details = w.get("material/merge/details", args(&state));
    assert!(details["controls"].as_array().unwrap().is_empty());
    assert!(!details["notices"].as_array().unwrap().is_empty());
    edit(&w, "body", "ShaderPath", "later.spx");
    apply(&w, &state);
    assert_eq!(body(&w).shader_path, "later.spx");
    assert!(w.call("material/merge/apply", args(&state)).is_err());
    theirs.params.push(matbin_param("B", Int(4)));
    let state = loose(&w, "body.matbin", &theirs.to_bytes().unwrap(), "TakeTheirs");
    assert_eq!(rows(&w, &state)[0]["cells"][0], "Conflict");
    apply(&w, &state);
    assert_eq!(body(&w), theirs);
}

#[test]
fn set_exports_offer_a_numbered_copy_for_a_colliding_name_and_keep_the_old_material() {
    let w = world();
    let mut theirs = file("body");
    theirs.params.clear();
    let entry = SetEntryJson {
        binder: "/material/dlc.matbinbnd.dcx".into(),
        key: r"N:\dlc\body.matbin".into(),
        material: Some(MaterialJson::new("body", &Material::Matbin(theirs))),
    };
    let set = SetJson::new(vec![entry.clone(), entry]).to_text().unwrap();
    let state = loose(&w, "set.json", set.as_bytes(), "TakeTheirs");
    assert_eq!(state["groups"].as_array().unwrap().len(), 1);
    assert_eq!(state["notices"].as_array().unwrap().len(), 1);
    assert_eq!(state["groups"][0]["included"], false);
    let preview = w.get("material/merge/details", args(&state));
    assert_eq!(preview["comparisons"].as_array().unwrap().len(), 3);
    assert_eq!(preview["comparisons"][0][0], "Params → A");
    assert_eq!(preview["comparisons"][0][1], json!(["Int 1", "Int 1", null]));
    let mut option = args(&state);
    option["key"] = json!("mode");
    option["value"] = json!("AddNumbered");
    w.get("material/merge/option", option.clone());
    let details = w.get("material/merge/details", args(&state));
    assert_eq!(details["controls"][1]["key"], "binder");
    option["key"] = json!("binder");
    option["value"] = json!("obsolete");
    assert!(w.call("material/merge/option", option).is_err());
    apply(&w, &state);
    let Material::Matbin(added) = w.material(w.file("body_2")) else { unreachable!() };
    assert!(added.params.is_empty());
    assert_eq!(added.source_path, r"N:\materials\body_2.matxml");
    assert_eq!(added.key, key_of(&added.source_path));
    assert_eq!(body(&w), file("body"));
    w.undo();
    assert!(w.read(|_, bank| !bank.is_name_taken(MaterialSource::Matbin, "body_2")));
}

#[test]
fn only_a_whole_project_binder_removes_unmodified_files_and_never_an_unreadable_entry() {
    let w = world();
    edit(&w, "armor", "ShaderPath", "mine.spx");
    let mut changed = file("body");
    changed.params.reverse();
    let data = binder(&[
        ("body.matbin", changed.to_bytes().unwrap()),
        ("new.matbin", file("new").to_bytes().unwrap()),
        ("cape.matbin", b"not a material".to_vec()),
    ]);
    let partial = loose(&w, PATH, &data, "TakeTheirs");
    assert_eq!(partial["groups"].as_array().unwrap().len(), 2);
    w.put(&format!("other/{PATH}"), &data);
    let desc = Descriptor {
        project_guid: "other".into(),
        project_name: "Other".into(),
        project_type: ProjectType::ER,
        project_path: w.folder.join("other").display().to_string(),
        data_path: w.folder.join("game").display().to_string(),
        ..Default::default()
    };
    w.host.shared.update(|projects: &mut Projects| projects.list.push(desc.into()));
    let state = analyse(&w, json!({"kind":"Project","guid":"other"}), "TakeTheirs");
    assert_eq!(state["groups"].as_array().unwrap().len(), 4, "{state}");
    assert_eq!(state["notices"].as_array().unwrap().len(), 1);
    assert!(w.call("material/merge/apply", args(&partial)).is_err());
    let head = w.file("head");
    let cape = w.file("cape");
    let armor = w.file("armor");
    apply(&w, &state);
    assert_eq!(w.material(cape), Material::Matbin(file("cape")));
    assert_eq!(w.material(armor).shader_path(), "mine.spx");
    assert_eq!(body(&w), changed);
    assert_eq!(w.material(w.file("new")), Material::Matbin(file("new")));
    assert!(w.read(|_, bank| bank.find(head).is_none()));
    w.undo();
    assert_eq!(w.material(head), Material::Matbin(file("head")));
    assert_eq!(body(&w), file("body"));
    assert!(w.read(|_, bank| !bank.is_name_taken(MaterialSource::Matbin, "new")));
}

#[test]
fn mtd_export_preserves_description_and_conflict_default_can_skip_the_material() {
    let mtd = Mtd {
        shader_path: "a.fx".into(),
        description: "v".into(),
        params: vec![mtd::Param { name: "A".into(), value: mtd::ParamValue::Int(1) }],
        textures: vec![],
    };
    let data = binder(&[("stone.mtd", mtd.to_bytes().unwrap())]);
    let w = World::new(ProjectType::DS3, &BTreeMap::from([("game/mtd/allmaterialbnd.mtdbnd.dcx".into(), data)]));
    let id = w.file("stone");
    edit(&w, "stone", "Description", "mine");
    edit(&w, "stone", "Params[0].Value", "5");
    let mut theirs = mtd;
    theirs.params.clear();
    theirs.shader_path = "b.fx".into();
    let text = MaterialJson::new("stone", &Material::Mtd(theirs.clone())).to_text().unwrap();
    let state = loose(&w, "arbitrary.json", text.as_bytes(), "AskEach");
    assert_eq!(state["groups"][0]["included"], false);
    assert_eq!(state["groups"][0]["counts"]["conflicts"], 1);
    assert_eq!(state["unresolved"], 0);
    let mut option = args(&state);
    option["key"] = json!("mode");
    option["value"] = json!("Theirs");
    w.get("material/merge/option", option);
    let conflict = rows(&w, &state)[1]["id"].clone();
    let choose = json!({"view":0,"run":state["run"],"items":[conflict],"choice":"Theirs"});
    w.get("material/merge/choose", choose);
    assert_eq!(w.get("material/merge/details", args(&state))["controls"][0]["value"], "Merge");
    apply(&w, &state);
    theirs.description = "mine".into();
    assert_eq!(w.material(id), Material::Mtd(theirs));
}

#[test]
fn refreshing_one_saved_map_port_binder_keeps_unsaved_edits_and_rebuilds_the_name_index() {
    use ed_material::bank::SavedMatbins;
    use sb_project::vfs::VfsPath;
    let w = world();
    let before = w.file("body");
    let mut changed = file("body");
    changed.params[1].value = Int(73);
    let files = vec![
        BinderFile::new(FileFlags::FLAG1, 0, Some(r"N:\game\body.matbin".into()), changed.to_bytes().unwrap()),
        BinderFile::new(FileFlags::FLAG1, 1, Some(r"N:\game\stone.matbin".into()), file("stone").to_bytes().unwrap()),
    ];
    let saved = SavedMatbins::read(VfsPath::new(PATH).unwrap(), files).unwrap();
    edit(&w, "body", "Params[1].Value", "12");
    assert!(w.edit(|p| saved.check(p)).is_err());
    assert_eq!(body(&w).params[1].value, Int(12));
    w.undo();
    w.edit(|p| saved.apply(p)).unwrap();
    assert_eq!(body(&w).params[1].value, Int(73));
    assert_ne!(w.file("body"), before);
    assert!(w.read(|_, b| b.find(before).is_none()));
    assert_ne!(w.file("stone"), 0);
    assert!(w.unsaved().is_empty());
}
