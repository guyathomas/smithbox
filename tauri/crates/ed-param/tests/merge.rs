//! Three-way merge of deltas and in-memory regulations.
#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-param/merge", ed_param::merge::register);
}

use std::sync::Arc;

use ed_param::bank::Bank;
use ed_param::delta_patcher::{DeltaPatch, DeltaState, FieldDelta, GroupDelta, ParamDelta, RowDelta};
use ed_param::merge::{Base, Kind, Resolution, Strategy};
use sb_contract::ProjectType;
use sb_params::{Param, ParamDef, Value};
use sb_settings::Localization;

fn base() -> Base {
    let xml = br#"<PARAMDEF XmlVersion="2"><ParamType>TEST_ST</ParamType><DataVersion>1</DataVersion>
        <BigEndian>False</BigEndian><Unicode>True</Unicode><FormatVersion>203</FormatVersion><Fields>
        <Field Def="s32 power"/><Field Def="u8 speed"/></Fields></PARAMDEF>"#;
    let def = Arc::new(ParamDef::from_xml(xml, true).unwrap());
    let mut param = Param::from_paramdef(def, false, 1).unwrap();
    for id in [0, 1, 1, 3] {
        let row = param.rows().len();
        param.add_row(param.new_row(id, Some(format!("Row {row}")))).unwrap();
        let column = *param.column("power").unwrap();
        param.set_value(row, &column, &Value::I32(row as i32)).unwrap();
    }
    let bank = Bank::of_params([("Test".into(), param.clone()), ("Table".into(), param)]);
    Base {
        game: ProjectType::ER,
        version: 1,
        vanilla: bank.docs().map(|d| (d.name.clone(), d.clone())).collect(),
        tables: ["Table".to_owned()].into_iter().collect(),
        words: Arc::new(Localization::default()),
    }
}

fn row(id: i32, index: i32, state: DeltaState, fields: &[(&str, &str)]) -> RowDelta {
    RowDelta {
        id,
        index,
        state,
        name: None,
        fields: fields.iter().map(|(k, v)| FieldDelta { field: Arc::from(*k), value: (*v).to_owned() }).collect(),
    }
}

fn source(name: &str, rows: Vec<RowDelta>) -> (String, DeltaPatch) {
    (
        name.to_owned(),
        DeltaPatch {
            project_type: ProjectType::ER as i32,
            param_version: 1,
            tag: None,
            params: vec![ParamDelta { name: "Test".to_owned(), rows, groups: vec![] }],
        },
    )
}

#[test]
fn merge_finds_distinct_candidates_and_the_last_source_can_agree_with_the_first() {
    let a = source(
        "a",
        vec![
            // An All export labels this as a new row. Its unchanged fields do not count.
            row(1, 0, DeltaState::Added, &[("power", "1"), ("speed", "20")]),
            row(1, 1, DeltaState::Modified, &[("power", "7")]),
            row(3, 0, DeltaState::Modified, &[("power", "9")]),
        ],
    );
    let b = source(
        "b",
        vec![
            row(1, 0, DeltaState::Modified, &[("power", "4")]),
            row(1, 1, DeltaState::Modified, &[("power", "10")]),
            row(3, 0, DeltaState::Modified, &[("power", "9")]),
        ],
    );
    let c = source("c", vec![row(1, 1, DeltaState::Modified, &[("power", "7")])]);
    let mut plan = base().analyse(vec![a, b, c], Strategy::StopOnConflict).unwrap();
    assert_eq!(plan.unresolved(), 1);
    assert!(plan.resolved().is_err());
    assert_eq!((plan.summary.safe_fields, plan.summary.identical_fields), (3, 1));
    let conflict = &plan.conflicts[0];
    assert_eq!(conflict.kind, Kind::FieldValue);
    assert_eq!(conflict.vanilla.as_deref(), Some("2"));
    assert_eq!(conflict.candidates[0].sources, ["a", "c"]);
    assert_eq!((conflict.id, conflict.index), (1, 1));
    plan.set_strategy(Strategy::PreferLast);
    let patch = plan.resolved().unwrap();
    let merged = &patch.params[0].rows;
    assert_eq!(merged[0].fields[0].value, "20");
    assert_eq!(merged[0].fields[1].value, "4");
    assert_eq!(merged[1].fields[0].value, "7");
    plan.choose(0, Resolution::UseSource { index: 1 }).unwrap();
    assert_eq!(plan.resolved().unwrap().params[0].rows[1].fields[0].value, "10");
    plan.choose(0, Resolution::Manual { value: "invalid".into() }).unwrap();
    assert!(plan.resolved().is_err());
    plan.choose(0, Resolution::Manual { value: "-80".into() }).unwrap();
    assert_eq!(plan.resolved().unwrap().params[0].rows[1].fields[0].value, "-80");
    plan.set_strategy(Strategy::PreferFirst);
    assert_eq!(plan.resolved().unwrap(), patch);
}

