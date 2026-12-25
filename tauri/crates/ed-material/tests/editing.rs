//! The edits, the views and the properties: that every action can be undone, what is refused, and what the page gets.

mod common;

use common::{matbin_param, project, signature, World};
use ed_material::bank::MaterialBank;
use ed_material::edit::*;
use ed_material::material::*;
use ed_material::props::{PARAMETERS, TEXTURES};
use sb_assets::matbin;
use sb_contract::event::ViewChange;
use sb_contract::*;
use sb_edit::testing::assert_undo;
use sb_edit::Edit;
use serde_json::{json, Value as Json};

/// Everything an edit can change: the files of every binder with what is in them, and what is selected.
fn snapshot(project: &Project) -> Vec<String> {
    let bank = project.parts.get::<MaterialBank>().unwrap();
    let mut all = Vec::new();
    for binder in bank.binders() {
        all.push(format!("{:?} {}", binder.doc, binder.path.as_str()));
        for file in binder.files() {
            let content = file.material().map(|material| signature(material)).unwrap_or_default();
            all.push(format!("{} {} {} {content}", file.id, file.key, file.is_modified()));
        }
    }
    all
}

fn selected(project: &Project) -> Option<u32> {
    project.parts.get::<MaterialViews>().unwrap().get(0).unwrap().selection().file
}

/// Does what `make` makes in the first view, back and forth.
fn undo_of<A: Action + 'static>(world: &World, make: impl FnOnce(&Project) -> Result<Option<A>>) {
    world
        .edit(|project| {
            let action = make(project)?.expect("it does something");
            let reports = assert_undo(project, history(0), Box::new(action), snapshot);
            assert!(matches!(&reports.applied.ids, ChangedIds::These(ids) if !ids.is_empty()));
            assert!(!project.steps(history(0)).undo[0].name.contains("MAT_"), "its text is there");
            Ok(())
        })
        .unwrap();
}

fn property(file: u32, source: &str, edit: PropertyEdit) -> impl FnOnce(&Project) -> Result<Option<AnyAction>> + '_ {
    let source = source.to_owned();
    move |project| {
        let target = Target { source, objects: vec![file], view: None };
        Ok(project.shared.provider(&target.source)?.action(project, &target, &edit)?.map(AnyAction))
    }
}

struct AnyAction(Box<dyn Action>);

impl Action for AnyAction {
    fn apply(&mut self, project: &mut Project, is_redo: bool) -> Result<Changes> {
        self.0.apply(project, is_redo)
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.0.undo(project)
    }
    fn describe(&self) -> Description {
        self.0.describe()
    }
}

fn set(path: &str, text: &[&str]) -> PropertyEdit {
    PropertyEdit::Set { path: path.to_owned(), text: text.iter().map(|text| Some((*text).to_owned())).collect() }
}

fn key(world: &World, file: u32) -> String {
    world.read(|_, bank| bank.find(file).unwrap().2.key.to_string())
}

/// The matbins of the project, so that names mean those and not the MTDs, which have the same.
fn matbin(world: &World, name: &str) -> u32 {
    world.file(&format!(r"N:\GR\data\INTERROOT_win64\material\matbin\{name}.matbin"))
}

fn matbin_of(world: &World, file: u32) -> sb_assets::Matbin {
    let Material::Matbin(matbin) = world.material(file) else { panic!() };
    matbin
}

#[test]
fn every_edit_of_files_can_be_undone() {
    let world = project("er");
    let body = matbin(&world, "c1000_Body");
    let text = world.get("material/file/json", json!({ "file": body }));
    let text = text.as_str().unwrap();
    undo_of(&world, |project| duplicate(project, 0, body, "copy").map(Some));
    undo_of(&world, |project| rename(project, body, "renamed"));
    undo_of(&world, |project| delete(project, body).map(Some));
    let glow = matbin(&world, "Glow");
    undo_of(&world, |project| paste_over(project, glow, text).map(Some));
    undo_of(&world, |project| import(project, 0, glow, text).map(Some));
    let rock = matbin(&world, "M[AMSN]_Rock");
    undo_of(&world, |project| revert(project, rock));
    let old = project_file(&world, "Glow", MaterialSource::Mtd);
    undo_of(&world, |project| delete(project, old).map(Some));
}

fn project_file(world: &World, name: &str, source: MaterialSource) -> u32 {
    world.read(|_, bank| bank.file_named(source, name).unwrap())
}

#[test]
fn every_edit_of_entries_can_be_undone() {
    let world = project("er");
    let rock = matbin(&world, "M[AMSN]_Rock");
    let entry = |list: &str| {
        let args = json!({ "file": matbin(&world, "c1000_Body"), "list": list, "index": 0 });
        world.get("material/entry/json", args).as_str().unwrap().to_owned()
    };
    let (param, sampler) = (entry("Params"), entry("Samplers"));
    undo_of(&world, |project| restore_entries(project, rock));
    let last = world.material(rock).len(EntryList::Samplers).unwrap() - 1;
    // One of the game's that the project has with another path
    let changed = matbin_of(&world, rock).samplers.iter().position(|sampler| sampler.path == "mine.tif").unwrap();
    assert!(changed < last);
    undo_of(&world, |project| revert_entry(project, rock, EntryList::Samplers, changed));
    undo_of(&world, |project| paste_entry(project, rock, EntryList::Params, 0, true, &param).map(Some));
    undo_of(&world, |project| paste_entry(project, rock, EntryList::Params, 1, false, &param).map(Some));
    undo_of(&world, |project| paste_entry(project, rock, EntryList::Samplers, 99, true, &sampler).map(Some));
    undo_of(&world, |project| set_texture(project, rock, 0, "other"));
    let change = Change::Set("Params[0].Key".parse().unwrap(), FieldValue::Key(1));
    undo_of(&world, |_| Ok(EditMaterials::of("break the key", rock, vec![change])));
    undo_of(&world, |project| fix_key(project, rock, "Params[0].Key".parse().unwrap()));
    assert_eq!(matbin_of(&world, rock).params[0].key, key_of(&matbin_of(&world, rock).params[0].name));

    let world = project("ds3");
    let glow = world.file("Glow");
    undo_of(&world, |project| add_missing(project, glow));
}

