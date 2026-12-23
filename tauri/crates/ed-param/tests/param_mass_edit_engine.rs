//! `tests/fixtures/mass_edit_engine` is made by `parity-app/Generators/ParamMassEditEngine.cs`: what scripts do in the C# in a
//! small project of Elden Ring, with the params of one game version and of several, and what its operations make of values.
//! `replace.json` is tested in `search_engine/pattern.rs`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ed_param::bank::{load_other, ParamBanks, ParamDoc, ParamEditor};
use ed_param::edit_core::{Clipboard, IfTaken, InsertRows, NewNames, ParamField, ParamViews, Place, HISTORY};
use ed_param::mass_edit_engine::*;
use ed_param::search_engine::Variables;
use flate2::read::GzDecoder;
use parking_lot::Mutex;
use sb_contract::list::SelectMode;
use sb_contract::*;
use sb_edit::Edit;
use sb_io::SoulsFile;
use sb_params::paramdef::DefType;
use sb_params::{DetachedRow, Value};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_settings::{Localization, Settings};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;

const PARAMS: [&str; 5] =
    ["EquipParamAccessory", "EquipMtrlSetParam", "ShopLineupParam", "GrassTypeParam", "MenuPropertyLayoutParam"];

#[test]
fn bindings_are_current() {
    assert_bindings("ed-param/mass_edit_engine", ed_param::mass_edit_engine::register);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Scripts {
    files: BTreeMap<String, String>,
    scripts: Vec<Case>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    context: String,
    script: String,
    outcome: String,
    text: String,
    params: BTreeMap<String, Vec<String>>,
    clipboard: Option<Vec<String>>,
    variables: Option<Vec<String>>,
}

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mass_edit_engine").join(format!("{name}.json.gz"));
    serde_json::from_reader(GzDecoder::new(fs::File::open(path).unwrap())).unwrap()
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

#[derive(Default)]
struct Events(Mutex<Vec<Event>>);

impl EventSink for Events {
    fn send(&self, event: &Event) {
        self.0.lock().push(event.clone());
    }
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
    events: Arc<Events>,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl World {
    fn new() -> Self {
        Self::of(&fixture::<Scripts>("scripts").files)
    }

    fn of(files: &BTreeMap<String, String>) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("param-mass-edit-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        for (path, data) in files {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), from_base64(data)).unwrap();
        }
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        ed_param::register(&mut registry);
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let events = Arc::new(Events::default());
        host.subscribe(events.clone());
        let model = |name: &str| {
            let descriptor = Descriptor {
                project_type: ProjectType::ER,
                project_path: folder.join(name).display().to_string(),
                data_path: folder.join("game").display().to_string(),
                enable_param_editor: true,
                ..Descriptor::default()
            };
            ProjectModel::open(&descriptor, &host.shared.get::<Settings>(), &english(), |_| Ok(())).unwrap().0
        };
        let project = model("project");
        let fill = |to: &mut Project| {
            to.parts.insert(project.files.clone());
            to.parts.insert(project);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let other = model("other").files;
        let world = Self { host, id, folder, events };
        let cx = TaskContext::detached(&world.host, Some(id));
        ParamEditor.load(&cx).unwrap();
        load_other(&cx, "other", &other).unwrap();
        world
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> R) -> R {
        self.host.edit_project(self.id, |project| Ok(edit(project))).unwrap()
    }

    fn read<R>(&self, read: impl FnOnce(&Project, &ParamBanks) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project, project.parts.get::<ParamBanks>()?))).unwrap()
    }

    fn call<T: DeserializeOwned>(&self, name: &str, args: serde_json::Value) -> Result<T> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?.into_json()?;
        Ok(serde_json::from_str(&answer).unwrap())
    }

    fn apply(&self, script: &str) -> MassEditResult {
        self.edit(|project| apply(project, 0, script)).unwrap()
    }

    /// Runs a script that works.
    fn run(&self, script: &str) -> MassEditResult {
        let result = self.apply(script);
        assert_eq!(result.outcome, Outcome::Success, "{script}: {}", result.text);
        result
    }

    /// The steps that can be undone and redone.
    fn steps(&self) -> String {
        let steps = self.read(|project, _| project.steps(HISTORY));
        serde_json::to_string(&(steps.undo, steps.redo)).unwrap()
    }

    /// The first line of what a script that doesn't work says.
    fn fails(&self, script: &str) -> String {
        let result = self.apply(script);
        assert_ne!(result.outcome, Outcome::Success, "{script}: {}", result.text);
        assert_eq!((result.changed, result.params.len()), (0, 0));
        let on_line = "Error on line 1\n";
        result.text.strip_prefix(on_line).unwrap_or(&result.text).lines().next().unwrap().to_owned()
    }

    fn undo(&self) -> bool {
        self.edit(|project| project.undo(HISTORY)).unwrap().is_some()
    }

    fn redo(&self) -> bool {
        self.edit(|project| project.redo(HISTORY)).unwrap().is_some()
    }

    /// The texts of a field in all rows of a param.
    fn values(&self, param: &str, field: &str) -> Vec<String> {
        self.read(|_, banks| {
            let param = banks.primary.get(param).unwrap().param();
            let field = ParamField::of(param, field).unwrap();
            (0..param.rows().len()).map(|index| field.value(param, index).unwrap().to_string()).collect()
        })
    }

    /// What is shown, selected, copied and defined before a case.
    fn prepare(&self, context: &str) {
        self.edit(|project| {
            let id = |project: &Project, param: &str| {
                project.parts.get::<ParamBanks>().unwrap().primary.get(param).unwrap().id
            };
            let select = |project: &mut Project, param: &str, rows: &[usize]| {
                let doc = id(project, param);
                let uids = project.parts.get::<ParamBanks>().unwrap().doc(doc).unwrap().rows().to_vec();
                let rows: Vec<_> = rows.iter().map(|row| uids[*row]).collect();
                ParamViews::update(project, 0, |view| {
                    view.select_param(doc);
                    view.select(&rows, SelectMode::Replace, None);
                })
                .unwrap();
            };
            let copies = |project: &Project, param: &str, count: usize| {
                let doc = project.parts.get::<ParamBanks>().unwrap().primary.get(param).unwrap();
                let rows = (0..count).map(|index| doc.param().copy_row(index).unwrap()).collect();
                Clipboard { param: Some(doc.id), rows }
            };
            let mut clipboard = Clipboard::default();
            let mut variables = Variables::default();
            match context {
                "" => {
                    select(project, PARAMS[0], &[3, 1]);
                    clipboard = copies(project, PARAMS[1], 2);
                    let defined =
                        [("x", Value::I32(100)), ("name", Value::Text("Sword".to_owned())), ("half", Value::F64(0.5))];
                    variables.0.extend(defined.map(|(name, value)| (name.to_owned(), value)));
                }
                "shop" => {
                    select(project, PARAMS[2], &[0, 2, 1]);
                    clipboard = copies(project, PARAMS[2], 3);
                }
                _ => select(project, PARAMS[0], &[]),
            }
            project.parts.insert(clipboard);
            project.parts.insert(variables);
        });
    }
}

