//! `tests/fixtures/metadata_ui` is made by `parity-app/Generators/CoreMetadataUi.cs`: aliases and enums, and what the C#
//! pages make of them.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Duration;
use std::{env, fs, thread};

use ed_param::assets::{EnumOption, LanguageText, ParamAssets, ParamEnum};
use ed_project::metadata_ui::{self, Entry, EntryField, EntryList, Metadata, Reorder, SetEntry, Splice};
use ed_project::project_ui;
use sb_contract::list::{ListSelection, SelectMode};
use sb_contract::{
    assert_bindings, Action, Call, DocId, ErrorCode, Host, Project, ProjectId, Registry, Result, Shared,
};
use sb_core::app_host::testing::start_in;
use sb_core::app_host::{self, log};
use sb_edit::testing::{assert_undo, Reports};
use sb_project::project_model::{AliasEntry, AliasType, ProjectModel};
use sb_settings::{Assets, Settings};
use serde::Deserialize;
use serde_json::{json, Value};

#[test]
fn bindings() {
    assert_bindings("ed-project/metadata_ui", metadata_ui::register);
}

fn fixture(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/metadata_ui").join(name)).unwrap()
}

/// The program with an open project, which has the aliases of the files in its folder only.
struct Program {
    root: PathBuf,
    host: Arc<Host>,
    id: ProjectId,
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

const ALIASES: &str = "mod/.smithbox/Assets/Aliases";
const ENUMS: &str = "mod/.smithbox/Assets/PARAM/ER/Param Enums";

/// A name as JSON would have it.
fn alias(id: &str, name: &str) -> Value {
    json!({ "ID": id, "Name": name, "Description": "", "Tags": [] })
}

fn option(key: &str, name: &str) -> Value {
    json!({ "Key": key, "Names": [{ "Language": "English", "Text": name }] })
}

fn start(files: &[(&str, Value)]) -> Program {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = env::temp_dir().join(format!("ed-metadata-{}-{}", std::process::id(), NEXT.fetch_add(1, SeqCst)));
    for folder in ["app", "mod", "game"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    log::init();
    let mut registry = Registry::default();
    sb_contract::register(&mut registry);
    sb_edit::register(&mut registry);
    registry.module("sb-core/app_host", app_host::register);
    registry.module("ed-project/project_ui", project_ui::register);
    registry.module("ed-project/metadata_ui", metadata_ui::register);
    // As an editor would that names what it shows
    registry.module("test/editor", |r| {
        r.task("test/save-alias", |cx, (id, name): (String, String)| {
            metadata_ui::save_alias(&cx, AliasType::Characters, &id, &name, &["new"])
        });
    });
    let host = Host::new(Shared::default(), registry);
    start_in(&host, &root.join("app")).unwrap();
    host.shared.update(|settings: &mut Settings| settings.project.Project_Alias_Editor_Use_Base_Source = false);

    let mut program = Program { root, host, id: ProjectId(0) };
    for (name, value) in files {
        program.write(name, serde_json::to_string_pretty(value).unwrap().as_bytes());
    }
    let path = |name: &str| program.root.join(name).display().to_string();
    let new = json!({
        "game": 8, "name": "Mod", "projectPath": path("mod"), "dataPath": path("game"), "folderTag": "", "editorsOff": [],
    });
    let guid = program.app_task("project/create", new).unwrap();
    program.id = serde_json::from_value(program.app_task("project/open", json!({ "guid": guid })).unwrap()).unwrap();
    program
}

impl Program {
    fn write(&self, name: &str, bytes: &[u8]) {
        let file = self.root.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }

    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.root.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn json(&self, name: &str) -> Value {
        serde_json::from_slice(&self.read(name)).unwrap()
    }

    fn settings(&self, change: impl Fn(&mut Settings)) {
        self.host.shared.update(change);
    }

    fn send(&self, name: &str, project: Option<ProjectId>, args: Value) -> Result<Value> {
        let answer = self.host.call(Call { name: name.to_owned(), project, args })?;
        Ok(serde_json::from_str(&answer.into_json()?)?)
    }

    fn call(&self, name: &str, args: Value) -> Value {
        self.try_call(name, args).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    fn try_call(&self, name: &str, args: Value) -> Result<Value> {
        self.send(name, Some(self.id), args)
    }

    fn wait(&self, task: Value) -> Result<Value> {
        let task = serde_json::from_value(task)?;
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?)?)
    }

    fn app_task(&self, name: &str, args: Value) -> Result<Value> {
        self.wait(self.send(name, None, args)?)
    }

    fn task(&self, name: &str, args: Value) -> Result<Value> {
        self.wait(self.try_call(name, args)?)
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> R) -> R {
        self.host.edit_project(self.id, |project| Ok(edit(project))).unwrap()
    }

    /// Gives the project these enums, as the Param Editor does when it loads.
    fn enums(&self, enums: &[Value]) {
        let enums = enums.iter().map(|new| ParamEnum::deserialize(new).unwrap()).map(|new| (new.key.clone(), new));
        let assets = ParamAssets { enums: enums.collect(), ..ParamAssets::default() };
        self.edit(|project| project.parts.insert(assets));
    }

    fn page(&self, page: &str) -> Value {
        self.call("project/metadata", json!(page))
    }

    /// The names, counts and unsaved marks of the lists of a page.
    fn lists(&self, page: &str) -> Vec<(u32, Vec<String>)> {
        self.rows("project/entry-lists", json!({ "page": page, "filter": "" }))
    }

    fn rows(&self, source: &str, args: Value) -> Vec<(u32, Vec<String>)> {
        let list = self.call("list/open", json!({ "source": source, "args": args }));
        let window = self.call("list/window", json!({ "list": list["list"], "first": 0, "count": 1000 }));
        self.call("list/close", json!({ "list": list["list"] }));
        let row = |row: &Value| {
            let cells = row["cells"].as_array().unwrap().iter().map(|cell| cell.as_str().unwrap().to_owned());
            (u32::deserialize(&row["id"]).unwrap(), cells.collect())
        };
        window["rows"].as_array().unwrap().iter().map(row).collect()
    }

    /// Shows a list and gives its document.
    fn show(&self, page: &str, name: &str) -> DocId {
        self.page(page);
        let (doc, _) = self.lists(page).into_iter().find(|(_, cells)| cells[0] == name).expect("there is such a list");
        self.edit(|project| Metadata::show(project, DocId(doc))).unwrap();
        DocId(doc)
    }

    fn entries(&self, list: DocId, filter: &str) -> Vec<Vec<String>> {
        let rows = self.rows("project/entries", json!({ "list": list, "filter": filter }));
        rows.into_iter().map(|(_, cells)| cells).collect()
    }

    fn ids(&self, list: DocId) -> Vec<u32> {
        self.edit(|project| {
            Metadata::of(project).unwrap().list(list).unwrap().items.iter().map(|item| item.id).collect()
        })
    }

    /// Selects the entries at these places.
    fn select(&self, list: DocId, places: &[usize]) {
        let ids = self.ids(list);
        let ids: Vec<_> = places.iter().map(|at| ids[*at]).collect();
        let selection = ListSelection { active: ids.last().copied(), ids, mode: SelectMode::Replace };
        self.edit(|project| Metadata::select(project, list, &selection)).unwrap();
    }

    /// The places of the selected entries.
    fn selected(&self, list: DocId) -> Vec<usize> {
        self.edit(|project| {
            let list = Metadata::of(project).unwrap().list(list).unwrap();
            let selected = list.items.iter().enumerate().filter(|(_, item)| list.is_selected(item.id));
            selected.map(|(at, _)| at).collect()
        })
    }

    fn save(&self, view: u32) -> Value {
        self.task("files/save", json!({ "editor": "project", "scope": { "kind": "Current", "view": view } })).unwrap()
    }

    fn unsaved(&self) -> Vec<String> {
        let files = self.call("files/unsaved", Value::Null);
        files["files"].as_array().unwrap().iter().map(|file| file["name"].as_str().unwrap().to_owned()).collect()
    }
}

fn first_cells(entries: &[Vec<String>]) -> Vec<&str> {
    entries.iter().map(|cells| cells[0].as_str()).collect()
}

fn characters() -> Value {
    json!([
        alias("c0000", "Player"),
        { "ID": "c1000", "Name": "Demon", "Description": "Big", "Tags": ["boss", "fire"] },
        alias("c2030", "Rennala"),
        alias("c4000", ""),
    ])
}

fn with_characters() -> (Program, DocId) {
    let program = start(&[(&format!("{ALIASES}/Characters.json"), characters())]);
    let list = program.show("Aliases", "Characters");
    (program, list)
}

fn with_enum() -> (Program, DocId) {
    let program = start(&[]);
    program.enums(&[
        json!({ "Key": "COLOR", "Names": [{ "Language": "English", "Text": "Colours" }], "Options": [
            option("0", "Red"),
            { "Key": "1", "Names": [{ "Language": "Deutsch", "Text": "Grün" }],
              "Descriptions": [{ "Language": "English", "Text": "Of the grass" }] },
            option("10", "Blue"),
            option("2", "White"),
        ] }),
        json!({ "Key": "SIZE", "Names": [], "Options": [option("0", "Small")] }),
    ]);
    let list = program.show("Enums", "Colours");
    (program, list)
}

/// Everything an action may change: the entries here and those the other editors have, and what is selected.
#[derive(Debug, PartialEq)]
struct Snapshot {
    entries: Vec<(u32, Entry)>,
    aliases: Vec<AliasEntry>,
    options: Vec<EnumOption>,
}

fn snapshot(project: &Project, list: DocId) -> Snapshot {
    let list = Metadata::of(project).unwrap().list(list).unwrap();
    let aliases = &project.parts.get::<ProjectModel>().unwrap().aliases;
    let color = project.parts.get::<ParamAssets>().ok().map(|assets| assets.enums["COLOR"].options.clone());
    Snapshot {
        entries: list.items.iter().map(|item| (item.id, (*item.entry).clone())).collect(),
        aliases: aliases.list(AliasType::Characters).to_vec(),
        options: color.unwrap_or_default(),
    }
}

/// Runs the checks on what `make` gives for the list.
fn check<A: Action + 'static>(program: &Program, list: DocId, make: impl FnOnce(&Project, &EntryList) -> A) -> Reports {
    program.edit(|project| {
        let entries = Metadata::of(project).unwrap().list(list).unwrap();
        let (action, history) = (make(project, entries), entries.page().history());
        let reports = assert_undo(project, history, Box::new(action), |project| snapshot(project, list));
        // The entries in both places are the same
        let Snapshot { entries, mut aliases, options } = snapshot(project, list);
        let mut ours: Vec<_> = entries.into_iter().map(|(_, entry)| entry).collect();
        match ours.first() {
            Some(Entry::Option(_)) => assert_eq!(ours, options.into_iter().map(Entry::Option).collect::<Vec<_>>()),
            _ => {
                ours.sort_by_key(|entry| (entry.id().to_owned(), entry.name("").to_owned()));
                aliases.sort_by_key(|entry| (entry.id.clone(), entry.name.clone()));
                assert_eq!(ours, aliases.into_iter().map(Entry::Alias).collect::<Vec<_>>());
            }
        }
        reports
    })
}

