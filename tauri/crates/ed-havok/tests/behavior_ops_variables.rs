//! Compared with what the C# app makes of the same behavior files (tauri/parity-app, HavokBehaviorOpsVariables), and what no
//! file of it can show.

use std::path::Path;
use std::sync::OnceLock;

use ed_havok::behavior_core::{Behavior, EventUse, Symbols};
use ed_havok::behavior_ops::{BehaviorEdit, BindableMember, Context, Note, Operation, VariableType};
use ed_havok::doc_model::{Draft, HavokDoc, HavokDocs, HavokMeta, Order, Place, Step, Walk};
use sb_contract::{Description, DocId, HistoryId, Project, ProjectId, ProjectType, Result, Shared};
use sb_edit::testing::assert_undo;
use sb_edit::{DocKey, UnsavedRule};
use sb_havok::{profile, HavokDocument, HavokProfile, HavokSource, ObjectGraph, Record, Value};
use sb_io::Vector4;
use sb_settings::Localization;
use serde::Deserialize;
use serde_json::Value as Json;

const GAMES: [(&str, &HavokProfile, ProjectType); 3] = [
    ("er", &profile::ER, ProjectType::ER),
    ("ds3", &profile::DS3, ProjectType::DS3),
    ("sdt", &profile::SDT, ProjectType::SDT),
];
const HISTORY: HistoryId = HistoryId { editor: "behavior", view: 0 };

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn profile_of(file: &str) -> (&'static HavokProfile, ProjectType) {
    let (_, profile, project) = GAMES.into_iter().find(|game| file.starts_with(game.0)).unwrap();
    (profile, project)
}

fn read(file: &str) -> HavokDocument {
    HavokDocument::read(&fixture(&format!("behavior/{file}.hkx")), profile_of(file).0, None).unwrap()
}

fn hash_of(document: &HavokDocument) -> String {
    let data = document.write().unwrap();
    let hash = data.iter().fold(2_166_136_261u32, |hash, byte| (hash ^ u32::from(*byte)).wrapping_mul(16_777_619));
    format!("{hash:08x}")
}

/// Objects have the numbers that the fixtures call them by.
fn objects_of(document: &HavokDocument) -> Vec<Place> {
    Walk::new(document, document.root, Order::Shown).map(|found| found.0).collect()
}

fn context(game: ProjectType) -> Context {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    let shared = SHARED.get_or_init(|| {
        let shared = Shared::default();
        let folder = std::env::temp_dir().join(format!("smithbox-behavior-ops-variables-{}", std::process::id()));
        sb_settings::load_from(&shared, &folder);
        shared
    });
    Context { game, words: shared.get::<Localization>(), meta: HavokMeta::of(shared) }
}

/// A file that is open in a project.
struct Open {
    project: Project,
    id: DocId,
    game: ProjectType,
}

impl Open {
    fn new(document: HavokDocument, game: ProjectType) -> Self {
        let mut project = Project::new(ProjectId(1), Shared::default());
        let key = DocKey::new("behavior", "file");
        let id = HavokDocs::open(&mut project, key, UnsavedRule::Differs, document).unwrap();
        Self { project, id, game }
    }

    fn file(name: &str) -> Self {
        Self::new(read(name), profile_of(name).1)
    }

    fn doc(&self) -> &HavokDoc {
        self.project.parts.get::<HavokDocs>().unwrap().get(self.id).unwrap()
    }

    fn document(&self) -> &HavokDocument {
        self.doc().document()
    }

    fn edit(&self) -> BehaviorEdit<'_> {
        BehaviorEdit::with(context(self.game), self.doc(), None).unwrap()
    }

    /// Makes one step of some operations, undoes it, and does it again.
    fn step<T>(&mut self, operations: impl FnOnce(&mut BehaviorEdit) -> T) -> T {
        let mut edit = self.edit();
        let result = operations(&mut edit);
        if let Some(action) = edit.finish(Description::new("Edit")).unwrap() {
            let id = self.id;
            assert_undo(&mut self.project, HISTORY, Box::new(action), |project| {
                hash_of(project.parts.get::<HavokDocs>().unwrap().get(id).unwrap().document())
            });
        }
        result
    }

    fn run<T>(&mut self, operation: impl FnOnce(&mut Operation) -> Result<T>) -> Result<T> {
        self.step(|edit| edit.run(operation))
    }

    fn with<T>(&self, look: impl FnOnce(Behavior) -> T) -> T {
        look(Behavior::new(self.document(), &Symbols::of(self.doc()).unwrap()))
    }
}

