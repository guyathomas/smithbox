//! Compares DLSE effects and ESDs with fixtures written by the C# library (tauri/parity).

use sb_fx::ffxdlse::{
    Action, ActionView, ConstantValue, EvaluatableBody, FfxGame, FfxSchema, FxEffect, Param, ParamBody, ParamList,
    PrimitiveColor, State, StreamFormat, Trigger, Variant, MAX_DEPTH,
};
use sb_fx::{EsdDlse, FfxDlse};
use sb_io::{Error, SoulsFile, Vector2, Vector4};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

fn path(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", name].iter().collect()
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn json<T: DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Where the values differ. Floats are compared as f32, whose digits the two sides write differently.
fn differences(place: &str, expected: &Value, actual: &Value, found: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, a) in a {
                differences(&format!("{place}.{key}"), a, b.get(key).unwrap_or(&Value::Null), found);
            }
            found.extend(b.keys().filter(|&k| !a.contains_key(k)).map(|k| format!("{place}.{k} isn't in the fixture")));
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                differences(&format!("{place}[{i}]"), a, b, found);
            }
        }
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            if a.as_f64().unwrap() as f32 != b.as_f64().unwrap() as f32 {
                found.push(format!("{place}: {a} in C#, {b} here"));
            }
        }
        _ if expected == actual => {}
        _ => found.push(format!("{place}: {expected} in C#, {actual} here")),
    }
}

fn assert_same(name: &str, expected: &Value, actual: impl Serialize) {
    let mut found = Vec::new();
    differences("", expected, &serde_json::to_value(actual).unwrap(), &mut found);
    assert!(found.is_empty(), "{name}: {} differences:\n{}", found.len(), found[..found.len().min(20)].join("\n"));
}

fn assert_bytes(name: &str, expected: &[u8], actual: &[u8]) {
    if expected != actual {
        let at = expected.iter().zip(actual).position(|(a, b)| a != b).unwrap_or(expected.len().min(actual.len()));
        panic!("{name}: {} bytes in C#, {} here, first difference at 0x{at:X}", expected.len(), actual.len());
    }
}

/// Reads every file of a folder, compares it with what C# reads, and writes it back.
fn check<T>(folder: &str, lenient: bool, expected_count: usize)
where
    T: SoulsFile + Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let mut names: Vec<String> = std::fs::read_dir(path(folder))
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter_map(|f| f.strip_suffix(".bin").map(|name| format!("{folder}/{name}")))
        .collect();
    names.sort();
    for name in &names {
        let bytes = fixture(&format!("{name}.bin"));
        assert!(T::is(&bytes), "{name} isn't recognised");
        assert!(!lenient || T::from_bytes(&bytes).is_err(), "{name} can be read with asserts");
        let read = T::from_bytes_with(&bytes, lenient).unwrap_or_else(|e| panic!("{name}: {e}"));

        assert_same(name, &json(&format!("{name}.json")), &read);
        assert!(json::<T>(&format!("{name}.json")) == read, "{name}: the values differ");

        // C# lists the classes anew, and drops what it doesn't read
        let written =
            if path(&format!("{name}.written")).exists() { fixture(&format!("{name}.written")) } else { bytes };
        assert_bytes(name, &written, &read.to_bytes().unwrap());
    }
    assert_eq!(names.len(), expected_count);
}

#[test]
fn ffxdlse() {
    check::<FfxDlse>("ffxdlse", false, 124);
}

#[test]
fn ffxdlse_without_asserts() {
    check::<FfxDlse>("ffxdlse_lenient", true, 8);
}

#[test]
fn ffxdlse_esd() {
    check::<EsdDlse>("ffxdlse_esd", false, 19);
}

