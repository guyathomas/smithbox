//! `tests/fixtures/ac_assembly` is made by `parity-app/Generators/ParamAcAssembly.cs`: designs as C# reads them, and a small
//! project of Armored Core VI with the edits that the C# tool makes in it and the binder it saves.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_param::ac_assembly::design::{Design, DesignError, Slot, AC_NAME, DATA_NAME, ROOM};
use ed_param::ac_assembly::Designs;
use ed_param::bank::{unload, ParamBanks, ParamEditor};
use ed_param::edit_core::{FieldEdit, ParamField, SetFields};
use sb_containers::{BinderFile, Bnd4, DcxType};
use sb_contract::*;
use sb_edit::Edit;
use sb_params::Value;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use serde_json::{json, Value as Json};

const HISTORY: HistoryId = HistoryId { editor: "param", view: 0 };
const BINDER: &str = "param/asmparam/asmparam.designbnd.dcx";

fn fixture<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    serde_json::from_slice(&fs::read(folder().join(name)).unwrap()).unwrap()
}

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ac_assembly")
}

fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

fn read(design: &[u8]) -> std::result::Result<Design, DesignError> {
    Design::read(design, &mut { ROOM })
}

/// In base 64 it would be longer, and as numbers nobody could read a failure.
fn content(design: &Design) -> String {
    let plain = design.plain().unwrap();
    plain.escape_ascii().to_string()
}

