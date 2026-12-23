//! Compares with fixtures written by the C# library (tauri/parity).

use sb_fx::fxr3::*;
use sb_io::{Reader, SoulsFile};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fxr3")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(folder().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn text(name: &str) -> String {
    String::from_utf8(fixture(name)).unwrap()
}

fn json<T: DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn files() -> Vec<String> {
    let names = std::fs::read_dir(folder()).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.filter_map(|name| name.strip_suffix(".fxr").map(str::to_owned)).collect();
    names.sort();
    names
}

fn hash(data: &[u8]) -> String {
    format!("{:08X}", data.iter().fold(2166136261u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(16777619)))
}

fn bits(values: &[f32]) -> Vec<u32> {
    values.iter().map(|v| v.to_bits()).collect()
}

/// The sign of a NaN is up to how it was made.
fn assert_floats(expected: &[u32], actual: &[u32], what: &str) {
    let normalize = |list: &[u32]| -> Vec<u32> {
        list.iter().map(|&v| if f32::from_bits(v).is_nan() { u32::MAX } else { v }).collect()
    };
    assert_eq!(normalize(expected), normalize(actual), "{what}");
}

fn properties(file: &Fxr) -> Vec<&FxrProperty> {
    file.all_actions().flat_map(FxrAction::properties).collect()
}