#[test]
fn every_action_can_be_undone() {
    for (program, list) in [with_characters(), with_enum()] {
        let ids = program.ids(list);
        let set = |field, text: &'static str| {
            move |project: &Project, list: &EntryList| {
                let new = list.items[1].entry.with(field, text, "English").unwrap();
                SetEntry::new(project, list, list.items[1].id, new).unwrap().unwrap()
            }
        };
        let reports = check(&program, list, set(EntryField::Id, "77"));
        assert_eq!(reports.applied.reveal.unwrap().objects, [ids[1]]);
        check(&program, list, set(EntryField::Name, "Queen"));

        let reports = check(&program, list, |project, list| {
            let entry = list.items[0].entry.with(EntryField::Id, "new", "").unwrap();
            Splice::add(project, list, entry, true)
        });
        assert_eq!(reports.undone.reveal.unwrap().objects, [ids[0]], "the one that takes its place");
        let ids = program.ids(list);

        check(&program, list, |project, list| Splice::duplicate(project, list, &[ids[4], ids[0], ids[1]], "English"));
        assert_eq!(program.selected(list), [1, 3, 7], "each copy is behind its original");
        assert_eq!(program.ids(list)[0], ids[0]);

        let ids = program.ids(list);
        let reports = check(&program, list, |project, list| Splice::delete(project, list, &[ids[7], ids[1], ids[3]]));
        assert_eq!(reports.applied.reveal.unwrap().objects, [ids[6]], "nothing is behind the last one");

        let ids = program.ids(list);
        check(&program, list, |project, list| {
            Reorder::moved(project, list, &[ids[3], ids[0]], ids[1], true).unwrap().unwrap()
        });
        assert_eq!(program.ids(list), [ids[1], ids[0], ids[3], ids[2], ids[4]]);
        check(&program, list, |project, list| Reorder::sorted(project, list).unwrap());
        program.edit(|project| {
            let list = Metadata::of(project).unwrap().list(list).unwrap();
            assert!(Reorder::sorted(project, list).is_none(), "it is sorted already");
        });

        let all = program.ids(list);
        let reports = check(&program, list, |project, list| Splice::delete(project, list, &all));
        assert_eq!(reports.applied.reveal.unwrap().objects, [list.0], "the list itself, as nothing is left in it");
    }
}

