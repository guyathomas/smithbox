use sb_contract::{AppError, Changes, DocId, Project, Result};
use sb_edit::Edit;
use sb_fx::fxr3::{FxrCurve, FxrKeyframe, FxrModifier, FxrPropertyFunction, FxrStateCondition, FxrValueType};
use sb_fxmodel::fx_model::{modifiers, FxContent, FxEffect, FxrEffect, ItemId, ValuePath};
use sb_io::Error;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;
use ts_rs::TS;

use super::step::{history, FxChange, FxStep};
use crate::core::open_effect;

/// A new value for one of an action's, in the units that it is shown in.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(tag = "kind", content = "value")]
#[ts(rename = "NewFxValue")]
pub enum NewValue {
    /// For plain numbers, a choice or a colour.
    Numbers(Vec<f64>),
    Curve(CurveData),
    /// Makes a curve one value that never changes. Its modifiers stay.
    Constant(Vec<f32>),
    List(Vec<i32>),
}

/// How a curve goes from one key to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum CurveFunction {
    Zero,
    One,
    Constant,
    Stepped,
    Linear,
    Bezier,
    Hermite,
    ComponentHermite,
}

/// A key of a curve, with a number for each component.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CurveKey {
    pub position: f32,
    pub value: Vec<f32>,
    /// The first control point of Bezier, the incoming tangent of Hermite.
    #[serde(default)]
    pub before: Option<Vec<f32>>,
    /// The second control point of Bezier, the outgoing tangent of Hermite.
    #[serde(default)]
    pub after: Option<Vec<f32>>,
}

/// A curve as the interface has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CurveData {
    pub function: CurveFunction,
    /// 1 to 4.
    pub components: u8,
    pub repeats: bool,
    /// The value of Zero, One and Constant.
    #[serde(default)]
    pub constant: Option<Vec<f32>>,
    #[serde(default)]
    pub keys: Vec<CurveKey>,
    /// Instead of `keys` for ComponentHermite: a list for each component, whose keys have one number.
    #[serde(default)]
    pub component_keys: Option<Vec<Vec<CurveKey>>>,
}

impl CurveFunction {
    /// `None` for a function that no game has.
    pub fn of(function: FxrPropertyFunction) -> Option<Self> {
        Some(match function {
            FxrPropertyFunction::Zero => Self::Zero,
            FxrPropertyFunction::One => Self::One,
            FxrPropertyFunction::Constant => Self::Constant,
            FxrPropertyFunction::Stepped => Self::Stepped,
            FxrPropertyFunction::Linear => Self::Linear,
            FxrPropertyFunction::Bezier => Self::Bezier,
            FxrPropertyFunction::Hermite => Self::Hermite,
            FxrPropertyFunction::ComponentHermite => Self::ComponentHermite,
            FxrPropertyFunction::Unknown(_) => return None,
        })
    }

    /// As the file has it.
    pub fn stored(self) -> FxrPropertyFunction {
        match self {
            Self::Zero => FxrPropertyFunction::Zero,
            Self::One => FxrPropertyFunction::One,
            Self::Constant => FxrPropertyFunction::Constant,
            Self::Stepped => FxrPropertyFunction::Stepped,
            Self::Linear => FxrPropertyFunction::Linear,
            Self::Bezier => FxrPropertyFunction::Bezier,
            Self::Hermite => FxrPropertyFunction::Hermite,
            Self::ComponentHermite => FxrPropertyFunction::ComponentHermite,
        }
    }
}

impl From<&FxrKeyframe> for CurveKey {
    fn from(key: &FxrKeyframe) -> Self {
        Self { position: key.position, value: key.value.clone(), before: key.r#in.clone(), after: key.out.clone() }
    }
}

impl From<&CurveKey> for FxrKeyframe {
    fn from(key: &CurveKey) -> Self {
        Self { position: key.position, value: key.value.clone(), r#in: key.before.clone(), out: key.after.clone() }
    }
}

impl CurveData {
    /// `None` for a function that no game has.
    pub fn new(curve: &FxrCurve) -> Option<Self> {
        let keys = |keys: &Vec<FxrKeyframe>| keys.iter().map(CurveKey::from).collect::<Vec<_>>();
        Some(Self {
            function: CurveFunction::of(curve.function)?,
            components: curve.value_type.components() as u8,
            repeats: curve.r#loop,
            constant: curve.constant.clone(),
            keys: keys(&curve.keyframes),
            component_keys: curve.component_keyframes.as_ref().map(|lists| lists.iter().map(keys).collect()),
        })
    }

