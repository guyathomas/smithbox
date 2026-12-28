//! What the pages ask for, in the project of `editor`.

use ed_facegen::facegen_core::FaceGenEditor;
use ed_facegen::ui;
use ed_param::edit_core::HISTORY;
use sb_contract::*;
use serde_json::{json, Value as Json};

use super::editor::World;

impl World {
    /// The arguments of the list of faces.
    fn faces(&self, text: &str, usage: &str) -> Json {
        json!({ "param": self.doc("FaceParam"), "text": text, "exact": false, "usage": usage })
    }

    fn list(&self, source: &str, args: &Json) -> (Json, Vec<Json>) {
        let list = self.call("list/open", json!({ "source": source, "args": args })).unwrap()["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 1000 })).unwrap();
        (list, window["rows"].as_array().unwrap().clone())
    }

    fn ids(&self, source: &str, args: &Json) -> Vec<String> {
        self.list(source, args).1.iter().map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect()
    }

    /// The IDs of the shown face and of the selected ones.
    fn shown(&self) -> (Json, Vec<i32>) {
        let panel = self.call("facegen/panel", Json::Null).unwrap();
        let selected = panel["selected"].as_array().unwrap().iter();
        (panel["face"]["id"].clone(), selected.map(|row| self.label(row.as_u64().unwrap() as u32).0).collect())
    }

    fn select(&self, list: &Json, ids: &[i32], mode: &str) {
        let rows: Vec<_> = ids.iter().map(|id| self.row("FaceParam", *id)).collect();
        for row in rows {
            let args = json!({ "list": list, "rows": { "kind": "One", "id": row }, "mode": mode });
            self.call("list/select", args).unwrap();
        }
    }

    fn fields(&self, row: u32, view: Option<u32>, open: &[&str]) -> Vec<Json> {
        let target = json!({ "source": ui::FACE, "objects": [row], "view": view });
        let rows = self.call("props/rows", json!({ "target": target, "open": open })).unwrap();
        rows["rows"].as_array().unwrap().clone()
    }

    fn edit(&self, row: u32, edit: Json) -> Result<Json> {
        let target = json!({ "source": ui::FACE, "objects": [row] });
        self.call("props/edit", json!({ "target": target, "history": HISTORY, "edit": edit }))
    }
}

fn at<'a>(rows: &'a [Json], path: &str) -> &'a Json {
    rows.iter().find(|row| row["path"] == path).unwrap_or_else(|| panic!("no {path}"))
}

#[test]
fn bindings() {
    assert_bindings("ed-facegen/ui", ui::register);
}

#[test]
fn an_old_face_list_cannot_change_or_delete_a_linked_selection_in_another_param() {
    let world = World::with_faces(|_| {}, true);
    let args = world.faces("", "All");
    let (list, _) = world.list("facegen/faces", &args);
    world.select(&list, &[100], "Replace");
    let before = ["FaceParam", "FaceGenParam"].map(|name| world.bytes(name));
    let jump = |project: &mut Project| FaceGenEditor.navigate(project, &["select", "FaceGenParam", "100"]);
    world.host.edit_project(world.id, jump).unwrap();
    let old = world.row("FaceParam", 200);
    let click = json!({ "list": list, "rows": { "kind": "One", "id": old }, "mode": "Replace" });
    for (command, request) in
        [("list/select", click), ("facegen/rows/select-all", args.clone()), ("facegen/rows/delete", args.clone())]
    {
        assert_eq!(world.call(command, request).unwrap_err().code, ErrorCode::Conflict, "{command}");
    }
    assert_eq!(["FaceParam", "FaceGenParam"].map(|name| world.bytes(name)), before);
    let selected = world.call("facegen/panel", Json::Null).unwrap()["selected"].clone();
    assert_eq!(selected, json!([world.row("FaceGenParam", 100)]));
    let mut current = args;
    current["param"] = json!(world.doc("FaceGenParam"));
    world.call("facegen/rows/delete", current).unwrap();
    assert_eq!(world.bytes("FaceParam"), before[0]);
    assert_eq!(world.bytes("FaceGenParam").len(), before[1].len() - 1);
    world.undo();
    assert_eq!(world.bytes("FaceGenParam"), before[1]);
}