#[test]
fn fields_that_only_one_kind_has() {
    let (program, list) = with_characters();
    let set = |field, text: &'static str| {
        move |project: &Project, list: &EntryList| {
            let new = list.items[0].entry.with(field, text, "English").unwrap();
            SetEntry::new(project, list, list.items[0].id, new).unwrap().unwrap()
        }
    };
    check(&program, list, set(EntryField::Tags, " boss,, ice , "));
    assert_eq!(program.entries(list, "")[0][2], "boss, ice", "without the blanks and the empty ones");
    let refused = program.try_call(
        "project/edit-entry",
        json!({ "list": list, "id": program.ids(list)[0], "field": "Description", "text": "x" }),
    );
    assert_eq!(refused.unwrap_err().code, ErrorCode::Invalid);

    let (program, list) = with_enum();
    assert_eq!(program.entries(list, "")[1], ["1", "", "Of the grass", "English"], "its name is in another language");
    check(&program, list, set(EntryField::Description, "Of blood"));
    assert_eq!(program.entries(list, "")[0], ["0", "Red", "Of blood", ""]);
    check(&program, list, set(EntryField::Description, ""));
    program.edit(|project| {
        let assets = project.parts.get::<ParamAssets>().unwrap();
        assert!(assets.enums["COLOR"].options[0].descriptions.is_empty(), "an empty one is none");
    });
}

