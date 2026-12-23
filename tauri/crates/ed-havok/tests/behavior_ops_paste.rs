//! Copies of generators that are pasted into the same file or another one, compared with what the C# app makes of them
//! (tauri/parity-app, HavokBehaviorOpsPaste).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use ed_havok::behavior_core::{Behavior, Symbols};
use ed_havok::behavior_ops::{BehaviorEdit, Context, GeneratorSnapshot, Pasted};
use ed_havok::doc_model::{item, Draft, HavokAction, HavokDoc, HavokDocs, HavokMeta, Order, Place, Walk};
use sb_contract::{Description, DocId, HistoryId, Project, ProjectId, ProjectType, Shared};
use sb_edit::testing::assert_undo;
use sb_edit::{DocKey, Edit, UnsavedRule};
use sb_havok::{profile, HavokDocument, HavokProfile, Record, Value};
use sb_settings::Localization;
use serde::Deserialize;
use serde_json::Value as Json;

const HISTORY: HistoryId = HistoryId { editor: "behavior", view: 0 };

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn game(file: &str) -> (&'static HavokProfile, ProjectType) {
    match file.split('_').next().unwrap() {
        "er" => (&profile::ER, ProjectType::ER),
        "nr" => (&profile::NR, ProjectType::NR),
        "ds3" => (&profile::DS3, ProjectType::DS3),
        "sdt" => (&profile::SDT, ProjectType::SDT),
        other => panic!("{other}"),
    }
}

fn read(file: &str) -> HavokDocument {
    let folder = if file == "nr" { "behavior_ops_paste" } else { "behavior" };
    HavokDocument::read(&fixture(&format!("{folder}/{file}.hkx")), game(file).0, None).unwrap()
}

/// Every object and record of a file, in the order that C# numbers them in.
fn objects(document: &HavokDocument) -> Vec<Place> {
    Walk::new(document, document.root, Order::Shown).map(|(place, _)| place).collect()
}

fn hash_of(document: &HavokDocument) -> String {
    let data = document.write().unwrap();
    let hash = data.iter().fold(2_166_136_261u32, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(16_777_619));
    format!("{hash:08x}")
}

fn shared() -> Shared {
    let shared = Shared::default();
    let folder = std::env::temp_dir().join(format!("smithbox-behavior-ops-paste-{}", std::process::id()));
    sb_settings::load_from(&shared, &folder);
    shared
}

/// A document with some values changed.
fn with(document: &HavokDocument, change: impl FnOnce(&mut Draft)) -> HavokDocument {
    let mut draft = Draft::new(document);
    change(&mut draft);
    let mut changed = document.clone();
    draft.finish().unwrap().apply_to(&mut changed).unwrap();
    changed
}

/// A character file with the names of some animations.
fn character_file(like: &HavokDocument) -> HavokDocument {
    with(like, |draft| {
        let mut data = draft.record("hkbCharacterStringData").unwrap();
        let bundles = data.ty().fields().iter().find(|field| &*field.name == "animationBundleNameData");
        if let Some(field) = bundles {
            let mut bundle = Record::new(data.ty().field_type(field).inherited_sub_type().unwrap()).unwrap();
            let names: Vec<Value> = ["a000_000000", "A000_003000", "a020_000000"].map(Value::from).into();
            bundle.set("assetNames", names).unwrap();
            data.set("animationBundleNameData", vec![bundle]).unwrap();
        }
        let data = draft.add(data);
        let list = Place::from(like.root).field(like, "namedVariants").unwrap();
        draft.set_field(&list.item(0), "variant", data).unwrap();
    })
}

fn character_names(document: &HavokDocument) -> Vec<String> {
    let data = document.objects.objects_of("hkbCharacterStringData").next().unwrap().1;
    let bundles = data.list::<Record>("animationBundleNameData").ok().and_then(|bundles| bundles.first());
    let names = bundles.and_then(|bundle| bundle.items("assetNames").ok());
    let names = names.map(|names| (0..names.len()).filter_map(|index| item(names, index)));
    names.into_iter().flatten().map(text_of).collect()
}

fn text_of(value: Value) -> String {
    match value {
        Value::String(text) => text.unwrap_or_default().to_string(),
        other => panic!("{other:?}"),
    }
}

/// A project with one behavior file and its character file.
struct Open {
    project: Project,
    context: Context,
    file: DocId,
    character: DocId,
}

