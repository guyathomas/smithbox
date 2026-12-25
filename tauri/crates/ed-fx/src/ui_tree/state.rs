//! What a view shows of its effect: what is open in the tree, hidden in playback, and which state is previewed.

use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_edit::Edit;
use sb_fxmodel::fx_model::{FxEffect, FxItemKind, FxState, ItemId};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use ts_rs::TS;

use super::tree::{heading_of, is_open_at_first};
use crate::core::FxEntry;
use crate::ui_list::{emit, FxViews};

#[derive(Debug, Clone, Default)]
pub struct TreeState {
    /// The rows that were opened or closed.
    pub(super) folds: HashMap<u32, bool>,
    /// Of an effect that is made of several.
    pub(super) variant: usize,
    /// The state whose configs the labels and the viewport are about.
    pub(super) state: usize,
    /// The value of the selected action that the curve editor shows.
    pub(crate) property: Option<String>,
    /// The nodes that playback leaves out, with everything below them. They stay hidden while another effect is shown.
    pub(crate) hidden: HashSet<(DocId, ItemId)>,
}

pub(super) fn register(r: &mut Registry) {
    r.edit("fx/tree/fold", |project, args: FoldFx| {
        FxViews::get_mut(project.parts.get_mut()?, args.view)?.tree.folds.insert(args.row, args.open);
        emit(project, args.view, ViewChange::Active);
        Ok(())
    });
    r.edit("fx/tree/show", |project, args: ShowFxNodes| show(project, &args));
    r.edit("fx/view/preview-state", |project, args: PreviewFxState| {
        FxViews::get_mut(project.parts.get_mut()?, args.view)?.tree.state = args.state;
        emit(project, args.view, ViewChange::Active);
        Ok(())
    });
    r.edit("fx/view/select-variant", |project, args: SelectFxVariant| {
        let tree = &mut FxViews::get_mut(project.parts.get_mut()?, args.view)?.tree;
        tree.variant = args.variant;
        tree.state = 0;
        FxViews::select_item(project, args.view, None)?;
        emit(project, args.view, ViewChange::Active);
        Ok(())
    });
    r.edit("fx/view/select-property", |project, args: SelectFxProperty| {
        // A curve that is still dragged is that of the old one
        project.take_back()?;
        FxViews::get_mut(project.parts.get_mut()?, args.view)?.tree.property = args.name;
        emit(project, args.view, ViewChange::Selection);
        Ok(())
    });
}

#[derive(Debug, Deserialize, TS)]
struct FoldFx {
    view: u32,
    row: u32,
    open: bool,
}

/// Which nodes playback shows. It isn't in the file.
#[derive(Debug, Deserialize, TS)]
struct ShowFxNodes {
    view: u32,
    /// Null for all, which then are the branches of the root.
    #[ts(type = "number | null")]
    node: Option<ItemId>,
    how: Showing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "FxShowing")]
enum Showing {
    Show,
    Hide,
    /// Only the branch of the node.
    Solo,
}

#[derive(Debug, Deserialize, TS)]
struct PreviewFxState {
    view: u32,
    state: usize,
}

#[derive(Debug, Deserialize, TS)]
struct SelectFxVariant {
    view: u32,
    variant: usize,
}

#[derive(Debug, Deserialize, TS)]
struct SelectFxProperty {
    view: u32,
    name: Option<String>,
}

impl TreeState {
    /// What is left when the view shows another effect.
    pub fn of_other_effect(&self) -> Self {
        Self { hidden: self.hidden.clone(), ..Self::default() }
    }
}

/// The effect that a view shows, as far as it is open.
pub(super) struct Shown<'a> {
    pub entry: &'a FxEntry,
    pub effect: &'a Arc<FxEffect>,
    pub tree: &'a TreeState,
    /// The index of the variant. 0 for an effect that has none.
    pub variant: usize,
    pub root: Option<ItemId>,
    pub states: Vec<FxState>,
    /// The index of the previewed state.
    pub state: usize,
}