/// Every type, as C# creates it.
fn default_params() -> Vec<ParamBody> {
    let color = PrimitiveColor::default();
    let param = || Box::new(Param::from(ParamBody::Param1 { int: 0 }));
    let (unk04, arg_index) = (0, 0);
    vec![
        ParamBody::Param1 { int: 0 },
        ParamBody::Param2 { ints: vec![] },
        ParamBody::Param5 { tick_ints: vec![] },
        ParamBody::Param6 { tick_ints: vec![] },
        ParamBody::Param7 { float: 0.0 },
        ParamBody::Param9 { tick_floats: vec![] },
        ParamBody::Param11 { tick_floats: vec![] },
        ParamBody::Param12 { tick_floats: vec![] },
        ParamBody::Param13 { tick_float3s: vec![] },
        ParamBody::Param15 { color },
        ParamBody::Param17 { tick_colors: vec![] },
        ParamBody::Param18 { tick_colors: vec![] },
        ParamBody::Param19 { tick_colors: vec![] },
        ParamBody::Param20 { tick_colors: vec![] },
        ParamBody::Param21 { tick_color3s: vec![] },
        ParamBody::Param37 { effect_id: 0, param_list: ParamList::default() },
        ParamBody::Param38 { action_id: 0, param_list: ParamList::default() },
        ParamBody::Param40 { texture_id: 0 },
        ParamBody::Param41 { unk04 },
        ParamBody::Param44 { unk04, arg_index },
        ParamBody::Param45 { unk04, arg_index },
        ParamBody::Param46 { unk04, arg_index },
        ParamBody::Param47 { unk04, arg_index },
        ParamBody::Param59 { unk04, arg_index },
        ParamBody::Param60 { unk04, arg_index },
        ParamBody::Param66 { unk04, arg_index },
        ParamBody::Param68 { sound_id: 0 },
        ParamBody::Param69 { unk04 },
        ParamBody::Param70 { tick: 0.0 },
        ParamBody::Param71 { unk04, arg_index },
        ParamBody::Param72 { unk04, arg_index, unk0c: 0 },
        ParamBody::Param79 { int1: 0, int2: 0 },
        ParamBody::Param81 { float1: 0.0, float2: 0.0 },
        ParamBody::Param82 { param: param(), float: 0.0 },
        ParamBody::Param83 { color1: color, color2: color },
        ParamBody::Param84 { param: param(), color },
        ParamBody::Param85 { tick1: 0.0, tick2: 0.0 },
        ParamBody::Param87 { unk04, arg_index },
    ]
}

/// New objects get the versions and types of the format.
#[test]
fn ffxdlse_new() {
    for (name, format) in [("new_ds2", StreamFormat::DS2), ("new_des", StreamFormat::DES)] {
        let mut ffx = FfxDlse { format, ..FfxDlse::default() };
        ffx.effect.id = 7;
        for body in default_params() {
            let alone = FxEffect { param_list1: ParamList::new(vec![body.clone().into()]), ..FxEffect::default() };
            // DES doesn't have every type
            if (FfxDlse { format, effect: alone }).to_bytes().is_ok() {
                ffx.effect.param_list1.params.push(body.into());
            }
        }
        ffx.effect.param_list1.unk04 = 5;
        ffx.effect.resource_set.vector2.push(3);
        ffx.effect.state_map.states.push(State {
            actions: vec![Action::new(9, vec![])],
            triggers: vec![Trigger::new(1, EvaluatableBody::not(EvaluatableBody::TotalTick))],
            ..State::default()
        });
        assert_bytes(name, &fixture(&format!("ffxdlse_edited/{name}.bin")), &ffx.to_bytes().unwrap());
    }

    let effect = FxEffect { id: 8, ..FxEffect::default() };
    let variant = Variant { hash: 6, effect: effect.clone(), ..Variant::default() };
    let mut wrapper =
        FfxDlse { format: StreamFormat::DES, effect: FxEffect { variants: Some(vec![variant]), ..effect } };
    assert_bytes("new_wrapper", &fixture("ffxdlse_edited/new_wrapper.bin"), &wrapper.to_bytes().unwrap());
    // C# writes this too, but can't read it
    wrapper.format = StreamFormat::DS2;
    let data = wrapper.to_bytes().unwrap();
    assert_bytes("new_wrapper_ds2", &fixture("ffxdlse_edited/new_wrapper_ds2.bin"), &data);
    assert!(FfxDlse::from_bytes(&data).is_err());
}

