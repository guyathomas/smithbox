use std::path::Path;

use sb_contract::*;
use serde_json::{json, Value};

#[test]
fn errors_of_other_crates() {
    let error: AppError = sb_io::Error::OutOfBounds { offset: 16, size: 4, length: 8 }.into();
    assert_eq!(error.code, ErrorCode::Invalid);
    assert!(error.message.contains("0x10"), "{}", error.message);
    assert_eq!(AppError::from(sb_io::Error::unsupported("no Oodle")).code, ErrorCode::Unsupported);
    let field: AppError = sb_fields::FieldError::FixedLength.into();
    assert_eq!(field.code, ErrorCode::Invalid);

    let missing: Result<Vec<u8>> = std::fs::read("/nothing/here").in_file(Path::new("m10.msb"));
    let missing = missing.unwrap_err();
    assert_eq!(missing.code, ErrorCode::Io);
    assert_eq!(missing.details.as_deref(), Some("m10.msb\nNotFound"));
}

#[test]
fn a_history_names_a_known_editor() {
    let history: HistoryId = serde_json::from_value(json!({ "editor": "param", "view": 2 })).unwrap();
    assert_eq!(history, HistoryId { editor: "param", view: 2 });
    assert!(serde_json::from_value::<HistoryId>(json!({ "editor": "nothing", "view": 0 })).is_err());
}

#[test]
fn games() {
    assert_eq!(ProjectType::GAMES.len(), 13);
    for game in ProjectType::GAMES {
        assert_eq!(ProjectType::from_number(game.number()), Some(game));
        assert_eq!(game.folder().parse(), Ok(game));
        assert_eq!(format!("{game:?}"), game.folder());
    }
    assert_eq!(ProjectType::DB_NT.number(), 16);
    assert_eq!(ProjectType::from_number(11), None);
    assert_eq!(ProjectType::ER.name_key(), "PROJECT_Enum_ProjectType_ER");
}

/// The members of ProjectDescriptor.cs in the order System.Text.Json writes them: properties, then fields.
const MEMBERS: [&str; 34] = [
    "PinnedParams",
    "PinnedRows",
    "PinnedFields",
    "DirectMergeSources",
    "DirectMergeOutputPath",
    "ProjectGUID",
    "ProjectName",
    "ProjectPath",
    "DataPath",
    "ProjectType",
    "ImportedParamRowNames",
    "AutoSelect",
    "FolderTag",
    "EnableExternalMaterialData",
    "EnableMapEditor",
    "EnableModelEditor",
    "EnableTextEditor",
    "EnableParamEditor",
    "EnableGparamEditor",
    "EnableMaterialEditor",
    "EnableTextureViewer",
    "EnableFileBrowser",
    "EnableHavokEditor",
    "EnableFxEditor",
    "EnableCutsceneEditor",
    "EnableAnimationEditor",
    "EnableProjectileEditor",
    "EnableFaceGenEditor",
    "EnableBehaviorEditor",
    "EnableEmevdEditor",
    "EnableEsdEditor",
    "EnableLuaEditor",
    "EnableSoundEditor",
    "EnableTimeActEditor",
];

#[test]
fn a_descriptor_keeps_order_and_unknown_keys() {
    let text = r#"{ "Newer": { "b": 1, "a": 2 }, "PinnedRows": { "Z": [3], "A": [1, 2] }, "ProjectType": 8,
        "FolderTag": null, "EnableProjectileEditor": false, "ProjectName": "A mod" }"#;
    let descriptor: Descriptor = serde_json::from_str(text).unwrap();
    assert_eq!(descriptor.project_type, ProjectType::ER);
    assert_eq!(descriptor.folder_tag, "");
    assert!(!descriptor.enable_projectile_editor);
    assert!(descriptor.enable_face_gen_editor, "on when the file is older than the editor");

    let written: Value = serde_json::to_value(&descriptor).unwrap();
    let keys: Vec<_> = written.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys[..MEMBERS.len()], MEMBERS);
    assert_eq!(keys[MEMBERS.len()..], ["Newer"]);
    assert_eq!(written["Newer"].to_string(), r#"{"b":1,"a":2}"#);
    assert_eq!(written["PinnedRows"].to_string(), r#"{"Z":[3],"A":[1,2]}"#);
    assert_eq!(serde_json::from_value::<Descriptor>(written).unwrap(), descriptor);
}

#[test]
fn a_project_of_an_unknown_game_is_refused() {
    assert!(serde_json::from_value::<Descriptor>(json!({ "ProjectType": 99 })).is_err());
}

#[test]
fn every_editor_has_a_switch() {
    let mut descriptor = Descriptor::default();
    let without: Vec<_> =
        editor::EDITOR_IDS.into_iter().filter(|id| descriptor.switch(id).map(|on| *on = true).is_none()).collect();
    assert_eq!(without, ["project", "settings", "test"]);
    let switches = serde_json::to_value(&descriptor).unwrap();
    let off =
        switches.as_object().unwrap().iter().filter(|(key, on)| key.starts_with("Enable") && **on == json!(false));
    assert_eq!(off.count(), 0);
    assert!(descriptor.is_enabled("tae") && !descriptor.is_enabled("test"));
}
