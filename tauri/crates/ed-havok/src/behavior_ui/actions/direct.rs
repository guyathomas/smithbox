//! What a menu does at once, without a dialog. All of it can be undone.

use sb_contract::{Registry, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::super::uses::UseOf;
use super::super::Shown;
use super::{act, Made};
use crate::behavior_ops::BehaviorEdit;
use crate::doc_model::gone;

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/actions", |project, args: OfBehaviorAction| {
        let shown = Shown::need(project, args.view)?;
        let (object, behavior) = (shown.get(args.object)?, shown.behavior());
        let bindings = behavior.own_bindings(&object);
        let is_list = behavior.class_name(&object) == "hkbModifierList";
        let templates = if is_list { behavior.modifier_templates() } else { Vec::new() };
        Ok(BehaviorActions {
            is_bindable: behavior.is_bindable(&object),
            bindings: bindings
                .map(|binding| BehaviorActionOn { object: shown.id(&binding), label: shown.binding_label(&binding) })
                .collect(),
            modifiers: templates
                .into_iter()
                .map(|template| BehaviorTemplateModifier {
                    object: shown.id(template),
                    class: behavior.class_name(template).to_owned(),
                    name: behavior.text(template, "name").to_owned(),
                })
                .collect(),
        })
    });
    r.task("behavior/do", |cx, args: DoBehavior| {
        act(&cx, args.view, args.action.title(), |shown, edit| args.action.run(shown, edit))
    });
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct OfBehaviorAction {
    view: u32,
    object: u32,
}

/// What the menu of an object has besides what all of its kind have.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorActions {
    /// Whether a variable can drive a field of it.
    pub is_bindable: bool,
    /// Those that can be removed.
    pub bindings: Vec<BehaviorActionOn>,
    /// For a list of modifiers: one of each class, which can be copied into it.
    pub modifiers: Vec<BehaviorTemplateModifier>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct BehaviorActionOn {
    pub object: u32,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct BehaviorTemplateModifier {
    pub object: u32,
    pub class: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
struct DoBehavior {
    view: u32,
    action: BehaviorAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind")]
enum BehaviorAction {
    RemoveBinding {
        object: u32,
        binding: u32,
    },
    /// Takes the selected object out of one that uses it, or an event out of a field, or deletes the transition on it. By the row
    /// of `behavior/uses`.
    Unlink {
        row: u32,
    },
    EnableModifier {
        object: u32,
        enabled: bool,
    },
    DuplicateModifier {
        object: u32,
    },
    DeleteModifier {
        object: u32,
    },
    AddModifier {
        list: u32,
        template: u32,
    },
}

impl BehaviorAction {
    fn title(self) -> &'static str {
        match self {
            Self::RemoveBinding { .. } => "HAVOK_BehaviorActions_Remove_Binding",
            Self::Unlink { .. } => "HAVOK_UsedBy_Unlink",
            Self::EnableModifier { enabled: true, .. } => "HAVOK_Modifiers_Enable",
            Self::EnableModifier { .. } => "HAVOK_Modifiers_Disable",
            Self::DuplicateModifier { .. } => "HAVOK_Modifiers_Duplicate",
            Self::DeleteModifier { .. } => "HAVOK_Modifiers_Delete",
            Self::AddModifier { .. } => "HAVOK_Modifiers_Add",
        }
    }

    fn run(self, shown: &Shown, edit: &mut BehaviorEdit) -> Result<Made> {
        match self {
            Self::RemoveBinding { object, binding } => {
                let (object, binding) = (shown.get(object)?, shown.get(binding)?);
                edit.run(|op| op.remove_bindings(&object, &[binding])).map(|()| Made::Nothing)
            }
            Self::Unlink { row } => {
                match shown.use_at(row).ok_or_else(gone)? {
                    UseOf::Object { parent, child } => edit.run(|op| op.unlink(&parent, &child)),
                    UseOf::Transition(transition) => edit.run(|op| op.delete_transition(&transition)),
                    UseOf::Field { owner, field } => edit.run(|op| op.draft.set_field(&owner, &field, -1)),
                    UseOf::Binding { object, binding } => edit.run(|op| op.remove_bindings(&object, &[binding])),
                }?;
                Ok(Made::Nothing)
            }
            Self::EnableModifier { object, enabled } => {
                let object = shown.get(object)?;
                edit.run(|op| op.draft.set_field(&object, "enable", enabled)).map(|()| Made::Nothing)
            }
            Self::DuplicateModifier { object } => {
                let object = shown.get(object)?;
                edit.run(|op| op.duplicate_modifier(&object)).map(Made::Object)
            }
            Self::DeleteModifier { object } => {
                let object = shown.get(object)?;
                edit.run(|op| op.delete_modifier(&object)).map(|()| Made::Nothing)
            }
            Self::AddModifier { list, template } => {
                let (list, template) = (shown.get(list)?, shown.get(template)?);
                edit.run(|op| op.add_modifier(&list, &template)).map(Made::Object)
            }
        }
    }
}