#[test]
fn ffxdlse_constants() {
    let mut ffx = FfxDlse::from_bytes(&fixture("ffxdlse/ds2_all_types.bin")).unwrap();
    let params = &mut ffx.effect.param_list1.params;
    let values: Vec<_> = params.iter().map(Param::constant).collect();
    assert_same("values", &json("ffxdlse_edited/values.json"), &values);

    for (param, old) in params.iter_mut().zip(values) {
        let set = [
            ConstantValue::Int(77),
            ConstantValue::Float(7.5),
            ConstantValue::Color(Vector4::new(1.0, 2.0, 3.0, 4.0)),
            ConstantValue::Ints([8, 9]),
            ConstantValue::Floats(Vector2::new(5.0, 6.0)),
        ]
        .into_iter()
        .filter(|&value| param.set_constant(value) && param.constant() == Some(value))
        .count();
        assert_eq!(set, usize::from(old.is_some()), "{param:?}");
    }
    ffx.effect.state_map.states.remove(0);
    let action = Action::new(1, vec![ParamBody::Param7 { float: 2.0 }.into()]);
    ffx.effect.state_map.states.push(State { actions: vec![action], ..State::default() });
    assert_bytes("ds2_all_types", &fixture("ffxdlse_edited/ds2_all_types.bin"), &ffx.to_bytes().unwrap());
}

#[test]
fn ffxdlse_conditions_as_text() {
    let ffx = FfxDlse::from_bytes(&fixture("ffxdlse/ds2_triggers.bin")).unwrap();
    let texts: Vec<String> = ffx.effect.state_map.states[0].triggers.iter().map(|t| t.evaluator.to_string()).collect();
    assert_eq!(texts, json::<Vec<String>>("ffxdlse_edited/texts.json"));
}

#[test]
fn ffxdlse_floats_keep_their_bits() {
    let mut data = fixture("ffxdlse/ds2_type07.bin");
    let ffx = FfxDlse::from_bytes(&data).unwrap();
    let ParamBody::Param7 { float } = ffx.effect.param_list1.params[0].body else { panic!() };
    // The names of the classes come before it
    let at = data.windows(4).rposition(|w| w == float.to_le_bytes()).unwrap();
    for bits in [0x7FC01234u32, 0x7F812345, 0xFFFFFFFF, 0x80000000, 1] {
        data[at..at + 4].copy_from_slice(&bits.to_le_bytes());
        assert_bytes("float", &data, &FfxDlse::from_bytes(&data).unwrap().to_bytes().unwrap());
    }
}

fn nested_param(depth: usize) -> Param {
    (1..depth).fold(ParamBody::Param1 { int: 1 }.into(), |param, _| {
        ParamBody::Param82 { param: Box::new(param), float: 0.0 }.into()
    })
}

/// What can be written can be read again.
#[test]
fn ffxdlse_nesting_has_a_limit() {
    for format in [StreamFormat::DS2, StreamFormat::DES] {
        let nested = |depth: usize| {
            let calls = (1..depth).fold(ParamBody::Param1 { int: 1 }, |param, _| ParamBody::Param38 {
                action_id: 1,
                param_list: ParamList::new(vec![param.into()]),
            });
            let condition = (1..depth).fold(EvaluatableBody::TotalTick, |e, _| EvaluatableBody::not(e));
            let mut ffx = FfxDlse { format, ..FfxDlse::default() };
            ffx.effect.param_list1.params.push(calls.into());
            if format == StreamFormat::DS2 {
                ffx.effect.param_list1.params.push(nested_param(depth));
            }
            ffx.effect.state_map.states =
                vec![State { triggers: vec![Trigger::new(0, condition)], ..State::default() }];
            ffx
        };
        let data = nested(MAX_DEPTH).to_bytes().unwrap();
        assert_bytes("nested", &data, &FfxDlse::from_bytes(&data).unwrap().to_bytes().unwrap());
        assert!(nested(MAX_DEPTH + 1).to_bytes().is_err());
    }
}