#[test]
fn every_edit_of_a_property_can_be_undone() {
    let world = project("er");
    let body = matbin(&world, "c1000_Body");
    let at = |edit: fn(String, u32) -> PropertyEdit, path: &str, index| edit(path.to_owned(), index);
    let insert = |path: String, index| PropertyEdit::insert(path, index);
    let remove = |path, index| PropertyEdit::Remove { path, index };
    undo_of(&world, property(body, PARAMETERS, set("ShaderPath", &["a.spx"])));
    undo_of(&world, property(body, PARAMETERS, set("SourcePath", &["b.matxml"])));
    undo_of(&world, property(body, PARAMETERS, set("Params[0].Name", &["n"])));
    undo_of(&world, property(body, PARAMETERS, set("Params[0].Type", &["Float5"])));
    undo_of(&world, property(body, PARAMETERS, set("Params[0].Value", &["1", "2", "3", "4", "5"])));
    undo_of(&world, property(body, PARAMETERS, set("Params[0].Value[4]", &["7.5"])));
    let step = PropertyEdit::Step { path: "Params[0].Value".into(), part: 1, steps: 3.0 };
    undo_of(&world, property(body, PARAMETERS, step));
    undo_of(&world, property(body, PARAMETERS, at(insert, "Params", 1)));
    undo_of(&world, property(body, PARAMETERS, at(remove, "Params", 0)));
    undo_of(&world, property(body, PARAMETERS, PropertyEdit::Revert { path: "ShaderPath".into() }));
    undo_of(&world, property(body, TEXTURES, set("Samplers[0].Type", &["t"])));
    undo_of(&world, property(body, TEXTURES, set("Samplers[0].Path", &["p"])));
    undo_of(&world, property(body, TEXTURES, set("Samplers[0].Unk14", &["1.5", "2"])));

    let old = project_file(&world, "c1000_Body", MaterialSource::Mtd);
    undo_of(&world, property(old, PARAMETERS, set("Description", &["line\nline"])));
    undo_of(&world, property(old, TEXTURES, set("Textures[0].UVNumber", &["-5"])));
    undo_of(&world, property(old, TEXTURES, set("Textures[0].ShaderDataIndex", &["9"])));
    undo_of(&world, property(old, TEXTURES, set("Textures[0].Extended", &["false"])));
    undo_of(&world, property(old, TEXTURES, at(insert, "Textures[0].UnkFloats", 0)));
    undo_of(&world, property(old, TEXTURES, set("Textures[0].UnkFloats[0]", &["0.25"])));
    undo_of(&world, property(old, TEXTURES, at(remove, "Textures[0].UnkFloats", 0)));
    undo_of(&world, property(old, TEXTURES, at(insert, "Textures", 0)));
    undo_of(&world, property(old, TEXTURES, at(remove, "Textures", 0)));
}

/// A MATBIN's text and its key are one step.
#[test]
fn a_key_follows_its_text() {
    let world = project("er");
    let body = matbin(&world, "c1000_Body");
    world.set(body, json!({ "kind": "Set", "path": "Params[0].Name", "text": ["Ｎame"] })).unwrap();
    world.set(body, json!({ "kind": "Set", "path": "Samplers[1].Type", "text": ["type"] })).unwrap();
    world.set(body, json!({ "kind": "Set", "path": "SourcePath", "text": ["x.matxml"] })).unwrap();
    let edited = matbin_of(&world, body);
    assert_eq!(edited.params[0].key, key_of("Ｎame"));
    assert_eq!(edited.samplers[1].key, key_of("type"));
    assert_eq!(edited.key, key_of("x.matxml"));
    world.undo();
    world.undo();
    world.undo();
    assert!(world.unsaved().is_empty());
    let edit = json!({ "kind": "Set", "path": "Key", "text": ["1"] });
    assert_eq!(world.set(body, edit).unwrap_err().code, ErrorCode::Invalid);
}

/// The type decides what the value is, so a change of it starts at 0.
#[test]
fn a_param_of_another_type_starts_at_zero() {
    let world = project("er");
    let (body, old) = (matbin(&world, "c1000_Body"), project_file(&world, "c1000_Body", MaterialSource::Mtd));
    let types = [
        ("Bool", Value::Bool(false)),
        ("Int", Value::Ints(vec![0])),
        ("Int2", Value::Ints(vec![0; 2])),
        ("Float", Value::Floats(vec![0.0])),
        ("Float2", Value::Floats(vec![0.0; 2])),
        ("Float3", Value::Floats(vec![0.0; 3])),
        ("Float4", Value::Floats(vec![0.0; 4])),
        ("Float5", Value::Floats(vec![0.0; 5])),
    ];
    // Another one to begin with
    for file in [body, old] {
        let _ = world.set(file, json!({ "kind": "Set", "path": "Params[0].Type", "text": ["Float2"] })).unwrap();
        let _ = world.set(file, json!({ "kind": "Set", "path": "Params[0].Value", "text": ["3", "4"] })).unwrap();
        let _ = world.set(file, json!({ "kind": "Set", "path": "Params[0].Type", "text": ["Int"] })).unwrap();
        for (name, value) in &types {
            let edit = json!({ "kind": "Set", "path": "Params[0].Type", "text": [name] });
            let result = world.set(file, edit);
            if *name == "Float5" && file == old {
                assert!(result.is_err(), "an MTD has no such type");
                continue;
            }
            result.unwrap();
            assert_eq!(world.material(file).entry(EntryList::Params, 0).unwrap().value().as_ref(), Some(value));
        }
        let wrong = json!({ "kind": "Set", "path": "Params[0].Type", "text": ["None"] });
        assert!(world.set(file, wrong).is_err());
    }
}

