//! `tests/fixtures/data_transfer` is made by `parity-app/Generators/ParamDataTransfer.cs`: a small project of Sekiro,
//! what the C# exports from it, and what its imports make of it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use ed_param::bank::{ParamBanks, ParamEditor};
use ed_param::data_transfer::{adjust, names_from_alias, replace, Adjust, CsvImport, CsvInto};
use ed_param::edit_core::HISTORY;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4, DcxType, Game};
use sb_contract::services::Platform;
use sb_contract::*;
use sb_core::app_host::testing::ScriptedPlatform;
use sb_edit::testing::assert_undo;
use sb_edit::{Compound, Edit};
use sb_io::SoulsFile;
use sb_params::{FormatFlags1, FormatFlags2, Param, ParamDef};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::json::NEWLINE;
use sb_settings::{Assets, Settings};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value as Json};

const RESOURCES: &str = "ResourceItemParam";

#[test]
fn bindings_are_current() {
    assert_bindings("ed-param/data_transfer", ed_param::data_transfer::register);
}

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/data_transfer");
    serde_json::from_slice(&fs::read(folder.join(format!("{name}.json"))).unwrap()).unwrap()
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

/// A project in a folder of its own, with its params loaded.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    platform: Arc<ScriptedPlatform>,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Dump {
    /// `100:name`
    rows: Vec<String>,
    /// Hashes of the bytes.
    data: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct Report {
    message: String,
    notes: Vec<String>,
    files: Vec<Json>,
    changed: usize,
    added: usize,
}

/// Every param as it would be saved, with the ids of its rows.
type Snapshot = Vec<(String, String, Vec<u32>)>;

fn hash(data: &[u8]) -> String {
    let start = 0xcbf2_9ce4_8422_2325_u64;
    let hash = data.iter().fold(start, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

fn snapshot(project: &Project) -> Snapshot {
    let docs = project.parts.get::<ParamBanks>().unwrap().primary.docs();
    docs.map(|doc| (doc.name.clone(), hash(&doc.param().to_bytes().unwrap()), doc.rows().to_vec())).collect()
}

fn dump(param: &Param) -> Dump {
    let rows = param.rows().iter().map(|row| format!("{}:{}", row.id, row.name.as_deref().unwrap_or_default()));
    // The NaN that .NET reads has a sign
    let number = |bytes: &[u8]| if bytes == [0, 0, 0xc0, 0x7f] { vec![0, 0, 0xc0, 0xff] } else { bytes.to_vec() };
    let data = |row| param.row_data(row).unwrap().chunks(4).flat_map(number).collect::<Vec<_>>();
    let data = (0..param.rows().len()).map(|row| hash(&data(row)));
    Dump { rows: rows.collect(), data: data.collect() }
}

impl World {
    fn new(game: ProjectType, files: &BTreeMap<String, Vec<u8>>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-data-transfer-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        fs::create_dir_all(folder.join("out")).unwrap();
        let platform = Arc::new(ScriptedPlatform::default());
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        ed_param::register(&mut registry);
        registry.service::<dyn Platform>(platform.clone());
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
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
        ParamEditor.load(&TaskContext::detached(&host, Some(id))).unwrap();
        Self { host, id, folder, platform }
    }

    fn sekiro() -> Self {
        let files = fixture::<BTreeMap<String, String>>("project");
        Self::new(ProjectType::SDT, &files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect())
    }

    fn call<T: DeserializeOwned>(&self, name: &str, args: Json) -> Result<T> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?.into_json()?;
        Ok(serde_json::from_str(&answer).unwrap())
    }

    fn task<T: DeserializeOwned>(&self, name: &str, args: Json) -> Result<T> {
        let task: TaskId = self.call(name, args)?;
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?).unwrap())
    }

    /// Does something else once the task has read the project, before the task goes on.
    fn task_with<T: DeserializeOwned>(&self, name: &str, args: Json, meanwhile: impl FnOnce()) -> Result<T> {
        let (arrived, arrival) = mpsc::channel();
        let (go_on, waiting) = mpsc::channel::<()>();
        let (waiting, stage, command) = (Mutex::new(waiting), AtomicU32::new(0), name.to_owned());
        self.host.subscribe(Arc::new(move |event: &Event| match event {
            Event::Task(info) if info.command != command || info.title.is_empty() => {}
            // Before it reads. So soon after this event there wouldn't be another one
            Event::Task(TaskInfo { progress: None, .. }) if stage.load(Relaxed) == 0 => {
                stage.store(1, Relaxed);
                std::thread::sleep(Duration::from_millis(100));
            }
            Event::Task(TaskInfo { progress: Some(_), .. }) if stage.swap(2, Relaxed) == 1 => {
                arrived.send(()).unwrap();
                let _ = waiting.lock().unwrap().recv();
            }
            _ => {}
        }));
        let task: TaskId = self.call(name, args)?;
        arrival.recv_timeout(Duration::from_secs(60)).unwrap();
        meanwhile();
        go_on.send(()).unwrap();
        Ok(serde_json::from_str(&self.host.shared.tasks().wait(task)?.into_json()?).unwrap())
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        self.host.edit_project(self.id, edit)
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &ParamBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<ParamBanks>()?))).unwrap()
    }

    fn set(&self, change: impl FnOnce(&mut Settings)) {
        self.host.shared.update::<Settings, _>(change);
    }

    fn delimiter(&self, delimiter: &str) {
        self.set(|settings| settings.Param_Export_Delimiter = delimiter.to_owned());
    }

    fn doc(&self, param: &str) -> DocId {
        self.read(|_, banks| banks.primary.get(param).unwrap_or_else(|| panic!("{param}")).id)
    }

    fn params(&self) -> Vec<String> {
        self.read(|_, banks| banks.primary.docs().map(|doc| doc.name.clone()).collect())
    }

    fn dump(&self, param: &str) -> Dump {
        self.read(|_, banks| dump(banks.primary.get(param).unwrap().param()))
    }

    fn names(&self, param: &str) -> Vec<String> {
        self.dump(param).rows
    }

    fn row(&self, param: &str, index: usize) -> u32 {
        self.read(|_, banks| banks.primary.get(param).unwrap().row_uid(index))
    }

    fn value(&self, param: &str, row: usize, field: &str) -> String {
        self.read(|_, banks| {
            let param = banks.primary.get(param).unwrap().param();
            param.value(row, param.column(field).unwrap()).unwrap().to_string()
        })
    }

    fn state(&self) -> Snapshot {
        self.read(|project, _| snapshot(project))
    }

    fn undo(&self) -> bool {
        self.edit(|project| project.undo(HISTORY)).unwrap().is_some()
    }

    fn select(&self, param: &str, rows: &[usize]) {
        self.call::<()>("param/view/select-param", json!({ "view": 0, "param": self.doc(param) })).unwrap();
        let rows: Vec<_> = rows.iter().map(|row| self.row(param, *row)).collect();
        let args = json!({ "view": 0, "rows": rows, "mode": "Replace", "active": null });
        self.call::<()>("param/view/select-rows", args).unwrap();
    }

    fn text(&self, param: &str, rows: Json, fields: Json) -> Result<String> {
        let source = json!({ "param": self.doc(param), "rows": rows, "fields": fields });
        let answer: Json = self.task("param/csv/text", json!({ "source": source, "limit": 1 << 24 }))?;
        Ok(answer["text"].as_str().unwrap().to_owned())
    }

    fn export(&self, param: &str) -> String {
        self.text(param, json!({ "kind": "All" }), json!({ "kind": "All" })).unwrap()
    }

    fn import(&self, param: &str, text: &str) -> Result<Report> {
        self.import_into(param, text, json!({ "kind": "All" }))
    }

    fn import_into(&self, param: &str, text: &str, into: Json) -> Result<Report> {
        let from = json!({ "kind": "Text", "text": text });
        self.task("param/csv/import", json!({ "param": self.doc(param), "from": from, "into": into }))
    }

    /// The message of an import that has to fail, after which nothing may be changed.
    fn refused(&self, param: &str, text: &str) -> String {
        let before = self.state();
        let error = self.import(param, text).unwrap_err();
        assert!(self.state() == before, "{text:?} changed something");
        assert!(!self.undo(), "{text:?} made a step");
        error.message
    }

    fn out(&self, file: &str) -> PathBuf {
        self.folder.join("out").join(file)
    }

    fn out_folder(&self) -> String {
        self.folder.join("out").display().to_string()
    }

    fn files(&self, folder: &str) -> Vec<String> {
        let Ok(files) = fs::read_dir(self.out(folder)) else { return Vec::new() };
        let mut files: Vec<_> = files.map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
        files.sort();
        files
    }
}

