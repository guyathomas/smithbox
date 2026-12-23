//! Changes of curves and modifiers.

use crate::support::{check, fixture, random_curve, rows, tweak, value_type, Rng};
use crate::{game, text, GAMES};
use sb_fx::fxr3::{FxrCurve, FxrGame, FxrKeyframe, FxrPropertyFunction as Function, FxrValueType};
use sb_fxmodel::fx_model::{curves, modifiers};

fn functions() -> impl Iterator<Item = Function> {
    (0..8u8).map(Function::from)
}

fn pascal(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

/// Every operation on a random curve.
fn changes(rng: &mut Rng, function: Function, value_type: FxrValueType, prefix: &str) -> Vec<String> {
    let mut curve = random_curve(rng, function, value_type);
    if curve.r#loop && curve.sequence_duration() == 0.0 {
        curve.r#loop = false;
    }
    let is_component = function == Function::ComponentHermite;
    let mut lines = vec![format!("{prefix} curve {}", text::curve(&curve))];
    let mut add = |what: String, result: &FxrCurve| lines.push(format!("{prefix} {what} {}", text::curve(result)));

    for to in functions() {
        let mut from = curve.clone();
        from.r#loop &= !is_component || to == function;
        add(format!("to {}", u8::from(to)), &curves::convert(&from, to));
    }
    let positions = [-1.0, 0.0, 0.5, 1.25, 100.0, f32::NAN].map(|position| {
        format!("{prefix} at {} {}", text::bits(position), text::floats(Some(&curves::value(&curve, position))))
    });
    lines.extend(positions);
    let mut add = |what: String, result: &FxrCurve| lines.push(format!("{prefix} {what} {}", text::curve(result)));

    let mut normalized = curve.clone();
    curves::normalize(&mut normalized);
    add("normal".into(), &normalized);
    if let Some(constant) = &mut normalized.constant {
        *constant.last_mut().unwrap() = 0.5;
        curves::normalize(&mut normalized);
        add("normal".into(), &normalized);
    }

    for _ in 0..if curves::is_keyed(function) { 6 } else { 0 } {
        let mut changed = curve.clone();
        let component = if is_component { rng.below(curve.components()) } else { 0 };
        let position = rng.below(1000) as f32 / 200.0;
        let index = curves::add_key(&mut changed, component, position).unwrap();
        assert_eq!(curves::keys(&changed, component)[index].position, position);
        add(format!("add {component} {}", text::bits(position)), &changed);
        curves::keys_mut(&mut changed, component).unwrap()[0].position = rng.below(1000) as f32 / 100.0;
        curves::sort_keys(&mut changed);
        add("sort".into(), &changed);
        let index = rng.below(4);
        let is_removed = curves::remove_key(&mut changed, component, index);
        add(format!("remove {component} {index} {}", pascal(is_removed)), &changed);
    }

    let factors = [2.0, 1.0, 0.0, -0.1];
    add("editable".into(), &curves::to_editable(&curve, &factors));
    add("display".into(), &curves::to_display(&curve, &factors));
    add("display".into(), &curves::to_display(&curve, &[3.0]));

    let mut same = |a: &FxrCurve, b: &FxrCurve| lines.push(format!("{prefix} same {}", pascal(curves::is_same(a, b))));
    let mut other = curve.clone();
    same(&curve, &other);
    tweak(rng, &mut other);
    same(&curve, &other);
    other = curve.clone();
    curve.min = Some(vec![f32::NAN]);
    other.min = Some(vec![f32::NAN]);
    same(&curve, &other);
    (curve.duration, other.duration) = (f32::NAN, f32::NAN);
    same(&curve, &other);
    lines
}