#[test]
fn edits_that_change_nothing_are_no_steps() {
    let world = project("er");
    let body = matbin(&world, "c1000_Body");
    let path = matbin_of(&world, body).shader_path;
    assert!(world.set(body, json!({ "kind": "Set", "path": "ShaderPath", "text": [path] })).unwrap().is_null());
    assert!(world.set(body, json!({ "kind": "Set", "path": "ShaderPath", "text": [null] })).unwrap().is_null());
    assert!(world.get("material/file/revert", json!({ "view": 0, "file": body })).is_null(), "it is as in the game");
    assert!(world.get("material/entries/restore", json!({ "view": 0, "file": body })).is_null());
    assert!(world.get("material/entry/fix-key", json!({ "view": 0, "file": body, "path": "Key" })).is_null());
    let name = json!({ "view": 0, "file": body, "name": " c1000_Body " });
    assert!(world.get("material/file/rename", name).is_null());
    let sampler = &matbin_of(&world, body).samplers[0];
    assert!(!sampler.path.is_empty());
    let texture = json!({ "view": 0, "file": body, "index": 0, "texture": short_name(&sampler.path) });
    assert!(world.get("material/entry/set-texture", texture).is_null());
    let steps = world.read(|project, _| project.steps(history(0)).undo.len());
    assert_eq!((steps, world.unsaved().len()), (0, 0));
}

fn code(result: Result<Json>) -> ErrorCode {
    result.unwrap_err().code
}

#[test]
fn wrong_edits_are_refused_and_change_nothing() {
    let world = project("er");
    let before = world.read(|project, _| snapshot(project));
    let (body, old) = (matbin(&world, "c1000_Body"), project_file(&world, "c1000_Body", MaterialSource::Mtd));
    let unreadable = matbin(&world, "broken");
    let edit = |kind: &str, path: &str, more: Json| {
        let mut edit = json!({ "kind": kind, "path": path });
        edit.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        code(world.set(body, edit))
    };
    assert_eq!(edit("Set", "Params[99].Name", json!({ "text": ["a"] })), ErrorCode::NotFound);
    assert_eq!(edit("Set", "Textures[0].Path", json!({ "text": ["a"] })), ErrorCode::NotFound);
    assert_eq!(edit("Set", "Params[0].Nothing", json!({ "text": ["a"] })), ErrorCode::NotFound);
    assert_eq!(edit("Set", "", json!({ "text": ["a"] })), ErrorCode::NotFound);
    assert_eq!(edit("Set", "Params[18446744073709551616].Name", json!({ "text": ["a"] })), ErrorCode::NotFound);
    assert_eq!(edit("Insert", "Params", json!({ "index": 99 })), ErrorCode::NotFound);
    assert_eq!(edit("Remove", "Params", json!({ "index": 99 })), ErrorCode::NotFound);
    assert_eq!(edit("Insert", "Params[0].Value", json!({ "index": 0 })), ErrorCode::Invalid);
    assert_eq!(edit("Set", "Params", json!({ "text": ["a"] })), ErrorCode::Invalid);
    assert_eq!(edit("Revert", "ShaderPath", json!({})), ErrorCode::Invalid, "it is as in the game");
    assert_eq!(edit("Step", "ShaderPath", json!({ "part": 0, "steps": 1.0 })), ErrorCode::Invalid);

    let of = |file: u32, more: Json| {
        let mut args = json!({ "view": 0, "file": file });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        args
    };
    for command in ["material/file/delete", "material/file/revert", "material/entries/restore"] {
        assert_eq!(code(world.call(command, of(unreadable, json!({})))), ErrorCode::NotFound, "{command}");
        assert_eq!(code(world.call(command, of(u32::MAX, json!({})))), ErrorCode::NotFound, "{command}");
        assert_eq!(code(world.call(command, json!({ "view": 7, "file": body }))), ErrorCode::NotFound, "{command}");
    }
    let name = |name: &str| code(world.call("material/file/rename", of(body, json!({ "name": name }))));
    for wrong in ["", "  ", "Glow", "GLOW", "a/b", "a:b", "a\nb"] {
        assert_eq!(name(wrong), ErrorCode::Refused, "{wrong}");
    }
    assert_eq!(
        code(world.call("material/file/duplicate", of(body, json!({ "name": "C1000_body" })))),
        ErrorCode::Refused
    );

    // Texts from elsewhere
    let paste = |file: u32, text: &str| code(world.call("material/file/paste", of(file, json!({ "text": text }))));
    let text = world.get("material/file/json", json!({ "file": body }));
    let text = text.as_str().unwrap();
    assert_eq!(paste(old, text), ErrorCode::Invalid, "a MATBIN is no MTD");
    assert_eq!(paste(body, "nothing"), ErrorCode::Invalid);
    assert_eq!(paste(body, &"[".repeat(100_000)), ErrorCode::Invalid);
    let entry = world.get("material/entry/json", json!({ "file": body, "list": "Params", "index": 0 }));
    let paste = |list: &str, text: &str| {
        let more = json!({ "list": list, "index": 0, "over": false, "text": text });
        code(world.call("material/entry/paste", of(body, more)))
    };
    assert_eq!(paste("Samplers", entry.as_str().unwrap()), ErrorCode::Invalid);
    assert_eq!(paste("Textures", entry.as_str().unwrap()), ErrorCode::Invalid);
    assert_eq!(paste("Params", text), ErrorCode::Invalid);
    assert_eq!(paste("Params", &entry.as_str().unwrap().replace("\"Param\"", "\"Sampler\"")), ErrorCode::Invalid);
    assert_eq!(
        code(world.call("material/entry/fix-key", of(body, json!({ "path": "Params[0].Name" })))),
        ErrorCode::Invalid
    );
    assert_eq!(code(world.call("material/entry/fix-key", of(body, json!({ "path": "x" })))), ErrorCode::Invalid);
    assert_eq!(
        code(world.call("material/entry/set-texture", of(body, json!({ "index": 99, "texture": "a" })))),
        ErrorCode::NotFound
    );
    assert_eq!(world.read(|project, _| snapshot(project)), before);
    assert!(world.unsaved().is_empty());
}