impl Open {
    fn new(shared: &Shared, document: &HavokDocument, character: &HavokDocument, project_type: ProjectType) -> Self {
        let mut project = Project::new(ProjectId(1), Shared::default());
        let mut open = |key: &str, document: HavokDocument| {
            HavokDocs::open(&mut project, DocKey::new("behavior", key), UnsavedRule::Differs, document).unwrap()
        };
        let (file, character) = (open("file", document.clone()), open("character", character.clone()));
        let context = Context { game: project_type, words: shared.get::<Localization>(), meta: HavokMeta::of(shared) };
        Self { project, context, file, character }
    }

    fn doc(&self, id: DocId) -> &HavokDoc {
        self.project.parts.get::<HavokDocs>().unwrap().get(id).unwrap()
    }

    fn document(&self) -> &HavokDocument {
        self.doc(self.file).document()
    }

    fn edit(&self) -> BehaviorEdit<'_> {
        BehaviorEdit::with(self.context.clone(), self.doc(self.file), Some(self.doc(self.character))).unwrap()
    }

    fn set(&mut self, change: impl FnOnce(&mut Draft)) {
        let mut draft = self.doc(self.file).draft();
        change(&mut draft);
        let action = HavokAction::new(Description::new("Edit"), self.file, draft.finish().unwrap());
        self.project.execute(HISTORY, Box::new(action)).unwrap();
    }

    /// Does the step that an edit made, and checks that it can be undone.
    fn finish(&mut self, action: Option<HavokAction>) -> bool {
        let Some(action) = action else { return false };
        let ids = [self.file, self.character];
        assert_undo(&mut self.project, HISTORY, Box::new(action), |project| {
            ids.map(|id| hash_of(project.parts.get::<HavokDocs>().unwrap().get(id).unwrap().document()))
        });
        true
    }
}

fn snapshot(document: &HavokDocument, object: &Place, meta: &HavokMeta) -> GeneratorSnapshot {
    let symbols = Symbols::new(document).unwrap();
    Behavior::new(document, &symbols).snapshot(object, meta).unwrap()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    from: String,
    into: String,
    /// The objects and targets of a paste within a file.
    #[serde(default)]
    within: Vec<[i64; 2]>,
    /// Those of a paste between files.
    #[serde(default)]
    copied: Vec<usize>,
    #[serde(default)]
    target: i64,
    /// Values that are set before the copy.
    #[serde(default)]
    before: Vec<(usize, String, Json)>,
    /// What is done to the file between the copy and the paste.
    #[serde(default)]
    after: Vec<Vec<Json>>,
    #[serde(default)]
    plan: Json,
    #[serde(default)]
    events: Vec<String>,
    #[serde(default)]
    variables: Vec<String>,
    #[serde(default)]
    errors: Vec<String>,
    #[serde(default)]
    created: Vec<i64>,
    hash: Option<String>,
    #[serde(default)]
    character: Vec<String>,
}

fn value_of(json: &Json) -> Value {
    json.as_i64().map_or_else(|| json.as_str().into(), Value::from)
}

fn index_of(json: &Json) -> usize {
    json.as_u64().unwrap() as usize
}

/// Changes the file that something is pasted into.
fn change(open: &mut Open, objects: &[Place], change: &[Json]) {
    let object = |index: usize| objects[index_of(&change[index])].clone();
    match change[0].as_str().unwrap() {
        "name" => {
            let symbols = Symbols::new(open.document()).unwrap();
            let names = symbols.string_data.field(open.document(), change[1].as_str().unwrap()).unwrap();
            open.set(|draft| draft.set_item(&names, index_of(&change[2]), value_of(&change[3])).unwrap());
        }
        "rename" => open.set(|draft| draft.set_field(&object(1), "name", value_of(&change[2])).unwrap()),
        "unlink" => {
            let mut edit = open.edit();
            edit.run(|op| op.unlink(&object(1), &object(2))).unwrap();
            let action = edit.finish(Description::new("Edit")).unwrap().unwrap();
            open.project.execute(HISTORY, Box::new(action)).unwrap();
        }
        other => panic!("{other}"),
    }
}

