//! The commands, in a small project of Elden Ring.

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use ed_facegen::facegen_core::{self, FaceFile, FaceGenEditor, FACE_FIELD};
use ed_param::bank::{ParamBanks, ParamEditor};
use ed_param::edit_core::HISTORY;
use ed_preview::composition::CharacterFiles;
use sb_containers::binder::FileFlags;
use sb_containers::{decrypt_regulation, encrypt_regulation, BinderFile, Bnd4, DcxType, Game, ReadOptions};
use sb_contract::event::ViewChanged;
use sb_contract::*;
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_params::Param;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Localization, Settings};
use serde_json::{json, Value as Json};

use super::world::{csharp, given, given_param, written_param, Folder};

const VERSION: u64 = 11601000;

pub struct World {
    pub host: Arc<Host>,
    pub id: ProjectId,
    folder: Folder,
    /// How often another face was shown.
    pub changes: Arc<Mutex<usize>>,
}

fn regulation(params: impl Iterator<Item = (String, Param)>) -> Vec<u8> {
    let file = |(index, (name, param)): (usize, (String, Param))| {
        let path = format!("N:\\GR\\data\\Param\\param\\GameParam\\{name}.param");
        BinderFile::new(FileFlags::FLAG1, index as i32, Some(path), param.to_bytes().unwrap())
    };
    let files = params.enumerate().map(file).collect();
    let binder = Bnd4 { files, version: VERSION.to_string(), ..Bnd4::default() };
    encrypt_regulation(&binder, DcxType::DcxZstd, Game::Er, None).unwrap()
}

impl World {
    pub fn new() -> Self {
        Self::with_files(|_| {})
    }

    pub(super) fn with_files(write: impl FnOnce(&Path)) -> Self {
        Self::with_faces(write, false)
    }