pub(super) fn shown(project: &Project, view: u32) -> Result<Option<Shown<'_>>> {
    let tree = &project.parts.get::<FxViews>()?.get(view)?.tree;
    let Some(entry) = FxViews::shown(project, view)? else { return Ok(None) };
    let Some(effect) = entry.effect() else { return Ok(None) };
    let variants = effect.variants();
    let variant = tree.variant.min(variants.len().saturating_sub(1));
    let (root, states) = match variants.into_iter().nth(variant) {
        Some(variant) => (variant.root, variant.states),
        None => (effect.root(), effect.states()),
    };
    let state = tree.state.min(states.len().saturating_sub(1));
    Ok(Some(Shown { entry, effect, tree, variant, root, states, state }))
}

/// The same, if there is one.
pub(super) fn needed(project: &Project, view: u32) -> Result<Shown<'_>> {
    shown(project, view)?.ok_or_else(|| AppError::not_found("The view shows no effect"))
}

/// Shows the selected part in the tree: opens what it is in. Says whether something was closed.
pub(crate) fn unfold_to(project: &mut Project, view: u32) -> Result<bool> {
    let Some(shown) = shown(project, view)? else { return Ok(false) };
    let Some(item) = project.parts.get::<FxViews>()?.get(view)?.item() else { return Ok(false) };
    let effect = shown.effect;
    let mut rows = Vec::new();
    let mut top = item;
    // A damaged file could have a node in itself
    for _ in 0..1000 {
        let Some(place) = effect.place(top) else { break };
        let is_state = place.kind == FxItemKind::State;
        let parent = place.parent.or_else(|| shown.root.filter(|_| is_state));
        let Some(parent) = parent else { break };
        rows.push(if is_state { heading_of(parent) } else { parent.into() });
        top = parent;
    }
    let is_top = |root: Option<ItemId>| root == Some(top);
    let variant = effect.variants().iter().position(|variant| is_top(variant.root));
    let default = |row: u32| is_open_at_first(effect, shown.root, row);
    rows.retain(|row| !shown.tree.folds.get(row).copied().unwrap_or_else(|| default(*row)));
    let is_other = variant.is_some_and(|variant| variant != shown.variant);
    if rows.is_empty() && !is_other {
        return Ok(false);
    }
    let tree = &mut FxViews::get_mut(project.parts.get_mut()?, view)?.tree;
    tree.folds.extend(rows.into_iter().map(|row| (row, true)));
    tree.variant = variant.unwrap_or(tree.variant);
    Ok(true)
}

/// Every node of a branch.
fn branch(effect: &FxEffect, top: ItemId) -> Vec<ItemId> {
    let (mut found, mut stack) = (Vec::new(), vec![top]);
    while let Some(id) = stack.pop() {
        stack.extend(effect.node(id).into_iter().flat_map(|node| node.children));
        found.push(id);
    }
    found
}

fn show(project: &mut Project, args: &ShowFxNodes) -> Result<()> {
    let shown = needed(project, args.view)?;
    let (doc, effect) = (shown.entry.id(), shown.effect);
    let root = shown.root.ok_or_else(|| AppError::not_found("The effect has no nodes"))?;
    let children = |id| effect.node(id).map(|node| node.children).unwrap_or_default();
    let (mut hide, mut show) = (Vec::new(), Vec::new());
    match (args.node, args.how) {
        (None, Showing::Hide) => {
            // So that all of a branch is there when it is shown again
            show = branch(effect, root);
            hide = children(root);
        }
        (None, _) => show = branch(effect, root),
        (Some(node), Showing::Show) => show.push(node),
        (Some(node), Showing::Hide) => hide.push(node),
        (Some(node), Showing::Solo) => {
            show = branch(effect, node);
            let mut below = node;
            while let Some(parent) = effect.place(below).and_then(|place| place.parent) {
                show.push(parent);
                hide.extend(children(parent).into_iter().filter(|child| *child != below));
                below = parent;
            }
        }
    }
    let hidden = &mut FxViews::get_mut(project.parts.get_mut()?, args.view)?.tree.hidden;
    for node in show {
        hidden.remove(&(doc, node));
    }
    hidden.extend(hide.into_iter().map(|node| (doc, node)));
    emit(project, args.view, ViewChange::Active);
    Ok(())
}
