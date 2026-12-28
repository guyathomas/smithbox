use super::*;
use sb_params::Value;
use ProjectType::*;
fn data(kind: ProjectType, ids: &[i32], hp: i16, anim: u8) -> Param {
    let def = definition(kind, kind == DS3).unwrap();
    let mut p = Param::from_paramdef(def, false, 0).unwrap();
    for &id in ids {
        let mut row = p.new_row(id, None);
        for (field, value) in [
            ("hp", Value::I16(hp)),
            ("animBreakIdMax", Value::U8(anim)),
            ("isBreakByPlayerCollide", Value::U8(u8::from(hp > 0))),
        ] {
            p.column(field).unwrap().write(&mut row.data, false, &value).unwrap();
        }
        p.add_row(row).unwrap();
    }
    p
}
fn value(p: &Param, r: &DetachedRow, name: &str) -> Value {
    p.column(name).unwrap().read(&r.data, p.big_endian).unwrap()
}

#[test]
fn static_objects_keep_the_static_template_and_breakables_only_copy_portable_fields() {
    let input = data(DS3, &[145, 146], 50, 8);
    let output = data(ER, &[27000, 27025], -1, 1);
    let mut plan = Rows::default();
    plan.object("AEG800_004", "o000145", true, true).unwrap();
    plan.object("AEG800_005", "o000146", false, false).unwrap();
    let rows = plan.translate(DS3, &input, &output, &BTreeSet::new(), &mut vec![]).unwrap();
    assert_eq!(rows[0].id, 800004);
    assert_eq!(rows[0].name.as_deref(), Some("DS3 o000145"));
    assert_eq!(value(&output, &rows[0], "hp"), Value::I16(50));
    assert_eq!(value(&output, &rows[0], "animBreakIdMax"), Value::U8(1));
    assert_eq!(value(&output, &rows[0], "isBreakByPlayerCollide"), Value::U8(1));
    assert_eq!(value(&output, &rows[1], "hp"), Value::I16(-1));
}

#[test]
fn identical_imports_need_no_param_edit_and_only_generated_rows_can_change() {
    let change = |target: &Param, rows: Vec<DetachedRow>, manifest: &mut Manifest| {
        ownership::changes(target, rows, manifest, false)
    };
    let mut target = data(ER, &[27000], -1, 1);
    let mut row = target.copy_row(0).unwrap();
    row.id = 800_001;
    row.name = Some("DS3 o000145".into());
    let mut manifest = Manifest::default();
    let first = change(&target, vec![row.clone()], &mut manifest).unwrap();
    assert_eq!(first, [row.clone()]);
    // The user may have undone the edit, or closed without saving regulation.bin.
    assert_eq!(change(&target, first.clone(), &mut manifest).unwrap(), first);
    target.add_row(row.clone()).unwrap();
    let mut manifest = Manifest::read(&serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(change(&target, first.clone(), &mut manifest).unwrap().is_empty());

    let mut next = row.clone();
    target.column("hp").unwrap().write(&mut next.data, false, &Value::I16(70)).unwrap();
    // A C# allocation can be adopted by reproducing the exact row.
    let mut legacy = Manifest::default();
    assert!(change(&target, vec![next.clone()], &mut legacy).is_err());
    assert!(change(&target, first.clone(), &mut legacy).unwrap().is_empty());
    assert_eq!(legacy, manifest);
    assert_eq!(change(&target, vec![next.clone()], &mut legacy).unwrap(), [next.clone()]);

    target.row_mut(1).unwrap().name = Some("My asset".into());
    assert!(change(&target, first.clone(), &mut manifest).is_err());
    target.row_mut(1).unwrap().name.clone_from(&row.name);
    // A second attempt after closing without saving may still see the first row.
    assert_eq!(change(&target, vec![next.clone()], &mut legacy).unwrap(), [next.clone()]);
    let mut edited = data(ER, &[800_001], 100, 1);
    edited.row_mut(0).unwrap().name.clone_from(&row.name);
    assert!(change(&edited, vec![next], &mut legacy).is_err());
    target.add_row(row).unwrap();
    assert!(change(&target, first, &mut manifest).is_err());
}

#[test]
fn unchanged_csharp_asset_rows_keep_the_first_msb_spelling() {
    use crate::port::msb::source::{Part, Source};
    use sb_io::Vector3;
    let mut map = Source::default();
    for model in ["AEG027_123", "aeg013_007", "aeg027_123", "AEG013_007"] {
        map.assets.push(Part {
            model: model.into(),
            name: String::new(),
            position: Vector3::ZERO,
            rotation: Vector3::ZERO,
            scale: Vector3::ONE,
            hit: 8,
        });
    }
    let models = map.asset_models();
    assert_eq!(models, ["aeg013_007", "AEG027_123"]);
    let mut manifest = Manifest::read(br#"{"Models":{"ernr-asset|aeg027_123":"AEG900_010"}}"#).unwrap();
    let source = data(ER, &[27_123], 50, 8);
    let mut target = data(NR, &[27_123], -1, 1);
    let mut port = Rows::default();
    port.asset(&manifest.models["ernr-asset|aeg027_123"], models[1]).unwrap();
    let rows = port.translate(ER, &source, &target, &BTreeSet::from([27_123]), &mut vec![]).unwrap();
    let mut existing = rows[0].clone();
    existing.name = Some("ER AEG027_123".into());
    target.add_row(existing).unwrap();
    assert!(ownership::changes(&target, rows.clone(), &mut manifest, false).unwrap().is_empty());
    target.row_mut(1).unwrap().name = Some("ER aeg027_123".into());
    assert!(ownership::changes(&target, rows, &mut manifest, false).is_err());
}

#[test]
fn modern_assets_copy_common_fields_and_missing_sources_use_target_fallback() {
    let input = data(ER, &[27123], 50, 8);
    let output = data(NR, &[3, 27123], -1, 1);
    let mut plan = Rows::default();
    plan.asset("AEG900_010", "AEG027_123").unwrap();
    plan.asset("AEG900_016", "AEG013_007").unwrap();
    let rows = plan.translate(ER, &input, &output, &BTreeSet::from([3, 27123]), &mut vec![]).unwrap();
    assert_eq!(rows[0].name.as_deref(), Some("ER AEG027_123"));
    assert_eq!(value(&output, &rows[0], "animBreakIdMax"), Value::U8(8));
    assert_eq!(value(&output, &rows[1], "hp"), Value::I16(-1));
}
