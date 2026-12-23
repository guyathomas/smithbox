//! The modifiers of FXR3 curves: random variation, and factors taken from the game.

use sb_fx::fxr3::{FxrCurve, FxrGame, FxrKeyframe, FxrModifier, FxrProperty, FxrPropertyFunction, FxrValueType};
use sb_io::{Error, Result};

pub const RANDOM_DELTA: i32 = 21;
pub const RANDOM_RANGE: i32 = 24;
pub const EXTERNAL_VALUE1: i32 = 38;
pub const EXTERNAL_VALUE2: i32 = 39;
pub const RANDOM_FRACTION: i32 = 53;

/// The types that a game supports, each with its `type_enum_b` for one component.
fn types(game: FxrGame) -> &'static [(i32, i32)] {
    match game {
        FxrGame::Ds3 => &[(RANDOM_DELTA, 0), (RANDOM_FRACTION, 8), (EXTERNAL_VALUE1, 4)],
        FxrGame::Sdt => &[(RANDOM_DELTA, 0), (RANDOM_RANGE, 4), (RANDOM_FRACTION, 12), (EXTERNAL_VALUE1, 8)],
        FxrGame::Er | FxrGame::Ac6 | FxrGame::Nr => {
            &[(RANDOM_DELTA, 0), (RANDOM_RANGE, 4), (RANDOM_FRACTION, 16), (EXTERNAL_VALUE1, 8), (EXTERNAL_VALUE2, 12)]
        }
    }
}

pub fn modifier_types(game: FxrGame) -> impl Iterator<Item = i32> {
    types(game).iter().map(|&(r#type, _)| r#type)
}

/// The name in fxr-main, or the number of an unknown type.
pub fn modifier_name(r#type: i32) -> String {
    match r#type {
        RANDOM_DELTA => "RandomDelta".into(),
        RANDOM_RANGE => "RandomRange".into(),
        RANDOM_FRACTION => "RandomFraction".into(),
        EXTERNAL_VALUE1 => "ExternalValue1".into(),
        EXTERNAL_VALUE2 => "ExternalValue2".into(),
        _ => r#type.to_string(),
    }
}

pub fn is_random(r#type: i32) -> bool {
    matches!(r#type, RANDOM_DELTA | RANDOM_RANGE | RANDOM_FRACTION)
}

/// How many ranges a modifier has, after its seeds.
fn range_count(r#type: i32) -> usize {
    match r#type {
        RANDOM_RANGE => 2,
        RANDOM_DELTA | RANDOM_FRACTION => 1,
        _ => 0,
    }
}

/// A modifier that has no effect yet, as fxr-main writes them: a random one with ranges of 0, or external value 0 with a
/// factor of 1. The seeds are asked for one by one, and should be below 2^31.
pub fn create_modifier(
    game: FxrGame,
    r#type: i32,
    value_type: FxrValueType,
    mut seed: impl FnMut() -> u32,
) -> Result<FxrModifier> {
    let &(_, type_enum_b) = types(game).iter().find(|&&(t, _)| t == r#type).ok_or_else(|| {
        Error::invalid_operation(format!("{} has no modifier {}", game.name(), modifier_name(r#type)))
    })?;
    let components = value_type.components();
    let mut modifier = FxrModifier {
        type_enum_a: ((r#type as u16 >> 4) | 0b1100) << 12 | (r#type as u16 & 0xF) << 4 | value_type as u16,
        type_enum_b: type_enum_b | value_type as i32,
        ..FxrModifier::default()
    };
    if is_random(r#type) {
        modifier.fields.extend((0..components).map(|_| seed()));
        modifier.fields.resize(components * (1 + range_count(r#type)), 0);
    } else {
        modifier.fields.push(0);
        modifier.properties.push(factor_of_one(game, value_type)?);
    }
    Ok(modifier)
}

fn factor_of_one(game: FxrGame, value_type: FxrValueType) -> Result<FxrProperty> {
    let key = |position| FxrKeyframe { position, value: vec![1.0; value_type.components()], ..FxrKeyframe::default() };
    let mut factor = FxrCurve {
        function: FxrPropertyFunction::Linear,
        value_type,
        keyframes: vec![key(0.0), key(1.0)],
        ..FxrCurve::default()
    };
    let mut property = FxrProperty::default();
    factor.encode_into(&mut property, true)?;
    if packs_type(game, 0) {
        property.type_enum_b = property.pack_type_enum_b();
    }
    Ok(property)
}

/// Whether a property that is written again stores its type in `type_enum_b`. AC6 has files that do and files that don't.
pub(super) fn packs_type(game: FxrGame, type_enum_b: i32) -> bool {
    matches!(game, FxrGame::Ds3 | FxrGame::Sdt | FxrGame::Er) || game == FxrGame::Ac6 && type_enum_b != 0
}

/// The ranges of a random modifier as shown, with a value for each component: the maximum of RandomDelta and
/// RandomFraction, the minimum and maximum of RandomRange. The factors are the curve's
/// [`display_factors`](super::FxCurveContent::display_factors), which RandomFraction doesn't need.
pub fn ranges(modifier: &FxrModifier, factors: &[f32]) -> Vec<Vec<f32>> {
    let components = modifier.value_type().components();
    let range = |range: usize| {
        let value = |i: usize| {
            let stored = modifier.fields.get(components * (1 + range) + i).map_or(0.0, |&word| f32::from_bits(word));
            if is_scaled(modifier) {
                stored * factor(factors, i)
            } else {
                stored
            }
        };
        (0..components).map(value).collect()
    };
    (0..range_count(modifier.modifier_type())).map(range).collect()
}

/// Sets one of the [`ranges`]. Values beyond the modifier's components are left out.
pub fn set_range(modifier: &mut FxrModifier, range: usize, shown: &[f32], factors: &[f32]) -> Result<()> {
    if range >= range_count(modifier.modifier_type()) {
        return Err(Error::invalid_operation("The modifier doesn't have this range"));
    }
    let components = modifier.value_type().components();
    for (i, &value) in shown.iter().take(components).enumerate() {
        let factor = factor(factors, i);
        let stored = if is_scaled(modifier) && factor != 0.0 { value / factor } else { value };
        set_word(modifier, components * (1 + range) + i, stored.to_bits());
    }
    Ok(())
}

fn is_scaled(modifier: &FxrModifier) -> bool {
    modifier.modifier_type() != RANDOM_FRACTION
}

fn factor(factors: &[f32], component: usize) -> f32 {
    factors.get(component).copied().unwrap_or(1.0)
}

/// The seed of each component of a random modifier.
pub fn seeds(modifier: &FxrModifier) -> Vec<u32> {
    (0..modifier.value_type().components()).map(|i| modifier.fields.get(i).copied().unwrap_or(0)).collect()
}

/// Fails if the modifier doesn't have the component.
pub fn set_seed(modifier: &mut FxrModifier, component: usize, seed: u32) -> Result<()> {
    if component >= modifier.value_type().components() {
        return Err(Error::invalid_operation("The modifier doesn't have this component"));
    }
    set_word(modifier, component, seed);
    Ok(())
}

/// The number of the game's value that an external modifier takes its factor from.
pub fn external_id(modifier: &FxrModifier) -> i32 {
    modifier.fields.first().map_or(0, |&word| word as i32)
}

pub fn set_external_id(modifier: &mut FxrModifier, id: i32) {
    set_word(modifier, 0, id as u32);
}

fn set_word(modifier: &mut FxrModifier, index: usize, word: u32) {
    if modifier.fields.len() <= index {
        modifier.fields.resize(index + 1, 0);
    }
    modifier.fields[index] = word;
}