#[test]
fn commands_edit_what_is_selected() {
    let (program, list) = with_characters();
    let of = |filter: &str| json!({ "list": list, "filter": filter });

    program.select(list, &[1, 2]);
    program.call("project/duplicate-entries", of("rennala"));
    let entries = program.entries(list, "");
    assert_eq!(first_cells(&entries), ["c0000", "c1000", "c2030", "c2030", "c4000"], "only what the filter shows");
    assert_eq!(entries[3][1], "Rennala_1");
    assert_eq!(program.selected(list), [3]);

    // The user may be in the next row already
    program.select(list, &[4]);
    let edit = json!({ "list": list, "id": program.ids(list)[3], "field": "Name", "text": "Queen" });
    let changes = program.call("project/edit-entry", edit.clone());
    assert_eq!(program.selected(list), [4]);
    assert!(changes["docs"].as_array().unwrap().contains(&json!(list)));
    assert_eq!(program.call("project/edit-entry", edit), Value::Null, "the same again is no step");
    program.call("edit/undo", json!({ "editor": "project", "view": 1 }));
    assert_eq!(program.selected(list), [3], "an undo shows what it changed");
    assert_eq!(program.entries(list, "")[3][1], "Rennala_1");

    program.select(list, &[3, 4]);
    let ids = program.ids(list);
    let to = |id: u32, target: u32| json!({ "list": list, "filter": "", "id": id, "target": target, "after": false });
    program.call("project/move-entries", to(ids[4], ids[0]));
    assert_eq!(program.ids(list), [ids[3], ids[4], ids[0], ids[1], ids[2]], "the other selected one goes with it");
    program.call("project/move-entries", to(ids[2], ids[0]));
    assert_eq!(program.ids(list), [ids[3], ids[4], ids[2], ids[0], ids[1]], "one that isn't selected goes alone");
    assert_eq!(program.call("project/move-entries", to(ids[3], ids[4])), Value::Null);

    program.call("project/sort-entries", json!(list));
    assert_eq!(first_cells(&program.entries(list, "")), ["c0000", "c1000", "c2030", "c2030", "c4000"]);
    program.select(list, &[]);
    assert_eq!(program.call("project/delete-entries", of("")), Value::Null, "nothing is selected");

    program.call("project/add-entry", json!(list));
    program.settings(|settings| settings.project.Project_Alias_Editor_Add_Insert_At_Top = true);
    program.call("project/add-entry", json!(list));
    let entries = program.entries(list, "");
    assert_eq!((&*entries[0][0], &*entries[0][1]), ("NEW_ID", "New Alias"));
    assert_eq!((entries.len(), &*entries[6][0]), (7, "NEW_ID"));
    assert_eq!(program.selected(list), [0]);

    let steps = program.call("edit/steps", json!({ "editor": "project", "view": 1 }));
    assert_eq!(steps["undo"][5]["name"], "Duplicate: Characters", "{steps}");
}

#[test]
fn the_lists_of_a_page() {
    let (program, list) = with_characters();
    let lists = program.lists("Aliases");
    assert_eq!(lists.len(), AliasType::ALL.len(), "also those without a file");
    assert_eq!(lists.iter().find(|(doc, _)| *doc == list.0).unwrap().1, ["Characters", "4", ""]);
    assert!(lists.iter().any(|(_, cells)| cells[..] == ["Event Flags", "0", ""]), "{lists:?}");

    program.call("project/add-entry", json!(list));
    let lists = program.lists("Aliases");
    assert_eq!(lists.iter().find(|(doc, _)| *doc == list.0).unwrap().1, ["Characters", "5", "Unsaved"]);
    let page = program.page("Aliases");
    let active = program.ids(list)[4];
    let shown = json!({ "list": list, "name": "Characters", "count": 5, "active": active, "protected": null });
    assert_eq!(page["shown"], shown);
    assert_eq!((&page["isLoaded"], &page["isUnsaved"]), (&json!(true), &json!(true)));
    assert_eq!(program.unsaved(), ["Project Aliases: Characters"]);

    // By id, name and tag, in the syntax of the other search boxes
    let found = |filter: &str| first_cells(&program.entries(list, filter)).iter().map(|id| id.to_string()).collect();
    let _: &dyn Fn(&str) -> Vec<String> = &found;
    assert_eq!(found("C20"), ["c2030"]);
    assert_eq!(found("play"), ["c0000"]);
    assert_eq!(found("fire"), ["c1000"]);
    assert_eq!(found("demon | rennala"), ["c1000", "c2030"]);

    let lists = program.rows("project/entry-lists", json!({ "page": "Aliases", "filter": "map" }));
    assert_eq!(lists.iter().map(|(_, cells)| &*cells[0]).collect::<Vec<_>>(), ["Map Pieces", "Map Names"]);

    // Going to another type and back leaves nothing selected that Delete would be for
    let open = program.call("list/open", json!({ "source": "project/entry-lists", "args": { "page": "Aliases" } }));
    let choose = |doc: u32| {
        let rows = json!({ "kind": "One", "id": doc });
        program.call("list/select", json!({ "list": open["list"], "rows": rows, "mode": "Replace" }));
    };
    program.select(list, &[1]);
    choose(list.0);
    assert_eq!(program.selected(list), [1], "it is the one that is shown");
    choose(lists[0].0);
    program.call("project/delete-entries", json!({ "list": list, "filter": "" }));
    assert_eq!(program.ids(list).len(), 5, "one that was on its way when the other type was chosen");
    choose(list.0);
    assert!(program.selected(list).is_empty());
    // An undo shows what it is for, and selects it
    choose(lists[0].0);
    program.call("edit/undo", json!({ "editor": "project", "view": 1 }));
    program.call("edit/redo", json!({ "editor": "project", "view": 1 }));
    assert_eq!(program.page("Aliases")["shown"]["list"], json!(list));
    assert_eq!(program.selected(list), [4]);
}

#[test]
fn aliases_as_text() {
    let (program, list) = with_characters();
    let text = |table: bool| program.call("project/entries-text", json!({ "list": list, "table": table }));
    assert_eq!(text(false), "c0000;Player\nc1000;Demon\nc2030;Rennala\nc4000;");
    program.settings(|settings| {
        settings.project.Project_Alias_Export_Delimiter = " = ".to_owned();
        settings.project.Project_Alias_Editor_Export_Ignore_Empty = true;
    });
    assert_eq!(text(false), "c0000 = Player\nc1000 = Demon\nc2030 = Rennala");
    assert_eq!(text(true), "| c0000 | Player |\n| c1000 | Demon |\n| c2030 | Rennala |\n| c4000 |  |");
}