#[test]
fn names_of_files_are_checked_for_the_user() {
    let world = project("er");
    let body = matbin(&world, "c1000_Body");
    let check = |name: &str, usage: &str| {
        let result = world.get("material/file/name-problem", json!({ "file": body, "name": name, "usage": usage }));
        (result["problem"].as_str().map(str::to_owned), result["result"].as_str().map(str::to_owned))
    };
    let path = |name: &str| Some(format!(r"N:\GR\data\INTERROOT_win64\material\matbin\{name}.matbin"));
    assert_eq!(check(" new name ", "Rename"), (None, path("new name")));
    assert_eq!(check("c1000_Body", "Rename"), (None, None), "its own");
    assert_eq!(check("C1000_BODY", "Rename"), (None, path("C1000_BODY")), "only the case");
    assert!(check("C1000_BODY", "Duplicate").0.is_some());
    assert!(check("BROKEN", "Rename").0.is_some(), "also that of a file that can't be read");
    assert!(check("a?", "Rename").0.is_some());

    assert_eq!(world.get("material/file/unique-name", json!({ "file": body })), json!("c1000_Body_copy"));
    world.run("material/file/duplicate", json!({ "view": 0, "file": body, "name": "c1000_Body_copy" }));
    assert_eq!(world.get("material/file/unique-name", json!({ "file": body })), json!("c1000_Body_copy2"));
}

/// The path that a MATBIN was made from, and with it its key, follow the name of the file.
#[test]
fn a_new_name_goes_into_the_source_path() {
    let world = project("er");
    let body = matbin(&world, "c1000_Body");
    let source = matbin_of(&world, body).source_path;
    assert!(source.ends_with("\\c1000_Body.matxml"), "{source}");
    world.run("material/file/duplicate", json!({ "view": 0, "file": body, "name": "one" }));
    let one = matbin_of(&world, matbin(&world, "one"));
    assert_eq!(one.source_path, source.replace("c1000_Body", "one"));
    assert_eq!(one.key, key_of(&one.source_path));
    world.run("material/file/rename", json!({ "view": 0, "file": body, "name": "two" }));
    assert_eq!(matbin_of(&world, body).source_path, source.replace("c1000_Body", "two"));
    // One of another name stays
    world.set(body, json!({ "kind": "Set", "path": "SourcePath", "text": ["x\\other.matxml"] })).unwrap();
    world.run("material/file/rename", json!({ "view": 0, "file": body, "name": "three" }));
    assert_eq!(matbin_of(&world, body).source_path, "x\\other.matxml");
    // The copy comes right after its original
    let order = world.read(|_, bank| {
        let (binder, index, _) = bank.find(body).unwrap();
        binder.files()[index + 1].id
    });
    assert_eq!(order, matbin(&world, "one"));
}

#[test]
fn an_import_gets_a_free_name() {
    let world = project("er");
    let body = matbin(&world, "c1000_Body");
    let path = world.folder.join("import");
    let export = json!({ "file": body, "path": path.display().to_string() });
    let exported = world.get("material/file/export", export);
    assert_eq!(exported, json!({ "path": format!("{}.json", path.display()), "materials": 1 }));
    let glow = matbin(&world, "Glow");
    let import = |path: &str| world.call("material/file/import", json!({ "view": 0, "near": glow, "path": path }));
    let new = import(exported["path"].as_str().unwrap()).unwrap()["reveal"]["objects"][0].as_u64().unwrap() as u32;
    assert_eq!(key(&world, new), r"N:\GR\data\INTERROOT_win64\material\matbin\c1000_Body_2.matbin");
    assert!(matbin_of(&world, new).source_path.ends_with("\\c1000_Body_2.matxml"));
    assert_eq!(world.read(|project, _| selected(project)), Some(new));
    let mut same = matbin_of(&world, new);
    let original = matbin_of(&world, body);
    (same.source_path, same.key) = (original.source_path.clone(), original.key);
    assert!(Material::Matbin(same).is_same(&Material::Matbin(original)));

    // Without a name, and with one that no file can have
    let text = std::fs::read_to_string(exported["path"].as_str().unwrap()).unwrap();
    let with_name = |name: &str| {
        let path = world.folder.join("named.json");
        std::fs::write(&path, text.replace("\"Name\": \"c1000_Body\"", &format!("\"Name\": \"{name}\""))).unwrap();
        import(path.to_str().unwrap())
    };
    let new = with_name(" ").unwrap()["reveal"]["objects"][0].as_u64().unwrap() as u32;
    assert!(key(&world, new).ends_with("\\Imported.matbin"));
    assert_eq!(code(with_name("a?")), ErrorCode::Invalid);
    assert_eq!(code(import("/nowhere/at all.json")), ErrorCode::Io);
    assert_eq!(
        code(world.call("material/file/export", json!({ "file": body, "path": "relative" }))),
        ErrorCode::Invalid
    );
}