#[test]
fn changes_curves_as_csharp_does() {
    let mut lines = Vec::new();
    for game in GAMES {
        let numbers: Vec<u8> = curves::functions(game).into_iter().map(u8::from).collect();
        lines.push(format!("functions {} {}", game.name(), text::joined(&numbers, " ")));
    }
    lines.extend(functions().map(|f| format!("keyed {} {}", u8::from(f), pascal(curves::is_keyed(f)))));
    for function in functions() {
        let number = u8::from(function);
        lines.extend(changes(&mut Rng(number.into()), function, FxrValueType::Vector2, &number.to_string()));
    }
    let expected = fixture("curves.txt");
    for (line, expected) in lines.iter().zip(expected.lines()) {
        assert_eq!(line, expected);
    }
    assert_eq!(lines.len(), expected.lines().count());

    for row in rows("curves_more.txt") {
        let [function, r#type, seed] = [0, 1, 2].map(|i| row[i].parse::<u8>().unwrap());
        let mut rng = Rng(500 + u64::from(seed) * 64 + u64::from(function) * 4 + u64::from(r#type));
        let lines = changes(&mut rng, function.into(), value_type(r#type.into()), "");
        check(&format!("curves-{function} {} {seed}", r#type), &row[3], &lines);
    }
}

#[test]
fn makes_modifiers_as_csharp_does() {
    let mut lines = Vec::new();
    for game in GAMES {
        let types: Vec<i32> = modifiers::modifier_types(game).collect();
        lines.push(format!("{} {}", game.name(), text::joined(&types, " ")));
        for r#type in types {
            for number in 0..4 {
                let mut rng = Rng(r#type as u64);
                let seed = || rng.below(i32::MAX as usize) as u32;
                let mut modifier = modifiers::create_modifier(game, r#type, value_type(number), seed).unwrap();
                let name = modifiers::modifier_name(r#type);
                let is_random = modifiers::is_random(r#type);
                assert_eq!(modifier.modifier_type(), r#type);
                let made = text::modifier(&modifier);
                lines.push(format!("{} {name} {} {made}", game.name(), pascal(is_random)));
                if game != FxrGame::Er {
                    continue;
                }

                let factors = [2.0, -0.1, 0.0];
                if is_random {
                    let range = usize::from(r#type == modifiers::RANDOM_RANGE);
                    modifiers::set_range(&mut modifier, range, &[1.0, 2.5, 3.0, 4.0, 5.0], &factors).unwrap();
                    modifiers::set_seed(&mut modifier, number, 77).unwrap();
                } else {
                    modifiers::set_external_id(&mut modifier, -10023);
                }
                lines.push(format!("set {}", text::modifier(&modifier)));
                modifier.fields.pop();
                let ranges = modifiers::ranges(&modifier, &factors);
                let ranges: Vec<String> = ranges.iter().map(|range| text::floats(Some(range))).collect();
                let seeds = text::joined(&modifiers::seeds(&modifier), ",");
                lines.push(format!("get {} {seeds} {}", ranges.join("/"), modifiers::external_id(&modifier)));
            }
        }
    }
    lines.push(format!("unknown {}", modifiers::modifier_name(7)));
    let expected = fixture("modifiers.txt");
    for (line, expected) in lines.iter().zip(expected.lines()) {
        assert_eq!(line, expected);
    }
    assert_eq!(lines.len(), expected.lines().count());
}

#[test]
fn refuses_what_a_modifier_does_not_have() {
    let ds3 = game("DS3");
    assert!(modifiers::create_modifier(ds3, modifiers::RANDOM_RANGE, value_type(0), || 0).is_err());
    let mut modifier = modifiers::create_modifier(ds3, modifiers::RANDOM_DELTA, value_type(1), || 9).unwrap();
    let before = modifier.clone();
    assert!(modifiers::set_range(&mut modifier, 1, &[1.0, 1.0], &[]).is_err());
    assert!(modifiers::set_seed(&mut modifier, 2, 1).is_err());
    assert_eq!(modifier, before);
    // A list that ends early is filled up
    modifier.fields.clear();
    assert_eq!(modifiers::ranges(&modifier, &[]), [[0.0, 0.0]]);
    modifiers::set_seed(&mut modifier, 1, 3).unwrap();
    assert_eq!(modifier.fields, [0, 3]);
    modifiers::set_range(&mut modifier, 0, &[1.0], &[2.0]).unwrap();
    assert_eq!(modifier.fields, [0, 3, 0.5f32.to_bits()]);
}

fn looping(positions: &[f32], function: Function) -> FxrCurve {
    let key = |&position: &f32| FxrKeyframe {
        position,
        value: vec![position + 1.0],
        r#in: Some(vec![0.0]),
        out: Some(vec![0.0]),
    };
    let keys: Vec<FxrKeyframe> = positions.iter().map(key).collect();
    let is_component = function == Function::ComponentHermite;
    FxrCurve {
        function,
        r#loop: true,
        duration: positions.last().copied().unwrap_or(0.0),
        keyframes: if is_component { Vec::new() } else { keys.clone() },
        component_keyframes: is_component.then(|| vec![keys]),
        ..FxrCurve::default()
    }
}

/// C# makes NaN out of a loop with a single key at 0.
#[test]
fn a_loop_without_a_length_keeps_its_value() {
    for function in
        [Function::Stepped, Function::Linear, Function::Bezier, Function::Hermite, Function::ComponentHermite]
    {
        let mut curve = looping(&[0.0], function);
        assert_eq!(curves::value(&curve, 0.0), [1.0], "{function:?}");
        assert_eq!(curves::convert(&curve, Function::Constant).constant, Some(vec![1.0]));
        let linear = curves::convert(&curve, Function::Linear);
        assert_eq!(linear.keyframes[0].value, [1.0]);
        curves::add_key(&mut curve, 0, 2.0).unwrap();
        assert_eq!(curves::keys(&curve, 0)[1].value, [1.0]);
    }
}

/// In C# the last key gets the value of the first.
#[test]
fn a_loop_keeps_its_last_key() {
    let curve = looping(&[0.0, 1.0, 2.0], Function::ComponentHermite);
    let linear = curves::convert(&curve, Function::Linear);
    let values: Vec<f32> = linear.keyframes.iter().map(|key| key.value[0]).collect();
    assert_eq!(values, [1.0, 2.0, 3.0]);
    assert!(linear.r#loop);
}

#[test]
fn curves_without_keys_do_no_harm() {
    for function in functions() {
        for components in [None, Some(Vec::new()), Some(vec![Vec::new(); 3])] {
            let empty = FxrCurve {
                function,
                value_type: value_type(2),
                component_keyframes: components,
                ..FxrCurve::default()
            };
            for to in functions() {
                let converted = curves::convert(&empty, to);
                assert_eq!(curves::is_keyed(converted.function), curves::is_keyed(to), "{function:?} {to:?}");
            }
            assert_eq!(curves::convert(&empty, Function::Constant).constant, Some(vec![0.0; 3]));
            let mut curve = empty.clone();
            curves::add_key(&mut curve, 2, 1.0);
            curves::add_key(&mut curve, 7, 1.0);
            curves::remove_key(&mut curve, 0, 0);
            curves::remove_key(&mut curve, 7, 0);
            curves::sort_keys(&mut curve);
            curves::keys(&curve, 7);
            curves::to_display(&curve, &[2.0; 3]);
        }
    }
    // C# throws here, as it looks for the last key
    let empty = FxrCurve { function: Function::Linear, ..FxrCurve::default() };
    let converted = curves::convert(&empty, Function::ComponentHermite);
    assert_eq!(curves::keys(&converted, 0).len(), 1);
}

#[test]
fn the_only_key_stays() {
    for function in [Function::Linear, Function::ComponentHermite] {
        let mut curve = curves::convert(&FxrCurve { constant: Some(vec![3.0]), ..FxrCurve::default() }, function);
        assert!(!curves::remove_key(&mut curve, 0, 0));
        curves::add_key(&mut curve, 0, 1.0);
        assert!(!curves::remove_key(&mut curve, 0, 2));
        assert!(curves::remove_key(&mut curve, 0, 0));
        assert_eq!(curves::keys(&curve, 0).len(), 1);
    }
}
