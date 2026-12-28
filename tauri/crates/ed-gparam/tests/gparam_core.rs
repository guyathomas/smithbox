//! `tests/fixtures/gparam_core` is made by `parity-app/Generators/ScriptGparamCore.cs`: what C# makes of small files.

#[path = "../../sb-project/tests/common/game_data.rs"]
mod game_data;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_gparam::gparam_core::*;
use sb_containers::bhd5::{self, FileHeader};
use sb_containers::{oodle, Bhd5, BhdDictionary, BinderFile, Bnd4, DcxType};
use sb_contract::*;
use sb_edit::testing::assert_undo;
use sb_edit::*;
use sb_io::{Color, SoulsFile, Vector2, Vector3, Vector4};
use sb_project::project_model::{FileEntry, ProjectModel};
use sb_project::vfs::{english, OpenOptions, ProjectFiles, VfsPath};
use sb_scripts::gparam::{self, Gparam, GparamVersion, UnkParamExtra};
use sb_settings::Settings;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value as Json;

const HISTORY: HistoryId = HistoryId { editor: "gparam", view: 0 };
const OTHER_VIEW: HistoryId = HistoryId { editor: "gparam", view: 1 };

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gparam_core").join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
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

fn gparam_of(text: &str) -> Gparam {
    Gparam::from_bytes(&from_base64(text)).unwrap()
}

/// `Vector2 1065353216 0`: the type, and its numbers, those of floats as bits.
fn value_of(text: &str) -> Value {
    let (kind, rest) = text.split_once(' ').unwrap();
    if kind == "String" {
        return Value::String(rest.to_owned());
    }
    let numbers: Vec<i128> = rest.split(' ').map(|number| number.parse().unwrap()).collect();
    let float = |index: usize| f32::from_bits(numbers[index] as u32);
    let byte = |index: usize| numbers[index] as u8;
    match kind {
        "Sbyte" => Value::Sbyte(numbers[0] as i8),
        "Short" => Value::Short(numbers[0] as i16),
        "Int" => Value::Int(numbers[0] as i32),
        "Long" => Value::Long(numbers[0] as i64),
        "Byte" => Value::Byte(byte(0)),
        "Ushort" => Value::Ushort(numbers[0] as u16),
        "Uint" => Value::Uint(numbers[0] as u32),
        "Ulong" => Value::Ulong(numbers[0] as u64),
        "Float" => Value::Float(float(0)),
        "Double" => Value::Double(f64::from_bits(numbers[0] as u64)),
        "Bool" => Value::Bool(numbers[0] == 1),
        "Vector2" => Value::Vec2(Vector2::new(float(0), float(1))),
        "Vector3" => Value::Vec3(Vector3::new(float(0), float(1), float(2))),
        "Vector4" => Value::Vec4(Vector4::new(float(0), float(1), float(2), float(3))),
        "Color" => Value::Color(Color { r: byte(0), g: byte(1), b: byte(2), a: byte(3) }),
        _ => panic!("{kind}"),
    }
}

/// The ID, the bits of the time, and the value.
fn row_of(text: &Json) -> ValueRow {
    let mut parts = text.as_str().unwrap().splitn(3, ' ');
    let mut next = || parts.next().unwrap();
    let id = next().parse().unwrap();
    let time_of_day = f32::from_bits(next().parse().unwrap());
    ValueRow { id, time_of_day, value: value_of(next()) }
}

fn rows_of(rows: &Json) -> Vec<ValueRow> {
    rows.as_array().unwrap().iter().map(row_of).collect()
}

/// A file that the game has.
fn path_of(game: ProjectType) -> &'static str {
    match game {
        ProjectType::DS2 | ProjectType::DS2S => "filter/filter_m10_02_00_00.fltparam",
        _ => "param/drawparam/default.gparam.dcx",
    }
}

fn game_of(name: &str) -> ProjectType {
    ProjectType::GAMES.into_iter().find(|game| game.folder() == name).unwrap()
}