#[test]
fn views_have_their_own_selection_and_history() {
    let world = project("er");
    let state = |view: u32| world.get("material/view/state", json!({ "view": view }));
    assert_eq!(state(0)["source"], "MTD");
    assert_eq!(state(0)["sources"], json!(["MTD", "MATBIN"]));
    assert_eq!(state(0)["file"], Json::Null);
    assert_eq!(world.get("material/view/open", json!(null)), json!(1));
    world.events();

    let (body, glow) = (matbin(&world, "c1000_Body"), matbin(&world, "Glow"));
    let old = project_file(&world, "Glow", MaterialSource::Mtd);
    world.get("material/view/select-file", json!({ "view": 1, "file": glow }));
    let shown = state(1);
    assert_eq!((&shown["shortName"], &shown["source"]), (&json!("Glow"), &json!("MATBIN")));
    assert_eq!((&shown["binderName"], &shown["file"]), (&json!("allmaterial"), &json!(glow)));
    let changed: Vec<_> = world
        .events()
        .into_iter()
        .filter_map(|event| match event {
            Event::ViewChanged(change) => Some((change.view, change.change)),
            _ => None,
        })
        .collect();
    assert_eq!(changed, [(1, ViewChange::Active), (1, ViewChange::Selection)]);

    // Each kind keeps its own selection
    world.get("material/view/select-file", json!({ "view": 1, "file": old }));
    world.get("material/view/select-source", json!({ "view": 1, "source": "MATBIN" }));
    assert_eq!(state(1)["file"], json!(glow));
    world.get("material/view/select-source", json!({ "view": 1, "source": "MTD" }));
    assert_eq!(state(1)["file"], json!(old));
    // A click on a binder clears it, also on the same one
    world.get("material/view/select-binder", json!({ "view": 1, "binder": state(1)["binder"] }));
    assert_eq!(state(1)["file"], Json::Null);

    // An undo is for the edits of its view
    world.get("material/view/select-file", json!({ "view": 0, "file": body }));
    world.get("material/view/select-file", json!({ "view": 1, "file": body }));
    world.run("material/entry/set-texture", json!({ "view": 0, "file": body, "index": 0, "texture": "first" }));
    world.run("material/file/delete", json!({ "view": 1, "file": body }));
    assert_eq!((&state(0)["file"], &state(1)["file"]), (&Json::Null, &Json::Null), "nobody can show it");
    assert!(world.get("edit/undo", json!({ "editor": "material", "view": 1 })).is_object());
    assert_eq!(state(1)["file"], Json::Null, "as in C#");
    assert!(matbin_of(&world, body).samplers[0].path.contains("first"));
    world.undo();
    assert!(!matbin_of(&world, body).samplers[0].path.contains("first"));

    let views = world.get("material/views", json!(null));
    assert_eq!(views.as_array().unwrap().iter().map(|view| &view["active"]).collect::<Vec<_>>(), [false, true]);
    world.get("material/view/close", json!({ "view": 1 }));
    assert_eq!(world.get("material/views", json!(null))[0]["active"], json!(true));
    assert_eq!(code(world.call("material/view/close", json!({ "view": 0 }))), ErrorCode::Refused);
    assert_eq!(code(world.call("material/view/state", json!({ "view": 1 }))), ErrorCode::NotFound);
    assert_eq!(code(world.call("material/view/select-file", json!({ "view": 1, "file": body }))), ErrorCode::NotFound);
    let unreadable = matbin(&world, "broken");
    assert!(world.call("material/view/select-file", json!({ "view": 0, "file": unreadable })).is_err());
}

#[test]
fn links_show_the_material_that_a_model_gets() {
    let world = project("er");
    let editor = ed_material::bank::MaterialEditor;
    let go = |command: &[&str]| world.edit(|project| editor.navigate(project, command));
    let shown = || world.read(|project, _| selected(project));
    go(&["select", "N:", "x", "GLOW.mtd"]).unwrap();
    // Of the last binder, and before the MTD of that name
    let glow = shown().unwrap();
    assert!(world.read(|_, bank| bank.find(glow).unwrap().0.name == "allmaterial_dlc01"));
    go(&["select", r"N:\x\nothing.mtd"]).unwrap();
    assert_eq!(shown(), Some(glow));
    assert_eq!(go(&["other"]).unwrap_err().code, ErrorCode::Unsupported);

    // What the renderer gets is of the same file
    let definition = world.read(|_, bank| bank.definition("Glow").unwrap());
    let of_file = matbin_of(&world, glow);
    assert_eq!(definition.shader_name, short_name(&of_file.shader_path));
    assert_eq!(definition.samplers.len(), of_file.samplers.len());
    world.set(glow, json!({ "kind": "Set", "path": "ShaderPath", "text": ["x\\Edited.spx"] })).unwrap();
    let edited = |name: &str| world.read(|_, bank| bank.definition(name).map(|definition| definition.shader_name));
    assert_eq!(edited("Glow").as_deref(), Some("Edited"));
    assert_eq!(edited("glow").as_deref(), Some("Edited"));
    assert_eq!(edited("nothing"), None);
    let first = matbin(&world, "Glow");
    assert_ne!(first, glow);
    world.set(first, json!({ "kind": "Set", "path": "ShaderPath", "text": ["x\\First.spx"] })).unwrap();
    world.run("material/file/rename", json!({ "view": 0, "file": first, "name": "GLOW" }));
    assert_eq!(edited("GLOW").as_deref(), Some("First"), "the one with exactly this name comes first");
    assert_eq!(edited("glow").as_deref(), Some("Edited"));

    let eye = matbin(&world, "c1000_eye");
    let reveal_in = |view: u32| {
        world.edit(|project| {
            reveal(project, view, &[u32::MAX, eye]);
            Ok(())
        })
    };
    reveal_in(0).unwrap();
    assert_eq!(shown(), Some(eye));
    // The view can be gone
    reveal_in(9).unwrap();
}

fn rows(world: &World, source: &str, file: u32, open: &[&str]) -> Vec<Json> {
    let target = json!({ "source": source, "objects": [file], "view": 0 });
    let rows = world.get("props/rows", json!({ "target": target, "open": open }));
    rows["rows"].as_array().unwrap().clone()
}

fn row<'a>(rows: &'a [Json], path: &str) -> &'a Json {
    rows.iter().find(|row| row["path"] == path).unwrap_or_else(|| panic!("no {path}"))
}

