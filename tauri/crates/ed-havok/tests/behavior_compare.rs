//! Problems and changes of behavior files, and the game's tables of names. `tests/fixtures/behavior_compare` has what the C#
//! app says about the files in `tests/fixtures/behavior` (tauri/parity-app, HavokBehaviorCompare).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ed_havok::bank::{binder_status, open_binder, open_file, Category, HavokBank, HavokEditor, BEHAVIOR};
use ed_havok::behavior_core::{
    add_names, load_changes, Behavior, BehaviorChange, ChangeIndex, ChangeStatus, FieldChange, FileChanges, NameTable,
    Problem, ProblemKind, Revert, Subject, Symbols,
};
use ed_havok::doc_model::{Draft, HavokAction, HavokDocs, HavokMeta, IndexRole, Order, Place, Step, Walk};
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::*;
use sb_edit::Edit;
use sb_havok::reflection::TypeKind;
use sb_havok::{profile, HavokDocument, HavokProfile, ObjectId, Value};
use sb_io::SoulsFile;
use sb_params::format_f32;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{english, ProjectFiles, VfsPath};
use sb_settings::{Assets, Localization, Settings};
use serde::Deserialize;

const GAMES: [(&str, &HavokProfile); 3] = [("er", &profile::ER), ("ds3", &profile::DS3), ("sdt", &profile::SDT)];

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn json<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    serde_json::from_slice(&fixture(&format!("behavior_compare/{name}.json"))).unwrap()
}

fn localization() -> Arc<Localization> {
    let shared = Shared::default();
    let folder = std::env::temp_dir().join(format!("smithbox-behavior-compare-{}", std::process::id()));
    sb_settings::load_from(&shared, &folder);
    shared.get::<Localization>()
}