#[test]
fn files_are_as_in_the_reference() {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Before {
        aliases: Value,
        enums: Vec<Value>,
    }
    let before: Before = serde_json::from_slice(&fixture("before.json")).unwrap();
    let program = start(&[(&format!("{ALIASES}/Characters.json"), before.aliases)]);
    program.enums(&before.enums);

    program.show("Aliases", "Characters");
    assert_eq!(program.save(1)["saved"], json!([".smithbox/Assets/Aliases/Characters.json"]), "also without an edit");
    assert_eq!(expected(&program.read(&format!("{ALIASES}/Characters.json"))), expected(&fixture("Characters.json")));

    for (name, file) in [("Mine", "MY_ENUM.json"), ("WORDS", "WORDS.json")] {
        let list = program.show("Enums", name);
        program.call("project/sort-entries", json!(list));
        assert_eq!(program.save(2)["saved"], json!([format!(".smithbox/Assets/PARAM/ER/Param Enums/{file}")]));
        assert_eq!(expected(&program.read(&format!("{ENUMS}/{file}"))), expected(&fixture(file)));
    }
    assert!(program.unsaved().is_empty());
    assert_eq!(program.save(2)["saved"], json!([]), "enums that didn't change aren't written");
}

/// C# writes the line breaks of its system.
fn expected(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap().replace("\r\n", "\n")
}

#[test]
fn a_file_keeps_what_isnt_ours() {
    let mut file = characters();
    file[2]["Note"] = json!({ "by": "someone" });
    file[3]["Note"] = json!(1.5);
    let name = format!("{ALIASES}/Characters.json");
    let program = start(&[(&name, file.clone())]);
    let list = program.show("Aliases", "Characters");

    // Another program has edited it since: a name, a new alias, and one with an id that the user adds too
    file[1]["Name"] = json!("Asylum Demon");
    file[2]["Name"] = json!("Renala");
    file.as_array_mut().unwrap().extend([alias("c0500", "Theirs"), json!({ "ID": "NEW_ID", "Name": "?", "Note": 7 })]);
    program.write(&name, file.to_string().as_bytes());
    let ids = program.ids(list);
    let set = |at: usize, field: &str, text: &str| {
        program.call("project/edit-entry", json!({ "list": list, "id": ids[at], "field": field, "text": text }));
    };
    set(1, "Tags", "boss");
    set(2, "Name", "Queen");
    set(2, "Id", "c2031");
    program.select(list, &[3]);
    program.call("project/delete-entries", json!({ "list": list, "filter": "" }));
    program.call("project/add-entry", json!(list));
    program.save(1);
    let mut new = alias("NEW_ID", "New Alias");
    new["Note"] = json!(7);
    let queen = json!({ "ID": "c2031", "Name": "Queen", "Description": "", "Tags": [], "Note": { "by": "someone" } });
    assert_eq!(
        program.json(&name),
        json!([
            alias("c0000", "Player"),
            alias("c0500", "Theirs"),
            { "ID": "c1000", "Name": "Asylum Demon", "Description": "Big", "Tags": ["boss"] },
            queen,
            new,
        ])
    );

    // What comes back with an undo has all it had
    program.call("edit/undo", json!({ "editor": "project", "view": 1 }));
    program.call("edit/undo", json!({ "editor": "project", "view": 1 }));
    assert_eq!(program.unsaved(), ["Project Aliases: Characters"]);
    program.save(1);
    let ids: Vec<_> = program.json(&name).as_array().unwrap().iter().map(|entry| entry["ID"].clone()).collect();
    assert_eq!(ids, ["c0000", "c0500", "c1000", "c2031", "c4000"]);
    assert_eq!(program.json(&name)[4]["Note"], json!(1.5));
}