#[test]
fn bindings() {
    assert_bindings("ed-param/ac_assembly", ed_param::ac_assembly::register);
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct File {
    name: String,
    file: String,
    error: Option<String>,
    assemble_version: i32,
    slots: Vec<i32>,
    parts: Vec<i32>,
    ac_name: Option<String>,
    data_name: Option<String>,
    colors: Vec<String>,
    is_same: bool,
    plain: String,
}

fn hex(colors: &[[u8; 4]]) -> String {
    colors.iter().flatten().map(|byte| format!("{byte:02X}")).collect()
}

#[test]
fn designs_as_csharp_reads_and_writes_them() {
    let shared = Shared::default();
    sb_settings::load_from(&shared, &std::env::temp_dir().join("param-ac-assembly-none"));
    let words = shared.get::<Localization>();
    for file in fixture::<Vec<File>>("designs.json") {
        let (name, data) = (&file.name, from_base64(&file.file));
        let design = match (read(&data), &file.error) {
            (Ok(design), None) => design,
            (Err(error), Some(message)) => {
                let is_dotnets = matches!(name.as_str(), "damaged" | "more than it holds");
                let expected = if is_dotnets { words.get("PARAM_AcAssembly_Damaged_Compression") } else { message };
                assert_eq!(error.text(&words), expected, "{name}");
                continue;
            }
            (found, expected) => panic!("{name}: {found:?}, but C# {expected:?}"),
        };
        assert_eq!(design.assemble_version(), file.assemble_version, "{name}");
        let slots = design.slots();
        assert_eq!(slots, file.slots, "{name}");
        let parts = Slot::KNOWN.iter().map(|slot| slots.get(slot.index).map_or(-1, |stored| slot.id(*stored)));
        assert_eq!(parts.collect::<Vec<_>>(), file.parts, "{name}");
        assert_eq!(design.text(AC_NAME), file.ac_name, "{name}");
        assert_eq!(design.text(DATA_NAME), file.data_name, "{name}");
        let colors: Vec<_> = design.colors().iter().map(|record| hex(record)).collect();
        assert_eq!(colors, file.colors, "{name}");

        if name == "16 letters" {
            // C# cuts the name
            assert!(!file.is_same);
            assert_eq!(design.to_bytes().unwrap(), data);
            continue;
        }
        assert_eq!(design.plain().unwrap(), from_base64(&file.plain), "{name}");
        let written = design.to_bytes().unwrap();
        assert_eq!(read(&written).as_ref(), Ok(&design), "{name}");
        // The compression is another one, but the sizes and what is before them are the same
        match design.is_compressed() {
            true => assert_eq!(written[..8], data[..8], "{name}"),
            false => assert_eq!(written, data, "{name}"),
        }
    }
}

/// Whatever is damaged gives an error or a design that stays the same, and nothing large is made for it.
#[test]
fn damaged_designs() {
    for file in fixture::<Vec<File>>("designs.json").iter().take(4) {
        let data = from_base64(&file.file);
        for end in 0..data.len() {
            let _ = read(&data[..end]);
        }
        for at in 0..data.len().min(600) {
            for byte in [0, 0xFF] {
                let mut data = data.clone();
                data[at] = byte;
                if let Ok(design) = read(&data) {
                    assert_eq!(read(&design.to_bytes().unwrap()), Ok(design), "{} at {at}", file.name);
                }
            }
        }
    }
}

/// A project in a folder of its own.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    /// The project of the fixtures.
    fn new() -> Self {
        let of_game =
            |path: &str| (format!("game/{path}"), fs::read(folder().join("project/game").join(path)).unwrap());
        Self::of(ProjectType::AC6, [of_game("regulation.bin"), of_game(BINDER)].into())
    }

    fn of(game: ProjectType, files: BTreeMap<String, Vec<u8>>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-ac-assembly-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("project")).unwrap();
        for (path, data) in files {
            fs::create_dir_all(folder.join(&path).parent().unwrap()).unwrap();
            fs::write(folder.join(&path), data).unwrap();
        }
        let mut registry = Registry::default();
        sb_contract::register(&mut registry);
        sb_edit::register(&mut registry);
        sb_core::register(&mut registry);
        ed_param::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_guid: "test".to_owned(),
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_param_editor: true,
            ..Descriptor::default()
        };
        let fill = |project: &mut Project| {
            let settings = project.shared.get::<Settings>();
            let (model, _) = ProjectModel::open(&descriptor, &settings, &english(), |_| Ok(()))?;
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        Self { host, id, folder }
    }

    /// With the params and the designs loaded, and a row of `CharaInitParam` shown.
    fn showing(row: i32) -> Self {
        let world = Self::new();
        world.load_params();
        world.task("load").unwrap();
        world.show(row);
        world
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn load_params(&self) {
        ParamEditor.load(&self.cx()).unwrap();
    }

    fn call(&self, name: &str, args: Json) -> Result<Json> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        Ok(serde_json::from_str(&answer.into_json()?).unwrap())
    }

    fn tool(&self, name: &str, args: Json) -> Result<Json> {
        self.call(&format!("param/ac-assembly/{name}"), args)
    }

    fn task(&self, name: &str) -> Result<Json> {
        let task = serde_json::from_value(self.tool(name, Json::Null)?).unwrap();
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?).unwrap())
    }

    fn read<R>(&self, read: impl FnOnce(&Project) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project))).unwrap()
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    /// The id in the project of a row of `CharaInitParam`.
    fn row(&self, id: i32) -> u32 {
        self.read(|project| {
            let doc = project.parts.get::<ParamBanks>().unwrap().primary.get("CharaInitParam").unwrap();
            doc.row_uid(doc.rows_with_id(id).next().unwrap())
        })
    }

    fn link(&self, id: i32) -> Value {
        let row = self.row(id);
        self.read(|project| {
            let (doc, index) = project.parts.get::<ParamBanks>().unwrap().find(row).unwrap();
            doc.param().value(index, doc.param().column("assemDataID").unwrap()).unwrap()
        })
    }

    /// Gives a row of `CharaInitParam` another part.
    fn equip(&self, row: i32, field: &str, id: i32) {
        let row = self.row(row);
        self.edit(|project| {
            let field = ParamField::of(project.parts.get::<ParamBanks>()?.find(row).unwrap().0.param(), field).unwrap();
            let action = SetFields::new(project, vec![FieldEdit { row, field, value: Value::I32(id) }])?.unwrap();
            project.execute(HISTORY, Box::new(action))
        });
    }

    fn show(&self, row: i32) {
        self.show_param("CharaInitParam");
        let rows = [self.row(row)];
        let args = json!({ "view": 0, "rows": rows, "mode": "Replace", "active": rows[0] });
        self.call("param/view/select-rows", args).unwrap();
    }

    fn show_param(&self, name: &str) {
        let param = self.read(|project| project.parts.get::<ParamBanks>().unwrap().primary.get(name).unwrap().id);
        self.call("param/view/select-param", json!({ "view": 0, "param": param })).unwrap();
    }

    fn panel(&self) -> Json {
        self.panel_with(Json::Null, 1200)
    }

    fn panel_with(&self, typed: Json, template: i32) -> Json {
        self.tool("panel", json!({ "view": 0, "typed": typed, "template": template })).unwrap()
    }

    /// How a design is listed.
    fn label(&self, id: i32) -> String {
        self.read(|project| project.parts.get::<Designs>().unwrap().label(id))
    }

    fn history(&self, what: &str) {
        self.call(&format!("edit/{what}"), json!(HISTORY)).unwrap();
    }

    fn steps(&self) -> Vec<String> {
        self.read(|project| project.steps(HISTORY).undo.into_iter().map(|step| step.name).collect())
    }

    fn unsaved(&self) -> Vec<String> {
        self.read(|project| ParamEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    /// The content of all designs as text, and what the rows are linked to.
    fn state(&self) -> (BTreeMap<i32, String>, Vec<i32>) {
        self.read(|project| {
            let words = project.shared.get::<Localization>();
            let designs = project.parts.get::<Designs>().unwrap();
            let design = |id| Some((id, content(&designs.get(id, &words).ok()?.design)));
            let doc = project.parts.get::<ParamBanks>().unwrap().primary.get("CharaInitParam").unwrap();
            let column = doc.param().column("assemDataID").unwrap();
            let link = |index| doc.param().value(index, column).unwrap().to_i32().unwrap();
            (designs.ids().filter_map(design).collect(), (0..doc.rows().len()).map(link).collect())
        })
    }

    fn design(&self, id: i32) -> String {
        self.state().0[&id].clone()
    }

    fn file(&self, path: &str) -> Option<Vec<u8>> {
        fs::read(self.folder.join(path)).ok()
    }

    /// The entries of the project's binder.
    fn saved(&self) -> Vec<BinderFile> {
        entries(&self.file(&format!("project/{BINDER}")).expect("the binder is saved"))
    }

    fn rename(&self, design: i32, text: &str) -> Result<Json> {
        self.tool("rename", json!({ "design": design, "name": "AcName", "text": text }))
    }

    /// The cells of the rows, and whether a row is the chosen one.
    fn list(&self, source: &str, args: Json) -> Vec<(String, bool)> {
        let args = json!({ "source": format!("param/ac-assembly/{source}"), "args": args });
        let list = self.call("list/open", args).unwrap()["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 100 })).unwrap();
        let text = |row: &Json| {
            row["cells"].as_array().unwrap().iter().map(|cell| cell.as_str().unwrap()).collect::<Vec<_>>().join(" ")
        };
        window["rows"].as_array().unwrap().iter().map(|row| (text(row), row["active"] == true)).collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn entries(data: &[u8]) -> Vec<BinderFile> {
    sb_containers::read_file::<Bnd4>(data).unwrap().0.files
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Edits {
    designs: Vec<InBinder>,
    suggested: BTreeMap<i32, i32>,
    steps: Vec<Step>,
    saved: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct InBinder {
    id: i32,
    name: String,
    label: String,
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    command: String,
    arguments: Json,
    design: i32,
    is_step: bool,
    file: String,
}

/// Everything the C# tool does, step by step, and the binder it saves.
#[test]
fn edits_and_the_saved_binder_as_in_csharp() {
    let csharp: Edits = fixture("edits.json");
    let world = World::showing(1200);
    world.read(|project| {
        let designs = project.parts.get::<Designs>().unwrap();
        let words = project.shared.get::<Localization>();
        assert_eq!(
            designs.ids().collect::<Vec<_>>(),
            csharp.designs.iter().map(|design| design.id).collect::<Vec<_>>()
        );
        for design in &csharp.designs {
            assert_eq!(designs.name(design.id), design.name);
            assert_eq!(designs.label(design.id), design.label);
            let error = designs.get(design.id, &words).err().map(|error| error.message);
            let expected = design.error.as_ref();
            assert_eq!(error, expected.map(|error| format!("Couldn't read {}: {error}", design.name)));
        }
        for (row, id) in &csharp.suggested {
            assert_eq!(designs.free_id(*row), *id, "row {row}");
        }
    });

    let mut states = vec![world.state()];
    let mut expected = BTreeMap::new();
    for step in &csharp.steps {
        let mut args = step.arguments.clone();
        if let Some(row) = args.get("row").and_then(Json::as_i64) {
            args["row"] = json!(world.row(row as i32));
        }
        let steps = world.steps().len();
        let what = format!("{} {}", step.command, step.arguments);
        world.tool(&step.command, args).unwrap();
        let file = content(&read(&from_base64(&step.file)).unwrap());
        assert_eq!(world.design(step.design), file, "{what}");
        assert_eq!(world.steps().len() - steps, usize::from(step.is_step), "{what}");
        expected.insert(step.design, file);
        if step.is_step {
            states.push(world.state());
        }
    }
    assert_eq!(world.link(1100), Value::I32(1100));
    assert_eq!(world.link(1500), Value::I32(20_000_000));

    // Back to the beginning and forward again
    for state in states.iter().rev().skip(1) {
        world.history("undo");
        assert_eq!(world.state(), *state);
    }
    assert_eq!(world.unsaved(), Vec::<String>::new());
    for state in states.iter().skip(1) {
        world.history("redo");
        assert_eq!(world.state(), *state);
    }

    let before = entries(&world.file(&format!("game/{BINDER}")).unwrap());
    assert_eq!(world.task("save").unwrap()["saved"], json!(["asmparam.designbnd.dcx"]));
    let saved = world.saved();
    let line =
        |entry: &BinderFile| format!("{} {} {} True", entry.id, entry.flags.bits(), entry.name.as_deref().unwrap());
    assert_eq!(saved.iter().map(line).collect::<Vec<_>>(), csharp.saved);
    let (_, compression) =
        sb_containers::read_file::<Bnd4>(&world.file(&format!("project/{BINDER}")).unwrap()).unwrap();
    assert_eq!(compression, DcxType::DcxDflt11000_44_9_15);
    for entry in &saved {
        let name = entry.name.as_deref().unwrap().rsplit('\\').next().unwrap();
        let id = name.strip_suffix(".design").and_then(|id| id.parse::<i32>().ok());
        match id.and_then(|id| expected.get(&id)).filter(|_| !name.starts_with('0')) {
            Some(file) => assert_eq!(content(&read(&entry.bytes).unwrap()), *file, "{name}"),
            None => {
                let old = before.iter().find(|old| old.name == entry.name).unwrap();
                assert_eq!(entry.bytes, old.bytes, "{name} was changed by nobody");
            }
        }
    }
    // And loaded again
    world.edit(unload);
    world.load_params();
    world.task("load").unwrap();
    assert_eq!(world.state().0, states.last().unwrap().0);
}

#[test]
fn the_panel_of_a_row_with_a_design() {
    let world = World::showing(1200);
    let panel = world.panel();
    assert_eq!((&panel["isLoaded"], &panel["isUnsaved"]), (&json!(true), &json!(false)));
    assert_eq!(world.tool("available", Json::Null).unwrap(), true);
    assert_eq!(panel["row"], json!({ "row": world.row(1200), "id": 1200, "name": "Raven", "assemDataId": 1200 }));
    assert_eq!((&panel["create"], &panel["error"]), (&Json::Null, &Json::Null));
    let design = &panel["design"];
    assert_eq!((&design["file"], &design["isCompressed"]), (&json!("1200.design"), &json!(true)));
    assert_eq!((&design["assembleVersion"], &design["acName"]), (&json!(3), &json!("LOADER 4")));
    assert_eq!(design["dataName"], "Rookie");
    let text = |part: &Json| {
        let row = if part["row"].is_null() { "none".into() } else { part["row"]["name"].to_string() };
        format!("{} {} {} {} {row}", part["slot"], part["name"], part["param"], part["id"]).replace('"', "")
    };
    let parts: Vec<_> = design["parts"].as_array().unwrap().iter().map(text).collect();
    let expected = [
        "9 R-Arm Unit EquipParamWeapon 10000 Rifle",
        "8 L-Arm Unit EquipParamWeapon 20000 Blade",
        "11 R-Back Unit EquipParamWeapon 30000 Launcher",
        // The row is there, but has no name
        "10 L-Back Unit EquipParamWeapon 40000 ",
        "0 Head EquipParamProtector 1000 Head",
        "1 Core EquipParamProtector 2000 Core",
        // A value of another kind is shown as it is stored
        "2 Arms EquipParamProtector 1610612743 none",
        "3 Legs EquipParamProtector -1 none",
        "4 Booster EquipParamBooster 100 Booster",
        "6 FCS EquipParamFcs 300 FCS",
        "5 Generator EquipParamGenerator 999 none",
        "15 Expansion EquipParamWeapon 0 none",
    ];
    assert_eq!(parts, expected);
    let others: Vec<_> = design["others"].as_array().unwrap().iter().map(|slot| slot["slot"].clone()).collect();
    assert_eq!(others, [7, 12, 13, 14, 16, 17]);
    assert_eq!(
        (design["records"].as_array().unwrap().len(), &design["records"][1][6]),
        (14, &json!([64, 65, 66, 255]))
    );

    // An older design: no data name, no slots after 15
    world.show(1000);
    let design = &world.panel()["design"];
    assert_eq!((&design["isCompressed"], &design["dataName"]), (&json!(false), &Json::Null));
    assert_eq!(design["others"].as_array().unwrap().len(), 4);
}

#[test]
fn rows_without_a_design() {
    let world = World::showing(800);
    // It has an ID, which the new design gets
    let typed = |row: i32, id: &str| json!({ "row": world.row(row), "id": id });
    let create = &world.panel_with(typed(800, "5"), 1200)["create"];
    let template = json!({ "id": 1200, "label": "1200: LOADER 4 / Rookie", "error": null });
    let expected = json!({ "isLinked": true, "id": "800", "problem": null, "existing": null, "template": template });
    assert_eq!(*create, expected);

    // The suggested ID
    world.show(1500);
    let create = &world.panel_with(Json::Null, 77)["create"];
    assert_eq!((&create["isLinked"], &create["id"]), (&json!(false), &json!("1501")));
    // Instead of a template that isn't there, the first one
    assert_eq!(create["template"]["label"], "1000: ナイトフォール");
    let unreadable = "Couldn't read 01300.design: ASMC sizes are out of range.";
    assert_eq!(world.panel_with(Json::Null, 1300)["create"]["template"]["error"], unreadable);
    for (id, problem) in [("0", "above 0"), ("-4", "above 0"), ("x", "Int32"), ("99999999999", "Int32"), ("", "Int32")]
    {
        let panel = world.panel_with(typed(1500, id), 1200);
        assert!(panel["create"]["problem"].as_str().unwrap().contains(problem), "{id}: {panel}");
    }
    assert_eq!(world.panel_with(typed(1500, " 1200 "), 1200)["create"]["existing"], "1200: LOADER 4 / Rookie");
    // It was typed for another row
    assert_eq!(world.panel_with(typed(1100, "7"), 1200)["create"]["id"], "1501");

    // Its design can't be read
    world.show(1300);
    let panel = world.panel();
    assert_eq!((&panel["error"], &panel["design"], &panel["create"]), (&json!(unreadable), &Json::Null, &Json::Null));
    // Another param, and a view without a row
    world.show_param("EquipParamWeapon");
    assert_eq!(world.panel()["row"], Json::Null);
}

/// One step for the design and the link to it, and none for a link that is there.
#[test]
fn creating_and_linking() {
    let world = World::showing(1100);
    let before = world.state();
    world.tool("create", json!({ "row": world.row(1100), "template": 1200, "id": "1100" })).unwrap();
    assert_eq!(world.steps(), ["AC Assembly: create design 1100"]);
    assert_eq!(world.unsaved(), ["CharaInitParam", "asmparam.designbnd.dcx"]);
    assert_eq!(world.panel()["design"]["parts"][3]["id"], -1, "a 0 in the row empties the slot");
    let after = world.state();
    world.history("undo");
    assert_eq!((world.state(), world.unsaved()), (before.clone(), vec![]));
    world.history("redo");
    assert_eq!(world.state(), after);
    world.history("undo");

    // The row has the ID already
    world.tool("create", json!({ "row": world.row(800), "template": 1200, "id": "800" })).unwrap();
    assert_eq!(world.unsaved(), ["asmparam.designbnd.dcx"]);
    world.history("undo");
    assert_eq!(world.state(), before);

    let link = |row: i32, id: &str| world.tool("link", json!({ "row": world.row(row), "id": id }));
    link(1100, "1000").unwrap();
    assert_eq!(
        (world.link(1100), world.steps()),
        (Value::I32(1000), vec!["AC Assembly: link row 1100 to design 1000".into()])
    );
    assert_eq!(link(1100, "1000").unwrap(), Json::Null);
    assert_eq!(world.steps().len(), 1);
    assert_eq!(world.unsaved(), ["CharaInitParam"]);
    assert_eq!(link(1100, "5").unwrap_err().code, ErrorCode::NotFound);

    // Instead of a template that isn't there, the first one, as the panel shows it
    world.tool("create", json!({ "row": world.row(1499), "template": 77, "id": "1499" })).unwrap();
    assert_eq!(world.label(1499), "1499: ナイトフォール");
}

#[test]
fn what_is_refused_changes_nothing() {
    let world = World::showing(1200);
    let before = world.state();
    let create = |row: u32, template: i32, id: &str| {
        world.tool("create", json!({ "row": row, "template": template, "id": id })).unwrap_err()
    };
    let row = world.row(1100);
    assert!(create(row, 1200, "1200").message.starts_with("This ID already has a design: 1200: LOADER 4 / Rookie."));
    assert_eq!(create(row, 1200, "0").message, "The design ID must be above 0.");
    assert_eq!(create(row, 1300, "2").message, "Couldn't read 01300.design: ASMC sizes are out of range.");
    assert_eq!(create(0, 1200, "2").code, ErrorCode::NotFound);

    let part =
        |value: &str| world.tool("part", json!({ "design": 1200, "slot": 0, "value": value })).unwrap_err().message;
    assert_eq!(part("268435456"), "Head: a design has no room for the ID 268435456. The greatest is 268435455.");
    assert!(part("1.5").starts_with("Not a valid Int32 value"));
    assert!(part("").starts_with("Not a valid Int32 value"));
    assert_eq!(world.rename(1200, &"名".repeat(65)).unwrap_err().message, "A name can have at most 64 characters.");
    assert_eq!(world.rename(1300, "x").unwrap_err().code, ErrorCode::Refused);
    assert_eq!(world.rename(5, "x").unwrap_err().code, ErrorCode::NotFound);
    assert_eq!((world.state(), world.steps(), world.unsaved()), (before, vec![], vec![]));

    // What isn't there is no error in C# either
    for (command, args) in [
        ("part", json!({ "design": 1200, "slot": 18, "value": "1" })),
        ("color", json!({ "design": 1200, "record": 14, "color": 0, "value": [1, 2, 3, 4], "live": false })),
        ("color", json!({ "design": 1200, "record": 0, "color": 10, "value": [1, 2, 3, 4], "live": false })),
        ("copy-record", json!({ "design": 1200, "record": 14 })),
        ("copy-record", json!({ "design": 1500, "record": 0 })),
        // The value of another kind, as it is shown
        ("part", json!({ "design": 1200, "slot": 2, "value": "1610612743" })),
    ] {
        assert_eq!(world.tool(command, args.clone()).unwrap(), Json::Null, "{command} {args}");
    }
    world.rename(1200, &"名".repeat(64)).unwrap();
    assert_eq!(world.steps().len(), 1);
}

/// The row can have parts for slots that a design doesn't have.
#[test]
fn filling_a_design_with_fewer_slots() {
    let world = World::showing(1100);
    world.equip(1100, "equip_Helm", 0x1000_0000);
    let fill = |design: i32| world.tool("fill", json!({ "design": design, "row": world.row(1100) }));
    let too_great = "Head: a design has no room for the ID 268435456. The greatest is 268435455.";
    assert_eq!(fill(1200).unwrap_err().message, too_great);
    // It has no slots at all
    assert_eq!(fill(1500).unwrap(), Json::Null);
    world.tool("create", json!({ "row": world.row(1100), "template": 1500, "id": "1100" })).unwrap();
}

/// What is shown while a colour is picked is one step in the end, or none.
#[test]
fn picking_a_colour() {
    let world = World::showing(1200);
    let before = world.state();
    let color = |red: u8, live: bool| {
        let args = json!({ "design": 1200, "record": 2, "color": 1, "value": [red, 0, 0, 255], "live": live });
        world.tool("color", args).unwrap();
    };
    let shown = || world.panel()["design"]["records"][2][1][0].clone();
    color(10, true);
    color(20, true);
    assert_eq!((shown(), world.steps(), world.unsaved()), (json!(20), vec![], vec![]));
    color(30, false);
    assert_eq!(world.steps(), ["AC Assembly: change coloring of design 1200"]);
    world.history("undo");
    assert_eq!(world.state(), before);

    color(40, true);
    world.call("live/cancel", json!(HISTORY)).unwrap();
    assert_eq!((world.state(), world.steps()), (before, vec![]));
}

#[test]
fn the_lists_to_pick_from() {
    let world = World::showing(1200);
    let designs = |search: &str| world.list("designs", json!({ "search": search, "current": 1200 }));
    let all = [("1000 ナイトフォール", false), ("1200 LOADER 4 / Rookie", true), ("1300 ", false), ("1500 ", false)];
    let all = all.into_iter().chain([("9990004 Only a data name", false)]).map(|(text, on)| (text.to_owned(), on));
    assert_eq!(designs(""), all.collect::<Vec<_>>());
    assert_eq!(designs("0: loader").len(), 1);
    assert_eq!(designs("nothing"), []);

    let texts = |slot: usize, search: &str| -> Vec<_> {
        let rows = world.list("parts", json!({ "slot": slot, "search": search }));
        rows.into_iter().map(|(text, _)| text).collect()
    };
    let weapons = [
        "10000 Rifle",
        "20000 Blade",
        "30000 Launcher",
        "40000 ",
        "50000 Assault Armor",
        "299100 Loader (R)",
        "299300 Loader (L)",
    ];
    assert_eq!(texts(9, ""), weapons);
    assert_eq!(texts(9, "LOADER"), weapons[5..]);
    assert_eq!(texts(4, ""), ["100 Booster"]);
    let row = world.panel()["design"]["parts"][1]["row"]["row"].clone();
    assert_eq!(world.list("parts", json!({ "slot": 8, "current": row }))[1], ("20000 Blade".to_owned(), true));
    let unknown = json!({ "source": "param/ac-assembly/parts", "args": { "slot": 7 } });
    assert!(world.call("list/open", unknown).is_err());
}

/// Only its own file, with a backup of the one before.
#[test]
fn saving_only_the_designs() {
    let world = World::showing(1100);
    assert_eq!(world.task("save").unwrap()["saved"], json!([]));
    world.tool("create", json!({ "row": world.row(1100), "template": 1200, "id": "1100" })).unwrap();
    assert_eq!(world.task("save").unwrap()["saved"], json!(["asmparam.designbnd.dcx"]));
    assert_eq!(world.unsaved(), ["CharaInitParam"]);
    assert!(world.file("project/regulation.bin").is_none());
    assert_eq!(world.panel()["isUnsaved"], false);
    let first = world.file(&format!("project/{BINDER}")).unwrap();

    world.rename(1200, "Second").unwrap();
    world.task("save").unwrap();
    assert_eq!(world.file(&format!("project/{BINDER}.prev")), Some(first));

    // Back to what the game has: also its bytes, and its numbers
    for _ in 0..2 {
        world.history("undo");
    }
    assert_eq!(world.unsaved(), ["asmparam.designbnd.dcx"]);
    world.task("save").unwrap();
    assert_eq!(world.saved(), entries(&world.file(&format!("game/{BINDER}")).unwrap()));
    world.history("redo");
    world.task("save").unwrap();
    assert_eq!(world.saved().len(), 9);
}

#[test]
fn a_held_design_save_retries_in_the_editor_and_undo_restores_the_binder() {
    use sb_project::vfs::{ProjectFiles, WriteCheck};

    let world = World::showing(800);
    // This row already points to 800. Only the design binder is dirty.
    world.tool("create", json!({ "row": world.row(800), "template": 1200, "id": "800" })).unwrap();
    world.rename(1200, "Changed").unwrap();
    let original = entries(&world.file(&format!("game/{BINDER}")).unwrap());
    let files = world.read(|p| p.parts.get::<ProjectFiles>().unwrap().clone());
    files.before_checked_write(|_, check| {
        assert!(matches!(check, WriteCheck::Edit));
        Err(AppError::new(ErrorCode::Held, "Review the design binder"))
    });
    let report = ParamEditor.save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(report.failed[0].error.code, ErrorCode::Held);
    assert!(world.file(&format!("project/{BINDER}")).is_none());
    assert_eq!(world.unsaved(), ["asmparam.designbnd.dcx"]);

    files.before_write(|_| Ok(()));
    assert_eq!(world.task("save").unwrap()["saved"], json!(["asmparam.designbnd.dcx"]));
    assert_eq!(world.saved().len(), original.len() + 1);
    assert!(world.unsaved().is_empty());
    world.history("undo");
    world.history("undo");
    assert_eq!(world.unsaved(), ["asmparam.designbnd.dcx"]);
    assert_eq!(ParamEditor.save(&world.cx(), SaveScope::All).unwrap().saved, ["asmparam.designbnd.dcx"]);
    assert_eq!(world.saved(), original);
}

/// As the C# does it; also when no param is unsaved.
#[test]
fn saving_with_the_params() {
    let world = World::showing(1100);
    let save = || ParamEditor.save(&world.cx(), SaveScope::All).unwrap();
    assert_eq!(save(), SaveReport::default());
    world.rename(1200, "New").unwrap();
    assert_eq!(save().saved, ["asmparam.designbnd.dcx"]);
    assert_eq!(world.unsaved(), Vec::<String>::new());
    world.tool("create", json!({ "row": world.row(1100), "template": 1200, "id": "1100" })).unwrap();
    assert_eq!(save().saved, ["asmparam.designbnd.dcx", "regulation.bin"]);
    assert_eq!(world.unsaved(), Vec::<String>::new());
    assert_eq!(world.saved().len(), 9);

    // After a panic nobody knows what was changed, and everything is written
    world.edit(|project| {
        ParamEditor.mark_unsaved(project);
        Ok(())
    });
    assert!(world.unsaved().contains(&"asmparam.designbnd.dcx".to_owned()));
    let before = world.saved();
    assert_eq!(save().failed.len(), 0);
    assert_eq!((world.saved(), world.unsaved()), (before, vec![]));
}

/// What another program did to other designs meanwhile stays. One that is gone from the binder isn't put back.
#[test]
fn a_binder_that_changed_since() {
    let world = World::showing(1200);
    world.rename(1200, "Mine").unwrap();
    let path = world.folder.join("project").join(BINDER);
    let mut binder = sb_containers::read_file::<Bnd4>(&world.file(&format!("game/{BINDER}")).unwrap()).unwrap().0;
    let put = |binder: &Bnd4| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, sb_containers::write_file(binder, DcxType::DcxDflt10000_44_9).unwrap()).unwrap();
    };
    binder.files[2].bytes = b"another".to_vec();
    put(&binder);
    world.task("save").unwrap();
    let saved = world.saved();
    assert_eq!(saved[2].bytes, b"another");
    assert_eq!(read(&saved[3].bytes).unwrap().text(AC_NAME).unwrap(), "Mine");

    world.rename(1200, "Mine again").unwrap();
    binder.files.remove(3);
    put(&binder);
    let report = world.task("save").unwrap();
    assert!(report["failed"][0]["error"]["message"].as_str().unwrap().starts_with("1200.design isn't in the file"));
    assert_eq!((world.saved(), world.unsaved()), (binder.files, vec!["asmparam.designbnd.dcx".to_owned()]));
}

/// They are closed with the params, with what is unsaved in them, and read again for the tool.
#[test]
fn reloading_and_closing() {
    let world = World::showing(1200);
    let before = world.state();
    world.rename(1200, "Lost").unwrap();
    world.load_params();
    assert_eq!((world.unsaved(), world.steps()), (vec![], vec![]));
    let panel = world.panel();
    assert_eq!((&panel["isLoaded"], &panel["row"]), (&json!(false), &Json::Null));
    assert_eq!(world.rename(1200, "x").unwrap_err().code, ErrorCode::NotLoaded);
    world.task("load").unwrap();
    world.show(1200);
    assert_eq!((world.panel()["design"]["acName"].clone(), world.state()), (json!("LOADER 4"), before));

    // A second time does nothing
    world.rename(1200, "Kept").unwrap();
    world.task("load").unwrap();
    assert_eq!(world.panel()["design"]["acName"], "Kept");

    world.edit(unload);
    assert_eq!(world.unsaved(), Vec::<String>::new());
    assert!(world.read(|project| project.parts.get::<Designs>().is_err()));
    // While the tool was reading, the editor was closed
    world.task("load").unwrap();
    assert!(world.read(|project| project.parts.get::<Designs>().is_err()));
}

#[test]
fn a_binder_that_cannot_be_read() {
    let files = |binder: Option<&[u8]>| {
        let regulation = fs::read(folder().join("project/game/regulation.bin")).unwrap();
        let mut files = BTreeMap::from([("game/regulation.bin".to_owned(), regulation)]);
        files.extend(binder.map(|data| (format!("game/{BINDER}"), data.to_vec())));
        files
    };
    let world = World::of(ProjectType::AC6, files(None));
    world.load_params();
    let missing = "Couldn't find /param/asmparam/asmparam.designbnd.dcx in the project or the game data.";
    assert_eq!(world.task("load").unwrap_err().message, missing);
    // It can be tried again
    fs::create_dir_all(world.folder.join("project/param/asmparam")).unwrap();
    fs::copy(folder().join("project/game").join(BINDER), world.folder.join("project").join(BINDER)).unwrap();
    world.task("load").unwrap();
    assert_eq!(world.state().0.len(), 4);

    let whole = fs::read(folder().join("project/game").join(BINDER)).unwrap();
    for damaged in [&b""[..], b"BND4", &whole[..whole.len() / 2], &whole[..100]] {
        let world = World::of(ProjectType::AC6, files(Some(damaged)));
        world.load_params();
        let error = world.task("load").unwrap_err().message;
        assert!(error.starts_with("Couldn't read asmparam.designbnd: "), "{error}");
        assert_eq!(world.panel()["isLoaded"], false);
    }
}

/// A design in the container that has this many zeros in it. Compressed there is little left of them.
fn design_of_zeros(size: usize) -> Vec<u8> {
    let mut plain = b"---- begin ----".to_vec();
    plain.resize(32, 0);
    plain.extend(b"Zeros\0\0\0\0\0\0\0\0\0\0\0");
    plain.extend((size as u32).to_le_bytes());
    plain.resize(plain.len() + 12 + size, 0);
    plain.extend(b"----  end  ----\0");
    let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    zlib.write_all(&plain).unwrap();
    let compressed = zlib.finish().unwrap();
    let mut file = b"ASMC\x22\x12\x29\0".to_vec();
    file.extend((compressed.len() as u32).to_le_bytes());
    file.extend((plain.len() as u32).to_le_bytes());
    file.extend(compressed);
    file
}

/// Each of them would be small enough.
#[test]
fn designs_that_would_fill_the_memory_together() {
    let mut binder =
        sb_containers::read_file::<Bnd4>(&fs::read(folder().join("project/game").join(BINDER)).unwrap()).unwrap().0;
    let large = design_of_zeros(40 << 20);
    for id in [1, 2] {
        let entry = BinderFile::new(binder.files[0].flags, id, Some(format!("{id}.design")), large.clone());
        binder.files.insert(0, entry);
    }
    let data = sb_containers::write_file(&binder, DcxType::DcxDflt10000_44_9).unwrap();
    let regulation = fs::read(folder().join("project/game/regulation.bin")).unwrap();
    let files = [("game/regulation.bin".to_owned(), regulation), (format!("game/{BINDER}"), data)];
    let world = World::of(ProjectType::AC6, files.into());
    world.load_params();
    world.task("load").unwrap();
    // The second one isn't read, but all others are
    let readable: Vec<_> = world.read(|project| {
        let (designs, words) = (project.parts.get::<Designs>().unwrap(), project.shared.get::<Localization>());
        designs.ids().filter(|id| designs.get(*id, &words).is_ok()).collect()
    });
    assert_eq!(readable, [2, 1000, 1200, 1500, 9_990_004]);
    let error = world.rename(1, "x").unwrap_err().message;
    assert_eq!(error, "Couldn't read 1.design: ASMC sizes are out of range.");
}

#[test]
fn other_games_have_no_designs() {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/param_fields_project/game");
    let params = "param/gameparam/gameparam.parambnd.dcx";
    let files = [(format!("game/{params}"), fs::read(game.join(params)).unwrap())];
    let world = World::of(ProjectType::SDT, files.into());
    world.load_params();
    assert_eq!(world.tool("available", Json::Null).unwrap(), false);
    assert_eq!(world.task("load").unwrap_err().message, "Only Armored Core VI has design files.");
}