/// An ESD also starts with "DLSE", but has another byte order.
#[test]
fn ffxdlse_and_esd_differ() {
    let (ffx, esd) = (fixture("ffxdlse/des_empty.bin"), fixture("ffxdlse_esd/empty.bin"));
    assert!(!EsdDlse::is(&ffx) && EsdDlse::from_bytes(&ffx).is_err());
    assert!(FfxDlse::is(&esd) && FfxDlse::from_bytes(&esd).is_err());
    assert!(!FfxDlse::is(b"DLS") && !EsdDlse::is(b"DLSE\0\x02\0"));
}

#[test]
fn ffxdlse_esd_old_versions_are_unsupported() {
    let data = fixture("ffxdlse_edited/esd_version21.bin");
    assert!(!EsdDlse::is(&data));
    assert!(matches!(EsdDlse::from_bytes_with(&data, true), Err(Error::Unsupported(_))));
}

#[test]
fn ffxdlse_esd_problems() {
    use sb_fx::esddlse::{Event, EventId, ExternalEvent, HostEvent, Map, MapState, StateId, Target, Transition};
    use sb_fx::esddlse::{TransitionId, MAX_EVENT_ARGS};

    // The host event is in a state the map doesn't list. C# can read such a file, but not write it.
    let mut esd = EsdDlse {
        maps: vec![Map { transitions: vec![TransitionId(0)], ..Map::default() }],
        states: vec![MapState { exit_events: vec![EventId(0)], ..MapState::default() }],
        transitions: vec![Transition { target: Some(Target::State(StateId(0))), ..Transition::default() }],
        events: vec![Event::Host(HostEvent::default())],
        ..EsdDlse::default()
    };
    assert_eq!(EsdDlse::from_bytes(&esd.to_bytes().unwrap()).unwrap(), esd);

    let command = |args: usize| Event::External(ExternalEvent { command_id: 1, args: vec![vec![1]; args] });
    esd.events[0] = command(MAX_EVENT_ARGS);
    assert_eq!(EsdDlse::from_bytes(&esd.to_bytes().unwrap()).unwrap(), esd);
    esd.events[0] = command(MAX_EVENT_ARGS + 1);
    assert!(esd.to_bytes().is_err());
    esd.events.clear();
    assert!(esd.to_bytes().is_err());
    // What nothing leads to isn't written
    esd.maps.clear();
    assert_eq!(esd.to_bytes().unwrap(), EsdDlse::default().to_bytes().unwrap());
}

#[test]
fn ffxdlse_esd_with_too_much_is_refused() {
    let data = fixture("ffxdlse_esd/six_args.bin");
    assert!(EsdDlse::from_bytes(&[&data[..], &[0]].concat()).is_err());

    let args = data.windows(8).position(|w| w == [0x11, 0x22, 0x33, 0x44, 0, 0, 0, 7]).unwrap() + 8;
    let mut other = data.clone();
    other[args - 1] = 8;
    // One more argument: class, length and byte
    other.splice(args..args, data[args..args + 7].to_vec());
    let error = EsdDlse::from_bytes(&other).unwrap_err().to_string();
    assert!(error.contains("7 arguments"), "{error}");
}

/// C# keeps these when it reads a file, but its editor can't open them.
#[test]
fn ffxdlse_esd_missing_and_shared_maps_are_refused() {
    let data = fixture("ffxdlse_esd/empty_map.bin");
    // The count and the pointer come before the 28 bytes of the map, and those before the 8 bytes at the end
    let (map_end, count_end) = (data.len() - 8, data.len() - 8 - 28 - 6);
    assert_eq!(data[count_end - 4..count_end + 6], [0, 0, 0, 1, 0, 3, 0, 0, 0, 1]);
    for id in [0, 1, 2] {
        let mut other = data.clone();
        other[count_end - 1] = 2;
        let mut map = [&data[count_end..count_end + 5], &[id]].concat();
        if id == 2 {
            map.extend(&data[count_end + 6..map_end]);
        }
        other.splice(map_end..map_end, map);
        assert_eq!(EsdDlse::from_bytes(&other).is_ok(), id == 2, "{id}");
    }
}