fn one(field: &str) -> Json {
    json!({ "kind": "One", "field": field })
}

fn setting(delimiter: char) -> String {
    if delimiter == '\t' {
        "\\t".to_owned()
    } else {
        delimiter.to_string()
    }
}

// ---- Against the C# ----

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Export {
    param: String,
    separator: char,
    fields: Option<Vec<String>>,
    field: Option<String>,
    text: String,
}

#[test]
fn exports_are_those_of_csharp() {
    let world = World::sekiro();
    let exports: Vec<Export> = fixture("exports");
    assert!(exports.len() > 25);
    for export in exports {
        world.set(|settings| settings.Param_Export_Delimiter = setting(export.separator));
        let fields = match (&export.fields, &export.field) {
            (Some(fields), _) => {
                let (names, mut fields): (Vec<_>, Vec<_>) = fields.iter().partition(|field| *field == "Name");
                // In whatever order they were ticked
                fields.reverse();
                json!({ "kind": "Chosen", "name": !names.is_empty(), "fields": fields })
            }
            (None, Some(field)) => one(field),
            (None, None) => json!({ "kind": "All" }),
        };
        // The settings take | for a wrong delimiter, because it is between bytes
        if export.separator == '|' {
            world.set(|settings| settings.Param_Export_Delimiter = "|".to_owned());
        }
        let text = world.text(&export.param, json!({ "kind": "All" }), fields).unwrap();
        assert_eq!(text, export.text, "{} by {:?}", export.param, export.separator);
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Import {
    csv: String,
    param: String,
    field: Option<String>,
    separator: char,
    append: bool,
    replace: bool,
    ignore_existing: bool,
    ignore_missing: bool,
    empty_names: bool,
    vanilla_names: bool,
    skip_invalid: bool,
    same_count: bool,
    message: String,
    failed: bool,
    after: Dump,
}

#[test]
fn imports_do_what_csharp_does() {
    let world = World::sekiro();
    let imports: Vec<Import> = fixture("imports");
    assert_eq!(imports.len(), 90);
    let start = world.state();
    for case in imports {
        world.set(|settings| {
            settings.Param_Export_Delimiter = setting(case.separator);
            let csv = &mut settings.param_editor;
            csv.Param_CSV_Append_Only = case.append;
            csv.Param_CSV_Replace_Row = case.replace;
            csv.Param_CSV_Ignore_Existing_Rows = case.ignore_existing;
        });
        let into = match &case.field {
            None => json!({ "kind": "All" }),
            Some(field) => json!({
                "kind": "One",
                "field": field,
                "ignoreMissingRows": case.ignore_missing,
                "onlyEmptyNames": case.empty_names,
                "onlyVanillaNames": case.vanilla_names,
                "skipInvalidLines": case.skip_invalid,
            }),
        };
        let report = world.import_into(&case.param, &case.csv, into);
        assert_eq!(report.is_err(), case.failed, "{case:?}: {report:?}");
        assert_eq!(world.dump(&case.param), case.after, "{case:?}");
        if let Ok(report) = &report {
            let is_same = case.same_count || !report.message.contains("cells");
            assert!(!is_same || report.message == case.message, "{case:?}: {report:?}");
            assert_eq!(world.undo(), report.changed + report.added > 0, "{case:?}");
        }
        assert!(world.state() == start, "{case:?} wasn't one step");
        assert!(world.read(|project, _| project.documents().unsaved("param").next().is_none()));
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Names {
    json: BTreeMap<String, String>,
    text: BTreeMap<String, String>,
    one: BTreeMap<String, String>,
    imports: Vec<NameImport>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NameImport {
    kind: String,
    files: BTreeMap<String, String>,
    empty_only: bool,
    param: Option<String>,
    after: BTreeMap<String, Vec<String>>,
}

#[test]
fn name_files_are_those_of_csharp() {
    let world = World::sekiro();
    let names: Names = fixture("names");
    for (format, param, files) in
        [("Json", None, names.json), ("Text", None, names.text), ("Text", Some(RESOURCES), names.one)]
    {
        let args =
            json!({ "folder": world.out_folder(), "format": format, "param": param.map(|name| world.doc(name)) });
        let report: Report = world.task("param/names/export", args).unwrap();
        assert!(report.files.is_empty(), "{report:?}");
        assert!(report.message.contains(&files.len().to_string()), "{report:?}");
        assert_eq!(world.files("Row Name Export"), files.keys().cloned().collect::<Vec<_>>());
        for (file, data) in files {
            let written = fs::read(world.out("Row Name Export").join(&file)).unwrap();
            let expected = String::from_utf8(from_base64(&data)).unwrap();
            let expected = if format == "Json" { expected.replace('\n', NEWLINE) } else { expected };
            assert_eq!(String::from_utf8(written).unwrap(), expected, "{file}");
        }
        fs::remove_dir_all(world.out("Row Name Export")).unwrap();
    }
}

#[test]
fn names_are_imported_as_in_csharp() {
    let world = World::sekiro();
    let start = world.state();
    for case in fixture::<Names>("names").imports {
        for (file, text) in &case.files {
            fs::write(world.out(file), text).unwrap();
        }
        world.set(|settings| settings.param_editor.Param_RowNameImport_ReplaceEmptyNamesOnly = case.empty_only);
        let from = match case.kind.as_str() {
            "App" => json!({ "kind": "App", "language": "English" }),
            "Csv" => json!({ "kind": "Csv", "file": world.out("names.csv") }),
            kind => json!({ "kind": kind, "folder": world.out_folder() }),
        };
        let param = case.param.as_ref().map(|param| world.doc(param));
        let report: Report = world.task("param/names/import", json!({ "param": param, "from": from })).unwrap();
        for (param, names) in &case.after {
            assert_eq!(world.names(param), *names, "{case:?}");
        }
        assert!(report.changed > 0 && report.message.contains(&report.changed.to_string()), "{report:?}");
        assert!(world.undo(), "{case:?}");
        assert!(world.state() == start, "{case:?} wasn't one step");
        case.files.keys().for_each(|file| fs::remove_file(world.out(file)).unwrap());
    }
}

// ---- CSV ----

/// Also where the delimiter is in numbers, in the word for a row without a name or in the header.
#[test]
fn an_export_changes_nothing_when_it_is_imported() {
    let world = World::sekiro();
    let start = world.state();
    for delimiter in [",", ";", "\\t", "\t", " ", ".", "-", "1", "E", "n", "[", "I", "Name", "名"] {
        world.delimiter(delimiter);
        for param in world.params() {
            let report = world.import(&param, &world.export(&param)).unwrap();
            assert_eq!((report.changed, report.added, report.notes), (0, 0, vec![]), "{param} by {delimiter:?}");
        }
        for field in ["Name", "GetVelocityMin", "pad", "ItemID"] {
            let text = world.text(RESOURCES, json!({ "kind": "All" }), one(field)).unwrap();
            let report = world.import_into(RESOURCES, &text, one(field)).unwrap();
            assert_eq!((report.changed, report.notes), (0, vec![]), "{field} by {delimiter:?}");
        }
    }
    for replace in [false, true] {
        world.delimiter(",");
        world.set(|settings| {
            settings.param_editor.Param_CSV_Append_Only = true;
            settings.param_editor.Param_CSV_Replace_Row = replace;
        });
        for param in world.params() {
            let report = world.import(&param, &world.export(&param)).unwrap();
            assert_eq!((report.changed, report.added), (0, 0), "{param} replaced: {replace}");
        }
    }
    assert!(world.state() == start);
    assert!(!world.undo());
}

#[test]
fn an_export_makes_the_same_rows_in_an_empty_param() {
    let world = World::sekiro();
    world.set(|settings| settings.param_editor.Param_CSV_Append_Only = true);
    for param in world.params() {
        let (before, text) = (world.names(&param), world.export(&param));
        world.select(&param, &(0..before.len()).collect::<Vec<_>>());
        world.call::<Json>("param/row/delete", json!({ "view": 0, "rows": null })).unwrap();
        let report = world.import(&param, &text).unwrap();
        assert_eq!((report.changed, report.added), (0, before.len()), "{param}");
        assert_eq!(world.names(&param), before);
        assert_eq!(world.export(&param), text);
    }
}

/// Bitfields of signed types, which hold more than their bits say, and an alias that needs another field's value.
#[test]
fn armored_core() {
    let table = |file: &str, ids: &[i32], fill: &dyn Fn(usize, &mut [u8])| {
        let xml = fs::read(Assets::path("PARAM").join(format!("AC6/Defs/{file}.xml"))).unwrap();
        let def = Arc::new(ParamDef::from_xml(&xml, true).unwrap());
        let mut param = Param::from_paramdef(def, false, 0).unwrap();
        param.format_2d =
            FormatFlags1(FormatFlags1::FLAG01.0 | FormatFlags1::LONG_DATA_OFFSET.0 | FormatFlags1::OFFSET_PARAM_TYPE.0);
        param.format_2e =
            FormatFlags2(FormatFlags2::UNICODE_ROW_NAMES.0 | FormatFlags2::FLAG02.0 | FormatFlags2::FLAG04.0);
        param.paramdef_format_version = 203;
        for (index, id) in ids.iter().enumerate() {
            let mut row = param.new_row(*id, Some(String::new()));
            fill(index, &mut row.data);
            param.add_row(row).unwrap();
        }
        BinderFile::new(FileFlags::FLAG1, 0, Some(format!("N:\\param\\{file}.param")), param.to_bytes().unwrap())
    };
    let random = |index: usize, data: &mut [u8]| {
        for (at, byte) in data.iter_mut().enumerate() {
            *byte = ((at * 31 + 17) * (index * 7 + 3) % 251) as u8;
        }
        // `RotationBoneName`, which ends at the first 0. The pads have bytes of their own, whose upper bits have no
        // field.
        data[..32].fill(b'a' + index as u8);
        data[43..].iter_mut().step_by(4).for_each(|byte| *byte &= 0x3f);
    };
    // `unlockType` and `refID`, which is the ID of a flag for the type 2
    let flags = |index: usize, data: &mut [u8]| {
        data[..4].copy_from_slice(&[2u32, 1, 2][index].to_le_bytes());
        data[4..8].copy_from_slice(&[1000u32, 1000, 1001][index].to_le_bytes());
    };
    let files = vec![
        table("ThrustersLocomotionParam_PC", &[1, 2, 2, 3], &random),
        table("GameDataUnlockParam", &[1, 2, 3], &flags),
    ];
    let binder = Bnd4 { files, version: "11600000".to_owned(), ..Bnd4::default() };
    let data = sb_containers::encrypt_regulation(&binder, DcxType::DcxDflt10000_44_9, Game::Ac6, None).unwrap();
    let files = BTreeMap::from(["game", "project"].map(|folder| (format!("{folder}/regulation.bin"), data.clone())));
    let world = World::new(ProjectType::AC6, &files);

    let param = "ThrustersLocomotionParam_PC";
    let (text, before) = (world.export(param), world.dump(param));
    assert!(text.lines().next().unwrap().contains("main_TurnMoveDirType"));
    let report = world.import(param, &text).unwrap();
    assert_eq!((report.changed, report.added, &world.dump(param)), (0, 0, &before));
    world.select(param, &[0, 1, 2, 3]);
    world.call::<Json>("param/row/delete", json!({ "view": 0, "rows": null })).unwrap();
    assert_eq!(world.import(param, &text).unwrap().added, 4);
    assert_eq!(world.dump(param), before);

    let args = json!({ "view": 0, "rows": null, "field": "refID", "append": false, "prefix": "" });
    world.select("GameDataUnlockParam", &[0, 1, 2]);
    let report: Report = world.call("param/names/from-alias", args).unwrap();
    assert_eq!(world.names("GameDataUnlockParam"), ["1:Unban flag at game start", "2:", "3:"]);
    assert_eq!((report.changed, report.notes.len()), (1, 1));
}

#[test]
fn an_import_can_be_undone() {
    let world = World::sekiro();
    let text = "ID,Name,ItemID,pad1\n1,New,5,[1|2|3]\n70,A,6,[0|0|0]\n70,B,7,[0|0|0]\n100,,8,[9|9|9]\n70,C,8,[0|0|0]\n-9,D,1,[0|0|0]\n";
    for (append, replace) in [(false, false), (true, false), (true, true)] {
        world.set(|settings| {
            settings.param_editor.Param_CSV_Append_Only = append;
            settings.param_editor.Param_CSV_Replace_Row = replace;
        });
        let param = world.doc(RESOURCES);
        let reports = world.edit(|project| {
            let import = CsvImport::new(project, param, CsvInto::All)?;
            let actions = import.read(text, &|_, _| Ok(()))?.actions(project)?;
            assert_eq!(actions.len(), 2, "fields and rows");
            let step = Compound::new(Description::new("Import"), actions);
            Ok(assert_undo(project, HISTORY, Box::new(step), snapshot))
        });
        assert_eq!(reports.unwrap().applied.docs, [param]);
        assert!(world.undo());
    }
}

/// C# gives the later ones other IDs.
#[test]
fn several_new_rows_with_an_id() {
    let world = World::sekiro();
    let before = world.names(RESOURCES);
    let text = "ID,Name\n70,A\n-9,D\n70,B\n5,Five\n70,C\n";
    assert_eq!(world.import(RESOURCES, text).unwrap().added, 4);
    let mut expected = before.clone();
    // Each before the first row with a greater ID, as C# does it
    let place = expected.iter().position(|row| row == "100:a, b").unwrap();
    expected.splice(place..place, ["70:A", "70:B", "70:C"].map(str::to_owned));
    expected.insert(0, "-9:D".to_owned());
    *expected.last_mut().unwrap() = "5:Five".to_owned();
    assert_eq!(world.names(RESOURCES), expected);
    world.undo();

    world.set(|settings| settings.param_editor.Param_CSV_Append_Only = true);
    world.import(RESOURCES, text).unwrap();
    assert_eq!(world.names(RESOURCES)[before.len()..], ["70:A", "-9:D", "70:B", "70:C"]);
}

/// C# puts each of them in the place of the first one.
#[test]
fn replacing_rows_with_the_same_id() {
    let world = World::sekiro();
    world.set(|settings| {
        settings.param_editor.Param_CSV_Append_Only = true;
        settings.param_editor.Param_CSV_Replace_Row = true;
    });
    let before = world.names(RESOURCES);
    let report = world.import(RESOURCES, "ID,ItemID\n100,1\n100,2\n100,3\n").unwrap();
    assert_eq!((report.added, world.names(RESOURCES)), (0, before));
    for (row, value) in [(4, "1"), (5, "2"), (6, "3")] {
        assert_eq!(world.value(RESOURCES, row, "ItemID"), value);
        assert_eq!(world.value(RESOURCES, row, "SfxIdOnMap"), "0");
        assert_eq!(world.value(RESOURCES, row, "pad1"), "[0|0|0]");
    }
    // Without the other setting it doesn't count
    world.undo();
    world.set(|settings| settings.param_editor.Param_CSV_Append_Only = false);
    let old = world.value(RESOURCES, 1, "SfxIdOnMap");
    world.import(RESOURCES, "ID,ItemID\n1,1\n").unwrap();
    assert_eq!(world.value(RESOURCES, 1, "SfxIdOnMap"), old);
}

#[test]
fn what_an_import_says_beside_its_result() {
    let world = World::sekiro();
    let notes = |text: &str| {
        let report = world.import(RESOURCES, text).unwrap();
        world.undo();
        report.notes
    };
    assert_eq!(
        notes("ID,ItemID,isRevive,foo\n1,5,1,2\n"),
        ["ResourceItemParam doesn't have these fields of the CSV, so they were left out: isRevive, foo"]
    );
    assert_eq!(
        notes("ID,ItemID\n1,5\n1,6\n1\n"),
        [
            "Lines for a row that another line is for too: 1. The last one counts.",
            "Lines that were left out because they aren't complete or valid: 1."
        ]
    );
    world.set(|settings| settings.param_editor.Param_CSV_Ignore_Existing_Rows = true);
    assert_eq!(
        notes("ID,ItemID\n1,5\n70,1\n100,2\n"),
        ["Lines that were left out because their row is there already: 2."]
    );
    world.set(|settings| settings.param_editor.Param_CSV_Ignore_Existing_Rows = false);
    // Spreadsheets fill lines up with delimiters
    assert_eq!(notes("ID,ItemID,,\n1,5,,\n2,6,,,,\n"), [""; 0]);
    // A comma that isn't the delimiter is a decimal point
    world.delimiter(";");
    world.import(RESOURCES, "ID;GetVelocity\n1;1,5\n").unwrap();
    assert_eq!(world.value(RESOURCES, 1, "GetVelocity"), "1.5");
    // The name can be anywhere
    world.import(RESOURCES, "ID;ItemID;Name\n1;5;Late\n").unwrap();
    assert_eq!(world.names(RESOURCES)[1], "1:Late");
}

#[test]
fn what_is_wrong_changes_nothing() {
    let world = World::sekiro();
    let refused = |text: &str| world.refused(RESOURCES, text);
    // A name with a delimiter that isn't in quotes moves the values into other fields
    assert_eq!(refused("ID,Name,ItemID,SfxIdOnMap\n1,x,5,6\n2,a, b,5,6\n"), {
        "Line 3: The CSV has the wrong number of values. Nothing was imported."
    });
    // Also below a column without a name
    assert_eq!(refused("ID,Name,ItemID,SfxIdOnMap,\n1,Sword, 1000,5,6\n"), {
        "Line 2: The value 6 is in a column without a name, so others may be in wrong columns too. Nothing was imported."
    });
    for text in ["ID,Name,,ItemID\n1,x,,5\n2,a, b,6\n", "ID,Name,ItemID,\n3,x,5,\n4,a, 5,6\n"] {
        assert!(refused(text).starts_with("Line 3: The value "), "{text:?}");
    }
    let one_field = |text: &str| world.import_into(RESOURCES, text, one("ItemID"));
    assert!(one_field("ID,ItemID,\n1,5,77\n").unwrap_err().message.contains("77"));
    assert_eq!(one_field("1,5,77\n").unwrap_err().message, {
        "Line 1: The CSV has the wrong number of values. Nothing was imported."
    });
    assert_eq!(refused("ID,Name,foo\n1,x,2\n"), "The CSV has no field of ResourceItemParam. Nothing was imported.");
    assert_eq!(refused("ID,ItemID,ItemID\n1,2,3\n"), "The CSV has the field ItemID twice. Nothing was imported.");
    assert_eq!(refused("ID,Name\n1,\"x\n2,y\n"), {
        "The quote that begins in line 2 is never closed. Nothing was imported."
    });
    assert_eq!(refused("ID;ItemID\n1;2\n"), {
        "The CSV is missing the expected header row starting with ID. Its delimiter seems to be ;, but the CSV settings have ,."
    });
    assert_eq!(refused("ID,ItemID\n1,2\n\n2,x\n"), {
        "Line 4: Couldn't assign x to field ItemID. It can be a whole number from 0 to 4294967295. Nothing was imported."
    });
    let long = "x".repeat(5000);
    assert!(refused(&format!("ID,ItemID\n1,{long}\n")).len() < 300);
    assert!(refused("ID,GetVelocity\n1,\"1,234.5\"\n").starts_with("Line 2: "));

    let refused = |param: &str, text: &str| world.refused(param, text);
    assert!(refused("ItemLotParam", "ID,enableLuck01\n10,2\n").starts_with("Line 2: "));
    assert!(refused("MenuPropertyLayoutParam", "ID,LayoutPath\n10,0123456789abcdefg\n").contains("too long"));
    assert!(refused("FarModelParam", "ID,farPartsName\n10,0123456789abcd\n").contains("too long"));
    // More rows than a file can have
    let rows: String = (1000..67000).map(|id| format!("{id},1\n")).collect();
    assert!(refused(RESOURCES, &format!("ID,ItemID\n2,1\n{rows}")).contains("65535"));

    for delimiter in ["\"", "\n", "\r"] {
        world.delimiter(delimiter);
        assert!(world.refused(RESOURCES, "ID,ItemID\n1,2\n").contains("delimiter"));
        assert!(world.text(RESOURCES, json!({ "kind": "All" }), json!({ "kind": "All" })).is_err());
    }
}

#[test]
fn the_rows_of_an_export() {
    let world = World::sekiro();
    let ids = |rows: Json| {
        let text = world.text(RESOURCES, rows, one("ItemID")).unwrap();
        text.lines().skip(1).map(|line| line.split(',').next().unwrap().to_owned()).collect::<Vec<_>>()
    };
    let selected = json!({ "kind": "Selected", "view": 0 });
    world.select(RESOURCES, &[7, 1]);
    assert_eq!(ids(selected.clone()), ["1", "50"]);
    // The second row with an ID can only be found with the first
    world.select(RESOURCES, &[5]);
    assert_eq!(ids(selected.clone()), ["100", "100"]);
    let source = json!({ "param": world.doc(RESOURCES), "rows": selected, "fields": one("Name") });
    let answer: Json = world.task("param/csv/text", json!({ "source": source, "limit": 10 })).unwrap();
    assert_eq!((&answer["text"], &answer["rows"]), (&Json::Null, &json!(2)));
    assert!(answer["bytes"].as_u64().unwrap() > 10);
    assert_eq!(answer["notes"].as_array().unwrap().len(), 1);

    // 4 and 5 are new
    assert_eq!(ids(json!({ "kind": "Modified" })), ["4", "5"]);
    world.import(RESOURCES, "ID,ItemID\n300,1\n").unwrap();
    assert_eq!(ids(json!({ "kind": "Modified" })), ["300", "4", "5"]);

    // Those of the param that is shown aren't those of another
    let source = json!({ "param": world.doc("BehaviorParam"), "rows": { "kind": "Selected", "view": 0 }, "fields": { "kind": "All" } });
    let error = world.task::<Json>("param/csv/copy", source).unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert!(world.text(RESOURCES, json!({ "kind": "All" }), one("nothing")).unwrap_err().message.contains("nothing"));
}

/// Changed here once it was read, the param isn't what the import was made for.
#[test]
fn an_import_spares_what_was_edited_meanwhile() {
    let world = World::sekiro();
    fs::write(world.out("ResourceItemParam.txt"), "0 a\n1 b\n2 c\n").unwrap();
    let param = world.doc(RESOURCES);
    let from = json!({ "kind": "Text", "text": "ID,Name\n1,theirs\n" });
    let start = world.state();
    for (command, args) in [
        ("param/csv/import", json!({ "param": param, "from": from, "into": { "kind": "All" } })),
        ("param/names/import", json!({ "param": param, "from": { "kind": "Text", "folder": world.out_folder() } })),
    ] {
        let edit = || {
            let args =
                json!({ "view": 0, "rows": [world.row(RESOURCES, 1)], "adjust": { "kind": "Append", "text": "mine" } });
            world.call::<Json>("param/names/adjust", args).unwrap();
        };
        let error = world.task_with::<Report>(command, args.clone(), edit).unwrap_err();
        assert_eq!(error.code, ErrorCode::Conflict, "{command}");
        assert_eq!(world.names(RESOURCES)[1], "1:mine", "{command}");
        assert!(world.undo() && !world.undo());
        assert!(world.state() == start);
        // Nothing else is in the way
        assert!(world.task_with::<Report>(command, args, || {}).unwrap().changed > 0);
        world.undo();
    }
}

/// Going through the earlier rows again for each of them took minutes.
#[test]
fn an_export_of_many_rows_with_one_id() {
    let world = World::sekiro();
    world.set(|settings| settings.param_editor.Param_CSV_Append_Only = true);
    let count = 30_000;
    let rows: String = (0..count).map(|value| format!("7000,{value}\n")).collect();
    world.import(RESOURCES, &format!("ID,ItemID\n{rows}")).unwrap();
    let start = Instant::now();
    let text = world.text(RESOURCES, json!({ "kind": "Modified" }), one("ItemID")).unwrap();
    assert!(start.elapsed() < Duration::from_secs(15), "{:?}", start.elapsed());
    assert_eq!(text.lines().filter(|line| line.starts_with("7000,")).count(), count);
}

/// Copied and saved as it was shown, whatever the user does meanwhile.
#[test]
fn an_export_that_is_too_long_is_kept() {
    let world = World::sekiro();
    let source =
        json!({ "param": world.doc(RESOURCES), "rows": { "kind": "Selected", "view": 0 }, "fields": one("Name") });
    let export =
        |limit: usize| world.task::<Json>("param/csv/text", json!({ "source": source, "limit": limit })).unwrap();
    world.select(RESOURCES, &[1, 2, 3, 7]);
    let shown = export(1000);
    assert!(shown["kept"].is_null());
    let long = export(1);
    assert_eq!((&long["text"], &long["rows"], &long["bytes"]), (&Json::Null, &json!(4), &shown["bytes"]));

    world.import(RESOURCES, "ID,Name\n1,Other\n").unwrap();
    world.select("BehaviorParam", &[0]);
    let report: Report = world.task("param/csv/copy-kept", json!({ "kept": long["kept"] })).unwrap();
    assert_eq!(report.message, "Copied the selected rows CSV to the clipboard.");
    assert_eq!(world.platform.read_clipboard().unwrap(), shown["text"].as_str().unwrap());
    let save = |kept: &Json, folder: &str| {
        world.task::<Report>("param/csv/save-kept", json!({ "kept": kept, "folder": folder }))
    };
    let report = save(&long["kept"], &world.out_folder()).unwrap();
    assert!(report.message.contains("ResourceItemParam.csv"), "{report:?}");
    assert_eq!(fs::read_to_string(world.out("ResourceItemParam.csv")).unwrap(), shown["text"].as_str().unwrap());
    assert!(save(&long["kept"], "").is_err());

    // Only the last one
    world.select(RESOURCES, &[1]);
    let other = export(1);
    let error = save(&long["kept"], &world.out_folder()).unwrap_err();
    assert_eq!(
        error.message,
        "This export isn't kept any more, because there was another long one after it. Export it again."
    );
    save(&other["kept"], &world.out_folder()).unwrap();
    assert_eq!(fs::read_to_string(world.out("ResourceItemParam.csv")).unwrap(), "ID,Name\n1,Other\n");
}

#[test]
fn exports_to_the_clipboard_and_to_files() {
    let world = World::sekiro();
    let source =
        |rows: &str| json!({ "param": world.doc(RESOURCES), "rows": { "kind": rows }, "fields": { "kind": "All" } });
    let report: Report = world.task("param/csv/copy", source("All")).unwrap();
    assert_eq!(world.platform.read_clipboard().unwrap(), world.export(RESOURCES));
    assert_eq!(report.message, "Copied the selected param CSV to the clipboard.");

    let save = |folder: &str, file: Option<&str>| {
        world.task::<Report>("param/csv/save", json!({ "source": source("All"), "folder": folder, "file": file }))
    };
    let folder = world.out_folder();
    for (name, file) in [
        (None, "ResourceItemParam.csv"),
        (Some(" "), "ResourceItemParam.csv"),
        (Some("mine"), "mine.csv"),
        (Some("a.b.CSV"), "a.b.CSV"),
    ] {
        let report = save(&folder, name).unwrap();
        assert!(report.message.contains(file), "{report:?}");
        assert_eq!(fs::read_to_string(world.out(file)).unwrap(), world.export(RESOURCES));
    }
    assert_eq!(world.files("").len(), 3);
    for name in ["../x", "a/b", "a\\b", "con", "a:b"] {
        assert!(save(&folder, Some(name)).is_err(), "{name}");
    }
    assert_eq!(save("", None).unwrap_err().message, "The export folder isn't set.");
    assert_eq!(save("/nowhere/at/all", None).unwrap_err().message, "The export folder isn't valid.");
    // C# logs that it worked
    fs::create_dir(world.out("taken.csv")).unwrap();
    let error = save(&folder, Some("taken")).unwrap_err();
    assert!(error.message.starts_with("Failed to write "), "{error:?}");
}

#[test]
fn a_folder_of_csv() {
    let world = World::sekiro();
    let save_all = |modified: bool| {
        world
            .task::<Report>("param/csv/save-all", json!({ "folder": world.out_folder(), "modified": modified }))
            .unwrap()
    };
    // Only this one has rows that the game doesn't have
    save_all(true);
    assert_eq!(world.files(""), ["ResourceItemParam.csv"]);
    world.select("QwcChangeParam", &[1]);
    world.call::<Json>("param/row/delete", json!({ "view": 0, "rows": null })).unwrap();
    save_all(true);
    assert_eq!(world.files(""), ["QwcChangeParam.csv", "ResourceItemParam.csv"]);
    world.undo();

    fs::create_dir(world.out("CameraParam.csv")).unwrap();
    let report = save_all(false);
    assert_eq!(report.files.len(), 1);
    assert_eq!((&report.files[0]["file"], &report.files[0]["kind"]), (&json!("CameraParam.csv"), &json!("Failed")));
    assert!(report.message.starts_with("Wrote 7 files to "), "{report:?}");
    fs::remove_dir(world.out("CameraParam.csv")).unwrap();
    save_all(false);
    let start = world.state();

    let import = |into: Json| {
        world.task::<Report>("param/csv/import-folder", json!({ "folder": world.out_folder(), "into": into }))
    };
    let report = import(json!({ "kind": "All" })).unwrap();
    assert_eq!((report.changed, report.added, report.files.len()), (0, 0, 0));
    assert!(!world.undo());

    fs::write(world.out("behaviorparam.csv"), "ID,refId\n5,77\n").unwrap();
    fs::write(world.out("ItemLotParam.csv"), "ID,Name\n10,Lot\n11,New\n").unwrap();
    fs::write(world.out("NpcParam.csv"), "ID,Name\n10,x\n").unwrap();
    fs::write(world.out("ToughnessParam.csv"), "ID,minToughness\n10,99999\n").unwrap();
    fs::write(world.out("FarModelParam.csv"), b"ID,farPartsName\n10,\x82\xa0\n").unwrap();
    fs::write(world.out("notes.txt"), "nothing").unwrap();
    let report = import(json!({ "kind": "All" })).unwrap();
    let problem = |file: &Json| (file["file"].as_str().unwrap().to_owned(), file["kind"].as_str().unwrap().to_owned());
    let mut problems: Vec<_> = report.files.iter().map(problem).collect();
    problems.sort();
    // There the file in small letters has replaced the other one
    let ignores_case = cfg!(any(windows, target_os = "macos"));
    let changed = if ignores_case { 2 } else { 1 };
    let expected = [
        // The same param as the file in small letters, or the other way round
        (if ignores_case { "" } else { "behaviorparam.csv" }, "Failed"),
        ("FarModelParam.csv", "Failed"),
        ("NpcParam.csv", "NoParam"),
        ("ToughnessParam.csv", "Failed"),
    ];
    let mut expected: Vec<_> = expected
        .iter()
        .filter(|(file, _)| !file.is_empty())
        .map(|(file, kind)| ((*file).to_owned(), (*kind).to_owned()))
        .collect();
    expected.sort();
    assert_eq!(problems, expected);
    assert_eq!((report.changed, report.added), (changed, 1));
    let message = format!("Imported 6 files. {changed} cells affected, 1 rows added.");
    assert!(report.message.starts_with(&message), "{report:?}");
    assert!(world.undo(), "all files are one step");
    assert!(world.state() == start);
    assert!(!world.undo());

    let report = import(one("Name")).unwrap();
    assert!(report.changed > 0 || !report.files.is_empty());
    assert!(world
        .task::<Report>("param/csv/import-folder", json!({ "folder": "/nowhere", "into": one("Name") }))
        .is_err());
}

/// A param that only the project has differs from the game, too.
#[test]
fn a_param_that_the_game_does_not_have() {
    let files = fixture::<BTreeMap<String, String>>("project");
    let mut files: BTreeMap<_, _> = files.iter().map(|(path, data)| (path.clone(), from_base64(data))).collect();
    let game = files.get_mut("game/param/gameparam/gameparam.parambnd.dcx").unwrap();
    let mut binder = Bnd4::from_bytes(&sb_containers::decompress(game).unwrap().0).unwrap();
    binder.files.retain(|file| !file.name.as_ref().unwrap().contains("BehaviorParam"));
    *game = binder.to_bytes().unwrap();
    let world = World::new(ProjectType::SDT, &files);
    let args = json!({ "folder": world.out_folder(), "modified": true });
    world.task::<Report>("param/csv/save-all", args).unwrap();
    assert_eq!(world.files(""), ["BehaviorParam.csv", "ResourceItemParam.csv"]);
}

#[test]
fn files_that_other_programs_write() {
    let world = World::sekiro();
    let import = |bytes: &[u8]| {
        let path = world.out("one.csv");
        fs::write(&path, bytes).unwrap();
        let from = json!({ "kind": "File", "path": path });
        world.task::<Report>(
            "param/csv/import",
            json!({ "param": world.doc(RESOURCES), "from": from, "into": { "kind": "All" } }),
        )
    };
    let text = "ID,Name\r\n1,道\r\n";
    let utf16 = |bytes: fn(u16) -> [u8; 2]| {
        "\u{feff}".encode_utf16().chain(text.encode_utf16()).flat_map(bytes).collect::<Vec<u8>>()
    };
    for bytes in [
        text.as_bytes().to_vec(),
        format!("\u{feff}{text}").into_bytes(),
        utf16(u16::to_le_bytes),
        utf16(u16::to_be_bytes),
    ] {
        assert_eq!(import(&bytes).unwrap().changed, 1);
        assert_eq!(world.names(RESOURCES)[1], "1:道");
        world.undo();
    }
    // Shift-JIS, which would lose the letter
    let error = import(b"ID,Name\n1,\x93\xb9\n").unwrap_err();
    assert!(error.message.contains("UTF-8"), "{error:?}");
    let from = json!({ "kind": "File", "path": world.out("missing.csv") });
    let args = json!({ "param": world.doc(RESOURCES), "from": from, "into": { "kind": "All" } });
    let error = world.task::<Report>("param/csv/import", args).unwrap_err();
    assert_eq!(error.code, ErrorCode::Io);
    assert!(error.message.contains("missing.csv"));
}

// ---- Names ----

fn import_names(world: &World, param: Option<&str>, from: Json) -> Result<Report> {
    world.task("param/names/import", json!({ "param": param.map(|param| world.doc(param)), "from": from }))
}

#[test]
fn the_names_of_the_program() {
    let world = World::sekiro();
    let before = world.state();
    let names = world.names("BehaviorParam");
    let report = import_names(&world, None, json!({ "kind": "App", "language": "English" })).unwrap();
    // The files have empty names for 0 and 5 there, which C# puts in the place of what the user wrote
    assert_eq!(world.names("BehaviorParam"), names);
    assert_eq!(world.names(RESOURCES)[..4], ["0:None", "1:Spirit Emblem", "2:Unused", "3:Unused"]);
    assert_eq!((report.files.len(), report.notes.len()), (0, 0), "{report:?}");
    assert!(world.undo());
    assert!(world.state() == before);
    assert!(import_names(&world, None, json!({ "kind": "App", "language": "Klingon" })).is_err());
}

#[test]
fn names_from_files() {
    let world = World::sekiro();
    let write = |file: &str, text: &str| fs::write(world.out(file), text).unwrap();
    // What an export wrote gives the names back, also from the folder that it was made in
    let args = json!({ "folder": world.out_folder(), "format": "Json", "param": null });
    world.task::<Report>("param/names/export", args).unwrap();
    let json = json!({ "kind": "Json", "folder": world.out_folder() });
    let start = world.state();
    assert_eq!(import_names(&world, None, json.clone()).unwrap().changed, 0);
    let rows: Vec<_> = (0..world.names(RESOURCES).len()).map(|row| world.row(RESOURCES, row)).collect();
    world
        .edit(|project| {
            let action = adjust(project, &rows, &Adjust::Prepend { text: "x".to_owned() })?.unwrap();
            project.execute(HISTORY, Box::new(action))
        })
        .unwrap();
    let report = import_names(&world, Some(RESOURCES), json.clone()).unwrap();
    assert_eq!(report.changed, rows.len());
    assert_eq!(report.notes, ["Rows that have no name now, because the file has none for them: 2."]);
    assert!(world.state() == start);

    write("ResourceItemParam.json", "{ not json");
    write("NpcParam.json", r#"{"Name":"NpcParam","Entries":[]}"#);
    let report = import_names(&world, None, json.clone()).unwrap();
    let kinds: Vec<_> = report.files.iter().map(|file| file["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["NoParam", "Failed"]);
    let error = import_names(&world, Some("ToughnessParam"), json).unwrap_err();
    assert!(error.message.contains("ToughnessParam.json"));

    // With a header it is CSV, whatever the setting is
    write("names.csv", "ID;Name;x\r\n1;\"a;b\";1\r\n100;one;\r\n100;two;\r\n77;none;\r\nx;y;\r\n");
    let csv = json!({ "kind": "Csv", "file": world.out("names.csv") });
    let report = import_names(&world, Some(RESOURCES), csv.clone()).unwrap();
    assert_eq!(world.names(RESOURCES)[1], "1:a;b");
    assert_eq!(world.names(RESOURCES)[4..7], ["100:one", "100:two", "100:say \"hi\""]);
    assert_eq!(
        report.notes,
        ["Lines that were left out because they aren't complete or valid: 1.", "IDs that the param doesn't have: 1."]
    );
    assert!(import_names(&world, None, csv.clone()).is_err(), "it is for one param");
    // Without one, all behind the delimiter is the name
    world.set(|settings| settings.param_editor.Param_Import_Delimiter = " - ".to_owned());
    write("names.csv", "100 - all, \"of\" - them\n");
    import_names(&world, Some(RESOURCES), csv).unwrap();
    assert_eq!(world.names(RESOURCES)[4..7], ["100:all, \"of\" - them"; 3]);

    write("QwcChangeParam.txt", "10 a\n25 b\n");
    let report = import_names(&world, None, json!({ "kind": "Text", "folder": world.out_folder() })).unwrap();
    assert_eq!(world.names("QwcChangeParam"), ["10:a", "20:b", "-30:"]);
    assert!(report.notes[0].starts_with("Lines whose ID isn't that of the row in their place: 1."), "{report:?}");
}

/// Spreadsheets write quotes around every text, and lines with too many values where a name has none.
#[test]
fn names_from_a_csv_with_quotes() {
    let world = World::sekiro();
    let names = |text: &str| {
        fs::write(world.out("names.csv"), text).unwrap();
        let csv = json!({ "kind": "Csv", "file": world.out("names.csv") });
        let report = import_names(&world, Some(RESOURCES), csv).unwrap();
        let names = world.names(RESOURCES)[1..3].to_vec();
        world.undo();
        (names, report.notes)
    };
    let quoted = vec!["1:Wolf".to_owned(), "2:Two \"b\"".to_owned()];
    for delimiter in [',', ' ', ';'] {
        world.set(|settings| settings.param_editor.Param_Import_Delimiter = delimiter.to_string());
        for mark in ["", "\u{feff}"] {
            let text = format!("{mark}\"ID\",\"Name\"\r\n1,\"Wolf\"\r\n2,\"Two \"\"b\"\"\"\r\n");
            assert_eq!(names(&text), (quoted.clone(), vec![]), "{delimiter:?}");
        }
    }
    let (found, notes) = names("ID,Name\n1,Sword, big\n2,Axe,\n");
    assert_eq!(found[1], "2:Axe");
    assert_eq!(found[0], world.names(RESOURCES)[1]);
    assert_eq!(notes, ["Lines that were left out because they aren't complete or valid: 1."]);
}

#[test]
fn names_from_old_text_files() {
    let world = World::sekiro();
    let utf16 = "\u{feff}0 zero\r1 one\r2 two\r".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    for text in ["\u{feff}0 zero\r\n1 one\r\n2 two", "0 zero\r1 one\r2 two\r", "0 zero\n1 one\r2\ttwo\r\n"] {
        for bytes in [text.as_bytes(), &utf16] {
            fs::write(world.out("ResourceItemParam.txt"), bytes).unwrap();
            let text = json!({ "kind": "Text", "folder": world.out_folder() });
            let report = import_names(&world, Some(RESOURCES), text).unwrap();
            assert_eq!(world.names(RESOURCES)[..3], ["0:zero", "1:one", "2:two"], "{bytes:?}");
            assert_eq!(report.notes, [""; 0], "{bytes:?}");
            world.undo();
        }
    }
}

#[test]
fn names_that_no_row_is_there_for() {
    let world = World::sekiro();
    let rows = world.names("BehaviorParam").len();
    let notes = |kind: &str, file: &str, text: &str| {
        fs::write(world.out(file), text).unwrap();
        let from = match kind {
            "Csv" => json!({ "kind": "Csv", "file": world.out(file) }),
            kind => json!({ "kind": kind, "folder": world.out_folder() }),
        };
        let report = import_names(&world, Some("BehaviorParam"), from).unwrap();
        assert!(report.changed > 0);
        world.undo();
        report.notes
    };
    let without = |count: usize| format!("Names that were left out because the param has no row for them: {count}.");
    let missing = "IDs that the param doesn't have: 1.".to_owned();
    let json = r#"{"Name":"BehaviorParam","Entries":[{"ID":5,"Entries":["a","b","","c"]},{"ID":999,"Entries":["x"]},{"ID":5,"Entries":["d"]}]}"#;
    assert_eq!(notes("Json", "BehaviorParam.json", json), [missing.clone(), without(3)]);
    let ids = world.names("BehaviorParam");
    let ids = ids.iter().map(|row| row.split_once(':').unwrap().0.trim_start_matches('-'));
    let mut lines: Vec<_> = ids.map(|id| format!("{id} name")).collect();
    lines.extend(["7 more", "8", "", "9 most"].map(str::to_owned));
    let found = notes("Text", "BehaviorParam.txt", &lines.join("\n"));
    assert_eq!(found[0], without(2), "{rows} rows: {found:?}");
    world.set(|settings| settings.param_editor.Param_Import_Delimiter = ",".to_owned());
    assert_eq!(notes("Csv", "names.csv", "5,a\n5,b\n5,c\n999,x\n999,y\n"), [missing, without(2)]);
    assert_eq!(notes("Csv", "names.csv", "5,a\n"), [""; 0]);
}

/// C# changes all rows with the ID, and breaks names with `;` or `:`.
#[test]
fn names_of_rows_are_edited() {
    let world = World::sekiro();
    let rows: Vec<_> = [5, 1, 6].map(|row| world.row(RESOURCES, row)).into();
    let edited = |adjust_by: Adjust| {
        world
            .edit(|project| {
                let action = adjust(project, &rows, &adjust_by)?.unwrap();
                Ok(assert_undo(project, HISTORY, Box::new(action), snapshot))
            })
            .unwrap();
        let names = world.names(RESOURCES);
        assert_eq!(names[4], "100:a, b", "another row with the ID");
        world.undo();
        [1, 5, 6].map(|row| names[row].split_once(':').unwrap().1.to_owned())
    };
    let text = || "é:".to_owned();
    assert_eq!(edited(Adjust::Clear), ["", "", ""]);
    assert_eq!(edited(Adjust::Prepend { text: text() }), ["é:", "é:semi;colon", "é:say \"hi\""]);
    assert_eq!(edited(Adjust::Append { text: text() }), ["é:", "semi;coloné:", "say \"hi\"é:"]);
    assert_eq!(edited(Adjust::Remove { text: "i".to_owned() }), ["", "sem;colon", "say \"h\""]);
    assert_eq!(edited(Adjust::Insert { text: text(), at: 4 }), ["é:", "semié:;colon", "say é:\"hi\""]);
    assert_eq!(edited(Adjust::Insert { text: text(), at: 99 }), ["é:", "semi;coloné:", "say \"hi\"é:"]);

    let texts = ["semi".to_owned(), String::new(), "; ".to_owned(), "say".to_owned()];
    world
        .edit(|project| {
            let action = replace(project, &rows, &texts, "; ")?.unwrap();
            Ok(assert_undo(project, HISTORY, Box::new(action), snapshot))
        })
        .unwrap();
    assert_eq!(world.names(RESOURCES)[4..7], ["100:a, b", "100:; ;colon", "100:;  \"hi\""]);
    world.undo();

    // As commands, for the rows that are selected or given
    world.select(RESOURCES, &[5]);
    let adjust = |rows: Json, adjust: Json| {
        world.call::<Json>("param/names/adjust", json!({ "view": 0, "rows": rows, "adjust": adjust })).unwrap()
    };
    assert!(!adjust(Json::Null, json!({ "kind": "Append", "text": "!" })).is_null());
    assert!(!adjust(json!([world.row(RESOURCES, 6)]), json!({ "kind": "Clear" })).is_null());
    assert_eq!(world.names(RESOURCES)[4..7], ["100:a, b", "100:semi;colon!", "100:"]);
    for nothing in [
        json!({ "kind": "Append", "text": "" }),
        json!({ "kind": "Remove", "text": "" }),
        json!({ "kind": "Remove", "text": "zz" }),
    ] {
        assert!(adjust(Json::Null, nothing).is_null());
    }
    let args = json!({ "view": 0, "rows": null, "texts": ["!", "semi"], "by": "?" });
    assert!(!world.call::<Json>("param/names/replace", args).unwrap().is_null());
    assert_eq!(world.names(RESOURCES)[5], "100:?;colon?");
    assert!(world.undo() && world.undo() && world.undo() && !world.undo());

    // A name that is only shown, while it is typed, isn't the old one
    let start = world.state();
    let live = |project: &mut Project| {
        let action = ed_param::data_transfer::adjust(project, &rows, &Adjust::Append { text: "typed".to_owned() })?;
        project.live(HISTORY, Box::new(action.unwrap()))
    };
    world.edit(live).unwrap();
    adjust(Json::Null, json!({ "kind": "Append", "text": "!" }));
    assert_eq!(world.names(RESOURCES)[5], "100:semi;colon!");
    assert!(world.undo() && !world.undo());
    assert!(world.state() == start);
}

#[test]
fn names_from_aliases() {
    let world = World::sekiro();
    // The alias is called f000000001
    world.import(RESOURCES, "ID,SfxIdOnMap,Name\n0,1,\n1,1,x\n2,2,y\n").unwrap();
    let rows: Vec<_> = (0..3).map(|row| world.row(RESOURCES, row)).collect();
    let named = |prefix: Option<&str>| {
        let report = world
            .edit(|project| {
                let (action, report) = names_from_alias(project, &rows, "SfxIdOnMap", prefix)?;
                assert_undo(project, HISTORY, Box::new(action.unwrap()), snapshot);
                Ok(report)
            })
            .unwrap();
        assert_eq!((report.changed, report.notes), (2, vec!["Rows whose value has no alias: 1.".to_owned()]));
        let names = world.names(RESOURCES)[..3].to_vec();
        world.undo();
        names
    };
    assert_eq!(named(None), ["0:Example", "1:Example", "2:y"]);
    assert_eq!(named(Some(" - ")), ["0:Example", "1:x - Example", "2:y"]);

    world.select(RESOURCES, &[0]);
    let call = |field: &str| {
        world.call::<Report>(
            "param/names/from-alias",
            json!({ "view": 0, "rows": null, "field": field, "append": true, "prefix": "+" }),
        )
    };
    assert_eq!(call("SfxIdOnMap").unwrap().message, "Changed 1 names.");
    assert!(call("ItemID").unwrap_err().message.contains("aliases"));
    assert!(call("nothing").is_err());
    // A row that was deleted while the dialog was open
    let args = json!({ "view": 0, "rows": [u32::MAX], "field": "SfxIdOnMap", "append": true, "prefix": "" });
    let report: Report = world.call("param/names/from-alias", args).unwrap();
    assert_eq!((report.message.as_str(), report.changed), ("Changed 0 names.", 0));
}

#[test]
fn panels() {
    let world = World::sekiro();
    let panel = |name: &str| world.call::<Json>(&format!("param/{name}/panel"), json!({ "view": 0 })).unwrap();
    assert_eq!((&panel("csv")["param"], &panel("names")["param"]), (&Json::Null, &Json::Null));
    world.select(RESOURCES, &[1, 2]);
    let csv = panel("csv");
    assert_eq!(
        (&csv["paramName"], &csv["rows"], &csv["modified"], &csv["selected"]),
        (&json!(RESOURCES), &json!(14), &json!(2), &json!(2))
    );
    assert_eq!(csv["fields"].as_array().unwrap().len(), 12);
    assert_eq!(csv["fields"][3]["path"], "ItemID");
    let names = panel("names");
    let language = |name: &str| json!({ "name": name, "label": name });
    assert_eq!(names["languages"], json!([language("English"), language("Japanese")]));
    let fields: Vec<_> = names["aliasFields"].as_array().unwrap().iter().map(|field| &field["path"]).collect();
    assert_eq!(fields, ["SfxIdOnMap", "SfxIdFlying", "SfxIdOnHit"]);
}
