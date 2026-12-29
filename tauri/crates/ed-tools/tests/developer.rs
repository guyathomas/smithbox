//! Synthetic assets exercise the application and project commands without
//! opening a game process or changing any source file.
use ed_tools::developer;
use sb_containers::{binder::FileFlags, BinderFile, Bnd4, ReadOptions};
use sb_contract::{bindings::assert_bindings, Call, Host, ProjectType, Registry, Result, Shared};
use sb_io::SoulsFile;
use sb_maps::read::MapFile;
use sb_msb::{
    er::{models::Model, parts::Part},
    Entry,
};
use sb_params::{DefType, Field, ParamDef};
use sb_settings::Settings;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
};

#[test]
fn bindings() {
    assert_bindings("ed-tools/developer", developer::register);
}

struct Fixture {
    root: PathBuf,
    host: Arc<Host>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "sb-developer-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        for dir in ["game", "output", "game2", "defs", "data/File Dictionaries", "data/MSB/ER"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let mut registry = Registry::default();
        registry.module("ed-tools/developer", developer::register);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &root.join("settings"));
        Self { root, host }
    }
    fn put(&self, path: &str, bytes: &[u8]) {
        let file = self.root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    fn enable(&self) {
        self.host.shared.update::<Settings, _>(|s| {
            let dev = &mut s.developer;
            dev.Developer_Enable_Tools = true;
            dev.DEVKIT_DataPath_DataFolder = self.root.join("data").display().to_string();
            dev.DEVKIT_DataPath_ER = self.root.join("game").display().to_string();
        });
    }
    fn call(&self, name: &str, args: Value) -> Result<Value> {
        let answer = self.host.call(Call { name: format!("developer/{name}"), project: None, args })?;
        Ok(serde_json::from_str(&answer.into_json()?)?)
    }
    fn task(&self, name: &str, args: Value) -> Result<Value> {
        let id = serde_json::from_value(self.call(name, args)?)?;
        let answer = self.host.shared.tasks().wait(id)?;
        Ok(serde_json::from_str(&answer.into_json()?)?)
    }
    fn generate(&self, kind: &str, source: &str, overwrite: bool) -> Result<Value> {
        let destination = json!({"folder": self.root.join("output"), "overwrite": overwrite});
        self.task("generate", json!({"kind": kind, "source": self.root.join(source), "destination": destination}))
    }
    fn export(&self, revision: &Value, kind: &str, folder: &str) -> Result<Value> {
        let destination = json!({"folder": self.root.join(folder), "overwrite": false});
        self.task(
            "kit/export",
            json!({"game": ProjectType::ER, "revision": revision, "kind": kind, "destination": destination}),
        )
    }
    fn json(&self, name: &str) -> Value {
        serde_json::from_slice(&fs::read(self.root.join("output").join(name)).unwrap()).unwrap()
    }
}

#[test]
fn generators_respect_the_setting_and_do_not_clobber_prior_exports() {
    let f = Fixture::new();
    f.put("game/map/M00.msb.dcx", b"abc");
    assert!(f.generate("FileDictionary", "game", false).is_err());
    assert!(!f.root.join("output/new_dict.json").exists());
    f.enable();
    let report = f.generate("FileDictionary", "game", false).unwrap();
    assert_eq!(report["checked"], 1);
    let entries = f.json("new_dict.json");
    assert_eq!(entries["Entries"][0]["Extension"], "msb");
    assert_eq!(entries["Entries"][0]["Folder"], "/map");
    f.put("game/other.bin", b"some more");
    assert!(f.generate("FileDictionary", "game", false).is_err());
    assert_eq!(f.json("new_dict.json"), entries);
    assert_eq!(f.generate("FileDictionary", "game", true).unwrap()["checked"], 2);
    assert_eq!(fs::read(f.root.join("game/map/M00.msb.dcx")).unwrap(), b"abc");

    let mut def = ParamDef { param_type: "BINARY_DEFINITION".to_owned(), ..Default::default() };
    def.fields.push(Field::new(&def, DefType::S32, "count"));
    f.put("defs/one.paramdef", &def.to_bytes().unwrap());
    f.put("defs/two.bin", b"not a PARAMDEF");
    let report = f.generate("ParamdefXml", "defs", false).unwrap();
    assert_eq!(report["checked"], 2);
    assert_eq!(report["issues"].as_array().unwrap().len(), 1);
    let actual = ParamDef::from_xml(&fs::read(f.root.join("output/one.xml")).unwrap(), false).unwrap();
    assert_eq!(actual.param_type, def.param_type);
    assert_eq!(actual.fields[0].internal_name, "count");
}

