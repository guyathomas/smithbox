//! The edits of what an effect consists of. Each is one step of undo, and says which item to select afterwards.

use sb_contract::{AppError, Changes, DocId, Project, Result};
use sb_edit::Edit;
use sb_fx::fxr3::{FxrAction, FxrNode};
use sb_fxmodel::fx_model::{FxEffect, FxItemKind, FxState, FxrEffect, ItemId, Place};
use sb_project::vfs::Text;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::clipboard::{Copied, FxClipboard};
use super::lookups::{ActionTemplates, FxLookups};
use super::step::{restructure, FxChange, FxStep};
use super::{nodes, templates, text_of};
use crate::core::binders::sibling_name;
use crate::core::{close_unused, new_entry, BinderRef, FxBank, NewEntry, RecordState, ResourceList};

/// An edit of the tree. What it is about is found by its id, and its kind says what happens.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(rename = "FxTreeEdit")]
pub enum TreeEdit {
    /// A copy after the item: a node, config, state or exit, or an action or call of the older games. The copy of a
    /// config is the last one of its node, and no state uses it yet.
    Duplicate {
        #[ts(type = "number")]
        item: ItemId,
    },
    Delete {
        #[ts(type = "number")]
        item: ItemId,
    },
    /// One place up (-1) or down (1) among its siblings. States change places, and the exits lead to them as before.
    Move {
        #[ts(type = "number")]
        item: ItemId,
        step: i8,
    },
    /// Makes a node the last child of another.
    Reparent {
        #[ts(type = "number")]
        node: ItemId,
        #[ts(type = "number")]
        parent: ItemId,
    },
    /// An empty state at the end. The older games can have several lists of them in a file: `near` is one of the list's.
    AddState {
        #[ts(type = "number | null")]
        near: Option<ItemId>,
    },
    /// An exit that ends the effect.
    AddExit {
        #[ts(type = "number")]
        state: ItemId,
    },
    /// Of the older games: an action as most of the project's effects have it. Needs the lookups.
    AddAction {
        #[ts(type = "number")]
        state: ItemId,
        action_type: i32,
    },
    /// Stores a value of an effect of Demon's Souls or Dark Souls II in another way.
    ChangeType {
        #[ts(type = "number")]
        action: ItemId,
        index: usize,
        file_type: i32,
    },
    /// Lets a state use a config.
    UseConfig {
        #[ts(type = "number")]
        config: ItemId,
        state: usize,
    },
    /// Puts the first action of a type that the project's effects have into a slot. Needs the lookups. Without a type the
    /// slot is empty.
    SetSlot {
        #[ts(type = "number")]
        config: ItemId,
        slot: usize,
        action_type: Option<i32>,
    },
    /// The copied node or action goes after one of its kind, or into a state.
    PasteAfter {
        #[ts(type = "number")]
        item: ItemId,
    },
    /// The copied node becomes the last child.
    PasteChild {
        #[ts(type = "number")]
        node: ItemId,
    },
    /// The copied action takes the place of one of the same type, or for the same slot.
    PasteOver {
        #[ts(type = "number")]
        action: ItemId,
    },
    /// A template becomes the last child.
    AddTemplate {
        #[ts(type = "number")]
        node: ItemId,
        name: String,
    },
    /// Puts the nodes of the effect that a Proxy node starts in its place.
    InlineProxy {
        #[ts(type = "number")]
        node: ItemId,
    },
    /// Moves a node to a new effect, which a Proxy node in its place starts.
    Extract {
        #[ts(type = "number")]
        node: ItemId,
        id: i32,
    },
}

/// What became of an edit.
#[derive(Debug, Clone)]
pub struct TreeEdited {
    pub changes: Changes,
    /// What to select. `None` if the item that was selected may be gone.
    pub select: Option<ItemId>,
}

fn gone() -> AppError {
    AppError::not_found("This part of the effect isn't there any more")
}

fn impossible() -> AppError {
    AppError::invalid("This can't be done with this part of the effect")
}

