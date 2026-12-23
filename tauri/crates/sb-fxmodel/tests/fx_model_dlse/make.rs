//! Random effects, the same as the C# generator makes.

use crate::support::{float, Rng};
use sb_fx::ffxdlse::{
    Action, BinaryOperator, Evaluatable, EvaluatableBody, FfxDlse, FxEffect as Effect, Param, ParamBody, ParamList,
    PrimitiveColor, ResourceSet, State, StreamFormat, TickColor, TickColor3, TickFloat, TickFloat3, TickInt, Trigger,
    Variant, DES_BODY_TYPES,
};
use sb_io::SoulsFile;

const DS2_TYPES: [i32; 36] = [
    1, 2, 5, 6, 7, 9, 11, 12, 13, 15, 17, 18, 19, 20, 21, 37, 38, 40, 41, 44, 45, 46, 47, 59, 60, 66, 68, 69, 70, 71,
    79, 81, 82, 83, 84, 85,
];

/// The types of values that a file can have.
pub fn types(format: StreamFormat) -> Vec<i32> {
    match format {
        StreamFormat::DS2 => DS2_TYPES.into_iter().chain([87]).collect(),
        StreamFormat::DES => {
            let mut types: Vec<i32> = DES_BODY_TYPES.iter().map(|(des, _)| *des).collect();
            types.sort_unstable();
            types
        }
    }
}

/// Small ones are common, since those are the numbers of the schema's actions.
pub fn int(rng: &mut Rng) -> i32 {
    match rng.below(8) {
        0 => 0,
        1 => i32::MAX,
        2 => i32::MIN,
        3 => -1,
        4 => rng.below(100000) as i32,
        _ => rng.below(100) as i32,
    }
}

fn ints(rng: &mut Rng) -> Vec<i32> {
    (0..rng.below(4)).map(|_| int(rng)).collect()
}

fn color(rng: &mut Rng) -> PrimitiveColor {
    let [r, g, b, a] = [(); 4].map(|()| float(rng));
    PrimitiveColor::new(r, g, b, a)
}

fn keys<T>(rng: &mut Rng, make: fn(&mut Rng, f32) -> T) -> Vec<T> {
    let mut tick = 0.0;
    let mut keys = Vec::new();
    for _ in 0..rng.below(4) {
        keys.push(make(rng, tick));
        tick += rng.below(1000) as f32 / 300.0;
    }
    keys
}

fn int_keys(rng: &mut Rng) -> Vec<TickInt> {
    keys(rng, |rng, tick| TickInt { tick, int: int(rng) })
}

fn float_keys(rng: &mut Rng) -> Vec<TickFloat> {
    keys(rng, |rng, tick| TickFloat { tick, float: float(rng) })
}

fn color_keys(rng: &mut Rng) -> Vec<TickColor> {
    keys(rng, |rng, tick| TickColor { tick, color: color(rng) })
}

pub fn body_type(file_type: i32, format: StreamFormat) -> i32 {
    match format {
        StreamFormat::DS2 => file_type,
        StreamFormat::DES => DES_BODY_TYPES.iter().find(|(des, _)| *des == file_type).unwrap().1,
    }
}

/// A param with random contents. Below depth 3 there are no more calls and wrapped values.
pub fn param(rng: &mut Rng, format: StreamFormat, file_type: i32, depth: usize) -> Param {
    let is_nested = depth > 3 && matches!(body_type(file_type, format), 37 | 38 | 82 | 84);
    let file_type = if is_nested { 1 } else { file_type };
    let class_version = (format == StreamFormat::DES).then(|| 1 + rng.below(2) as i32);
    let body = body(rng, format, body_type(file_type, format), depth);
    Param { class_version, file_type: Some(file_type), body }
}

