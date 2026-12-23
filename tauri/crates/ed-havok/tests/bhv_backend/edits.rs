//! Every edit of every object, against what C# gives, with undo and redo.

use std::collections::BTreeMap;

use ed_havok::bhv_backend::*;
use sb_contract::*;
use sb_edit::testing::assert_undo;
use sb_edit::*;
use sb_io::SoulsFile;

use crate::facts::without_negative_targets;
use crate::world::{fixture, from_base64, from_hex, hash, Case, World, CASES};

/// The edit that a line such as `MoveTransition 0 2 -1` means in the file as it is now.
fn parse(file: &BhvFile, line: &str) -> BhvEdit {
    let words: Vec<_> = line.split(' ').collect();
    let number = |at: usize| words[at].parse::<i32>().unwrap_or_else(|_| panic!("{line}"));
    let index = |at| number(at) as usize;
    let object = |place| file.object(place).unwrap_or_else(|| panic!("{line}: no {place:?}"));
    let state = || object(BhvPlace::State { state: index(1) });
    let transition = || object(BhvPlace::Transition { state: index(1), transition: index(2) });
    let condition = || object(BhvPlace::Condition { state: index(1), transition: index(2), condition: index(3) });
    let animation = || object(BhvPlace::Animation { animation: index(1) });
    let value = |object, value, at| BhvEdit::Value { object, value, to: number(at) };
    match words[0] {
        "AddState" => BhvEdit::AddState { file: file.id },
        "DuplicateState" => BhvEdit::Duplicate { object: state() },
        "DeleteState" => BhvEdit::Delete { object: state() },
        "AddAnimation" => BhvEdit::AddAnimation { file: file.id },
        "DuplicateAnimation" => BhvEdit::Duplicate { object: animation() },
        "DeleteAnimation" => BhvEdit::Delete { object: animation() },
        "AddTransition" => {
            let target = usize::try_from(number(2)).ok().map(|state| object(BhvPlace::State { state }));
            BhvEdit::AddTransition { state: state(), target }
        }
        "DuplicateTransition" => BhvEdit::Duplicate { object: transition() },
        "DeleteTransition" => BhvEdit::Delete { object: transition() },
        "MoveTransition" => BhvEdit::Move { object: transition(), by: number(3) as isize },
        "AddCondition" => BhvEdit::AddCondition { transition: transition() },
        "DuplicateCondition" => BhvEdit::Duplicate { object: condition() },
        "DeleteCondition" => BhvEdit::Delete { object: condition() },
        "MoveCondition" => BhvEdit::Move { object: condition(), by: number(4) as isize },
        "ResizeState" => BhvEdit::Resize { object: state(), record: BhvRecordKind::StateData, length: index(2) },
        "ResizeCondition" => {
            BhvEdit::Resize { object: condition(), record: BhvRecordKind::ConditionData, length: index(4) }
        }
        "Bytes" | "Field" => {
            let record = records(file.bhv()).nth(index(1)).unwrap();
            let (object, kind) = (object(record.place), record.kind);
            match words[0] {
                "Bytes" => BhvEdit::Bytes { object, record: kind, offset: index(2), bytes: from_hex(words[3]) },
                _ => {
                    let to = words[3].parse().unwrap();
                    BhvEdit::Field { object, record: kind, field: record.fields[index(2)], to }
                }
            }
        }
        "FileUnk02" => value(file.id.0, BhvValue::FileUnk02, 1),
        "StateId" => value(state(), BhvValue::StateId, 2),
        "StateKind" => value(state(), BhvValue::StateKind, 2),
        "TransitionTarget" => value(transition(), BhvValue::TransitionTarget, 3),
        "ConditionType" => value(condition(), BhvValue::ConditionType, 4),
        "ConditionUnk02" => value(condition(), BhvValue::ConditionUnk02, 4),
        "ConditionUnk03" => value(condition(), BhvValue::ConditionUnk03, 4),
        "ConditionUnk08" => value(condition(), BhvValue::ConditionUnk08, 4),
        "ConditionUnk0B" => value(condition(), BhvValue::ConditionUnk0B, 4),
        "StructDUnk10" => value(object(BhvPlace::StructD { index: index(1) }), BhvValue::StructDUnk10, 2),
        _ => panic!("{line}"),
    }
}