#[test]
fn choosing_delete_suppresses_children_and_keeping_again_recovers_their_manual_values() {
    let at = |s, v| source(s, vec![row(1, 0, DeltaState::Modified, &[("speed", v)])]);
    let deleted = source("gone", vec![row(1, 0, DeltaState::Deleted, &[("power", "5")])]);
    let mut plan = base().analyse(vec![deleted, at("b", "1"), at("c", "2")], Strategy::StopOnConflict).unwrap();
    assert_eq!(plan.unresolved(), 2);
    assert_eq!(plan.conflicts[0].kind, Kind::RowState);
    assert_eq!(plan.conflicts[1].parent, Some(0));
    plan.choose(0, Resolution::UseEarlier).unwrap();
    let gone = plan.resolved().unwrap();
    let row = &gone.params[0].rows[0];
    assert_eq!(row.state, DeltaState::Deleted);
    assert!(row.fields.is_empty());
    plan.choose(0, Resolution::UseLater).unwrap();
    assert_eq!(plan.unresolved(), 1);
    plan.choose(1, Resolution::Manual { value: "256".into() }).unwrap();
    assert_eq!(plan.unresolved(), 1);
    plan.choose(1, Resolution::Manual { value: "255".into() }).unwrap();
    let kept = plan.resolved().unwrap();
    assert_eq!(kept.params[0].rows[0].fields[0].value, "255");
    plan.choose(0, Resolution::UseEarlier).unwrap();
    assert_eq!(plan.resolved().unwrap(), gone);
    plan.choose(0, Resolution::UseLater).unwrap();
    assert_eq!(plan.resolved().unwrap(), kept);
    assert!(plan.choose(0, Resolution::Manual { value: "".into() }).is_err());
    assert!(plan.choose(1, Resolution::UseSource { index: 3 }).is_err());
}

#[test]
fn table_groups_are_whole_and_old_position_patches_convert_against_vanilla() {
    let table = |name, rows, groups| {
        let mut s = source(name, rows);
        s.1.params[0].name = "Table".into();
        s.1.params[0].groups = groups;
        s
    };
    let edit = table("old", vec![row(1, 1, DeltaState::Modified, &[("power", "99")])], vec![]);
    let group = |power| GroupDelta {
        id: 1,
        state: DeltaState::Added,
        rows: vec![
            row(1, 0, DeltaState::Added, &[("speed", "0"), ("power", "1")]),
            row(1, 1, DeltaState::Added, &[("power", power), ("speed", "0")]),
        ],
    };
    let same = table("same", vec![], vec![group("99")]);
    let vanilla = table("vanilla", vec![], vec![group("2")]);
    let delete = table("delete", vec![], vec![GroupDelta { id: 1, state: DeltaState::Deleted, rows: vec![] }]);
    let mut plan = base().analyse(vec![edit, same, vanilla, delete], Strategy::PreferFirst).unwrap();
    assert_eq!(plan.conflicts.len(), 1);
    assert_eq!(plan.conflicts[0].kind, Kind::RowGroup);
    assert_eq!(plan.conflicts[0].candidates[0].sources, ["old", "same"]);
    let kept = plan.resolved().unwrap();
    assert!(kept.params[0].rows.is_empty());
    assert!(kept.params[0].groups[0].has_same_content(&group("99")));
    assert_eq!(kept.params[0].groups[0].state, DeltaState::Modified);
    plan.set_strategy(Strategy::PreferLast);
    assert!(plan.resolved().unwrap().params[0].groups[0].deletes());
}

#[test]
fn validation_rejects_other_games_and_versions_and_noop_full_exports_go_away() {
    let a = source("a", vec![row(0, 1, DeltaState::Added, &[("power", "0"), ("speed", "0")])]);
    let mut b = source("b", vec![]);
    let base = base();
    assert!(base.analyse(vec![a.clone()], Strategy::PreferFirst).is_err());
    let merged = base.analyse(vec![a.clone(), b.clone()], Strategy::PreferFirst).unwrap();
    assert!(merged.resolved().unwrap().params.is_empty());
    b.1.param_version = 2;
    assert!(base.analyse(vec![a.clone(), b.clone()], Strategy::PreferFirst).is_err());
    b.1.param_version = 1;
    b.1.project_type = ProjectType::AC6 as i32;
    assert!(base.analyse(vec![a, b], Strategy::PreferFirst).is_err());
}

#[test]
fn keeping_a_vanilla_row_against_a_deletion_retains_its_identity() {
    let deleted = source("deleted", vec![row(1, 1, DeltaState::Deleted, &[])]);
    let all = source("all", vec![row(1, 1, DeltaState::Added, &[("power", "2"), ("speed", "0")])]);
    let plan = base().analyse(vec![deleted, all], Strategy::PreferLast).unwrap();
    assert_eq!(plan.conflicts[0].kind, Kind::RowState);
    let patch = plan.resolved().unwrap();
    assert_eq!(patch.params.len(), 1);
    let kept = &patch.params[0].rows[0];
    assert_eq!((kept.id, kept.index, kept.state), (1, 1, DeltaState::Modified));
    assert!(kept.fields.is_empty());
}

#[test]
fn a_new_row_uses_the_paramdef_even_without_a_vanilla_row() {
    let new = |name, value| source(name, vec![row(5, 0, DeltaState::Added, &[("speed", value)])]);
    let mut plan = base().analyse(vec![new("a", "1"), new("b", "2")], Strategy::StopOnConflict).unwrap();
    assert_eq!(plan.conflicts[0].vanilla, None);
    plan.choose(0, Resolution::Manual { value: "256".into() }).unwrap();
    assert!(plan.resolved().is_err());
    plan.choose(0, Resolution::Manual { value: "255".into() }).unwrap();
    assert_eq!(plan.resolved().unwrap().params[0].rows[0].fields[0].value, "255");
}
