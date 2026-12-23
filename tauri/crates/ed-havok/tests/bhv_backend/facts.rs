//! What is known about a file, without changing it.

use std::collections::{BTreeMap, HashSet};

use ed_havok::bhv_backend::*;
use sb_containers::read_file;
use sb_io::SoulsFile;
use sb_scripts::bhv::Bhv;

use crate::world::{fixture, from_base64, from_hex, hash, words, Case, CASES};

/// The indices as the lines of the generator have them: state, transition, condition, index and the one in it.
fn indices(place: BhvPlace) -> String {
    let mut at = [-1; 5];
    let mut set = |values: &[(usize, usize)]| values.iter().for_each(|(slot, index)| at[*slot] = *index as i32);
    match place {
        BhvPlace::File => {}
        BhvPlace::State { state } => set(&[(0, state)]),
        BhvPlace::Transition { state, transition } => set(&[(0, state), (1, transition)]),
        BhvPlace::Condition { state, transition, condition } => set(&[(0, state), (1, transition), (2, condition)]),
        BhvPlace::Animation { animation: index } | BhvPlace::StructC { index } | BhvPlace::StructD { index } => {
            set(&[(3, index)]);
        }
        BhvPlace::StructDA { index, da } => set(&[(3, index), (4, da)]),
    }
    at.map(|index| index.to_string()).join(" ")
}