type Row = (i32, String, Vec<(String, String)>);

fn read_row(doc: &ParamDoc, row: &DetachedRow) -> Row {
    let param = doc.param();
    let field = |column: &sb_params::Column| {
        let value = column.read(&row.data, param.big_endian).unwrap();
        (param.field(column).unwrap().internal_name.clone(), value.to_string())
    };
    (row.id, row.name.clone().unwrap_or_default(), param.columns().iter().map(field).collect())
}

fn read_rows(doc: &ParamDoc) -> Vec<Row> {
    (0..doc.rows().len()).map(|index| read_row(doc, &doc.param().copy_row(index).unwrap())).collect()
}

/// The row as in the fixture, with the fields in which it differs from the first one with its ID, or else from the first one.
fn line((id, name, fields): &Row, before: &[Row]) -> String {
    let other = before.iter().find(|row| row.0 == *id).unwrap_or(&before[0]);
    let changed = fields.iter().zip(&other.2).filter(|(field, other)| field != other);
    let changed: String = changed.map(|((name, value), _)| format!("|{name}={value}")).collect();
    format!("{id}|{name}{changed}")
}

fn changes(before: &[Row], after: &[Row]) -> Vec<String> {
    let ids = |rows: &[Row]| rows.iter().map(|row| row.0.to_string()).collect::<Vec<_>>().join(" ");
    let mut lines = Vec::new();
    if ids(before) != ids(after) {
        lines.push(ids(after));
    }
    let old: Vec<_> = before.iter().map(|row| line(row, before)).collect();
    let new = after.iter().map(|row| line(row, before)).enumerate().filter(|(_, line)| !old.contains(line));
    lines.extend(new.map(|(index, line)| format!("{index}: {line}")));
    lines
}

/// Everything that a script can change, written as in the fixture.
#[derive(Debug, Clone, PartialEq)]
struct State {
    params: BTreeMap<String, Vec<Row>>,
    clipboard: Vec<Row>,
    copied: String,
    variables: Vec<String>,
}

fn state(world: &World) -> State {
    world.read(|project, banks| {
        let params = banks.primary.docs().map(|doc| (doc.name.clone(), read_rows(doc)));
        let clipboard = project.parts.get::<Clipboard>().unwrap();
        let doc = clipboard.param.map(|doc| banks.doc(doc).unwrap());
        let variables = project.parts.get::<Variables>().unwrap().0.iter().map(|(name, value)| {
            let kind = match value {
                Value::I32(_) => "Int32",
                Value::F64(_) => "Double",
                _ => "String",
            };
            format!("{name}:{kind}={value}")
        });
        State {
            params: params.collect(),
            clipboard: clipboard.rows.iter().map(|row| read_row(doc.unwrap(), row)).collect(),
            copied: doc.map(|doc| doc.name.clone()).unwrap_or_default(),
            variables: variables.collect(),
        }
    })
}

/// Runs a script and says what it did as the fixture does. Everything is as before then.
fn try_script(world: &World, context: &str, script: &str) -> Case {
    world.prepare(context);
    let before = state(world);
    let result = world.apply(script);
    let after = state(world);
    let params = before.params.iter().map(|(name, rows)| (name.clone(), changes(rows, &after.params[name])));
    let copies = |state: &State| {
        let of = |row| line(row, &before.params[&state.copied]);
        std::iter::once(state.copied.clone()).chain(state.clipboard.iter().map(of)).collect::<Vec<_>>()
    };
    let case = Case {
        context: context.to_owned(),
        script: script.to_owned(),
        outcome: match result.outcome {
            Outcome::Success => "SUCCESS",
            Outcome::ParseError => "PARSEERROR",
            Outcome::OperationError => "OPERATIONERROR",
        }
        .to_owned(),
        text: result.text,
        params: params.filter(|(_, lines)| !lines.is_empty()).collect(),
        clipboard: Some(copies(&after)).filter(|copied| *copied != copies(&before)),
        variables: Some(after.variables.clone()).filter(|variables| *variables != before.variables),
    };
    assert_eq!(world.undo(), result.changed > 0, "a step for {script}");
    assert_eq!(state(world).params, before.params, "after the undo of {script}");
    case
}