    pub(super) fn with_faces(write: impl FnOnce(&Path), both: bool) -> Self {
        let folder = Folder::new();
        let given = given("ER", &folder.0);
        write(&folder.0.join("game"));
        let case = csharp().games.into_iter().find(|case| case.game == "ER").unwrap();
        // The slowest part of a test is reading the params, so only those that count
        let names = ["FaceParam", "CharaInitParam", "FaceRangeParam", "CharMakeMenuTopParam"];
        let old = |name: &str| {
            let rows = given.params.get(name)?;
            Some((name.to_owned(), given_param(VERSION, "ER", name, rows)))
        };
        let new = |name: &str| {
            let rows = case.params.get(name)?;
            Some((name.to_owned(), written_param(VERSION, "ER", name, rows)))
        };
        // Exercise the two distinct face params that can coexist in the same game.
        let other = || both.then(|| ("FaceGenParam".to_owned(), new("FaceParam").unwrap().1));
        let game = regulation(names.into_iter().filter_map(|name| old(name).or_else(|| new(name))).chain(other()));
        let project = regulation(names.into_iter().filter_map(|name| new(name).or_else(|| old(name))).chain(other()));
        fs::write(folder.0.join("game/regulation.bin"), game).unwrap();
        fs::write(folder.0.join("project/regulation.bin"), project).unwrap();

        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        sb_render::register(&mut registry);
        ed_param::register(&mut registry);
        ed_facegen::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.0.join("settings"));
        let changes = Arc::new(Mutex::new(0));
        let counter = changes.clone();
        host.subscribe(Arc::new(move |event: &Event| {
            if matches!(event, Event::ViewChanged(ViewChanged { editor, .. }) if editor == "facegen") {
                *counter.lock().unwrap() += 1;
            }
        }));
        let descriptor = Descriptor {
            project_guid: "test".to_owned(),
            project_type: ProjectType::ER,
            project_path: folder.0.join("project").display().to_string(),
            data_path: folder.0.join("game").display().to_string(),
            enable_param_editor: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            // As when a project is opened
            project.parts.insert(CharacterFiles::default());
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host, id, folder, changes };
        // Without waiting for the params
        FaceGenEditor.load(&world.cx()).unwrap();
        assert!(world.call("facegen/params", Json::Null).is_err());
        ParamEditor.load(&world.cx()).unwrap();
        world
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    pub fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    /// Runs a task to its end.
    pub(super) fn task(&self, name: &str, args: Json) -> Result<Json> {
        let task = serde_json::from_value(self.call(name, args)?).unwrap();
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?).unwrap())
    }

    fn read<T>(&self, read: impl FnOnce(&ParamBanks) -> T) -> T {
        self.host.read_project(self.id, |project| Ok(read(project.parts.get()?))).unwrap()
    }

    /// The id of the first row with an ID.
    pub fn row(&self, param: &str, id: i32) -> u32 {
        self.read(|banks| {
            let doc = banks.primary.get(param).unwrap();
            doc.row_uid(doc.rows_with_id(id).next().unwrap())
        })
    }

    pub fn doc(&self, param: &str) -> DocId {
        self.read(|banks| banks.primary.get(param).unwrap().id)
    }

    /// Everything that is in a param.
    pub fn bytes(&self, param: &str) -> Vec<(i32, String, Vec<u8>)> {
        self.read(|banks| {
            let param = banks.primary.get(param).unwrap().param();
            let rows = param.rows().iter().enumerate();
            rows.map(|(index, row)| {
                (row.id, row.name.clone().unwrap_or_default(), param.row_data(index).unwrap().to_vec())
            })
            .collect()
        })
    }

    pub fn value(&self, row: u32, field: &str) -> f64 {
        self.read(|banks| {
            let (doc, index) = banks.find(row).unwrap();
            doc.param().value(index, doc.param().column(field).unwrap()).unwrap().to_f64().unwrap()
        })
    }

    /// The ID and the name of a row.
    pub fn label(&self, row: u32) -> (i32, String) {
        self.read(|banks| {
            let (doc, index) = banks.find(row).unwrap();
            let row = &doc.param().rows()[index];
            (row.id, row.name.clone().unwrap_or_default())
        })
    }

    pub fn undo(&self) {
        self.host.edit_project(self.id, |project| project.undo(HISTORY).map(drop)).unwrap();
    }

    /// What the next step to undo is called.
    pub fn undo_name(&self) -> String {
        self.host.read_project(self.id, |project| Ok(project.steps(HISTORY).undo[0].name.clone())).unwrap()
    }

    pub fn words(&self) -> Arc<Localization> {
        self.host.shared.get()
    }
}

/// Every option on.
fn options() -> Json {
    json!({ "strength": 1.0, "aroundCurrent": true, "parts": true, "colors": true, "lockedGroups": [] })
}

#[test]
fn bindings() {
    assert_bindings("ed-facegen/facegen_core", facegen_core::register);
    assert_bindings("ed-facegen/viewport", ed_facegen::viewport::register);
}

#[test]
fn what_is_shown() {
    let world = World::new();
    let params = world.call("facegen/params", Json::Null).unwrap();
    assert_eq!(params["faces"], json!([{ "doc": world.doc("FaceParam"), "name": "FaceParam" }]));
    let characters: Vec<_> = params["characters"].as_array().unwrap().iter().map(|param| &param["name"]).collect();
    assert_eq!(characters, ["CharaInitParam"]);

    assert_eq!(world.call("facegen/shown", Json::Null).unwrap()["face"], Json::Null);
    let face = world.row("FaceParam", 100);
    let navigate = |command: &[&str]| {
        world.host.edit_project(world.id, |project| FaceGenEditor.navigate(project, command)).map_err(|e| e.message)
    };
    navigate(&["select", "faceparam", "100"]).unwrap();
    assert_eq!(world.call("facegen/shown", Json::Null).unwrap()["face"]["row"], face);
    // Showing it again is no change
    world.call("facegen/select", json!({ "row": face })).unwrap();
    assert_eq!(*world.changes.lock().unwrap(), 1);
    let missing = world.words().format("FACEGEN_Select_Missing_Row", &[&"FaceParam", &"4"]);
    assert_eq!(navigate(&["select", "FaceParam", "4"]).unwrap_err(), missing);
    assert!(navigate(&["show"]).is_err());
    let character = world.row("CharaInitParam", 0);
    assert_eq!(world.call("facegen/select", json!({ "row": character })).unwrap_err().code, ErrorCode::NotFound);

    // A step that takes the shown face away
    let variations = json!({ "row": face, "options": options(), "seed": 1, "count": 1 });
    let made = world.call("facegen/variations", variations).unwrap();
    assert_eq!(world.call("facegen/shown", Json::Null).unwrap()["face"]["row"], made[0]);
    world.undo();
    assert_eq!(world.call("facegen/shown", Json::Null).unwrap()["face"], Json::Null);
}