fn of_field(field: &BhvField) -> String {
    let names = field.r#enum.map_or("-".to_owned(), |names| format!("{names:?}Enum"));
    let refers = field.refers.map_or("None".to_owned(), |refers| format!("{refers:?}"));
    format!("{} {:?} {} {names} {refers}", field.offset, field.r#type, field.label_key)
}

fn value(field: &BhvField, data: &[u8]) -> String {
    match (field.read(data), field.r#type) {
        (None, _) => "-".to_owned(),
        (Some(value), BhvFieldType::F32) => ((value as f32).to_bits() as i32).to_string(),
        (Some(value), _) => value.to_string(),
    }
}

fn of_finding(finding: &BhvFinding) -> String {
    let code = finding.problem.text_key().strip_prefix("BHV_Check_").unwrap();
    let at = indices(finding.place);
    let at = at.rsplit_once(' ').unwrap().0;
    let args: Vec<_> = finding.args.iter().map(i32::to_string).collect();
    format!("{:?} {code} {:?} {at}: {}", finding.severity, finding.record, args.join(" "))
}

fn check_file(name: &str) {
    let case: Case = fixture(name);
    let (bhv, _) = read_file::<Bhv>(&from_base64(&case.bytes)).unwrap();
    let words = words();
    assert_eq!(format!("{:?}", bhv.kind()), case.kind, "{name}");
    assert_eq!(labels::kind_label(bhv.kind(), &words), case.kind_label, "{name}");

    let tables: Vec<Vec<_>> = records(&bhv).map(|record| record.fields.iter().map(of_field).collect()).collect();
    let lines: Vec<_> = records(&bhv)
        .zip(&tables)
        .map(|(record, table)| {
            assert_eq!(data(&bhv, record.kind, record.place).unwrap(), record.data);
            let table = case.tables.iter().position(|known| known == table);
            let table = table.unwrap_or_else(|| panic!("{name}: C# has other fields than {:?}", record.fields));
            let values: Vec<_> = record.fields.iter().map(|field| value(field, record.data)).collect();
            let label = labels::location_label(&bhv, record.kind, record.place, &words);
            let (at, length) = (indices(record.place), record.data.len());
            format!("{:?} {at} {length} {table}|{}|{label}", record.kind, values.join(" "))
        })
        .collect();
    assert_eq!(lines, case.records, "{name}");
    for record in records(&bhv) {
        for field in record.fields {
            let Some(value) = field.read(record.data) else { continue };
            assert_eq!(field.encode(value), record.data[field.offset..field.offset + field.size()], "{field:?}");
        }
    }

    let findings = |context: &BhvCheckContext| check(&bhv, context).iter().map(of_finding).collect::<Vec<_>>();
    assert_eq!(findings(&BhvCheckContext::default()), case.checks, "{name}");
    let (animations, matrix, effects) = (HashSet::from([3000, 3002]), HashSet::from([100]), HashSet::from([1000]));
    let context = BhvCheckContext {
        tae_animations: Some(&animations),
        change_state_matrix_rows: Some(&matrix),
        sp_effect_rows: Some(&effects),
    };
    assert_eq!(findings(&context), case.checks_with_data, "{name}");
    for finding in check(&bhv, &context) {
        assert!(words.has(finding.problem.text_key()), "{finding:?}");
    }

    let refs = |(transitions, slots)| format!("{transitions} {slots}");
    let state_refs: Vec<_> = (0..bhv.states.len()).map(|state| refs(count_state_refs(&bhv, state))).collect();
    assert_eq!(state_refs, case.state_refs, "{name}");
    let animation_refs: Vec<_> = (0..bhv.animations.len()).map(|index| count_animation_refs(&bhv, index)).collect();
    assert_eq!(animation_refs, case.animation_refs, "{name}");

    let finds: BTreeMap<_, Vec<_>> = case
        .finds
        .keys()
        .map(|pattern| (pattern.clone(), find_bytes(&bhv.preamble, &from_hex(pattern)).collect()))
        .collect();
    assert_eq!(finds, case.finds, "{name}");
    let state = |state| labels::state_label(&bhv, state, &words);
    let animation = |animation| labels::animation_label(&bhv, animation, &words);
    assert_eq!([state(-1), state(77), animation(-1), animation(77)][..], case.no_labels, "{name}");

    for (remap, expected) in &case.remaps {
        assert_eq!(remapped(&bhv, remap), *expected, "{name}: {remap}");
    }
}

/// The hash of the file after a renumbering such as `states move 1 3`, and how many slots were set to -1.
fn remapped(bhv: &Bhv, remap: &str) -> String {
    let words: Vec<_> = remap.split(' ').collect();
    let number = |at: usize| words[at].parse::<usize>().unwrap();
    let by = match words[1] {
        "insert" => Renumber::Inserted(number(2)),
        "delete" => Renumber::Deleted(number(2)),
        _ => Renumber::Moved { from: number(2), to: number(3) },
    };
    let mut remap = match words[0] {
        "states" => Remap::of_states(bhv, by),
        _ => Remap::of_animations(bhv, by),
    };
    let cleared = remap.cleared();
    let mut bhv = bhv.clone();
    for change in &mut remap.changes {
        change.swap(&mut bhv).unwrap();
    }
    for place in remap.gone.iter().rev() {
        let BhvPlace::Transition { state, transition } = *place else { panic!("{place:?}") };
        bhv.states[state].transitions.remove(transition);
    }
    if words[0] == "states" && matches!(by, Renumber::Deleted(_)) {
        without_negative_targets(&mut bhv);
    }
    format!("{} {cleared}", hash(&bhv.to_bytes().unwrap()))
}

/// C# takes a transition to a negative index for one to the deleted state.
pub fn without_negative_targets(bhv: &mut Bhv) {
    for state in &mut bhv.states {
        state.transitions.retain(|transition| transition.target_state_index >= 0);
    }
}

#[test]
fn records_checks_and_remaps_are_those_of_csharp() {
    CASES.into_iter().for_each(check_file);
}

#[test]
fn a_new_state_gets_a_free_id() {
    let mut bhv = Bhv::default();
    assert_eq!(next_state_id(&bhv), 0);
    for (id, next) in [(4, 5), (2, 5), (i16::MAX, 0), (0, 1), (1, 3)] {
        bhv.states.push(sb_scripts::bhv::State { id, ..Default::default() });
        assert_eq!(next_state_id(&bhv), next, "{id}");
    }
}
