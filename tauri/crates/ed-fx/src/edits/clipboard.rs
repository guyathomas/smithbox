use sb_contract::{AppError, DocId, Part, Project, Result};
use sb_fx::ffxdlse::{Action, Param, Trigger};
use sb_fx::fxr3::{FxrAction, FxrNode};
use sb_fxmodel::fx_model::{FxEffect, Fxr1Part, ItemId};

use crate::core::{open_effect, FxBank};

/// A copy of a part of an effect.
#[derive(Debug, Clone)]
pub enum Copied {
    /// With the number of states of the effect that it is from.
    Node {
        node: Box<FxrNode>,
        states: usize,
    },
    Action(Box<FxrAction>),
    DlseAction(Box<Action>),
    DlseCall(Box<Param>),
    DlseExit(Box<Trigger>),
    /// An action, a call or an exit.
    Fxr1(Box<Fxr1Part>),
}

/// What was copied, and the name of its effect.
#[derive(Debug, Clone)]
pub struct Copy {
    pub item: Copied,
    pub from: String,
}

/// The copied node and the copied action. Of the older games there is only one thing. All are of the project's game, as
/// those of another can't be used.
#[derive(Debug, Default)]
pub struct FxClipboard {
    main: Option<Copy>,
    action: Option<Copy>,
}

impl Part for FxClipboard {}

impl FxClipboard {
    /// The copied action of the newer games, or else what goes into the tree.
    pub fn get(&self, is_action: bool) -> Option<&Copy> {
        if is_action { &self.action } else { &self.main }.as_ref()
    }
}

/// Copies a node or an action, or a call of the older games. It isn't a step of undo.
pub fn copy(project: &mut Project, doc: DocId, item: ItemId) -> Result<()> {
    let effect = open_effect(project, doc)?;
    let nothing = || AppError::invalid("This part of the effect can't be copied");
    let copied = match &*effect {
        FxEffect::Fxr(effect) => match (effect.node(item), effect.action(item)) {
            (Some(node), _) => Copied::Node { node: Box::new(node.as_new()), states: effect.fxr().states.len() },
            (_, Some(action)) => Copied::Action(Box::new(action.as_new())),
            _ => return Err(nothing()),
        },
        FxEffect::Dlse(effect) => match (effect.action(item), effect.call(item)) {
            (Some(action), _) => Copied::DlseAction(Box::new(action.clone())),
            (_, Some(call)) => Copied::DlseCall(Box::new(call.clone())),
            _ => return Err(nothing()),
        },
        FxEffect::Fxr1(effect) => Copied::Fxr1(Box::new(effect.copy_item(item).ok_or_else(nothing)?)),
    };
    let from = project.parts.get::<FxBank>()?.entry(doc)?.stem().to_owned();
    let is_action = matches!(copied, Copied::Action(_));
    let copy = Some(Copy { item: copied, from });
    if project.parts.get::<FxClipboard>().is_err() {
        project.parts.insert(FxClipboard::default());
    }
    let clipboard = project.parts.get_mut::<FxClipboard>()?;
    *if is_action { &mut clipboard.action } else { &mut clipboard.main } = copy;
    Ok(())
}