    /// The curve with what the interface doesn't have taken from the one that it replaces. Every key has a number for
    /// each component, as the file would be damaged otherwise.
    fn onto(&self, old: &FxrCurve) -> Result<FxrCurve> {
        let components = usize::from(self.components);
        let value_type = match components {
            1 => FxrValueType::Scalar,
            2 => FxrValueType::Vector2,
            3 => FxrValueType::Vector3,
            4 => FxrValueType::Vector4,
            _ => return Err(AppError::invalid("A curve has 1 to 4 components")),
        };
        let fits = |key: &CurveKey, count: usize| {
            let lists = [Some(&key.value), key.before.as_ref(), key.after.as_ref()];
            lists.into_iter().flatten().all(|list| list.len() == count)
        };
        let is_whole = self.constant.as_ref().is_none_or(|constant| constant.len() == components)
            && self.keys.iter().all(|key| fits(key, components))
            && self
                .component_keys
                .as_ref()
                .is_none_or(|lists| lists.len() == components && lists.iter().flatten().all(|key| fits(key, 1)));
        if !is_whole {
            return Err(AppError::invalid("A key of the curve doesn't have a number for each component"));
        }
        Ok(FxrCurve {
            function: self.function.stored(),
            value_type,
            r#loop: self.repeats,
            constant: self.constant.clone(),
            keyframes: self.keys.iter().map(FxrKeyframe::from).collect(),
            component_keyframes: (self.component_keys.as_ref())
                .map(|lists| lists.iter().map(|keys| keys.iter().map(FxrKeyframe::from).collect()).collect()),
            ..old.clone()
        })
    }
}

/// A number of the file as it is written, such as 0.1, instead of the `f64` with the same bits.
pub(crate) fn plain(number: f64) -> f64 {
    let short = number as f32;
    if f64::from(short) == number {
        short.to_string().parse().unwrap_or(number)
    } else {
        number
    }
}

/// The curve of a value, with its display factors.
fn curve_of(effect: &FxEffect, action: ItemId, path: ValuePath) -> Result<(FxrCurve, [f32; 4])> {
    match effect.value(action, path).map(|value| value.content) {
        Some(FxContent::Curve(content)) => Ok((content.curve, content.display_factors)),
        _ => Err(AppError::invalid("This value is no curve")),
    }
}

impl NewValue {
    pub fn set(&self, effect: &mut FxEffect, action: ItemId, path: ValuePath) -> Result<()> {
        match self {
            Self::Numbers(numbers) => {
                let mut numbers = numbers.clone();
                if let Some(FxContent::Numbers(old)) = effect.value(action, path).map(|value| value.content) {
                    // One that is as it was shown stays as it is stored
                    let shown = numbers.iter_mut().zip(old).filter(|(new, old)| **new == plain(*old));
                    shown.for_each(|(new, old)| *new = old);
                }
                effect.set_numbers(action, path, &numbers)?;
            }
            Self::List(list) => effect.set_list(action, path, list)?,
            Self::Curve(curve) => {
                let curve = curve.onto(&curve_of(effect, action, path)?.0)?;
                effect.set_curve(action, path, &curve)?;
            }
            Self::Constant(constant) => {
                let (mut curve, _) = curve_of(effect, action, path)?;
                if constant.len() != curve.value_type.components() {
                    return Err(AppError::invalid("The value has another number of components"));
                }
                curve.function = FxrPropertyFunction::Constant;
                curve.constant = Some(constant.clone());
                effect.set_curve(action, path, &curve)?;
            }
        }
        Ok(())
    }
}

/// A change of what varies a curve. `index` is the modifier's place in the curve's list.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ModifierEdit {
    /// Adds one that has no effect yet. A game has only some of the types.
    Add {
        modifier_type: i32,
    },
    Remove {
        index: usize,
    },
    /// One of the ranges of a random modifier, with a number for each component.
    Range {
        index: usize,
        range: usize,
        values: Vec<f32>,
    },
    Seed {
        index: usize,
        component: usize,
        seed: u32,
    },
    /// Which of the game's values the factor is taken from.
    ExternalValue {
        index: usize,
        id: i32,
    },
    /// The factor for each number that the game gives.
    Factor {
        index: usize,
        curve: CurveData,
    },
}

fn only_newer() -> Error {
    Error::invalid_operation("Only the effects from Dark Souls III on have this")
}

/// Below 2^31, as fxr-main has them.
fn random_seed() -> u32 {
    RandomState::new().hash_one(0) as u32 >> 1
}

impl ModifierEdit {
    pub fn run(&self, effect: &mut FxEffect, action: ItemId, path: ValuePath) -> Result<()> {
        let (_, factors) = curve_of(effect, action, path)?;
        let FxEffect::Fxr(effect) = effect else { return Err(only_newer().into()) };
        let game = effect.game();
        let edit = |effect: &mut FxrEffect, index, change: &dyn Fn(&mut FxrModifier) -> sb_io::Result<()>| {
            effect.edit_modifier(action, path, index, change).map(drop)
        };
        match self {
            Self::Add { modifier_type } => {
                _ = effect.edit_property(action, path, |property| {
                    let new = modifiers::create_modifier(game, *modifier_type, property.value_type, random_seed)?;
                    property.modifiers.push(Arc::new(new));
                    Ok(())
                })?;
            }
            Self::Remove { index } => {
                _ = effect.edit_property(action, path, |property| {
                    if *index >= property.modifiers.len() {
                        return Err(Error::invalid_operation("The curve doesn't have this modifier"));
                    }
                    property.modifiers.remove(*index);
                    Ok(())
                })?;
            }
            Self::Range { index, range, values } => {
                edit(effect, *index, &|modifier| modifiers::set_range(modifier, *range, values, &factors))?;
            }
            Self::Seed { index, component, seed } => {
                edit(effect, *index, &|modifier| modifiers::set_seed(modifier, *component, *seed))?;
            }
            Self::ExternalValue { index, id } => edit(effect, *index, &|modifier| {
                if modifiers::is_random(modifier.modifier_type()) {
                    return Err(Error::invalid_operation("This modifier isn't one of an external value"));
                }
                modifiers::set_external_id(modifier, *id);
                Ok(())
            })?,
            Self::Factor { index, curve } => edit(effect, *index, &|modifier| {
                let none = || Error::invalid_operation("This modifier has no factor");
                let factor = modifier.properties.first_mut().ok_or_else(none)?;
                let old = FxrCurve::decode(factor)?;
                let mut curve = curve.onto(&old).map_err(|error| Error::invalid_operation(error.message))?;
                // The numbers of the type are in the property only if they were there before
                let has_type = factor.type_enum_b != 0;
                curve.encode_into(factor, true)?;
                factor.type_enum_b = if has_type { factor.pack_type_enum_b() } else { 0 };
                Ok(())
            })?,
        }
        Ok(())
    }
}

/// A change of an exit of a state. `part` leads to a part of its condition: the indices of the operands to go through,
/// none for the whole.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ExitEdit {
    /// The state that it leads to. -1 ends the effect, which only the newer games can have here.
    Target {
        state: i32,
    },
    Operator {
        part: Vec<usize>,
        operator: String,
    },
    Constant {
        part: Vec<usize>,
        value: f64,
    },
    /// Of the older games: an argument, and the unknown number that is stored with it.
    Argument {
        part: Vec<usize>,
        index: i32,
        unknown: i32,
    },
    /// Of the newer games: what a side is. -4 is a number, -3 a value of the game, -2 unknown, -1 the time in the state.
    Operand {
        part: Vec<usize>,
        operand_type: i16,
    },
    /// Of the newer games: which of the game's values a side is.
    ExternalValue {
        part: Vec<usize>,
        id: i32,
    },
}