/// Whether a text is that of the C#, apart from the exceptions in it. The generator left only their types.
fn is_like(csharp: &str, text: &str) -> bool {
    let csharp = csharp.replace(" () (line ", " (<>) (line ");
    let Some((start, rest)) = csharp.split_once('<') else { return csharp == text };
    let Some((kind, end)) = rest.split_once('>').filter(|(kind, _)| !kind.contains(' ')) else { return csharp == text };
    assert!(kind.is_empty() || kind.ends_with("Exception"), "{csharp}");
    let why = text.strip_prefix(start).and_then(|text| text.strip_suffix(end));
    why.is_some_and(|why| !why.is_empty() && !why.contains('\n') && !why.contains("PARAM_"))
}

/// Makes of what the C# does what is done here, where that differs on purpose. The top of `mass_edit_engine/mod.rs` has the
/// reasons. What an exception says is left to [`is_like`].
fn instead(case: &mut Case) {
    let succeeds = |case: &mut Case, text: &str| {
        case.outcome = "SUCCESS".to_owned();
        case.text = text.to_owned();
    };
    let lines = |lines: &[&str]| Some(lines.iter().map(|line| (*line).to_owned()).collect::<Vec<_>>());
    let say = |case: &mut Case, csharp: &str, here: &str| {
        assert!(case.text.contains(csharp), "{case:?}");
        case.text = case.text.replace(csharp, here);
    };
    match case.script.as_str() {
        // Those needed and those there were mixed up
        "newvar" => say(case, "read 2, expected 0", "read 0, expected 2"),
        "newvar a" => say(case, "read 2, expected 1", "read 1, expected 2"),
        "newvar a:max" => say(case, "Expected 0", "Expected 2"),
        "newvar a:field weight" | "newvar a:average weight all" => {
            say(
                case,
                "Couldn't find field weight.",
                "variables have no param and no rows, so this can't be used for them",
            );
        }
        script if script.ends_with("= field") => say(case, "Expected 0", "Expected 1"),
        script if script.ends_with("= max weight") || script.ends_with("= random 1") => {
            say(case, "Expected 1", "Expected 2");
        }
        // The first field that fails is one of few bits, where the C# cut the number off
        script if script.ends_with("!modified: = 5") || script.ends_with("id 100: .*: = 100") => {
            say(case, "disableParamReserve2", "disableParam_NT");
        }
        // Global operations behind a space
        script if script.ends_with("copy; clear") => {
            succeeds(case, "0 cells affected.");
            case.clipboard = lines(&[""]);
        }
        script if script.ends_with("= $a; clearvars") => {
            succeeds(case, "1 cells affected.\n  EquipParamAccessory: 1 field(s) in 1 row(s)");
            let row = lines(&["3: 300|[Boss] Key 鍵|weight=300"]).unwrap();
            case.params.insert("EquipParamAccessory".to_owned(), row);
            case.variables = lines(&[]);
        }
        // `clear` behind the comments at the start
        script if script.starts_with("##") && script.contains("\nclear;") && case.context.is_empty() => {
            case.clipboard = lines(&[""]);
        }
        // In the C# the name of the variable is the value of `x`, `100`
        "vars $x: + 1" => case.variables = lines(&["x:Int32=101", "name:String=Sword", "half:Double=0.5"]),
        // The messages of the search are its own
        "auxparam nobody .*: all: paste" => {
            say(
                case,
                "The given key 'nobody' was not present in the dictionary.",
                "Couldn't find auxiliary bank: nobody",
            );
        }
        script if script.contains(" (: ") => {
            let here = "the pattern has a ( or ) without the other one. Write \\( or \\) to search for one";
            say(case, "Invalid pattern '^($' at offset 3. Not enough )'s.", here);
        }
        _ => {}
    }
    if case.outcome != "SUCCESS" {
        (case.clipboard, case.variables) = (None, None);
    }
}

#[test]
fn scripts_do_what_csharp_does() {
    compare(fixture("scripts"), instead);
}

/// The game, the project and the other one don't have the same versions of the params.
#[test]
fn versions_can_be_mixed() {
    for (world, scripts) in fixture::<Vec<Scripts>>("versions").into_iter().enumerate() {
        compare(scripts, |case| instead_with_versions(world, case));
    }
}

