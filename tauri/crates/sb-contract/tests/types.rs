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

#[test]
fn what_a_timeline_asks_for() {
    use timeline::{Drag, ItemId, Picked, Span};

    let read = |json: Value| serde_json::from_value::<Drag>(json).unwrap();
    let moved = read(json!({ "kind": "move", "id": 7, "by": -2, "copy": true }));
    assert_eq!(moved, Drag::Move { id: 7.into(), by: -2.0, copy: true });
    let scaled = read(json!({ "kind": "scale", "id": "3/20", "pivot": 0, "factor": 0.5, "copy": false }));
    assert_eq!(scaled.id(), &ItemId::Text("3/20".into()));
    assert_eq!(read(json!({ "kind": "end", "id": 7, "by": 1.5 })), Drag::End { id: 7.into(), by: 1.5 });

    let read = |json: Value| serde_json::from_value::<Picked>(json).unwrap();
    assert_eq!(read(json!({ "kind": "none" })), Picked::None);
    assert_eq!(read(json!({ "kind": "toggle", "id": 7 })), Picked::Toggle { id: 7.into() });
    let boxed = json!({ "kind": "box", "rows": [1, 2], "span": { "start": 0.5, "end": 9 }, "add": false });
    assert_eq!(read(boxed), Picked::Box { rows: (1, 2), span: Span { start: 0.5, end: 9.0 }, add: false });
}

/// The same cases as in `ui/src/lib/timeline/tests/contract.test.ts`.
#[test]
fn what_a_box_on_a_timeline_takes() {
    let span = timeline::Span { start: 10.0, end: 20.0 };
    let bars =
        [(0.0, Some(10.0)), (0.0, Some(10.5)), (19.5, Some(30.0)), (20.0, Some(30.0)), (5.0, None), (20.0, None)];
    assert_eq!(bars.map(|(start, end)| span.takes_bar(start, end)), [false, true, true, false, true, false]);
    // One that ends before it begins, and one without a length
    assert!(span.takes_bar(15.0, Some(3.0)));
    assert!(!span.takes_bar(10.0, Some(3.0)));
    assert!(span.takes_bar(15.0, Some(15.0)));
    assert_eq!([9.9, 10.0, 20.0, 20.1].map(|at| span.takes_mark(at)), [false, true, true, false]);
}

#[test]
fn what_a_timeline_shows() {
    use timeline::{Bar, Edit, Mark, Row, Selected};

    let bar = Bar { edit: Edit::ALL, ..Bar::new(7, 0, 1.5, None, "var(--ImGui_Text)") };
    let bar = serde_json::to_value(bar).unwrap();
    assert_eq!(bar["end"], Value::Null);
    assert_eq!(bar["edit"], json!({ "move": true, "start": true, "end": true }));
    assert!(bar.get("corner").is_none() && bar.get("points").is_none());
    let selected =
        |selected| serde_json::to_value(Mark { selected, ..Mark::new("0/1".to_owned(), 0, 1.0, "red") }).unwrap();
    assert_eq!(selected(Selected::Some)["selected"], "some");
    assert_eq!(
        [selected(true.into()), selected(Selected::No)].map(|mark| mark["selected"].clone()),
        [json!(true), json!(false)]
    );
    let row = serde_json::to_value(Row { id: "a".into(), label: "A".into(), ..Row::default() }).unwrap();
    assert_eq!(row, json!({ "id": "a", "label": "A", "depth": 0, "empty": "box" }));
}