impl TreeEdit {
    /// The key of the step's name.
    fn name(&self, effect: &FxEffect) -> &'static str {
        let is_fxr = matches!(effect, FxEffect::Fxr(_));
        match self {
            Self::Duplicate { item } => match effect.kind_of(*item) {
                Some(FxItemKind::Config) => "FX_EffectTree_Config_Duplicate",
                Some(FxItemKind::State) => "FX_EffectTree_State_Duplicate",
                Some(FxItemKind::Exit) => "FX_Dlse_Exit_Duplicate",
                Some(FxItemKind::Action) => "FX_Dlse_Action_Duplicate",
                _ => "FX_EffectTree_Duplicate",
            },
            Self::Delete { item } => match effect.kind_of(*item) {
                Some(FxItemKind::Config) => "FX_EffectTree_Config_Delete",
                Some(FxItemKind::State) => "FX_EffectTree_State_Delete",
                Some(FxItemKind::Exit) => "FX_Dlse_Exit_Delete",
                Some(FxItemKind::Action) => "FX_Dlse_Action_Delete",
                _ => "FX_EffectTree_Delete",
            },
            Self::Move { step, .. } if *step < 0 => "FX_EffectTree_Move_Up",
            Self::Move { .. } => "FX_EffectTree_Move_Down",
            Self::Reparent { .. } => "FX_Edit_Reparent",
            Self::AddState { .. } => "FX_EffectTree_State_Add",
            Self::AddExit { .. } => "FX_Dlse_Exit_Add",
            Self::AddAction { .. } => "FX_Dlse_Action_Add",
            Self::ChangeType { .. } => "FX_Dlse_Value_Type",
            Self::UseConfig { .. } => "FX_EffectTree_Config_Use_For",
            Self::SetSlot { action_type: None, .. } => "FX_EffectTree_Slot_Clear",
            Self::SetSlot { .. } => "FX_Edit_Set_Slot",
            Self::PasteAfter { .. } if is_fxr => "FX_EffectTree_Paste_After",
            Self::PasteAfter { .. } => "FX_Dlse_Paste_After",
            Self::PasteChild { .. } => "FX_EffectTree_Paste_Child",
            Self::PasteOver { .. } => "FX_EffectTree_Action_Paste",
            Self::AddTemplate { .. } => "FX_EffectTree_Add_Template",
            Self::InlineProxy { .. } => "FX_EffectTree_Inline_Proxy",
            Self::Extract { .. } => "FX_EffectTree_Extract",
        }
    }
}

/// Does an edit in the history of a view.
pub fn edit_tree(project: &mut Project, view: u32, doc: DocId, edit: &TreeEdit) -> Result<TreeEdited> {
    // A value that is still dragged belongs to the tree as it was
    project.take_back()?;
    let effect = crate::core::open_effect(project, doc)?;
    let text = text_of(project);
    let name = text(edit.name(&effect), &[]);
    if let TreeEdit::Extract { node, id } = edit {
        return extract(project, view, doc, (*node, *id), &text, name);
    }

    let source = Source::of(project, edit, &effect, &text)?;
    let mut fitted = None;
    let (select, change) = restructure(project, doc, |effect| {
        if let Source::Node { node, states, from } = source {
            let (select, count) = add_node(effect, edit, *node, states)?;
            let now = effect.states().len().to_string();
            fitted = (count > 0)
                .then(|| text("FX_EffectTree_Paste_Fitted", &[&from, &states.to_string(), &now, &count.to_string()]));
            return Ok(Some(select));
        }
        match effect {
            FxEffect::Fxr(effect) => edit_fxr(effect, edit, source, &text),
            _ => edit_older(effect, edit, source),
        }
    })?;
    let changes = FxStep::new(name, vec![change]).run(project, view)?;
    if let Some(message) = fitted {
        tracing::info!("{message}");
    }
    Ok(TreeEdited { changes, select })
}

/// What an edit takes from elsewhere. It is looked up first, because the effect is changed without the project.
enum Source {
    None,
    /// With the number of states that it had where it was, and what that was.
    Node {
        node: Box<FxrNode>,
        states: usize,
        from: String,
    },
    Nodes(Vec<FxrNode>),
    Item(Copied),
}

