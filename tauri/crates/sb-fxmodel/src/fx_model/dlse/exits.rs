//! The conditions of the exits, whose shape can't be changed, only what is in their parts.

use super::{no_such_item, DlseEffect};
use crate::fx_model::{FxExpression, FxExpressionKind as Kind, FxItemKind, ItemId};
use sb_fx::ffxdlse::{BinaryOperator, Evaluatable, EvaluatableBody};
use sb_io::{Error, Result};

impl DlseEffect {
    pub(super) fn change_target(&mut self, exit: ItemId, state: usize) -> Result<()> {
        let place = self.place_of(exit, FxItemKind::Exit).ok_or_else(no_such_item)?;
        let (effect, _) = self.state_index(place.parent.ok_or_else(no_such_item)?)?;
        let count = self.ids.get(effect).map_or(0, |ids| ids.states.len());
        let target = i32::try_from(state).ok().filter(|_| state < count);
        let target = target.ok_or_else(|| Error::invalid_operation(format!("There is no state {state}")))?;
        self.find_exit_mut(exit).ok_or_else(no_such_item)?.state_index = target;
        Ok(())
    }
}

const COMPARISONS: [&str; 6] = ["==", "!=", "<", "<=", ">", ">="];
const LOGIC: [&str; 2] = ["&&", "||"];

fn symbol(operator: BinaryOperator) -> &'static str {
    match operator {
        BinaryOperator::And => "&&",
        BinaryOperator::Or => "||",
        BinaryOperator::GE => ">=",
        BinaryOperator::GT => ">",
        BinaryOperator::LE => "<=",
        BinaryOperator::LT => "<",
        BinaryOperator::EQ => "==",
        BinaryOperator::NE => "!=",
    }
}

/// The operators that one can be changed to.
fn alternatives(operator: BinaryOperator) -> &'static [&'static str] {
    match operator {
        BinaryOperator::And | BinaryOperator::Or => &LOGIC,
        _ => &COMPARISONS,
    }
}

fn operator(wanted: &str) -> Option<BinaryOperator> {
    use BinaryOperator::{And, Or, EQ, GE, GT, LE, LT, NE};
    [And, Or, GE, GT, LE, LT, EQ, NE].into_iter().find(|&operator| symbol(operator) == wanted)
}

pub(super) fn describe(condition: &Evaluatable) -> FxExpression {
    let expression = |kind| FxExpression {
        kind,
        operator: None,
        value: None,
        index: 0,
        operands: Vec::new(),
        operators: &[],
        is_editable: false,
    };
    let argument = |kind, unknown: i32, index| FxExpression {
        value: Some(unknown.into()),
        index,
        is_editable: true,
        ..expression(kind)
    };
    match &condition.body {
        EvaluatableBody::Constant { value } => {
            FxExpression { value: Some((*value).into()), is_editable: true, ..expression(Kind::Constant) }
        }
        EvaluatableBody::Evaluatable2 { unk00, arg_index } => argument(Kind::ArgumentA, *unk00, *arg_index),
        EvaluatableBody::Evaluatable3 { unk00, arg_index } => argument(Kind::ArgumentB, *unk00, *arg_index),
        EvaluatableBody::Binary { operator, left, right } => FxExpression {
            operator: Some(symbol(*operator)),
            operands: vec![describe(left), describe(right)],
            operators: alternatives(*operator),
            is_editable: true,
            ..expression(match operator {
                BinaryOperator::And => Kind::And,
                BinaryOperator::Or => Kind::Or,
                _ => Kind::Compare,
            })
        },
        EvaluatableBody::Not { operand } => FxExpression { operands: vec![describe(operand)], ..expression(Kind::Not) },
        EvaluatableBody::CurrentTick => expression(Kind::CurrentTick),
        EvaluatableBody::TotalTick => expression(Kind::TotalTick),
        EvaluatableBody::ChildExists => expression(Kind::ChildExists),
        EvaluatableBody::ParentExists => expression(Kind::ParentExists),
        EvaluatableBody::DistanceFromCamera => expression(Kind::DistanceFromCamera),
        EvaluatableBody::EmittersStopped => expression(Kind::EmittersStopped),
    }
}

/// The part of a condition that the operand indices lead to.
fn part_mut<'a>(condition: &'a mut Evaluatable, part: &[usize]) -> Result<&'a mut EvaluatableBody> {
    let found = part.iter().try_fold(condition, |condition, index| match (&mut condition.body, index) {
        (EvaluatableBody::Binary { left, .. }, 0) => Some(&mut **left),
        (EvaluatableBody::Binary { right, .. }, 1) => Some(&mut **right),
        (EvaluatableBody::Not { operand }, 0) => Some(&mut **operand),
        _ => None,
    });
    found.map(|found| &mut found.body).ok_or_else(other_part)
}

fn other_part() -> Error {
    Error::invalid_operation("The condition doesn't have this part, or it is of another kind")
}

pub(super) fn set_operator(condition: &mut Evaluatable, part: &[usize], wanted: &str) -> Result<()> {
    let EvaluatableBody::Binary { operator: old, .. } = part_mut(condition, part)? else { return Err(other_part()) };
    let new = operator(wanted).filter(|_| alternatives(*old).contains(&wanted));
    *old = new.ok_or_else(|| Error::invalid_operation(format!("The operator can't be changed to {wanted}")))?;
    Ok(())
}

pub(super) fn set_constant(condition: &mut Evaluatable, part: &[usize], new: i32) -> Result<()> {
    let EvaluatableBody::Constant { value } = part_mut(condition, part)? else { return Err(other_part()) };
    *value = new;
    Ok(())
}

pub(super) fn set_argument(condition: &mut Evaluatable, part: &[usize], index: i32, unknown: i32) -> Result<()> {
    let (EvaluatableBody::Evaluatable2 { unk00, arg_index } | EvaluatableBody::Evaluatable3 { unk00, arg_index }) =
        part_mut(condition, part)?
    else {
        return Err(other_part());
    };
    (*unk00, *arg_index) = (unknown, index);
    Ok(())
}