/// A project in a folder of its own, with the editor loaded.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    /// The files begin with `game/` or `project/`.
    fn new(game: ProjectType, files: &[(&str, &[u8])]) -> Self {
        Self::with(game, files, |_| {})
    }

    fn with(game: ProjectType, files: &[(&str, &[u8])], settings: impl FnOnce(&mut Settings)) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("gparam-core-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for part in ["game", "project"] {
            fs::create_dir_all(folder.join(part)).unwrap();
        }
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), data).unwrap();
        }
        let game_folder = folder.join("game");
        Self::in_folder(game, folder, &game_folder, settings)
    }

    /// Only `folder` is written to, and it is removed at the end.
    fn in_folder(game: ProjectType, folder: PathBuf, game_folder: &Path, settings: impl FnOnce(&mut Settings)) -> Self {
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        ed_gparam::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        // For the texts, too
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        host.shared.update::<Settings, _>(settings);
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: game_folder.display().to_string(),
            enable_gparam_editor: true,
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
        let world = Self { host, id, folder };
        GparamEditor.load(&world.cx()).unwrap();
        world
    }

    /// With one file, of the game.
    fn of(game: ProjectType, gparam: &Gparam) -> (Self, DocId) {
        let path = path_of(game);
        let world = Self::new(game, &[(&format!("game/{path}"), &gparam.to_bytes().unwrap())]);
        let doc = world.open(path);
        (world, doc)
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn open(&self, path: &str) -> DocId {
        open(&self.cx(), &VfsPath::new(path).unwrap()).unwrap()
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &GparamFiles) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<GparamFiles>()?))).unwrap()
    }

    fn doc<R>(&self, doc: DocId, read: impl FnOnce(&GparamDoc) -> R) -> R {
        self.read(|_, files| read(files.doc(doc).unwrap()))
    }

    fn gparam(&self, doc: DocId) -> Gparam {
        self.doc(doc, GparamDoc::to_gparam)
    }

    /// `None` when there is nothing to do.
    fn run(&self, history: HistoryId, make: impl FnOnce(&Project) -> Result<Option<GparamEdit>>) -> Option<Changes> {
        self.edit(|project| {
            let Some(edit) = make(project)? else { return Ok(None) };
            project.execute(history, Box::new(edit)).map(Some)
        })
    }

    fn undo(&self, history: HistoryId) {
        self.edit(|project| project.undo(history)).unwrap();
    }

    fn redo(&self, history: HistoryId) {
        self.edit(|project| project.redo(history)).unwrap();
    }

    /// The IDs that the game uses, of each group.
    fn lists(&self, doc: DocId) -> Vec<Vec<i32>> {
        self.gparam(doc).unk_param_extras.into_iter().map(|extra| extra.ids).collect()
    }

    fn unsaved(&self) -> Vec<String> {
        self.read(|project, _| GparamEditor.unsaved(project).into_iter().map(|file| file.name).collect())
    }

    fn save(&self) -> SaveReport {
        GparamEditor.save(&self.cx(), SaveScope::All).unwrap()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Everything in a file with its ids.
#[derive(Debug, Clone, PartialEq)]
struct Snapshot {
    gparam: Gparam,
    /// For 0 and -0, which are equal otherwise.
    bytes: Vec<u8>,
    ids: Vec<u32>,
}

fn snapshot(doc: &GparamDoc) -> Snapshot {
    let mut ids = Vec::new();
    for group in doc.groups() {
        ids.push(*group);
        for field in &doc.group(*group).unwrap().fields {
            ids.push(*field);
            ids.extend(doc.rows(*field).map(|(row, _)| row));
        }
    }
    let gparam = doc.to_gparam();
    Snapshot { bytes: gparam.to_bytes().unwrap(), gparam, ids }
}

fn snapshot_of(project: &Project, doc: DocId) -> Snapshot {
    snapshot(project.parts.get::<GparamFiles>().unwrap().doc(doc).unwrap())
}

/// The edit that the generator describes.
fn edit_of(project: &Project, id: DocId, edit: &Json) -> Result<Option<GparamEdit>> {
    let doc = project.parts.get::<GparamFiles>()?.doc(id).unwrap();
    let indices = |json: &Json| -> Vec<usize> {
        json.as_array().unwrap().iter().map(|index| index.as_u64().unwrap() as usize).collect()
    };
    let index = |json: &Json| json.as_u64().map(|index| index as usize);
    let group = |place: &[usize]| doc.groups()[place[0]];
    let field = |place: &[usize]| doc.group(group(place)).unwrap().fields[place[1]];
    let row = |place: &[usize], index: usize| doc.rows(field(place)).nth(index).unwrap().0;
    let rows = |place: &[usize]| -> Vec<u32> {
        indices(&edit["Indices"]).into_iter().map(|index| row(place, index)).collect()
    };
    let place = edit.get("Place").map(indices).unwrap_or_default();
    let number = |key: &str| edit[key].as_i64().unwrap() as i32;
    let time = || f32::from_bits(edit["Time"].as_u64().unwrap() as u32);
    match edit["Kind"].as_str().unwrap() {
        "AddGroups" => {
            let groups: Vec<GroupAnnotation> = serde_json::from_value(edit["Groups"].clone())?;
            GparamEdit::add_groups(project, id, &groups.iter().collect::<Vec<_>>())
        }
        "AddFields" => {
            let fields: Vec<FieldAnnotation> = serde_json::from_value(edit["Fields"].clone())?;
            GparamEdit::add_fields(project, group(&place), &fields.iter().collect::<Vec<_>>())
        }
        "AddRows" => GparamEdit::add_rows(project, field(&place), rows_of(&edit["Rows"])),
        "DuplicateBy" => {
            GparamEdit::duplicate_rows(project, field(&place), &rows(&place), CopyTo::Offset(number("Offset")))
        }
        "DuplicateTo" => {
            let time_of_day = edit["Time"].as_u64().map(|_| time());
            GparamEdit::duplicate_rows(
                project,
                field(&place),
                &rows(&place),
                CopyTo::Id { id: number("Id"), time_of_day },
            )
        }
        "DeleteGroups" => {
            let groups: Vec<_> = indices(&edit["Indices"]).into_iter().map(|index| doc.groups()[index]).collect();
            GparamEdit::delete_groups(project, &groups)
        }
        "DeleteFields" => {
            let fields = indices(&edit["Indices"]).into_iter().map(|index| field(&[place[0], index]));
            GparamEdit::delete_fields(project, &fields.collect::<Vec<_>>())
        }
        "DeleteRows" => GparamEdit::delete_rows(project, &rows(&place)),
        "SetValues" => {
            let change = change_of(edit["Change"].as_str().unwrap());
            GparamEdit::set_values(project, &rows(&place), &value_of(edit["Value"].as_str().unwrap()), change)
        }
        "SetIds" => GparamEdit::set_ids(project, &rows(&place), number("Id")),
        "SetTimes" => GparamEdit::set_times(project, &rows(&place), time()),
        "SetRows" => {
            let sets = edit["Rows"].as_array().unwrap().iter().map(|set| {
                let place = indices(&set["Place"]);
                (row(&place, place[2]), row_of(&set["Row"]))
            });
            GparamEdit::set_rows(project, sets.collect())
        }
        "ImportRow" => {
            let target = index(&edit["Target"]).map(|index| row(&place, index));
            let to = match (edit["How"].as_str().unwrap(), target) {
                ("End", None) => RowPlace::End,
                ("Over", Some(target)) => RowPlace::Over(target),
                ("After", Some(target)) => RowPlace::After(target),
                ("Before", Some(target)) => RowPlace::Before(target),
                other => panic!("{other:?}"),
            };
            GparamEdit::import_row(project, field(&place), row_of(&edit["Row"]), to)
        }
        "ReplaceRows" => GparamEdit::replace_rows_by_id(project, field(&place), rows_of(&edit["Rows"])),
        "ImportField" => {
            let new = gparam_of(edit["Field"].as_str().unwrap()).params.remove(0).fields.remove(0);
            let replaced = index(&edit["Replace"]).map(|index| field(&[place[0], index]));
            GparamEdit::import_field(project, group(&place), new, replaced)
        }
        "ImportGroup" => {
            let new = gparam_of(edit["Group"].as_str().unwrap()).params.remove(0);
            GparamEdit::import_group(project, id, new, index(&edit["Replace"]).map(|index| doc.groups()[index]))
        }
        "ImportFile" => GparamEdit::import_file(project, id, gparam_of(edit["File"].as_str().unwrap())),
        kind => panic!("{kind}"),
    }
}

fn change_of(name: &str) -> Change {
    match name {
        "Set" => Change::Set,
        "Addition" => Change::Add,
        "Subtraction" => Change::Subtract,
        "Multiplication" => Change::Multiply,
        _ => panic!("{name}"),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Run {
    seed: u32,
    game: String,
    start: String,
    steps: Vec<RunStep>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RunStep {
    edit: Json,
    done: bool,
    /// `None` when the file is as before.
    after: Option<String>,
}

#[test]
fn edits_as_in_csharp() {
    for run in fixture::<Vec<Run>>("edits.json") {
        let start = from_base64(&run.start);
        let path = path_of(game_of(&run.game));
        let world = World::new(game_of(&run.game), &[(&format!("game/{path}"), &start)]);
        let doc = world.open(path);
        let bytes = || world.gparam(doc).to_bytes().unwrap();
        assert!(bytes() == start, "run {}", run.seed);
        // An undo has to leave the marks as they were
        world.edit(|project| {
            project.mark_unsaved(doc);
            Ok(())
        });
        let mut states = vec![start];
        for (index, step) in run.steps.iter().enumerate() {
            let what = format!("run {}, step {index}: {}", run.seed, step.edit["Kind"]);
            let is_done = world.edit(|project| {
                let edit = edit_of(project, doc, &step.edit)?;
                let is_there = edit.is_some();
                if let Some(edit) = edit.filter(|_| step.after.is_some()) {
                    assert_undo(project, HISTORY, Box::new(edit), |project| snapshot_of(project, doc));
                }
                Ok(is_there)
            });
            if let Some(after) = &step.after {
                assert!(is_done && step.done, "{what}: {}", step.edit);
                states.push(from_base64(after));
            } else if !step.done {
                assert!(!is_done, "{what}: {}", step.edit);
            }
            let expected = states.last().unwrap();
            if bytes() != *expected {
                let expected = Gparam::from_bytes(expected).unwrap();
                panic!("{what}: {}\n{:#?}\n\nC#:\n{expected:#?}", step.edit, world.gparam(doc));
            }
        }
        for state in states.iter().rev().skip(1) {
            world.undo(HISTORY);
            assert!(bytes() == *state, "run {}", run.seed);
        }
        for state in &states[1..] {
            world.redo(HISTORY);
            assert!(bytes() == *state, "run {}", run.seed);
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Values {
    changes: Vec<ValueChange>,
    equal: Vec<Pair>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ValueChange {
    old: String,
    incoming: String,
    /// Set, add, subtract, multiply. `None` when C# throws.
    results: Vec<Option<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Pair {
    a: String,
    b: String,
    equal: bool,
    in_set: bool,
}

#[test]
fn values_as_in_csharp() {
    let values: Values = fixture("values.json");
    let mut olds: Vec<_> = values.changes.iter().map(|change| value_of(&change.old)).collect();
    olds.dedup();
    let row = |value: &Value| ValueRow { id: 0, time_of_day: 0.0, value: value.clone() };
    let fields: Vec<_> = olds.iter().map(|value| field(&format!("{:?}", value.value_type()), &[row(value)])).collect();
    let (world, doc) = World::of(ProjectType::ER, &gparam(GparamVersion::V5, vec![group("a", fields)]));
    let rows: Vec<u32> = world.doc(doc, |doc| {
        let fields = &doc.group(doc.groups()[0]).unwrap().fields;
        fields.iter().map(|field| doc.rows(*field).next().unwrap().0).collect()
    });
    assert_eq!(olds.len(), ValueType::ALL.len());
    for change in &values.changes {
        let old = value_of(&change.old);
        let row = rows[olds.iter().position(|other| *other == old).unwrap()];
        let incoming = value_of(&change.incoming);
        for (how, expected) in
            [Change::Set, Change::Add, Change::Subtract, Change::Multiply].into_iter().zip(&change.results)
        {
            let what = format!("{} {how:?} {}", change.old, change.incoming);
            world.edit(|project| {
                let edit = GparamEdit::set_values(project, &[row], &incoming, how);
                let Some(expected) = expected else {
                    assert_eq!(edit.unwrap_err().code, ErrorCode::Invalid, "{what}");
                    return Ok(());
                };
                let expected = value_of(expected);
                let edit = edit.unwrap();
                assert_eq!(edit.is_none(), expected.is_identical(&old), "{what}");
                if let Some(edit) = edit {
                    project.live(HISTORY, Box::new(edit))?;
                    let new = project.parts.get::<GparamFiles>()?.doc(doc).unwrap().row(row).unwrap().value.clone();
                    // Which NaN it is depends on the processor
                    assert!(new.is_identical(&expected) || new.is_same(&expected) && is_nan(&new), "{what}: {new:?}");
                    project.take_back()?;
                }
                Ok(())
            });
        }
    }
    for pair in &values.equal {
        let is_same = value_of(&pair.a).is_same(&value_of(&pair.b));
        assert_eq!((is_same, is_same), (pair.equal, pair.in_set), "{} and {}", pair.a, pair.b);
    }
}

fn is_nan(value: &Value) -> bool {
    match value {
        Value::Float(value) => value.is_nan(),
        Value::Double(value) => value.is_nan(),
        Value::Vec4(value) => [value.x, value.y, value.z, value.w].iter().any(|part| part.is_nan()),
        _ => false,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Compared {
    vanilla: String,
    file: String,
    statuses: Vec<GroupStatus>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GroupStatus {
    group: String,
    fields: Vec<String>,
}

#[test]
fn comparison_with_the_game_as_in_csharp() {
    let mut seen = Vec::new();
    for case in fixture::<Vec<Compared>>("statuses.json") {
        let path = path_of(ProjectType::ER);
        let (vanilla, file) = (from_base64(&case.vanilla), from_base64(&case.file));
        let world =
            World::new(ProjectType::ER, &[(&format!("game/{path}"), &vanilla), (&format!("project/{path}"), &file)]);
        let doc = world.open(path);
        world.doc(doc, |doc| {
            assert_eq!(doc.groups().len(), case.statuses.len());
            for (group, expected) in doc.groups().iter().zip(&case.statuses) {
                assert_eq!(format!("{:?}", doc.status(*group)), expected.group);
                let fields = &doc.group(*group).unwrap().fields;
                let fields: Vec<_> = fields.iter().map(|field| format!("{:?}", doc.status(*field))).collect();
                assert_eq!(fields, expected.fields);
                seen.push(expected.group.clone());
                seen.extend(fields);
            }
        });
    }
    for status in ["Added", "Modified", "Unchanged"] {
        assert!(seen.iter().any(|seen| seen == status), "{status}");
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Texts {
    groups: Vec<String>,
    obsolete: usize,
    group_texts: String,
    field_count: usize,
    field_texts: String,
    languages: Vec<String>,
    other_language: usize,
    enums: Vec<String>,
}

fn hash(texts: &[String]) -> String {
    let bytes = texts.iter().flat_map(|text| text.bytes());
    let hash =
        bytes.fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

#[test]
fn annotations_as_in_csharp() {
    let words = sb_settings::Localization::default();
    for (game, expected) in fixture::<BTreeMap<String, Texts>>("annotations.json") {
        let annotations = GparamAnnotations::load(game_of(&game), &words);
        let groups = annotations.groups("English");
        assert_eq!(
            groups.iter().map(|group| &group.id).collect::<Vec<_>>(),
            expected.groups.iter().collect::<Vec<_>>()
        );
        assert_eq!(groups.iter().filter(|group| group.is_obsolete).count(), expected.obsolete);

        let mut keys: Vec<_> = groups.iter().flat_map(|group| [group.id.clone(), format!("x{} y", group.id)]).collect();
        keys.push("no such group".to_owned());
        let texts: Vec<_> = keys
            .iter()
            .map(|key| {
                let description = annotations.group("English", key).map_or("", |group| &group.description);
                format!("{key}|{}|{description}\n", annotations.group_name("English", key))
            })
            .collect();
        assert_eq!(hash(&texts), expected.group_texts, "{game}");

        let mut texts = Vec::new();
        for group in groups {
            let mut keys: Vec<_> = group.fields.iter().map(|field| field.id.clone()).collect();
            let first = keys.first().cloned().unwrap_or_default() + "2";
            keys.extend(["no such field".to_owned(), first]);
            for key in keys {
                let field = annotations.field("English", &group.id, &key).cloned().unwrap_or_default();
                let name = annotations.field_name("English", &group.id, &key);
                let FieldAnnotation { description, r#enum, is_boolean, r#type, .. } = field;
                let (id, is_boolean) = (&group.id, u8::from(is_boolean));
                texts.push(format!("{id}|{key}|{name}|{description}|{enum}|{is_boolean}|{type}\n"));
            }
        }
        assert_eq!((texts.len(), hash(&texts)), (expected.field_count, expected.field_texts), "{game}");

        assert_eq!(
            annotations.languages().map(|language| &language.name).collect::<Vec<_>>(),
            expected.languages.iter().collect::<Vec<_>>()
        );
        assert_eq!(annotations.groups("Test Language").len(), expected.other_language);
        assert!(annotations.groups("Klingon").is_empty());
        assert_eq!(annotations.field_name("Klingon", &expected.groups[0], "key"), "key");
        let mut enums: Vec<_> = annotations.enums().iter().collect();
        enums.sort_by(|a, b| a.key.cmp(&b.key));
        let enums = enums.into_iter().map(|one| {
            let options: Vec<_> =
                one.options.iter().map(|option| format!("{}|{}\n", option.key, option.name("English"))).collect();
            format!("{}|{}|{}|{}", one.key, one.name("English"), options.len(), hash(&options))
        });
        assert_eq!(enums.collect::<Vec<_>>(), expected.enums, "{game}");
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SavedFile {
    game: String,
    path: String,
    data: String,
    /// The GPARAM in it.
    loaded: String,
    is_dirty: bool,
    is_dirty_after_save: bool,
    /// After the first field of the first group was deleted.
    saved: String,
}

/// The compressions differ between C# and this program.
fn plain(data: &[u8]) -> (DcxType, Vec<u8>) {
    if !sb_containers::is_dcx(data) {
        return (DcxType::None, data.to_vec());
    }
    let (plain, compression) = sb_containers::decompress(data).unwrap();
    (compression, plain)
}

#[test]
fn loading_and_saving_as_in_csharp() {
    for file in fixture::<Vec<SavedFile>>("files.json") {
        let world = World::new(game_of(&file.game), &[(&format!("game/{}", file.path), &from_base64(&file.data))]);
        let doc = world.open(&file.path);
        assert_eq!(world.open(&file.path), doc);
        let expected = gparam_of(&file.loaded);
        assert_eq!(world.gparam(doc), expected, "{}", file.path);
        world.read(|project, _| {
            // Those that aren't open are read in the same way
            let entry = list(project).unwrap().iter().find(|entry| entry.path == VfsPath::new(&file.path).unwrap());
            assert_eq!(Reader::new(project).unwrap().read(entry.unwrap()).unwrap(), expected);
        });
        assert!(world.unsaved().is_empty());
        assert_eq!(world.save(), SaveReport::default());

        let field = world.doc(doc, |doc| doc.group(doc.groups()[0]).unwrap().fields[0]);
        world.run(HISTORY, |project| GparamEdit::delete_fields(project, &[field])).unwrap();
        assert_eq!(!world.unsaved().is_empty(), file.is_dirty);
        let report = world.save();
        assert!(report.failed.is_empty() && report.warnings.is_empty(), "{report:?}");
        assert_eq!(report.saved, [format!("/{}", file.path)]);
        assert_eq!(!world.unsaved().is_empty(), file.is_dirty_after_save);
        let saved = fs::read(world.folder.join("project").join(&file.path)).unwrap();
        assert!(plain(&saved) == plain(&from_base64(&file.saved)), "{}", file.path);

        // The game's file is what an undo and another save write to the project
        world.undo(HISTORY);
        assert_eq!(world.unsaved().len(), 1);
        world.save();
        let saved = fs::read(world.folder.join("project").join(&file.path)).unwrap();
        let game = from_base64(&file.data);
        assert_eq!(plain(&saved).0, plain(&game).0);
        world.edit(|project| close(project, doc));
        let again = world.open(&file.path);
        assert_ne!(again, doc);
        assert_eq!(world.gparam(again), expected);
    }
}

// ---- What C# doesn't do, or does otherwise

fn field(key: &str, rows: &[ValueRow]) -> gparam::Field {
    let mut field = gparam::Field::new(key, format!("{key} name"), gparam::FieldValues::Float(Vec::new()));
    macro_rules! fill {
        ($($name:ident)*) => {
            field.values = match rows.first().map_or(ValueType::Float, |row| row.value.value_type()) {
                $(ValueType::$name => gparam::FieldValues::$name(rows.iter().filter_map(|row| match &row.value {
                    Value::$name(value) => {
                        Some(gparam::FieldValue { id: row.id, time_of_day: row.time_of_day, value: value.clone() })
                    }
                    _ => None,
                }).collect()),)*
            }
        };
    }
    fill!(Sbyte Short Int Long Byte Ushort Uint Ulong Float Double Bool Vec2 Vec3 Vec4 Color String);
    field.sync_capacity();
    field
}

fn group(key: &str, fields: Vec<gparam::Field>) -> gparam::Param {
    gparam::Param { fields, key: key.to_owned(), name: format!("{key} name"), comments: Vec::new() }
}

/// With all IDs in the lists.
fn gparam(version: GparamVersion, params: Vec<gparam::Param>) -> Gparam {
    let mut new = Gparam::new(version);
    new.wide_strings = true;
    new.params = params;
    new
}

fn float(id: i32, time_of_day: f32, value: f32) -> ValueRow {
    ValueRow { id, time_of_day, value: Value::Float(value) }
}

/// Group `a` with the fields `x` and `y`, and group `b` with `z`.
fn sample(version: GparamVersion) -> Gparam {
    let time = |time: f32| if version >= GparamVersion::V5 { time } else { 0.0 };
    let rows = [float(0, 0.0, 1.0), float(1, 0.0, 2.0), float(2, time(6.0), 3.0)];
    let mut sample = gparam(
        version,
        vec![group("a", vec![field("x", &rows), field("y", &rows[..1])]), group("b", vec![field("z", &rows)])],
    );
    let extra = |group_index, ids: &[i32]| UnkParamExtra { group_index, ids: ids.to_vec(), unk0c: 0 };
    sample.unk_param_extras = vec![extra(0, &[1, 0]), extra(1, &[0, 1, 2])];
    sample
}

/// The ids of a group, its fields, and their rows.
fn ids(world: &World, doc: DocId, group: usize) -> (u32, Vec<(u32, Vec<u32>)>) {
    world.doc(doc, |doc| {
        let id = doc.groups()[group];
        let fields = doc.group(id).unwrap().fields.iter();
        (id, fields.map(|field| (*field, doc.rows(*field).map(|(row, _)| row).collect())).collect())
    })
}

#[test]
fn ids_find_only_what_is_in_the_file() {
    let (world, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let (group, fields) = ids(&world, doc, 0);
    let (field, rows) = &fields[0];
    world.read(|_, files| {
        for id in [group, *field, rows[1]] {
            assert_eq!(files.doc_of(id).unwrap().id, doc);
        }
        let doc = files.doc(doc).unwrap();
        assert_eq!((doc.field(*field).unwrap().group, doc.field_of(rows[1])), (group, Some(*field)));
        assert_eq!((doc.row(*field), doc.group(rows[0]), doc.field(group)), (None, None, None));
    });
    let changes = world.run(HISTORY, |project| GparamEdit::delete_groups(project, &[group])).unwrap();
    assert_eq!((changes.docs, changes.ids, changes.reveal), (vec![doc], ChangedIds::These(vec![group]), None));
    world.doc(doc, |doc| {
        assert_eq!((doc.group(group), doc.field(*field), doc.row(rows[0])), (None, None, None));
        assert_eq!((doc.field_of(rows[0]), doc.rows(*field).count()), (None, 0));
        assert_eq!(doc.status(group), VanillaStatus::None);
    });
    // Nothing is done to what is gone, and nothing can be added to it
    world.edit(|project| {
        let value = Value::Float(9.0);
        assert!(GparamEdit::set_values(project, rows, &value, Change::Set)?.is_none());
        assert!(GparamEdit::set_ids(project, rows, 5)?.is_none());
        assert!(GparamEdit::delete_rows(project, rows)?.is_none());
        assert!(GparamEdit::delete_fields(project, &[*field])?.is_none());
        assert!(GparamEdit::delete_groups(project, &[group])?.is_none());
        let error = GparamEdit::add_rows(project, *field, vec![float(0, 0.0, 0.0)]).unwrap_err();
        assert_eq!(
            (error.code, error.message.as_str()),
            (ErrorCode::NotFound, "This was deleted or closed in the meantime.")
        );
        Ok(())
    });
    world.undo(HISTORY);
    assert_eq!(ids(&world, doc, 0), (group, fields));
    assert_eq!(world.gparam(doc), sample(GparamVersion::V5));
}

#[test]
fn two_views_edit_one_file() {
    let (world, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let (_, fields) = ids(&world, doc, 0);
    let (x, rows) = &fields[0];
    // The other view changes a row that this one then deletes
    let value = Value::Float(9.0);
    world.run(OTHER_VIEW, |project| GparamEdit::set_values(project, &rows[..1], &value, Change::Set)).unwrap();
    world.run(HISTORY, |project| GparamEdit::delete_rows(project, &rows[..1])).unwrap();
    world.undo(OTHER_VIEW);
    world.undo(HISTORY);
    assert_eq!(world.gparam(doc), sample(GparamVersion::V5));

    // An undo of the one, after the other replaced the whole file
    world.run(HISTORY, |project| GparamEdit::delete_fields(project, &[*x])).unwrap();
    let other = sample(GparamVersion::V5);
    let changes = world.run(OTHER_VIEW, |project| GparamEdit::import_file(project, doc, other)).unwrap();
    assert_eq!(changes.ids, ChangedIds::All);
    world.undo(HISTORY);
    assert_eq!(world.gparam(doc), sample(GparamVersion::V5));
    world.undo(OTHER_VIEW);
    assert_eq!(ids(&world, doc, 0).1, fields);
    assert_eq!(world.gparam(doc), sample(GparamVersion::V5));
}

/// The sample's first group has a row with the ID 2 that isn't in its list, so the game ignores it.
#[test]
fn the_lists_of_ids_with_two_views() {
    let start = sample(GparamVersion::V5);
    let world = || {
        let (world, doc) = World::of(ProjectType::ER, &start);
        let (a, b) = (ids(&world, doc, 0).1, ids(&world, doc, 1).1);
        (world, doc, a, b)
    };
    let add = |id| move |project: &Project, field| GparamEdit::add_rows(project, field, vec![float(id, 0.0, 0.0)]);

    // Each adds an ID
    let (w, doc, a, _) = world();
    w.run(HISTORY, |project| add(7)(project, a[0].0)).unwrap();
    w.run(OTHER_VIEW, |project| add(8)(project, a[0].0)).unwrap();
    w.undo(HISTORY);
    assert_eq!(w.lists(doc)[0], [1, 0, 8]);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), start);

    // Both add the same one
    let (w, doc, a, _) = world();
    w.run(HISTORY, |project| add(7)(project, a[0].0)).unwrap();
    w.run(OTHER_VIEW, |project| add(7)(project, a[1].0)).unwrap();
    w.undo(HISTORY);
    assert_eq!(w.lists(doc)[0], [1, 0, 7]);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), start);

    // The row that the game ignores is deleted, and comes back as it was
    let (w, doc, a, b) = world();
    w.run(HISTORY, |project| GparamEdit::delete_rows(project, &a[0].1[2..])).unwrap();
    w.run(OTHER_VIEW, |project| add(8)(project, b[0].0)).unwrap();
    w.undo(HISTORY);
    assert_eq!(w.lists(doc), [vec![1, 0], vec![0, 1, 2, 8]]);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), start);

    // It gets another ID, or its ID gets into the list with a new row
    for edit in [
        &(|project: &Project, rows: &[u32]| GparamEdit::set_ids(project, &rows[2..], 5)) as &dyn Fn(&_, &_) -> _,
        &|project: &Project, _: &[u32]| GparamEdit::add_rows(project, a[1].0, vec![float(2, 6.0, 0.0)]),
    ] {
        let (w, doc, a, _) = world();
        w.run(HISTORY, |project| edit(project, &a[0].1)).unwrap();
        w.run(OTHER_VIEW, |project| add(8)(project, a[1].0)).unwrap();
        w.undo(HISTORY);
        assert_eq!(w.lists(doc)[0], [1, 0, 8]);
    }

    // One in the middle goes, and comes back to its place
    let (w, doc, _, b) = world();
    w.run(HISTORY, |project| GparamEdit::delete_rows(project, &b[0].1[1..2])).unwrap();
    w.run(OTHER_VIEW, |project| add(8)(project, b[0].0)).unwrap();
    assert_eq!(w.lists(doc)[1], [0, 2, 8]);
    w.undo(HISTORY);
    assert_eq!(w.lists(doc)[1], [0, 1, 2, 8]);

    // It is out of the file when the first view takes its change back, or makes it again
    let delete_middle = |project: &Project, b: &[(u32, Vec<u32>)]| GparamEdit::delete_rows(project, &b[0].1[1..2]);
    let sorted = |mut lists: Vec<Vec<i32>>| {
        lists.iter_mut().for_each(|list| list.sort_unstable());
        lists
    };
    let (w, doc, _, b) = world();
    w.run(HISTORY, |project| delete_middle(project, &b)).unwrap();
    w.run(OTHER_VIEW, |project| GparamEdit::delete_fields(project, &[b[0].0])).unwrap();
    w.undo(HISTORY);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc).params, start.params);
    assert_eq!(sorted(w.lists(doc)), [[0, 1].as_slice(), &[0, 1, 2]]);
    let (w, doc, _, b) = world();
    w.run(HISTORY, |project| GparamEdit::set_ids(project, &b[0].1[1..2], 5)).unwrap();
    w.run(OTHER_VIEW, |project| delete_middle(project, &b)).unwrap();
    w.undo(HISTORY);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc).params, start.params);
    assert_eq!(sorted(w.lists(doc))[1], [0, 1, 2]);
    let (w, doc, _, b) = world();
    w.run(HISTORY, |project| GparamEdit::set_ids(project, &b[0].1[1..2], 5)).unwrap();
    w.undo(HISTORY);
    w.run(OTHER_VIEW, |project| delete_middle(project, &b)).unwrap();
    w.redo(HISTORY);
    w.undo(OTHER_VIEW);
    assert_eq!(sorted(w.lists(doc))[1], [0, 2, 5]);

    let (w, doc, a, _) = world();
    w.run(HISTORY, |project| GparamEdit::set_ids(project, &a[0].1[2..], 5)).unwrap();
    w.undo(HISTORY);
    w.run(OTHER_VIEW, |project| GparamEdit::delete_rows(project, &a[0].1[2..])).unwrap();
    w.redo(HISTORY);
    w.undo(OTHER_VIEW);
    assert_eq!(sorted(w.lists(doc))[0], [0, 1, 5]);

    // Both set the ID of one row, as in C#
    let (w, doc, a, _) = world();
    w.run(HISTORY, |project| GparamEdit::set_ids(project, &a[0].1[2..], 5)).unwrap();
    w.run(OTHER_VIEW, |project| GparamEdit::set_ids(project, &a[0].1[2..], 9)).unwrap();
    w.undo(HISTORY);
    assert_eq!(w.gparam(doc), start);
    w.undo(OTHER_VIEW);
    assert_eq!(w.lists(doc)[0], [1, 0, 5]);

    // An ID stays in the list when the row goes that it was put there for
    let (w, doc, a, _) = world();
    w.run(HISTORY, |project| add(2)(project, a[0].0)).unwrap();
    let new = w.doc(doc, |doc| doc.rows(a[0].0).last().unwrap().0);
    w.run(HISTORY, |project| GparamEdit::delete_rows(project, &[new])).unwrap();
    w.run(HISTORY, |project| add(8)(project, a[0].0)).unwrap();
    w.run(OTHER_VIEW, |project| add(9)(project, a[1].0)).unwrap();
    assert_eq!(w.lists(doc)[0], [1, 0, 2, 8, 9]);
    w.undo(HISTORY);
    assert_eq!(w.lists(doc)[0], [1, 0, 2, 9]);

    // Both change something about the ID that the game ignores, in the order in which it is taken back, too
    let add_2 = |field: usize| {
        move |project: &Project, a: &[(u32, Vec<u32>)]| {
            GparamEdit::add_rows(project, a[field].0, vec![float(2, 0.0, 0.0)])
        }
    };
    let delete_ignored = |project: &Project, a: &[(u32, Vec<u32>)]| GparamEdit::delete_rows(project, &a[0].1[2..]);
    type Make<'a> = &'a dyn Fn(&Project, &[(u32, Vec<u32>)]) -> Result<Option<GparamEdit>>;
    let both: [(Make<'_>, Make<'_>); 3] =
        [(&add_2(0), &add_2(1)), (&add_2(0), &delete_ignored), (&delete_ignored, &add_2(1))];
    for (first, second) in both {
        for order in [[HISTORY, OTHER_VIEW], [OTHER_VIEW, HISTORY]] {
            let (w, doc, a, _) = world();
            w.run(HISTORY, |project| first(project, &a)).unwrap();
            w.run(OTHER_VIEW, |project| second(project, &a)).unwrap();
            assert_eq!(w.lists(doc)[0], [1, 0, 2]);
            order.into_iter().for_each(|history| w.undo(history));
            assert_eq!(w.gparam(doc), start);
        }
    }

    // An undo for what isn't in the file, as another view has replaced it with a copy of itself
    let (w, doc, a, _) = world();
    w.run(HISTORY, |project| add(7)(project, a[0].0)).unwrap();
    let copy = w.gparam(doc);
    w.run(OTHER_VIEW, |project| GparamEdit::import_file(project, doc, copy.clone())).unwrap();
    w.undo(HISTORY);
    assert_eq!(w.gparam(doc), copy);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), start);
    // And a redo
    let (w, doc, a, _) = world();
    w.run(HISTORY, |project| add(7)(project, a[0].0)).unwrap();
    w.undo(HISTORY);
    w.run(OTHER_VIEW, |project| GparamEdit::import_file(project, doc, start.clone())).unwrap();
    w.redo(HISTORY);
    assert_eq!(w.gparam(doc), start);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), copy);
    w.undo(HISTORY);
    assert_eq!(w.gparam(doc), start);
}

/// The rows with an ID that an edit brings into the list, or takes out, are changed by the other view.
#[test]
fn a_row_that_the_game_ignores_in_another_view() {
    let mut start = gparam(
        GparamVersion::V5,
        vec![group(
            "a",
            vec![
                field("x", &[float(1, 0.0, 0.0), float(2, 0.0, 0.0), float(3, 0.0, 0.0)]),
                field("y", &[float(1, 0.0, 0.0)]),
            ],
        )],
    );
    start.unk_param_extras = vec![UnkParamExtra { group_index: 0, ids: vec![1, 2], unk0c: 0 }];
    let world = || {
        let (w, doc) = World::of(ProjectType::ER, &start);
        let (_, a) = ids(&w, doc, 0);
        w.run(HISTORY, |project| GparamEdit::add_rows(project, a[1].0, vec![float(3, 0.0, 0.0)])).unwrap();
        assert_eq!(w.lists(doc)[0], [1, 2, 3]);
        let new = w.doc(doc, |doc| doc.rows(a[1].0).last().unwrap().0);
        (w, doc, a[0].1[2], new)
    };

    // It has another ID when the row with the old one comes back
    let (w, doc, ignored, new) = world();
    w.run(HISTORY, |project| GparamEdit::delete_rows(project, &[new])).unwrap();
    w.run(OTHER_VIEW, |project| GparamEdit::set_ids(project, &[ignored], 9)).unwrap();
    assert_eq!(w.lists(doc)[0], [1, 2, 9]);
    w.undo(HISTORY);
    let mut list = w.lists(doc).remove(0);
    list.sort_unstable();
    assert_eq!(list, [1, 2, 3, 9]);
    w.undo(OTHER_VIEW);
    w.undo(HISTORY);
    assert_eq!(w.gparam(doc), start);

    // The ID stays for it when the new row goes, but not after the undo. Another time makes no difference
    let (w, doc, ignored, new) = world();
    w.run(OTHER_VIEW, |project| GparamEdit::delete_rows(project, &[new])).unwrap();
    assert_eq!(w.lists(doc)[0], [1, 2, 3]);
    w.run(OTHER_VIEW, |project| GparamEdit::set_times(project, &[ignored], 5.0)).unwrap();
    w.undo(HISTORY);
    assert_eq!(w.lists(doc)[0], [1, 2]);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), start);
}

/// What a view does to the list of groups or the header belongs to the content that it did it to.
#[test]
fn an_import_in_another_view() {
    let start = sample(GparamVersion::V5);
    let other = || {
        let mut other = gparam(GparamVersion::V5, vec![group("b", Vec::new()), group("c", Vec::new())]);
        other.unk40 = 5.0;
        other
    };
    let import = |project: &Project, doc| GparamEdit::import_file(project, doc, other());
    let keys = |w: &World, doc| w.gparam(doc).params.into_iter().map(|param| param.key).collect::<Vec<_>>();

    let (w, doc) = World::of(ProjectType::ER, &start);
    let (a, _) = ids(&w, doc, 0);
    w.run(HISTORY, |project| GparamEdit::delete_groups(project, &[a])).unwrap();
    w.run(HISTORY, |project| GparamEdit::set_header(project, doc, true, 1.0, 2.0)).unwrap();
    let edited = w.gparam(doc);
    w.run(OTHER_VIEW, |project| import(project, doc)).unwrap();
    let imported = w.gparam(doc);
    (0..2).for_each(|_| w.undo(HISTORY));
    assert_eq!(w.gparam(doc), imported);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), start);
    w.redo(OTHER_VIEW);
    (0..2).for_each(|_| w.redo(HISTORY));
    assert_eq!(w.gparam(doc), imported);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), edited);

    // The import comes back with what was done to it
    let (w, doc) = World::of(ProjectType::ER, &start);
    w.run(HISTORY, |project| import(project, doc)).unwrap();
    let (b, _) = ids(&w, doc, 0);
    w.run(OTHER_VIEW, |project| GparamEdit::delete_groups(project, &[b])).unwrap();
    w.undo(HISTORY);
    assert_eq!(w.gparam(doc), start);
    w.redo(HISTORY);
    assert_eq!(keys(&w, doc), ["c"]);
    w.undo(OTHER_VIEW);
    assert_eq!(keys(&w, doc), ["b", "c"]);

    // A redo replaces what the other view has imported and edited since, and an undo brings that back
    let (w, doc) = World::of(ProjectType::ER, &start);
    w.run(HISTORY, |project| import(project, doc)).unwrap();
    w.undo(HISTORY);
    let two = gparam(GparamVersion::V5, vec![group("two", vec![field("x", &[float(0, 0.0, 0.0)])])]);
    w.run(OTHER_VIEW, |project| GparamEdit::import_file(project, doc, two)).unwrap();
    let (_, fields) = ids(&w, doc, 0);
    w.run(OTHER_VIEW, |project| GparamEdit::set_rows(project, vec![(fields[0].1[0], float(0, 0.0, 42.0))])).unwrap();
    let edited = w.gparam(doc);
    w.redo(HISTORY);
    assert_eq!(keys(&w, doc), ["b", "c"]);
    w.undo(HISTORY);
    assert_eq!(w.gparam(doc), edited);
    (0..2).for_each(|_| w.undo(OTHER_VIEW));
    assert_eq!(w.gparam(doc), start);

    // Also when what it replaced the first time isn't there any more
    let (w, doc) = World::of(ProjectType::ER, &start);
    w.run(OTHER_VIEW, |project| GparamEdit::import_file(project, doc, sample(GparamVersion::V5))).unwrap();
    w.run(HISTORY, |project| import(project, doc)).unwrap();
    w.undo(HISTORY);
    w.undo(OTHER_VIEW);
    w.redo(HISTORY);
    assert_eq!(keys(&w, doc), ["b", "c"]);
    w.undo(HISTORY);
    assert_eq!(w.gparam(doc), start);
}

