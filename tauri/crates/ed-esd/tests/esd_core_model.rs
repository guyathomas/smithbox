//! The model holds everything of a file, and every edit can be taken back.

use std::collections::HashMap;
use std::path::PathBuf;

use ed_esd::esd_core::{count_objects, Command, Condition, Editing, EsdModel, ObjectId, State};
use sb_containers::DcxType;
use sb_fx::esd::{from_esd, to_esd};
use sb_fx::EsdDlse;
use sb_io::SoulsFile;
use sb_scripts::Esd;

/// The files that the tests of the formats use.
fn fixtures(folder: &str) -> Vec<(String, Vec<u8>)> {
    let folder: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", folder].iter().collect();
    let files = std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().path());
    let mut files: Vec<_> = files.filter(|path| path.extension().is_some_and(|extension| extension == "bin")).collect();
    files.sort();
    assert!(!files.is_empty());
    files.into_iter().map(|path| (path.display().to_string(), std::fs::read(path).unwrap())).collect()
}

fn counter(from: u32) -> impl FnMut() -> u32 {
    let mut last = from - 1;
    move || {
        last += 1;
        last
    }
}

#[test]
fn an_esd_is_written_as_it_was_read() {
    for (name, data) in fixtures("sb-scripts/tests/fixtures/esd") {
        let esd = Esd::from_bytes(&data).unwrap();
        let mut new_id = counter(100);
        let model = EsdModel::from_esd(&esd, DcxType::None, &mut new_id);
        assert_eq!(new_id() - 100, count_objects(&esd), "{name}");
        assert_eq!(model.to_esd(), esd, "{name}");
    }
}

#[test]
fn a_file_of_demons_souls_is_written_as_it_was_read() {
    let files = ["sb-fx/tests/fixtures/esd", "sb-fx/tests/fixtures/ffxdlse_esd"].map(fixtures).concat();
    let mut count = 0;
    for (name, data) in files {
        let dlse = EsdDlse::from_bytes(&data).unwrap();
        // Some of the generated ones hold what the game doesn't, such as two states with one ID
        let Ok((esd, source)) = to_esd(&dlse) else { continue };
        let model = EsdModel::from_dlse(&esd, source.clone(), DcxType::DcxEdge, &mut counter(1));
        let (esd_again, source_again) = model.to_dlse_parts();
        assert_eq!(esd_again, esd, "{name}");
        let source_again = source_again.unwrap();
        assert_eq!(source_again.conditions, source.conditions, "{name}");
        assert_eq!(source_again.commands, source.commands, "{name}");
        let expected = from_esd(&esd, Some(&source)).unwrap().to_bytes().unwrap();
        assert_eq!(model.to_dlse().unwrap().to_bytes().unwrap(), expected, "{name}");
        count += 1;
    }
    assert!(count >= 3, "{count}");
}

/// Everything of it but the ids.
fn content(model: &EsdModel) -> Vec<u8> {
    model.to_esd().to_bytes().unwrap()
}

#[test]
fn a_change_is_undone_and_done_again() {
    for (name, data) in fixtures("sb-scripts/tests/fixtures/esd") {
        let esd = Esd::from_bytes(&data).unwrap();
        let mut model = EsdModel::from_esd(&esd, DcxType::None, &mut counter(1));
        let mut new_id = counter(1_000_000);
        let before = content(&model);

        let mut edit = Editing::new(&mut model, &mut new_id);
        edit.header_mut().unk70 += 1;
        edit.machines_mut().insert(-5, Default::default());
        let command = edit.add_command(Command::new(1, 2, vec![vec![0x41, 0xA1]]));
        let condition = edit.add_condition(Condition { target: Some(0), pass: vec![command], ..Condition::default() });
        let state = edit.add_state(State { conditions: vec![condition], ..State::default() });
        edit.insert_state(-5, 0, state, None);
        let copy = edit.clone_state(state);
        edit.insert_state(-5, 7, copy, Some(0));
        edit.insert_state(-5, 8, state, Some(0));
        assert_eq!(edit.machine(-5).unwrap().keys().copied().collect::<Vec<_>>(), [0, 8, 7]);
        edit.remove_state(-5, 8);
        assert_ne!(edit[copy].conditions, edit[state].conditions);
        edit.command_mut(command).id = 3;
        assert_eq!(edit[edit[edit[copy].conditions[0]].pass[0]].id, 2);
        let mut step = edit.finish();

        assert!(!step.is_empty());
        let uids = step.uids();
        assert!(uids.contains(&command.uid()) && uids.is_sorted_by(|a, b| a < b), "{uids:?}");
        let after = content(&model);
        assert_ne!(after, before, "{name}");
        step.swap(&mut model);
        assert_eq!(content(&model), before, "{name}");
        step.swap(&mut model);
        assert_eq!(content(&model), after, "{name}");
    }
}

#[test]
fn a_change_that_breaks_off_leaves_nothing() {
    let (_, data) = fixtures("sb-scripts/tests/fixtures/esd").remove(0);
    let mut model = EsdModel::from_esd(&Esd::from_bytes(&data).unwrap(), DcxType::None, &mut counter(1));
    let before = content(&model);
    let mut new_id = counter(1_000_000);
    let mut edit = Editing::new(&mut model, &mut new_id);
    edit.machines_mut().clear();
    edit.header_mut().name = Some("other".to_owned());
    edit.cancel();
    assert_eq!(content(&model), before);
}

/// What the original shares, the copy does too, also where a damaged file nests a condition in itself.
#[test]
fn a_copy_keeps_what_is_shared() {
    let mut model = EsdModel::default();
    let mut new_id = counter(1);
    let mut edit = Editing::new(&mut model, &mut new_id);
    let shared = edit.add_condition(Condition::default());
    let outer = edit.add_condition(Condition { subconditions: vec![shared, shared], ..Condition::default() });
    edit.condition_mut(shared).subconditions.push(outer);
    let state = edit.add_state(State { conditions: vec![outer, shared], ..State::default() });
    let copy = edit.clone_state(state);
    let [outer_copy, shared_copy] = edit[copy].conditions[..] else { panic!("two conditions") };
    assert_ne!((outer_copy, shared_copy), (outer, shared));
    assert_eq!(edit[outer_copy].subconditions, [shared_copy, shared_copy]);
    assert_eq!(edit[shared_copy].subconditions, [outer_copy]);
    assert_eq!(edit.reachable([outer]), [outer, shared]);
}

/// Not once for each state that has it, which could take hours.
#[test]
fn a_shared_condition_is_copied_once() {
    let mut model = EsdModel::default();
    let mut new_id = counter(1);
    let mut edit = Editing::new(&mut model, &mut new_id);
    let leaf = edit.add_condition(Condition::default());
    let shared = edit.add_condition(Condition { subconditions: vec![leaf; 100_000], ..Condition::default() });
    let mut copies = HashMap::new();
    let first = edit.clone_condition_into(shared, &mut copies);
    assert!((0..100_000).all(|_| edit.clone_condition_into(shared, &mut copies) == first));
    assert_eq!(edit.reachable([first]).len(), 2);
}

/// Without a limit on the nesting, copying one would overflow the stack.
#[test]
fn deep_nesting_is_fine() {
    let mut model = EsdModel::default();
    let mut new_id = counter(1);
    let mut edit = Editing::new(&mut model, &mut new_id);
    let mut inner = edit.add_condition(Condition::default());
    for _ in 0..200_000 {
        inner = edit.add_condition(Condition { subconditions: vec![inner], ..Condition::default() });
    }
    let copy = edit.clone_condition(inner);
    assert_eq!(edit.reachable([copy]).len(), 200_001);
}
