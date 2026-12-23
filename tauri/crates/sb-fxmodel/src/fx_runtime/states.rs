use super::{FxEffectInstance, FxHost, FxRuntimeContext};
use sb_fx::fxr3::{FxrOperand, FxrState};

/// How an effect moves from state to state, and when it ends.
#[derive(Debug, Clone)]
pub enum FxStateLogic {
    /// An FXR's states. The first condition that holds counts, also if it leads to the same state, whose time then
    /// starts again.
    Fxr(Vec<FxrState>),
    /// The states of the older formats. An exit to the same state does nothing.
    Exits(Vec<FxStateExits>),
    /// Ends when every child of the root has expired or is a proxy whose effect has finished.
    UntilChildrenEnd,
}

/// A state of an older format.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FxStateExits {
    /// Whether it ends the effect at once.
    pub ends: bool,
    /// The first one whose condition holds is taken.
    pub exits: Vec<FxStateExit>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FxStateExit {
    /// Negative to end the effect.
    pub target_state: i32,
    pub condition: FxCondition,
}

/// A condition of an older format, or a number in one. What isn't 0 holds, and what holds is 1.
///
/// For what a preview can't have, use a constant: 0 for arguments, unknown operands and a missing condition, and 1 for
/// `ParentExists`, as the effect of a character has a parent.
#[derive(Debug, Clone, PartialEq)]
pub enum FxCondition {
    Constant(f64),
    External(i32),
    /// The seconds in the state.
    StateTime,
    /// The seconds since the effect started.
    EffectTime,
    /// Whether any child of the root is left. Before they are made, they count as there.
    ChildExists,
    /// Whether all children of the root have ended.
    EmittersStopped,
    DistanceFromCamera,
    Not(Box<FxCondition>),
    And(Box<[FxCondition; 2]>),
    Or(Box<[FxCondition; 2]>),
    Compare(FxComparison, Box<[FxCondition; 2]>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FxComparison {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

impl FxComparison {
    /// From `==`, `!=`, `<`, `<=`, `>` or `>=`.
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        Some(match symbol {
            "==" => Self::Equal,
            "!=" => Self::NotEqual,
            "<" => Self::Less,
            "<=" => Self::LessOrEqual,
            ">" => Self::Greater,
            ">=" => Self::GreaterOrEqual,
            _ => return None,
        })
    }

    fn holds<T: PartialOrd>(self, left: T, right: T) -> bool {
        match self {
            Self::Equal => left == right,
            Self::NotEqual => left != right,
            Self::Less => left < right,
            Self::LessOrEqual => left <= right,
            Self::Greater => left > right,
            Self::GreaterOrEqual => left >= right,
        }
    }
}

impl FxStateLogic {
    /// The state to go to, or a negative number to end the effect.
    pub(super) fn next_state(
        &self,
        effect: &FxEffectInstance,
        context: &FxRuntimeContext,
        host: &dyn FxHost,
    ) -> Option<i32> {
        match self {
            Self::Fxr(states) => next_fxr_state(states, effect, host),
            Self::Exits(states) => {
                let state = states.get(usize::try_from(effect.state()).ok()?)?;
                if state.ends {
                    return Some(-1);
                }
                let mut exits = state.exits.iter();
                let exit = exits.find(|exit| exit.condition.evaluate(effect, context, host) != 0.0)?;
                Some(exit.target_state).filter(|&target| target != effect.state())
            }
            Self::UntilChildrenEnd => {
                let root = effect.root();
                let mut children = root.children();
                let has_ended = root.has_made_children()
                    && children.all(|child| child.is_expired() || child.proxy().is_some_and(|p| p.is_finished()));
                has_ended.then_some(-1)
            }
        }
    }
}

fn next_fxr_state(states: &[FxrState], effect: &FxEffectInstance, host: &dyn FxHost) -> Option<i32> {
    let state = states.get(usize::try_from(effect.state()).ok()?)?;
    let operand = |operand: &FxrOperand| match operand.r#type {
        -4 => operand.float_value(),
        -3 => host.external(operand.int_value()),
        -1 => effect.state_time(),
        // -2 depends on movement in some way
        _ => 0.0,
    };
    let mut conditions = state.conditions.iter();
    let condition = conditions.find(|condition| {
        let (left, right) = (operand(&condition.left), operand(&condition.right));
        match condition.operator {
            0 => left == right,
            1 => left != right,
            2 => left < right,
            3 => left <= right,
            _ => false,
        }
    })?;
    Some(condition.target_state)
}

impl FxCondition {
    fn evaluate(&self, effect: &FxEffectInstance, context: &FxRuntimeContext, host: &dyn FxHost) -> f64 {
        let value = |condition: &Self| condition.evaluate(effect, context, host);
        let holds = |condition: &Self| value(condition) != 0.0;
        let root = effect.root();
        let is_true = match self {
            Self::Constant(value) => return *value,
            Self::External(id) => return host.external(*id).into(),
            Self::StateTime => return effect.state_time().into(),
            Self::EffectTime => return effect.time().into(),
            Self::DistanceFromCamera => {
                return context.camera_position.distance(effect.world().translation()).into();
            }
            // The conditions are tested before the first update makes the children. The games make them first.
            Self::ChildExists => !root.has_made_children() || root.children().any(|child| !child.is_dead()),
            Self::EmittersStopped => root.has_made_children() && root.children().all(|child| child.is_dead()),
            Self::Not(operand) => value(operand) == 0.0,
            Self::And(operands) => operands.iter().all(holds),
            Self::Or(operands) => operands.iter().any(holds),
            Self::Compare(comparison, operands) => comparison.holds(value(&operands[0]), value(&operands[1])),
        };
        is_true.into()
    }
}