/// As in C#, an undo gives what the edit found. But a view can always take out what it put in.
#[test]
fn two_views_replace_the_same_field() {
    let (w, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let (a, _) = ids(&w, doc, 0);
    let first = |w: &World| match &w.gparam(doc).params[0].fields[0].values {
        gparam::FieldValues::Float(values) => values[0].value,
        other => panic!("{other:?}"),
    };
    let import = |value| {
        move |project: &Project| GparamEdit::import_field(project, a, field("x", &[float(0, 0.0, value)]), None)
    };
    w.run(HISTORY, import(100.0)).unwrap();
    w.run(OTHER_VIEW, import(200.0)).unwrap();
    w.undo(HISTORY);
    assert_eq!(first(&w), 200.0);
    w.undo(OTHER_VIEW);
    assert_eq!(first(&w), 100.0);
    w.redo(HISTORY);
    assert_eq!(first(&w), 100.0);
    w.undo(HISTORY);
    assert_eq!(w.gparam(doc).params, sample(GparamVersion::V5).params);

    // The same with a group, whose list stays as it is
    let (w, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let new = group("a", vec![field("x", &[float(0, 0.0, 5.0), float(1, 0.0, 5.0)])]);
    w.run(HISTORY, |project| GparamEdit::import_group(project, doc, new, None)).unwrap();
    let (new, _) = ids(&w, doc, 0);
    w.run(OTHER_VIEW, |project| GparamEdit::delete_groups(project, &[new])).unwrap();
    w.undo(HISTORY);
    w.undo(OTHER_VIEW);
    assert_eq!(w.lists(doc)[0], [1, 0]);
    w.redo(HISTORY);
    assert_eq!(w.lists(doc)[0], [1, 0]);
    w.undo(HISTORY);
    assert_eq!(w.gparam(doc).params, sample(GparamVersion::V5).params);

    // And with a new row
    let x = ids(&w, doc, 0).1[0].0;
    let before = w.gparam(doc);
    let added = w.run(HISTORY, |project| GparamEdit::add_rows(project, x, vec![float(7, 0.0, 0.0)])).unwrap();
    let ChangedIds::These(added) = added.ids else { panic!() };
    let row = added.into_iter().max().unwrap();
    w.run(OTHER_VIEW, |project| GparamEdit::delete_rows(project, &[row])).unwrap();
    w.undo(HISTORY);
    w.undo(OTHER_VIEW);
    assert_eq!(w.doc(doc, |doc| doc.rows(x).count()), 4);
    assert!(w.lists(doc)[0].contains(&7));
    w.redo(HISTORY);
    assert_eq!(w.doc(doc, |doc| doc.rows(x).count()), 4);
    w.undo(HISTORY);
    assert_eq!(w.gparam(doc), before);
}

/// The other view's step stays where it is until it has something to act on again.
#[test]
fn a_redo_for_what_another_view_took_back() {
    let (w, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let x = ids(&w, doc, 0).1[0].0;
    w.run(HISTORY, |project| GparamEdit::add_rows(project, x, vec![float(7, 0.0, 0.0)])).unwrap();
    let row = w.doc(doc, |doc| doc.rows(x).last().unwrap().0);
    w.run(OTHER_VIEW, |project| GparamEdit::set_ids(project, &[row], 9)).unwrap();
    let both = w.gparam(doc);
    w.undo(OTHER_VIEW);
    w.undo(HISTORY);
    w.edit(|project| {
        assert_eq!(project.redo(OTHER_VIEW).unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(project.steps(OTHER_VIEW).redo.len(), 1);
        Ok(())
    });
    assert_eq!(w.gparam(doc), sample(GparamVersion::V5));
    w.redo(HISTORY);
    w.redo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), both);

    // The row is known, but its field isn't there
    let (w, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let (a, _) = ids(&w, doc, 0);
    w.run(HISTORY, |project| GparamEdit::import_field(project, a, field("new", &[float(0, 0.0, 0.0)]), None)).unwrap();
    let new = ids(&w, doc, 0).1.last().unwrap().0;
    w.run(HISTORY, |project| GparamEdit::add_rows(project, new, vec![float(7, 0.0, 0.0)])).unwrap();
    let row = w.doc(doc, |doc| doc.rows(new).last().unwrap().0);
    w.undo(HISTORY);
    w.redo(HISTORY);
    let added = w.gparam(doc);
    w.run(OTHER_VIEW, |project| GparamEdit::set_ids(project, &[row], 9)).unwrap();
    let both = w.gparam(doc);
    w.undo(OTHER_VIEW);
    (0..2).for_each(|_| w.undo(HISTORY));
    w.edit(|project| {
        assert_eq!(project.redo(OTHER_VIEW).unwrap_err().code, ErrorCode::NotFound);
        Ok(())
    });
    (0..2).for_each(|_| w.redo(HISTORY));
    w.redo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), both);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), added);
}

