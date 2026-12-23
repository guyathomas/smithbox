//! Changes of a curve, as the curve editor makes them.
//!
//! The curves are as shown, which [`FxValue`](super::FxValue) has them in. The tangents of Hermite curves are angles,
//! though, which showing scales with the values: [`to_editable`] takes that back before anything here looks at them, and
//! [`to_display`] does it again for storing the curve.

use super::dotnet;
use sb_fx::fxr3::{FxrCurve, FxrGame, FxrKeyframe, FxrPropertyFunction as Function};
use std::cmp::Ordering;

/// The functions that a game's files have. Zero and One are left to [`normalize`].
pub fn functions(game: FxrGame) -> Vec<Function> {
    let mut functions = vec![Function::Constant, Function::Stepped, Function::Linear, Function::Bezier];
    if game != FxrGame::Nr {
        functions.push(Function::Hermite);
    }
    if matches!(game, FxrGame::Ac6 | FxrGame::Nr) {
        functions.push(Function::ComponentHermite);
    }
    functions
}

/// Whether a curve with this function has keys, rather than one constant value.
pub fn is_keyed(function: Function) -> bool {
    !matches!(function, Function::Zero | Function::One | Function::Constant)
}

/// Whether nothing differs, the bounds included.
pub fn is_same(a: &FxrCurve, b: &FxrCurve) -> bool {
    // As for the other lists, a NaN is the same as another one
    let same = |a: &Option<Vec<f32>>, b: &Option<Vec<f32>>| match (a, b) {
        (Some(a), Some(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a == b || a.is_nan() && b.is_nan()),
        (a, b) => a.is_none() && b.is_none(),
    };
    a.same_shape(b) && same(&a.min, &b.min) && same(&a.max, &b.max)
}

/// The curve with another function. Keys stay, and their tangents start at 0. A constant becomes a key at 0, and keys
/// become the constant they have at 0. For ComponentHermite each component gets its own keys; from it, there is a key
/// wherever any component had one.
pub fn convert(curve: &FxrCurve, to: Function) -> FxrCurve {
    if !is_keyed(to) {
        return FxrCurve {
            function: Function::Constant,
            constant: Some(value(curve, 0.0)),
            ..if is_keyed(curve.function) { with_function(curve, to, false) } else { curve.clone() }
        };
    }
    if to == curve.function {
        return curve.clone();
    }

    let components = curve.components();
    let mut keys = shared_keys(curve);
    let has_tangents = matches!(to, Function::Bezier | Function::Hermite);
    for key in &mut keys {
        key.r#in = has_tangents.then(|| vec![0.0; components]);
        key.out = key.r#in.clone();
    }
    let mut result = with_function(curve, to, curve.r#loop);
    if to != Function::ComponentHermite {
        result.keyframes = keys;
        return result;
    }
    if keys.is_empty() {
        keys.push(FxrKeyframe { value: vec![0.0; components], ..FxrKeyframe::default() });
    }
    result.duration = keys.iter().map(|key| key.position).reduce(largest).unwrap_or(0.0);
    let component = |i: usize| {
        let key = |key: &FxrKeyframe| FxrKeyframe {
            position: key.position,
            value: vec![key.value.get(i).copied().unwrap_or(0.0)],
            r#in: Some(vec![0.0]),
            out: Some(vec![0.0]),
        };
        keys.iter().map(key).collect()
    };
    result.component_keyframes = Some((0..components).map(component).collect());
    result
}

fn with_function(curve: &FxrCurve, function: Function, is_loop: bool) -> FxrCurve {
    FxrCurve {
        function,
        value_type: curve.value_type,
        r#loop: is_loop,
        component_bounds_from_last: curve.component_bounds_from_last,
        ..FxrCurve::default()
    }
}

/// `Enumerable.Max`, which only gives NaN if there is nothing else.
fn largest(a: f32, b: f32) -> f32 {
    if b > a || a.is_nan() {
        b
    } else {
        a
    }
}

/// A curve's keys as one list, with every component.
fn shared_keys(curve: &FxrCurve) -> Vec<FxrKeyframe> {
    let key = |position, value| FxrKeyframe { position, value, ..FxrKeyframe::default() };
    match curve.function {
        Function::Zero | Function::One | Function::Constant => vec![key(0.0, value(curve, 0.0))],
        Function::ComponentHermite => {
            let mut positions: Vec<f32> =
                curve.component_keyframes.iter().flatten().flatten().map(|key| key.position).collect();
            positions.sort_by(|&a, &b| compare(a, b));
            positions.dedup_by(|&mut a, &mut b| compare(a, b).is_eq());
            if positions.is_empty() {
                positions.push(0.0);
            }
            // C# evaluates a loop as one, in which the last key has the value of the start
            let once = FxrCurve { r#loop: false, ..curve.clone() };
            positions.into_iter().map(|position| key(position, once.evaluate(position))).collect()
        }
        _ => curve.keyframes.clone(),
    }
}

/// `float.CompareTo`: NaN comes before any number, and is equal to itself.
fn compare(a: f32, b: f32) -> Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()))
}