fn entry<E: Entry>(kind: &str, name: &str) -> E {
    let mut value = E::new_of(E::KINDS.iter().position(|k| k.name == kind).unwrap());
    value.set_name(name.to_owned());
    value
}

fn map() -> Vec<u8> {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    let MapFile::ER(data) = &mut map else { unreachable!() };
    for name in ["AEG001_202", "AEG123_000"] {
        data.models.entries.push(entry::<Model>("Asset", name));
        let mut part = entry::<Part>("Asset", &format!("{name}_0000"));
        part.model_name = Some(name.into());
        data.parts.entries.push(part);
    }
    map.to_compressed_bytes().unwrap()
}

const MSB: &str = "map/mapstudio/m10_00_00_00.msb.dcx";

fn data(f: &Fixture) {
    let files = vec![
        BinderFile::new(FileFlags::FLAG1, 1, Some("aeg001_202.edge".into()), vec![1]),
        BinderFile::new(FileFlags::FLAG1, 2, Some("aeg001_202.GRASS".into()), vec![1]),
    ];
    let bytes = Bnd4 { files, ..Default::default() }.to_bytes().unwrap();
    f.put("game/asset/aeg001/aeg001_202.geombnd.dcx", &bytes);
    f.put(&format!("game/{MSB}"), &map());
    f.put("data/MSB/ER/SpeedTreeAssets.json", br#"{"Entries":["aeg001_202"]}"#);
    f.put("data/MSB/ER/GrassAssets.json", br#"{"Entries":["aeg123_000"]}"#);
    let dictionary = json!({"Entries":[
        {"Path":"/asset/aeg001/aeg001_202.geombnd.dcx","Folder":"/asset/aeg001","Filename":"aeg001_202","Extension":"geombnd"},
        {"Path":"/asset/aeg001/absent.geombnd.dcx","Folder":"/asset/aeg001","Filename":"absent","Extension":"geombnd","Validated":true},
        {"Path":format!("/{MSB}"),"Folder":"/map/mapstudio","Filename":"m10_00_00_00","Extension":"msb"},
    ]});
    f.put("data/File Dictionaries/ER-File-Dictionary.json", &serde_json::to_vec(&dictionary).unwrap());
    f.enable();
}

#[test]
fn kit_resolves_files_in_the_game_and_rejects_stale_sources() {
    let f = Fixture::new();
    data(&f);
    f.host
        .shared
        .update::<Settings, _>(|s| s.developer.DEVKIT_DataPath_DS3 = f.root.join("game2").display().to_string());
    f.put("data/File Dictionaries/DS3-File-Dictionary.json", br#"{"Entries":[]}"#);
    let report = f.task("kit/open", Value::Null).unwrap();
    assert_eq!(report["checked"], 2);
    let sources = f.call("kit", Value::Null).unwrap();
    let loaded = sources["sources"].as_array().unwrap().iter().filter(|s| s["entries"].is_number()).count();
    assert_eq!(loaded, 2, "{report}");
    let revision = &sources["revision"];
    f.export(revision, "Validate", "output").unwrap();
    let verified = f.json("validated_file_dictionary.json");
    assert_eq!(verified["Entries"][0]["Validated"], true);
    assert_eq!(verified["Entries"][1]["Validated"], false);
    for kind in ["Grass", "Edge"] {
        let report = f.export(revision, kind, "output").unwrap();
        assert_eq!(report["changed"], 1, "{report}");
        assert_eq!(f.json(&format!("ER_{kind}Assets.json")), json!({"Entries":["aeg001_202"]}));
    }
    assert!(f.export(revision, "Validate", "game2").is_err());
    f.host
        .shared
        .update::<Settings, _>(|s| s.developer.DEVKIT_DataPath_ER = f.root.join("game2").display().to_string());
    assert!(f.export(revision, "SpeedTree", "output").is_err());
    f.call("kit/close", Value::Null).unwrap();
    assert!(f.export(revision, "SpeedTree", "output").is_err());
    assert!(!f.root.join("output/ER_SpeedTreeAssets.json").exists());
}

fn remaining(path: &Path) -> String {
    let data = fs::read(path).unwrap();
    assert!(data.starts_with(b"DCX"));
    let MapFile::ER(map) = MapFile::read(ProjectType::ER, &data, &ReadOptions::default()).unwrap() else {
        unreachable!()
    };
    assert_eq!(map.parts.entries.len(), 1);
    map.parts.entries[0].model_name.clone().unwrap()
}

#[test]
fn kit_strips_only_explicit_copies_and_keeps_game_bytes() {
    let f = Fixture::new();
    data(&f);
    let source = f.root.join("game").join(MSB);
    let before = fs::read(&source).unwrap();
    f.task("kit/open", Value::Null).unwrap();
    let revision = &f.call("kit", Value::Null).unwrap()["revision"];
    assert!(f.export(revision, "StripTrees", "game").is_err());
    for (kind, folder, model) in [("StripTrees", "output", "AEG123_000"), ("StripGrass", "game2", "AEG001_202")] {
        let report = f.export(revision, kind, folder).unwrap();
        assert_eq!(report["changed"], 1, "{report}");
        assert_eq!(remaining(&f.root.join(folder).join(MSB)), model);
    }
    assert_eq!(fs::read(source).unwrap(), before);
}

#[cfg(unix)]
#[test]
fn kit_will_not_follow_a_directory_link_into_the_game() {
    let f = Fixture::new();
    data(&f);
    let source = f.root.join("game").join(MSB);
    let before = fs::read(&source).unwrap();
    std::os::unix::fs::symlink(f.root.join("game/map"), f.root.join("output/map")).unwrap();
    f.task("kit/open", Value::Null).unwrap();
    let revision = &f.call("kit", Value::Null).unwrap()["revision"];
    let destination = json!({"folder": f.root.join("output"), "overwrite": true});
    let result = f
        .task(
            "kit/export",
            json!({"game": ProjectType::ER, "revision": revision, "kind": "StripGrass", "destination": destination}),
        )
        .unwrap();
    assert!(result["outputs"].as_array().unwrap().is_empty());
    assert_eq!(result["issues"].as_array().unwrap().len(), 1);
    assert_eq!(fs::read(source).unwrap(), before);
}

#[test]
fn export_cannot_target_a_configured_game_that_failed_to_open() {
    let f = Fixture::new();
    data(&f);
    f.host.shared.update::<Settings, _>(|s| {
        s.developer.DEVKIT_DataPath_DS3 = f.root.join("game2").display().to_string();
    });
    // Only ER has a file dictionary.
    f.task("kit/open", Value::Null).unwrap();
    let revision = &f.call("kit", Value::Null).unwrap()["revision"];
    assert!(f.export(revision, "StripGrass", "game2").is_err());
    assert!(!f.root.join("game2").join(MSB).exists());
    assert_eq!(f.export(revision, "StripGrass", "output").unwrap()["changed"], 1);
}

#[test]
fn validators_read_vanilla_while_materials_use_the_open_project() {
    use sb_contract::{Descriptor, TaskContext};
    use sb_project::{project_model::ProjectModel, vfs::english};

    let f = Fixture::new();
    data(&f);
    f.put(&format!("project/{MSB}"), b"bad override");
    let files = ["Wood", "Wall", "Wood2"]
        .into_iter()
        .enumerate()
        .map(|(id, name)| {
            let shader = if name == "Wall" { "Stone" } else { "Bark" };
            let material = sb_assets::Matbin { shader_path: format!("shaders/{shader}.shader"), ..Default::default() };
            BinderFile::new(
                FileFlags::FLAG1,
                id as i32,
                Some(format!("material/{name}.matbin")),
                material.to_bytes().unwrap(),
            )
        })
        .collect();
    f.put("project/material/allmaterial.matbinbnd.dcx", &Bnd4 { files, ..Default::default() }.to_bytes().unwrap());
    let descriptor = Descriptor {
        project_guid: "development".into(),
        project_type: ProjectType::ER,
        project_path: f.root.join("project").display().to_string(),
        data_path: f.root.join("game").display().to_string(),
        ..Default::default()
    };
    let id = f
        .host
        .add_project(|project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        })
        .unwrap();
    let query = |name: &str, args: Value| -> Result<Value> {
        let answer = f.host.call(Call { name: format!("developer/{name}"), project: Some(id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?)?)
    };
    let paging = json!({"meshes": 0, "textures": 0, "limit": 2000});
    let usage = query("resources", paging.clone()).unwrap();
    assert_eq!(usage["meshes"]["names"], json!([]));
    assert_eq!(usage["textures"]["count"], 0);
    assert_eq!(usage["active"], false);
    query("resources/clear", Value::Null).unwrap();
    f.host.shared.update::<Settings, _>(|s| s.developer.Developer_Enable_Tools = false);
    assert!(query("resources", paging).is_err());
    assert!(query("resources/clear", Value::Null).is_err());
    f.enable();
    let task = |name: &str, args: Value| -> Result<Value> {
        let started = f.host.call(Call { name: format!("developer/{name}"), project: Some(id), args })?;
        let id = serde_json::from_str(&started.into_json()?)?;
        let answer = f.host.shared.tasks().wait(id)?;
        Ok(serde_json::from_str(&answer.into_json()?)?)
    };
    let report = task("validate", json!({"kind":"Msb","copies":true})).unwrap();
    assert!(report["checked"].as_u64().unwrap() > 0);
    let root = f.root.join("project/.tests/msb-mismatches");
    let a = fs::read(root.join("decompressed/m10_00_00_00.msb")).unwrap();
    let b = fs::read(root.join("mismatches/m10_00_00_00.msb")).unwrap();
    assert_eq!(a, b);
    assert_eq!(fs::read(f.root.join("project").join(MSB)).unwrap(), b"bad override");
    ed_material::bank::load(&TaskContext::detached(&f.host, Some(id))).unwrap();
    let destination = json!({"folder":f.root.join("output"),"overwrite":false});
    let report = task("materials", json!({"destination":destination,"groups":false,"filter":"bARk"})).unwrap();
    assert_eq!(report["changed"], 2, "{report}");
    let definitions = f.json("ER_MaterialDefinitions.json");
    assert_eq!(definitions[0]["Name"], "Wood");
    assert_eq!(definitions[1]["Name"], "Wood2");
    let table = fs::read_to_string(f.root.join("output/ER_MaterialShaders.tsv")).unwrap();
    assert_eq!(table.lines().count(), 2);
    assert!(table.lines().nth(1).unwrap().starts_with("2\tBark\t"));
    let report = task("materials", json!({"destination":destination,"groups":true,"filter":""})).unwrap();
    assert_eq!(report["changed"], 0);
    assert_eq!(f.json("ER_TextureGroups.json"), json!({}));
}

#[test]
fn normal_project_installations_are_protected_even_after_opening_the_kit() {
    use sb_contract::Descriptor;
    use sb_core::app_host::Projects;
    let f = Fixture::new();
    data(&f);
    f.task("kit/open", Value::Null).unwrap();
    let revision = &f.call("kit", Value::Null).unwrap()["revision"];
    let other = f.root.join("game2");
    f.put(&format!("game2/{MSB}"), b"another game");
    f.host.shared.update::<Projects, _>(|p| {
        p.list.push(Arc::new(Descriptor {
            data_path: other.display().to_string(),
            project_type: ProjectType::ER,
            ..Default::default()
        }));
    });
    let destination = json!({"folder":other,"overwrite":true});
    let args = json!({"game":ProjectType::ER,"revision":revision,"kind":"StripTrees","destination":destination});
    assert!(f.task("kit/export", args).is_err());
    assert_eq!(fs::read(other.join(MSB)).unwrap(), b"another game");
    let args = json!({"kind":"Layout","source":"","destination":destination});
    assert!(f.task("generate", args).is_err());
    assert!(!other.join("layout_export.txt").exists());
    assert_eq!(f.export(revision, "StripTrees", "output").unwrap()["changed"], 1);
}