#[test]
fn an_enum_file_keeps_what_isnt_ours() {
    let (program, list) = with_enum();
    let name = format!("{ENUMS}/COLOR.json");
    program.call("project/delete-entries", json!({ "list": list, "filter": "" }));
    program.select(list, &[2]);
    program.call("project/delete-entries", json!({ "list": list, "filter": "" }));
    program.write(
        &name,
        json!({
            "Source": "a wiki", "Key": "COLOR", "Names": [{ "Language": "English", "Text": "Colors" }],
            "Options": [
                { "Key": "10", "Names": [] },
                { "Key": "0", "Names": [{ "Language": "English", "Text": "Rot" }], "Hex": "#f00" },
                { "Key": "5", "Names": [] },
            ],
        })
        .to_string()
        .as_bytes(),
    );
    assert_eq!(program.save(2)["failed"], json!([]));
    assert_eq!(
        program.json(&name),
        json!({
            "Key": "COLOR", "Names": [{ "Language": "English", "Text": "Colors" }],
            "Options": [
                { "Key": "0", "Names": [{ "Language": "English", "Text": "Rot" }], "Hex": "#f00" },
                { "Key": "1", "Names": [{ "Language": "Deutsch", "Text": "Grün" }],
                  "Descriptions": [{ "Language": "English", "Text": "Of the grass" }] },
                option("2", "White"),
                { "Key": "5", "Names": [] },
            ],
            "Source": "a wiki",
        }),
        "in the user's order"
    );

    // What is no such file is kept beside it
    program.write(&name, br#"{ "Key": "OTHER", "Options": [] }"#);
    program.select(list, &[0]);
    program.call("project/delete-entries", json!({ "list": list, "filter": "" }));
    program.save(2);
    assert_eq!(program.json(&format!("{name}.bak"))["Key"], "OTHER");
    assert_eq!(program.json(&name)["Options"].as_array().unwrap().len(), 2);
}

#[test]
fn a_file_that_cant_be_loaded_isnt_carried_on() {
    // One value of another type, as after an edit by hand
    let (program, colors) = with_enum();
    let name = format!("{ALIASES}/Characters.json");
    let mut wrong = json!([alias("c1000", "Wolf"), alias("c2030", "Bear")]);
    wrong[0]["Tags"] = json!("boss");
    program.write(&name, wrong.to_string().as_bytes());
    program.task("project/reload-aliases", json!({ "discard": true })).unwrap();
    let list = program.show("Aliases", "Characters");
    program.call("project/add-entry", json!(list));
    assert_eq!(program.save(1)["failed"], json!([]));
    assert_eq!(program.json(&name), json!([alias("NEW_ID", "New Alias")]));
    assert_eq!(program.json(&format!("{name}.bak")), wrong);
    program.task("project/reload-aliases", json!({ "discard": false })).unwrap();
    assert_eq!(first_cells(&program.entries(list, "")), ["NEW_ID"]);

    let name = format!("{ENUMS}/COLOR.json");
    let wrong = json!({ "Key": "COLOR", "Names": null, "Options": [{ "Key": 0, "Names": [] }] });
    program.write(&name, wrong.to_string().as_bytes());
    program.call("project/add-entry", json!(colors));
    assert_eq!(program.save(2)["failed"], json!([]));
    assert_eq!(program.json(&format!("{name}.bak")), wrong);
    let keys = |file: Value| Vec::from_iter(file["Options"].as_array().unwrap().iter().map(|one| one["Key"].clone()));
    assert!(keys(program.json(&name)).iter().all(Value::is_string));

    // An older copy may be of a better file. Opening the project keeps it, and so does the first save
    let name = format!("{ALIASES}/Parts.json");
    program.write(&format!("{name}.bak"), b"better");
    program.write(&name, b"{ broken");
    program.task("project/reload-aliases", json!({ "discard": true })).unwrap();
    let parts = program.show("Aliases", "Parts");
    program.call("project/add-entry", json!(parts));
    assert_eq!(program.save(1)["failed"], json!([]));
    assert_eq!(program.read(&format!("{name}.bak")), b"{ broken");
    assert_eq!(program.read(&format!("{name}.bak.prev")), b"better");

    // A null is no such value
    let name = format!("{ENUMS}/COLOR.json");
    program.write(&name, br#"{ "Key": "COLOR", "Names": null, "Options": [null, { "Key": "77", "Names": null }] }"#);
    program.call("project/add-entry", json!(colors));
    program.save(2);
    assert!(keys(program.json(&name)).contains(&json!("77")));
}

#[test]
fn a_file_that_couldnt_be_kept_is_protected() {
    // A folder in the place of the copy: it can't be made
    let program = start(&[]);
    let name = format!("{ALIASES}/Characters.json");
    program.write(&name, b"{ broken");
    fs::create_dir_all(program.root.join(format!("{name}.bak"))).unwrap();
    program.task("project/reload-aliases", json!({ "discard": false })).unwrap();
    let list = program.show("Aliases", "Characters");
    assert!(program.page("Aliases")["shown"]["protected"].is_string());
    assert_eq!(program.try_call("project/add-entry", json!(list)).unwrap_err().code, ErrorCode::Refused);
    let report = program.save(1);
    assert_eq!(report["failed"][0]["error"]["code"], "Refused");
    assert_eq!(program.read(&name), b"{ broken");
}

#[test]
fn aliases_are_read_again() {
    let (program, list) = with_characters();
    let name = format!("{ALIASES}/Characters.json");
    program.select(list, &[0]);
    program.call("project/delete-entries", json!({ "list": list, "filter": "" }));
    program.write(&name, json!([alias("c9000", "Later")]).to_string().as_bytes());

    let refused = program.task("project/reload-aliases", json!({ "discard": false })).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Refused);
    assert_eq!(program.entries(list, "").len(), 3);
    program.task("project/reload-aliases", json!({ "discard": true })).unwrap();
    assert_eq!(program.entries(list, ""), [["c9000", "Later", ""]]);
    assert!(program.unsaved().is_empty());
    assert_eq!(program.call("edit/undo", json!({ "editor": "project", "view": 1 })), Value::Null);
    program.edit(|project| {
        let aliases = &project.parts.get::<ProjectModel>().unwrap().aliases;
        assert_eq!(aliases.name(AliasType::Characters, "c9000"), Some("Later"));
    });

    // The list of the program comes back when the project's own is gone
    program.settings(|settings| settings.project.Project_Alias_Editor_Use_Base_Source = true);
    program.task("project/regenerate-aliases", json!({ "discard": false })).unwrap();
    assert!(!program.root.join(&name).exists());
    let entries = program.entries(list, "");
    assert!(entries.len() > 100 && !first_cells(&entries).contains(&"c9000"));
}

#[test]
fn all_aliases_of_a_type_can_go() {
    let (program, list) = with_characters();
    program.select(list, &[0, 1, 2, 3]);
    program.call("project/delete-entries", json!({ "list": list, "filter": "" }));
    program.task("files/save-all", Value::Null).unwrap();
    assert_eq!(program.read(&format!("{ALIASES}/Characters.json")), b"[]");
    assert!(program.unsaved().is_empty());
}

#[test]
fn other_editors_name_things_and_save_at_once() {
    let (program, list) = with_characters();
    let name = format!("{ALIASES}/Characters.json");
    let save = |id: &str, name: &str| program.task("test/save-alias", json!([id, name])).unwrap();
    let named = |id: &str| {
        program.edit(|project| {
            project.parts.get::<ProjectModel>().unwrap().aliases.name(AliasType::Characters, id).map(str::to_owned)
        })
    };
    assert_eq!(program.edit(|project| metadata_ui::alias_doc(project, AliasType::Characters).unwrap()), list);
    program.select(list, &[2]);

    // A new one, another name in any case, and none
    assert_eq!(save("c9000", " Later ")["saved"], json!([".smithbox/Assets/Aliases/Characters.json"]));
    assert_eq!(named("c9000").as_deref(), Some("Later"));
    let mut later = alias("c9000", "Later");
    later["Tags"] = json!(["new"]);
    assert_eq!(program.json(&name).as_array().unwrap().last(), Some(&later));
    save("C9000", "Now");
    assert_eq!(named("c9000").as_deref(), Some("Now"));
    assert_eq!(program.entries(list, "c9000").len(), 1);
    save("c9000", "");
    assert_eq!((named("c9000"), program.entries(list, "").len()), (None, 4));
    assert_eq!(program.selected(list), [2], "the page stays where the user is");

    // What was edited on the page is saved with it, and it is a step there
    program.call("project/add-entry", json!(list));
    save("c0000", "Me");
    assert!(program.unsaved().is_empty());
    assert_eq!(program.json(&name).as_array().unwrap().len(), 5);
    program.call("edit/undo", json!({ "editor": "project", "view": 1 }));
    assert_eq!(named("c0000").as_deref(), Some("Player"));
    assert_eq!(program.unsaved(), ["Project Aliases: Characters"]);

    // The name is that already, but not in the file
    assert_eq!(save("c0000", "Player")["saved"].as_array().unwrap().len(), 1);
    assert!(program.unsaved().is_empty());

    // Nothing is written for nothing
    program.write(&name, b"[]");
    assert_eq!((&save("c0000", "Player")["saved"], &save("c7777", " ")["saved"]), (&json!([]), &json!([])));
    assert_eq!(program.read(&name), b"[]");
}

#[test]
fn the_alias_that_is_shown_gets_the_name() {
    // An id is found in any case. Of two, the one in lower case is first, wherever it is on the page
    let (program, list) = with_characters();
    let edit = |at: usize, field: &str, text: &str| {
        let id = program.ids(list)[at];
        program.call("project/edit-entry", json!({ "list": list, "id": id, "field": field, "text": text }));
    };
    edit(3, "Id", "C4000");
    edit(3, "Name", "Wolf");
    program.call("project/add-entry", json!(list));
    edit(4, "Id", "c4000");
    program.task("test/save-alias", json!(["C4000", "Owl"])).unwrap();
    assert_eq!(program.entries(list, "c4000"), [["C4000", "Wolf", ""], ["c4000", "Owl", ""]]);
    program.edit(|project| {
        let aliases = &project.parts.get::<ProjectModel>().unwrap().aliases;
        assert_eq!(aliases.name(AliasType::Characters, "C4000"), Some("Owl"));
    });
}

#[test]
fn what_is_saved_while_aliases_are_read_again_stays() {
    let (program, _) = with_characters();
    let is_done = AtomicBool::new(false);
    thread::scope(|scope| {
        let writer = scope.spawn(|| {
            let mut wrong = Vec::new();
            for at in 0..80 {
                let name = format!("Player {at}");
                program.task("test/save-alias", json!(["c0000", name])).unwrap();
                thread::sleep(Duration::from_millis(3));
                let shown = program.edit(|project| {
                    let aliases = &project.parts.get::<ProjectModel>().unwrap().aliases;
                    aliases.name(AliasType::Characters, "c0000").map(str::to_owned)
                });
                wrong.extend((shown.as_ref() != Some(&name)).then_some((name, shown)));
            }
            is_done.store(true, SeqCst);
            wrong
        });
        while !is_done.load(SeqCst) {
            program.task("project/reload-aliases", json!({ "discard": true })).unwrap();
        }
        assert_eq!(writer.join().unwrap(), []);
    });
}

#[test]
fn developers_save_into_the_source() {
    let (program, list) = with_characters();
    program.enums(&[
        json!({ "Key": "COLOR", "Names": [], "Options": [option("0", "Red")] }),
        json!({ "Key": "SIZE", "Names": [], "Options": [option("0", "Small")] }),
    ]);
    let folder = program.root.join("repo").display().to_string();
    let save = |page: &str| program.task("project/save-base", json!({ "page": page, "folder": folder }));
    assert_eq!(save("Aliases").unwrap_err().code, ErrorCode::Invalid, "that is no source of Smithbox");

    let data = "repo/src/Smithbox.Data/Assets";
    let mut file = characters();
    file[1]["Name"] = json!("Old");
    file[1]["Note"] = json!(1);
    program.write(&format!("{data}/Aliases/ER/Characters.json"), file.to_string().as_bytes());
    let size = br#"{"Key":"SIZE","Names":[],"Options":[{"Names":[{"Text":"Small","Language":"English"}],"Key":"0"}]}"#;
    program.write(&format!("{data}/PARAM/ER/Param Enums/SIZE.json"), size);

    // First into the project: the source gets the same edits afterwards
    program.select(list, &[2]);
    program.call("project/delete-entries", json!({ "list": list, "filter": "" }));
    program.save(1);
    let report = save("Aliases").unwrap();
    assert_eq!(report["failed"], json!([]));
    let mut demon = characters()[1].clone();
    demon["Note"] = json!(1);
    let expected = json!([alias("c0000", "Player"), demon, alias("c4000", "")]);
    assert_eq!(program.json(&format!("{data}/Aliases/ER/Characters.json")), expected);

    let color = program.show("Enums", "COLOR");
    program.call("project/add-entry", json!(color));
    assert_eq!(program.unsaved(), ["Project Param Enums: COLOR"]);
    save("Enums").unwrap();
    assert!(program.unsaved().is_empty(), "as in C#");
    let options = &program.json(&format!("{data}/PARAM/ER/Param Enums/COLOR.json"))["Options"];
    assert_eq!(options, &json!([option("0", "Red"), option("NEW_ID", "New Option")]));
    assert_eq!(program.read(&format!("{data}/PARAM/ER/Param Enums/SIZE.json")), size, "nothing in it is different");
    assert!(!program.root.join(ENUMS).exists());
}

#[test]
fn options_deleted_in_the_project_go_from_the_source() {
    // Of the options that come with the program, those that the project's file doesn't have were deleted there before
    const KEY: &str = "ACTION_BUTTON_REGION_TYPE";
    let data = "repo/src/Smithbox.Data/Assets";
    let own = json!({ "Key": KEY, "Names": [], "Options": [option("0", "None")] });
    let program = start(&[(&format!("{ENUMS}/{KEY}.json"), own)]);
    let folder = program.root.join("repo").display().to_string();
    let save = || program.task("project/save-base", json!({ "page": "Enums", "folder": folder })).unwrap();
    program.enums(&[json!({ "Key": KEY, "Names": [], "Options": [option("0", "None")] })]);
    program.page("Enums");
    let name = format!("{data}/PARAM/ER/Param Enums/{KEY}.json");
    let mut source: Value =
        serde_json::from_slice(&fs::read(Assets::path(&format!("PARAM/ER/Param Enums/{KEY}.json"))).unwrap()).unwrap();
    let options = source["Options"].as_array_mut().unwrap();
    assert!(options.len() > 1);
    options.push(option("9999", "Of a colleague"));
    program.write(&name, source.to_string().as_bytes());
    save();
    let options = &program.json(&name)["Options"];
    assert_eq!(options, &json!([option("0", "None"), option("9999", "Of a colleague")]));
}

#[test]
fn enums_follow_the_params() {
    let program = start(&[]);
    assert_eq!(program.page("Enums")["isLoaded"], json!(false), "there are no params yet");
    let color = |name: &str| json!({ "Key": "COLOR", "Names": [], "Options": [option("0", name)] });
    let size = json!({ "Key": "SIZE", "Names": [], "Options": [option("0", "Small")] });
    // On Windows both would be the same file
    program.enums(&[color("Red"), size.clone(), json!({ "Key": "Color", "Names": [], "Options": [] })]);
    let page = program.page("Enums");
    assert_eq!((&page["isLoaded"], page["docs"].as_array().unwrap().len()), (&json!(true), 2));
    let names = |program: &Program| program.lists("Enums").into_iter().map(|(_, cells)| cells[0].clone()).collect();
    let names: &dyn Fn(&Program) -> Vec<String> = &names;
    assert_eq!(names(&program), ["COLOR", "SIZE"]);

    // An edit is kept when they are loaded again. What wasn't edited is taken from them
    let list = program.show("Enums", "COLOR");
    program.call("project/add-entry", json!(list));
    program.enums(&[json!({ "Key": "NEW", "Names": [], "Options": [] }), color("Rouge")]);
    program.page("Enums");
    assert_eq!(names(&program), ["COLOR", "NEW"]);
    assert_eq!(first_cells(&program.entries(list, "")), ["0", "NEW_ID"]);
    program.edit(|project| {
        let assets = project.parts.get::<ParamAssets>().unwrap();
        assert_eq!(assets.enums["COLOR"].options.len(), 2, "the Param Editor has the edit too");
    });
    program.save(2);
    program.enums(&[color("Rouge")]);
    program.page("Enums");
    assert_eq!(program.entries(list, ""), [["0", "Rouge", "", ""]]);
    assert_eq!(program.call("edit/undo", json!({ "editor": "project", "view": 2 })), Value::Null);
}

#[test]
fn a_duplicate_keeps_its_texts() {
    let text = |language: &str, text: &str| LanguageText { language: language.to_owned(), text: text.to_owned() };
    let option = EnumOption {
        key: "1".to_owned(),
        names: vec![text("Deutsch", "Grün")],
        descriptions: vec![text("English", "Of the grass")],
    };
    let Entry::Option(copy) = Entry::Option(option.clone()).copy("English") else { panic!("it is an option") };
    assert_eq!(copy.names, [text("Deutsch", "Grün"), text("English", "_1")]);
    assert_eq!((copy.key, copy.descriptions), (option.key, option.descriptions));
}