/// Changes a document that isn't open.
fn change(document: &mut HavokDocument, change: impl FnOnce(&mut Draft)) {
    let edits = {
        let mut draft = Draft::new(document);
        change(&mut draft);
        draft.finish().unwrap()
    };
    edits.apply_to(document).unwrap();
}

fn number_of(objects: &[Option<Place>], object: &Place) -> i32 {
    objects.iter().position(|one| one.as_ref() == Some(object)).map_or(-1, |number| number as i32)
}

fn list_of(numbers: impl IntoIterator<Item = i32>) -> Json {
    numbers.into_iter().collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Shown {
    types: Vec<String>,
    words: Vec<String>,
    variables: Vec<String>,
    members: Vec<(usize, bool, String)>,
    bindings: Vec<Json>,
    modifiers: Vec<(usize, Json, i32, Option<bool>)>,
    templates: Json,
}

#[test]
fn files_look_as_in_the_app() {
    for file in GAMES.iter().flat_map(|game| ["", "_mod", "_odd"].map(|variant| format!("{}{variant}", game.0))) {
        let lines = fixture(&format!("behavior_ops_variables/{file}.jsonl"));
        let shown: Shown = serde_json::from_slice(lines.split(|byte| *byte == b'\n').next().unwrap()).unwrap();
        let open = Open::file(&file);
        let objects = objects_of(open.document());
        let numbers: Vec<_> = objects.iter().cloned().map(Some).collect();
        let number = |object: &Place| number_of(&numbers, object);
        open.with(|behavior| {
            let types = VariableType::ALL;
            assert_eq!(types.map(|ty| ty.to_string()).to_vec(), shown.types);
            let words = types.iter().filter(|ty| ty.is_word()).map(VariableType::to_string);
            assert_eq!(words.collect::<Vec<_>>(), shown.words);
            let variables = (-1..14).map(|index| behavior.variable_type(index).map(|ty| ty.to_string()));
            assert_eq!(variables.map(Option::unwrap_or_default).collect::<Vec<_>>(), shown.variables, "{file}");

            for (object, is_bindable, members) in shown.members {
                let object = &objects[object];
                assert_eq!(behavior.is_bindable(object), is_bindable, "{file} {}", behavior.class_name(object));
                let text = |member: BindableMember| {
                    let suits = types.iter().enumerate().filter(|(_, ty)| member.suits(**ty));
                    let suits: String = suits.map(|(number, _)| number.to_string()).collect();
                    format!("{}:{}:{suits}", member.name, member.type_name())
                };
                let found: Vec<_> = behavior.bindable_members(object).map(text).collect();
                assert_eq!(found.join(" "), members, "{file} {}", behavior.class_name(object));
            }
            let bindings = objects.iter().map(|object| (object, behavior.own_bindings(object).collect::<Vec<_>>()));
            let bindings = bindings.filter(|(_, bindings)| !bindings.is_empty());
            let bindings = bindings.map(|(object, own)| list_of([object].into_iter().chain(&own).map(number)));
            assert_eq!(bindings.collect::<Vec<_>>(), shown.bindings, "{file}");

            assert_eq!(behavior.symbols.modifiers.len(), shown.modifiers.len());
            for (modifier, lists, generator, is_enabled) in shown.modifiers {
                let holders = behavior.modifier_holders(&objects[modifier]);
                assert_eq!(list_of(holders.lists.iter().map(number)), lists, "{file} {modifier}");
                assert_eq!(holders.generator.as_ref().map_or(-1, number), generator, "{file} {modifier}");
                assert_eq!(behavior.is_modifier_enabled(&objects[modifier]), is_enabled, "{file} {modifier}");
            }
            assert_eq!(list_of(behavior.modifier_templates().into_iter().map(number)), shown.templates, "{file}");
        });
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    /// Numbers that the file gets first: the object, the field and the number.
    changes: Vec<(usize, String, i32)>,
    steps: Vec<Vec<Json>>,
    answers: Vec<String>,
    hash: Option<String>,
}

/// The arguments of a step in the fixture.
struct Arguments<'a> {
    values: &'a [Json],
    /// Where the objects of the file are now.
    objects: &'a [Option<Place>],
}

impl<'a> Arguments<'a> {
    fn number(&self, index: usize) -> i32 {
        self.values[index].as_i64().unwrap() as i32
    }

    fn numbers(&self, index: usize) -> Vec<i32> {
        self.values[index].as_array().unwrap().iter().map(|number| number.as_i64().unwrap() as i32).collect()
    }

    fn object(&self, index: usize) -> &'a Place {
        self.place(self.number(index))
    }

    fn place(&self, number: i32) -> &'a Place {
        self.objects[number as usize].as_ref().unwrap()
    }

    fn places(&self, index: usize) -> Vec<Place> {
        self.numbers(index).into_iter().map(|number| self.place(number).clone()).collect()
    }

    fn text(&self, index: usize) -> &'a str {
        self.values[index].as_str().unwrap()
    }
}

