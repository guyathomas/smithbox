//! Exercise the same review, decision and publication commands as the Project Editor.
use ed_tools::full_mod;

use sb_contract::*;
use sb_project::{project_model::ProjectModel, vfs::english};
use sb_settings::Settings;
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
};

const MODULE: &str = "ed-tools/full_mod";

#[test]
fn bindings() {
    assert_bindings(MODULE, full_mod::register);
}

struct World {
    folder: PathBuf,
    host: Arc<Host>,
    id: ProjectId,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl World {
    fn new() -> Self {
        Self::with(false)
    }
    fn with(params: bool) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = std::env::temp_dir().join(format!(
            "full-mod-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        for sub in ["game", "project", "first", "second", "third"] {
            fs::create_dir(folder.join(sub)).unwrap();
        }
        if params {
            fs::write(folder.join("game/regulation.bin"), regulation(1.0, 10)).unwrap();
        }
        let mut r = Registry::default();
        sb_contract::register(&mut r);
        sb_edit::register(&mut r);
        sb_core::register(&mut r);
        ed_text::register(&mut r);
        ed_param::register(&mut r);
        ed_fx::register(&mut r);
        ed_tae::register(&mut r);
        ed_tools::register(&mut r);
        let host = Host::new(Shared::default(), r);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_guid: "merge".into(),
            enable_param_editor: params,
            project_type: ProjectType::ER,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            ..Default::default()
        };
        let id = host
            .add_project(|p| {
                let settings = p.shared.get::<Settings>();
                let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
                p.parts.insert(model.files.clone());
                p.parts.insert(model);
                Ok(())
            })
            .unwrap();
        if params {
            ed_param::bank::ParamEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        }
        Self { folder, host, id }
    }
    fn put(&self, path: &str, bytes: &[u8]) {
        let target = self.folder.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
    fn read(&self, path: &str) -> Vec<u8> {
        fs::read(self.folder.join(path)).unwrap()
    }
    fn call(&self, op: &str, args: Value) -> Result<Value> {
        let result = self.host.call(Call { name: format!("project/full-mod/{op}"), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&result.into_json()?).unwrap())
    }
    fn task(&self, op: &str, args: Value) -> Result<Value> {
        let task = serde_json::from_value(self.call(op, args)?).unwrap();
        let result = self.host.shared.tasks().wait(task)?;
        Ok(serde_json::from_str(&result.into_json()?).unwrap())
    }
    fn analyse(&self, order: &str) -> Result<Value> {
        self.task("analyse", json!({
          "sources":[format!(" \"{}\" ",self.folder.join("first").display()),self.folder.join("second"),self.folder.join("first"),self.folder.join("third")],
          "options":{"strategy":order,"merge_entries":true,"auto_upgrade":true,"ignore_metadata":true}
        }))
    }
    fn state(&self, id: &Value) -> Result<Value> {
        self.call("state",json!({"id":id,"filter":{"text":"","unresolved":false,"regulation":null},"first":0,"count":100,"files":false}))
    }
    fn output(&self, id: &Value, folder: &str, report: bool) -> Result<Value> {
        self.task("build", json!({"id":id,"folder":self.folder.join(folder),"report":report}))
    }
    fn choose(&self, id: &Value, row: &Value, resolution: Value) -> Result<Value> {
        self.task(
            "choose",
            json!({"id":id,"scope":{"kind":"One","group":row["group"],"index":row["index"]},"resolution":resolution}),
        )
    }
}

#[test]
fn sorted_inventory_conflicts_report_and_stale_review() {
    let w = World::new();
    w.put("first/.smithbox/Project/metadata", b"ignore");
    w.put("first/project.json", b"ignore");
    w.put("first/regulation.bin.prev", b"ignore");
    w.put("first/MAP/one.bin", b"first");
    w.put("first/MAP/two.bin", b"two");
    w.put("second/map/ONE.bin", b"second");
    w.put("second/map/three.bin", b"equal");
    w.put("third/map/three.bin", b"equal");
    w.put("third/map/one.bin", b"third");
    let id = w.analyse("StopOnConflict").unwrap();
    let result = w.state(&id).unwrap();
    let stats = &result["summary"];
    for (key, count) in
        [("scanned", 9), ("ignored", 3), ("copy", 1), ("identical", 1), ("conflict", 1), ("unresolved", 1)]
    {
        assert_eq!(stats[key], count, "{result}");
    }
    assert!(w.output(&id, "merged", true).is_err());
    let next = w.choose(&id, &result["rows"][0], json!({"kind":"UseLater"})).unwrap();
    assert!(w.output(&id, "merged", true).is_err());
    fs::create_dir(w.folder.join("merged")).unwrap();
    w.output(&next, "merged", true).unwrap();
    assert_eq!(w.read("merged/MAP/one.bin"), b"third");
    assert_eq!(w.read("merged/MAP/two.bin"), b"two");
    assert_eq!(w.read("merged/MAP/three.bin"), b"equal");
    assert!(!w.folder.join("merged/.smithbox").exists());
    let report = String::from_utf8(w.read("merged/SMITHBOX_MERGE_REPORT.txt")).unwrap();
    assert!(report.contains("UseLater") && report.contains("Ignored  project.json"));
    assert!(w.output(&next, "merged", false).is_err());
    w.call("forget", next.clone()).unwrap();
    assert!(w.state(&next).is_err());
}

use sb_assets::matbin::{Matbin, Param as MaterialParam, ParamValue, Sampler};
use sb_containers::{
    binder::{FileFlags, Format},
    read_file, write_file, BinderFile, Bnd3, Bnd4, DcxType,
};
use sb_io::SoulsFile;

// The default version is a timestamp. Compatible fixtures need matching headers even across a clock tick.
const BINDER_VERSION: &str = "07D7R6";

fn entry(id: i32, name: &str, bytes: Vec<u8>) -> BinderFile {
    BinderFile::new(FileFlags::FLAG1, id, Some(name.into()), bytes)
}

fn bnd(files: Vec<BinderFile>) -> Vec<u8> {
    Bnd4 { files, version: BINDER_VERSION.into(), ..Default::default() }.to_bytes().unwrap()
}

#[test]
fn incompatible_bnd4_formats_require_a_whole_file_choice() {
    let w = World::new();
    let first = Bnd4 {
        version: BINDER_VERSION.into(),
        format: Format::IDS,
        extended: 0,
        files: vec![BinderFile::new(FileFlags::FLAG1, 1, None, vec![1])],
        ..Default::default()
    };
    w.put("first/m.bnd", &first.to_bytes().unwrap());
    let named =
        Bnd4 { format: Format::IDS | Format::NAMES1, files: vec![entry(2, "keep-this-name.bin", vec![2])], ..first }
            .to_bytes()
            .unwrap();
    w.put("second/m.bnd", &named);
    let id = w.analyse("StopOnConflict").unwrap();
    let state = w.state(&id).unwrap();
    assert_eq!(state["summary"]["conflict"], 1, "{state}");
    let row = &state["rows"][0];
    assert_eq!(row["choice"]["problem"]["kind"], "File");
    assert_eq!(w.output(&id, "out", false).unwrap_err().code, ErrorCode::Conflict);
    let id = w.choose(&id, row, json!({"kind":"UseLater"})).unwrap();
    w.output(&id, "out", false).unwrap();
    assert_eq!(w.read("out/m.bnd"), named);
}

#[test]
fn incompatible_nested_bnd3_versions_keep_a_choice_only_for_the_inner_binder() {
    let w = World::new();
    let inner = |version: &str, name: &str| {
        Bnd3 { version: version.into(), files: vec![entry(1, name, vec![1])], ..Default::default() }.to_bytes().unwrap()
    };
    let earlier = inner(BINDER_VERSION, "first.bin");
    let later = inner("07D7R7", "second.bin");
    let outer = |bytes| bnd(vec![entry(3, "inner.bnd", bytes), entry(4, "first.dat", vec![4])]);
    w.put("first/m.bnd", &outer(earlier));
    w.put("second/m.bnd", &bnd(vec![entry(3, "inner.bnd", later.clone()), entry(5, "second.dat", vec![5])]));
    let id = w.analyse("StopOnConflict").unwrap();
    let state = w.state(&id).unwrap();
    assert_eq!(state["summary"]["binder"], 1, "{state}");
    assert_eq!(state["summary"]["unresolved"], 1, "{state}");
    let row = &state["rows"][0];
    assert_eq!(row["choice"]["problem"]["kind"], "BinderEntry");
    assert_eq!(row["choice"]["problem"]["path"], "inner.bnd");
    let id = w.choose(&id, row, json!({"kind":"UseLater"})).unwrap();
    w.output(&id, "out", false).unwrap();
    let merged = Bnd4::from_bytes(&w.read("out/m.bnd")).unwrap();
    assert_eq!(
        merged.files,
        [entry(3, "inner.bnd", later), entry(4, "first.dat", vec![4]), entry(5, "second.dat", vec![5])]
    );
}

#[test]
fn nested_binders_keep_compression_match_duplicate_names_and_apply_filtered_choices() {
    let w = World::new();
    let binder = |value: u8| {
        let inner = Bnd3 {
            version: BINDER_VERSION.into(),
            files: vec![
                entry(1, "same.bin", vec![0]),
                entry(2, "same.bin", vec![value]),
                entry(3, "other.bin", vec![value]),
            ],
            ..Default::default()
        };
        let child =
            entry(9, if value == 1 { r"N:\docs\item.bnd" } else { "n:/docs/ITEM.bnd" }, inner.to_bytes().unwrap());
        let mut files = vec![child];
        if value == 2 {
            files.push(entry(10, "unique.dat", vec![77]));
        }
        write_file(&Bnd4 { files, version: BINDER_VERSION.into(), ..Default::default() }, DcxType::DcxDflt10000_24_9)
            .unwrap()
    };
    w.put("first/model.bnd.dcx", &binder(1));
    w.put("second/model.bnd.dcx", &binder(2));
    let id = w.analyse("PreferFirst").unwrap();
    let result = w.state(&id).unwrap();
    assert_eq!(result["summary"]["binder"], 1, "{result}");
    assert_eq!(result["rows"].as_array().unwrap().len(), 2, "{result}");
    let next=w.task("choose",json!({"id":id,"scope":{"kind":"Matches","filter":{"text":"same.bin #2","unresolved":false,"regulation":false}},"resolution":{"kind":"UseLater"}})).unwrap();
    let list=w.call("state",json!({"id":next,"filter":{"text":"binder","unresolved":false,"regulation":null},"first":0,"count":1,"files":true})).unwrap();
    let stats = &list["files"][0]["binder"];
    assert_eq!(stats["nested"], 1, "{list}");
    assert_eq!(stats["added"], 1);
    assert_eq!(stats["identical"], 1);
    w.output(&next, "result", false).unwrap();
    let (outer, mode) = read_file::<Bnd4>(&w.read("result/model.bnd.dcx")).unwrap();
    assert_eq!(mode, DcxType::DcxDflt10000_24_9);
    assert_eq!(outer.files[1].bytes, [77]);
    let inner = Bnd3::from_bytes(&outer.files[0].bytes).unwrap();
    assert_eq!(inner.files.iter().map(|f| f.bytes[0]).collect::<Vec<_>>(), [0, 2, 1]);
}

fn matbin(n: i32) -> Vec<u8> {
    let value = if n == 1 { ParamValue::Int(1) } else { ParamValue::Bool(true) };
    let mut m = Matbin {
        shader_path: "shader".into(),
        source_path: "source".into(),
        key: 4,
        params: vec![
            MaterialParam { name: "M".into(), key: n as u32, value },
            MaterialParam { name: "M".into(), key: 7, value: ParamValue::Float3([1., n as f32, 3.]) },
        ],
        samplers: vec![Sampler { r#type: "Texture".into(), path: format!("orig{n}"), ..Default::default() }],
    };
    if n > 1 {
        m.params.push(MaterialParam { name: "Added".into(), key: 12, value: ParamValue::Int(9) });
    }
    bnd(vec![entry(1, "stone.matbin", m.to_bytes().unwrap())])
}

#[test]
fn matbin_vector_and_sampler_fields_support_manual_values_and_type_replaces_key() {
    let w = World::new();
    w.put("first/matbin.bnd", &matbin(1));
    w.put("second/matbin.bnd", &matbin(2));
    let mut id = w.analyse("PreferFirst").unwrap();
    let choose = |id: &Value, path: &str, answer: Value| {
        let state = w.state(id).unwrap();
        let row = state["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["choice"]["problem"]["path"].as_str().unwrap().ends_with(path))
            .unwrap_or_else(|| panic!("{path}: {state}"));
        w.choose(id, row, answer)
    };
    let manual = |s: &str| json!({"kind":"Manual","value":s});
    assert!(choose(&id, "Param/M #2[1]", manual("bad")).is_err());
    assert!(choose(&id, "Param/M/Type", manual("2")).is_err());
    id = choose(&id, "Param/M/Type", json!({"kind":"UseLater"})).unwrap();
    id = choose(&id, "Param/M #2[1]", manual("-2.25")).unwrap();
    id = choose(&id, "Sampler/Texture/Path", manual("custom")).unwrap();
    w.output(&id, "merged", true).unwrap();
    let outer = Bnd4::from_bytes(&w.read("merged/matbin.bnd")).unwrap();
    let result = Matbin::from_bytes(&outer.files[0].bytes).unwrap();
    assert_eq!(result.params.len(), 3);
    assert_eq!(result.params[0].key, 2);
    assert_eq!(result.params[0].value, ParamValue::Bool(true));
    assert_eq!(result.params[1].value, ParamValue::Float3([1., -2.25, 3.]));
    assert_eq!(result.samplers[0].path, "custom");
}

#[test]
fn earlier_decisions_can_change_subsequent_conflicts() {
    let w = World::new();
    for (source, n) in [("first", 1), ("second", 2), ("third", 2)] {
        w.put(&format!("{source}/m.bnd"), &matbin(n));
    }
    let id = w.analyse("PreferLast").unwrap();
    let initial = w.state(&id).unwrap();
    let row = initial["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["choice"]["problem"]["path"].as_str().unwrap().contains("Sampler/Texture/Path"))
        .unwrap();
    let id = w.choose(&id, row, json!({"kind":"UseEarlier"})).unwrap();
    let refreshed = w.state(&id).unwrap();
    assert_eq!(
        refreshed["summary"]["conflicts"].as_u64().unwrap(),
        initial["summary"]["conflicts"].as_u64().unwrap() + 1
    );
    let row = refreshed["rows"].as_array().unwrap().last().unwrap();
    assert!(row["choice"]["problem"]["source"].as_str().unwrap().contains("third"));
    let id = w.choose(&id, row, json!({"kind":"UseEarlier"})).unwrap();
    w.output(&id, "merged", false).unwrap();
    let outer = Bnd4::from_bytes(&w.read("merged/m.bnd")).unwrap();
    let result = Matbin::from_bytes(&outer.files[0].bytes).unwrap();
    assert_eq!(result.samplers[0].path, "orig1");
}

#[test]
fn source_changes_and_unsafe_destinations_never_publish_a_partial_folder() {
    let w = World::new();
    w.put("first/a", b"one");
    w.put("second/a", b"two");
    w.put("first/safe/a", b"safe");
    let id = w.analyse("PreferLast").unwrap();
    for path in ["first", "first/deeper/output", ".", "second/a"] {
        assert!(w.output(&id, path, false).is_err(), "{path}");
    }
    assert!(!w.folder.join("first/deeper").exists());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(w.folder.join("first"), w.folder.join("alias")).unwrap();
        assert!(w.output(&id, "alias/new", false).is_err());
        assert!(!w.folder.join("first/new").exists());
    }
    w.put("first/a", b"bad");
    assert!(w.output(&id, "result", false).is_err());
    assert!(!w.folder.join("result").exists());
    w.put("first/a", b"one");
    w.put("second/new", b"x");
    assert!(w.output(&id, "result", false).is_err());
    assert!(!w.folder.join("result").exists());
    let files = fs::read_dir(&w.folder).unwrap();
    assert!(!files.filter_map(|f| f.ok()).any(|f| f.file_name().to_string_lossy().starts_with(".smithbox-merge-")));
}

#[test]
fn rejects_file_folder_collision_and_report_overwrite() {
    let w = World::new();
    w.put("first/Smithbox_Merge_Report.txt", b"previous");
    let id = w.analyse("PreferFirst").unwrap();
    assert!(w.output(&id, "out", true).is_err());
    w.output(&id, "out", false).unwrap();
    assert_eq!(w.read("out/Smithbox_Merge_Report.txt"), b"previous");
    w.put("first/one", b"file");
    w.put("second/ONE/nested", b"other");
    assert!(w.analyse("PreferFirst").is_err());
}

fn regulation(weight: f32, sell: i32) -> Vec<u8> {
    use sb_containers::{encrypt_regulation, Game};
    use sb_params::{FormatFlags1, FormatFlags2, Param, ParamDef, Value};
    let version = 19_000_003;
    let xml = fs::read(sb_settings::Assets::path("PARAM").join("ER/Defs/EquipParamAccessory.xml")).unwrap();
    let def = Arc::new(ParamDef::from_xml(&xml, true).unwrap());
    let mut param = Param::from_paramdef(def, false, version).unwrap();
    param.format_2d = FormatFlags1(0x85);
    param.format_2e = FormatFlags2(0x07);
    param.paramdef_format_version = 203;
    let mut row = param.new_row(100, Some("Ring".into()));
    for (field, value) in [("weight", Value::F32(weight)), ("sellValue", Value::I32(sell))] {
        param.column(field).unwrap().write(&mut row.data, false, &value).unwrap();
    }
    param.add_row(row).unwrap();
    let files =
        vec![entry(0, r"N:\GR\data\Param\param\GameParam\EquipParamAccessory.param", param.to_bytes().unwrap())];
    let binder = Bnd4 { version: version.to_string(), files, ..Default::default() };
    encrypt_regulation(&binder, DcxType::DcxZstd, Game::Er, Some([5; 16])).unwrap()
}

#[test]
fn source_folder_case_follows_the_filesystem_for_both_files_and_regulation_fields() {
    use ed_param::upgrader::{Context, Regulation};
    use sb_params::Value as Field;
    let w = World::with(true);
    let distinct = !w.folder.join("FIRST").exists();
    w.put("first/regulation.bin", &regulation(2., 10));
    if distinct {
        w.put("FIRST/unique.bin", b"second source");
        w.put("FIRST/regulation.bin", &regulation(1., 30));
    }
    w.put("third/regulation.bin", &regulation(1., 10));
    let sources = ["first", "FIRST", "third"].map(|name| w.folder.join(name));
    let id = w
        .task(
            "analyse",
            json!({
                "sources": sources,
                "options":{"strategy":"StopOnConflict","merge_entries":true,"auto_upgrade":true,"ignore_metadata":true}
            }),
        )
        .unwrap();
    let summary = &w.state(&id).unwrap()["summary"];
    assert_eq!(summary["scanned"], if distinct { 4 } else { 2 });
    assert_eq!(summary["regulation"], 1);
    w.output(&id, "out", false).unwrap();
    if distinct {
        assert_eq!(w.read("out/unique.bin"), b"second source");
    }
    let context = w.host.read_project(w.id, Context::of).unwrap();
    let result = Regulation::read(&w.read("out/regulation.bin"), &context).unwrap();
    let param = &result.params["EquipParamAccessory"];
    let values = ["weight", "sellValue"].map(|field| param.value(0, param.column(field).unwrap()).unwrap());
    assert_eq!(values, [Field::F32(2.), Field::I32(if distinct { 30 } else { 10 })]);
}

#[cfg(unix)]
#[test]
fn source_aliases_count_once_and_hard_linked_mods_keep_their_precedence() {
    use ed_param::merge::{
        regulation::{analyse, Source},
        Strategy,
    };
    use std::os::unix::fs::symlink;
    let w = World::with(true);
    w.put("first/regulation.bin", &regulation(2., 10));
    w.put("second/regulation.bin", &regulation(3., 10));
    fs::hard_link(w.folder.join("first/regulation.bin"), w.folder.join("third/regulation.bin")).unwrap();
    symlink("first", w.folder.join("alias")).unwrap();
    symlink("first/regulation.bin", w.folder.join("alias.bin")).unwrap();
    let sources = ["first", "second", "alias", "third"].map(|name| w.folder.join(name));
    let id = w
        .task(
            "analyse",
            json!({
                "sources": sources,
                "options":{"strategy":"PreferLast","merge_entries":true,"auto_upgrade":true,"ignore_metadata":true}
            }),
        )
        .unwrap();
    assert_eq!(w.state(&id).unwrap()["summary"]["scanned"], 3);
    let files =
        ["first/regulation.bin", "second/regulation.bin", "alias/regulation.bin", "alias.bin", "third/regulation.bin"]
            .map(|name| Source::File { path: w.folder.join(name).display().to_string() });
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let merged = analyse(&cx, &files, false, true, Strategy::PreferLast).unwrap();
    let names: Vec<_> = merged.sources.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["first/regulation.bin", "second/regulation.bin", "third/regulation.bin"]);
    assert_eq!(merged.plan.conflicts[0].selected().unwrap().sources, ["first/regulation.bin", "third/regulation.bin"]);
}

#[test]
fn a_same_version_vanilla_edit_blocks_publication_until_the_reviewed_data_returns() {
    use ed_param::upgrader::{Context, Regulation};
    use sb_containers::{decrypt_regulation, encrypt_regulation, Game, ReadOptions};
    use sb_params::Value as Field;

    let w = World::with(true);
    let original = w.read("game/regulation.bin");
    w.put("first/regulation.bin", &regulation(2., 10));
    w.put("second/regulation.bin", &regulation(3., 10));
    w.put("first/early.bin", b"staged before the regulation");
    let id = w.analyse("PreferFirst").unwrap();

    // Neither mod changes sellValue. Applying the sparse patch to a newer copy would leak 99.
    let replacement = regulation(1., 99);
    w.put("game/regulation.bin", &replacement);
    assert_eq!(w.output(&id, "out", true).unwrap_err().code, ErrorCode::Conflict);
    assert!(!w.folder.join("out").exists());
    assert_eq!(w.read("game/regulation.bin"), replacement);

    // A fresh encoding of the original binder and an unrelated game file are harmless.
    let (binder, compression) = decrypt_regulation(&original, Game::Er, &ReadOptions::default()).unwrap();
    let restored = encrypt_regulation(&binder, compression, Game::Er, Some([7; 16])).unwrap();
    assert_ne!(restored, original);
    w.put("game/regulation.bin", &restored);
    w.put("game/other.bin", b"unrelated");
    w.output(&id, "out", true).unwrap();
    let context = w.host.read_project(w.id, Context::of).unwrap();
    let result = Regulation::read(&w.read("out/regulation.bin"), &context).unwrap();
    let param = &result.params["EquipParamAccessory"];
    let values = ["weight", "sellValue"].map(|field| param.value(0, param.column(field).unwrap()).unwrap());
    assert_eq!(values, [Field::F32(2.), Field::I32(10)]);
    assert_eq!(w.read("out/early.bin"), b"staged before the regulation");
}

#[test]
fn direct_regulation_conflicts_share_the_field_editor_and_unmodified_baseline() {
    use ed_param::upgrader::{Context, Regulation};
    use sb_params::Value as Field;
    let w = World::with(true);
    w.put("first/regulation.bin", &regulation(2., 10));
    w.put("second/regulation.bin", &regulation(3., 30));
    let id = w.analyse("StopOnConflict").unwrap();
    let state = w.state(&id).unwrap();
    let row = &state["rows"][0];
    assert_eq!(row["kind"], "Regulation", "{state}");
    assert_eq!(row["conflict"]["field"], "weight");
    let next = w.choose(&id, row, json!({"kind":"Manual","value":"invalid"})).unwrap();
    assert!(w.output(&next, "out", false).is_err());
    let next = w.choose(&next, row, json!({"kind":"Manual","value":"4.25"})).unwrap();
    w.output(&next, "out", true).unwrap();
    let context = w.host.read_project(w.id, Context::of).unwrap();
    let result = Regulation::read(&w.read("out/regulation.bin"), &context).unwrap();
    let param = &result.params["EquipParamAccessory"];
    let values = ["weight", "sellValue"].map(|field| param.value(0, param.column(field).unwrap()).unwrap());
    assert_eq!(values, [Field::F32(4.25), Field::I32(30)]);
    assert_eq!(w.read("game/regulation.bin"), regulation(1., 10));
}

#[test]
fn service_merges_animation_events_and_fx_resources_with_new_ids() {
    use sb_scripts::tae::{Animation, Event, Tae, TaeFormat};
    let w = World::new();
    let anim = |id| {
        let mut t = Tae::new(TaeFormat::DS3);
        let mut a = Animation::new(id, Default::default(), format!("a000_{id:06}.hkx"));
        a.events.push(Event::new(0.0, 1.0, 1, 0, vec![1, 0, 0, 0]));
        t.animations.push(a);
        bnd(vec![entry(3_000_001, "a001.tae", t.to_bytes().unwrap())])
    };
    for (folder, id, list) in [("first", 100, b"a\r\nb\r\n"), ("second", 200, b"b\r\nc\r\n")] {
        w.put(&format!("{folder}/chr/c0000.anibnd.dcx"), &anim(id));
        let files = vec![
            entry(100_000, "f000000001.ffxreslist", list.to_vec()),
            entry(100_001, &format!("f{id:09}.ffxreslist"), b"x".to_vec()),
        ];
        w.put(&format!("{folder}/sfx/sfxbnd_c0000.ffxbnd.dcx"), &bnd(files));
    }
    let id = w.analyse("PreferFirst").unwrap();
    let list=w.call("state",json!({"id":id,"filter":{"text":"","unresolved":false,"regulation":null},"files":true,"first":0,"count":100})).unwrap();
    assert_eq!(list["files"][0]["binder"]["events"], 1, "{list}");
    assert_eq!(list["files"][1]["binder"]["effects"], 1, "{list}");
    assert_eq!(list["files"][1]["binder"]["renumbered"], 1);
    w.output(&id, "out", false).unwrap();
    let outer = Bnd4::from_bytes(&w.read("out/chr/c0000.anibnd.dcx")).unwrap();
    let tae = Tae::from_bytes(&outer.files[0].bytes).unwrap();
    assert_eq!(tae.animations.len(), 2);
    let fx = Bnd4::from_bytes(&w.read("out/sfx/sfxbnd_c0000.ffxbnd.dcx")).unwrap();
    assert_eq!(fx.files[0].bytes, b"a\r\nb\r\nc\r\n");
    assert_eq!(fx.files[2].id, 100_002);
}

#[test]
fn semantic_choices_are_tied_to_the_prior_data_even_with_identical_descriptions() {
    let w = World::new();
    let file = "sfx/sfxbnd_c0000.ffxbnd.dcx";
    for (source, byte) in [("first", 1), ("second", 2), ("third", 3)] {
        w.put(&format!("{source}/{file}"), &bnd(vec![entry(7, "s00001.tpf", vec![byte])]));
    }
    let mut id = w.analyse("StopOnConflict").unwrap();
    let state = w.state(&id).unwrap();
    assert_eq!(state["rows"][0]["choice"]["problem"]["kind"], "Effect");
    assert_eq!(state["rows"][1]["choice"]["problem"]["kind"], "Effect");
    let later = |id: &Value, at: usize| {
        let state = w.state(id).unwrap();
        w.choose(id, &state["rows"][at], json!({"kind":"UseLater"})).unwrap()
    };
    // Resolving third vs first must not silently settle third vs second. All three
    // textures have the same byte length and the same human-readable description.
    id = later(&id, 1);
    id = later(&id, 0);
    let state = w.state(&id).unwrap();
    assert_eq!(state["rows"][1]["choice"]["resolution"]["kind"], "Unresolved");
    assert!(w.output(&id, "out", false).is_err());
    id = later(&id, 1);
    w.output(&id, "out", false).unwrap();
    let merged = Bnd4::from_bytes(&w.read(&format!("out/{file}"))).unwrap();
    assert_eq!(merged.files[0].bytes, [3]);
}

#[test]
fn raw_entry_resolutions_do_not_follow_a_different_earlier_file_of_the_same_length() {
    let w = World::new();
    for (source, n) in [("first", 1), ("second", 2), ("third", 3)] {
        w.put(&format!("{source}/m.bnd"), &bnd(vec![entry(1, "a.bin", vec![n])]));
    }
    let mut id = w.analyse("StopOnConflict").unwrap();
    let answer = |id: &Value, at: usize| {
        let state = w.state(id).unwrap();
        w.choose(id, &state["rows"][at], json!({"kind":"UseLater"})).unwrap()
    };
    let state = w.state(&id).unwrap();
    assert!(state["rows"][0]["earlier"].as_str().unwrap().contains("first"));
    assert!(state["rows"][1]["earlier"].as_str().unwrap().contains("Merged earlier sources"));
    assert!(state["rows"][1]["earlier"].as_str().unwrap().contains("second"));
    id = answer(&id, 1);
    id = answer(&id, 0);
    let state = w.state(&id).unwrap();
    assert_eq!(state["rows"][1]["choice"]["resolution"]["kind"], "Unresolved");
    assert!(w.output(&id, "out", false).is_err());
    id = answer(&id, 1);
    w.output(&id, "out", false).unwrap();
    let merged = Bnd4::from_bytes(&w.read("out/m.bnd")).unwrap();
    assert_eq!(merged.files[0].bytes, [3]);
}