#[test]
fn the_list() {
    let world = World::new();
    let (list, rows) = world.list("facegen/faces", &world.faces("", "All"));
    assert_eq!(rows.len(), 15);
    assert_eq!(rows[1]["cells"], json!(["100", "Face 1", "4"]));
    assert_eq!(
        (&rows[1]["vanilla"], &rows[2]["vanilla"], &rows[6]["vanilla"]),
        (&json!("Modified"), &json!("Unchanged"), &json!("Added"))
    );
    assert_eq!(world.ids("facegen/faces", &world.faces("face 2", "All")), ["200"]);
    assert_eq!(world.ids("facegen/faces", &world.faces("modified", "All")), ["0", "100"]);
    let used = world.ids("facegen/faces", &world.faces("", "Used"));
    let unused = world.ids("facegen/faces", &world.faces("", "Unused"));
    assert_eq!(used.len() + unused.len(), 15);
    assert!(!unused.is_empty() && used.contains(&"100".to_owned()));

    // One, some, and the shown one stays
    assert_eq!(world.shown(), (Json::Null, vec![]));
    world.select(&list, &[200], "Replace");
    assert_eq!(world.shown(), (json!(200), vec![200]));
    world.select(&list, &[0, 100], "Toggle");
    assert_eq!(world.shown(), (json!(200), vec![0, 100, 200]));
    world.select(&list, &[0], "Toggle");
    assert_eq!(world.shown(), (json!(200), vec![100, 200]));
    let selected = |rows: &[Json], what: &str| rows.iter().filter(|row| row[what] == true).count();
    let (_, rows) = world.list("facegen/faces", &world.faces("", "All"));
    assert_eq!((selected(&rows, "selected"), selected(&rows, "active")), (2, 1));
    let text = world.call("facegen/rows/text", json!({ "text": "IdsAndNames" })).unwrap();
    assert_eq!(text, "100;Face 1\n200;Face 2\n");
    // Those that the filter shows
    world.call("facegen/rows/select-all", world.faces("face", "All")).unwrap();
    assert_eq!(world.shown(), (json!(200), vec![0, 100, 200, 300, 400, 500]));
    // Another way to show a face selects it alone
    world.call("facegen/select", json!({ "row": world.row("FaceParam", 200) })).unwrap();
    assert_eq!(world.shown(), (json!(200), vec![200]));
}

#[test]
fn what_is_done_with_rows() {
    let world = World::new();
    let before = world.bytes("FaceParam");
    let (list, _) = world.list("facegen/faces", &world.faces("", "All"));
    // A copy of the first one, as none is shown
    world.call("facegen/rows/new", Json::Null).unwrap();
    assert_eq!(world.shown(), (json!(1), vec![1]));
    world.undo();
    assert_eq!(world.shown(), (Json::Null, vec![]));

    world.select(&list, &[200], "Replace");
    world.select(&list, &[300], "Toggle");
    world.call("facegen/rows/duplicate", Json::Null).unwrap();
    assert_eq!(world.shown(), (json!(201), vec![201, 301]));
    // The next one that the list shows, and else the one before
    let faces = world.faces("face", "All");
    world.call("facegen/rows/delete", faces.clone()).unwrap();
    assert_eq!(world.shown(), (json!(400), vec![400]));
    world.undo();
    world.undo();
    world.select(&list, &[400], "Replace");
    world.select(&list, &[500], "Toggle");
    world.call("facegen/rows/delete", faces).unwrap();
    assert_eq!(world.shown(), (json!(300), vec![300]));
    world.undo();
    assert!(world.bytes("FaceParam") == before);

    // Copied by the Param Editor's command, and pasted into the param that is listed
    let rows = [200, 300].map(|id| world.row("FaceParam", id));
    world.call("param/row/copy", json!({ "view": 0, "rows": rows })).unwrap();
    let paste =
        |place: Json, select: bool| world.call("facegen/rows/paste", json!({ "place": place, "select": select }));
    paste(json!({ "kind": "Offset", "offset": "7000" }), true).unwrap();
    assert_eq!(world.shown(), (json!(7200), vec![7200, 7300]));
    world.select(&list, &[100], "Replace");
    paste(json!({ "kind": "AfterSelection" }), false).unwrap();
    assert_eq!(world.shown(), (json!(100), vec![100]));
    assert_eq!(world.label(world.row("FaceParam", 102)).0, 102);
    assert!(paste(json!({ "kind": "Offset", "offset": "x" }), true).is_err());

    // The variations of a face are selected
    let options = json!({ "strength": 1.0, "aroundCurrent": true, "parts": true, "colors": true, "lockedGroups": [] });
    let row = world.row("FaceParam", 100);
    let made =
        world.call("facegen/variations", json!({ "row": row, "options": options, "seed": 1, "count": 3 })).unwrap();
    let panel = world.call("facegen/panel", Json::Null).unwrap();
    assert_eq!((&panel["selected"], &panel["face"]["row"]), (&made, &made[0]));
}