impl Source {
    fn of(project: &Project, edit: &TreeEdit, effect: &FxEffect, text: &Text) -> Result<Self> {
        let lookups = FxLookups::of(project);
        let not_scanned = || AppError::not_loaded(text("FX_Edit_Not_Scanned", &[]));
        let templates = || lookups.map(FxLookups::templates).ok_or_else(not_scanned);
        Ok(match edit {
            TreeEdit::PasteAfter { .. } | TreeEdit::PasteChild { .. } | TreeEdit::PasteOver { .. } => {
                let is_action = matches!(edit, TreeEdit::PasteOver { .. });
                let empty = match effect {
                    FxEffect::Fxr(_) if is_action => "FX_EffectTree_Action_Paste_Empty",
                    FxEffect::Fxr(_) => "FX_EffectTree_Paste_Empty",
                    _ => "FX_Dlse_Paste_Empty",
                };
                let clipboard = project.parts.get::<FxClipboard>().ok();
                let copied = clipboard.and_then(|clipboard| clipboard.get(is_action));
                let copied = copied.ok_or_else(|| AppError::refused(text(empty, &[])))?;
                match &copied.item {
                    Copied::Node { node, states } => {
                        Self::Node { node: node.clone(), states: *states, from: copied.from.clone() }
                    }
                    item => Self::Item(item.clone()),
                }
            }
            TreeEdit::AddTemplate { name, .. } => {
                let template = templates::load(project, name)?;
                Self::Node { node: Box::new(template.node), states: template.states, from: name.clone() }
            }
            TreeEdit::SetSlot { action_type: Some(action_type), .. } => {
                let example = lookups.ok_or_else(not_scanned)?.example(*action_type);
                let none = || AppError::refused(text("FX_EffectTree_Slot_No_Example_TT", &[]));
                Self::Item(Copied::Action(Box::new(example.ok_or_else(none)?.action.clone())))
            }
            TreeEdit::AddAction { action_type, .. } => {
                let none = || AppError::not_found(text("FX_Dlse_Templates_None", &[]));
                let item = match templates()? {
                    ActionTemplates::Dlse(templates) => {
                        templates.new_action(*action_type).map(|action| Copied::DlseAction(Box::new(action)))
                    }
                    ActionTemplates::Fxr1(templates) => {
                        templates.new_action(*action_type).map(|part| Copied::Fxr1(Box::new(part)))
                    }
                    ActionTemplates::None => None,
                };
                Self::Item(item.ok_or_else(none)?)
            }
            TreeEdit::AddExit { .. } if !matches!(effect, FxEffect::Fxr(_)) => {
                let none = || AppError::not_found(text("FX_Dlse_Templates_None", &[]));
                let item = match templates()? {
                    ActionTemplates::Dlse(templates) => {
                        templates.new_exit().map(|exit| Copied::DlseExit(Box::new(exit)))
                    }
                    ActionTemplates::Fxr1(templates) => templates.new_exit().map(|part| Copied::Fxr1(Box::new(part))),
                    ActionTemplates::None => None,
                };
                Self::Item(item.ok_or_else(none)?)
            }
            TreeEdit::InlineProxy { node } => {
                let FxEffect::Fxr(effect) = effect else { return Err(impossible()) };
                let target = nodes::target(effect.node(*node).ok_or_else(gone)?).ok_or_else(impossible)?;
                let bank = project.parts.get::<FxBank>()?;
                let missing = || AppError::not_found(text("FX_Check_Proxy_Missing", &[&nodes::effect_name(target)]));
                let target = bank.source(bank.get(target).ok_or_else(missing)?.id())?.read()?;
                let FxEffect::Fxr(target) = &*target else { return Err(impossible()) };
                Self::Nodes(nodes::inline_nodes(target.fxr(), effect.fxr().states.len()))
            }
            _ => Self::None,
        })
    }
}

/// Adds a copied node or a template. Gives its id and the number of state maps that didn't fit.
fn add_node(effect: &mut FxEffect, edit: &TreeEdit, mut node: FxrNode, states: usize) -> Result<(ItemId, usize)> {
    let FxEffect::Fxr(effect) = effect else { return Err(impossible()) };
    let count = effect.fxr().states.len();
    let fitted = if states == count { 0 } else { nodes::fit_state_maps(&mut node, count) };
    let place = |item| effect.place(item).filter(|place| place.kind == FxItemKind::Node).ok_or_else(gone);
    let (parent, index) = match edit {
        TreeEdit::PasteAfter { item } => match place(*item)? {
            Place { parent: Some(parent), index, .. } => (parent, index + 1),
            // Nothing can be beside the root
            _ => (*item, usize::MAX),
        },
        TreeEdit::PasteChild { node } | TreeEdit::AddTemplate { node, .. } => {
            place(*node)?;
            (*node, usize::MAX)
        }
        _ => return Err(impossible()),
    };
    Ok((effect.insert_node(parent, index, node.as_new())?.0, fitted))
}