#[test]
fn a_group_is_never_in_a_file_twice() {
    let (world, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let new = || group("new", vec![field("x", &[float(0, 0.0, 0.0)])]);
    world.run(HISTORY, |project| GparamEdit::import_group(project, doc, new(), None)).unwrap();
    world.run(OTHER_VIEW, |project| GparamEdit::import_file(project, doc, sample(GparamVersion::V5))).unwrap();
    // It isn't in this file, so that the undo has nothing to do. The next one brings it back, before the redo
    world.undo(HISTORY);
    world.undo(OTHER_VIEW);
    world.redo(HISTORY);
    assert_eq!(world.doc(doc, |doc| doc.groups().len()), 3);
    world.undo(HISTORY);
    world.redo(HISTORY);
    assert_eq!(world.gparam(doc).params.len(), 3);
}

#[test]
fn one_edit_of_two_files() {
    let paths = [path_of(ProjectType::ER), "param/drawparam/cutsceneweatheroverridedefault.gparam.dcx"];
    let start = sample(GparamVersion::V5);
    let data = start.to_bytes().unwrap();
    let files = paths.map(|path| format!("game/{path}"));
    let world = World::new(ProjectType::ER, &[(&files[0], &data), (&files[1], &data)]);
    let docs = paths.map(|path| world.open(path));
    let rows = docs.map(|doc| ids(&world, doc, 0).1[0].1.clone());
    let sorted = |mut docs: Vec<DocId>| {
        docs.sort_unstable_by_key(|doc| doc.0);
        docs
    };

    let changes = world.run(HISTORY, |project| GparamEdit::set_ids(project, &[rows[1][0], rows[0][0]], 9)).unwrap();
    let mut changed = vec![rows[0][0], rows[1][0]];
    changed.sort_unstable();
    assert_eq!((sorted(changes.docs), changes.ids), (docs.to_vec(), ChangedIds::These(changed.clone())));
    assert_eq!(world.unsaved().len(), 2);
    let undone = world.edit(|project| project.undo(HISTORY)).unwrap();
    assert_eq!((sorted(undone.docs), undone.ids), (docs.to_vec(), ChangedIds::These(changed)));
    assert_eq!(docs.map(|doc| world.gparam(doc)), [&start, &start].map(Gparam::clone));

    assert_eq!(world.save().saved.len(), 2);

    // One of the files was read again, or closed, after the edit was made
    let edit = || world.edit(|project| GparamEdit::set_ids(project, &[rows[0][1], rows[1][1]], 9)).unwrap();
    let refused = |edit: GparamEdit| {
        let error = world.host.edit_project(world.id, |project| project.execute(HISTORY, Box::new(edit))).unwrap_err();
        assert_eq!(error.code, ErrorCode::NotFound);
        assert_eq!(world.gparam(docs[0]), start);
        assert!(world.unsaved().is_empty());
    };
    let (first, second) = (edit(), edit());
    reload(&world.cx(), docs[1]).unwrap();
    refused(first);
    assert_eq!(world.gparam(docs[1]), start);
    reload(&world.cx(), docs[0]).unwrap();
    assert!(world.read(|_, files| files.docs().map(|doc| doc.id).eq(docs)), "each keeps its place");
    world.edit(|project| close(project, docs[1]));
    refused(second);
}

#[test]
fn a_file_with_several_lists_for_a_group() {
    let mut start = sample(GparamVersion::V5);
    let more = [(0, vec![5]), (7, vec![6])];
    let more = more.map(|(group_index, ids)| UnkParamExtra { group_index, ids, unk0c: 3 });
    start.unk_param_extras.extend(more);
    let (world, doc) = World::of(ProjectType::ER, &start);
    let (x, rows) = ids(&world, doc, 0).1.remove(0);
    let value = Value::Float(9.0);
    world.run(HISTORY, |project| GparamEdit::set_values(project, &rows, &value, Change::Set)).unwrap();
    assert_eq!(world.gparam(doc).unk_param_extras, start.unk_param_extras);
    // Only a change of IDs makes them anew
    world.run(HISTORY, |project| GparamEdit::add_rows(project, x, vec![float(7, 0.0, 0.0)])).unwrap();
    assert_eq!(world.lists(doc), [vec![1, 0, 7], vec![0, 1, 2]]);
    world.undo(HISTORY);
    world.undo(HISTORY);
    assert_eq!(world.gparam(doc), start);
}

#[test]
fn the_status_follows_edits() {
    let (world, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let (group, fields) = ids(&world, doc, 0);
    let statuses = || world.doc(doc, |doc| [group, fields[0].0, fields[1].0].map(|id| doc.status(id)));
    assert_eq!(statuses(), [VanillaStatus::Unchanged; 3]);
    let value = Value::Float(9.0);
    world.run(HISTORY, |project| GparamEdit::set_values(project, &fields[0].1[..1], &value, Change::Set)).unwrap();
    assert_eq!(statuses(), [VanillaStatus::Modified, VanillaStatus::Modified, VanillaStatus::Unchanged]);
    world.undo(HISTORY);
    assert_eq!(statuses(), [VanillaStatus::Unchanged; 3]);
}

#[test]
fn a_preview_leaves_nothing_behind() {
    let (world, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let (x, rows) = ids(&world, doc, 0).1.remove(0);
    let size = || world.doc(doc, |doc| format!("{doc:?}").len());
    let before = size();
    for _ in 0..10 {
        world.edit(|project| {
            project.trial(|project| {
                let edit = GparamEdit::duplicate_rows(project, x, &rows, CopyTo::Offset(0))?.unwrap();
                project.execute(HISTORY, Box::new(edit)).map(drop)
            })
        });
    }
    // A counter has a digit more
    assert!(size() < before + 10, "{before} {}", size());
}

/// What a merge is made of.
#[test]
fn parts_of_another_file() {
    let start = sample(GparamVersion::V5);
    let (world, doc) = World::of(ProjectType::ER, &start);
    let (a, fields) = ids(&world, doc, 0);
    let x = fields[0].0;
    let mut added = Vec::new();
    let description = Description::new("Merge");
    world.edit(|project| {
        project.group(HISTORY, description, |project| {
            let mut run = |project: &mut Project, edit: Result<Option<GparamEdit>>| -> Result<()> {
                let edit = edit?.unwrap();
                added.push(edit.added().count());
                project.execute(HISTORY, Box::new(edit)).map(drop)
            };
            let edit = GparamEdit::set_header(project, doc, true, 1.0, 2.0);
            run(project, edit)?;
            let edit = GparamEdit::insert_group(project, doc, group("new", Vec::new()), 1);
            run(project, edit)?;
            let new = project.parts.get::<GparamFiles>()?.doc(doc).unwrap().group_by_key("new").unwrap();
            let edit = GparamEdit::insert_field(project, new, field("w", &[float(4, 0.0, 0.0)]), 5);
            run(project, edit)?;
            let edit = GparamEdit::set_group_texts(project, a, "A".to_owned(), vec!["text".to_owned()]);
            run(project, edit)?;
            let edit = GparamEdit::set_field_texts(project, x, "X".to_owned(), 7);
            run(project, edit)?;
            // An ID that is there, at the same time of day
            let edit = GparamEdit::insert_rows(project, x, vec![float(1, 0.0, 8.0), float(3, 0.0, 9.0)], 1);
            run(project, edit)
        })
    });
    assert_eq!(added, [0, 1, 1, 0, 0, 2]);
    let now = world.gparam(doc);
    assert_eq!((now.unk0d, now.unk40, now.unk50), (true, 1.0, 2.0));
    assert_eq!(now.params.iter().map(|param| param.key.as_str()).collect::<Vec<_>>(), ["a", "new", "b"]);
    assert_eq!((now.params[0].name.as_str(), now.params[0].comments.as_slice()), ("A", &["text".to_owned()][..]));
    assert_eq!((now.params[0].fields[0].name.as_str(), now.params[0].fields[0].unk), ("X", 7));
    let found: Vec<_> = world.doc(doc, |doc| doc.rows(x).map(|(_, row)| row.id).collect());
    assert_eq!(found, [0, 1, 3, 1, 2]);
    assert_eq!(world.lists(doc), [vec![1, 0, 3], vec![4], vec![0, 1, 2]]);
    world.undo(HISTORY);
    assert_eq!(world.gparam(doc), start);
    world.redo(HISTORY);
    assert_eq!(world.gparam(doc), now);

    // Nothing to do
    world.edit(|project| {
        assert!(GparamEdit::set_header(project, doc, true, 1.0, 2.0)?.is_none());
        assert!(GparamEdit::set_group_texts(project, a, "A".to_owned(), vec!["text".to_owned()])?.is_none());
        assert!(GparamEdit::set_field_texts(project, x, "X".to_owned(), 7)?.is_none());
        assert!(GparamEdit::insert_rows(project, x, Vec::new(), 0)?.is_none());
        Ok(())
    });
}

/// `GparamMerge.Apply` makes the lists once, from those that the file had before it.
/// Makes an edit for a group with these fields and rows.
type Item<'a> = &'a dyn Fn(&Project, u32, &[(u32, Vec<u32>)]) -> Result<Option<GparamEdit>>;

fn merge_into(world: &World, doc: DocId, items: &[Item<'_>]) {
    let (group, fields) = ids(world, doc, 0);
    world.edit(|project| {
        project.group(HISTORY, Description::new("Merge"), |project| {
            let begin = GparamEdit::begin_merge(project, doc)?.unwrap();
            project.execute(HISTORY, Box::new(begin))?;
            for item in items {
                let edit = item(project, group, &fields)?.unwrap();
                project.execute(HISTORY, Box::new(edit))?;
            }
            let end = GparamEdit::end_merge(project, doc)?.unwrap();
            project.execute(HISTORY, Box::new(end)).map(drop)
        })
    });
}

#[test]
fn a_merge_and_another_view() {
    let mut start = gparam(
        GparamVersion::V5,
        vec![
            group("a", vec![field("x", &[float(1, 0.0, 0.0), float(2, 0.0, 0.0), float(3, 0.0, 0.0)])]),
            group("b", vec![field("z", &[float(1, 0.0, 0.0), float(4, 0.0, 0.0)])]),
        ],
    );
    let list = |group_index, ids: &[i32], unk0c| UnkParamExtra { group_index, ids: ids.to_vec(), unk0c };
    start.unk_param_extras = vec![list(0, &[1, 2], 0), list(1, &[1], 9)];
    let world = || {
        let (w, doc) = World::of(ProjectType::ER, &start);
        let (a, b) = (ids(&w, doc, 0).1.remove(0), ids(&w, doc, 1));
        (w, doc, a, b)
    };
    let value: Item<'_> =
        &|project, _, fields| GparamEdit::set_rows(project, vec![(fields[0].1[2], float(3, 0.0, 7.0))]);
    let add: Item<'_> = &|project, _, fields| GparamEdit::add_rows(project, fields[0].0, vec![float(7, 0.0, 0.0)]);

    // The undo takes the ID out of the list again, whatever else has changed
    let (w, doc, _, b) = world();
    merge_into(&w, doc, &[value]);
    assert_eq!(w.lists(doc), [vec![1, 2, 3], vec![1]]);
    let set = |project: &Project| GparamEdit::set_rows(project, vec![(b.1[0].1[0], float(1, 0.0, 5.0))]);
    w.run(OTHER_VIEW, set).unwrap();
    w.undo(HISTORY);
    assert_eq!(w.lists(doc), [vec![1, 2], vec![1]]);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), start);

    // A redo begins with what is there then
    let (w, doc, a, _) = world();
    merge_into(&w, doc, &[add]);
    assert_eq!(w.lists(doc)[0], [1, 2, 7]);
    w.undo(HISTORY);
    w.run(OTHER_VIEW, |project| GparamEdit::set_rows(project, vec![(a.1[2], float(3, 0.0, 5.0))])).unwrap();
    assert_eq!(w.lists(doc)[0], [1, 2]);
    w.redo(HISTORY);
    assert_eq!(w.lists(doc)[0], [1, 2, 7]);

    // Also for a group that wasn't there the first time
    let (w, doc, _, b) = world();
    w.run(OTHER_VIEW, |project| GparamEdit::delete_groups(project, &[b.0])).unwrap();
    merge_into(&w, doc, &[add]);
    w.undo(HISTORY);
    w.undo(OTHER_VIEW);
    assert_eq!(w.gparam(doc), start);
    w.redo(HISTORY);
    assert_eq!(w.gparam(doc).unk_param_extras, [list(0, &[1, 2, 7], 0), list(1, &[1], 9)]);
}

#[test]
fn the_lists_of_ids_after_a_merge() {
    let mut start = gparam(
        GparamVersion::V5,
        vec![group(
            "a",
            vec![
                field("x", &[float(1, 0.0, 0.0), float(2, 0.0, 0.0), float(3, 0.0, 0.0)]),
                field("y", &[float(2, 0.0, 0.0)]),
            ],
        )],
    );
    let list = |ids: &[i32]| UnkParamExtra { group_index: 0, ids: ids.to_vec(), unk0c: 0 };
    start.unk_param_extras = vec![list(&[1, 2])];
    let merge = |start: &Gparam, items: &[Item<'_>]| {
        let (w, doc) = World::of(ProjectType::ER, start);
        merge_into(&w, doc, items);
        let merged = w.gparam(doc);
        w.undo(HISTORY);
        assert_eq!(&w.gparam(doc), start);
        w.redo(HISTORY);
        assert_eq!(w.gparam(doc), merged);
        w.lists(doc)
    };
    // A new value for the ID that the game ignores
    let value: Item<'_> =
        &|project, _, fields| GparamEdit::set_rows(project, vec![(fields[0].1[2], float(3, 0.0, 7.0))]);
    assert_eq!(merge(&start, &[value]), [[1, 2, 3]]);
    let add: Item<'_> = &|project, _, fields| GparamEdit::add_rows(project, fields[1].0, vec![float(7, 0.0, 0.0)]);
    assert_eq!(merge(&start, &[value, add]), [[1, 2, 3, 7]]);
    // One that goes and comes back keeps its place
    let delete: Item<'_> = &|project, _, fields| GparamEdit::delete_rows(project, &fields[0].1[..1]);
    let again: Item<'_> = &|project, _, fields| GparamEdit::add_rows(project, fields[1].0, vec![float(1, 0.0, 0.0)]);
    assert_eq!(merge(&start, &[delete, again]), [[1, 2]]);
    // Also without a change to the rows
    let mut odd = start.clone();
    odd.unk_param_extras = vec![list(&[1, 2, 50]), list(&[3])];
    let name: Item<'_> = &|project, a, _| GparamEdit::set_group_texts(project, a, "A".to_owned(), Vec::new());
    assert_eq!(merge(&odd, &[name]), [[1, 2]]);
}

#[test]
fn a_file_without_times_of_day_gets_none() {
    for version in [GparamVersion::V2, GparamVersion::V3] {
        let (world, doc) = World::of(ProjectType::BB, &sample(version));
        let (group, fields) = ids(&world, doc, 0);
        let (x, rows) = &fields[0];
        assert!(world.run(HISTORY, |project| GparamEdit::set_times(project, rows, 6.0)).is_none());
        world.run(HISTORY, |project| GparamEdit::add_rows(project, *x, vec![float(0, 6.0, 0.0)])).unwrap();
        let after = RowPlace::After(rows[0]);
        world.run(HISTORY, |project| GparamEdit::import_row(project, *x, float(1, 6.0, 0.0), after)).unwrap();
        let to = CopyTo::Id { id: 2, time_of_day: Some(12.0) };
        world.run(HISTORY, |project| GparamEdit::duplicate_rows(project, *x, &rows[..1], to)).unwrap();
        let sets = vec![(rows[1], float(1, 18.0, 5.0))];
        world.run(HISTORY, |project| GparamEdit::set_rows(project, sets)).unwrap();
        let new = field("new", &[float(3, 6.0, 0.0)]);
        world.run(HISTORY, |project| GparamEdit::import_field(project, group, new, None)).unwrap();
        world.doc(doc, |doc| {
            let found: Vec<_> = doc.rows(*x).map(|(_, row)| row.id).collect();
            assert_eq!(found, [0, 5, 4, 1, 2, 3]);
            let fields = &doc.group(group).unwrap().fields;
            assert!(fields.iter().flat_map(|field| doc.rows(*field)).all(|(_, row)| row.time_of_day == 0.0));
        });
        // As it is after a save
        assert_eq!(Gparam::from_bytes(&world.gparam(doc).to_bytes().unwrap()).unwrap().params.len(), 2);
    }
}

#[test]
fn slots() {
    let (world, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let (_, fields) = ids(&world, doc, 0);
    let (x, rows) = &fields[0];
    world.doc(doc, |doc| {
        let mut slots = doc.slots(*x, None);
        assert!(slots.is_taken(2, 6.0) && !slots.is_taken(2, 0.0) && slots.is_taken(0, -0.0));
        assert!(!doc.slots(*x, Some(rows[2])).is_taken(2, 6.0));
        assert_eq!([-5, 0, 2].map(|start| slots.next_free(start, 0.0)), [2, 2, 2]);
        assert_eq!(slots.next_free(-5, 6.0), 0);
        slots.insert(2, 0.0);
        assert_eq!(slots.next_free(0, 0.0), 3);
        // Of a file that isn't open
        let gparam::Field { values, .. } = doc.to_field(*x).unwrap();
        let (value_type, rows) = ValueType::from_file(values);
        assert_eq!((value_type, rows.iter().collect::<Slots>().next_free(0, 0.0)), (ValueType::Float, 2));
    });

    // There is none after the last one
    let mut last = sample(GparamVersion::V5);
    last.params[0].fields[0] = field("x", &[float(i32::MAX, 0.0, 1.0)]);
    let (world, doc) = World::of(ProjectType::ER, &last);
    let (x, rows) = ids(&world, doc, 0).1.remove(0);
    world.run(HISTORY, |project| GparamEdit::duplicate_rows(project, x, &rows, CopyTo::Offset(0))).unwrap();
    let found: Vec<_> = world.doc(doc, |doc| doc.rows(x).map(|(_, row)| row.id).collect());
    assert_eq!(found, [i32::MAX, i32::MIN]);
}

#[test]
fn what_an_edit_refuses() {
    let (world, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let (group, fields) = ids(&world, doc, 0);
    let (x, rows) = &fields[0];
    let wrong = ValueRow { id: 0, time_of_day: 0.0, value: Value::Bool(true) };
    let annotation =
        |r#type: &str| FieldAnnotation { id: "new".to_owned(), r#type: r#type.to_owned(), ..Default::default() };
    world.edit(|project| {
        let message = |edit: Result<Option<GparamEdit>>| {
            let error = edit.unwrap_err();
            assert_eq!(error.code, ErrorCode::Invalid);
            error.message
        };
        let other_type = "A value of the type Boolean can't go into a field of the type Float.";
        assert_eq!(message(GparamEdit::add_rows(project, *x, vec![wrong.clone()])), other_type);
        assert_eq!(message(GparamEdit::import_row(project, *x, wrong.clone(), RowPlace::End)), other_type);
        assert_eq!(message(GparamEdit::replace_rows_by_id(project, *x, vec![wrong.clone()])), other_type);
        assert_eq!(message(GparamEdit::set_rows(project, vec![(rows[0], wrong.clone())])), other_type);
        let text = Value::String("a".to_owned());
        assert_eq!(
            message(GparamEdit::set_values(project, rows, &text, Change::Set)),
            "This isn't a value for a field of the type Float, or it is too large or too small."
        );
        assert_eq!(
            message(
                GparamEdit::add_fields(project, group, &[&annotation("FloatField"), &annotation("Float")])
                    .and(GparamEdit::add_fields(project, group, &[&annotation("Float")]))
            ),
            "The annotations give new the type \"Float\", which doesn't exist."
        );
        // One that is there already is left out
        let known = GroupAnnotation { id: "b".to_owned(), ..Default::default() };
        assert!(GparamEdit::add_groups(project, doc, &[&known])?.is_none());
        let known = FieldAnnotation { id: "y".to_owned(), ..annotation("FloatField") };
        assert!(GparamEdit::add_fields(project, group, &[&known])?.is_none());
        // Nothing to do
        assert!(GparamEdit::add_rows(project, *x, Vec::new())?.is_none());
        assert!(GparamEdit::set_ids(project, &rows[..1], 0)?.is_none());
        assert!(GparamEdit::set_values(project, &rows[..1], &Value::Int(1), Change::Set)?.is_none());
        assert!(GparamEdit::import_row(project, *x, float(0, 0.0, 0.0), RowPlace::Over(12345))?.is_none());
        assert!(GparamEdit::import_field(project, group, field("x", &[]), Some(12345))?.is_none());
        assert!(GparamEdit::import_group(project, doc, self::group("a", Vec::new()), Some(12345))?.is_none());
        Ok(())
    });
    assert!(world.unsaved().is_empty());
}

#[test]
fn a_dragged_value_is_one_step() {
    let (world, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let rows = ids(&world, doc, 0).1[0].1.clone();
    let value = |world: &World| world.doc(doc, |doc| doc.row(rows[0]).unwrap().value.clone());
    for new in [2.0, 3.0] {
        world.edit(|project| {
            project.take_back()?;
            let edit = GparamEdit::set_values(project, &rows[..1], &Value::Float(new), Change::Set)?.unwrap();
            project.live(HISTORY, Box::new(edit)).map(drop)
        });
        assert_eq!(value(&world), Value::Float(new));
        assert!(world.unsaved().is_empty());
    }
    world.edit(|project| {
        project.take_back()?;
        let edit = GparamEdit::set_values(project, &rows[..1], &Value::Float(4.0), Change::Set)?.unwrap();
        project.execute(HISTORY, Box::new(edit.described(Description::new("mine")))).map(drop)
    });
    assert_eq!((value(&world), world.unsaved().len()), (Value::Float(4.0), 1));
    world.undo(HISTORY);
    assert_eq!(value(&world), Value::Float(1.0));
}

#[test]
fn reading_a_file_again() {
    let path = path_of(ProjectType::ER);
    let mine = gparam(GparamVersion::V5, vec![group("mine", Vec::new())]);
    let world = World::new(
        ProjectType::ER,
        &[
            (&format!("game/{path}"), &sample(GparamVersion::V5).to_bytes().unwrap()),
            (&format!("project/{path}"), &mine.to_bytes().unwrap()),
        ],
    );
    let doc = world.open(path);
    let old = ids(&world, doc, 0).0;
    assert_eq!(world.gparam(doc), mine);
    assert_eq!(world.doc(doc, |doc| doc.status(old)), VanillaStatus::Added);
    world.run(HISTORY, |project| GparamEdit::delete_groups(project, &[old])).unwrap();
    fs::remove_file(world.folder.join("project").join(path)).unwrap();
    reload(&world.cx(), doc).unwrap();
    assert_eq!(world.gparam(doc), sample(GparamVersion::V5));
    assert!(world.unsaved().is_empty());
    let new = ids(&world, doc, 0).0;
    world.read(|project, files| {
        assert!(files.doc_of(old).is_none() && files.doc_of(new).is_some());
        assert!(project.docs_in_history().is_empty());
        assert_eq!(files.doc(doc).unwrap().status(new), VanillaStatus::Unchanged);
    });

    // Gone altogether: what is open stays
    fs::remove_file(world.folder.join("game").join(path)).unwrap();
    let error = reload(&world.cx(), doc).unwrap_err();
    assert!(error.message.contains(path), "{error:?}");
    let details = error.details.unwrap();
    assert_eq!(details.lines().count(), 2, "{details}");
    assert_eq!(world.gparam(doc), sample(GparamVersion::V5));
    world.run(HISTORY, |project| GparamEdit::delete_groups(project, &[new])).unwrap();
    let report = world.save();
    assert_eq!((report.saved.len(), report.failed.len(), world.unsaved().len()), (0, 1, 1));
    assert_eq!(report.failed[0].error.code, ErrorCode::Io);

    world.edit(|project| {
        GparamEditor.unload(project);
        assert!(project.parts.get::<GparamFiles>().is_err());
        assert!(GparamEditor.unsaved(project).is_empty());
        Ok(())
    });
}

/// Saves in the middle of a reload, while that still reads the game's file.
#[test]
fn a_save_while_a_file_is_read_again() {
    for is_edited_before in [true, false] {
        let path = path_of(ProjectType::ER);
        let data = sample(GparamVersion::V5).to_bytes().unwrap();
        let files = [format!("game/{path}"), format!("project/{path}")];
        let world = World::new(ProjectType::ER, &[(&files[0], &data), (&files[1], &data)]);
        let doc = world.open(path);
        let group = ids(&world, doc, 0).0;
        let edit = || world.run(HISTORY, |project| GparamEdit::delete_groups(project, &[group])).unwrap();
        if is_edited_before {
            edit();
        }
        // As a slow disk would
        let folder = Descriptor {
            project_type: ProjectType::Undefined,
            project_path: world.folder.join("game").display().to_string(),
            ..Descriptor::default()
        };
        let options = OpenOptions { prefer_loose: true, dictionaries: PathBuf::new(), text: english() };
        let (game, _) = ProjectFiles::open(&folder, &options, |_, _| Ok(())).unwrap();
        let hold = game.reserve(&[VfsPath::new(path).unwrap()]);
        std::thread::scope(|scope| {
            let reloading = scope.spawn(|| reload(&world.cx(), doc));
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert!(!reloading.is_finished());
            if !is_edited_before {
                edit();
            }
            assert_eq!(world.save().saved.len(), 1);
            drop(hold);
            reloading.join().unwrap().unwrap();
        });
        let saved = Gparam::from_bytes(&fs::read(world.folder.join("project").join(path)).unwrap()).unwrap();
        assert_eq!(saved.params.len(), 1);
        assert_eq!(world.gparam(doc), saved);
    }
}

/// While a file is slowly opened or read again, another task does so too, and then edits and saves it.
#[test]
fn a_file_is_read_twice_at_once() {
    let path = path_of(ProjectType::ER);
    let data = sample(GparamVersion::V5).to_bytes().unwrap();
    let files = [format!("game/{path}"), format!("project/{path}")];
    let world = World::new(ProjectType::ER, &[(&files[0], &data), (&files[1], &data)]);
    let doc = world.open(path);
    let add = |doc, id| {
        let x = ids(&world, doc, 0).1[0].0;
        world.run(HISTORY, |project| GparamEdit::add_rows(project, x, vec![float(id, 0.0, 0.0)])).unwrap();
        assert_eq!(world.save().saved.len(), 1);
    };
    let saved = || Gparam::from_bytes(&fs::read(world.folder.join("project").join(path)).unwrap()).unwrap();
    add(doc, 50);
    let reserve = |part: &str, path: &str| {
        let folder = Descriptor {
            project_type: ProjectType::Undefined,
            project_path: world.folder.join(part).display().to_string(),
            ..Descriptor::default()
        };
        let options = OpenOptions { prefer_loose: true, dictionaries: PathBuf::new(), text: english() };
        let (files, _) = ProjectFiles::open(&folder, &options, |_, _| Ok(())).unwrap();
        files.reserve(&[VfsPath::new(path).unwrap()])
    };
    let hold = reserve("game", path);
    std::thread::scope(|scope| {
        let slow = scope.spawn(|| reload(&world.cx(), doc));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!slow.is_finished());
        // With a reservation of its own it doesn't wait for the other
        reserve("project", "other").run(|| reload(&world.cx(), doc)).unwrap();
        add(doc, 60);
        drop(hold);
        slow.join().unwrap().unwrap();
    });
    assert_eq!(saved().params[0].fields[0].values.len(), 5);
    assert_eq!(world.gparam(doc), saved());

    // The other one also closes it, so that only the slow one has it in the end
    world.edit(|project| close(project, doc));
    let hold = reserve("game", path);
    let doc = std::thread::scope(|scope| {
        let slow = scope.spawn(|| world.open(path));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!slow.is_finished());
        let doc = reserve("project", "other").run(|| world.open(path));
        add(doc, 70);
        world.edit(|project| close(project, doc));
        drop(hold);
        slow.join().unwrap()
    });
    assert_eq!(saved().params[0].fields[0].values.len(), 6);
    assert_eq!(world.gparam(doc), saved());
}

/// `Project_VFS_Prefer_Loose_Files`: a changed file of the game that isn't in its archive is still compared with that one.
#[test]
fn a_loose_file_of_the_game() {
    let path = path_of(ProjectType::AC6);
    let original = sample(GparamVersion::V5);
    let data = original.to_bytes().unwrap();
    let header = FileHeader {
        file_name_hash: BhdDictionary::compute_hash(&format!("/{path}"), bhd5::Game::EldenRing),
        padded_file_size: data.len() as i32,
        unpadded_file_size: data.len() as i64,
        file_offset: 4,
        sha_hash: None,
        aes_key: None,
    };
    let mut headers = Bhd5::new(bhd5::Game::EldenRing);
    headers.buckets = vec![vec![header]];
    let mut changed = original.clone();
    changed.params[0].fields[0] = field("x", &[float(0, 0.0, 77.0)]);
    let files: [(&str, &[u8]); 3] = [
        ("game/Data2.bhd", &headers.write().unwrap()),
        ("game/Data2.bdt", &[b"BDF4", &data[..]].concat()),
        (&format!("game/{path}"), &changed.to_bytes().unwrap()),
    ];
    for (is_loose_first, expected) in [(false, VanillaStatus::Unchanged), (true, VanillaStatus::Modified)] {
        let world =
            World::with(ProjectType::AC6, &files, |all| all.project.Project_VFS_Prefer_Loose_Files = is_loose_first);
        let doc = world.open(path);
        assert_eq!(world.gparam(doc), if is_loose_first { changed.clone() } else { original.clone() });
        let group = ids(&world, doc, 0).0;
        assert_eq!(world.doc(doc, |doc| doc.status(group)), expected);
        let read = world
            .read(|project, files| Reader::new(project).unwrap().read_vanilla(&files.doc(doc).unwrap().file).unwrap());
        assert_eq!(read, Some(original.clone()));
    }
}

/// One that another program put into the project later.
#[test]
fn a_file_that_is_not_in_the_list() {
    let (world, _) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let path = "param/drawparam/later.gparam.dcx";
    let try_open = || open(&world.cx(), &VfsPath::new(path).unwrap()).unwrap_err();
    assert_eq!(try_open().code, ErrorCode::Io);
    let folder = world.folder.join("project/param/drawparam");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("later.gparam.dcx"), sample(GparamVersion::V5).to_bytes().unwrap()).unwrap();
    let error = try_open();
    assert_eq!(error.code, ErrorCode::Invalid);
    assert!(error.message.starts_with(&format!("/{path} isn't in the list")), "{error:?}");
}

#[test]
fn a_file_is_not_read_again_during_a_save() {
    let (world, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let (end, ended) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|scope| {
        // Of another file, so that only the turn is taken
        let write = move |_: &SaveFiles| ended.recv().map_err(|error| AppError::internal(error.to_string()));
        let pending = PendingFile::new("other", Vec::new(), Vec::new(), write);
        let saving = scope.spawn(|| save(&world.cx(), |_| Ok(vec![pending])).unwrap());
        while !world.read(|project, _| project.is_saving()) {
            std::thread::yield_now();
        }
        let reloading = scope.spawn(|| reload(&world.cx(), doc));
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!reloading.is_finished());
        end.send(()).unwrap();
        assert_eq!(saving.join().unwrap().saved.len(), 1);
        reloading.join().unwrap().unwrap();
    });
}

#[test]
fn loading_twice() {
    let (world, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let group = ids(&world, doc, 0).0;
    world.run(HISTORY, |project| GparamEdit::delete_groups(project, &[group])).unwrap();
    GparamEditor.load(&world.cx()).unwrap();
    assert!(world.unsaved().is_empty());
    let doc = world.open(path_of(ProjectType::ER));
    assert_eq!(world.gparam(doc), sample(GparamVersion::V5));
}

#[test]
fn which_files_are_saved() {
    let (world, doc) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let count = |which: Which| world.read(|project, _| pending_files(project, which).unwrap().len());
    assert_eq!((count(Which::Unsaved), count(Which::One(doc))), (0, 0));
    world.host.shared.update::<Settings, _>(|all| all.gparam_editor.GparamEditor_Allow_Unmodified_Save = true);
    assert_eq!((count(Which::Unsaved), count(Which::One(doc))), (0, 1));
    world.host.shared.update::<Settings, _>(|all| all.gparam_editor.GparamEditor_Allow_Unmodified_Save = false);
    world.edit(|project| {
        GparamEditor.mark_unsaved(project);
        Ok(())
    });
    assert_eq!((count(Which::Unsaved), count(Which::One(doc)), count(Which::One(DocId(9999)))), (1, 1, 0));

    // More rows than a file of Elden Ring has room for
    let x = ids(&world, doc, 0).1[0].0;
    let rows = (0..260).map(|id| float(id, 0.0, 0.0)).collect();
    world.run(HISTORY, |project| GparamEdit::add_rows(project, x, rows)).unwrap();
    let lighting_revision = || world.read(|project, _| ed_map::scene::rendering::revision(project));
    let before = lighting_revision();
    let report = world.save();
    assert_eq!(
        report.failed[0].error.message,
        "x in a has 263 values, but a field can only have 255. Delete some of them."
    );
    assert!(!world.folder.join("project").join(path_of(ProjectType::ER)).exists());
    assert_eq!(lighting_revision(), before);
    world.undo(HISTORY);
    assert_eq!(world.save().saved.len(), 1);
    assert_eq!(lighting_revision(), before + 1);
    assert!(world.unsaved().is_empty());
}

/// Set `SMITHBOX_GAME_DATA` to a file with lines such as `ER=C:\Games\ELDEN RING\Game` (`game_data.txt`). The games
/// aren't changed: the project is in a folder of its own.
#[test]
#[ignore = "needs installed games"]
fn installed_games_survive_a_save() {
    let mut wrong = Vec::new();
    let bytes = |gparam: &Gparam| gparam.to_bytes().unwrap();
    for (game, path) in game_data::installed("gparam") {
        let name = game.folder();
        oodle::set_folder(Some(path.clone()));
        let folder = game_data::scratch("gparam", name);
        fs::create_dir_all(folder.join("project")).unwrap();
        let world = World::in_folder(game, folder, &path, |_| {});
        // The shipped list of files has some that are only there with a DLC
        let (files, missing): (Vec<FileEntry>, Vec<_>) = world.read(|project, _| {
            let fs = project.parts.get::<ProjectModel>().unwrap().files.fs();
            list(project).unwrap().iter().cloned().partition(|file| fs.exists(&file.path))
        });
        let (mut opened, mut rows) = (Vec::new(), 0);
        for file in &files {
            match open(&world.cx(), &file.path) {
                Ok(doc) => opened.push((file, doc, bytes(&world.gparam(doc)))),
                Err(error) => wrong.push(format!("{name}: {error}\n{}", error.details.as_deref().unwrap_or_default())),
            }
        }
        assert!(!opened.is_empty(), "{name}: no readable GPARAM files");
        // All rows are deleted and come back
        for (file, doc, before) in &opened {
            let ids: Vec<u32> = world.doc(*doc, |doc| {
                let fields = doc.groups().iter().flat_map(|group| doc.group(*group).unwrap().fields.clone());
                fields.flat_map(|field| doc.rows(field).map(|(row, _)| row).collect::<Vec<_>>()).collect()
            });
            rows += ids.len();
            if world.run(HISTORY, |project| GparamEdit::delete_rows(project, &ids)).is_some() {
                world.undo(HISTORY);
            }
            if bytes(&world.gparam(*doc)) != *before {
                wrong.push(format!("{name}: {} is different after an undo", file.path));
            }
        }
        world.edit(|project| {
            GparamEditor.mark_unsaved(project);
            Ok(())
        });
        let report = world.save();
        wrong.extend(report.failed.iter().map(|failed| format!("{name}: {}: {}", failed.name, failed.error)));
        assert_eq!(report.saved.len(), opened.len(), "{name}: unsaved GPARAM files");
        let reader = world.read(|project, _| {
            let files = &project.parts.get::<ProjectModel>().unwrap().files;
            for (file, _, _) in &opened {
                assert!(files.project().exists(&file.path), "{name}: missing saved copy of {}", file.path);
            }
            Reader::new(project).unwrap()
        });
        for (file, _, before) in &opened {
            match reader.read(file) {
                Ok(saved) if bytes(&saved) == *before => {}
                Ok(_) => wrong.push(format!("{name}: {} is different after a save", file.path)),
                Err(error) => wrong.push(format!("{name}: {error}")),
            }
        }
        let (count, saved, missing) = (files.len(), report.saved.len(), missing.len());
        println!("{name}: {} of {count} files open, {rows} values, {saved} saved, {missing} missing", opened.len());
    }
    oodle::set_folder(None);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_changed_loose_gparam_can_be_copied_and_saved_after_restoring_the_original() {
    let path = path_of(ProjectType::ER);
    let initial = sample(GparamVersion::V5);
    let data = initial.to_bytes().unwrap();
    let world = World::new(ProjectType::ER, &[(&format!("project/{path}"), &data)]);
    let doc = world.open(path);
    let group = ids(&world, doc, 0).0;
    world.run(HISTORY, |project| GparamEdit::delete_groups(project, &[group])).unwrap();
    let snapshot = world.gparam(doc);
    let target = world.folder.join("project").join(path);
    let mut changed = initial.clone();
    changed.params[0].name = "An external change".into();
    let changed = changed.to_bytes().unwrap();
    fs::write(&target, &changed).unwrap();
    let conflict = || {
        let report = world.save();
        assert_eq!(report.failed[0].error.code, ErrorCode::Conflict);
        assert!(report.saved.is_empty());
        assert_eq!(world.unsaved().len(), 1);
        assert_eq!(fs::read(&target).unwrap(), changed);
    };
    conflict();

    let path = VfsPath::new(path).unwrap();
    let copy = copy_as(&world.cx(), &path, "recovered").unwrap();
    let saved = world.folder.join("project").join(copy.relative());
    assert_eq!(sb_containers::read_file::<Gparam>(&fs::read(saved).unwrap()).unwrap().0, snapshot);
    assert_eq!(fs::read(&target).unwrap(), changed);
    assert_eq!(world.unsaved().len(), 1);

    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    fs::write(&target, &data).unwrap();
    let (other, bytes) = (target.clone(), changed.clone());
    files.before_write(move |_| {
        fs::write(&other, &bytes).unwrap();
        Ok(())
    });
    conflict();
    files.before_write(|_| Ok(()));
    fs::write(&target, data).unwrap();
    assert_eq!(world.save().saved.len(), 1);
    world.undo(HISTORY);
    assert_eq!(world.save().saved.len(), 1);
    assert_eq!(Gparam::from_bytes(&fs::read(&target).unwrap()).unwrap(), initial);
    world.redo(HISTORY);
    assert_eq!(world.save().saved.len(), 1);
    assert_eq!(Gparam::from_bytes(&fs::read(&target).unwrap()).unwrap(), snapshot);
}

#[test]
fn recovery_can_save_a_loose_gparam_after_its_live_file_moved() {
    let path = path_of(ProjectType::ER);
    let initial = sample(GparamVersion::V5).to_bytes().unwrap();
    let world = World::new(ProjectType::ER, &[(&format!("project/{path}"), &initial)]);
    let doc = world.open(path);
    let group = ids(&world, doc, 0).0;
    world.run(HISTORY, |project| GparamEdit::delete_groups(project, &[group])).unwrap();
    let target = world.folder.join("project").join(path);
    let moved = target.with_extension("moved");
    fs::rename(&target, &moved).unwrap();
    assert_eq!(world.save().failed.len(), 1);
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let recovery = world.folder.join("recovery");
    files.redirect_writes(&recovery).unwrap();
    assert_eq!(world.save().saved.len(), 1);
    assert_eq!(Gparam::from_bytes(&fs::read(recovery.join(path)).unwrap()).unwrap(), world.gparam(doc));
    assert_eq!(fs::read(moved).unwrap(), initial);
    assert!(!target.exists());
}

#[test]
fn recovery_changes_only_the_original_gparam_slot_in_its_copy() {
    let path = "param/drawparam/m21_00_0000.gparambnd.dcx";
    let entry = BinderFile {
        id: 9,
        name: Some("m21_00_0000.gparam".into()),
        bytes: sample(GparamVersion::V3).to_bytes().unwrap(),
        ..BinderFile::default()
    };
    let mut binder = Bnd4 { files: vec![entry], ..Bnd4::default() };
    let world = World::new(ProjectType::BB, &[(&format!("project/{path}"), &binder.to_bytes().unwrap())]);
    let doc = world.open(path);
    let group = ids(&world, doc, 0).0;
    world.run(HISTORY, |project| GparamEdit::delete_groups(project, &[group])).unwrap();
    binder.files[0].bytes = b"external edit".to_vec();
    let target = world.folder.join("project").join(path);
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let recovery = world.folder.join("recovery");
    files.redirect_writes(&recovery).unwrap();
    let refuse = |archive: Bnd4| {
        let data = archive.to_bytes().unwrap();
        fs::write(&target, &data).unwrap();
        assert_eq!(world.save().failed.len(), 1);
        assert_eq!(fs::read(&target).unwrap(), data);
        assert!(!recovery.join(path).exists());
    };
    let mut other = binder.clone();
    other.files[0].id += 1;
    refuse(other);
    let mut other = binder.clone();
    other.files[0].name = Some("another/m21_00_0000.gparam".into());
    refuse(other);
    let mut other = binder.clone();
    other.files.push(other.files[0].clone());
    refuse(other);
    refuse(Bnd4::default());
    binder.files.push(BinderFile {
        id: 10,
        name: Some("m21_00_0000.txt".into()),
        bytes: binder.files[0].bytes.clone(),
        ..BinderFile::default()
    });
    let live = binder.to_bytes().unwrap();
    fs::write(&target, &live).unwrap();
    assert_eq!(world.save().saved.len(), 1);
    let saved = Bnd4::from_bytes(&fs::read(recovery.join(path)).unwrap()).unwrap();
    assert_eq!(saved.files[0].bytes, world.gparam(doc).to_bytes().unwrap());
    assert_eq!(saved.files[1].bytes, b"external edit");
    assert_eq!(fs::read(&target).unwrap(), live);
}

#[test]
fn a_racing_copy_as_target_is_never_replaced() {
    let (world, _) = World::of(ProjectType::ER, &sample(GparamVersion::V5));
    let path = VfsPath::new(path_of(ProjectType::ER)).unwrap();
    let target = world.folder.join("project/param/drawparam/copy.gparam.dcx");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let other = target.clone();
    files.before_write(move |_| {
        fs::write(&other, b"their copy").unwrap();
        Ok(())
    });
    let error = copy_as(&world.cx(), &path, "copy").unwrap_err();
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(fs::read(target).unwrap(), b"their copy");
}

#[test]
fn binder_saves_require_the_member_that_was_loaded_and_allow_legacy_names() {
    let path = "param/drawparam/m21_00_0000.gparambnd.dcx";
    let name = "m21_00_0000.gparam";
    let content = sample(GparamVersion::V3).to_bytes().unwrap();
    let binder = |input: &[(&str, &[u8])]| {
        let files = input
            .iter()
            .enumerate()
            .map(|(index, (name, data))| BinderFile {
                id: index as i32,
                name: Some(format!(r"N:\SPRJ\data\param\drawparam\{name}")),
                bytes: data.to_vec(),
                ..BinderFile::default()
            })
            .collect();
        Bnd4 { files, ..Bnd4::default() }.to_bytes().unwrap()
    };
    for loaded in [name, "m21_00_0000.legacy"] {
        let initial = binder(&[(loaded, &content)]);
        let world = World::new(ProjectType::BB, &[(&format!("project/{path}"), &initial)]);
        let doc = world.open(path);
        let group = ids(&world, doc, 0).0;
        world.run(HISTORY, |project| GparamEdit::delete_groups(project, &[group])).unwrap();
        let target = world.folder.join("project").join(path);
        let refuse = |bytes: Vec<u8>| {
            fs::write(&target, &bytes).unwrap();
            let result = world.save();
            assert_eq!(result.failed.len(), 1);
            assert!(result.saved.is_empty());
            assert_eq!(world.unsaved().len(), 1);
            assert_eq!(fs::read(&target).unwrap(), bytes);
        };
        refuse(binder(&[("m21_00_0000.txt", b"unrelated text")]));
        refuse(binder(&[(r"other\m21_00_0000.gparam", &content), (loaded, &content)]));
        refuse(binder(&[(loaded, &content), (loaded, b"competing addition")]));
        let mut modified = sample(GparamVersion::V3);
        modified.params[0].name = "An external change".into();
        refuse(binder(&[(loaded, &modified.to_bytes().unwrap())]));
        if loaded != name {
            refuse(binder(&[(loaded, b"now a text file")]));
        }
        // Repacking a unique member can change its ID. Keep newly added
        // unrelated files even for a valid GPARAM with a legacy extension.
        let changed = binder(&[("sidecar.txt", b"late edit"), (loaded, &content)]);
        fs::write(&target, changed).unwrap();
        assert_eq!(world.save().saved.len(), 1);
        let saved = Bnd4::from_bytes(&fs::read(&target).unwrap()).unwrap();
        assert_eq!(saved.files[0].bytes, b"late edit");
        assert_eq!(saved.files[1].bytes, world.gparam(doc).to_bytes().unwrap());
        assert!(saved.files[1].name.as_deref().unwrap().ends_with(loaded));
    }
}

#[test]
fn a_binder_changed_during_save_keeps_the_competing_write_and_the_pending_edit() {
    let path = "param/drawparam/m21_00_0000.gparambnd.dcx";
    let entry = BinderFile {
        id: 0,
        name: Some("m21_00_0000.gparam".into()),
        bytes: sample(GparamVersion::V3).to_bytes().unwrap(),
        ..BinderFile::default()
    };
    let mut binder = Bnd4 { files: vec![entry], ..Bnd4::default() };
    let world = World::new(ProjectType::BB, &[(&format!("project/{path}"), &binder.to_bytes().unwrap())]);
    let doc = world.open(path);
    let group = ids(&world, doc, 0).0;
    world.run(HISTORY, |project| GparamEdit::delete_groups(project, &[group])).unwrap();
    binder.files.push(BinderFile {
        id: 1,
        name: Some("external.txt".into()),
        bytes: b"external edit".to_vec(),
        ..BinderFile::default()
    });
    let competing = binder.to_bytes().unwrap();
    let target = world.folder.join("project").join(path);
    let files = world.read(|project, _| project.parts.get::<ProjectFiles>().unwrap().clone());
    let (other, saved) = (competing.clone(), target.clone());
    files.before_write(move |_| {
        fs::write(&saved, &other).unwrap();
        Ok(())
    });
    let failed = world.save();
    assert_eq!(failed.failed[0].error.code, ErrorCode::Conflict);
    assert!(failed.saved.is_empty());
    assert_eq!(world.unsaved().len(), 1);
    assert_eq!(fs::read(&target).unwrap(), competing);

    files.before_write(|_| Ok(()));
    assert_eq!(world.save().saved.len(), 1);
    let current = Bnd4::from_bytes(&fs::read(&target).unwrap()).unwrap();
    assert_eq!(current.files[0].bytes, world.gparam(doc).to_bytes().unwrap());
    assert_eq!(current.files[1].bytes, b"external edit");
}

#[test]
fn a_binder_without_the_file() {
    let path = "param/drawparam/m21_00_0000.gparambnd.dcx";
    let entry = |id, name: &str, bytes: &[u8]| BinderFile {
        id,
        name: Some(format!(r"N:\SPRJ\data\param\drawparam\{name}")),
        bytes: bytes.to_vec(),
        ..BinderFile::default()
    };
    let content = sample(GparamVersion::V3).to_bytes().unwrap();
    let binder = |files| Bnd4 { files, ..Bnd4::default() }.to_bytes().unwrap();
    let empty = binder(vec![entry(0, "other.gparam", &content)]);
    let world = World::new(ProjectType::BB, &[(&format!("game/{path}"), &empty)]);
    let error = open(&world.cx(), &VfsPath::new(path).unwrap()).unwrap_err();
    assert!(error.message.contains("m21_00_0000"), "{error:?}");

    // Of files with the same name only the loaded one changes, and copies of it. Others don't, whatever they contain
    let files = vec![
        entry(0, "M21_00_0000.gparam", &content),
        entry(1, "m21_00_0000.txt", b"text"),
        entry(2, r"copy\m21_00_0000.gparam", &content),
        entry(3, "m21_00_0001.gparam", &content),
    ];
    let world = World::new(ProjectType::BB, &[(&format!("game/{path}"), &binder(files))]);
    let doc = world.open(path);
    let group = ids(&world, doc, 0).0;
    world.run(HISTORY, |project| GparamEdit::delete_groups(project, &[group])).unwrap();
    assert_eq!(world.save().saved.len(), 1);
    let saved = Bnd4::from_bytes(&fs::read(world.folder.join("project").join(path)).unwrap()).unwrap();
    let new = world.gparam(doc).to_bytes().unwrap();
    assert!(saved.files[0].bytes == new && saved.files[1].bytes == b"text" && saved.files[2].bytes == new);
    assert!(saved.files[3].bytes == content);

    // Another program changed the binder since
    world.undo(HISTORY);
    let saved = world.folder.join("project").join(path);
    fs::write(&saved, binder(vec![entry(0, "lock.txt", b""), entry(1, "m21_00_0000.gparam", b"")])).unwrap();
    assert_eq!(world.save().saved.len(), 1);
    let read = Bnd4::from_bytes(&fs::read(&saved).unwrap()).unwrap();
    assert!(read.files[0].bytes.is_empty() && read.files[1].bytes == content);
    world.redo(HISTORY);
    let two = vec![entry(0, "m21_00_0000.txt", b"text"), entry(1, "m21_00_0000.gparam", b"")];
    fs::write(&saved, binder(two)).unwrap();
    assert_eq!(world.save().saved.len(), 1);
    let two = Bnd4::from_bytes(&fs::read(&saved).unwrap()).unwrap();
    assert!(two.files[0].bytes == b"text" && two.files[1].bytes == new);

    world.undo(HISTORY);
    fs::write(&saved, &empty).unwrap();
    assert_eq!(world.save().failed[0].error.code, ErrorCode::Invalid);
    fs::write(&saved, b"BND4 and nothing else").unwrap();
    let failed = world.save().failed.remove(0).error;
    assert_eq!(failed.message, format!("Failed to read container file: /{path}"));
    assert_eq!(world.unsaved().len(), 1);
}