/// As [`instead`], where a param doesn't have a field that another one has. The C# took it for modified, and read what the
/// row had in this place. When it was one of bytes, the search failed for the whole row.
fn instead_with_versions(world: usize, case: &mut Case) {
    const WOLF: &str = "0: 1000|wolf|npcParamId=7|dopingSpEffect_lv0=100";
    let is_merge = case.script.contains("auxmodified");
    // The changes, the params with fields that were left out, and the changed rows that the C# doesn't have
    let (text, left_out, rows) = match (world, case.script.as_str()) {
        (0 | 1, _) if is_merge => (
            "9 cells affected.\n  BuddyParam: 2 field(s) in 1 row(s), 2 row(s) added\n  \
            EquipParamAccessory: 0 field(s) in 0 row(s), 3 row(s) added\n  \
            SwordArtsParam: 1 field(s) in 1 row(s), 1 row(s) added",
            &["BuddyParam", "SwordArtsParam"][..=world],
            &[WOLF][..],
        ),
        (_, _) if is_merge => (
            "9 cells affected.\n  BuddyParam: 3 field(s) in 2 row(s), 1 row(s) added\n  \
            EquipParamAccessory: 0 field(s) in 0 row(s), 3 row(s) added\n  SwordArtsParam: 2 field(s) in 2 row(s)",
            &[][..],
            &[WOLF, "1: 2000|jar|y_angle=0.5"][..],
        ),
        (_, "BuddyParam: id 1000: arenaHostileSpEffect_5: = aux other") => {
            ("0 cells affected.", &["BuddyParam"][..], &[][..])
        }
        (_, "SwordArtsParam: id 100: swordArtsTypeNew: = aux other") => {
            ("0 cells affected.", &["SwordArtsParam"][..], &[][..])
        }
        (_, "SwordArtsParam: id 100: iconId|swordArtsTypeNew|useMagicPoint_L1: + aux other") => (
            "2 cells affected.\n  SwordArtsParam: 2 field(s) in 1 row(s)",
            &["SwordArtsParam"][..],
            &["0: 100|roar|useMagicPoint_L1=13|iconId=120"][..],
        ),
        (_, "SwordArtsParam: id 100: .*: = aux other") => (
            "2 cells affected.\n  SwordArtsParam: 2 field(s) in 1 row(s)",
            &["SwordArtsParam"][..],
            &["0: 100|roar|textId=1|useMagicPoint_L1=9"][..],
        ),
        (_, "BuddyParam: id 1000: modified: = vanilla") => (
            "1 cells affected.\n  BuddyParam: 1 field(s) in 1 row(s)",
            &["BuddyParam"][..],
            &["0: 1000|wolf|x_offset=1"][..],
        ),
        (_, "SwordArtsParam: modified: modified: = vanilla") => (
            "1 cells affected.\n  SwordArtsParam: 1 field(s) in 1 row(s)",
            &["SwordArtsParam"][..],
            &["0: 100|roar|textId=1"][..],
        ),
        _ => return,
    };
    case.outcome = "SUCCESS".to_owned();
    case.text = text.to_owned();
    if !left_out.is_empty() {
        let header = "Some fields were left as they are, because the other version of the param doesn't have them:";
        case.text += &format!("\n{header}\n- {}", left_out.join("\n- "));
    }
    let rows = rows.iter().map(|row| (*row).to_owned());
    if is_merge {
        // Behind the IDs. The rest was right, but for a field that got what was in the place of a part of it
        case.params.get_mut("BuddyParam").unwrap().splice(1..1, rows);
        let swords = case.params.get_mut("SwordArtsParam").unwrap();
        swords[0] = swords[0].replace("|shieldIconType=-56", "");
    } else {
        case.params = BTreeMap::from([(left_out[0].to_owned(), rows.collect())]);
        case.params.retain(|_, rows: &mut Vec<_>| !rows.is_empty());
    }
}

/// Every script is tried first, which changes nothing and says the same.
fn compare(Scripts { files, scripts }: Scripts, instead: impl Fn(&mut Case)) {
    let world = World::of(&files);
    let mut wrong = Vec::new();
    for mut case in scripts {
        let tried = without_a_trace(&world, &case.context, &case.script);
        let here = try_script(&world, &case.context, &case.script);
        let header = if here.outcome == "SUCCESS" { "Preview only. Nothing was changed:\n" } else { "" };
        assert_eq!(tried.text, format!("{header}{}", here.text));
        instead(&mut case);
        let is_same = is_like(&case.text, &here.text)
            && (&case.outcome, &case.params, &case.clipboard, &case.variables)
                == (&here.outcome, &here.params, &here.clipboard, &here.variables);
        if !is_same {
            wrong.push(format!("C#   {case:?}\nhere {here:?}\n"));
        }
    }
    assert!(wrong.is_empty(), "{} are different:\n{}", wrong.len(), wrong.join("\n"));
}