/// Does a step of the fixture, and gives what the user is told of it.
fn run(op: &mut Operation, context: &Context, name: &str, of: &Arguments) -> Result<String> {
    let behavior = op.behavior;
    let number = |object: &Place| number_of(of.objects, object);
    let field = |object: &Place, field: usize| {
        let ty = behavior.record(object).unwrap().ty();
        format!("{}.{}", number(object), ty.fields()[field].name)
    };
    let index = |index: i32| index.to_string();
    let nothing = |()| String::new();
    match name {
        "add_variable" => {
            let (ty, initial) = (VariableType::ALL[of.number(1) as usize], of.values[2].as_f64().unwrap());
            op.add_variable(of.text(0), ty, initial).map(index)
        }
        "duplicate_variable" => op.duplicate_variable(of.number(0), of.text(1)).map(index),
        "paste_variable" => {
            let snapshot = match of.text(0) {
                "self" => behavior.snapshot_variable(of.number(1)),
                file => Open::file(file).with(|behavior| behavior.snapshot_variable(of.number(1))),
            };
            op.paste_variable(&snapshot.unwrap()).map(index)
        }
        "delete_variable" => {
            let deletion = behavior.describe_delete_variable(of.number(0), &context.meta);
            let mut told: Vec<_> =
                deletion.bindings.iter().map(|(object, one)| format!("{}/{}", number(object), number(one))).collect();
            told.extend(deletion.fields.iter().map(|place| match place.split_last().unwrap() {
                (object, Step::Field(index)) => field(&object, index.into()),
                other => panic!("{other:?}"),
            }));
            op.delete_variable(of.number(0)).map(|()| told.join(" "))
        }
        "bind_variable" => {
            let object = of.object(0);
            let member = behavior.bindable_members(object).find(|member| member.name == of.text(1)).unwrap();
            op.bind_variable(object, &member, of.number(2)).map(nothing)
        }
        "remove_bindings" => op.remove_bindings(of.object(0), &of.places(1)).map(nothing),
        "delete_events" => {
            let uses = |uses: &[EventUse]| -> Vec<_> { uses.iter().map(|one| field(&one.owner, one.field)).collect() };
            let deletion = behavior.describe_delete_events(&behavior.event_uses(&context.meta), &of.numbers(0));
            let told = deletion.events.iter().map(|event| {
                format!("{}:{}:{}", event.event, uses(&event.transitions).join(","), uses(&event.fields).join(","))
            });
            let told: Vec<_> = told.collect();
            op.delete_events(&of.numbers(0)).map(|()| told.join(" "))
        }
        "delete_transition" => op.delete_transition(of.object(0)).map(nothing),
        "delete_generators" => {
            let generators = of.places(0);
            let deletion = behavior.describe_delete_generators(&generators, &context.words);
            op.delete_generators(&generators)?;
            let told: Vec<_> = deletion?.notes(behavior, &context.words).into_iter().map(|note| note.text).collect();
            Ok(told.join("\n"))
        }
        "duplicate_modifier" => op.duplicate_modifier(of.object(0)).map(|_| String::new()),
        "delete_modifier" => op.delete_modifier(of.object(0)).map(nothing),
        "add_modifier" => op.add_modifier(of.object(0), of.object(1)).map(|_| String::new()),
        "clone_state" => {
            let copy_shared = of.values[3].as_bool().unwrap();
            op.clone_state(of.object(0), of.object(1), of.text(2), copy_shared).map(|_| String::new())
        }
        other => panic!("{other}"),
    }
}