fn bank(project: &Project) -> &BhvBank {
    project.parts.get().unwrap()
}

fn only(project: &Project) -> &BhvFile {
    bank(project).files().next().unwrap()
}

/// The bytes of the file, and where each object is.
fn snapshot(project: &Project) -> (Vec<u8>, BTreeMap<u32, String>) {
    let file = only(project);
    let places = file.places();
    for (object, place) in &places {
        assert_eq!((file.object(*place), file.place(*object)), (Some(*object), Some(*place)));
        assert_eq!(bank(project).find(*object).map(|(file, place)| (file.id, place)), Some((file.id, *place)));
    }
    let bhv = file.bhv();
    let in_states = bhv.states.iter().flat_map(|state| &state.transitions);
    let count = bhv.states.len()
        + in_states.map(|transition| 1 + transition.conditions.len()).sum::<usize>()
        + bhv.animations.len()
        + bhv.struct_cs.len()
        + bhv.struct_ds.iter().map(|item| 1 + item.struct_das.len()).sum::<usize>();
    assert_eq!(places.len(), count + 1, "every object has an id of its own, and so has the file");
    (bhv.to_bytes().unwrap(), places.into_iter().map(|(id, place)| (id, format!("{place:?}"))).collect())
}

/// What of an object doesn't change when others are added, moved or go.
fn content(project: &Project) -> BTreeMap<u32, String> {
    let file = only(project);
    let bhv = file.bhv();
    let of = |place: BhvPlace| match place {
        BhvPlace::File => String::new(),
        BhvPlace::State { state } => format!("{} {:?}", bhv.states[state].id, bhv.states[state].data),
        BhvPlace::Transition { .. } => format!("{:?}", place.transition(bhv).unwrap().params),
        BhvPlace::Condition { .. } => format!("{:?}", place.condition(bhv).unwrap()),
        BhvPlace::Animation { animation } => format!("{:?}", bhv.animations[animation]),
        BhvPlace::StructC { index } => format!("{:?}", bhv.struct_cs[index]),
        BhvPlace::StructD { index } => format!("{:?}", bhv.struct_ds[index]),
        BhvPlace::StructDA { index, da } => format!("{:?}", bhv.struct_ds[index].struct_das[da]),
    };
    file.places().into_iter().map(|(id, place)| (id, of(place))).collect()
}

/// As the generator tells what is selected.
fn shown(project: &Project, changes: &Changes) -> Option<String> {
    let reveal = changes.reveal.as_ref()?;
    assert_eq!((reveal.editor, reveal.view, reveal.objects.len()), ("behavior", 0, 1));
    let (_, place) = bank(project).find(reveal.objects[0]).unwrap();
    Some(match place {
        BhvPlace::File => "File".to_owned(),
        BhvPlace::State { state } => format!("State {state}"),
        BhvPlace::Transition { state, transition } => format!("Transition {state} {transition}"),
        BhvPlace::Condition { state, transition, condition } => format!("Condition {state} {transition} {condition}"),
        BhvPlace::Animation { animation } => format!("Animation {animation}"),
        _ => panic!("{place:?}"),
    })
}

fn open(case: &Case) -> World {
    World::of(&[("c0000\\w315.bhv", 7_000_935, &from_base64(&case.bytes))])
}

fn check_edits(name: &str) {
    let case: Case = fixture(name);
    let world = open(&case);
    world.edit(|project| {
        for line in &case.edits {
            check_edit(project, name, line);
        }
        Ok(())
    });
}