fn body(rng: &mut Rng, format: StreamFormat, body_type: i32, depth: usize) -> ParamBody {
    macro_rules! argument {
        ($body:ident) => {
            ParamBody::$body { unk04: int(rng), arg_index: int(rng) }
        };
    }
    match body_type {
        1 => ParamBody::Param1 { int: int(rng) },
        2 => ParamBody::Param2 { ints: ints(rng) },
        5 => ParamBody::Param5 { tick_ints: int_keys(rng) },
        6 => ParamBody::Param6 { tick_ints: int_keys(rng) },
        7 => ParamBody::Param7 { float: float(rng) },
        9 => ParamBody::Param9 { tick_floats: float_keys(rng) },
        11 => ParamBody::Param11 { tick_floats: float_keys(rng) },
        12 => ParamBody::Param12 { tick_floats: float_keys(rng) },
        13 => ParamBody::Param13 {
            tick_float3s: keys(rng, |rng, tick| {
                let [float1, float2, float3] = [(); 3].map(|()| float(rng));
                TickFloat3 { tick, float1, float2, float3 }
            }),
        },
        15 => ParamBody::Param15 { color: color(rng) },
        17 => ParamBody::Param17 { tick_colors: color_keys(rng) },
        18 => ParamBody::Param18 { tick_colors: color_keys(rng) },
        19 => ParamBody::Param19 { tick_colors: color_keys(rng) },
        20 => ParamBody::Param20 { tick_colors: color_keys(rng) },
        21 => ParamBody::Param21 {
            tick_color3s: keys(rng, |rng, tick| {
                let [color1, color2, color3] = [(); 3].map(|()| color(rng));
                TickColor3 { tick, color1, color2, color3 }
            }),
        },
        37 => ParamBody::Param37 { effect_id: int(rng), param_list: list(rng, format, depth + 1) },
        38 => ParamBody::Param38 { action_id: int(rng), param_list: list(rng, format, depth + 1) },
        40 => ParamBody::Param40 { texture_id: int(rng) },
        41 => ParamBody::Param41 { unk04: int(rng) },
        44 => argument!(Param44),
        45 => argument!(Param45),
        46 => argument!(Param46),
        47 => argument!(Param47),
        59 => argument!(Param59),
        60 => argument!(Param60),
        66 => argument!(Param66),
        68 => ParamBody::Param68 { sound_id: int(rng) },
        69 => ParamBody::Param69 { unk04: int(rng) },
        70 => ParamBody::Param70 { tick: float(rng) },
        71 => argument!(Param71),
        72 => ParamBody::Param72 { unk04: int(rng), arg_index: int(rng), unk0c: int(rng) },
        79 => ParamBody::Param79 { int1: int(rng), int2: int(rng) },
        81 => ParamBody::Param81 { float1: float(rng), float2: float(rng) },
        82 => ParamBody::Param82 { param: Box::new(inner(rng, format, depth + 1)), float: float(rng) },
        83 => ParamBody::Param83 { color1: color(rng), color2: color(rng) },
        84 => ParamBody::Param84 { param: Box::new(inner(rng, format, depth + 1)), color: color(rng) },
        85 => ParamBody::Param85 { tick1: float(rng), tick2: float(rng) },
        87 => argument!(Param87),
        other => panic!("{other}"),
    }
}

fn call(rng: &mut Rng, format: StreamFormat, depth: usize) -> Param {
    let first = if format == StreamFormat::DES { 31 } else { 37 };
    let file_type = first + rng.below(2) as i32;
    param(rng, format, file_type, depth)
}

/// What is wrapped.
fn inner(rng: &mut Rng, format: StreamFormat, depth: usize) -> Param {
    if rng.below(3) == 0 {
        call(rng, format, depth)
    } else {
        any_param(rng, format, depth)
    }
}

fn any_param(rng: &mut Rng, format: StreamFormat, depth: usize) -> Param {
    let types = types(format);
    let file_type = types[rng.below(types.len())];
    param(rng, format, file_type, depth)
}