const NUMBER: i16 = -4;
const EXTERNAL: i16 = -3;

/// In the order of their numbers in the file.
const OPERATORS: [&str; 4] = ["==", "!=", "<", "<="];

impl ExitEdit {
    pub fn run(&self, effect: &mut FxEffect, exit: ItemId) -> Result<()> {
        let states = effect.states().len();
        if let FxEffect::Fxr(effect) = effect {
            _ = effect.edit_exit(exit, |condition| self.change(condition, states))?;
            return Ok(());
        }
        match self {
            Self::Target { state } => {
                let state = usize::try_from(*state).map_err(|_| AppError::invalid("There is no such state"))?;
                effect.set_exit_target(exit, state)?;
            }
            Self::Operator { part, operator } => effect.set_exit_operator(exit, part, operator)?,
            Self::Constant { part, value } => effect.set_exit_constant(exit, part, *value as i32)?,
            Self::Argument { part, index, unknown } => effect.set_exit_argument(exit, part, *index, *unknown)?,
            Self::Operand { .. } | Self::ExternalValue { .. } => return Err(only_newer().into()),
        }
        Ok(())
    }

    fn change(&self, condition: &mut FxrStateCondition, states: usize) -> sb_io::Result<()> {
        let no_part = || Error::invalid_operation("The condition doesn't have this part");
        let (part, is_kind): (&[usize], fn(i16) -> bool) = match self {
            Self::Target { state } => {
                if *state < -1 || *state >= states as i32 {
                    return Err(Error::invalid_operation("There is no such state"));
                }
                condition.target_state = *state;
                return Ok(());
            }
            Self::Operator { part, operator } => {
                let known = OPERATORS.iter().position(|known| known == operator);
                condition.operator = known.filter(|_| part.is_empty()).ok_or_else(no_part)? as u8;
                return Ok(());
            }
            Self::Argument { .. } => return Err(Error::invalid_operation("Only the older games have arguments")),
            Self::Constant { part, .. } => (part, |kind| kind == NUMBER),
            Self::ExternalValue { part, .. } => (part, |kind| kind == EXTERNAL),
            Self::Operand { part, .. } => (part, |_| true),
        };
        let operand = match part {
            [0] => &mut condition.left,
            [1] => &mut condition.right,
            _ => return Err(no_part()),
        };
        if !is_kind(operand.r#type) {
            return Err(no_part());
        }
        match self {
            Self::Constant { value, .. } => {
                operand.has_value = true;
                operand.set_float_value(*value as f32);
            }
            Self::ExternalValue { id, .. } => {
                operand.has_value = true;
                operand.set_int_value(*id);
            }
            Self::Operand { operand_type, .. } if *operand_type != operand.r#type => {
                // A number and an external value start at 0; the others have no value
                operand.r#type = *operand_type;
                operand.has_value = matches!(*operand_type, NUMBER | EXTERNAL);
                operand.raw_value = 0;
            }
            _ => {}
        }
        Ok(())
    }
}

/// Which action or exit is edited, and for whom.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Target {
    pub view: u32,
    pub doc: DocId,
    pub item: ItemId,
    /// Only shown while it is dragged or typed: no step.
    pub live: bool,
}

/// Edits the values of an action or exit. A live edit gives `None` if the user turned them off, and only takes back the
/// one before.
pub(crate) fn edit_values(
    project: &mut Project,
    target: Target,
    name: &str,
    edit: impl FnOnce(&mut FxEffect) -> Result<()> + Send + Sync + 'static,
) -> Result<Option<Changes>> {
    project.take_back()?;
    if target.live && !project.shared.get::<Settings>().fx_editor.FxEditor_Live_Preview {
        return Ok(None);
    }
    open_effect(project, target.doc)?;
    let name = project.shared.get::<Localization>().get(name).to_owned();
    let step = FxStep::new(name, vec![FxChange::values(target.doc, target.item, edit)]);
    match target.live {
        true => project.live(history(target.view), Box::new(step)),
        false => step.run(project, target.view),
    }
    .map(Some)
}