fn check_edit(project: &mut Project, name: &str, line: &str) {
    let mut parts = line.splitn(4, '|');
    let mut part = || parts.next().unwrap_or_default();
    let (text, after, selected, question) = (part(), part(), part(), part());
    let edit = parse(only(project), text);
    let asked = match edit {
        BhvEdit::Delete { object } => delete_question(project, object).unwrap(),
        _ => None,
    };
    let asked = asked.map_or(String::new(), |asked| match asked.is_warning {
        true => format!("True {}", asked.message),
        false => format!("False {}", asked.message),
    });
    assert_eq!(asked, question, "{name}: {text}");

    let change = BhvChange::new(project, edit).unwrap_or_else(|error| panic!("{name}: {text}: {error}"));
    let Some(change) = change else {
        assert_eq!(after, "-", "{name}: {text} has no effect here");
        return;
    };
    let description = change.describe();
    assert!(!description.name.contains("BHV_") && !description.name.ends_with('.'), "{description:?}");
    assert!(description.details.is_some_and(|details| !details.contains("BHV_")), "{name}: {text}");

    let (before, old) = (snapshot(project), content(project));
    let reports = assert_undo(project, HISTORY, Box::new(change), snapshot);
    let mut bhv = (**only(project).bhv()).clone();
    if name.starts_with("damaged") && text.starts_with("DeleteState") {
        without_negative_targets(&mut bhv);
    }
    assert_eq!(hash(&bhv.to_bytes().unwrap()), after, "{name}: {text}");
    let is_structure = ["Add", "Duplicate", "Delete", "Move"].iter().any(|kind| text.starts_with(kind));
    let shown_after = shown(project, &reports.applied);
    assert_eq!(shown_after.as_deref(), is_structure.then_some(selected), "{name}: {text}");
    if is_structure {
        let new = content(project);
        for (object, content) in &old {
            assert!(new.get(object).is_none_or(|new| new == content), "{name}: {text} gave {object} to another");
        }
    }
    if let ChangedIds::These(ids) = &reports.applied.ids {
        let known = snapshot(project).1;
        assert!(ids.iter().all(|id| known.contains_key(id) || before.1.contains_key(id)), "{name}: {text}: {ids:?}");
        assert!(!ids.is_empty(), "{name}: {text}");
    }
    let undone = project.undo(HISTORY).unwrap().unwrap();
    assert_eq!(snapshot(project), before, "{name}: {text}");
    assert_eq!(undone.reveal.is_some(), reports.applied.reveal.is_some());
    shown(project, &undone);
}

#[test]
fn edits_of_weapon_files_are_those_of_csharp() {
    ["weapon_v5", "weapon_v6", "weapon_v10", "weapon_v12"].into_iter().for_each(check_edits);
}

#[test]
fn edits_of_other_files_are_those_of_csharp() {
    ["base_v10", "base_v12", "unknown_v12", "empty_v12", "damaged_v12"].into_iter().for_each(check_edits);
}

/// Many edits in a row, with undo, redo and saves between them.
#[test]
fn sessions_are_those_of_csharp() {
    for name in CASES {
        let case: Case = fixture(name);
        let world = open(&case);
        for (n, line) in case.session.iter().enumerate() {
            let parts: Vec<_> = line.split('|').collect();
            if parts[0] == "Save" {
                world.save(SaveScope::All);
            } else {
                world.edit(|project| match parts[0] {
                    "Undo" => project.undo(HISTORY).map(drop),
                    "Redo" => project.redo(HISTORY).map(drop),
                    text => match BhvChange::new(project, parse(only(project), text))? {
                        Some(change) => project.execute(HISTORY, Box::new(change)).map(drop),
                        None => Ok(()),
                    },
                });
            }
            let (bytes, is_unsaved) = world.read(|project, _| {
                let file = only(project);
                (snapshot(project).0, project.documents().is_unsaved(file.id))
            });
            assert_eq!(hash(&bytes), parts[1], "{name}: step {n}, {}", parts[0]);
            assert_eq!(is_unsaved.to_string(), parts[2].to_lowercase(), "{name}: step {n}, {}", parts[0]);
        }
    }
}