fn meta() -> HavokMeta {
    let (meta, problems) = HavokMeta::load(&Assets::path("HAVOK"));
    assert!(problems.is_empty(), "{problems:?}");
    meta
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Answers {
    files: BTreeMap<String, FileAnswers>,
    changes: Vec<Compared>,
    edits: Vec<Edited>,
    lengths: Vec<Vec<String>>,
    bindings: Vec<Vec<String>>,
    nameless: Nameless,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FileAnswers {
    problems: Vec<String>,
    names: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Compared {
    ours: String,
    theirs: String,
    changes: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Edited {
    file: String,
    edits: Vec<String>,
    changes: Vec<String>,
    problems: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Nameless {
    edits: Vec<String>,
    changes: Vec<String>,
}

/// A file whose objects have the numbers that the fixtures call them by.
struct File {
    document: HavokDocument,
    symbols: Symbols,
    objects: Vec<Place>,
    numbers: HashMap<Place, usize>,
}

impl File {
    fn read(name: &str, profile: &'static HavokProfile) -> Self {
        Self::new(HavokDocument::read(&fixture(&format!("behavior/{name}.hkx")), profile, None).unwrap())
    }

    fn new(document: HavokDocument) -> Self {
        let objects: Vec<_> = Walk::new(&document, document.root, Order::Shown).map(|found| found.0).collect();
        Self {
            symbols: Symbols::new(&document).expect("a behavior file"),
            numbers: objects.iter().cloned().zip(0..).collect(),
            document,
            objects,
        }
    }

    fn behavior(&self) -> Behavior<'_> {
        Behavior::new(&self.document, &self.symbols)
    }

    fn problems(&self, meta: &HavokMeta, words: &Localization) -> Vec<String> {
        let problems = self.behavior().problems(meta);
        problems.iter().map(|problem| format!("{}|{}", self.numbers[&problem.object], problem.text(words))).collect()
    }

    /// The names of variables that the file has more than once.
    fn repeated(&self) -> HashSet<&str> {
        let mut seen = HashSet::new();
        let names = self.behavior().names(IndexRole::Variable).unwrap();
        names.iter().filter(|name| !seen.insert(*name)).collect()
    }

    /// Where a value is, as the fixtures have it: `12.m_eventId:-1`.
    fn target(&self, place: &Place) -> String {
        let (list, index) = match place.split_last().unwrap() {
            (list, Step::Item(index)) => (list, index as i32),
            (_, Step::Field(_)) => (place.clone(), -1),
        };
        let (owner, Step::Field(field)) = list.split_last().unwrap() else { panic!("a list in a list") };
        let name = &owner.record(&self.document).unwrap().ty().fields()[usize::from(field)].name;
        format!("{}.m_{name}:{index}", self.numbers[&owner])
    }

    /// The changes and the colours, as the fixtures have them.
    fn changes(&self, original: &Self, meta: &HavokMeta, words: &Localization) -> Vec<String> {
        let index = Arc::new(ChangeIndex::new(&self.behavior(), &original.behavior(), meta));
        let mut lines = Vec::new();
        for change in &index.changes {
            let (kind, number) = match &change.subject {
                Subject::Event(_) => ("Event", None),
                Subject::Variable(_) => ("Variable", None),
                Subject::Object(place) => ("Object", place.as_ref().map(|place| self.numbers[place].to_string())),
            };
            let number = number.as_deref().unwrap_or("-");
            lines.push(format!("{kind}|{:?}|{}|{}|{number}", change.status, change.class, change.name));
            lines.extend(change.fields.iter().map(|field| {
                let target = match &field.revert {
                    Revert::To(place, value) => format!("{}={}", self.target(place), plain_text(value)),
                    Revert::Missing | Revert::Structure => "-".to_owned(),
                };
                format!(" {}|{}|{}|{target}", field.path, field.old.text(words), field.new.text(words))
            }));
        }
        let statuses = |kind: &str, statuses: &mut dyn Iterator<Item = VanillaStatus>| {
            let coloured = statuses.enumerate().filter_map(|(number, status)| match status {
                VanillaStatus::Added => Some(format!("{number}A")),
                VanillaStatus::Modified => Some(format!("{number}M")),
                _ => None,
            });
            format!("{kind} {}", coloured.collect::<Vec<_>>().join(" "))
        };
        let count = |role| self.behavior().names(role).unwrap().len() as i32;
        let changes = FileChanges::Compared(index);
        lines.push(statuses("Objects", &mut self.objects.iter().map(|object| changes.object(object))));
        lines.push(statuses("Events", &mut (0..count(IndexRole::Event)).map(|event| changes.event(event))));
        let mut variables = (0..count(IndexRole::Variable)).map(|variable| changes.variable(variable));
        lines.push(statuses("Variables", &mut variables));
        lines
    }

    /// Leaves out the variables whose names one of the files has twice: C# compares the wrong ones.
    fn without_repeated(&self, original: &Self, lines: &[String]) -> Vec<String> {
        let repeated = &self.repeated() | &original.repeated();
        let names = self.behavior().names(IndexRole::Variable).unwrap();
        let mut kept = Vec::new();
        let mut keep = true;
        for line in lines {
            if let Some(numbers) = line.strip_prefix("Variables ") {
                let is_kept = |number: &&str| {
                    let index = number.trim_end_matches(['A', 'M']).parse();
                    index.is_ok_and(|index| !repeated.contains(names.get(index).unwrap()))
                };
                kept.push(numbers.split(' ').filter(is_kept).collect::<Vec<_>>().join(" "));
                continue;
            }
            if !line.starts_with(' ') {
                let parts: Vec<_> = line.split('|').collect();
                keep = parts[0] != "Variable" || !repeated.contains(parts[3]);
            }
            if keep {
                kept.push(line.clone());
            }
        }
        kept
    }

    /// Makes the edits of a fixture: `12.m_eventId:-1=5` for a field, with an index for an element, and - for one that goes.
    fn edited(&self, edits: &[String]) -> Self {
        let mut draft = Draft::new(&self.document);
        for edit in edits {
            let (number, rest) = edit.split_once('.').unwrap();
            let (field, rest) = rest.split_once(':').unwrap();
            let end = rest[1..].find(['=', '-']).unwrap() + 1;
            let (index, value) = rest.split_at(end);
            let mut place = self.objects[number.parse::<usize>().unwrap()].field(&self.document, field).unwrap();
            if value == "-" {
                draft.remove(&place, index.parse().unwrap()).unwrap();
                continue;
            }
            if index != "-1" {
                place = place.item(index.parse().unwrap());
            }
            let old = place.value(&self.document).unwrap();
            draft.set(&place, self.value(&old, &value[1..])).unwrap();
        }
        let edits = draft.finish().unwrap();
        let mut document = self.document.clone();
        edits.apply_to(&mut document).unwrap();
        Self::new(document)
    }

    /// Takes the names of all objects but one, so that they are parts of that one.
    fn nameless(&self) -> Self {
        let mut draft = Draft::new(&self.document);
        for object in &self.objects {
            let name = object.record(&self.document).unwrap().str("name").ok().flatten();
            if name.is_some_and(|name| name != "Root_SM") {
                draft.set_field(object, "name", Value::String(None)).unwrap();
            }
        }
        let mut document = self.document.clone();
        draft.finish().unwrap().apply_to(&mut document).unwrap();
        Self::new(document)
    }

    fn value(&self, old: &Value, text: &str) -> Value {
        let object = |text: &str| -> ObjectId { self.objects[text.parse::<usize>().unwrap()].as_object().unwrap() };
        match old {
            Value::Bool(_) => (text == "1").into(),
            Value::Int(_) => Value::Int(text.parse().unwrap()),
            Value::UInt(_) => Value::UInt(text.parse().unwrap()),
            Value::Float(_) => Value::Float(text.parse().unwrap()),
            Value::String(_) => Value::String(text.strip_prefix('"').map(Arc::from)),
            Value::Pointer(_) => Value::Pointer(text.strip_prefix('#').map(object)),
            _ => panic!("{old:?} = {text}"),
        }
    }
}

/// As C# writes the value itself.
fn plain_text(value: &Value) -> String {
    match value {
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Int(value) => value.to_string(),
        Value::UInt(value) => value.to_string(),
        Value::Float(value) => format_f32(*value),
        Value::String(text) => text.as_deref().unwrap_or("null").to_owned(),
        Value::Vector4(v) => format!("<{}>", [v.x, v.y, v.z, v.w].map(format_f32).join(", ")),
        _ => panic!("{value:?}"),
    }
}

#[test]
fn problems_and_names() {
    let (meta, words) = (meta(), localization());
    for (game, profile) in GAMES {
        for (name, expected) in json::<Answers>(game).files {
            let file = File::read(&name, profile);
            assert_eq!(file.problems(&meta, &words), expected.problems, "{name}");
            for table in NameTable::ALL {
                let names = file.behavior().table_names(table);
                assert_eq!(names, expected.names[&format!("{table:?}")], "{name} {table:?}");
            }
        }
    }
}

#[test]
fn lists_as_long_as_their_names() {
    let (meta, words) = (meta(), localization());
    let lists =
        ["m_eventInfos", "m_variableInfos", "m_variableBounds", "m_characterPropertyInfos", "m_wordVariableValues"];
    for (game, profile) in GAMES {
        let file = File::read(game, profile);
        let before = file.problems(&meta, &words);
        let lengths = lists.iter().flat_map(|list| [(list, false), (list, true)]);
        for ((list, all), expected) in lengths.zip(json::<Answers>(game).lengths) {
            let mut draft = Draft::new(&file.document);
            for list in file.objects.iter().filter_map(|object| object.field(&file.document, list)) {
                let count = list.items(&file.document).unwrap().len();
                let removed = if all { count } else { count.min(1) };
                (0..removed).for_each(|removed| draft.remove(&list, count - 1 - removed).unwrap());
            }
            let mut document = file.document.clone();
            draft.finish().unwrap().apply_to(&mut document).unwrap();
            let mut problems = File::new(document).problems(&meta, &words);
            problems.retain(|problem| !before.contains(problem));
            assert_eq!(problems, expected, "{game} {list} {all}");
        }
    }
}

/// Bindings to what only the running game has are right, and those to nearly the same are not.
#[test]
fn bindings_to_fields_of_the_running_game() {
    let (meta, words) = (meta(), localization());
    let paths = [
        "isActive",
        "currentStateId",
        "ISACTIVE",
        "CurrentStateID",
        "m_isActive",
        "isActive ",
        "currentState",
        "currentStateId/x",
    ];
    for (game, profile) in GAMES {
        let file = File::read(game, profile);
        let before = file.problems(&meta, &words);
        let mut places = file.objects.iter().filter_map(|object| object.field(&file.document, "memberPath"));
        let binding = places.next().unwrap();
        for (path, expected) in paths.into_iter().zip(json::<Answers>(game).bindings) {
            let mut draft = Draft::new(&file.document);
            draft.set(&binding, path).unwrap();
            let mut document = file.document.clone();
            draft.finish().unwrap().apply_to(&mut document).unwrap();
            let mut problems = File::new(document).problems(&meta, &words);
            problems.retain(|problem| !before.contains(problem));
            assert_eq!(problems, expected, "{game} {path}");
        }
    }
}

/// Going through all states for each transition would take minutes.
#[test]
fn a_state_machine_with_many_states() {
    let meta = meta();
    let mut file = File::read("er", &profile::ER);
    let before = file.behavior().problems(&meta);
    let document = &mut file.document;
    let is_machine = |object: &&Place| object.record(document).unwrap().str("name").ok().flatten() == Some("Root_SM");
    let machine = file.objects.iter().find(is_machine).unwrap().as_object().unwrap();
    let ids = 100_000..120_000;
    for id in ids.clone() {
        let mut transition = document.objects.new_record("hkbStateMachine::TransitionInfo").unwrap();
        // The one before it, and for the first one that isn't there
        transition.set("toStateId", id - 1).unwrap();
        let transitions = document.objects.create("hkbStateMachine::TransitionInfoArray").unwrap();
        document.objects[transitions].list_mut("transitions").unwrap().push(transition);
        let state = document.objects.create("hkbStateMachine::StateInfo").unwrap();
        document.objects[state].set("stateId", id).unwrap();
        document.objects[state].set("transitions", Value::Pointer(Some(transitions))).unwrap();
        document.objects[machine].list_mut("states").unwrap().push(Value::Pointer(Some(state)));
    }
    let file = File::new(file.document);
    let start = Instant::now();
    let mut problems = file.behavior().problems(&meta);
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
    problems.retain(|problem| !before.contains(problem));
    let missing = |problem: &&Problem| matches!(problem.kind, ProblemKind::NoName { role: IndexRole::State, .. });
    let missing: Vec<_> = problems.iter().filter(missing).map(|problem| &problem.kind).collect();
    let [ProblemKind::NoName { index, .. }] = missing[..] else { panic!("{} problems", missing.len()) };
    assert_eq!(*index, ids.start - 1);
}

#[test]
fn changes_against_another_file() {
    let (meta, words) = (meta(), localization());
    for (game, profile) in GAMES {
        for Compared { ours, theirs, changes } in json::<Answers>(game).changes {
            let (file, original) = (File::read(&ours, profile), File::read(&theirs, profile));
            let expected = file.without_repeated(&original, &changes);
            let changes = file.without_repeated(&original, &file.changes(&original, &meta, &words));
            assert_eq!(changes, expected, "{ours} against {theirs}");
        }
    }
}

#[test]
fn changes_and_problems_of_edits() {
    let (meta, words) = (meta(), localization());
    for (game, profile) in GAMES {
        for Edited { file: name, edits, changes, problems } in json::<Answers>(game).edits {
            let original = File::read(&name, profile);
            let file = original.edited(&edits);
            let expected = file.without_repeated(&original, &changes);
            let changes = file.without_repeated(&original, &file.changes(&original, &meta, &words));
            assert_eq!(changes, expected, "{name} {edits:?}");
            assert_eq!(file.problems(&meta, &words), problems, "{name} {edits:?}");
        }
    }
}

#[test]
fn changes_deep_below_an_object() {
    let (meta, words) = (meta(), localization());
    for (game, profile) in GAMES {
        let Nameless { edits, changes } = json::<Answers>(game).nameless;
        let original = File::read(&format!("{game}_mod"), profile).nameless();
        let file = original.edited(&edits);
        let expected = file.without_repeated(&original, &changes);
        let changes = file.without_repeated(&original, &file.changes(&original, &meta, &words));
        assert_eq!(changes, expected, "{game}");
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TableCase {
    table: String,
    names: Vec<String>,
    result: Option<String>,
    added: Vec<String>,
    failed: bool,
}

#[test]
fn name_tables() {
    let bytes = |text: &str| -> Vec<u8> {
        (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap()).collect()
    };
    for case in json::<Vec<TableCase>>("name_tables") {
        let table = bytes(&case.table);
        let text = String::from_utf8_lossy(&table).into_owned();
        let longer = add_names(&table, &case.names);
        assert_eq!(longer.is_err(), case.failed, "{text}");
        let longer = longer.ok().flatten();
        let data = longer.as_ref().map(|longer| String::from_utf8_lossy(&longer.data).into_owned());
        assert_eq!(data, case.result.as_ref().map(|data| String::from_utf8_lossy(&bytes(data)).into_owned()), "{text}");
        let added = longer.as_ref().map_or(&[][..], |longer| &longer.added);
        assert_eq!(added, case.added, "{text}");
        if let (Some(longer), Some(result)) = (&longer, &case.result) {
            assert_eq!(longer.data, bytes(result), "{text}");
            // Nothing is missing any more
            assert_eq!(add_names(&longer.data, &case.names).unwrap(), None, "{text}");
        }
    }
}

#[test]
fn a_name_that_would_tear_its_line_apart() {
    let table = b"Num = 1\n1    = \"A\"\n";
    let names = ["B\nC", "D\r", "E"].map(str::to_owned);
    let longer = add_names(table, &names).unwrap().unwrap();
    assert_eq!(longer.data, b"Num = 2\n1    = \"A\"\n2    = \"E\"\n");
    assert_eq!(longer.added, ["E"]);
}

/// The variable `MoveType` is there twice.
#[test]
fn variables_with_one_name() {
    let meta = meta();
    for (game, profile) in GAMES {
        let original = File::read(game, profile);
        let behavior = original.behavior();
        assert_eq!(behavior.changes_since(&behavior, &meta), [], "{game}");

        let names = behavior.names(IndexRole::Variable).unwrap();
        let copies = [0, 1].map(|copy| names.index_of("MoveType", copy).unwrap());
        assert_ne!(copies[0], copies[1], "{game}");
        let data = original.symbols.graph_data.as_ref().unwrap();
        let values = data.target_in(&original.document, "variableInitialValues").unwrap();
        let list = values.field(&original.document, "wordVariableValues").unwrap();
        let value = |index: i32| list.item(index as usize).field(&original.document, "value").unwrap();
        let old = value(copies[1]).value(&original.document).unwrap();
        assert_ne!(old, value(copies[0]).value(&original.document).unwrap());

        let mut draft = Draft::new(&original.document);
        draft.set(&value(copies[1]), 77).unwrap();
        let mut document = original.document.clone();
        draft.finish().unwrap().apply_to(&mut document).unwrap();
        let file = File::new(document);
        let index = ChangeIndex::new(&file.behavior(), &behavior, &meta);
        let [change] = &index.changes[..] else { panic!("{:?}", index.changes) };
        assert_eq!(change.subject, Subject::Variable(Some(copies[1])));
        assert_eq!(change.fields[0].revert, Revert::To(value(copies[1]), old));
        let index = FileChanges::Compared(Arc::new(index));
        let statuses = copies.map(|copy| index.variable(copy));
        assert_eq!(statuses, [VanillaStatus::Unchanged, VanillaStatus::Modified], "{game}");
    }
}

/// After all fields that can go back did, only what can't is left. Not with an object that two others share by an edit: it can't
/// be the same as both of theirs.
#[test]
fn everything_put_back() {
    let meta = meta();
    for (game, profile) in GAMES {
        for Edited { file: name, edits, .. } in json::<Answers>(game).edits {
            let original = File::read(&name, profile);
            let edits: Vec<_> = edits.into_iter().filter(|edit| !edit.contains('#')).collect();
            let file = original.edited(&edits);
            let changes = file.behavior().changes_since(&original.behavior(), &meta);
            let mut draft = Draft::new(&file.document);
            changes.iter().flat_map(|change| &change.fields).for_each(|field| field.put_back(&mut draft).unwrap());
            assert!(!draft.is_empty(), "{name} {edits:?}");
            let mut document = file.document.clone();
            draft.finish().unwrap().apply_to(&mut document).unwrap();
            let file = File::new(document);
            for change in file.behavior().changes_since(&original.behavior(), &meta) {
                let is_left = |field: &FieldChange| matches!(field.revert, Revert::Structure | Revert::Missing);
                assert!(change.fields.iter().all(is_left), "{name} {edits:?} {change:?}");
            }
        }
    }
}

const VIEWS: [HistoryId; 2] = [HistoryId { editor: BEHAVIOR, view: 0 }, HistoryId { editor: BEHAVIOR, view: 1 }];
const BINDER: &str = "/chr/c0000.behbnd.dcx";
const FIRST: &str = r"N:\NTC\data\Target\INTERROOT_win64\action\c0000\Export\Behaviors\c0000.hkx";
const SECOND: &str = r"N:\NTC\data\Target\INTERROOT_win64\action\c0000\Export\Behaviors\c0001.hkx";
const SCRIPT: &str = r"N:\NTC\data\Target\INTERROOT_win64\action\c0000\Export\Characters\c0000.hkx";
const EVENTS: &str = "/action/eventnameid.txt";
const VARIABLES: &str = "/action/variablenameid.txt";
const STATES: &str = "/action/statenameid.txt";

/// A project of Sekiro in a folder of its own.
struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    /// The files of the binder in the project and in the game, and other files.
    fn new(ours: &[(&str, Vec<u8>)], theirs: &[(&str, Vec<u8>)], others: &[(&str, &[u8])]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("havok-behavior-compare-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        let binders = [("project", binder(ours)), ("game", binder(theirs))];
        let binders = binders.iter().map(|(side, data)| (format!("{side}{BINDER}"), &data[..]));
        for (path, data) in binders.chain(others.iter().map(|(path, data)| ((*path).to_owned(), *data))) {
            let path = folder.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("ed-havok/bank", ed_havok::bank::register);
        registry.module("test/cancelled", |r| {
            r.task("test/cancelled", |cx, file: u32| {
                cx.shared().tasks().cancel(cx.shared().tasks().list()[0].id)?;
                load_changes(&cx, file)
            });
            r.task("test/changes", |cx, file: u32| load_changes(&cx, file));
        });
        let host = Host::new(Shared::default(), registry);
        sb_settings::load_from(&host.shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: ProjectType::SDT,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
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
        HavokEditor::Behavior.load(&world.cx()).unwrap();
        open_binder(&world.cx(), Some(VIEWS[0]), Category::Behavior, &VfsPath::new(BINDER).unwrap()).unwrap();
        world
    }

    fn cx(&self) -> TaskContext {
        TaskContext::detached(&self.host, Some(self.id))
    }

    fn read<R>(&self, read: impl FnOnce(&Project) -> R) -> R {
        self.host.read_project(self.id, |project| Ok(read(project))).unwrap()
    }

    fn edit<R>(&self, edit: impl FnOnce(&mut Project) -> Result<R>) -> R {
        self.host.edit_project(self.id, edit).unwrap()
    }

    /// Opens a file.
    fn open(&self, file: &str) -> u32 {
        let path = VfsPath::new(BINDER).unwrap();
        let uid = self.read(|project| {
            let bank = project.parts.get::<HavokBank>().unwrap();
            bank.binder(&path).unwrap().find(file).unwrap_or_else(|| panic!("{file}")).uid
        });
        open_file(&self.cx(), None, uid).unwrap();
        uid
    }

    /// Changes an open behavior file in a view.
    fn change(&self, view: usize, file: u32, change: impl FnOnce(&Behavior, &mut Draft) -> Result<()>) {
        self.edit(|project| {
            let doc = project.parts.get::<HavokBank>()?.binder_of(file)?.doc(file).unwrap();
            let open = project.parts.get::<HavokDocs>()?.get(doc)?;
            let symbols = Symbols::of(open).unwrap();
            let mut draft = open.draft();
            change(&Behavior::new(open.document(), &symbols), &mut draft)?;
            let action = HavokAction::new(Description::new("edit"), doc, draft.finish()?);
            project.execute(VIEWS[view], Box::new(action)).map(drop)
        });
    }

    /// Gives an event another name.
    fn rename_event(&self, view: usize, file: u32, event: usize, name: &str) {
        self.change(view, file, |behavior, draft| {
            let names = behavior.symbols.string_data.field(behavior.document, "eventNames").unwrap();
            draft.set(&names.item(event), name)
        });
    }

    fn save(&self) -> SaveReport {
        HavokEditor::Behavior.save(&self.cx(), SaveScope::All).unwrap()
    }

    fn is_unsaved(&self) -> bool {
        self.read(|project| !HavokEditor::Behavior.unsaved(project).is_empty())
    }

    fn on_disk(&self, path: &str) -> Option<String> {
        fs::read(self.folder.join(path)).ok().map(|data| String::from_utf8(data).unwrap())
    }

    fn words(&self) -> Arc<Localization> {
        self.host.shared.get::<Localization>()
    }

    fn start(&self, command: &str, file: u32) -> TaskId {
        let call = Call { name: command.to_owned(), project: Some(self.id), args: file.into() };
        let Answer::Json(task) = self.host.call(call).unwrap() else { panic!("no task") };
        TaskId(task.parse().unwrap())
    }

    /// The changes of a file as far as they are known.
    fn known(&self, file: u32) -> FileChanges {
        self.read(|project| FileChanges::of(project, file)).unwrap()
    }

    fn load(&self, file: u32) -> FileChanges {
        // The project compares its files with the game's on a thread of its own
        let path = VfsPath::new(BINDER).unwrap();
        for _ in 0..2000 {
            let files = self.read(|project| project.parts.get::<ProjectFiles>().cloned()).unwrap();
            if binder_status(&files, &path) != VanillaStatus::None {
                load_changes(&self.cx(), file).unwrap();
                return self.known(file);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("no status");
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// An uncompressed binder.
fn binder(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let file = |(id, (name, data)): (usize, &(&str, Vec<u8>))| {
        BinderFile::new(FileFlags::FLAG1, id as i32, Some((*name).to_owned()), data.clone())
    };
    Bnd4 { files: files.iter().enumerate().map(file).collect(), ..Bnd4::default() }.to_bytes().unwrap()
}

/// `sdt`, `sdt_mod` or `sdt_odd`.
fn behavior(name: &str) -> Vec<u8> {
    fixture(&format!("behavior/{name}.hkx"))
}

fn table(names: &[&str]) -> String {
    let lines = names.iter().zip(1..).map(|(name, id)| format!("{id:<4} = \"{name}\"\r\n"));
    format!("Num  = {}\r\n{}", names.len(), lines.collect::<String>())
}

#[test]
fn what_a_save_does_besides() {
    let files = [(FIRST, behavior("sdt_mod")), (SECOND, behavior("sdt_odd")), (SCRIPT, behavior("sdt_odd"))];
    let known = File::read("sdt_mod", &profile::SDT);
    let events = known.behavior().table_names(NameTable::Event);
    let variables = known.behavior().table_names(NameTable::Variable);
    let game_events = format!("# comment\r\n{}", table(&events));
    let others = [
        ("game/action/eventnameid.txt", game_events.as_bytes()),
        ("game/action/variablenameid.txt", b"Num  = 1\n1    = \"Other\"\n"),
    ];
    let world = World::new(&files, &files, &others);
    let (first, script) = (world.open(FIRST), world.open(SCRIPT));
    world.open(SECOND);
    world.rename_event(0, first, 1, "NewEvent");
    world.rename_event(0, script, 1, "NotOfABehavior");
    let report = world.save();
    // Only the file that was changed, and with the problems that it has now
    let count = known.behavior().problems(&HavokMeta::of(&world.host.shared)).len();
    assert!(count > 0);
    let warning = world.words().format("HAVOK_Save_Problems", &[&"c0000/c0000.hkx", &count]);
    assert_eq!(report.warnings, [warning]);
    assert_eq!(report.saved[1..], [EVENTS, VARIABLES]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(!world.is_unsaved());

    let mut expected: Vec<_> = events.iter().copied().filter(|name| !name.is_empty()).collect();
    expected.push("NewEvent");
    let saved = world.on_disk("project/action/eventnameid.txt").unwrap();
    assert_eq!(saved, format!("# comment\r\n{}", table(&expected)));
    let mut seen = HashSet::from(["Other"]);
    let mut expected = vec!["Other"];
    expected.extend(variables.iter().copied().filter(|name| seen.insert(name)));
    let saved = world.on_disk("project/action/variablenameid.txt").unwrap();
    assert_eq!(saved.replace('\n', "\r\n"), table(&expected));
    // The game doesn't have it
    assert_eq!(world.on_disk("project/action/statenameid.txt"), None);

    // The project's table has the names now
    world.rename_event(0, first, 1, "W_Idle");
    assert_eq!(world.save().saved.len(), 1);
    world.rename_event(0, first, 1, "Another");
    assert_eq!(world.save().saved[1..], [EVENTS]);
    assert!(world.on_disk("project/action/eventnameid.txt").unwrap().contains("= \"NewEvent\"\r\n"));
    assert!(world.on_disk("project/action/eventnameid.txt").unwrap().ends_with("= \"Another\"\r\n"));
    let before = world.on_disk("project/action/eventnameid.txt.prev");
    assert!(before.is_some_and(|before| before.ends_with("= \"NewEvent\"\r\n")), "no backup");

    // Unless the user doesn't want that
    world.host.shared.update::<Settings, _>(|all| all.behavior_editor.BehaviorEditor_Update_Name_Tables = false);
    world.rename_event(0, first, 1, "NotWanted");
    let report = world.save();
    assert_eq!((report.saved.len(), report.warnings.len()), (1, 1));
    assert!(!world.on_disk("project/action/eventnameid.txt").unwrap().contains("NotWanted"));
}

/// A file that is only written because the user wants the shown one written is as it was.
#[test]
fn a_save_of_a_file_without_changes() {
    let files = [(FIRST, behavior("sdt_mod"))];
    let world = World::new(&files, &files, &[("game/action/eventnameid.txt", b"Num = 0\n")]);
    world.host.shared.update::<Settings, _>(|all| all.behavior_editor.BehaviorEditor_Allow_Unmodified_Save = true);
    let file = world.open(FIRST);
    open_file(&world.cx(), Some(VIEWS[0]), file).unwrap();
    let save = || HavokEditor::Behavior.save(&world.cx(), SaveScope::Current { view: 0 }).unwrap();
    let report = save();
    assert_eq!((report.saved, report.warnings), (vec![BINDER.to_owned()], Vec::new()));
    assert_eq!(world.on_disk("project/action/eventnameid.txt"), None);
    // As soon as it has one it is checked
    world.rename_event(0, file, 1, "NewEvent");
    let report = save();
    assert_eq!((&report.saved[..], report.warnings.len()), (&[BINDER, EVENTS].map(str::to_owned)[..], 1));
}

/// Nothing is said of a file that couldn't be written, and the game doesn't get to know its names.
#[test]
fn a_save_without_one_of_the_files() {
    let files = [(FIRST, behavior("sdt_mod")), (SECOND, behavior("sdt_mod"))];
    let world = World::new(&files, &files, &[("game/action/eventnameid.txt", b"Num = 0\n")]);
    let [broken, good] = [FIRST, SECOND].map(|file| world.open(file));
    world.rename_event(0, broken, 1, "NotWritten");
    world.rename_event(0, good, 1, "Written");
    world.change(0, broken, |behavior, draft| {
        let types = profile::SDT.registry().types();
        let known =
            types.filter(|ty| ty.kind() == TypeKind::Record && ty.hash.is_none() && ty.is_a("hkReferencedObject"));
        let unwritable = known.filter_map(|ty| draft.record(&ty.identity).ok()).next().expect("a class without a hash");
        let object = draft.add(unwritable);
        let mut variant = draft.record("hkRootLevelContainer::NamedVariant")?;
        variant.set("variant", Value::Pointer(Some(object)))?;
        draft.push_field(&behavior.document.root.into(), "namedVariants", variant).map(drop)
    });
    let report = world.save();
    let words = world.words();
    let is_check = |file: &str, warning: &String| {
        let text = words.format("HAVOK_Save_Problems", &[&format!("c0000/{file}"), &"|"]);
        warning.starts_with(text.split('|').next().unwrap())
    };
    let checks = ["c0000.hkx", "c0001.hkx"].map(|file| report.warnings.iter().filter(|w| is_check(file, w)).count());
    assert_eq!((checks, report.warnings.len()), ([0, 1], 2), "{:?}", report.warnings);
    let names = world.on_disk("project/action/eventnameid.txt").unwrap();
    assert!(names.contains("\"Written\"") && !names.contains("NotWritten"), "{names}");
    assert!(world.is_unsaved());
}

#[test]
fn a_damaged_name_table() {
    let files = [(FIRST, behavior("sdt"))];
    let others = [
        ("game/action/eventnameid.txt", &b"Num = 99999999999\n"[..]),
        ("game/action/variablenameid.txt", b"not a table"),
        ("game/action/statenameid.txt", b"Num = 0\n"),
    ];
    let world = World::new(&files, &files, &others);
    let file = world.open(FIRST);
    world.rename_event(0, file, 1, "NewEvent");
    let report = world.save();
    assert!(!world.is_unsaved(), "the behavior is saved in any case");
    assert_eq!(report.saved[1..], [STATES]);
    let [failed] = &report.failed[..] else { panic!("{:?}", report.failed) };
    let text = world.words().format("HAVOK_Data_Name_Table_Failed", &[&EVENTS]);
    assert_eq!(failed.name, EVENTS);
    assert!(failed.error.message.starts_with(&text), "{}", failed.error.message);
    assert_eq!(world.on_disk("project/action/eventnameid.txt"), None);
    assert_eq!(world.on_disk("project/action/variablenameid.txt"), None);
}

#[test]
fn changes_of_an_open_file() {
    let ours = [(FIRST, behavior("sdt_mod")), (SECOND, behavior("sdt")), (SCRIPT, behavior("sdt"))];
    let world = World::new(&ours, &ours[..2].iter().map(|(name, _)| (*name, behavior("sdt"))).collect::<Vec<_>>(), &[]);
    let changed = world.open(FIRST);
    assert!(matches!(world.known(changed), FileChanges::Unknown));
    let index = |changes: FileChanges| match changes {
        FileChanges::Compared(index) => index,
        other => panic!("{other:?}"),
    };
    let first = index(world.load(changed));
    let (ours, theirs) = (File::read("sdt_mod", &profile::SDT), File::read("sdt", &profile::SDT));
    assert_eq!(first.changes, ours.behavior().changes_since(&theirs.behavior(), &meta()));
    assert!(Arc::ptr_eq(&first, &index(world.known(changed))), "kept until something changes");

    // Two views change the file, and one of them takes it back. Until it is compared again the last comparison counts
    let count = first.changes.len();
    let event = ours.behavior().names(IndexRole::Event).unwrap().index_of("Sound", 0).unwrap();
    world.rename_event(0, changed, event as usize, "Noise");
    let added = |changes: &FileChanges| changes.event(event) == VanillaStatus::Added;
    let FileChanges::Outdated(last) = world.known(changed) else { panic!("{:?}", world.known(changed)) };
    assert!(Arc::ptr_eq(&last, &first) && !added(&world.known(changed)));
    assert!(added(&world.load(changed)) && added(&world.known(changed)));
    let variable =
        |behavior: &Behavior| behavior.symbols.string_data.field(behavior.document, "variableNames").unwrap();
    world.change(1, changed, |behavior, draft| draft.set(&variable(behavior).item(0), "Renamed"));
    let changes = world.load(changed);
    assert_eq!((added(&changes), changes.variable(0)), (true, VanillaStatus::Added));
    world.edit(|project| project.undo(VIEWS[0]).map(drop));
    let changes = world.load(changed);
    assert_eq!((added(&changes), changes.variable(0)), (false, VanillaStatus::Added));
    world.edit(|project| project.undo(VIEWS[1]).map(drop));
    assert_eq!(index(world.load(changed)).changes.len(), count);

    // A file that is the game's is only compared once it is changed
    let same = world.open(SECOND);
    assert!(matches!(world.load(same), FileChanges::Unchanged));
    world.rename_event(0, same, 1, "NewEvent");
    assert!(matches!(world.known(same), FileChanges::Unknown));
    let changes = world.load(same);
    assert_eq!((changes.event(1), changes.event(2)), (VanillaStatus::Added, VanillaStatus::Unchanged));
    assert_eq!((changes.event(-1), changes.event(999)), (VanillaStatus::None, VanillaStatus::None));
    let removed = index(changes).changes.iter().filter(|change| change.status == ChangeStatus::Removed).count();
    assert_eq!(removed, 1);
    world.edit(|project| project.undo(VIEWS[0]).map(drop));
    // Still unsaved, but the same
    assert_eq!(index(world.load(same)).changes, []);

    // One that only the project has
    let new = world.open(SCRIPT);
    let changes = world.load(new);
    assert!(matches!(changes, FileChanges::New));
    assert_eq!((changes.event(0), changes.object(&ours.objects[3])), (VanillaStatus::Added, VanillaStatus::Added));
}

#[test]
fn putting_back_is_one_step() {
    let world = World::new(&[(FIRST, behavior("sdt_mod"))], &[(FIRST, behavior("sdt"))], &[]);
    let file = world.open(FIRST);
    let changes = |world: &World| match world.load(file) {
        FileChanges::Compared(index) => index,
        other => panic!("{other:?}"),
    };
    let before = changes(&world);
    let can_go_back =
        |change: &&BehaviorChange| change.fields.iter().any(|field| matches!(field.revert, Revert::To(..)));
    let change = before.changes.iter().filter(can_go_back).max_by_key(|change| change.fields.len()).unwrap();
    world.change(0, file, |_, draft| change.fields.iter().try_for_each(|field| field.put_back(draft)));
    let after = changes(&world);
    let left = after.changes.iter().find(|other| (&other.class, &other.name) == (&change.class, &change.name));
    assert!(left.is_none_or(|left| !can_go_back(&left)), "{left:?}");
    world.edit(|project| project.undo(VIEWS[0]).map(drop));
    assert_eq!(changes(&world).changes, before.changes);
    world.edit(|project| project.redo(VIEWS[0]).map(drop));
    assert_eq!(changes(&world).changes, after.changes);
}

/// The game's copy can't be read, or it is no behavior file. Neither is tried again and again.
#[test]
fn games_files_that_cannot_be_compared() {
    let ours = [(FIRST, behavior("sdt_mod")), (SECOND, behavior("sdt_mod"))];
    let no_behavior = fixture("../../../sb-havok/tests/fixtures/tagfile/sdt.hkx");
    let world = World::new(&ours, &[(FIRST, b"damaged".to_vec()), (SECOND, no_behavior)], &[]);
    let [damaged, other] = [FIRST, SECOND].map(|file| world.open(file));
    assert!(matches!(world.load(other), FileChanges::Unavailable));
    assert!(matches!(world.known(damaged), FileChanges::Unknown));
    assert!(matches!(world.load(damaged), FileChanges::Unavailable));
    assert_eq!(world.known(damaged).event(0), VanillaStatus::None);
    let comparison = |world: &World, file| {
        world.read(|project| project.parts.get::<HavokBank>().unwrap().comparison(project, file).is_some())
    };
    assert!(!comparison(&world, damaged));
    world.rename_event(0, damaged, 1, "NewEvent");
    assert!(matches!(world.known(damaged), FileChanges::Unavailable));

    // Only when it is asked to
    fs::write(world.folder.join(format!("game{BINDER}")), binder(&[(FIRST, behavior("sdt"))])).unwrap();
    assert!(matches!(world.known(damaged), FileChanges::Unavailable));
    assert_eq!(world.load(damaged).event(1), VanillaStatus::Added);
    assert!(comparison(&world, damaged));
}

#[test]
fn a_damaged_binder_of_the_game() {
    let world = World::new(&[(FIRST, behavior("sdt_mod"))], &[], &[]);
    let file = world.open(FIRST);
    fs::write(world.folder.join(format!("game{BINDER}")), b"damaged").unwrap();
    assert!(matches!(world.load(file), FileChanges::Unavailable));
}

/// The binder of the game can have the same names in other letters.
#[test]
fn a_games_file_in_lower_case() {
    let theirs = [(&*FIRST.to_lowercase(), behavior("sdt")), (&*SECOND.to_lowercase(), behavior("sdt_mod"))];
    let world = World::new(&[FIRST, SECOND, SCRIPT].map(|name| (name, behavior("sdt_mod"))), &theirs, &[]);
    let [changed, same, new] = [FIRST, SECOND, SCRIPT].map(|file| world.open(file));
    let FileChanges::Compared(index) = world.load(changed) else { panic!("{:?}", world.known(changed)) };
    let (ours, theirs) = (File::read("sdt_mod", &profile::SDT), File::read("sdt", &profile::SDT));
    assert_eq!(index.changes, ours.behavior().changes_since(&theirs.behavior(), &meta()));
    assert!(matches!(world.load(same), FileChanges::Unchanged));
    // `c0000.hkx` in another folder is another file
    assert!(matches!(world.load(new), FileChanges::New));
}

/// Edits don't wait for a comparison: once the files are read, it ends while something else has the project.
#[test]
fn a_comparison_without_the_project() {
    let world = World::new(&[(FIRST, behavior("sdt_mod"))], &[(FIRST, behavior("sdt"))], &[]);
    let file = world.open(FIRST);
    let words = world.words();
    let stages = ["HAVOK_Changes_Stage_Index", "HAVOK_Changes_Stage_Compare"].map(|key| words.get(key));
    // Mostly it is done before it can be caught
    for attempt in 0..1000 {
        world.rename_event(0, file, 1, &format!("Event{attempt}"));
        let id = world.start("test/changes", file);
        let task = || world.host.shared.tasks().list().into_iter().find(|task| task.id == id).unwrap();
        while !task().state.is_finished() {
            let was_caught = world.edit(|_| {
                if !stages.iter().any(|stage| task().message.starts_with(&**stage)) || task().state.is_finished() {
                    return Ok(false);
                }
                let start = Instant::now();
                while !task().state.is_finished() {
                    assert!(start.elapsed() < Duration::from_secs(20), "it waits for the project");
                    std::thread::yield_now();
                }
                Ok(true)
            });
            if was_caught {
                assert!(matches!(world.known(file), FileChanges::Compared(_)));
                return;
            }
        }
    }
    panic!("no task was slow enough");
}

#[test]
fn a_cancelled_comparison() {
    let world = World::new(&[(FIRST, behavior("sdt_mod"))], &[(FIRST, behavior("sdt"))], &[]);
    let file = world.open(FIRST);
    let task = world.start("test/cancelled", file);
    let error = world.host.shared.tasks().wait(task).unwrap_err();
    assert_eq!(error.code, ErrorCode::Cancelled);
    assert!(matches!(world.known(file), FileChanges::Unknown));
    assert!(matches!(world.load(file), FileChanges::Compared(_)));
}
