//! A real map command and Param Editor, with generated game and regulation files.
use super::{make, placement::world_with, request};
use ed_maptools::port::params::{doc, PARAM};
use ed_param::{
    bank::ParamEditor,
    edit_core::{FieldEdit, ParamField, SetFields, HISTORY},
};
use sb_containers::{binder::FileFlags, BinderFile, Bnd4};
use sb_contract::{Editor, ErrorCode, SaveScope, TaskContext};
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_msb::{er, nr};
use sb_params::{Param, ParamDef, Value};
use sb_settings::Assets;
use serde_json::json;
use std::{fs, path::Path, sync::Arc};

fn binder(name: &str, bytes: Vec<u8>) -> Vec<u8> {
    let file = BinderFile::new(FileFlags::FLAG1, 0, Some(name.into()), bytes);
    Bnd4 { version: "11601000".into(), files: vec![file], ..Default::default() }.to_bytes().unwrap()
}

fn regulation(directory: &Path, definition: &str, hp: i16) {
    let xml = fs::read(Assets::path("PARAM").join(definition)).unwrap();
    let def = Arc::new(ParamDef::from_xml(&xml, false).unwrap());
    let mut param = Param::from_paramdef(def, false, 0).unwrap();
    let mut row = param.new_row(27_123, Some("Template".into()));
    param.column("hp").unwrap().write(&mut row.data, false, &Value::I16(hp)).unwrap();
    param.add_row(row).unwrap();
    let bytes = binder(&format!("{PARAM}.param"), param.to_bytes().unwrap());
    fs::write(directory.join("regulation.bin"), bytes).unwrap();
}

fn setup(source: &Path, game: &Path, nr: &mut nr::MapFile, er: &mut er::MapFile) {
    let model = "AEG027_123";
    nr.models.entries.push(make("Asset", model));
    let mut asset: nr::parts::Part = make("Asset", "AEG027_123_0000");
    asset.model_name = Some(model.into());
    nr.parts.entries.push(asset);
    let directory = source.join("asset/aeg/aeg027");
    fs::create_dir_all(&directory).unwrap();
    let mesh = include_bytes!("../fixtures/port/nr.flver");
    fs::write(directory.join("aeg027_123.geombnd.dcx"), binder("AEG027_123.flver", mesh.to_vec())).unwrap();
    er.models.entries.push(make("Asset", model));
    let mut asset: er::parts::Part = make("Asset", "AEG027_123_0100");
    asset.model_name = Some(model.into());
    er.parts.entries.push(asset);
    regulation(source, "NR/Defs/AssetEnvironmentGeometryParam.xml", 45);
    regulation(game, "ER/Defs/AssetGeometryParam.xml", 3);
}

#[test]
fn asset_rows_share_undo_save_and_repeat_without_overwriting_manual_edits() {
    let w = world_with(setup);
    let cx = TaskContext::detached(&w.host, Some(w.id));
    ParamEditor.load(&cx).unwrap();
    let mut args = request();
    args.objects = true;
    let run = || w.try_call("map/port/run", json!(args));
    let project = w.folder.join("project");
    let before = fs::read(w.folder.join("game/regulation.bin")).unwrap();
    let rows = || {
        cx.read(|p| {
            let param = doc(p)?.param();
            Ok((param.rows().len(), p.steps(HISTORY).undo.len(), p.documents().unsaved("param").count()))
        })
        .unwrap()
    };
    assert_eq!(rows(), (1, 0, 0));
    assert_eq!(run().unwrap()["rows"], 1);
    assert_eq!(rows(), (2, 1, 1));
    assert!(!project.join("regulation.bin").exists());
    assert_eq!(run().unwrap()["rows"], 0);
    assert_eq!(rows(), (2, 1, 1));
    cx.edit(|p| p.undo(HISTORY)).unwrap();
    assert_eq!(rows(), (1, 0, 0));
    cx.edit(|p| p.redo(HISTORY)).unwrap();
    let save = ParamEditor.save(&cx, SaveScope::All).unwrap();
    assert!(save.failed.is_empty(), "{save:?}");
    assert_eq!(fs::read(w.folder.join("game/regulation.bin")).unwrap(), before);
    assert!(project.join("regulation.bin").is_file());
    ParamEditor.load(&cx).unwrap();
    assert_eq!(run().unwrap()["rows"], 0);
    assert_eq!(rows(), (2, 0, 0));
    let manifest = project.join(".smithbox/port/NR_ER.json");
    let map = project.join("map/mapstudio/m10_00_00_00.msb.dcx");
    let written = || (fs::read(&manifest).unwrap(), fs::read(&map).unwrap());
    let original = written();
    cx.edit(|p| {
        let table = doc(p)?;
        let param = table.param();
        let hp = *param.column("hp").unwrap();
        assert_eq!(param.rows()[1].name.as_deref(), Some("NR AEG027_123"));
        assert_eq!(param.value(0, &hp)?, Value::I16(3));
        assert_eq!(param.value(1, &hp)?, Value::I16(45));
        let edit = FieldEdit { row: table.row_uid(1), field: ParamField::Column(hp), value: Value::I16(77) };
        let step = SetFields::new(p, vec![edit])?.unwrap();
        p.execute(HISTORY, Box::new(step))
    })
    .unwrap();
    let error = run().unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict, "{error}");
    assert!(error.message.contains(PARAM), "{error}");
    assert_eq!(written(), original);
    assert_eq!(rows(), (2, 1, 1));
    cx.edit(|p| p.undo(HISTORY)).unwrap();
    assert_eq!(run().unwrap()["rows"], 0);
}

#[test]
fn repeating_a_port_recognizes_undo_and_the_last_saved_regulation() {
    let w = world_with(setup);
    let cx = TaskContext::detached(&w.host, Some(w.id));
    ParamEditor.load(&cx).unwrap();
    let mut args = request();
    args.objects = true;
    let run = || w.call("map/port/run", json!(args))["rows"].as_u64().unwrap();
    let hp = || {
        cx.read(|p| {
            let param = doc(p)?.param();
            Ok(param.value(1, param.column("hp").unwrap())?)
        })
        .unwrap()
    };
    let save = || assert!(ParamEditor.save(&cx, SaveScope::All).unwrap().failed.is_empty());
    let source = |value| regulation(&w.folder.join("from/game"), "NR/Defs/AssetEnvironmentGeometryParam.xml", value);
    assert_eq!(run(), 1);
    save();
    source(50);
    assert_eq!(run(), 1);
    save();
    assert_eq!(run(), 0);
    cx.edit(|p| p.undo(HISTORY)).unwrap();
    assert_eq!(hp(), Value::I16(45));
    assert_eq!(run(), 1);
    assert_eq!(hp(), Value::I16(50));
    source(60);
    assert_eq!(run(), 1);
    source(70);
    assert_eq!(run(), 1);
    assert_eq!(hp(), Value::I16(70));
    cx.edit(|p| p.undo(HISTORY)).unwrap();
    assert_eq!(hp(), Value::I16(60));
    cx.edit(|p| p.undo(HISTORY)).unwrap();
    assert_eq!(hp(), Value::I16(50));
    assert_eq!(run(), 1);
    // Closing without saving the last import restores the disk row.
    ParamEditor.load(&cx).unwrap();
    assert_eq!(hp(), Value::I16(50));
    assert_eq!(run(), 1);
    assert_eq!(hp(), Value::I16(70));
}