#[test]
fn an_edit_that_cannot_be_done_says_why() {
    let world = open(&fixture("weapon_v12"));
    world.edit(|project| {
        let file = only(project);
        let doc = file.id.0;
        let object = |place| file.object(place).unwrap();
        let state = object(BhvPlace::State { state: 1 });
        let transition = object(BhvPlace::Transition { state: 0, transition: 0 });
        let animation = object(BhvPlace::Animation { animation: 0 });
        let (id, count) = (file.bhv().states[0].id, file.bhv().states.len());
        let value = |object, value, to| BhvEdit::Value { object, value, to };
        let body = BhvRecordKind::StateBody;
        let slot = fields(file.bhv(), body, BhvPlace::State { state: 1 })[0];
        let field = |to| BhvEdit::Field { object: state, record: body, field: slot, to };
        let resize = |record, length| BhvEdit::Resize { object: state, record, length };
        let range = |value: i32, least: i32, most: i32| {
            format!("Behavior Editor: {value} is outside {least} to {most}; edit not applied.")
        };
        let kind = "This can't be done with an object of this kind".to_owned();
        let last = count as i32 - 1;
        let refused = [
            (value(state, BhvValue::StateId, 40000), range(40000, -32768, 32767)),
            (
                value(state, BhvValue::StateId, id.into()),
                format!("Behavior Editor: another state already has ID {id}; edit not applied."),
            ),
            (value(transition, BhvValue::TransitionTarget, last + 1), range(last + 1, 0, last)),
            (value(transition, BhvValue::TransitionTarget, -1), range(-1, 0, last)),
            (value(transition, BhvValue::StateKind, 2), kind.clone()),
            (value(transition, BhvValue::ConditionType, 2), kind.clone()),
            (value(doc, BhvValue::FileUnk02, 1 << 16), range(1 << 16, -32768, 32767)),
            (field(4.0), range(4, -1, 3)),
            (field(-2.0), range(-2, -1, 3)),
            (resize(BhvRecordKind::StateData, MAX_DATA_LENGTH + 1), range(4097, 0, 4096)),
            (resize(body, 4), "StateBody always has the same length".to_owned()),
            (resize(BhvRecordKind::ConditionData, 4), kind.clone()),
            (BhvEdit::Move { object: state, by: 1 }, kind.clone()),
            (BhvEdit::Delete { object: doc }, kind.clone()),
            (BhvEdit::Duplicate { object: object(BhvPlace::StructC { index: 0 }) }, kind.clone()),
            (BhvEdit::AddTransition { state, target: Some(animation) }, kind.clone()),
            (BhvEdit::AddCondition { transition: state }, kind.clone()),
            (BhvEdit::AddState { file: DocId(state) }, kind),
        ];
        for (edit, message) in refused {
            let text = format!("{edit:?}");
            let error = BhvChange::new(project, edit).map(|change| change.is_some()).unwrap_err();
            assert_eq!((error.code, error.message), (ErrorCode::Invalid, message), "{text}");
        }
        for edit in [BhvEdit::Delete { object: 4_000_000 }, BhvEdit::AddState { file: DocId(4_000_000) }] {
            assert_eq!(BhvChange::new(project, edit).map(|_| ()).unwrap_err().code, ErrorCode::NotFound);
        }
        Ok(())
    });
}

/// Two edits made before the first one is done, as in a `Compound`, and one whose object is gone when its turn comes.
#[test]
fn an_edit_works_with_the_file_as_it_is_when_it_is_done() {
    let world = open(&fixture("base_v12"));
    world.edit(|project| {
        let states: Vec<_> = (0..3).map(|state| only(project).object(BhvPlace::State { state }).unwrap()).collect();
        let delete = |project: &Project, object| {
            let change = BhvChange::new(project, BhvEdit::Delete { object }).unwrap().unwrap();
            Box::new(change) as Box<dyn Action>
        };
        let before = snapshot(project);
        let both = vec![delete(project, states[0]), delete(project, states[2])];
        let too_late = delete(project, states[2]);
        assert_undo(project, HISTORY, Box::new(Compound::new(Description::new("two"), both)), snapshot);
        let left: Vec<_> = (0..3).map(|state| only(project).object(BhvPlace::State { state })).collect();
        assert_eq!(left[0], Some(states[1]));
        assert!(!left.contains(&Some(states[2])));

        let after = snapshot(project);
        assert_eq!(project.execute(HISTORY, too_late).unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(snapshot(project), after);
        project.undo(HISTORY)?;
        assert_eq!(snapshot(project), before);
        Ok(())
    });
}

/// What a save or a tool holds of a file isn't changed by an edit.
#[test]
fn a_copy_of_a_file_stays_as_it_was() {
    let world = open(&fixture("base_v12"));
    world.edit(|project| {
        let (held, bytes) = (only(project).bhv().clone(), snapshot(project).0);
        let change = BhvChange::new(project, BhvEdit::AddState { file: only(project).id })?.unwrap();
        let version = project.documents().version(only(project).id);
        project.execute(HISTORY, Box::new(change.described(Description::new("mine"))))?;
        assert_eq!(held.to_bytes().unwrap(), bytes);
        assert_ne!(project.documents().version(only(project).id), version);
        assert_eq!(project.steps(HISTORY).undo[0].name, "mine");
        Ok(())
    });
}