/// The value of every component at a position, without modifiers.
pub fn value(curve: &FxrCurve, position: f32) -> Vec<f32> {
    if !is_keyed(curve.function) {
        return curve.constant.clone().unwrap_or_else(|| vec![0.0; curve.components()]);
    }
    if curve.r#loop && curve.sequence_duration() == 0.0 {
        // A loop without a length is NaN in the games, and in C# also what is made from it here
        return FxrCurve { r#loop: false, ..curve.clone() }.evaluate(position);
    }
    curve.evaluate(position)
}

/// A constant said to be Zero or One becomes Constant if it is something else.
pub fn normalize(curve: &mut FxrCurve) {
    let expected = match curve.function {
        Function::Zero => 0.0,
        Function::One => 1.0,
        _ => return,
    };
    if curve.constant.iter().flatten().any(|&v| v != expected) {
        curve.function = Function::Constant;
    }
}

/// The keys that a component is made of: its own for ComponentHermite, or those of all.
pub fn keys(curve: &FxrCurve, component: usize) -> &[FxrKeyframe] {
    if curve.function == Function::ComponentHermite {
        curve.component_keyframes.as_ref().and_then(|lists| lists.get(component)).map_or(&[], Vec::as_slice)
    } else {
        &curve.keyframes
    }
}

/// None if the curve doesn't have the component.
pub fn keys_mut(curve: &mut FxrCurve, component: usize) -> Option<&mut Vec<FxrKeyframe>> {
    if curve.function == Function::ComponentHermite {
        curve.component_keyframes.as_mut()?.get_mut(component)
    } else {
        Some(&mut curve.keyframes)
    }
}

/// Adds a key with the value that the curve has there, and tells its index. None if the curve doesn't have the
/// component.
pub fn add_key(curve: &mut FxrCurve, component: usize, position: f32) -> Option<usize> {
    let mut value = value(curve, position);
    if curve.function == Function::ComponentHermite {
        value = vec![*value.get(component)?];
    }
    let has_tangents = matches!(curve.function, Function::Bezier | Function::Hermite | Function::ComponentHermite);
    let tangent = has_tangents.then(|| vec![0.0; value.len()]);
    let keys = keys_mut(curve, component)?;
    let index = keys.iter().position(|key| key.position > position).unwrap_or(keys.len());
    keys.insert(index, FxrKeyframe { position, value, r#in: tangent.clone(), out: tangent });
    update_duration(curve);
    Some(index)
}

/// False if there is no such key, or if it is the only one, since a curve needs one.
pub fn remove_key(curve: &mut FxrCurve, component: usize, index: usize) -> bool {
    let Some(keys) = keys_mut(curve, component).filter(|keys| keys.len() > 1 && index < keys.len()) else {
        return false;
    };
    keys.remove(index);
    update_duration(curve);
    true
}

/// Puts the keys in order again after one was moved. Those at the same position stay in theirs.
pub fn sort_keys(curve: &mut FxrCurve) {
    let sort = |keys: &mut Vec<FxrKeyframe>| keys.sort_by(|a, b| compare(a.position, b.position));
    if curve.function == Function::ComponentHermite {
        curve.component_keyframes.iter_mut().flatten().for_each(sort);
    } else if is_keyed(curve.function) {
        sort(&mut curve.keyframes);
    }
    update_duration(curve);
}

/// The length that ComponentHermite stores grows with the keys, but never shrinks.
fn update_duration(curve: &mut FxrCurve) {
    if curve.function == Function::ComponentHermite {
        curve.duration = dotnet::max(curve.duration, curve.sequence_duration());
    }
}

/// A curve as shown, with its Hermite tangents as they are stored. The factors are its
/// [`display_factors`](super::FxCurveContent::display_factors).
pub fn to_editable(shown: &FxrCurve, factors: &[f32]) -> FxrCurve {
    scale_tangents(shown, factors, |factor| 1.0 / factor)
}

/// Undoes [`to_editable`].
pub fn to_display(editable: &FxrCurve, factors: &[f32]) -> FxrCurve {
    scale_tangents(editable, factors, |factor| factor)
}

fn scale_tangents(curve: &FxrCurve, factors: &[f32], scale: impl Fn(f32) -> f32) -> FxrCurve {
    let mut curve = curve.clone();
    let is_component = curve.function == Function::ComponentHermite;
    if !is_component && curve.function != Function::Hermite {
        return curve;
    }
    for i in 0..curve.components() {
        let factor = factors.get(i).copied().unwrap_or(1.0);
        if factor == 0.0 || factor == 1.0 {
            continue;
        }
        let index = if is_component { 0 } else { i };
        for key in keys_mut(&mut curve, i).into_iter().flatten() {
            for tangent in [&mut key.r#in, &mut key.out].into_iter().flatten().filter_map(|list| list.get_mut(index)) {
                *tangent *= scale(factor);
            }
        }
    }
    curve
}