#[test]
fn the_layout_and_a_face() {
    let world = World::new();
    let layout = world.call("facegen/layout", json!({ "doc": world.doc("FaceParam") })).unwrap();
    let fields: Vec<_> =
        layout["groups"].as_array().unwrap().iter().flat_map(|group| group["fields"].as_array().unwrap()).collect();
    let field = |name: &str| *fields.iter().find(|field| field["names"][0] == name).unwrap();
    let slider = field("faceGeoData00");
    assert_eq!(
        (&slider["kind"], &slider["neutral"], &slider["isPart"]),
        (&json!("Slider"), &json!(128), &json!(false))
    );
    assert_eq!(slider["control"], "Shape 0 - less / more");
    assert_eq!(slider["label"], slider["caption"], "the creator's name comes first");
    assert!(slider["range"].is_array());
    assert_eq!(field("face_partsId")["isPart"], true);
    assert_eq!(field("skin_color_R")["names"], json!(["skin_color_R", "skin_color_G", "skin_color_B"]));
    assert_eq!(field("skin_color_R")["range"], Json::Null);
    assert!(field("skin_color_R")["description"].is_string() || field("skin_color_R")["label"] != "skin_color_R");
    let character = world.doc("CharaInitParam");
    assert_eq!(world.call("facegen/layout", json!({ "doc": character })).unwrap_err().code, ErrorCode::NotFound);

    world.host.shared.update::<Settings, _>(|all| all.face_gen_editor.FaceGenEditor_Show_Internal_Names = true);
    let layout = world.call("facegen/layout", json!({ "doc": world.doc("FaceParam") })).unwrap();
    for field in layout["groups"].as_array().unwrap().iter().flat_map(|group| group["fields"].as_array().unwrap()) {
        assert_eq!(field["label"], field["names"][0]);
    }

    let usage = world.call("facegen/usage", Json::Null).unwrap();
    for (id, count) in usage["counts"].as_array().unwrap().iter().map(|pair| (&pair[0], &pair[1])) {
        let row = world.row("FaceParam", id.as_i64().unwrap() as i32);
        let face = world.call("facegen/face", json!({ "row": row, "sex": null })).unwrap();
        assert_eq!(face["users"].as_array().unwrap().len(), count.as_u64().unwrap() as usize);
        let user = face["users"][0]["row"].as_u64().unwrap() as u32;
        assert_eq!(face["sex"], if world.value(user, "npcPlayerSex") == 0.0 { "Female" } else { "Male" });
        assert!(!face["parts"].as_array().unwrap().is_empty());
        assert_eq!(face["vanilla"], id.as_i64().unwrap() < 1000);
    }
    let check = world.call("facegen/check", Json::Null).unwrap();
    let expected = csharp().games.into_iter().find(|case| case.game == "ER").unwrap();
    assert_eq!(check["issues"].as_array().unwrap().iter().filter(|i| i["kind"] == "MissingFace").count(), {
        expected.missing.len()
    });
    let choices = world.call("facegen/choices", json!({ "field": "hair_partsId", "sex": "Male" })).unwrap();
    assert!(choices["choices"].as_array().unwrap().len() > 3);
}