/// One in three has only calls.
fn list(rng: &mut Rng, format: StreamFormat, depth: usize) -> ParamList {
    let has_only_calls = depth <= 3 && rng.below(3) == 0;
    let unk04 = rng.below(3) as i32;
    let class_version = (format == StreamFormat::DES).then(|| 1 + rng.below(2) as i32);
    let mut params = Vec::new();
    for _ in 0..rng.below(4) {
        params.push(if has_only_calls { call(rng, format, depth) } else { any_param(rng, format, depth) });
    }
    ParamList { class_version, unk04, params }
}

fn evaluator(rng: &mut Rng, depth: usize) -> Evaluatable {
    let body = match rng.below(if depth > 5 { 9 } else { 18 }) {
        0 => EvaluatableBody::Constant { value: int(rng) },
        1 => EvaluatableBody::Evaluatable2 { unk00: int(rng), arg_index: int(rng) },
        2 => EvaluatableBody::Evaluatable3 { unk00: int(rng), arg_index: int(rng) },
        3 => EvaluatableBody::CurrentTick,
        4 => EvaluatableBody::TotalTick,
        5 => EvaluatableBody::ChildExists,
        6 => EvaluatableBody::ParentExists,
        7 => EvaluatableBody::DistanceFromCamera,
        8 => EvaluatableBody::EmittersStopped,
        17 => EvaluatableBody::Not { operand: Box::new(evaluator(rng, depth + 1)) },
        kind => {
            use BinaryOperator::{And, Or, EQ, GE, GT, LE, LT, NE};
            let operator = [And, Or, GE, GT, LE, LT, EQ, NE][kind - 9];
            EvaluatableBody::binary(operator, evaluator(rng, depth + 1), evaluator(rng, depth + 1))
        }
    };
    body.into()
}

fn state(rng: &mut Rng, format: StreamFormat, state_count: usize) -> State {
    let mut state = State::default();
    for _ in 0..rng.below(4) {
        state.actions.push(Action { class_version: None, id: int(rng), param_list: list(rng, format, 1) });
    }
    for _ in 0..rng.below(4) {
        let target = if rng.below(6) == 0 { int(rng) } else { rng.below(state_count + 1) as i32 - 1 };
        state.triggers.push(Trigger::new(target, evaluator(rng, 1)));
    }
    state
}

fn effect(rng: &mut Rng, format: StreamFormat) -> Effect {
    let id = int(rng);
    let class_version = (format == StreamFormat::DES).then(|| 3 + rng.below(2) as i32);
    let (param_list1, param_list2) = (list(rng, format, 1), list(rng, format, 1));
    let mut effect = Effect { class_version, id, param_list1, param_list2, ..Effect::default() };
    let count = rng.below(5);
    effect.state_map.states = (0..count).map(|_| state(rng, format, count)).collect();
    let [vector1, vector2, vector3, vector4, vector5] = [(); 5].map(|()| ints(rng));
    effect.resource_set = ResourceSet { class_version: None, vector1, vector2, vector3, vector4, vector5 };
    effect
}

/// An effect, or a file with three of them, as it is after it was written.
fn file(rng: &mut Rng, format: StreamFormat, is_wrapper: bool) -> FfxDlse {
    let effect = if is_wrapper {
        let id = int(rng);
        let variant = |rng: &mut Rng| Variant {
            unk00: rng.below(3) as i16,
            hash: rng.next() as u32,
            effect: effect(rng, format),
        };
        Effect { id, variants: Some((0..3).map(|_| variant(rng)).collect()), ..Effect::default() }
    } else {
        effect(rng, format)
    };
    FfxDlse::from_bytes(&FfxDlse { format, effect }.to_bytes().unwrap()).unwrap()
}

pub fn random(seed: u64) -> FfxDlse {
    let format = if seed.is_multiple_of(2) { StreamFormat::DES } else { StreamFormat::DS2 };
    file(&mut Rng(10000 + seed), format, seed % 8 == 6)
}