/// The index that a step leads to.
fn stepped(index: usize, step: i8, count: usize) -> Result<usize> {
    let end = || AppError::invalid("There is no place to move to");
    index.checked_add_signed(step.signum().into()).filter(|to| step != 0 && *to < count).ok_or_else(end)
}

/// The states of the list that one is in.
fn states_with(effect: &FxEffect, state: ItemId) -> Result<(Vec<FxState>, usize)> {
    let variants = effect.variants().into_iter().map(|variant| variant.states);
    let lists = std::iter::once(effect.states()).chain(variants);
    let found = lists.into_iter().find_map(|list| {
        let index = list.iter().position(|other| other.id == state)?;
        Some((list, index))
    });
    found.ok_or_else(gone)
}

fn edit_fxr(effect: &mut FxrEffect, edit: &TreeEdit, source: Source, text: &Text) -> Result<Option<ItemId>> {
    Ok(match edit {
        TreeEdit::Duplicate { item } => Some(duplicate_fxr(effect, *item)?),
        TreeEdit::Delete { item } => {
            let place = effect.place(*item).ok_or_else(gone)?;
            _ = match place.kind {
                FxItemKind::Node => effect.remove_node(*item)?,
                FxItemKind::Config => {
                    let node = effect.node(place.parent.ok_or_else(gone)?).ok_or_else(gone)?;
                    if node.configs.len() == 1 {
                        return Err(AppError::refused(text("FX_Edit_Only_Config", &[])));
                    }
                    effect.remove_config(*item)?
                }
                FxItemKind::State => effect.remove_state(*item)?,
                FxItemKind::Exit => effect.remove_exit(*item)?,
                FxItemKind::Action => return Err(impossible()),
            };
            None
        }
        TreeEdit::Move { item, step } => {
            let place = effect.place(*item).ok_or_else(gone)?;
            match (place.kind, place.parent) {
                (FxItemKind::Node, Some(parent)) => {
                    let count = effect.node(parent).ok_or_else(gone)?.children.len();
                    _ = effect.move_node(*item, parent, stepped(place.index, *step, count)?)?;
                }
                (FxItemKind::Exit, Some(state)) => {
                    let count = effect.state(state).ok_or_else(gone)?.conditions.len();
                    _ = effect.move_exit(*item, stepped(place.index, *step, count)?)?;
                }
                (FxItemKind::State, _) => {
                    let to = stepped(place.index, *step, effect.fxr().states.len())?;
                    let other = effect.state_ids().nth(to).ok_or_else(gone)?;
                    _ = effect.swap_states(*item, other)?;
                }
                _ => return Err(impossible()),
            }
            Some(*item)
        }
        TreeEdit::Reparent { node, parent } => {
            _ = effect.move_node(*node, *parent, usize::MAX)?;
            Some(*node)
        }
        TreeEdit::AddState { .. } => Some(effect.add_state().0),
        TreeEdit::AddExit { state } => {
            let count = effect.state(*state).ok_or_else(gone)?.conditions.len();
            Some(effect.insert_exit(*state, count, nodes::new_exit())?.0)
        }
        TreeEdit::UseConfig { config, state } => {
            use_config(effect, *config, *state, text)?;
            Some(*config)
        }
        TreeEdit::SetSlot { config, slot, action_type } => {
            let contents = match source {
                Source::Item(Copied::Action(action)) => *action,
                _ => FxrAction::default(),
            };
            let action = set_slot(effect, *config, *slot, &contents, text)?;
            Some(if action_type.is_some() { action } else { *config })
        }
        TreeEdit::PasteOver { action } => {
            let Source::Item(Copied::Action(copied)) = source else { return Err(impossible()) };
            let target = effect.action(*action).ok_or_else(gone)?.r#type;
            let slot = |action_type: i16| effect.schema().action(action_type.into()).and_then(|a| a.slot.clone());
            let own = slot(copied.r#type);
            if copied.r#type != target && (own.is_none() || own != slot(target)) {
                let kind = own.unwrap_or_else(|| copied.r#type.to_string());
                return Err(AppError::refused(text("FX_EffectTree_Action_Paste_Slot", &[&kind])));
            }
            _ = effect.replace_action(*action, &copied)?;
            Some(*action)
        }
        TreeEdit::InlineProxy { node } => {
            let Source::Nodes(new) = source else { return Err(impossible()) };
            let parent = effect.place(*node).ok_or_else(gone)?.parent;
            if let Some(refusal) = nodes::inline_refusal(parent.and_then(|parent| effect.node(parent))) {
                return Err(AppError::refused(text(&format!("FX_EffectTree_Inline_Refused_{refusal}"), &[])));
            }
            effect.replace_node(*node, new)?.0.first().copied().or(parent)
        }
        _ => return Err(impossible()),
    })
}

fn duplicate_fxr(effect: &mut FxrEffect, item: ItemId) -> Result<ItemId> {
    let place = effect.place(item).ok_or_else(gone)?;
    let parent = || place.parent.ok_or_else(impossible);
    Ok(match place.kind {
        FxItemKind::Node => {
            let copy = effect.node(item).ok_or_else(gone)?.as_new();
            effect.insert_node(parent()?, place.index + 1, copy)?.0
        }
        FxItemKind::Config => {
            let copy = effect.config(item).ok_or_else(gone)?.as_new();
            effect.insert_config(parent()?, usize::MAX, copy)?.0
        }
        FxItemKind::State => effect.duplicate_state(item)?.0,
        FxItemKind::Exit => {
            let copy = effect.exit(item).ok_or_else(gone)?.clone();
            effect.insert_exit(parent()?, place.index + 1, copy)?.0
        }
        FxItemKind::Action => return Err(impossible()),
    })
}

fn use_config(effect: &mut FxrEffect, config: ItemId, state: usize, text: &Text) -> Result<()> {
    if state >= effect.fxr().states.len() {
        return Err(gone());
    }
    let place = effect.place(config).filter(|place| place.kind == FxItemKind::Config).ok_or_else(gone)?;
    let node = place.parent.ok_or_else(gone)?;
    let actions = &effect.node(node).ok_or_else(gone)?.actions;
    let no_map = || AppError::refused(text("FX_EffectTree_Config_No_Map_TT", &[]));
    let index = actions.iter().position(|action| action.r#type == nodes::STATE_MAP_ACTION).ok_or_else(no_map)?;
    let contents = nodes::with_state_config(&actions[index], state, place.index as i32);
    let action = effect.action_ids(node).and_then(|ids| ids.get(index).copied()).ok_or_else(gone)?;
    _ = effect.replace_action(action, &contents)?;
    Ok(())
}

/// Gives the id of the action in the slot. The ones before it that the config doesn't have are empty.
fn set_slot(effect: &mut FxrEffect, config: ItemId, slot: usize, contents: &FxrAction, text: &Text) -> Result<ItemId> {
    let found = effect.config(config).ok_or_else(gone)?;
    let (schema, count) = (effect.schema(), found.actions.len());
    let none = || AppError::refused(text("FX_EffectTree_Slots_None_TT", &[]));
    let slots = nodes::slots(schema, found.r#type.into(), effect.game()).ok_or_else(none)?;
    let types = slots.get(slot).ok_or_else(gone)?;
    let is_allowed = match contents.r#type {
        0 => nodes::can_be_empty(schema, types, slot),
        action_type => types.contains(&action_type.into()),
    };
    if !is_allowed {
        return Err(AppError::invalid("This slot can't have this action"));
    }
    if slot >= count {
        _ = effect.insert_actions(config, count, vec![FxrAction::default(); slot + 1 - count])?;
    }
    let action = effect.action_ids(config).and_then(|ids| ids.get(slot).copied()).ok_or_else(gone)?;
    _ = effect.replace_action(action, contents)?;
    Ok(action)
}

/// The older formats, which have the same edits but not in common.
macro_rules! older {
    ($effect:expr, $e:ident => $do:expr) => {
        match $effect {
            FxEffect::Dlse($e) => $do,
            FxEffect::Fxr1($e) => $do,
            FxEffect::Fxr(_) => return Err(impossible()),
        }
    };
}

fn edit_older(effect: &mut FxEffect, edit: &TreeEdit, source: Source) -> Result<Option<ItemId>> {
    Ok(match edit {
        TreeEdit::Duplicate { item } => Some(match effect.kind_of(*item).ok_or_else(gone)? {
            FxItemKind::State => older!(effect, e => e.duplicate_state(*item)?),
            FxItemKind::Exit => older!(effect, e => e.duplicate_exit(*item)?),
            FxItemKind::Action => older!(effect, e => e.duplicate_action(*item)?),
            _ => return Err(impossible()),
        }),
        TreeEdit::Delete { item } => {
            match effect.kind_of(*item).ok_or_else(gone)? {
                FxItemKind::State => older!(effect, e => e.remove_state(*item)?),
                FxItemKind::Exit => older!(effect, e => e.remove_exit(*item)?),
                FxItemKind::Action => older!(effect, e => e.remove_action(*item)?),
                _ => return Err(impossible()),
            }
            None
        }
        TreeEdit::Move { item, step } => {
            match effect.kind_of(*item).ok_or_else(gone)? {
                FxItemKind::State => {
                    let (states, index) = states_with(effect, *item)?;
                    let other = states[stepped(index, *step, states.len())?].id;
                    older!(effect, e => e.swap_states(*item, other)?);
                }
                FxItemKind::Action => {
                    let place = effect.place(*item).ok_or_else(gone)?;
                    let to = stepped(place.index, *step, usize::MAX)?;
                    older!(effect, e => e.move_action(*item, to)?);
                }
                _ => return Err(impossible()),
            }
            Some(*item)
        }
        TreeEdit::AddState { near } => {
            let near = near.or_else(|| effect.states().first().map(|state| state.id));
            let root = near.and_then(|state| effect.place(state)?.parent).or_else(|| effect.root()).ok_or_else(gone)?;
            Some(older!(effect, e => e.add_state(root)?))
        }
        TreeEdit::AddExit { state } => Some(match (effect, source) {
            (FxEffect::Dlse(e), Source::Item(Copied::DlseExit(exit))) => e.insert_exit(*state, usize::MAX, *exit)?,
            (FxEffect::Fxr1(e), Source::Item(Copied::Fxr1(exit))) => e.insert_exit(*state, usize::MAX, &exit)?,
            _ => return Err(impossible()),
        }),
        TreeEdit::AddAction { state, .. } => Some(insert_older(effect, *state, usize::MAX, source)?),
        TreeEdit::ChangeType { action, index, file_type } => {
            let FxEffect::Dlse(effect) = effect else { return Err(impossible()) };
            effect.change_type(*action, *index, *file_type)?;
            Some(*action)
        }
        TreeEdit::PasteAfter { item } => {
            let place = effect.place(*item).ok_or_else(gone)?;
            let (owner, index) = match (place.kind, place.parent) {
                (FxItemKind::State, _) => (*item, usize::MAX),
                (FxItemKind::Action, Some(parent)) => (parent, place.index + 1),
                _ => return Err(impossible()),
            };
            Some(insert_older(effect, owner, index, source)?)
        }
        _ => return Err(impossible()),
    })
}

/// Adds an action to a state, or a call to a list of calls.
fn insert_older(effect: &mut FxEffect, owner: ItemId, index: usize, source: Source) -> Result<ItemId> {
    let is_state = effect.kind_of(owner) == Some(FxItemKind::State);
    Ok(match (effect, source) {
        (FxEffect::Dlse(e), Source::Item(Copied::DlseAction(action))) if is_state => {
            e.insert_action(owner, index, *action)?
        }
        (FxEffect::Dlse(e), Source::Item(Copied::DlseCall(call))) if !is_state => e.insert_call(owner, index, *call)?,
        (FxEffect::Fxr1(e), Source::Item(Copied::Fxr1(part))) if is_state => e.insert_action(owner, index, &part)?,
        (FxEffect::Fxr1(e), Source::Item(Copied::Fxr1(part))) => e.insert_call(owner, index, &part)?,
        _ => return Err(impossible()),
    })
}

/// The new effect is in the same binders, and in the resource lists it has what the old one has.
fn extract(
    project: &mut Project,
    view: u32,
    doc: DocId,
    (node, id): (ItemId, i32),
    text: &Text,
    name: String,
) -> Result<TreeEdited> {
    let bank = project.parts.get::<FxBank>()?;
    if id < 0 || bank.is_id_taken(id) {
        return Err(AppError::refused(text("FX_EffectTree_Extract_Taken", &[])));
    }
    let (entry, stem) = (bank.entry(doc)?, bank.stem_for(id));
    let binders: Vec<_> = (entry.binders().iter())
        .map(|place| BinderRef::new(place.binder.clone(), &sibling_name(&place.name, &stem, ".fxr")))
        .collect();
    let (host, from, count) = (entry.effect_id(), entry.stem().to_owned(), binders.len().to_string());

    let (new, change) = restructure(project, doc, |effect| {
        let FxEffect::Fxr(effect) = effect else { return Err(impossible()) };
        let extracted = effect.node(node).ok_or_else(gone)?;
        let extracted = nodes::extract_effect(effect.fxr(), effect.game(), id, extracted);
        let extracted = FxrEffect::new(extracted, effect.schema().clone(), effect.game());
        let (ids, _) = effect.replace_node(node, vec![nodes::make_proxy(id)])?;
        Ok((extracted, ids.first().copied()))
    })?;
    let (extracted, select) = new;
    let created = new_entry(
        project,
        NewEntry {
            effect_id: id,
            effect: extracted.into(),
            binders,
            resource_list: ResourceList { copy_of: Some(host), ..ResourceList::default() },
            record: RecordState::default(),
            alias: String::new(),
        },
    )?;
    let result = FxStep::new(name, vec![change, FxChange::Add(created)]).run(project, view);
    if result.is_err() {
        close_unused(project)?;
    }
    let changes = result?;
    tracing::info!("{}", text("FX_EffectTree_Extract_Done", &[&stem, &from, &count]));
    Ok(TreeEdited { changes, select })
}

// ---- What the page asks before an edit ----

/// What an edit of a Proxy node, or one that makes one, would do.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxProxyInfo")]
pub struct ProxyInfo {
    /// The effect that the node starts, if it is a Proxy node.
    pub target: Option<i32>,
    /// Whether that is one of the project's.
    pub exists: bool,
    /// How many nodes would take its place.
    pub nodes: usize,
    /// Why its nodes can't take its place: `root`, `emitter` or `lod`.
    pub refusal: Option<String>,
    /// What would play differently, for `FX_EffectTree_Proxy_Diff_<code>`: when it is taken in, or else extracted.
    pub differences: Vec<String>,
    /// An id that a new effect with the node can have.
    pub free_id: Option<i32>,
}

pub fn proxy_info(project: &Project, doc: DocId, node: ItemId) -> Result<ProxyInfo> {
    let bank = project.parts.get::<FxBank>()?;
    let effect = bank.source(doc)?.read()?;
    let FxEffect::Fxr(effect) = &*effect else { return Err(impossible()) };
    let found = effect.node(node).ok_or_else(gone)?;
    let parent = effect.place(node).and_then(|place| effect.node(place.parent?));
    let owned = |codes: Vec<&'static str>| codes.into_iter().map(str::to_owned).collect();
    let mut info = ProxyInfo { target: nodes::target(found), ..ProxyInfo::default() };
    if let Some(target) = info.target {
        info.refusal = nodes::inline_refusal(parent).map(str::to_owned);
        if let Some(target) = bank.get(target) {
            info.exists = true;
            let target = bank.source(target.id())?.read()?;
            let FxEffect::Fxr(target) = &*target else { return Err(impossible()) };
            info.nodes = target.fxr().root.children.len();
            info.differences = owned(nodes::inline_differences(effect.fxr(), target.fxr()));
        }
    } else {
        info.differences =
            owned(nodes::extract_differences(effect.fxr(), parent.is_some_and(|p| p.r#type == nodes::ROOT)));
        info.free_id = bank.free_id(bank.entry(doc)?.effect_id().saturating_add(1));
    }
    Ok(info)
}

/// One of the places for an action that a config has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxSlot")]
pub struct Slot {
    pub name: String,
    /// The type of the action in it now. 0 if it is empty.
    pub action_type: i32,
    pub can_be_empty: bool,
    /// The types that the game can have here.
    pub choices: Vec<SlotChoice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxSlotChoice")]
pub struct SlotChoice {
    pub action_type: i32,
    pub name: String,
    pub description: String,
    /// The effect whose action is copied. `None` if no effect has one, or before the lookups are there.
    pub example: Option<i32>,
}

/// The slots of a config. `None` if configs of its type have no fixed ones.
pub fn slots(project: &Project, doc: DocId, config: ItemId) -> Result<Option<Vec<Slot>>> {
    let effect = project.parts.get::<FxBank>()?.source(doc)?.read()?;
    let FxEffect::Fxr(effect) = &*effect else { return Ok(None) };
    let (schema, game) = (effect.schema(), effect.game());
    let config = effect.config(config).ok_or_else(gone)?;
    let Some(slots) = nodes::slots(schema, config.r#type.into(), game) else { return Ok(None) };
    let lookups = FxLookups::of(project);
    let choice = |&action_type: &i32| {
        let action = schema.action(action_type);
        SlotChoice {
            action_type,
            name: action.map_or_else(|| action_type.to_string(), |action| action.name.clone()),
            description: action.and_then(|action| action.description.clone()).unwrap_or_default(),
            example: lookups.and_then(|lookups| Some(lookups.example(action_type)?.effect)),
        }
    };
    let slot = |(index, types): (usize, &Vec<i32>)| Slot {
        name: nodes::slot_name(schema, types, index),
        action_type: config.actions.get(index).map_or(0, |action| action.r#type.into()),
        can_be_empty: nodes::can_be_empty(schema, types, index),
        choices: types.iter().filter(|&&t| schema.layout(t, game).is_some()).map(choice).collect(),
    };
    Ok(Some(slots.iter().enumerate().map(slot).collect()))
}

/// A label for a node of the tree, and what is wrong with the node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "FxNodeInfo")]
pub struct NodeInfo {
    #[ts(type = "number")]
    pub node: ItemId,
    pub summary: Option<String>,
    pub problems: Vec<String>,
}

/// Every node of an effect of the newer games, in the order of the tree. `state` is the one whose configs count.
pub fn node_infos(project: &Project, doc: DocId, state: i32) -> Result<Vec<NodeInfo>> {
    let bank = project.parts.get::<FxBank>()?;
    let effect = bank.source(doc)?.read()?;
    let FxEffect::Fxr(effect) = &*effect else { return Ok(Vec::new()) };
    let text = text_of(project);
    let (schema, game, id) = (effect.schema(), effect.game(), bank.entry(doc)?.effect_id());
    let exists = |id| bank.get(id).is_some();
    let states = effect.fxr().states.len();
    let mut infos = Vec::new();
    let mut stack = vec![(&effect.fxr().root, effect.node_ids())];
    while let Some((node, ids)) = stack.pop() {
        let mut problems = nodes::structure_problems(states, id, &exists, node, &text);
        problems.extend(nodes::slot_problems(schema, game, node, &text));
        infos.push(NodeInfo { node: ids.id, summary: nodes::summary(schema, game, node, state), problems });
        stack.extend(node.children.iter().zip(&ids.children).rev());
    }
    Ok(infos)
}

/// How many exits lead to a state. They end the effect when it is deleted.
pub fn exits_into(project: &Project, doc: DocId, state: ItemId) -> Result<usize> {
    let effect = project.parts.get::<FxBank>()?.source(doc)?.read()?;
    Ok(match &*effect {
        FxEffect::Fxr(effect) => {
            let place = effect.place(state).filter(|place| place.kind == FxItemKind::State).ok_or_else(gone)?;
            let exits = effect.fxr().states.iter().flat_map(|state| &state.conditions);
            exits.filter(|exit| exit.target_state == place.index as i32).count()
        }
        FxEffect::Dlse(effect) => effect.exits_into(state)?,
        FxEffect::Fxr1(effect) => effect.exits_into(state)?,
    })
}