fn decoration<'a>(row: &'a Json, name: &str) -> Option<&'a Json> {
    let decorations = row["decorations"].as_array()?;
    decorations.iter().find(|decoration| decoration["name"] == name).map(|decoration| &decoration["data"])
}

/// A MATBIN with everything that has a widget of its own.
fn with_params(world: &World, params: &[(&str, matbin::ParamValue)]) -> u32 {
    let file = matbin(world, "c1000_Body");
    let mut material = matbin_of(world, file);
    material.params = params.iter().map(|(name, value)| matbin_param(name, value.clone())).collect();
    let change = Change::Content(Box::new(Material::Matbin(material)));
    let action = EditMaterials::of("content", file, vec![change]).unwrap();
    world.edit(|project| project.execute(history(0), Box::new(action))).unwrap();
    file
}

#[test]
fn properties_have_the_rows_of_csharp() {
    use matbin::ParamValue::*;
    let world = project("er");
    let file = with_params(
        &world,
        &[
            ("g_BlendMode", Int(2)),
            ("M__snp_0_color_3", Float5([1.0, 0.5, 0.0, 1.0, 9.0])),
            ("g_DiffuseMapColor", Float3([1.0, 0.5, 0.0])),
            ("plain", Float2([0.5, 200.0])),
            ("flag", Bool(true)),
            ("g_BlendMode", Int(77)),
            ("M__snp_color_3", Float3([1.0, 0.5, 0.0])),
        ],
    );
    let all = rows(&world, PARAMETERS, file, &[]);
    let paths: Vec<_> = all.iter().take(8).map(|row| row["path"].as_str().unwrap()).collect();
    assert_eq!(
        paths,
        [
            "ShaderPath",
            "SourcePath",
            "Key",
            "Params",
            "Params[0]",
            "Params[0].Name",
            "Params[0].Value",
            "Params[0].Key"
        ]
    );
    let widget = |path: &str| row(&all, path)["widget"].clone();
    assert_eq!(widget("Params")["kind"], "List");
    let blend = widget("Params[0].Value");
    assert_eq!(
        (&blend["kind"], &blend["options"]["Inline"][2]),
        (&json!("Enum"), &json!({ "value": "2", "label": "2: Blend" })),
        "{blend}"
    );
    assert_eq!(widget("Params[5].Value")["kind"], "Number", "a number that isn't one of the modes");
    assert_eq!(widget("Params[1].Value"), json!({ "kind": "Color", "alpha": true, "max": 1.0 }));
    assert_eq!(row(&all, "Params[1].Value")["cells"][0]["text"], json!(["1", "0.5", "0", "1"]));
    assert_eq!(row(&all, "Params[1].Value[4]")["cells"][0]["text"], json!(["9"]));
    assert_eq!(widget("Params[2].Value"), json!({ "kind": "Color", "alpha": false, "max": 1.0 }));
    assert_eq!(widget("Params[3].Value"), json!({ "kind": "Vector", "labels": ["X", "Y"], "step": 2.0 }));
    assert_eq!(widget("Params[4].Value")["kind"], "Bool");
    assert_eq!(widget("Params[6].Value")["kind"], "Vector", "a colour has a number in the name");
    assert_eq!(row(&all, "Key")["readOnly"], json!(true));

    let entry = row(&all, "Params[1]");
    assert_eq!(entry["label"], "Params: 1 · M__snp_0_color_3");
    let mark = json!({ "list": "Params", "index": 1, "name": "M__snp_0_color_3", "vanilla": "Added" });
    assert_eq!(decoration(entry, "material-entry"), Some(&mark));
    assert_eq!(decoration(row(&all, "Params[0]"), "material-uses").unwrap()["text"], "Blend mode");
    assert_eq!(decoration(row(&all, "Params[4]"), "material-uses"), None);

    // Closed groups, which start open
    let closed = rows(&world, PARAMETERS, file, &["Params"]);
    assert_eq!(closed.len(), 4);
    let closed = rows(&world, PARAMETERS, file, &["Params[1]"]);
    assert!(closed.iter().all(|row| !row["path"].as_str().unwrap().starts_with("Params[1].")));

    let textures = rows(&world, TEXTURES, file, &[]);
    assert_eq!(textures[0]["path"], "Samplers");
    let sampler = &matbin_of(&world, file).samplers[0];
    assert_eq!(
        decoration(row(&textures, "Samplers[0].Path"), "material-texture"),
        Some(&json!(short_name(&sampler.path)))
    );
    assert_eq!(row(&textures, "Samplers[0].Path")["cells"][0]["differs"], json!(false));

    let old = project_file(&world, "c1000_Body", MaterialSource::Mtd);
    let textures = rows(&world, TEXTURES, old, &[]);
    assert!(row(&textures, "Textures[0].UnkFloats")["widget"]["kind"] == "List");
    world.settings(|all| all.material_editor.MaterialEditor_Properties_Display_Type_Column = true);
    let all = rows(&world, PARAMETERS, file, &[]);
    assert_eq!(decoration(row(&all, "Params[1].Value"), "material-type"), Some(&json!("Single[]")));
}

#[test]
fn a_stale_key_can_be_fixed_from_its_row() {
    let world = project("er");
    let file = matbin(&world, "c1000_Body");
    let change = Change::Set("Params[0].Key".parse().unwrap(), FieldValue::Key(5));
    let action = EditMaterials::of("key", file, vec![change]).unwrap();
    world.edit(|project| project.execute(history(0), Box::new(action))).unwrap();
    let stale = |world: &World| {
        decoration(row(&rows(world, PARAMETERS, file, &[]), "Params[0].Key"), "material-fix-key").is_some()
    };
    assert!(stale(&world));
    world.run("material/entry/fix-key", json!({ "view": 0, "file": file, "path": "Params[0].Key" }));
    assert!(!stale(&world));
}