/// A preview, after which everything has to be as it was.
fn without_a_trace(world: &World, context: &str, script: &str) -> MassEditResult {
    world.prepare(context);
    let look = || {
        let around = world.read(|project, banks| {
            let bytes: Vec<_> =
                banks.primary.docs().map(|doc| (doc.param().to_bytes().unwrap(), doc.rows().to_vec())).collect();
            let documents = project.documents();
            let documents: Vec<_> =
                documents.ids().map(|doc| (doc, documents.is_unsaved(doc), documents.version(doc))).collect();
            let clipboard = project.parts.get::<Clipboard>().unwrap().rows.clone();
            (bytes, documents, clipboard)
        });
        (around, world.steps(), state(world))
    };
    let before = look();
    world.events.0.lock().clear();
    let result = world.edit(|project| preview(project, 0, script)).unwrap();
    assert!(before == look(), "the preview of {script} left something");
    assert_eq!(world.events.0.lock().len(), 0, "events of the preview of {script}");
    result
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Operations {
    values: Vec<String>,
    results: Vec<OperationCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OperationCase {
    operation: String,
    args: Vec<String>,
    results: String,
}

/// `s8 5`, `bytes [1|2]`
fn value(text: &str) -> Value {
    let (kind, text) = text.split_once(' ').unwrap();
    let kind = match kind {
        "s8" => DefType::S8,
        "u8" => DefType::U8,
        "s16" => DefType::S16,
        "u16" => DefType::U16,
        "s32" => DefType::S32,
        "u32" => DefType::U32,
        "f32" => DefType::F32,
        "f64" => DefType::F64,
        "bytes" => return Value::parse_bytes(text, text.split('|').count()).unwrap(),
        _ => DefType::FixStr,
    };
    Value::Text(text.to_owned()).convert(kind, false).unwrap()
}

#[test]
fn operations_give_what_csharp_gives() {
    let words = Localization::default();
    let Operations { values, results } = fixture("operations");
    let operations: Vec<_> = help().into_iter().filter(|help| help.kind == OperationKind::Field).collect();
    assert!(operations.iter().all(|help| results.iter().any(|case| case.operation == help.name)));
    for OperationCase { operation, args, results } in results {
        assert_eq!(results.split('\t').count(), values.len());
        for (text, csharp) in values.iter().zip(results.split('\t')) {
            let value = value(text);
            let is_text = matches!(value, Value::Text(_));
            let is_whole = !is_text && !matches!(value, Value::F32(_) | Value::F64(_) | Value::Bytes(_));
            let expected = match (operation.as_str(), args[0].as_str()) {
                // The C# writes the number anew
                ("+", more) if is_text => format!("{value}{more}"),
                // The C# can't choose between two overloads
                ("round", "0" | "1" | "2" | "15") | ("ceil" | "floor", _) if is_whole => value.to_string(),
                _ => csharp.to_owned(),
            };
            let result = operate(&operation, &value, &args, &words);
            let here = result.as_ref().map_or("<error>".to_owned(), Value::to_string);
            assert_eq!(here, expected, "{text} {operation} {args:?}");
            if let Ok(result) = result {
                assert_eq!(std::mem::discriminant(&result), std::mem::discriminant(&value));
            }
        }
    }
    assert!(operate("?", &Value::I32(1), &[], &words).is_err());
    assert!(operate("scale", &Value::I32(1), &["1".to_owned()], &words).is_err());
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TemplateCase {
    /// Only those that come with Smithbox have one: `ER/GenerateAffinity.txt`.
    name: String,
    text: String,
    preamble: Vec<String>,
    inputs: Vec<(String, String)>,
    script: String,
}

#[test]
fn templates_are_read_like_in_csharp() {
    for case in fixture::<Vec<TemplateCase>>("templates") {
        let template = Template::parse("a", &case.text);
        assert_eq!((&template.preamble, &template.inputs), (&case.preamble, &case.inputs), "{:?}", case.text);
        // The first command of the C# is a comment, up to the first `;`
        let script = case.script.replacen("\nclear;\nclearvars;\n", "\nclearvars;\n", 1);
        assert_eq!(template.script(), script);
    }
}

/// The comments in them have no `;`, so in the C# the commands behind them find nothing.
#[test]
fn understands_the_scripts_of_smithbox() {
    let world = World::new();
    world.prepare("");
    let mut scripts = fixture::<Vec<TemplateCase>>("templates");
    scripts.retain(|case| !case.name.is_empty());
    assert_eq!(scripts.len(), 6);
    for TemplateCase { name, text, .. } in scripts {
        let mut template = Template::parse("a", &text);
        for (_, value) in &mut template.inputs {
            *value = value.replace("mod", "other");
        }
        let result = world.apply(&template.script());
        // Two of them look up armor and weapons, which this project doesn't have
        let missing = match &*name {
            "ER/GenerateAlteration.txt" => "on line 21: Couldn't find param EquipParamProtector.",
            "ER/GenerateAffinity.txt" => "on line 40: Couldn't find param EquipParamWeapon.",
            _ => "",
        };
        let expected = if missing.is_empty() { Outcome::Success } else { Outcome::ParseError };
        assert_eq!(result.outcome, expected, "{name}: {}", result.text);
        assert!(
            result.text.contains(missing) && !result.text.contains("Some searches failed"),
            "{name}: {}",
            result.text
        );
    }
}

#[test]
fn a_template_can_use_what_is_copied() {
    let world = World::new();
    world.prepare("");
    let text = "##Paste the copied rows 1000 further\n\nclipboard: ID: + 1000;\nclipboard: paste;";
    assert_eq!(world.run(&Template::parse("a", text).script()).changed, 4);
    assert_eq!(world.values("EquipMtrlSetParam", "ID"), ["100", "200", "300", "1100", "1200"]);
}

#[test]
fn a_script_is_one_step() {
    let world = World::new();
    let script = "## Everything at once\nEquipParamAccessory: id 200: copyN 2;\n clipboard: ID: + rowIndex; clipboard: ID: + 1;\n\
        clipboard: Name: + _new; clipboard: paste; EquipParamAccessory: id 201: weight: = 7;\n\
        EquipParamAccessory: id 100: ID: = 150; GrassTypeParam: all: model0Name: = AEG9; EquipMtrlSetParam: all: pad_id: = [1|1|1|1|1|1|1|1];\n\
        ShopLineupParam: id [12]: paste; newvar done:1";
    world.prepare("");
    let before = state(&world);
    let unsaved = || {
        world.read(|project, _| {
            let documents = project.documents();
            documents.ids().filter(|doc| documents.is_unsaved(*doc)).count()
        })
    };
    world.events.0.lock().clear();
    let result = world.run(script);
    let after = state(&world);
    assert_eq!(result.changed, 17);
    let stats = |param: &str, rows, fields, added| ParamStats { param: param.to_owned(), rows, fields, added };
    let expected = [
        stats("EquipParamAccessory", 5, 8, 2),
        stats("EquipMtrlSetParam", 3, 3, 0),
        stats("GrassTypeParam", 2, 2, 0),
        stats("ShopLineupParam", 0, 0, 2),
    ];
    assert_eq!(result.params.iter().map(|stats| stats.fields + stats.added).sum::<usize>(), result.changed);
    assert_eq!(result.params, expected);
    assert_eq!(unsaved(), 4);
    let changed = world.events.0.lock().iter().filter(|event| matches!(event, Event::DocChanged(_))).count();
    assert_eq!(changed, 1, "one event for all of it");
    let name = "Mass Edit: ## Everything at once EquipParamAccessory: id 200: copyN 2; ...";
    let steps = world.steps();
    assert!(steps.starts_with("[[{") && steps.contains(name) && steps.contains("newvar done:1"), "{steps}");
    assert_eq!(steps.matches("Mass Edit").count(), 1);
    for _ in 0..2 {
        assert!(world.undo());
        let undone = state(&world);
        assert_eq!(undone.params, before.params);
        assert_eq!(undone.clipboard.iter().map(|row| (row.0, &*row.1)).collect::<Vec<_>>(), [(200, "Shield"); 2]);
        assert_eq!(unsaved(), 0);
        assert!(world.redo());
        assert_eq!(state(&world), after);
        assert_eq!(unsaved(), 4);
    }
    // Something else was copied in the meantime
    assert!(world.undo());
    world.prepare("shop");
    let copied = state(&world).clipboard;
    assert!(world.redo());
    assert_eq!(state(&world).clipboard, copied);
    assert_eq!(state(&world).params, after.params);
}

/// Beside the params that is what is copied and the variables, which the C# doesn't put back.
#[test]
fn a_script_that_fails_changes_nothing() {
    let world = World::new();
    world.prepare("");
    world.run("EquipParamAccessory: id 200: weight: = 3");
    let before = state(&world);
    let steps = world.steps();
    let script = "EquipParamAccessory: all: copy; clipboard: ID: + 1; newvar x:5; EquipParamAccessory: all: paste;\n\
        clearvars; EquipParamAccessory: id 200: weight: = $x";
    let result = world.apply(script);
    assert_eq!(result.outcome, Outcome::ParseError);
    let expected = "Unknown parsing error on line 6: there is no mass edit variable named \"$x\"\n\
        Failing command (6): EquipParamAccessory: id 200: weight: = $x\n\
        The commands before this one were undone, so no params were changed.";
    assert_eq!(result.text, expected);
    assert_eq!(state(&world), before);
    assert_eq!(world.steps(), steps);
    let unknown = world.edit(|project| apply(project, 7, "clear"));
    assert_eq!(unknown.unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(world.edit(|project| preview(project, 7, "")).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(state(&world), before);
}

/// Where the C# shows an exception.
#[test]
fn says_what_is_wrong() {
    let world = World::new();
    world.prepare("");
    let a = "EquipParamAccessory";
    let cell = |script: &str, field: &str, what: &str| {
        let operation = script.rsplit(": ").next().unwrap().replace(':', " ");
        let expected = format!("Couldn't perform operation {operation} on {field} ({what}) (line 1).");
        assert_eq!(world.fails(script), expected);
    };
    cell(&format!("{a}: id 300: sellValue: = 1.5"), "field sellValue", "\"1.5\" isn't a whole number");
    cell(&format!("{a}: id 300: iconId: + 1"), "field iconId", "65536 doesn't fit here. It has to be from 0 to 65535");
    cell(&format!("{a}: id 300: iconId: = -1"), "field iconId", "-1 doesn't fit here. It has to be from 0 to 65535");
    cell(
        &format!("{a}: id 500: compTrophySedId: * 2"),
        "field compTrophySedId",
        "-256 doesn't fit here. It has to be from -128 to 127",
    );
    cell(
        &format!("{a}: id 300: showDialogCondType: + 1"),
        "field showDialogCondType",
        "4 doesn't fit here. It has to be from 0 to 3",
    );
    cell(
        &format!("{a}: id 300: sellValue: / 0"),
        "field sellValue",
        "-Infinity doesn't fit here. It has to be from -2147483648 to 2147483647",
    );
    cell(&format!("{a}: id 300: weight: = x"), "field weight", "\"x\" isn't a number");
    cell(&format!("{a}: id 300: weight: - x"), "field weight", "\"x\" isn't a number");
    cell(
        &format!("{a}: id 300: weight: round 16"),
        "field weight",
        "\"16\" isn't a number of digits. It has to be from 0 to 15",
    );
    cell(&format!("{a}: id 200: Name: * 2"), "Name", "\"Shield\" isn't a number, so this can't be computed");
    cell(&format!("{a}: id 200: Name: replace :x"), "Name", "there is no text to replace. Use + or prepend to add one");
    cell(
        &format!("{a}: id 200: Name: replacex [:x"),
        "Name",
        "the pattern has a [ without its ]. Write \\[ to search for one",
    );
    cell(&format!("{a}: id 200: ID: = x"), "ID", "\"x\" isn't a whole number");
    // `operate` has only the value, so whoever writes it has to ask
    world.read(|_, banks| {
        let words = Localization::default();
        let field = ParamField::of(banks.primary.get(a).unwrap().param(), "showDialogCondType").unwrap();
        let one = ["1".to_owned()];
        let more = |value| check_field(&field, &operate("+", &Value::U8(value), &one, &words).unwrap(), &words);
        assert!(more(2).is_ok() && more(3).is_err());
    });
    let bytes = "\"[1|2]\" isn't valid here. Write 3 numbers from 0 to 255 like [0|0].";
    cell(&format!("{a}: id 200: disableParamReserve2: = [1|2]"), "field disableParamReserve2", bytes);

    let command = |script: &str, what: &str| assert_eq!(world.fails(script), what);
    let argument = |script: &str, what: &str| command(script, &format!("Unknown parsing error on line 1: {what}"));
    let no_rows = "there are no rows to take a value from";
    for function in
        ["average weight", "median weight", "mode weight", "min weight", "max weight", "randFrom ShopLineupParam value"]
    {
        command(&format!("{a}: id 200: weight: = {function} id 9"), no_rows);
    }
    let search = "\"prop nothing 1\": there is no field named \"nothing\" (use \\s for spaces)";
    command(&format!("{a}: id 200: weight: = max weight prop nothing 1"), search);
    let no_order = "the values of the field \"disableParamReserve2\" have no order";
    command(&format!("{a}: id 200: weight: = max disableParamReserve2 all"), no_order);
    command(&format!("{a}: id 200: weight: = median disableParamReserve2 all"), no_order);
    command(&format!("{a}: id 200: weight: = median Name all"), "\"Sword\" isn't a number");
    let for_rows = "variables have no param and no rows, so this can't be used for them";
    for function in ["self", "vanilla", "field ID", "aux other", "mode ID all"] {
        command(&format!("vars x: = {function}"), for_rows);
    }
    argument("vars x: = paramlookup nothing 1 ID", "Couldn't find param nothing.");
    argument("vars x: = paramlookup ShopLineupParam 1.5 ID", "\"1.5\" isn't a whole number");
    argument("vars x: = randFrom nothing ID all", "Couldn't find param nothing.");
    argument("vars x: = $y", "there is no mass edit variable named \"$y\"");
    argument("vars x: = max ID $y", "there is no mass edit variable named \"$y\"");
    command(&format!("{a}: all: copyN 1.5"), "\"1.5\" isn't a whole number");
    command(&format!("{a}: all: copyN 20000"), "80000 rows would be copied. 65535 is the most");
    command(&format!("{a}: all: copyN vanilla"), "Couldn't find the given field or property.");
    let other = "only params of another project match, and those can't be changed. Their rows can be copied and pasted";
    command(&format!("auxparam other {a}: all: weight: = 1"), other);
    // Those of this project are changed, the others left out
    assert_eq!(world.run("!nothing: all: PropertyID: = 1").changed, 2);
}

#[test]
fn reads_what_csharp_does_not() {
    let world = World::new();
    world.prepare("");
    // Comments without a `;`, and line breaks behind functions and in front of global operations
    let script =
        "## a\n## b: c\n\nnewvar y:4; ## in between\n## twice\nEquipParamAccessory: id 200: weight: = $y;\n\nclear;\n\
        EquipParamAccessory: id 300: sortId: = rowIndex\n; EquipParamAccessory: id 200: refId: + 0## not here";
    let result = world.apply(script);
    assert_eq!(result.outcome, Outcome::OperationError);
    assert!(result.text.contains("(\"3000## not here\" isn't a whole number)"), "{}", result.text);
    let result = world.run(script.split_once("\n; ").unwrap().0);
    assert_eq!(result.changed, 1);
    assert_eq!(world.values("EquipParamAccessory", "weight")[2], "4");
    // Whole numbers have nothing to round
    assert_eq!(
        world.run("EquipParamAccessory: all: sellValue: round 2; EquipParamAccessory: all: ID: ceil 0").changed,
        0
    );
    // `ID`, `Name` and bytes in functions
    let names = "EquipParamAccessory: id 200: Name: = ";
    for (function, expected) in [
        ("min ID all", "100"),
        ("max ID !id 500", "400"),
        ("max Name named", "Sword of Night"),
        ("min Name named", "[Boss] Key 鍵"),
        ("randFrom EquipParamAccessory ID id 500", "500"),
        ("randFrom EquipParamAccessory disableParamReserve2 id 500", "[0|0|9]"),
        ("mode disableParamReserve2 !id 200", "[1|2|3]"),
        ("max sellValue id 400", "2147483647"),
        ("\"", "\""),
        ("+ 007", "+ 007"),
    ] {
        world.run(&format!("{names}{function}"));
        assert_eq!(world.values("EquipParamAccessory", "Name")[2], expected, "{function}");
        world.run(&format!("{names}Shield"));
    }
    world.run("EquipParamAccessory: id 200: Name: + 007; vars name: + 1.50");
    assert_eq!(world.values("EquipParamAccessory", "Name")[2], "Shield007");
    assert_eq!(state(&world).variables[1], "name:String=Sword1.50");
    // Each of the rows with one ID has its own row in the game
    world.run("EquipParamAccessory: id 100: Name: = x; EquipParamAccessory: id 100: sortId: = vanilla");
    assert_eq!(world.values("EquipParamAccessory", "sortId")[..2], ["10", "30"]);
    world.run("EquipParamAccessory: id 100: weight: = 5; EquipParamAccessory: id 100: weight: = vanilla");
    assert_eq!(world.values("EquipParamAccessory", "weight")[..2], ["1", "0.1"]);
    // What the commands before changed is modified. In the C# only what was so before the script
    let result = world.run("GrassTypeParam: all: lodRange: = 9; GrassTypeParam: modified: lodRange: = 5");
    assert_eq!(result.changed, 4);
}

/// Copies work without a param in the view, and functions use the param that they are of.
#[test]
fn copies_need_no_param_in_the_view() {
    let world = World::new();
    world.edit(|project| {
        let doc = project.parts.get::<ParamBanks>().unwrap().primary.get("ShopLineupParam").unwrap();
        let clipboard = Clipboard { param: Some(doc.id), rows: vec![doc.param().copy_row(0).unwrap()] };
        project.parts.insert(clipboard);
    });
    let nothing = "no param is shown, so no rows are selected";
    assert_eq!(world.fails("selection: value: = 1"), nothing);
    assert_eq!(world.run("clipboard: value: = max value all; clipboard: ID: = 9; clipboard: paste").changed, 3);
    assert_eq!(world.values("ShopLineupParam", "value"), ["1000", "2500", "999", "2500", "2500"]);
    // A row without a name keeps none
    world.edit(|project| project.parts.get_mut::<Clipboard>().unwrap().rows[0].name = None);
    assert_eq!(world.run("clipboard: Name: = ").changed, 0);
}

#[test]
fn random_values_stay_in_their_bounds() {
    let world = World::new();
    world.prepare("");
    let mut seen = std::collections::BTreeSet::new();
    let mut take = |argument: &str, count: usize| {
        seen.clear();
        for _ in 0..count {
            world.run(&format!("vars name: = {argument}"));
            seen.insert(state(&world).variables[1].split_once('=').unwrap().1.to_owned());
        }
        seen.clone()
    };
    let numbers = take("random -1.5 2", 200);
    assert!(numbers.len() > 150);
    let numbers: Vec<f64> = numbers.iter().map(|number| number.parse().unwrap()).collect();
    assert!(numbers.iter().all(|number| (-1.5..2.0).contains(number)));
    assert!(numbers.iter().any(|number| *number < -0.5) && numbers.iter().any(|number| *number > 1.0));
    assert_eq!(take("randint -1 1", 200).into_iter().collect::<Vec<_>>(), ["-1", "0", "1"]);
    take("randint -2147483648 2147483647", 20);
    let values = take("randFrom ShopLineupParam value all", 200);
    assert_eq!(values.into_iter().collect::<Vec<_>>(), ["1000", "2500", "999"]);
    // Each field has its own
    world.run("EquipParamAccessory: all: refId|sortId|sellValue: = randint 0 1000000000");
    let mut all: Vec<_> =
        ["refId", "sortId", "sellValue"].iter().flat_map(|field| world.values("EquipParamAccessory", field)).collect();
    all.sort();
    all.dedup();
    assert!(all.len() > 15);
}

#[test]
fn many_rows_are_changed_quickly() {
    const COUNT: usize = 60_000;
    let world = World::new();
    world.edit(|project| {
        let doc = project.parts.get::<ParamBanks>().unwrap().primary.get("EquipParamAccessory").unwrap();
        let row = doc.param().copy_row(2).unwrap();
        let rows = (0..COUNT as i32).map(|id| DetachedRow { id: 1000 + id, ..row.clone() }).collect();
        let action = InsertRows::new(doc.id, rows, Place::ById(IfTaken::Next(1)), NewNames::Keep);
        project.execute(HISTORY, Box::new(action)).unwrap();
    });
    let all = "EquipParamAccessory: idrange 1000 100000";
    let timed = |name: &str, run: &dyn Fn()| {
        let start = Instant::now();
        run();
        let time = start.elapsed();
        println!("{name}: {time:?}");
        // With optimization it is about a tenth of a second, and one second for the search
        assert!(time < Duration::from_secs(20), "{name} took {time:?}");
    };
    let expect = |script: &str, count: usize| assert_eq!(world.run(script).changed, count, "{script}");
    timed("one field", &|| expect(&format!("{all}: weight: + 1"), COUNT));
    timed("rows with their own value", &|| expect(&format!("{all}: sortId: = rowIndex"), COUNT - 1));
    timed("several fields", &|| expect(&format!("{all}: refId|sellValue|iconId: + 3"), COUNT * 3));
    timed("a search for values", &|| expect(&format!("{all}: field_value 303: = 5"), COUNT + 1));
    timed("a function", &|| expect(&format!("{all}: weight: = max weight all"), COUNT));
    timed("a replacement", &|| expect(&format!("{all}: Name: replacex ^(S.)i:\"$1_\""), COUNT));
    timed("preview", &|| {
        let result = world.edit(|project| preview(project, 0, &format!("{all}: sortId: + 1"))).unwrap();
        assert_eq!(result.changed, COUNT);
    });
    timed("undo", &|| assert!(world.undo()));
    timed("copy and paste", &|| {
        expect(&format!("{all}: copy; clipboard: weight: = 2; clipboard: paste"), COUNT * 2);
    });
}

#[test]
fn the_window_gets_everything_for_its_menus() {
    let world = World::new();
    world.prepare("");
    let words = world.host.shared.get::<Localization>();
    for help in help() {
        for key in help.args.iter().chain([&help.text]) {
            assert_ne!(words.get(key), *key);
        }
    }
    let answer: serde_json::Value = world.call("param/mass-edit/help", json!(null)).unwrap();
    let of = |list: &str, kind: &str| {
        let all = answer[list].as_array().unwrap().iter().filter(|entry| entry["kind"] == kind);
        all.map(|entry| entry["name"].as_str().unwrap()).collect::<Vec<_>>()
    };
    let field = [
        "=", "+", "-", "*", "/", "%", "scale", "replace", "replacex", "max", "min", "round", "ceil", "floor", "prepend",
    ];
    assert_eq!(of("operations", "Global"), ["clear", "newvar", "clearvars"]);
    assert_eq!(of("operations", "Row"), ["copy", "copyN", "paste"]);
    assert_eq!(of("operations", "Field"), field);
    assert_eq!(of("operations", "Variable"), field);
    assert_eq!(of("operations", "Argument").len(), 18);
    assert_eq!(of("filters", "GivenRows"), ["selection", "clipboard"]);
    assert_eq!(of("filters", "Params").last(), Some(&""));
    let scale = answer["operations"].as_array().unwrap().iter().find(|entry| entry["name"] == "scale").unwrap();
    assert_eq!(scale["args"].as_array().unwrap().len(), 2);
    assert_eq!(answer["others"], json!(["other"]));
    assert_eq!(answer["hasCopies"], json!(true));
    assert_eq!(answer["variables"][2], json!({ "name": "half", "value": "0.5" }));

    let script = json!({ "view": 0, "script": "selection: weight: + 1; clear" });
    let result: serde_json::Value = world.call("param/mass-edit/preview", script.clone()).unwrap();
    assert_eq!(result["outcome"], "Success");
    assert_eq!(world.values("EquipParamAccessory", "weight")[3], "2.5");
    let result: serde_json::Value = world.call("param/mass-edit/apply", script).unwrap();
    let params = json!([{ "param": "EquipParamAccessory", "rows": 2, "fields": 2, "added": 0 }]);
    assert_eq!((&result["changed"], &result["params"]), (&json!(2), &params));
    assert_eq!(world.values("EquipParamAccessory", "weight")[3], "3.5");
    let answer: serde_json::Value = world.call("param/mass-edit/help", json!(null)).unwrap();
    assert_eq!(answer["hasCopies"], json!(false));
}