#[test]
fn pastes_give_the_files_of_the_app() {
    let shared = shared();
    let mut files = HashMap::new();
    let mut characters = HashMap::new();
    let mut wrong = Vec::new();
    for group in ["er", "ds3", "sdt"] {
        let cases = String::from_utf8(fixture(&format!("behavior_ops_paste/{group}.jsonl"))).unwrap();
        for (number, line) in cases.lines().enumerate() {
            let case: Case = serde_json::from_str(line).unwrap();
            for file in [&case.from, &case.into] {
                let document = files.entry(file.clone()).or_insert_with(|| read(file));
                characters.entry(file.clone()).or_insert_with(|| character_file(document));
            }
            let numbered = objects(&files[&case.from]);
            let from = with(&files[&case.from], |draft| {
                for (number, field, value) in &case.before {
                    draft.set_field(&numbered[*number], field, value_of(value)).unwrap();
                }
            });
            let into = if case.from == case.into { &from } else { &files[&case.into] };
            let numbered = objects(into);
            let object = |number: i64| numbered.get(usize::try_from(number).ok()?);
            let mut open = Open::new(&shared, into, &characters[&case.into], game(&case.into).1);
            let copied = objects(&from);
            let snapshots: Vec<_> =
                case.copied.iter().map(|number| snapshot(&from, &copied[*number], &open.context.meta)).collect();
            case.after.iter().for_each(|step| change(&mut open, &numbered, step));

            if !case.plan.is_null() {
                let doc = open.doc(open.file);
                let symbols = Symbols::of(doc).unwrap();
                let plan = Behavior::new(doc.document(), &symbols).plan_paste(&snapshots, &open.context.words);
                let plan = plan.map_or_else(
                    |error| error.message.into(),
                    |plan| {
                        let names = (plan.events, plan.variables, plan.character_properties);
                        serde_json::json!([names.0, names.1, names.2, plan.animations, plan.effects])
                    },
                );
                assert_eq!(plan, case.plan, "{group} {number}");
            }
            let mut edit = open.edit();
            let mut pasted = Pasted::default();
            for [source, target] in &case.within {
                let (source, target) = (object(*source).unwrap(), object(*target));
                match edit.run(|op| op.paste(source, target)) {
                    Ok(object) => pasted.objects.push(object),
                    Err(error) => pasted.errors.push(error),
                }
            }
            if case.within.is_empty() {
                pasted = edit.paste_snapshots(&snapshots, object(case.target), &case.events, &case.variables);
            }
            let errors: Vec<_> = pasted.errors.into_iter().map(|error| error.message).collect();
            let expected = if case.plan.is_string() {
                vec![case.plan.as_str().unwrap()]
            } else {
                case.errors.iter().map(|e| &**e).collect()
            };
            if errors != expected {
                wrong.push(format!("{group} {number}: {errors:?}\n  {line}"));
                continue;
            }
            let action = edit.finish(Description::new("Paste")).unwrap();
            let is_done = open.finish(action);
            let hash = is_done.then(|| hash_of(open.document()));
            let after = objects(open.document());
            let created: Vec<_> =
                pasted.objects.iter().map(|made| after.iter().position(|place| place == made)).collect();
            let created: Vec<_> = created.into_iter().map(|number| number.map_or(-1, |number| number as i64)).collect();
            if hash != case.hash || created != case.created {
                wrong.push(format!("{group} {number}: {hash:?} {created:?}\n  {line}"));
            }
            let names = character_names(open.doc(open.character).document());
            assert_eq!(names[names.len().min(3)..], case.character, "{group} {number}");
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong[..wrong.len().min(12)].join("\n"));
}

/// The object that has a name.
fn named(document: &HavokDocument, name: &str) -> Place {
    let has_name = |place: &Place| place.record(document).unwrap().str("name").ok().flatten() == Some(name);
    objects(document).into_iter().find(has_name).unwrap_or_else(|| panic!("no {name}"))
}

fn count(document: &HavokDocument, identity: &str) -> usize {
    document.objects.objects_of(identity).count()
}

/// The clips of a selector.
fn clips(document: &HavokDocument, selector: &Place) -> Vec<Place> {
    selector.targets_in(document, "generators").into_iter().flatten().collect()
}

fn number(document: &HavokDocument, record: &Place, field: &str) -> i64 {
    record.record(document).unwrap().int(field).unwrap()
}

/// How long a list is that the file has once.
fn length(document: &HavokDocument, identity: &str, field: &str) -> usize {
    document.objects.objects_of(identity).next().unwrap().1.items(field).unwrap().len()
}

fn animations(document: &HavokDocument) -> usize {
    length(document, "hkbBehaviorGraphStringData", "animationNames")
}

/// Setting it to null would only fail with the next operation.
#[test]
fn a_record_in_its_parent_is_not_unlinked() {
    let shared = shared();
    let er = read("er");
    let open = Open::new(&shared, &er, &character_file(&er), ProjectType::ER);
    let machine = named(&er, "Locomotion_SM");
    let event = machine.field(&er, "eventToSendWhenStateOrTransitionChanges").unwrap();
    let mut edit = open.edit();
    let error = edit.run(|op| op.unlink(&machine, &event)).unwrap_err();
    assert_eq!(error.code, sb_contract::ErrorCode::Refused, "{error:?}");
    edit.run(|op| op.unlink(&machine, &named(&er, "Move"))).unwrap();
    assert!(edit.finish(Description::new("Unlink")).is_ok());
}

#[test]
fn several_pastes_are_one_step() {
    let shared = shared();
    let er = read("er");
    let (first, second) = (named(&er, "Attack3000_CMSG"), named(&er, "Attack3001_CMSG"));
    let changed = with(&er, |draft| {
        for clip in [&clips(&er, &first)[0], &clips(&er, &second)[0]] {
            draft.set_field(clip, "animationName", "a000_888888").unwrap();
        }
    });
    let mut open = Open::new(&shared, &er, &character_file(&er), ProjectType::ER);
    let copied = [&first, &second].map(|object| snapshot(&changed, object, &open.context.meta));
    let symbols = Symbols::new(&er).unwrap();
    let plan = Behavior::new(&er, &symbols).plan_paste(&copied, &open.context.words).unwrap();
    assert_eq!(plan.animations, 1);
    let lines = plan.notes(&open.context.words);
    assert_eq!(lines.len(), 2, "{lines:?}");

    let idle = named(&er, "Idle_CMSG");
    let mut edit = open.edit();
    edit.run(|op| op.unlink(&named(&er, "Locomotion_SM"), &named(&er, "Move"))).unwrap();
    let within = edit.run(|op| op.paste(&second, Some(&idle))).unwrap();
    let pasted = edit.paste_snapshots(&copied, Some(&idle), &["W_New".into()], &[]);
    assert!(pasted.errors.is_empty(), "{:?}", pasted.errors);
    let action = edit.finish(Description::new("Paste")).unwrap();
    assert!(open.finish(action));

    // The two new clips play one animation, which was added once
    let after = open.document();
    assert_eq!(animations(after), animations(&er) + 1);
    let ids = [0, 1].map(|index| number(after, &clips(after, &pasted.objects[index])[0], "animationInternalId"));
    assert_eq!(ids, [animations(&er) as i64; 2]);
    // Names differ from those that the file had before the step, as in C#
    let names: Vec<_> = pasted
        .objects
        .iter()
        .chain([&within])
        .map(|place| place.record(after).unwrap().str("name").unwrap().unwrap())
        .collect();
    assert_eq!(names, ["Attack3000_CMSG_Copy", "Attack3001_CMSG_Copy", "Attack3001_CMSG_Copy"]);

    // And isn't added by a later step either
    let mut edit = open.edit();
    let pasted = edit.paste_snapshots(&copied, Some(&idle), &[], &[]);
    assert!(pasted.errors.is_empty(), "{:?}", pasted.errors);
    let action = edit.finish(Description::new("Paste")).unwrap();
    assert!(open.finish(action));
    assert_eq!(animations(open.document()), animations(&er) + 1);
}

#[test]
fn a_snapshot_needs_neither_its_file_nor_its_project() {
    let shared = shared();
    for (file, game) in [("er", ProjectType::ER), ("ds3", ProjectType::DS3), ("sdt", ProjectType::SDT)] {
        let document = read(file);
        let characters = character_file(&document);
        let (locomotion, idle) = (named(&document, "Locomotion_SM"), named(&document, "Idle_CMSG"));
        let paste = |snapshot: GeneratorSnapshot| {
            let mut open = Open::new(&shared, &document, &characters, game);
            let mut edit = open.edit();
            let pasted = edit.paste_snapshots(&[snapshot], Some(&idle), &[], &[]);
            assert!(pasted.errors.is_empty(), "{:?}", pasted.errors);
            let action = edit.finish(Description::new("Paste")).unwrap();
            assert!(open.finish(action));
            hash_of(open.document())
        };

        let mut open = Open::new(&shared, &document, &characters, game);
        let copied = snapshot(open.document(), &locomotion, &open.context.meta);
        let expected = paste(copied.clone());
        let strings = Symbols::new(&document).unwrap().string_data;
        open.set(|draft| {
            draft.remove(&strings.field(&document, "eventNames").unwrap(), 0).unwrap();
            draft.set_field(&idle, "animId", 7).unwrap();
            draft.set_field(&locomotion, "states", Vec::<Value>::new()).unwrap();
        });
        HavokDocs::close(&mut open.project, open.file).unwrap();
        drop(open);
        assert_eq!(paste(copied), expected, "{file}");
    }
}

#[test]
fn effects_of_the_file_are_used_again() {
    let shared = shared();
    let er = read("er");
    let events = named(&er, "Event_SM");
    // An effect that the file doesn't have, with one in its list that it has. What is below that isn't pasted, so nothing plays
    // the animation, and it isn't added.
    let changed = with(&er, |draft| {
        draft.set_field(&named(&er, "Choice"), "name", "Other").unwrap();
        let machine = named(&er, "EffectA").target_in(&er, "generator").unwrap();
        draft.set_field(&machine, "animationName", "a000_888888").unwrap();
    });
    let mut open = Open::new(&shared, &er, &character_file(&er), ProjectType::ER);
    let copied = snapshot(&changed, &events, &open.context.meta);
    let mut edit = open.edit();
    let pasted = edit.paste_snapshots(&[copied], Some(&events), &[], &[]);
    assert!(pasted.errors.is_empty(), "{:?}", pasted.errors);
    let action = edit.finish(Description::new("Paste")).unwrap();
    assert!(open.finish(action));
    let after = open.document();
    assert_eq!(animations(after), animations(&er));
    for (class, more) in [
        ("hkbManualSelectorTransitionEffect", 1),
        ("hkbGeneratorTransitionEffect", 0),
        ("hkbBlendingTransitionEffect", 0),
    ] {
        assert_eq!(count(after, class), count(&er, class) + more, "{class}");
    }
    let lists =
        [named(after, "Choice"), named(after, "Other")].map(|effect| effect.targets_in(after, "transitionEffects"));
    assert!(lists[0].len() == 2 && lists[0] == lists[1], "{lists:?}");
}

#[test]
fn what_cant_be_pasted_changes_nothing() {
    let shared = shared();
    let (er, sdt) = (read("er"), read("sdt"));
    let open = Open::new(&shared, &er, &character_file(&er), ProjectType::ER);
    let meta = &open.context.meta;
    let idle = named(&er, "Idle_CMSG");
    let binding = objects(&er).into_iter().find(|place| place.ty(&er).unwrap().is_a("hkbModifier")).unwrap();
    let mut edit = open.edit();
    // C# would put these where a generator belongs
    for object in [&named(&er, "Idle"), &binding] {
        let error = edit.run(|op| op.paste(object, Some(&idle))).unwrap_err();
        let pasted = edit.paste_snapshots(&[snapshot(&er, object, meta)], Some(&idle), &[], &[]);
        assert!(pasted.objects.is_empty());
        let messages =
            [&error.message, &pasted.errors[0].message].map(|message| message.contains("Couldn't create a "));
        assert_eq!(messages, [true; 2], "{error:?} {:?}", pasted.errors);
    }
    // A copy of another version of Havok, which the plan refuses with the same words
    let copied = [snapshot(&er, &idle, meta), snapshot(&sdt, &named(&sdt, "Idle_CMSG"), meta)];
    let pasted = edit.paste_snapshots(&copied, Some(&idle), &["W_New".into()], &[]);
    let symbols = Symbols::new(&er).unwrap();
    let error = Behavior::new(&er, &symbols).plan_paste(&copied, &open.context.words).unwrap_err();
    assert!(pasted.objects.is_empty() && error.message.contains("Havok.hk2016"), "{error:?}");
    assert_eq!(pasted.errors.iter().map(|error| &error.message).collect::<Vec<_>>(), [&error.message]);
    let variable = Behavior::new(&sdt, &Symbols::new(&sdt).unwrap()).snapshot_variable(0).unwrap();
    assert!(edit.run(|op| op.paste_variable(&variable)).is_err());
    assert!(edit.finish(Description::new("Paste")).unwrap().is_none());
}

#[test]
fn variables_with_values_in_other_lists() {
    let shared = shared();
    let er = read("er");
    let data =
        objects(&er).into_iter().find(|place| &*place.ty(&er).unwrap().identity == "hkbBehaviorGraphData").unwrap();
    let set = data.target_in(&er, "variableInitialValues").unwrap();
    let blend =
        objects(&er).into_iter().find(|place| place.ty(&er).unwrap().is_a("hkbBlendingTransitionEffect")).unwrap();
    // The first is a pointer, the second a vector that the file doesn't have
    let changed = with(&er, |draft| {
        for (index, class, value) in [(0, 5, 0), (1, 8, 99)] {
            draft.set_field(&data.field(&er, "variableInfos").unwrap().item(index), "type", class).unwrap();
            draft.set_field(&set.field(&er, "wordVariableValues").unwrap().item(index), "value", value).unwrap();
        }
        draft.set_item(&set.field(&er, "variantVariableValues").unwrap(), 0, blend.as_object()).unwrap();
    });
    let symbols = Symbols::new(&changed).unwrap();
    let copied = [0, 1].map(|index| Behavior::new(&changed, &symbols).snapshot_variable(index).unwrap());
    let mut open = Open::new(&shared, &er, &character_file(&er), ProjectType::ER);
    let mut edit = open.edit();
    let first = length(&er, "hkbBehaviorGraphStringData", "variableNames") as i32;
    for (variable, number) in [(&copied[0], first), (&copied[0], first + 1), (&copied[1], first + 2)] {
        assert_eq!(edit.run(|op| op.paste_variable(variable)).unwrap(), number);
    }
    let action = edit.finish(Description::new("Paste")).unwrap();
    assert!(open.finish(action));
    let after = open.document();
    let value =
        |index: i32| number(after, &set.field(after, "wordVariableValues").unwrap().item(index as usize), "value");
    let vectors = length(&er, "hkbVariableValueSet", "quadVariableValues") as i64;
    assert_eq!([value(first), value(first + 1), value(first + 2)], [1, 2, vectors]);
    // Each paste has an object of its own
    let pointers = set.targets_in(after, "variantVariableValues");
    assert!(pointers[1].is_some() && pointers[2].is_some() && pointers[1] != pointers[2], "{pointers:?}");
    assert_eq!(count(after, "hkbBlendingTransitionEffect"), count(&er, "hkbBlendingTransitionEffect") + 2);
}

/// Every field of every class once with a value that no good file has.
#[test]
fn damaged_files_are_no_reason_to_panic() {
    let shared = shared();
    for (file, project_type) in [("er", ProjectType::ER), ("ds3", ProjectType::DS3)] {
        let good = read(file);
        let characters = character_file(&good);
        let machine = named(&good, "Attack_SM");
        let mut tried = 0;
        let mut seen = HashSet::new();
        for place in &objects(&good) {
            let record = place.record(&good).unwrap();
            for (name, value) in record.fields() {
                if !seen.insert((record.ty().identity.to_string(), name)) {
                    continue;
                }
                let bad: Vec<Value> = match value {
                    Value::Pointer(_) => {
                        vec![Value::Pointer(None), machine.as_object().into(), place.as_object().into()]
                    }
                    Value::Int(_) => vec![Value::Int(-7), Value::Int(100)],
                    Value::String(_) => vec![Value::String(None)],
                    Value::Array(_) => vec![Value::default_of(place.field(&good, name).unwrap().ty(&good).unwrap())],
                    _ => vec![],
                };
                for bad in bad {
                    let mut draft = Draft::new(&good);
                    draft.set_field(place, name, bad).unwrap();
                    let mut damaged = good.clone();
                    if draft.finish().unwrap().apply_to(&mut damaged).is_err() {
                        // Not what the field can hold
                        continue;
                    }
                    let Some(symbols) = Symbols::new(&damaged) else { continue };
                    let behavior = Behavior::new(&damaged, &symbols);
                    let open = Open::new(&shared, &damaged, &characters, project_type);
                    let targets = ["Idle_CMSG", "Attack_SM", "Event60001_CMSG"].map(|name| named(&good, name));
                    let mut edit = open.edit();
                    for (index, target) in targets.iter().enumerate() {
                        let source = &targets[(index + 1) % targets.len()];
                        let copied: Vec<_> = behavior.snapshot(source, &open.context.meta).into_iter().collect();
                        let plan = behavior.plan_paste(&copied, &open.context.words).unwrap_or_default();
                        edit.paste_snapshots(&copied, Some(target), &plan.events, &plan.variables);
                        let _ = edit.run(|op| op.paste(source, Some(target)));
                        for clip in clips(&good, target).iter().take(1) {
                            let _ = edit.run(|op| op.paste(clip, Some(target)));
                        }
                    }
                    let _ = edit.finish(Description::new("Paste"));
                    tried += 1;
                }
            }
        }
        assert!(tried > 200, "{tried}");
    }
}