#[test]
fn the_search_of_a_view_filters_its_rows() {
    use matbin::ParamValue::*;
    let world = project("er");
    let params = [("first", Float(1.5)), ("second", Int(987654)), ("third", Float2([987654.0, 2.0]))];
    let file = with_params(&world, &params);
    let search = |text: &str, exact: bool, section: Json| {
        world.get("material/view/search", json!({ "view": 0, "section": section, "text": text, "exact": exact }));
        let entries: Vec<_> = rows(&world, PARAMETERS, file, &[])
            .iter()
            .filter(|row| row["depth"] == 1)
            .map(|row| row["path"].as_str().unwrap().to_owned())
            .collect();
        entries
    };
    assert_eq!(search("SEC", false, json!("Parameters")), ["Params[1]"]);
    assert_eq!(search("sec", true, json!("Parameters")), [""; 0]);
    assert_eq!(search("second", true, json!(null)), ["Params[1]"]);
    assert_eq!(search("val:987654", false, json!("Parameters")), ["Params[1]", "Params[2]"]);
    assert_eq!(search("Params", false, json!("Parameters")).len(), 3, "the list itself");
    assert_eq!(search("sec", false, json!("Textures")).len(), 3);
    assert_eq!(search("  ", false, json!("Parameters")).len(), 3);
}

/// A drag shows values before it makes a step of them.
#[test]
fn a_drag_is_one_step() {
    let world = project("er");
    let file = with_params(&world, &[("a", matbin::ParamValue::Float2([0.5, 2.0]))]);
    let target = json!({ "source": PARAMETERS, "objects": [file] });
    let history = json!({ "editor": "material", "view": 0 });
    let args = |steps: f64| {
        let edit = json!({ "kind": "Step", "path": "Params[0].Value", "part": 1, "steps": steps });
        json!({ "target": target, "history": history, "edit": edit })
    };
    let value = || matbin_of(&world, file).params[0].value.clone();
    world.run("props/live", args(10.0));
    world.run("props/live", args(20.0));
    assert_eq!(value(), matbin::ParamValue::Float2([0.5, 2.4]));
    world.run("props/edit", args(5.0));
    assert_eq!(value(), matbin::ParamValue::Float2([0.5, 2.1]));
    world.undo();
    assert_eq!(value(), matbin::ParamValue::Float2([0.5, 2.0]));
}

/// Edits a param in a view, with a text or as another edit.
fn edit_param(world: &World, view: u32, file: u32, edit: Json) {
    let target = json!({ "source": PARAMETERS, "objects": [file], "view": view });
    let history = json!({ "editor": "material", "view": view });
    world.run("props/edit", json!({ "target": target, "history": history, "edit": edit }));
}

fn set_param(world: &World, view: u32, file: u32, index: usize, value: &str) {
    let path = format!("Params[{index}].Value");
    edit_param(world, view, file, json!({ "kind": "Set", "path": path, "text": [value] }));
}

fn undo_in(world: &World, view: u32) -> Result<Json> {
    world.call("edit/undo", json!({ "editor": "material", "view": view }))
}

/// The params as `name=value`.
fn values(world: &World, file: u32) -> String {
    let params = matbin_of(world, file).params;
    let text = |param: &matbin::Param| format!("{}={}", param.name, Value::from(&param.value).text());
    params.iter().map(text).collect::<Vec<_>>().join(" ")
}

/// Each view undoes its own steps, whatever others did to the same material. In C# a step holds the param itself.
#[test]
fn a_step_finds_its_entry_after_steps_of_another_view() {
    let world = project("er");
    let int = matbin::ParamValue::Int;
    let file = with_params(&world, &[("a", int(1)), ("b", int(2)), ("c", int(3)), ("d", int(4))]);
    assert_eq!(world.get("material/view/open", json!(null)), json!(1));
    let remove = |view, index: usize| {
        edit_param(&world, view, file, json!({ "kind": "Remove", "path": "Params", "index": index }));
    };
    let begin = values(&world, file);

    set_param(&world, 0, file, 2, "30");
    remove(1, 0);
    assert_eq!(values(&world, file), "b=2 c=30 d=4");
    undo_in(&world, 0).unwrap();
    assert_eq!(values(&world, file), "b=2 c=3 d=4");
    world.redo();
    assert_eq!(values(&world, file), "b=2 c=30 d=4");
    undo_in(&world, 1).unwrap();
    assert_eq!(values(&world, file), "a=1 b=2 c=30 d=4");
    undo_in(&world, 0).unwrap();
    assert_eq!(values(&world, file), begin);

    // One that was removed in this view, and then others in the other view
    remove(0, 3);
    remove(1, 0);
    remove(1, 0);
    undo_in(&world, 0).unwrap();
    assert_eq!(values(&world, file), "c=3 d=4");
    world.redo();
    assert_eq!(values(&world, file), "c=3");
    undo_in(&world, 0).unwrap();
    undo_in(&world, 1).unwrap();
    undo_in(&world, 1).unwrap();
    assert_eq!(values(&world, file), begin);

    // One that was added goes, and not what is in its place now
    let entry = world.get("material/entry/json", json!({ "file": file, "list": "Params", "index": 0 }));
    let paste = |view: u32, index: usize, over: bool| {
        let args = json!({ "view": view, "file": file, "list": "Params", "index": index, "over": over, "text": entry });
        world.run("material/entry/paste", args);
    };
    paste(0, 2, false);
    remove(1, 1);
    assert_eq!(values(&world, file), "a=1 a=1 c=3 d=4");
    undo_in(&world, 0).unwrap();
    undo_in(&world, 1).unwrap();
    assert_eq!(values(&world, file), begin);

    // What the other view removed or replaced is changed where it waits to come back
    let material = world.get("material/file/json", json!({ "file": file }));
    let others: [&dyn Fn(); 3] = [&|| remove(1, 1), &|| paste(1, 1, true), &|| {
        world.run("material/file/paste", json!({ "view": 1, "file": file, "text": material }));
    }];
    for other in others {
        set_param(&world, 0, file, 1, "20");
        other();
        let before = values(&world, file);
        undo_in(&world, 0).unwrap();
        assert_eq!(values(&world, file), before);
        undo_in(&world, 1).unwrap();
        assert_eq!(values(&world, file), begin);
        world.redo();
        assert_eq!(values(&world, file), "a=1 b=20 c=3 d=4");
        undo_in(&world, 0).unwrap();
    }

    // One that was added can only go when it is there
    paste(0, 2, false);
    remove(1, 2);
    assert_eq!(code(undo_in(&world, 0)), ErrorCode::NotFound);
    assert_eq!(values(&world, file), begin);
    undo_in(&world, 1).unwrap();
    undo_in(&world, 0).unwrap();
    assert_eq!(values(&world, file), begin);

    // A step of a view can always be taken back when what it changed was added by another one, and went with that
    paste(0, 0, false);
    set_param(&world, 1, file, 0, "10");
    undo_in(&world, 0).unwrap();
    set_param(&world, 0, file, 0, "5");
    undo_in(&world, 1).unwrap();
    undo_in(&world, 0).unwrap();
    assert_eq!(values(&world, file), begin);
}