#[test]
fn operations_give_the_files_of_the_app() {
    let mut wrong = Vec::new();
    for file in GAMES.iter().flat_map(|game| ["", "_mod", "_odd"].map(|variant| format!("{}{variant}", game.0))) {
        let original = read(&file);
        let objects = objects_of(&original);
        let lines = String::from_utf8(fixture(&format!("behavior_ops_variables/{file}.jsonl"))).unwrap();
        for (number, line) in lines.lines().enumerate().skip(1) {
            let case: Case = serde_json::from_str(line).unwrap();
            let mut document = original.clone();
            change(&mut document, |draft| {
                for (object, field, value) in &case.changes {
                    draft.set_field(&objects[*object], field, *value).unwrap();
                }
            });
            let mut open = Open::new(document, profile_of(&file).1);
            let context = context(open.game);
            let mut steps = case.steps.iter().zip(&case.answers);
            let is_right = open.step(|edit| {
                steps.all(|(step, expected)| {
                    let now: Vec<_> = objects.iter().map(|object| edit.now(object)).collect();
                    let arguments = Arguments { values: &step[1..], objects: &now };
                    let result = edit.run(|op| run(op, &context, step[0].as_str().unwrap(), &arguments));
                    let answer = result.unwrap_or_else(|error| error.message);
                    if answer != *expected {
                        wrong.push(format!("{file} {number} {step:?}\n  {answer}\n  {expected}"));
                    }
                    answer == *expected
                })
            });
            let is_as_expected = match case.hash {
                Some(hash) => hash_of(open.document()) == hash,
                None => open.doc().changes() == 0,
            };
            if is_right && !is_as_expected {
                wrong.push(format!("{file} {number} {:?}", case.steps));
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong[..wrong.len().min(12)].join("\n"));
}

fn named(open: &Open, class: &str, name: &str) -> Place {
    open.with(|behavior| {
        let mut found = behavior.symbols.objects().iter();
        let is_it = |one: &&Place| behavior.class_name(one) == class && behavior.text(one, "name") == name;
        found.find(is_it).unwrap_or_else(|| panic!("{class} {name}")).clone()
    })
}

/// A list of the graph data or of the values of its variables.
fn list(open: &Open, field: &str) -> Place {
    open.with(|behavior| {
        let data = behavior.symbols.graph_data.clone().unwrap();
        let values = data.target_in(open.document(), "variableInitialValues").unwrap();
        [data, values].into_iter().find_map(|one| one.field(open.document(), field)).unwrap()
    })
}
fn len(open: &Open, list: &Place) -> usize {
    open.doc().draft().len(list).unwrap()
}

fn lines(notes: &[Note]) -> Vec<String> {
    let below = |note: &Note| lines(&note.notes).into_iter().map(|line| format!("  {line}")).collect::<Vec<_>>();
    notes.iter().flat_map(|note| [note.text.clone()].into_iter().chain(below(note))).collect()
}

#[test]
fn deletions_tell_what_they_take_away() {
    let mut document = read("er");
    let machine = named(&Open::new(document.clone(), ProjectType::ER), "hkbStateMachine", "Event_SM");
    change(&mut document, |draft| draft.set_field(&machine, "syncVariableIndex", 3).unwrap());
    let open = Open::new(document, ProjectType::ER);
    let Context { words, meta, .. } = context(open.game);
    open.with(|behavior| {
        let variable = |variable| lines(&behavior.describe_delete_variable(variable, &meta).notes(behavior, &words));
        let expected = [
            "2 binding(s) to it are removed",
            "  Twist (hkbTwistModifier)  .twistAngle",
            "  hkbBlenderGeneratorChild  .weight",
            "1 field(s) that name it are set to -1",
            "The 8 variable(s) after it move down one index, and the bindings to them are updated",
        ];
        assert_eq!(variable(3), expected);
        let expected =
            ["1 binding(s) to it are removed", "  Choice (hkbManualSelectorTransitionEffect)  .selectedIndex"];
        assert_eq!(variable(11), expected);

        let uses = behavior.event_uses(&meta);
        let events = |events: &[i32]| lines(&behavior.describe_delete_events(&uses, events).notes(behavior, &words));
        let expected = [
            "Event: AttackEnd (index 4)",
            "  11 transition(s) on it are removed",
            "    Event_SM › Event60001 → Event60000",
            "    Root_SM › Event → Locomotion",
            "    Attack_SM › Attack3006 → Attack3002",
            "    Attack_SM › Attack3005 → Attack3000",
            "    Attack_SM › Attack3004 → Attack3001",
            "    Attack_SM › Attack3003 → Attack3003",
            "    ... and 5 more",
            "  5 other field(s) that name it are set to None (-1)",
            "    Root_SM · Root_SM (hkbStateMachine).m_returnToPreviousStateEventId",
            "    Event_SM · Event_SM (hkbStateMachine).m_returnToPreviousStateEventId",
            "    Effect_SM · Effect_SM (hkbStateMachine).m_returnToPreviousStateEventId",
            "    Attack_SM · Attack_SM (hkbStateMachine).m_returnToPreviousStateEventId",
            "    Locomotion_SM · Locomotion_SM (hkbStateMachine).m_returnToPreviousStateEventId",
            "  A state machine's return, random or next-state event becomes None.",
            "Event: State01_WC (index 6)",
            "  Nothing in this file refers to it",
            "Event: W_Event60001 (index 21)",
            "  1 transition(s) on it are removed",
            "    Event_SM › * → Event60001",
            "The 15 event(s) after it move down, and the fields that name them are updated",
        ];
        assert_eq!(events(&[21, -1, 6, 4, 99, 6]), expected);
        let many = events(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(many.iter().filter(|line| line.starts_with("Event: ")).count(), 8);
        assert_eq!(many[many.len() - 2], "... and 2 more");
    });
}

/// C# removes only the first of them.
#[test]
fn what_is_in_a_list_twice_is_removed_twice() {
    let mut document = read("er");
    let open = Open::new(document.clone(), ProjectType::ER);
    let (clip, modifier) = (named(&open, "hkbClipGenerator", "a000_003000"), named(&open, "hkbTwistModifier", "Twist"));
    let holder = |object: &Place, list: &str| {
        let is_it = |parent: &&Place| parent.field(open.document(), list).is_some();
        open.with(|behavior| behavior.symbols.parents(object).find(is_it).unwrap().clone())
    };
    let (selector, modifiers) = (holder(&clip, "generators"), holder(&modifier, "modifiers"));
    change(&mut document, |draft| {
        draft.push_field(&selector, "generators", clip.as_object()).unwrap();
        draft.push_field(&modifiers, "modifiers", modifier.as_object()).unwrap();
    });
    let mut open = Open::new(document, ProjectType::ER);
    let count = |open: &Open, holder: &Place, list: &str| holder.targets_in(open.document(), list).len();
    let before = (count(&open, &selector, "generators"), count(&open, &modifiers, "modifiers"));
    let words = context(open.game).words;
    // A place is told once
    let deletion =
        open.with(|behavior| behavior.describe_delete_generators(&[clip.clone(), clip.clone()], &words)).unwrap();
    assert_eq!(deletion.places.len(), 2);
    open.run(|op| op.delete_generators(std::slice::from_ref(&clip))).unwrap();
    open.run(|op| op.delete_modifier(&modifier)).unwrap();
    let after = (count(&open, &selector, "generators"), count(&open, &modifiers, "modifiers"));
    assert_eq!(after, (before.0 - 2, before.1 - 2));
}

/// C# leaves the array to all but one of them, though the games' files have none without a transition.
#[test]
fn states_share_no_empty_transitions() {
    let mut document = read("er");
    let machine = named(&Open::new(document.clone(), ProjectType::ER), "hkbStateMachine", "Event_SM");
    let states: Vec<_> = machine.targets_in(&document, "states").into_iter().flatten().collect();
    let array = states.iter().find_map(|state| state.target_in(&document, "transitions")).unwrap();
    change(&mut document, |draft| {
        for holder in &states {
            draft.set_field(holder, "transitions", array.as_object()).unwrap();
        }
    });
    let transitions = array.field(&document, "transitions").unwrap();
    let count = array.targets_in(&document, "transitions").len();
    let mut open = Open::new(document, ProjectType::ER);
    open.step(|edit| (0..count).for_each(|_| edit.run(|op| op.delete_transition(&transitions.item(0))).unwrap()));
    assert!(states.len() > 1 && states.iter().all(|state| state.target_in(open.document(), "transitions").is_none()));
    let error = open.run(|op| op.delete_transition(&transitions.item(0))).unwrap_err();
    assert_eq!(error.message, context(open.game).words.get("HAVOK_BehaviorActions_Error_Not_Referenced"));
}

/// C# deletes the value, and the other variable gets the next one.
#[test]
fn a_value_that_two_variables_have_stays() {
    let mut document = read("er");
    let open = Open::new(document.clone(), ProjectType::ER);
    let (words, quads) = (list(&open, "wordVariableValues"), list(&open, "quadVariableValues"));
    let (position, aim) = open.with(|behavior| {
        let index = |name| behavior.find_variable(name).unwrap();
        (index("TargetPos"), index("Aim"))
    });
    let word = |variable: i32| words.item(variable as usize);
    change(&mut document, |draft| {
        let value = Place::value(&word(position).field(&*draft, "value").unwrap(), &*draft).unwrap();
        draft.set_field(&word(aim), "value", value).unwrap();
    });
    let mut open = Open::new(document, ProjectType::ER);
    let value = |open: &Open, index| open.with(|behavior| behavior.listed_value(index)?.value(open.document()));
    let before = value(&open, aim);
    assert!(before.is_some());
    open.run(|op| op.delete_variable(position)).unwrap();
    assert_eq!(value(&open, aim - 1), before);
    assert_eq!(len(&open, &quads), 2);
    // Now it is the only one
    open.run(|op| op.delete_variable(aim - 1)).unwrap();
    assert_eq!(len(&open, &quads), 1);
}

#[test]
fn a_copied_variable_outlives_its_file() {
    let mut document = read("er");
    let open = Open::new(document.clone(), ProjectType::ER);
    let held = open.with(|behavior| behavior.find_variable("Held")).unwrap();
    let variant = open.with(|behavior| behavior.listed_value(held)).unwrap();
    let selector = named(&open, "CustomManualSelectorGenerator", "Attack3000_CMSG");
    change(&mut document, |draft| draft.set(&variant, selector.as_object()).unwrap());
    let source = Open::new(document, ProjectType::ER);
    let snapshot = source.with(|behavior| behavior.snapshot_variable(held)).unwrap();
    assert_eq!((&*snapshot.name, snapshot.ty), ("Held", VariableType::Pointer));
    let below = |open: &Open, object: &Place| {
        let texts = Walk::new(open.document(), object.clone(), Order::Shown);
        let texts = texts.map(|(place, _)| {
            let record = place.record(open.document()).unwrap();
            (record.ty().data().identity.to_string(), ed_havok::behavior_core::label(record))
        });
        texts.collect::<Vec<_>>()
    };
    let expected = below(&source, &selector);
    drop(source);

    let mut open = Open::file("er_mod");
    let count = open.document().objects.len();
    let (first, second) = open.step(|edit| {
        let mut paste = || edit.run(|op| op.paste_variable(&snapshot)).unwrap();
        (paste(), paste())
    });
    let names = [first, second].map(|index| open.with(|behavior| behavior.variable_name(index).map(str::to_owned)));
    assert_eq!(names, ["Held_Copy", "Held_Copy2"].map(|name| Some(name.to_owned())));
    let object = |index| open.with(|behavior| behavior.listed_value(index)?.target(open.document())).unwrap();
    assert_ne!(object(first), object(second));
    for index in [first, second] {
        assert_eq!(below(&open, &object(index)), expected);
    }
    assert!(open.document().objects.len() > count + 2);
}

/// A file of Nightreign with no variable. It has the version of Havok that Elden Ring has.
fn nightreign() -> Open {
    let mut document = read("er");
    document.profile = &profile::NR;
    document.source = HavokSource::Tagfile(None);
    document.objects = ObjectGraph::new(profile::NR.registry());
    let mut add = |class: &str, fields: Vec<(&str, Value)>| {
        let mut record = document.objects.new_record(class).unwrap();
        fields.into_iter().for_each(|(field, value)| record.set(field, value).unwrap());
        document.objects.add(record)
    };
    let strings = add("hkbBehaviorGraphStringData", vec![]);
    let values = add("hkbVariableValueSet", vec![]);
    let data = vec![("stringData", Some(strings).into()), ("variableInitialValues", Some(values).into())];
    let data = add("hkbBehaviorGraphData", data);
    let graph = add("hkbBehaviorGraph", vec![("data", Some(data).into())]);
    let mut variant = document.objects.new_record("hkRootLevelContainer::NamedVariant").unwrap();
    variant.set("className", "hkbBehaviorGraph").unwrap();
    variant.set("variant", Some(graph)).unwrap();
    let mut root = document.objects.new_record("hkRootLevelContainer").unwrap();
    root.set("namedVariants", vec![variant]).unwrap();
    document.root = document.objects.add(root);
    Open::new(document, ProjectType::NR)
}

#[test]
fn a_copy_fits_only_the_same_classes() {
    let document = read("er");
    let open = Open::new(document.clone(), ProjectType::ER);
    let [aim, held] = ["Aim", "Held"].map(|name| open.with(|behavior| behavior.find_variable(name)).unwrap());
    let variant = open.with(|behavior| behavior.listed_value(held)).unwrap();
    let word = list(&open, "wordVariableValues").item(aim as usize);
    let snapshot = |open: &Open, index| open.with(|behavior| behavior.snapshot_variable(index)).unwrap();
    let holding = |class: &str, name: &str| {
        let mut document = document.clone();
        change(&mut document, |draft| draft.set(&variant, named(&open, class, name).as_object()).unwrap());
        snapshot(&Open::new(document, ProjectType::ER), held)
    };
    let version = context(ProjectType::ER).words.get("HAVOK_BehaviorActions_Error_Paste_Version").to_owned();

    let mut nightreign = nightreign();
    let clip = holding("hkbClipGenerator", "a000_003000");
    assert_eq!(nightreign.run(|op| op.paste_variable(&clip)).unwrap(), 0);
    // The selectors of Nightreign have another field, which gets its default value
    let selector = holding("CustomManualSelectorGenerator", "Attack3000_CMSG");
    let mut another = self::nightreign();
    assert_eq!(another.run(|op| op.paste_variable(&selector)).unwrap(), 0);
    let copy = another.with(|behavior| behavior.listed_value(0)?.target(another.document())).unwrap();
    let copy = copy.record(another.document()).unwrap();
    assert_eq!(&*copy.ty().data().identity, "CustomManualSelectorGenerator");
    let data = another.document().write().unwrap();
    HavokDocument::read(&data, &profile::NR, None).unwrap();

    // C# can't paste one whose value isn't there
    let mut wrong = document.clone();
    change(&mut wrong, |draft| draft.set_field(&word, "value", 9).unwrap());
    let wrong = snapshot(&Open::new(wrong, ProjectType::ER), aim);
    assert_eq!(nightreign.run(|op| op.paste_variable(&wrong)).unwrap(), 1);
    let value = nightreign.with(|behavior| behavior.listed_value(1)?.value(nightreign.document()));
    assert_eq!(value, Some(Value::Vector4(Vector4 { x: 0.0, y: 0.0, z: 0.0, w: 1.0 })));

    let copy = snapshot(&nightreign, 1);
    assert_eq!(Open::file("er_odd").run(|op| op.paste_variable(&copy)).unwrap(), 4);
    let error = Open::file("ds3").run(|op| op.paste_variable(&copy)).unwrap_err();
    assert_eq!(error.message, version);

    // The file is read as it was written
    let data = nightreign.document().write().unwrap();
    let again = Open::new(HavokDocument::read(&data, &profile::NR, None).unwrap(), ProjectType::NR);
    assert_eq!(hash_of(again.document()), hash_of(nightreign.document()));
    assert_eq!(snapshot(&again, 0).ty, VariableType::Pointer);
}

#[test]
fn a_file_without_bounds_gets_none() {
    let mut document = read("er");
    let bounds = list(&Open::new(document.clone(), ProjectType::ER), "variableBounds");
    change(&mut document, |draft| draft.set(&bounds, Vec::<Record>::new()).unwrap());
    let mut open = Open::new(document, ProjectType::ER);
    let indexes = open.step(|edit| {
        let mut run = |operation: fn(&mut Operation) -> Result<i32>| edit.run(operation).unwrap();
        run(|op| op.delete_variable(0).map(|()| 0));
        [
            run(|op| op.add_variable("New", VariableType::Real, 1.0)),
            run(|op| op.duplicate_variable(0, "Copy")),
            run(|op| op.paste_variable(&op.behavior.snapshot_variable(0).unwrap())),
        ]
    });
    assert_eq!(indexes, [11, 12, 13]);
    assert_eq!(open.doc().draft().len(&bounds).unwrap(), 0);
}

/// Whatever is wrong with a file, an operation is done or refused, and a step can be undone.
#[test]
fn damaged_files_can_be_edited() {
    // Numbers that are the same in every run
    let mut seed = 1u32;
    let mut random = |below: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % below.max(1)
    };
    let mut done = 0;
    for round in 0..150 {
        let (file, _) = [("er", 0), ("ds3_odd", 0), ("sdt_mod", 0)][round % 3];
        let mut document = read(file);
        let objects = objects_of(&document);
        let of = |class: &str| -> Vec<_> {
            let is_it = |place: &&Place| place.record(&document).is_some_and(|record| record.ty().is_a(class));
            objects.iter().filter(is_it).cloned().collect()
        };
        let data: Vec<_> =
            ["hkbBehaviorGraph", "hkbBehaviorGraphData", "hkbBehaviorGraphStringData", "hkbVariableValueSet"]
                .into_iter()
                .flat_map(of)
                .collect();
        let of_all = [of("hkbNode"), of("hkbVariableBindingSet"), of("hkbStateMachine::TransitionInfo")].concat();
        change(&mut document, |draft| {
            for count in 0..1 + round % 5 {
                let from = if count < 2 { &data } else { &of_all };
                let object = &from[random(from.len())];
                let record = object.record(&*draft).unwrap();
                let index = random(record.ty().fields().len());
                let at = object.then(Step::Field(index as u16));
                match at.value(&*draft) {
                    Some(Value::Pointer(_)) => draft.set(&at, None::<sb_havok::ObjectId>).unwrap(),
                    Some(Value::Int(_)) => draft.set(&at, random(20) as i64 - 3).unwrap(),
                    Some(Value::Array(_)) => {
                        for _ in 0..random(4) {
                            if let Some(last) = draft.len(&at).unwrap().checked_sub(1) {
                                draft.remove(&at, random(last + 1)).unwrap();
                            }
                        }
                    }
                    _ => {}
                }
            }
        });
        let mut open = Open::new(document, profile_of(file).1);
        let Some(symbols) = Symbols::of(open.doc()) else { continue };
        let objects = symbols.objects().to_vec();
        let Context { words, meta, .. } = context(open.game);
        let mut any = || objects[random(objects.len())].clone();
        let (one, other) = (any(), any());
        for number in 0..12 {
            let index = random(14) as i32 - 1;
            let result = open.run(|op| {
                let behavior = op.behavior;
                match number {
                    0 => op.add_variable("New", VariableType::ALL[round % 9], 1.0).map(drop),
                    1 => op.duplicate_variable(index, "Copy").map(drop),
                    2 => match behavior.snapshot_variable(index) {
                        Some(snapshot) => op.paste_variable(&snapshot).map(drop),
                        None => Ok(()),
                    },
                    3 => {
                        behavior.describe_delete_variable(index, &meta).notes(behavior, &words);
                        op.delete_variable(index)
                    }
                    4 => {
                        let uses = behavior.event_uses(&meta);
                        behavior.describe_delete_events(&uses, &[index, 3]).notes(behavior, &words);
                        op.delete_events(&[index, 3])
                    }
                    5 => op.delete_transition(&one),
                    6 => match behavior.bindable_members(&one).next() {
                        Some(member) => op.bind_variable(&one, &member, index),
                        None => Ok(()),
                    },
                    7 => op.remove_bindings(&one, &behavior.own_bindings(&one).take(1).collect::<Vec<_>>()),
                    8 => match behavior.describe_delete_generators(&[one.clone(), other.clone()], &words) {
                        Ok(deletion) => {
                            deletion.notes(behavior, &words);
                            op.delete_generators(&[one.clone(), other.clone()])
                        }
                        Err(error) => Err(error),
                    },
                    9 => op.duplicate_modifier(&one).map(drop),
                    10 => op.add_modifier(&one, behavior.symbols.modifiers.first().unwrap_or(&other)).map(drop),
                    _ => op.delete_modifier(&one),
                }
            });
            done += usize::from(result.is_ok());
        }
    }
    assert!(done > 500, "{done}");
}