#[test]
fn setting_and_reverting() {
    let world = World::new();
    let before = world.bytes("FaceParam");
    let (first, second) = (world.row("FaceParam", 0), world.row("FaceParam", 500));
    let set = |rows: &[u32], values: Json, kind: Json| {
        world.call("facegen/set", json!({ "rows": rows, "values": values, "kind": kind }))
    };
    // What doesn't fit or isn't there is left out, but not the rest
    let values = json!([["skin_gloss", 7], ["nothing", 1], ["skin_pores", 300]]);
    set(&[first, second], values, json!({ "kind": "Group", "title": "Skin" })).unwrap();
    for row in [first, second] {
        assert_eq!(world.value(row, "skin_gloss"), 7.0);
    }
    assert_eq!(world.undo_name(), world.words().format("FACEGEN_Action_Paste_Group_Rows", &[&"Skin", &2]));
    assert_eq!(set(&[first], json!([["skin_gloss", 7]]), json!({ "kind": "Field" })).unwrap(), Json::Null);
    set(&[first], json!([["skin_gloss", 8]]), json!({ "kind": "Field" })).unwrap();
    assert_eq!(world.undo_name(), world.words().format("FACEGEN_Action_Edit_Field", &[&"skin_gloss", &0]));
    assert_eq!(
        set(&[u32::MAX], json!([["skin_gloss", 8]]), json!({ "kind": "Field" })).unwrap_err().code,
        ErrorCode::NotFound
    );

    let face = world.call("facegen/face", json!({ "row": first, "sex": "Male" })).unwrap();
    assert!(face["modified"].as_array().unwrap().contains(&json!("skin_gloss")));
    let revert = json!({ "row": first, "fields": face["modified"], "group": "Skin" });
    world.call("facegen/revert", revert).unwrap();
    assert_eq!(world.value(first, "skin_gloss"), 128.0);
    let face = world.call("facegen/face", json!({ "row": first, "sex": "Male" })).unwrap();
    assert_eq!(face["modified"], json!([]));
    // A new face has nothing to go back to
    let new = world.row("FaceParam", 1003);
    assert_eq!(
        world.call("facegen/revert", json!({ "row": new, "fields": ["age"], "group": null })).unwrap(),
        Json::Null
    );
    for _ in 0..3 {
        world.undo();
    }
    assert_eq!(world.bytes("FaceParam"), before);
}

#[test]
fn param_row_jumps_follow_the_current_face_and_hide_negative_references() {
    let world = World::new();
    let links = |row| world.call("param/rows/jumps", json!(row)).unwrap();
    let face = world.row("FaceParam", 200);
    let expected = |row: u32| {
        json!([{
            "label": "PARAM_RowWindow_Context_Action_Open_In_FaceGen_Editor",
            "command": format!("facegen/select/FaceParam/200/from-param/{row}")
        }])
    };
    assert_eq!(links(face), expected(face));
    let character = world.row("CharaInitParam", 0);
    let previous = links(character);
    world.call("facegen/assign", json!({ "face": 200, "rows": [character] })).unwrap();
    let linked = links(character);
    assert_eq!(linked, expected(character));
    let command: Vec<_> = linked[0]["command"].as_str().unwrap().split('/').skip(1).collect();
    let navigate = || world.host.edit_project(world.id, |project| FaceGenEditor.navigate(project, &command));
    navigate().unwrap();
    assert_eq!(world.call("facegen/shown", Json::Null).unwrap()["face"]["row"], face);
    world.undo();
    assert_eq!(links(character), previous);
    assert_eq!(navigate().unwrap_err().code, ErrorCode::Conflict);
    let without_face = world.read(|banks| {
        let doc = banks.primary.get("CharaInitParam").unwrap();
        let param = doc.param();
        let field = param.column(FACE_FIELD).unwrap();
        let index = (0..doc.rows().len()).find(|i| param.value(*i, field).unwrap().to_i32().unwrap() < 0).unwrap();
        doc.row_uid(index)
    });
    assert_eq!(links(without_face), json!([]));
}