#[test]
fn ffxdlse_schema() {
    let schema = FfxSchema::parse(&String::from_utf8(fixture("ffxdlse_schema/schema.json")).unwrap()).unwrap();
    assert_same("schema", &json("ffxdlse_schema/values.json"), &schema);
    assert_eq!(schema.scheme_type(13, FfxGame::DES), 15);
    assert_eq!(schema.scheme_type(13, FfxGame::DS2), 13);
    let (&node, def) = schema.node_types.first().unwrap();
    let (&game, layout) = def.games.first().unwrap();
    assert_eq!(schema.node_layout(node, game), Some(layout));
    assert!(schema.node_layout(i32::MIN, game).is_none());

    for (section, value) in [
        ("actions", r#"{"a":{}}"#),
        ("actions", r#"{"1":2}"#),
        ("actions", r#"{"1":{"games":{"DS2":{"params":3}}}}"#),
        ("actions", r#"{"1":{"games":{"DS2":{"paramCounts":[0.5]}}}}"#),
        ("actions", r#"{"1":{"games":{"DS2":{"params":[{"min":null}]}}}}"#),
        ("valueTypes", "[]"),
        ("desValueTypes", r#"{"1":3000000000}"#),
        ("enums", r#"{"a":{"members":{"b":{"value":"1"}}}}"#),
    ] {
        assert!(FfxSchema::parse(&format!(r#"{{"{section}":{value}}}"#)).is_err(), "{section} {value}");
    }
    assert_eq!(FfxSchema::parse("\u{FEFF}{}").unwrap(), FfxSchema::default());
}

#[test]
fn ffxdlse_action_views() {
    #[derive(Deserialize)]
    struct Case {
        action: i32,
        game: FfxGame,
        types: Vec<i32>,
        fits: bool,
        misfit: Option<String>,
        names: Vec<String>,
        indexes: Vec<i64>,
        kinds: Vec<Option<String>>,
    }
    let schema = FfxSchema::parse(&String::from_utf8(fixture("ffxdlse_schema/schema.json")).unwrap()).unwrap();
    let cases: Vec<Case> = json("ffxdlse_schema/views.json");
    assert!(cases.iter().filter(|c| c.fits).count() > 20 && cases.len() > 200);
    for case in cases {
        let param = |&file_type| Param { file_type: Some(file_type), ..ParamBody::Param1 { int: 3 }.into() };
        let list = ParamList::new(case.types.iter().map(param).collect());
        let view = ActionView::new(&schema, case.game, case.action, &list);
        let name = format!("action {} {:?} {:?}", case.action, case.game, case.types);
        assert_eq!((view.fits(), view.misfit()), (case.fits, case.misfit), "{name}");
        assert_eq!((0..case.names.len()).map(|i| view.name_of(i)).collect::<Vec<_>>(), case.names, "{name}");
        let indexes: Vec<i64> = case.names.iter().map(|n| view.index_of(n).map_or(-1, |i| i as i64)).collect();
        assert_eq!(indexes, case.indexes, "{name}");
        let kinds: Vec<_> = (0..case.types.len()).map(|i| view.type_of(i).and_then(|t| t.kind.clone())).collect();
        assert_eq!(kinds, case.kinds, "{name}");
        for (name, index) in case.names.iter().zip(indexes) {
            assert_eq!(view.value(name), (index >= 0).then_some(ConstantValue::Int(3)));
        }
    }

    let effect = FxEffect::default();
    let view = ActionView::for_effect(&schema, FfxGame::DS2, &effect, true);
    assert_eq!(view.def.unwrap().key, "effect2");
}
