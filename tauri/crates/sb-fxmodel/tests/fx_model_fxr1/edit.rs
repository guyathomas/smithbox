//! Random changes of values and exits, the same as the C# generator makes. Each gives a letter for what it did.

use crate::support::{float, floats, tweak, Rng};
use sb_fx::fxr3::{FxrCurve, FxrKeyframe, FxrPropertyFunction as Function};
use sb_fxmodel::fx_model::{FxContent, FxEffect, FxExpression, FxExpressionKind as Kind, ItemId, ValuePath};

/// What isn't changed because it can't be is `f`.
pub fn value(rng: &mut Rng, effect: &mut FxEffect, action: ItemId, index: usize) -> char {
    let mut path = ValuePath::from(index);
    let mut value = effect.value(action, path).unwrap();
    while let FxContent::Wrapped { inner, .. } = value.content {
        value = *inner;
        path.inner += 1;
    }
    match value.content {
        FxContent::Curve(old) => {
            let (curve, letter) = curve(rng, old.curve, value.components);
            let result = effect.set_curve(action, path, &curve);
            assert_eq!(result.is_err(), letter == 'f', "{result:?}");
            letter
        }
        FxContent::List(list) => {
            let mut list = list.unwrap();
            if rng.below(4) != 0 {
                let index = rng.below(list.len() + 1);
                list.insert(index, int(rng));
            }
            effect.set_list(action, path, &list).unwrap();
            'l'
        }
        FxContent::Numbers(mut numbers) => {
            for value in &mut numbers {
                if rng.below(3) != 0 {
                    *value = number(rng);
                }
            }
            effect.set_numbers(action, path, &numbers).unwrap();
            'n'
        }
        _ => '-',
    }
}

fn int(rng: &mut Rng) -> i32 {
    match rng.below(8) {
        0 => 0,
        1 => i32::MAX,
        2 => i32::MIN,
        3 => -1,
        4 => rng.below(100000) as i32,
        _ => rng.below(100) as i32,
    }
}

fn number(rng: &mut Rng) -> f64 {
    match rng.below(20) {
        0 => 0.0,
        1 => 1.0,
        2 => 0.5,
        3 => 1.5,
        4 => -2.5,
        5 => 3e9,
        6 => -1e20,
        7 => f64::from_bits(0x7FF8000000000000),
        8 => -0.0,
        9 => 123456789.0,
        _ => (rng.below(2000001) as i32 - 1000000) as f64 / 1000.0,
    }
}

fn curve(rng: &mut Rng, mut curve: FxrCurve, components: usize) -> (FxrCurve, char) {
    let letter = match rng.below(7) {
        0 => 's',
        1 => {
            curve.function = if curve.function == Function::Linear { Function::Bezier } else { Function::Linear };
            'f'
        }
        2 => {
            curve.r#loop = !curve.r#loop;
            'f'
        }
        3 if !curve.keyframes.is_empty() => {
            curve.keyframes.remove(rng.below(curve.keyframes.len()));
            'r'
        }
        4 | 5 => {
            let has_tangents = rng.below(2) == 0;
            let index = rng.below(curve.keyframes.len() + 1);
            let position = float(rng);
            // Too few are filled with 0
            let count = if rng.below(4) == 0 { components - 1 } else { components };
            let value = floats(rng, count);
            let r#in = has_tangents.then(|| floats(rng, components));
            let out = has_tangents.then(|| floats(rng, components));
            curve.keyframes.insert(index, FxrKeyframe { position, value, r#in, out });
            'a'
        }
        _ => {
            tweak(rng, &mut curve);
            't'
        }
    };
    (curve, letter)
}

/// Changes an exit of an effect with so many states. What isn't changed because it can't be is `x`.
pub fn exit(rng: &mut Rng, effect: &mut FxEffect, id: ItemId, state_count: usize) -> char {
    if rng.below(4) == 0 {
        let target = rng.below(state_count + 1);
        let result = effect.set_exit_target(id, target);
        assert_eq!(result.is_ok(), target < state_count);
        return if result.is_ok() { 't' } else { 'x' };
    }
    let mut parts = Vec::new();
    add_parts(&effect.exit(id).unwrap().condition, Vec::new(), &mut parts);
    let (expression, part) = &parts[rng.below(parts.len())];
    match expression.kind {
        Kind::Compare | Kind::And | Kind::Or => {
            let operators = ["==", "!=", "<", "<=", ">", ">=", "&&", "||", "?"];
            let operator = operators[rng.below(operators.len())];
            let result = effect.set_exit_operator(id, part, operator);
            assert_eq!(result.is_ok(), expression.operators.contains(&operator));
            if result.is_ok() {
                'o'
            } else {
                'x'
            }
        }
        // One of a condition that is a single node
        Kind::Constant if !expression.is_editable => {
            effect.set_exit_constant(id, part, 1).unwrap_err();
            'x'
        }
        Kind::Constant => {
            effect.set_exit_constant(id, part, int(rng)).unwrap();
            'c'
        }
        Kind::ArgumentA | Kind::ArgumentB => {
            let (index, unknown) = (int(rng), int(rng));
            effect.set_exit_argument(id, part, index, unknown).unwrap();
            'a'
        }
        _ => '-',
    }
}

/// Every part of a condition, each before its operands, with the way to it.
pub fn add_parts(expression: &FxExpression, part: Vec<usize>, parts: &mut Vec<(FxExpression, Vec<usize>)>) {
    parts.push((expression.clone(), part.clone()));
    for (i, operand) in expression.operands.iter().enumerate() {
        add_parts(operand, [&part[..], &[i]].concat(), parts);
    }
}