#[test]
fn characters() {
    let world = World::new();
    let rows = [world.row("CharaInitParam", 0), world.row("CharaInitParam", 10)];
    world.call("facegen/assign", json!({ "face": 200, "rows": rows })).unwrap();
    assert_eq!(world.undo_name(), world.words().format("FACEGEN_Action_Assign", &[&200, &2]));
    assert!(rows.iter().all(|row| world.value(*row, FACE_FIELD) == 200.0));

    let check = world.call("facegen/check", Json::Null).unwrap();
    let issues = check["issues"].as_array().unwrap();
    let issue = issues.iter().find(|issue| issue["row"]["param"] == "CharaInitParam").unwrap();
    let source = world.row("FaceParam", 100);
    let create = json!({ "source": source, "character": issue["row"]["row"] });
    let created = world.call("facegen/create", create.clone()).unwrap().as_u64().unwrap() as u32;
    let character = world.label(issue["row"]["row"].as_u64().unwrap() as u32);
    assert_eq!(world.label(created), (issue["face"].as_i64().unwrap() as i32, character.1));
    assert_eq!(world.value(created, "skin_gloss"), world.value(source, "skin_gloss"));
    assert_eq!(world.call("facegen/shown", Json::Null).unwrap()["face"]["row"], created);
    assert_eq!(world.call("facegen/create", create).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn random_faces() {
    let world = World::new();
    let before = world.bytes("FaceParam");
    let expected = csharp().games.into_iter().find(|case| case.game == "ER").unwrap().faces.remove(0);
    let case = &expected.random[1];
    let row = world.read(|banks| banks.primary.get("FaceParam").unwrap().row_uid(1));
    let mut options = options();
    options["aroundCurrent"] = json!(false);
    let args = json!({ "rows": [row], "sex": "Male", "options": options, "seed": case.seed });
    world.call("facegen/randomise", args).unwrap();
    for value in &case.faces[0] {
        let (field, value) = value.split_once('=').unwrap();
        assert_eq!(world.value(row, field), value.parse::<f64>().unwrap(), "{field}");
    }
    assert_eq!(world.undo_name(), world.words().format("FACEGEN_Action_Randomise", &[&100]));
    world.undo();
    assert_eq!(world.bytes("FaceParam"), before);

    // One step for all copies, each another one
    let variations = |count: u32| {
        world.call(
            "facegen/variations",
            json!({ "row": row, "sex": null, "options": options, "seed": 5, "count": count }),
        )
    };
    let made: Vec<u32> = serde_json::from_value(variations(3).unwrap()).unwrap();
    assert_eq!(made.iter().map(|row| world.label(*row).0).collect::<Vec<_>>(), [101, 102, 103]);
    let after = world.bytes("FaceParam");
    let copies: Vec<_> = after.iter().filter(|row| (101..=103).contains(&row.0)).collect();
    assert!(copies[0].2 != copies[1].2 && copies[1].2 != copies[2].2);
    world.undo();
    assert_eq!(world.bytes("FaceParam"), before);
    for count in [0, 101] {
        assert_eq!(variations(count).unwrap_err().code, ErrorCode::Invalid);
    }
}

#[test]
fn libraries() {
    let world = World::new();
    let library = |library: &str| world.task("facegen/library", json!({ "library": library })).unwrap();
    assert_eq!(library("Project")["files"], json!([]));
    let row = world.row("FaceParam", 100);
    let save = |name: &str, to: Json| {
        let path = world.task("facegen/save", json!({ "row": row, "name": name, "to": to })).unwrap();
        path.as_str().unwrap().to_owned()
    };
    let to = json!({ "kind": "Library", "library": "Project" });
    let first = save(" b: Face ", to.clone());
    save("A", to.clone());
    let folder = world.folder.0.join("project/.smithbox/Faces");
    assert_eq!(Path::new(&first), folder.join("b_ Face.face.json"));
    fs::write(folder.join("C.face.json"), "{\"Version\":9}").unwrap();
    fs::write(folder.join("other.json"), "{}").unwrap();
    let files = library("Project");
    let files = files["files"].as_array().unwrap();
    assert_eq!(files.iter().map(|file| &file["name"]).collect::<Vec<_>>(), ["A", "b: Face", "C.face.json"]);
    assert_eq!((&files[0]["source"]["id"], &files[0]["source"]["isSameGame"]), (&json!(100), &json!(true)));
    assert_eq!(files[2]["error"], world.words().format("FACEGEN_Library_Newer_Version", &[&9]));
    let chosen = world.folder.0.join("chosen.json").display().to_string();
    let exported = save("Exported", json!({ "kind": "File", "path": chosen }));
    assert!(exported.ends_with("chosen.face.json"));
    assert_eq!(world.task("facegen/file", json!({ "path": exported })).unwrap()["name"], "Exported");

    // Into another face, and as a new one
    let before = world.bytes("FaceParam");
    let target = world.row("FaceParam", 300);
    let import = |path: &str, as_new: bool| {
        let all = json!({ "shape": true, "colors": true, "parts": true, "other": true });
        world.task("facegen/import", json!({ "path": path, "row": target, "options": all, "asNew": as_new }))
    };
    let data = |id: i32| world.bytes("FaceParam").into_iter().find(|row| row.0 == id).unwrap();
    let answer = import(&first, false).unwrap();
    assert_eq!((&answer["row"], answer["notes"].as_array().unwrap().len()), (&json!(target), 1));
    assert_eq!(data(300).2, data(100).2);
    assert_eq!(world.undo_name(), world.words().format("FACEGEN_Action_Import", &[&"b: Face", &300]));
    let again = import(&first, false).unwrap();
    assert_eq!(again["notes"].as_array().unwrap().last().unwrap(), world.words().get("FACEGEN_Import_Note_Nothing"));
    world.undo();
    assert_eq!(world.bytes("FaceParam"), before);

    let words = world.words();
    let other = csharp().files.into_iter().find(|text| text.contains("\"DS3\"")).unwrap();
    let path = world.folder.0.join("other.face.json");
    fs::write(&path, &other).unwrap();
    let new = import(path.to_str().unwrap(), true).unwrap();
    let new_row = new["row"].as_u64().unwrap() as u32;
    let name = FaceFile::from_json(other.as_bytes(), &words).unwrap().name;
    assert_eq!(world.label(new_row), (301, format!("{name}_1")));
    assert!(new["notes"].as_array().unwrap().len() >= 3);
    world.undo();
    assert_eq!(world.bytes("FaceParam"), before);
    assert!(import("/nothing.face.json", true).is_err());

    // Saving is that of the params
    world.call("facegen/assign", json!({ "face": 200, "rows": [world.row("CharaInitParam", 0)] })).unwrap();
    let report = FaceGenEditor.save(&world.cx(), SaveScope::All).unwrap();
    assert!(!report.saved.is_empty(), "{report:?}");
}

/// The project of `World`, for the tests of the pages in a browser. UPDATE_FIXTURES=1 writes it again.
#[test]
fn the_project_for_the_pages() {
    let world = World::new();
    let to = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    // The salt is another one each time
    let read = |path: &Path| {
        let data = fs::read(path).unwrap();
        let (binder, _) = decrypt_regulation(&data, Game::Er, &ReadOptions::default()).unwrap();
        binder.files.into_iter().map(|file| (file.name, file.bytes)).collect::<Vec<_>>()
    };
    for name in ["game/regulation.bin", "project/regulation.bin"] {
        let (made, kept) = (world.folder.0.join(name), to.join(name));
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(kept.parent().unwrap()).unwrap();
            fs::copy(&made, &kept).unwrap();
        }
        assert!(read(&kept) == read(&made), "{} is old: UPDATE_FIXTURES=1", kept.display());
    }
}