#[test]
fn a_deleted_file_comes_back_after_others_were_deleted() {
    let world = project("er");
    world.get("material/view/open", json!(null));
    let files = world.read(|_, bank| {
        let binder = bank.binders().iter().find(|binder| binder.name == "allmaterial").unwrap();
        binder.files().iter().filter(|file| file.material().is_some()).map(|file| file.id).collect::<Vec<_>>()
    });
    let delete = |view: u32, file: u32| world.run("material/file/delete", json!({ "view": view, "file": file }));
    let (last, others) = files.split_last().unwrap();
    delete(0, *last);
    others.iter().for_each(|file| delete(1, *file));
    undo_in(&world, 0).unwrap();
    world.material(*last);
    others.iter().for_each(|_| drop(undo_in(&world, 1).unwrap()));
    files.iter().for_each(|file| drop(world.material(*file)));
}

/// The view that gets the number of a closed one starts without its steps.
#[test]
fn the_steps_of_a_closed_view_are_gone() {
    let world = project("er");
    let file = matbin(&world, "Glow");
    world.get("material/view/open", json!(null));
    world.run("material/file/rename", json!({ "view": 1, "file": file, "name": "other" }));
    world.get("material/view/close", json!({ "view": 1 }));
    assert_eq!(world.get("material/view/open", json!(null)), json!(1));
    assert!(undo_in(&world, 1).unwrap().is_null());
    assert_eq!(key(&world, file).rsplit('\\').next(), Some("other.matbin"));
    assert_eq!(world.unsaved().len(), 1);
}

/// The fifth number of a colour is how bright it is, and has a row of its own.
#[test]
fn the_intensity_of_a_colour_is_not_negative() {
    let world = project("er");
    let file = matbin(&world, "c1000_Body");
    let value = |numbers: [f32; 5]| Value::Floats(numbers.into());
    let color = matbin_param("M__snp_0_color_3", matbin::ParamValue::Float5([1.0, 0.5, 0.0, 1.0, 0.5]));
    // As if the game's material had it
    world
        .edit(|project| {
            let change = Change::Insert(EntryList::Params, 0, Entry::MatbinParam(color));
            project.execute(history(0), Box::new(EditMaterials::of("add", file, vec![change]).unwrap())).map(drop)
        })
        .unwrap();
    let step = |path: &str, steps: f64| {
        world.set(file, json!({ "kind": "Step", "path": path, "part": 0, "steps": steps })).unwrap();
        world.material(file).entry(EntryList::Params, 0).unwrap().value().unwrap()
    };
    assert_eq!(step("Params[0].Value[4]", 20.0), value([1.0, 0.5, 0.0, 1.0, 0.6]));
    assert_eq!(step("Params[0].Value[4]", -1000.0), value([1.0, 0.5, 0.0, 1.0, 0.0]));
    assert_eq!(step("Params[0].Value", -200.0), value([-1.0, 0.5, 0.0, 1.0, 0.0]), "the colour itself can be");
}

#[test]
fn a_search_for_a_value_looks_into_the_numbers_of_a_texture() {
    let world = project("er");
    let file = project_file(&world, "c1000_Body", MaterialSource::Mtd);
    let change = Change::InsertFloat(0, 0, 4321.5);
    let action = EditMaterials::of("float", file, vec![change]).unwrap();
    world.edit(|project| project.execute(history(0), Box::new(action))).unwrap();
    let search = |text: &str| {
        world.get("material/view/search", json!({ "view": 0, "section": "Textures", "text": text, "exact": false }));
        let rows = rows(&world, TEXTURES, file, &[]);
        rows.iter().filter(|row| row["depth"] == 1).map(|row| row["path"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(search("val:4321.5"), ["Textures[0]"]);
    assert_eq!(search("4321.5"), [""; 0]);
}

/// A path that ends with a dot has no extension.
#[test]
fn a_texture_gets_an_extension_when_its_path_has_none() {
    let world = project("er");
    let body = matbin(&world, "c1000_Body");
    for (old, new) in [(r"N:\tex\a.", r"N:\tex\b.tif"), ("a", "b.tif"), (r"N:\x.y\a.dds", r"N:\x.y\b.dds")] {
        world.set(body, json!({ "kind": "Set", "path": "Samplers[0].Path", "text": [old] })).unwrap();
        world.run("material/entry/set-texture", json!({ "view": 0, "file": body, "index": 0, "texture": "b" }));
        assert_eq!(matbin_of(&world, body).samplers[0].path, new);
    }
    // The entry is as in the game, though the material isn't
    let revert = json!({ "view": 0, "file": body, "list": "Params", "index": 0 });
    assert!(world.get("material/entry/revert", revert).is_null());
}