#[test]
fn files_have_the_same_values_and_bytes() {
    let names = files();
    let names: Vec<_> = names.iter().filter(|name| !name.starts_with("view_")).collect();
    assert_eq!(names.len(), 71);
    for name in names {
        let data = fixture(&format!("{name}.fxr"));
        assert!(Fxr::is(&data));
        let file = Fxr::from_bytes(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        let expected: Value = json(&format!("{name}.json"));
        assert_eq!(expected["file"], serde_json::to_value(&file).unwrap(), "{name}");
        let references = file.compute_references();
        let references = [references.sfx, references.external_values1, references.external_values2];
        assert_eq!(expected["references"], json!(references), "{name}");
        let types: Vec<_> = properties(&file).iter().map(|p| json!([p.type_enum_a(), p.pack_type_enum_b()])).collect();
        assert_eq!(expected["types"], json!(types), "{name}");
        let modifiers: Vec<_> =
            properties(&file).iter().flat_map(|p| &p.modifiers).map(|m| m.modifier_type()).collect();
        assert_eq!(expected["modifier_types"], json!(modifiers), "{name}");

        let written = std::fs::read(folder().join(format!("{name}.written"))).unwrap_or(data);
        assert!(file.to_bytes().unwrap() == written, "{name} is written differently");
        assert!(file.clone().to_bytes().unwrap() == written, "a copy of {name} is written differently");
    }
}

#[test]
fn records_from_json_have_the_same_values() {
    for name in ["shared_ER", "modifiers_AC6", "rich_NR"] {
        let file = Fxr::from_bytes(&fixture(&format!("{name}.fxr"))).unwrap();
        let copy: Fxr = serde_json::from_value(serde_json::to_value(&file).unwrap()).unwrap();
        assert_eq!(file, copy);
        assert_eq!(Fxr::from_bytes(&copy.to_bytes().unwrap()).unwrap().root, file.root);
    }
}

#[test]
fn new_files_are_like_the_games() {
    for (i, game) in FxrGame::ALL.into_iter().enumerate() {
        assert_eq!(Fxr::new(game, 1000 + i as i32).to_bytes().unwrap(), fixture(&format!("empty_{}.fxr", game.name())));
    }
}

#[test]
fn only_effects_match() {
    let data = fixture("empty_ER.fxr");
    assert!(Fxr::is(&data[..0x70]));
    assert!(!Fxr::is(&data[..0x6F]));
    for (offset, value, matches) in [(0, b'G', false), (4, 9, true), (6, 4, true), (6, 3, false), (6, 6, false)] {
        let mut data = data.clone();
        data[offset] = value;
        assert_eq!(Fxr::is(&data), matches);
    }
    let mut data = data.clone();
    data[6] = 6;
    // This decides what is read, so it isn't an assert
    let mut br = Reader::new(false, &data);
    br.ignore_asserts = true;
    assert!(Fxr::read_from(&mut br).is_err());
}

#[test]
fn nodes_can_not_be_endlessly_deep() {
    let nested = |depth: usize| {
        let mut root = FxrNode::default();
        for _ in 1..depth {
            root = FxrNode { children: vec![root], ..FxrNode::default() };
        }
        Fxr { root, ..Fxr::default() }
    };
    let file = nested(512);
    assert_eq!(Fxr::from_bytes(&file.to_bytes().unwrap()).unwrap(), file);
    assert!(nested(513).to_bytes().is_err());
}

// ---- Edits ----

fn action_mut(node: &mut FxrNode, index: &mut usize, change: &mut dyn FnMut(&mut FxrAction)) {
    let configs = node.configs.iter_mut().flat_map(|c| &mut c.actions);
    for action in node.actions.iter_mut().chain(configs) {
        if *index == 0 {
            change(action);
        }
        *index = index.wrapping_sub(1);
    }
    for child in &mut node.children {
        action_mut(child, index, change);
    }
}

fn property_mut(file: &mut Fxr, mut index: usize, mut change: impl FnMut(&mut FxrProperty)) {
    file.root.walk_mut(&mut |node| {
        let configs = node.configs.iter_mut().flat_map(|c| &mut c.actions);
        for action in node.actions.iter_mut().chain(configs) {
            for property in action.properties1.iter_mut().chain(&mut action.properties2) {
                if index == 0 {
                    change(property);
                }
                index = index.wrapping_sub(1);
            }
        }
    });
}

/// Changes one thing as the generator does.
fn edit(file: &mut Fxr, edit: &str, i: usize) {
    let mut action = |change: &mut dyn FnMut(&mut FxrAction)| action_mut(&mut file.root, &mut { i }, change);
    match edit {
        "fields" => action(&mut |a| {
            let list = if a.fields1.is_empty() { &mut a.fields2 } else { &mut a.fields1 };
            list[0] ^= 1;
        }),
        "add" => action(&mut |a| a.fields2.push(3)),
        "list" => action(&mut |a| a.section10s[0][0] ^= 1),
        "list_add" => action(&mut |a| a.section10s.push(vec![7, 8])),
        "property_remove" => action(&mut |a| {
            a.properties1.remove(0);
        }),
        "property" => property_mut(file, i, |p| p.fields[0] ^= 1),
        "property_empty" => property_mut(file, i, |p| p.fields.clear()),
        "property_shorter" => property_mut(file, i, |p| {
            p.fields.pop();
        }),
        "modifier" | "modifier_property" => {
            let old = Arc::clone(&properties(file)[i].modifiers[0]);
            let mut new = FxrModifier::clone(&old);
            if edit == "modifier" {
                new.fields[0] ^= 1;
            } else {
                new.properties[0].fields[0] ^= 1;
            }
            file.replace_modifier(&old, &Arc::new(new));
        }
        "modifier_remove" => property_mut(file, i, |p| {
            p.modifiers.remove(0);
        }),
        "modifier_clear" => property_mut(file, i, |p| p.modifiers.clear()),
        "modifier_insert" => property_mut(file, i, |p| {
            p.modifiers.insert(0, Arc::new(FxrModifier { type_enum_a: 0xD050, fields: vec![1], ..Default::default() }))
        }),
        "operand" | "operand_remove" => {
            let operand = &mut file.states.iter_mut().flat_map(|state| &mut state.conditions).nth(i).unwrap().left;
            if edit == "operand" {
                operand.raw_value ^= 1;
            } else {
                operand.has_value = false;
            }
        }
        "action_copy" => {
            let copy = file.all_actions().nth(i).unwrap().as_new();
            file.root.actions.insert(0, copy);
        }
        "action_move" => {
            let action = file.root.configs[0].actions.remove(i);
            file.root.actions.push(action);
        }
        "child_remove" => {
            file.root.children.remove(i);
        }
        "child_copy" => {
            let copy = file.root.children[i].as_new();
            file.root.children.insert(0, copy);
        }
        _ => panic!("{edit}"),
    }
}

#[test]
fn edited_files_have_the_same_bytes() {
    assert_eq!(check_edits("edits.txt"), (965, 10));
    // Several edits after each other, in effects that share more
    assert_eq!(check_edits("edits_more.txt"), (344, 14));
}

/// Returns how many files have the same bytes, and how many C# gets wrong.
fn check_edits(list: &str) -> (usize, usize) {
    let list = text(list);
    let (mut name, mut data) = ("", Vec::new());
    let (mut same, mut corrected) = (0, 0);
    for line in list.lines() {
        if let Some(next) = line.strip_prefix('>') {
            (name, data) = (next, fixture(&format!("{next}.fxr")));
            continue;
        }
        let words: Vec<&str> = line.split(' ').collect();
        let mut file = Fxr::from_bytes(&data).unwrap();
        let Some((outcome, edits)) = words.split_last() else { panic!("{line}") };
        for change in edits.chunks(2) {
            edit(&mut file, change[0], change[1].parse().unwrap());
        }
        let written = file.to_bytes().unwrap();
        assert_eq!(Fxr::from_bytes(&written).unwrap().root, file.root, "{name} {line}");
        match *outcome {
            // C# writes files with other values, or that can't be read
            "damaged" | "split" => corrected += 1,
            expected => {
                assert_eq!(expected, hash(&written), "{name} {line}");
                same += 1;
            }
        }
    }
    (same, corrected)
}

/// Properties that have the same modifiers in other orders. C# can't read what it writes for them.
#[test]
fn modifiers_can_be_shared_in_any_order() {
    let mut file = Fxr::from_bytes(&fixture("modifiers_ER.fxr")).unwrap();
    let action = &mut file.root.actions[0];
    let modifiers = action.properties1[1].modifiers.clone();
    let last = Arc::clone(&action.properties2[1].modifiers[0]);
    let all = [Arc::clone(&modifiers[0]), Arc::clone(&modifiers[1]), last];
    for order in [&[1, 2][..], &[2, 0], &[1, 1], &[0, 1, 2], &[2, 1, 0]] {
        let modifiers = order.iter().map(|&i| Arc::clone(&all[i])).collect();
        action.properties1.push(FxrProperty { modifiers, ..FxrProperty::default() });
    }
    let written = file.to_bytes().unwrap();
    let read = Fxr::from_bytes(&written).unwrap();
    assert_eq!(read, file);
    assert_eq!(read.to_bytes().unwrap(), written);
}

#[test]
fn records_can_move_to_another_file() {
    let mut from = Fxr::from_bytes(&fixture("shared_ER.fxr")).unwrap();
    let mut to = Fxr::from_bytes(&fixture("shared_NR.fxr")).unwrap();
    to.root.configs[0].actions.append(&mut from.root.configs[0].actions);
    assert_eq!(Fxr::from_bytes(&to.to_bytes().unwrap()).unwrap().root, to.root);
}

// ---- Curves ----

#[derive(Deserialize)]
struct CurveCase {
    property: FxrProperty,
    duration: u32,
    same: bool,
    same_scaled: bool,
    positions: Vec<u32>,
    values: Vec<u32>,
    // Missing if they are those of the property
    kept: Option<Vec<u32>>,
    from_last: Option<Vec<u32>>,
    from_all: Option<Vec<u32>>,
    component: usize,
    factor: u64,
    scaled: Vec<u32>,
}

#[test]
fn curves_have_the_same_values() {
    let mut cases: Vec<CurveCase> = json("curves.json");
    assert!(cases.len() > 150);
    cases.extend(json::<Vec<CurveCase>>("odd_curves.json"));
    for (i, case) in cases.iter().enumerate() {
        let what = format!("curve {i}, {:?}", case.property);
        let curve = FxrCurve::decode(&case.property).unwrap();
        assert_floats(&[case.duration], &[curve.sequence_duration().to_bits()], &what);
        let values: Vec<f32> = case.positions.iter().flat_map(|&p| curve.evaluate(f32::from_bits(p))).collect();
        assert_floats(&case.values, &bits(&values), &what);
        assert_eq!(case.same, curve.same_shape(&curve), "{what}");

        for (expected, recompute, from_last) in
            [(&case.kept, false, true), (&case.from_last, true, true), (&case.from_all, true, false)]
        {
            let mut curve = curve.clone();
            curve.component_bounds_from_last = from_last;
            let mut property = case.property.clone();
            curve.encode_into(&mut property, recompute).unwrap();
            assert_floats(expected.as_ref().unwrap_or(&case.property.fields), &property.fields, &what);
        }

        let mut scaled = curve.clone();
        scaled.scale_component(case.component, f64::from_bits(case.factor));
        assert_eq!(case.same_scaled, curve.same_shape(&scaled), "{what}");
        let mut property = case.property.clone();
        scaled.encode_into(&mut property, false).unwrap();
        assert_floats(&case.scaled, &property.fields, &what);
    }
}

#[test]
fn curves_need_enough_fields() {
    #[derive(Deserialize)]
    struct Case {
        property: FxrProperty,
        decodes: bool,
    }
    let cases: Vec<Case> = json("curves_cut.json");
    assert!(cases.iter().any(|c| c.decodes) && cases.iter().any(|c| !c.decodes));
    for case in cases {
        assert_eq!(case.decodes, FxrCurve::decode(&case.property).is_ok(), "{:?}", case.property);
    }
}

#[test]
fn incomplete_curves_are_not_stored() {
    let old = FxrProperty { function: FxrPropertyFunction::Constant, fields: vec![5], ..FxrProperty::default() };
    let keyframe = FxrKeyframe { value: vec![1.0], ..FxrKeyframe::default() };
    let curves = [
        FxrCurve { function: FxrPropertyFunction::Unknown(8), ..FxrCurve::default() },
        FxrCurve { function: FxrPropertyFunction::Constant, ..FxrCurve::default() },
        FxrCurve { function: FxrPropertyFunction::ComponentHermite, ..FxrCurve::default() },
        FxrCurve {
            function: FxrPropertyFunction::Linear,
            value_type: FxrValueType::Vector2,
            keyframes: vec![keyframe.clone(), keyframe],
            ..FxrCurve::default()
        },
    ];
    for mut curve in curves {
        let mut property = old.clone();
        assert!(curve.encode_into(&mut property, true).is_err());
        assert_eq!(property, old);
        curve.evaluate(0.5);
        curve.compute_bounds();
    }
}

#[test]
fn bounds_that_are_not_stored_do_not_matter() {
    let keyframe = |value: &[f32]| FxrKeyframe { value: value.to_vec(), ..FxrKeyframe::default() };
    // The bounds are from before the curve got another component
    let curve = FxrCurve {
        function: FxrPropertyFunction::Linear,
        value_type: FxrValueType::Vector2,
        keyframes: vec![keyframe(&[1.0, 5.0]), keyframe(&[2.0, 4.0])],
        min: Some(vec![1.0]),
        max: Some(vec![2.0]),
        ..FxrCurve::default()
    };
    let mut property = FxrProperty::default();
    assert!(curve.clone().encode_into(&mut property, false).is_err());
    curve.clone().encode_into(&mut property, true).unwrap();
    assert_eq!(property.fields[..5], [2, 1f32.to_bits(), 4f32.to_bits(), 2f32.to_bits(), 5f32.to_bits()]);

    let expected = property.clone();
    let without = FxrCurve { min: None, ..curve.clone() };
    without.clone().encode_into(&mut property, false).unwrap();
    assert_eq!(property, expected);

    let mut constant =
        FxrCurve { function: FxrPropertyFunction::Constant, constant: Some(vec![1.0, 2.0]), ..curve.clone() };
    constant.encode_into(&mut property, false).unwrap();
    assert_eq!(property.fields, [1f32.to_bits(), 2f32.to_bits()]);

    assert!(!curve.same_shape(&FxrCurve { duration: 1.0, ..curve.clone() }));
}

#[test]
fn values_that_can_not_be_stored_fail() {
    let condition = |operator, unk1| {
        let conditions = vec![FxrStateCondition { operator, unk1, ..FxrStateCondition::default() }];
        Fxr { states: vec![FxrState { conditions }], ..Fxr::default() }.to_bytes()
    };
    assert!(condition(3, 3).is_ok());
    assert!(condition(4, 2).is_err() && condition(0, 4).is_err());

    let write = |property: FxrProperty| {
        let mut file = Fxr::default();
        file.root.actions.push(FxrAction { properties2: vec![property], ..FxrAction::default() });
        file.to_bytes()
    };
    let function =
        |function| FxrProperty { function: FxrPropertyFunction::Unknown(function), ..FxrProperty::default() };
    let modified = |property| {
        let modifier = FxrModifier { properties: vec![property], ..FxrModifier::default() };
        FxrProperty { modifiers: vec![Arc::new(modifier)], ..FxrProperty::default() }
    };
    assert!(write(function(15)).is_ok() && write(modified(function(15))).is_ok());
    assert!(write(function(16)).is_err() && write(modified(function(16))).is_err());
    assert!(write(modified(modified(FxrProperty::default()))).is_err());
}

// ---- Schema ----

fn yes(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

/// Everything in a schema, as the generator has it.
fn summary(schema: &FxrSchema) -> String {
    fn or(text: &Option<String>) -> &str {
        text.as_deref().unwrap_or_default()
    }
    let mut text = format!("{}\n", or(&schema.source));
    for a in &schema.actions {
        let (appearance, particle) = (yes(a.is_appearance), yes(a.is_particle));
        writeln!(text, "action {} {} {} {appearance} {particle} {}", a.r#type, a.name, or(&a.slot), or(&a.description))
            .unwrap();
        for p in &a.props {
            let texts = [
                &p.type_script_type,
                &p.r#enum,
                &p.resource,
                &p.texture_type,
                &p.argument,
                &p.scale,
                &p.time,
                &p.color,
            ];
            let texts: Vec<&str> = texts.into_iter().map(or).collect();
            let flags = format!("{} {} {}", p.components, yes(p.is_section10), yes(p.is_unknown()));
            writeln!(text, "prop {} {} {flags} {}", p.name, texts.join(" "), or(&p.description)).unwrap();
            if p.default.is_none() {
                continue;
            }
            for r#type in [FxrFieldType::Int, FxrFieldType::Float, FxrFieldType::Vec4] {
                let words: Vec<_> = (0..4).map(|i| schema.default_word(Some(p), r#type, i).to_string()).collect();
                writeln!(text, "default {}", words.join(" ")).unwrap();
            }
        }
        for l in &a.layouts {
            writeln!(text, "layout {} {} {} {}", l.game.name(), yes(l.fallback), l.words1(), l.words2()).unwrap();
            for f in l.fields1.iter().chain(&l.fields2) {
                writeln!(text, "field {} {:?} {}", f.name, f.r#type, f.word).unwrap();
            }
            let names = [&l.properties1, &l.properties2, &l.section10s].map(|names| names.join(" "));
            writeln!(text, "names {}", names.join(" | ")).unwrap();
        }
        for config in [1002, 1004, 1005] {
            let slot = schema.slot_of(config, a.r#type).map_or(-1, |slot| slot as i32);
            writeln!(text, "slot {slot}").unwrap();
        }
    }
    for (name, slot) in &schema.slots {
        writeln!(text, "slot {name} {} {}", yes(slot.nullable), or(&slot.default)).unwrap();
    }
    for e in &schema.enums {
        writeln!(text, "enum {} {}", e.name, or(&e.description)).unwrap();
        for m in &e.members {
            writeln!(text, "member {} {} {}", m.name, m.value, or(&m.description)).unwrap();
        }
    }
    text
}

fn schema() -> FxrSchema {
    FxrSchema::parse(&text("schema.json")).unwrap()
}

#[test]
fn schemas_have_the_same_values() {
    let expected = text("schema.txt");
    let actual = summary(&schema());
    for (i, (expected, actual)) in expected.lines().zip(actual.lines()).enumerate() {
        assert_eq!(expected, actual, "line {}", i + 1);
    }
    assert_eq!(expected, actual);
}

/// The whole schema is part of the C# program, which isn't always there.
#[test]
fn whole_schema_has_the_same_values() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/FXR/fxr_schema.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("not tested: {} is missing", path.display());
        return;
    };
    let schema = FxrSchema::parse(&text).unwrap();
    assert_eq!(hash(summary(&schema).as_bytes()), self::text("schema_full.txt").trim());
}

#[test]
fn damaged_schemas_fail() {
    for json in ["", "[]", "{}", r#"{"enums":{}}"#, r#"{"enums":{},"actions":[{}]}"#, r#"{"enums":[],"actions":[]}"#] {
        assert!(FxrSchema::parse(json).is_err(), "{json}");
    }
    let field = |r#type| {
        let layout = json!({
            "fields1": [{"name": "a", "type": r#type}],
            "fields2": [],
            "properties1": [],
            "properties2": [],
            "section10s": []
        });
        let action = json!({"type": 1, "name": "A", "isAppearance": false, "isParticle": false, "props": {}, "games": {"ER": layout}});
        FxrSchema::parse(&json!({"enums": {}, "actions": [action]}).to_string())
    };
    assert!(field("vec3").is_ok());
    assert!(field("vec5").is_err());
}

#[test]
fn links_become_text() {
    for (text, expected) in [
        ("no link {", "no link {"),
        ("a {@link ActionType.Line} b", "a Line b"),
        ("{@link  A.B.C   the text } {@link D}", "the text D"),
        ("{@link A.}{@link }{@link", "{@link }{@link"),
        ("{@link A }", "A"),
    ] {
        assert_eq!(plain_links(text), expected);
    }
}

#[test]
fn conversions_are_the_same() {
    let mut actual = serde_json::to_value(&*CONVERSIONS).unwrap();
    for conversion in actual.as_array_mut().unwrap() {
        let conversion = conversion.as_object_mut().unwrap();
        if conversion["component"].is_null() {
            conversion.remove("component");
        }
        conversion["factor"] = json!(conversion["factor"].as_f64());
    }
    let mut expected: Value = json("conversions.json");
    for conversion in expected.as_array_mut().unwrap() {
        conversion["factor"] = json!(conversion["factor"].as_f64());
    }
    // In another order, which only matters for one value
    let sort = |value: Value| {
        let mut list: Vec<String> = value.as_array().unwrap().iter().map(sorted).collect();
        list.sort();
        list
    };
    fn sorted(value: &Value) -> String {
        let mut entries: Vec<_> = value.as_object().unwrap().iter().map(|(k, v)| format!("{k}: {v}")).collect();
        entries.sort();
        entries.join(", ")
    }
    assert_eq!(sort(expected), sort(actual));
}

// ---- Named values ----

#[derive(Deserialize)]
struct ViewCases {
    actions: Vec<ViewCase>,
    resources: Vec<Value>,
    edits: Vec<ViewEdit>,
}

#[derive(Deserialize)]
struct ViewCase {
    typed: bool,
    names: Vec<String>,
    values: Vec<ViewValue>,
}

#[derive(Deserialize)]
struct ViewValue {
    stored: bool,
    words: Option<Vec<u32>>,
    /// Missing if it isn't converted.
    value: Option<Vec<u64>>,
    /// The function and the fields.
    curve: Option<Vec<u32>>,
    list: Option<Vec<i32>>,
}

#[derive(Deserialize)]
struct ViewEdit {
    action: usize,
    name: String,
    value: Option<Vec<u64>>,
    words: Option<Vec<u32>>,
    curve: Option<FxrProperty>,
    recompute: Option<bool>,
    fields: Option<Vec<u32>>,
    list: Option<Vec<i32>>,
}

fn encode(mut curve: FxrCurve) -> FxrProperty {
    let mut property = FxrProperty::default();
    curve.encode_into(&mut property, false).unwrap();
    property
}

#[test]
fn values_have_names() {
    let schema = schema();
    for game in ["DS3", "ER", "AC6", "NR"] {
        let cases: ViewCases = json(&format!("view_{game}.json"));
        let mut file = Fxr::from_bytes(&fixture(&format!("view_{game}.fxr"))).unwrap();
        file.component_bounds_from_last = game != "NR";
        let game = FxrGame::ALL.into_iter().find(|g| g.name() == game).unwrap();

        let resources: Vec<Value> = file
            .resources(&schema, game)
            .unwrap()
            .iter()
            .map(|r| {
                let action = file.all_actions().position(|a| std::ptr::eq(a, r.action));
                let mut value = json!({"kind": r.kind, "id": r.id, "action": action, "name": r.name});
                if let Some(texture_type) = r.texture_type {
                    value["texture_type"] = json!(texture_type);
                }
                value
            })
            .collect();
        assert!(!resources.is_empty());
        assert_eq!(cases.resources, resources);

        let actions = &mut file.root.configs[0].actions;
        assert_eq!(cases.actions.len(), actions.len());
        for (i, (case, action)) in cases.actions.iter().zip(actions.iter()).enumerate() {
            let what = format!("{} action {i}, {}", game.name(), action.r#type);
            let view = FxrActionView::new(&schema, action, game);
            assert_eq!(case.typed, view.is_typed(), "{what}");
            assert_eq!(case.names, view.names().collect::<Vec<_>>(), "{what}");
            for (name, value) in case.names.iter().zip(&case.values) {
                let what = format!("{what} {name}");
                assert_eq!(value.stored, view.is_stored(name), "{what}");
                if let Some(words) = &value.words {
                    assert_eq!(view.kind_of(name), FxrValueKind::Field, "{what}");
                    assert_eq!(*words, view.get_words(name).unwrap(), "{what}");
                    assert_eq!(value.value.is_some(), !view.conversions_of(name).is_empty(), "{what}");
                    if let Some(value) = &value.value {
                        let shown: Vec<u64> = view.get_value(name).unwrap().iter().map(|v| v.to_bits()).collect();
                        assert_eq!(*value, shown, "{what}");
                    }
                } else if let Some(curve) = &value.curve {
                    assert_eq!(view.kind_of(name), FxrValueKind::Property, "{what}");
                    let property = encode(view.get_curve(name).unwrap());
                    assert_eq!(curve[0], u32::from(u8::from(property.function)), "{what}");
                    assert_floats(&curve[1..], &property.fields, &what);
                } else {
                    assert_eq!(view.kind_of(name), FxrValueKind::Section10, "{what}");
                    assert_eq!(value.list.as_ref(), view.get_section10(name).unwrap(), "{what}");
                }
            }
            assert_eq!(view.kind_of("nothing"), FxrValueKind::None);
            assert!(view.get_words("nothing").is_err() && view.get_property("nothing").is_err());
        }

        assert!(cases.edits.len() > 50);
        for case in &cases.edits {
            let what = format!("{} action {} {}", game.name(), case.action, case.name);
            let mut view = FxrActionView::new(&schema, &mut actions[case.action], game);
            view.component_bounds_from_last = file.component_bounds_from_last;
            if let (Some(value), Some(words)) = (&case.value, &case.words) {
                let value: Vec<f64> = value.iter().map(|&v| f64::from_bits(v)).collect();
                view.set_value(&case.name, &value).unwrap();
                assert_eq!(*words, view.get_words(&case.name).unwrap(), "{what}");
                assert!(view.set_words(&case.name, &[0; 5]).is_err());
            } else if let (Some(curve), Some(fields)) = (&case.curve, &case.fields) {
                let curve = FxrCurve::decode(curve).unwrap();
                view.set_curve(&case.name, &curve, case.recompute).unwrap();
                assert_floats(fields, &view.get_property(&case.name).unwrap().unwrap().fields, &what);
            } else {
                view.set_section10(&case.name, case.list.clone().unwrap()).unwrap();
            }
        }
        assert!(file.to_bytes().unwrap() == fixture(&format!("view_{}.edited", game.name())), "{}", game.name());
    }
}

fn game(name: &str) -> FxrGame {
    FxrGame::ALL.into_iter().find(|game| game.name() == name).unwrap()
}

/// The bounds are still those from before, but the keyframes don't belong to the stored ones any more.
#[test]
fn converted_curves_can_get_other_keyframes() {
    #[derive(Deserialize)]
    struct Case {
        game: String,
        r#type: i16,
        name: String,
        property: FxrProperty,
        curve: FxrProperty,
        fields: Vec<u32>,
    }
    let schema = schema();
    let cases: Vec<Case> = json("added_keyframes.json");
    assert!(cases.len() > 10);
    for case in cases {
        let action = FxrAction { r#type: case.r#type, ..FxrAction::default() };
        let mut view = FxrActionView::new(&schema, action, game(&case.game));
        view.set_property(&case.name, case.property).unwrap();
        view.set_curve(&case.name, &FxrCurve::decode(&case.curve).unwrap(), Some(false)).unwrap();
        let property = view.get_property(&case.name).unwrap().unwrap();
        assert_eq!(case.fields, property.fields, "{} {} {}", case.game, case.r#type, case.name);
    }
}

#[test]
fn odd_values_have_the_same_names() {
    #[derive(Deserialize)]
    struct Resource {
        r#type: i16,
        name: String,
        value: u32,
        ids: Vec<i32>,
    }
    #[derive(Deserialize)]
    struct Tracer {
        game: String,
        typed: bool,
        words: Vec<Vec<u32>>,
        stored: Vec<bool>,
    }
    #[derive(Deserialize)]
    struct Cases {
        resources: Vec<Resource>,
        tracers: Vec<Tracer>,
    }
    let schema = schema();
    let cases: Cases = json("odd_names.json");
    for case in cases.resources {
        let mut file = Fxr::new(FxrGame::Er, 1);
        file.root.actions.push(FxrAction { r#type: case.r#type, ..FxrAction::default() });
        let mut view = FxrActionView::new(&schema, &mut file.root.actions[0], FxrGame::Er);
        view.set_property(&case.name, FxrProperty::constant(&[case.value], FxrGame::Er)).unwrap();
        let ids: Vec<i32> = file.resources(&schema, FxrGame::Er).unwrap().iter().map(|r| r.id).collect();
        assert_eq!(case.ids, ids, "{} {} {}", case.r#type, case.name, f32::from_bits(case.value));
    }
    assert!(cases.tracers.len() > 1);
    for case in cases.tracers {
        let action = FxrAction { r#type: 10012, fields2: vec![-2i32 as u32, 5, 6], ..FxrAction::default() };
        let view = FxrActionView::new(&schema, action, game(&case.game));
        assert_eq!(case.typed, view.is_typed(), "{}", case.game);
        let names: Vec<&str> = view.layout().unwrap().fields2.iter().map(|slot| slot.name.as_str()).collect();
        let words: Vec<_> = names.iter().map(|name| view.get_words(name).unwrap()).collect();
        assert_eq!(case.words, words, "{}", case.game);
        assert_eq!(case.stored, names.iter().map(|name| view.is_stored(name)).collect::<Vec<_>>(), "{}", case.game);
    }
}