#[test]
fn the_fields() {
    let world = World::new();
    let row = world.row("FaceParam", 100);
    let all = world.fields(row, None, &[]);
    let color = at(&all, "skin_color_R");
    assert_eq!(color["widget"], json!({ "kind": "Color", "alpha": false, "max": 255.0 }));
    assert_eq!(color["cells"][0]["text"].as_array().unwrap().len(), 3);
    let slider = at(&all, "faceGeoData00");
    assert_eq!(slider["widget"]["name"], "facegen/slider");
    assert_eq!(slider["widget"]["data"]["neutral"], 128);
    assert!(slider["widget"]["data"]["range"].is_array());
    assert!(slider["help"].as_str().unwrap().contains("Shape 0 - less / more"));
    let part = at(&all, "hair_partsId");
    let options = part["widget"]["options"]["Named"].as_str().unwrap();
    assert!(options.starts_with("hair_partsId/"));
    let choices = world.call("props/options", json!({ "source": ui::FACE, "name": options })).unwrap();
    assert!(choices.to_string().contains(": hr_"), "{choices}");
    let none = world.words().format("FACEGEN_Part_None", &[&part["cells"][0]["text"][0].as_str().unwrap()]);
    assert_eq!(part["decorations"][0]["text"], none);
    // As the Param Editor shows it, with the name of this one
    assert_eq!(at(&all, "decal_partsId")["widget"]["kind"], "Number");

    // Groups start open, and `open` has the closed ones
    let closed = world.fields(row, None, &["group/0"]);
    assert_eq!(closed[0]["children"], all[0]["children"]);
    assert_eq!(closed.len() as u64 + all[0]["children"].as_u64().unwrap(), all.len() as u64);

    // The search counts in the view of the editor
    world.call("facegen/search", json!({ "text": " skin_color ", "exact": false })).unwrap();
    let paths = |rows: &[Json]| rows.iter().map(|row| row["path"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!(paths(&world.fields(row, Some(0), &[])), ["group/0", "skin_color_R"]);
    assert_eq!(world.fields(row, None, &[]).len(), all.len());
}

#[test]
fn editing_the_fields() {
    let world = World::new();
    let row = world.row("FaceParam", 200);
    let before = world.bytes("FaceParam");
    let set = |path: &str, text: Json| world.edit(row, json!({ "kind": "Set", "path": path, "text": text }));
    let words = world.words();

    let vanilla = world.value(row, "faceGeoData00");
    set("faceGeoData00", json!(["7"])).unwrap();
    assert_eq!(world.undo_name(), words.format("FACEGEN_Action_Edit_Field", &[&"faceGeoData00", &200]));
    let rows = world.fields(row, None, &[]);
    let slider = at(&rows, "faceGeoData00");
    assert_eq!((&slider["cells"][0]["text"], &slider["cells"][0]["differs"]), (&json!(["7"]), &json!(true)));
    let old = world.words().format("FACEGEN_Field_Vanilla_Value", &[&vanilla]);
    assert!(slider["help"].as_str().unwrap().ends_with(&old));
    assert_eq!(
        rows.iter().filter(|row| row["widget"]["kind"] == "Group" && row["cells"][0]["differs"] == true).count(),
        1
    );
    assert!(set("faceGeoData00", json!(["300"])).is_err());

    // A part of a color that isn't given stays
    let green = world.value(row, "skin_color_G");
    set("skin_color_R", json!(["1", null, "3"])).unwrap();
    assert_eq!(world.undo_name(), words.format("FACEGEN_Action_Edit_Color", &[&"skin_color_R", &200]));
    assert_eq!((world.value(row, "skin_color_R"), world.value(row, "skin_color_G")), (1.0, green));
    set("hair_partsId", json!(["2"])).unwrap();
    set("decal_partsId", json!(["5"])).unwrap();
    assert_eq!((world.value(row, "hair_partsId"), world.value(row, "decal_partsId")), (2.0, 5.0));

    // One field, then a group: `Skin` has the color
    let revert = |path: &str| world.edit(row, json!({ "kind": "Revert", "path": path })).unwrap();
    revert("faceGeoData00");
    assert_eq!(world.undo_name(), words.format("FACEGEN_Action_Revert_Field", &[&"faceGeoData00", &200]));
    revert("group/0");
    assert_eq!(world.undo_name(), words.format("FACEGEN_Action_Revert_Group", &[&"Skin", &200]));
    revert("hair_partsId");
    revert("decal_partsId");
    assert!(world.bytes("FaceParam") == before);

    // A group from one face to two others
    let others = [300, 400].map(|id| world.row("FaceParam", id));
    assert_eq!(world.call("facegen/group/paste", json!({ "rows": others })).unwrap(), Json::Null);
    world.call("facegen/group/copy", json!({ "row": row, "path": "group/0" })).unwrap();
    let copied = &world.call("facegen/panel", Json::Null).unwrap()["copied"];
    assert_eq!(*copied, json!({ "title": "Skin", "param": "FaceParam" }));
    world.call("facegen/group/paste", json!({ "rows": others })).unwrap();
    assert_eq!(world.undo_name(), words.format("FACEGEN_Action_Paste_Group_Rows", &[&"Skin", &2]));
    for other in others {
        assert_eq!(world.value(other, "skin_color_B"), world.value(row, "skin_color_B"));
    }
}

#[test]
fn characters_and_references() {
    let world = World::new();
    let references = || world.call("facegen/references", Json::Null).unwrap();
    assert_eq!(references()["users"], Json::Null);
    let missing = references()["missing"].as_array().unwrap().clone();
    assert_eq!((&missing[0]["row"]["id"], &missing[0]["face"]), (&json!(10), &json!(5000)));
    let row = world.row("FaceParam", 100);
    world.call("facegen/select", json!({ "row": row })).unwrap();
    assert_eq!(references()["users"].as_array().unwrap().len(), 4);
    assert_eq!(references()["other"], Json::Null);

    let param = world.doc("CharaInitParam");
    let args = |text: &str, only: bool| json!({ "param": param, "text": text, "onlyWithFace": only });
    let all = world.list("facegen/characters", &args("", false)).1;
    let with_face = world.list("facegen/characters", &args("", true)).1;
    assert!(with_face.len() < all.len());
    assert_eq!(all.iter().find(|row| row["cells"][0] == "10").unwrap()["cells"], json!(["10", "Npc 1", "5000"]));
    assert_eq!(world.ids("facegen/characters", &args("NPC 37", false)), ["370"]);
    let shown = world.call("facegen/characters/shown", args("npc 3", false)).unwrap();
    assert_eq!(shown.as_array().unwrap().len(), world.ids("facegen/characters", &args("npc 3", false)).len());

    world.call("facegen/assign", json!({ "face": 100, "rows": [missing[0]["row"]["row"]] })).unwrap();
    assert_eq!(references()["users"].as_array().unwrap().len(), 5);
    assert_eq!(references()["missing"].as_array().unwrap().len(), missing.len() - 1);
}

#[test]
fn preview_an_outfit_without_editing_the_face_or_displacing_param_undo() {
    let world = World::new();
    let references = || world.call("facegen/references", Json::Null).unwrap();
    let dress = |row| world.call("facegen/references/dress", row);
    let face = world.row("FaceParam", 100);
    let character = world.row("CharaInitParam", 10);
    let original = world.bytes("CharaInitParam");
    world.call("facegen/select", json!({ "row": face })).unwrap();
    assert!(dress(json!(character)).is_err());
    world.call("facegen/assign", json!({ "face": 100, "rows": [character] })).unwrap();
    let assigned = world.bytes("CharaInitParam");
    let undo = world.undo_name();
    dress(json!(character)).unwrap();
    assert_eq!(references()["dressed"], 10);
    assert_eq!(world.bytes("CharaInitParam"), assigned);
    assert_eq!(world.undo_name(), undo);
    dress(Json::Null).unwrap();
    assert_eq!(references()["dressed"], Json::Null);
    world.undo();
    assert_eq!(world.bytes("CharaInitParam"), original);
    assert!(dress(json!(character)).is_err());
}
