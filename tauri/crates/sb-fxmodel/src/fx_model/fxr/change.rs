//! Changes of what an effect consists of, and of what only FXR3 has.

use super::states::StatesRecord;
use super::values::View;
use super::{index_places, no_such_item, FxrEffect, FxrSnapshot, MAX_DEPTH, STATE_MAP_ACTION};
use crate::fx_model::effect::no_such_value;
use crate::fx_model::{ConfigIds, FxItemKind, ItemId, NodeIds, ValuePath};
use sb_fx::fxr3::{FxrAction, FxrConfig, FxrModifier, FxrNode, FxrProperty};
use sb_io::{Error, Result};
use std::sync::Arc;

/// Undoes a change, or does it again: see [`FxrEffect::apply`].
#[derive(Debug, Clone)]
#[must_use = "it is needed to undo the change"]
pub struct FxrChange(Step);

#[derive(Debug, Clone)]
pub(super) enum Step {
    Nodes(Splice<FxrNode, NodeIds>),
    Configs(Splice<FxrConfig, ConfigIds>),
    Actions(Splice<FxrAction, ItemId>),
    Move {
        node: ItemId,
        parent: ItemId,
        index: usize,
    },
    Contents(FxrSnapshot),
    States(StatesRecord),
    /// In the order they are done in.
    Several(Vec<Step>),
}

/// Replaces some of a parent's items with others.
#[derive(Debug, Clone)]
pub(super) struct Splice<T, I> {
    parent: ItemId,
    index: usize,
    removed: usize,
    added: Vec<T>,
    added_ids: Vec<I>,
}

impl FxrChange {
    pub(super) fn new(step: Step) -> Self {
        Self(step)
    }

    /// One that undoes several changes. They are given in the order they were made in.
    pub fn group(undos: Vec<Self>) -> Self {
        Self(Step::Several(undos.into_iter().rev().map(|undo| undo.0).collect()))
    }
}

impl<T, I> Splice<T, I> {
    /// Replaces the items, and gives the splice that puts them back.
    fn apply(self, items: &mut Vec<T>, ids: &mut Vec<I>) -> Result<Self> {
        let end = self.index.checked_add(self.removed).filter(|&end| end <= items.len() && end <= ids.len());
        let end = end.ok_or_else(out_of_order)?;
        let count = self.added.len();
        let added = items.splice(self.index..end, self.added).collect();
        let added_ids = ids.splice(self.index..end, self.added_ids).collect();
        Ok(Self { parent: self.parent, index: self.index, removed: count, added, added_ids })
    }
}

/// Those of all that is in it too.
fn ids_of_config(config: &ConfigIds) -> impl Iterator<Item = ItemId> + '_ {
    std::iter::once(config.id).chain(config.actions.iter().copied())
}

fn ids_of_node(node: &NodeIds) -> Vec<ItemId> {
    let mut ids = Vec::new();
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        ids.push(node.id);
        ids.extend(&node.actions);
        ids.extend(node.configs.iter().flat_map(ids_of_config));
        stack.extend(&node.children);
    }
    ids
}

fn out_of_order() -> Error {
    Error::invalid_operation("Changes have to be undone in the opposite order")
}

fn is_root() -> Error {
    Error::invalid_operation("The root can't be removed or moved")
}

fn too_deep() -> Error {
    Error::invalid_operation(format!("Nodes can't be more than {MAX_DEPTH} deep"))
}

impl FxrEffect {
    /// Undoes the change that gave this, or does an undone one again. The items are as they were, with their ids, and
    /// what is given back does the opposite.
    ///
    /// Changes have to be undone in the opposite order. If one can't be, the effect stays as it is.
    pub fn apply(&mut self, change: FxrChange) -> Result<FxrChange> {
        self.run(change.0).map(FxrChange)
    }

    fn run(&mut self, step: Step) -> Result<Step> {
        match step {
            Step::Nodes(splice) => {
                self.check_new(splice.added_ids.iter().flat_map(ids_of_node))?;
                let (node, ids) = self.find_node_mut(splice.parent).ok_or_else(no_such_item)?;
                let undo = splice.apply(&mut node.children, &mut ids.children)?;
                self.update_places();
                Ok(Step::Nodes(undo))
            }
            Step::Configs(splice) => {
                self.check_new(splice.added_ids.iter().flat_map(ids_of_config))?;
                let (node, ids) = self.find_node_mut(splice.parent).ok_or_else(no_such_item)?;
                let undo = splice.apply(&mut node.configs, &mut ids.configs)?;
                self.update_places();
                Ok(Step::Configs(undo))
            }
            Step::Actions(splice) => {
                self.check_new(splice.added_ids.iter().copied())?;
                let (actions, ids) = self.find_actions_mut(splice.parent).ok_or_else(no_such_item)?;
                let undo = splice.apply(actions, ids)?;
                self.update_places();
                Ok(Step::Actions(undo))
            }
            Step::Move { node, parent, index } => self.run_move(node, parent, index),
            Step::Contents(snapshot) => {
                let undo = self.take_snapshot(snapshot.id()).ok_or_else(no_such_item)?;
                self.restore_snapshot(&snapshot)?;
                Ok(Step::Contents(undo))
            }
            Step::States(record) => self.restore_states(record).map(Step::States),
            Step::Several(steps) => self.run_several(steps),
        }
    }

    fn run_several(&mut self, steps: Vec<Step>) -> Result<Step> {
        let mut undos = Vec::new();
        for step in steps {
            match self.run(step) {
                Ok(undo) => undos.push(undo),
                Err(error) => {
                    for undo in undos.into_iter().rev() {
                        self.run(undo)?;
                    }
                    return Err(error);
                }
            }
        }
        undos.reverse();
        Ok(Step::Several(undos))
    }

    /// An id that is still there would be there twice.
    fn check_new(&self, mut ids: impl Iterator<Item = ItemId>) -> Result<()> {
        if ids.any(|id| self.places.contains_key(&id)) {
            return Err(out_of_order());
        }
        Ok(())
    }

    pub(super) fn update_places(&mut self) {
        self.places = index_places(&self.nodes, &self.states);
    }

    // ---- Nodes ----

    /// Adds a node to another's children, at the end if there are fewer than the index. A copy of a node that stays has
    /// to be made with [`as_new`](FxrNode::as_new).
    pub fn insert_node(&mut self, parent: ItemId, index: usize, node: FxrNode) -> Result<(ItemId, FxrChange)> {
        let count = self.node(parent).ok_or_else(no_such_item)?.children.len();
        let (ids, undo) = self.splice_nodes(parent, index.min(count), 0, vec![node])?;
        Ok((*ids.first().ok_or_else(no_such_item)?, undo))
    }

    /// Removes a node with all below it. The root can't be.
    pub fn remove_node(&mut self, id: ItemId) -> Result<FxrChange> {
        self.replace_node(id, Vec::new()).map(|(_, undo)| undo)
    }

    /// Puts any number of nodes in the place of one, which can't be the root.
    pub fn replace_node(&mut self, id: ItemId, nodes: Vec<FxrNode>) -> Result<(Vec<ItemId>, FxrChange)> {
        let place = self.place_of(id, FxItemKind::Node).ok_or_else(no_such_item)?;
        self.splice_nodes(place.parent.ok_or_else(is_root)?, place.index, 1, nodes)
    }

    fn splice_nodes(
        &mut self,
        parent: ItemId,
        index: usize,
        removed: usize,
        added: Vec<FxrNode>,
    ) -> Result<(Vec<ItemId>, FxrChange)> {
        self.check_depth(parent, added.iter())?;
        let added_ids: Vec<_> = added.iter().map(|node| NodeIds::new(node, &mut self.ids)).collect();
        let ids = added_ids.iter().map(|ids| ids.id).collect();
        let undo = self.run(Step::Nodes(Splice { parent, index, removed, added, added_ids }))?;
        Ok((ids, FxrChange(undo)))
    }

    /// Moves a node with all below it to an index in the children of a node, which can be the same as before. The index
    /// is the one it has afterwards, at most that of the last child.
    pub fn move_node(&mut self, id: ItemId, parent: ItemId, index: usize) -> Result<FxrChange> {
        self.check_depth(parent, self.node(id).into_iter())?;
        self.run_move(id, parent, index).map(FxrChange)
    }

    fn run_move(&mut self, id: ItemId, parent: ItemId, index: usize) -> Result<Step> {
        let place = self.place_of(id, FxItemKind::Node).ok_or_else(no_such_item)?;
        let old_parent = place.parent.ok_or_else(is_root)?;
        let mut above = Some(parent);
        while let Some(node) = above {
            if node == id {
                return Err(Error::invalid_operation("A node can't be moved to one below itself"));
            }
            above = self.place_of(node, FxItemKind::Node).ok_or_else(no_such_item)?.parent;
        }

        let (from, from_ids) = self.find_node_mut(old_parent).ok_or_else(no_such_item)?;
        let (node, ids) = (from.children.remove(place.index), from_ids.children.remove(place.index));
        // The places are still those from before, so the path has to be corrected
        self.update_places();
        let (to, to_ids) = self.find_node_mut(parent).ok_or_else(no_such_item)?;
        let index = index.min(to.children.len());
        to.children.insert(index, node);
        to_ids.children.insert(index, ids);
        self.update_places();
        Ok(Step::Move { node: id, parent: old_parent, index: place.index })
    }

    fn check_depth<'a>(&self, parent: ItemId, nodes: impl Iterator<Item = &'a FxrNode>) -> Result<()> {
        let depth = self.node_path(parent).ok_or_else(no_such_item)?.len() + 1;
        let mut stack: Vec<_> = nodes.map(|node| (node, depth + 1)).collect();
        while let Some((node, depth)) = stack.pop() {
            if depth > MAX_DEPTH {
                return Err(too_deep());
            }
            stack.extend(node.children.iter().map(|child| (child, depth + 1)));
        }
        Ok(())
    }

    // ---- Configs ----

    /// Adds a config to a node, at the end if there are fewer than the index. No state uses it yet: those that use the
    /// ones after it still do.
    pub fn insert_config(&mut self, node: ItemId, index: usize, config: FxrConfig) -> Result<(ItemId, FxrChange)> {
        let count = self.node(node).ok_or_else(no_such_item)?.configs.len();
        let index = index.min(count);
        let ids = ConfigIds::new(&config, &mut self.ids);
        let id = ids.id;
        let splice = Splice { parent: node, index, removed: 0, added: vec![config], added_ids: vec![ids] };
        let undo = self.splice_configs(splice, |used| {
            if index < count && used >= index as i32 {
                used.saturating_add(1)
            } else {
                used
            }
        })?;
        Ok((id, undo))
    }

    /// Removes a config from its node. States that use it use the first one instead.
    pub fn remove_config(&mut self, id: ItemId) -> Result<FxrChange> {
        let place = self.place_of(id, FxItemKind::Config).ok_or_else(no_such_item)?;
        let parent = place.parent.ok_or_else(no_such_item)?;
        let index = place.index as i32;
        let splice = Splice { parent, index: place.index, removed: 1, added: Vec::new(), added_ids: Vec::new() };
        self.splice_configs(splice, |used| match used {
            _ if used == index => 0,
            _ if used > index => used - 1,
            _ => used,
        })
    }

    /// Also changes which config each state uses.
    fn splice_configs(
        &mut self,
        splice: Splice<FxrConfig, ConfigIds>,
        new_index: impl Fn(i32) -> i32,
    ) -> Result<FxrChange> {
        let node = splice.parent;
        let mut undos = vec![FxrChange(self.run(Step::Configs(splice))?)];
        let map_action = self.find_node(node).and_then(|(node, ids)| {
            let index = node.actions.iter().position(|action| action.r#type == STATE_MAP_ACTION)?;
            ids.actions.get(index).copied()
        });
        if let Some(action) = map_action {
            undos.push(self.edit_action(action, |action| {
                action.section10s.first_mut().into_iter().flatten().for_each(|used| *used = new_index(*used));
                Ok(())
            })?);
        }
        Ok(FxrChange::group(undos))
    }

    // ---- Actions ----

    /// Adds actions to a node or config, at the end if there are fewer than the index. An empty slot of a config is the
    /// default action.
    pub fn insert_actions(
        &mut self,
        owner: ItemId,
        index: usize,
        actions: Vec<FxrAction>,
    ) -> Result<(Vec<ItemId>, FxrChange)> {
        let count = self.find_actions(owner).ok_or_else(no_such_item)?.0.len();
        let ids: Vec<ItemId> = actions.iter().map(|_| self.ids.fresh()).collect();
        let splice =
            Splice { parent: owner, index: index.min(count), removed: 0, added: actions, added_ids: ids.clone() };
        Ok((ids, FxrChange(self.run(Step::Actions(splice))?)))
    }

    /// Removes as many actions of a node or config, from an index on. They have to be there.
    pub fn remove_actions(&mut self, owner: ItemId, index: usize, count: usize) -> Result<FxrChange> {
        let splice = Splice { parent: owner, index, removed: count, added: Vec::new(), added_ids: Vec::new() };
        self.run(Step::Actions(splice)).map(FxrChange)
    }

    /// Gives an action the type and everything else of another one, which can be from another effect. It keeps its place
    /// and its id.
    pub fn replace_action(&mut self, id: ItemId, contents: &FxrAction) -> Result<FxrChange> {
        self.edit_action(id, |action| {
            *action = FxrAction { source: action.source, ..contents.as_new() };
            Ok(())
        })
    }

    /// Changes anything about an action. It stays as it is if the function fails.
    ///
    /// Its curves can share modifiers with those of other actions, so change these with
    /// [`edit_modifier`](Self::edit_modifier).
    pub fn edit_action(&mut self, id: ItemId, change: impl FnOnce(&mut FxrAction) -> Result<()>) -> Result<FxrChange> {
        let before = self.take_snapshot(id).ok_or_else(no_such_item)?;
        let result = change(self.action_mut(id).ok_or_else(no_such_item)?);
        if let Err(error) = result {
            self.restore_snapshot(&before)?;
            return Err(error);
        }
        Ok(FxrChange(Step::Contents(before)))
    }

    /// Changes how a curve is stored, such as which modifiers it has. If the action's list ends before it, it is added
    /// first, with its default value.
    pub fn edit_property(
        &mut self,
        action: ItemId,
        path: impl Into<ValuePath>,
        change: impl FnOnce(&mut FxrProperty) -> Result<()>,
    ) -> Result<FxrChange> {
        let before = self.take_snapshot(action).ok_or_else(no_such_item)?;
        self.edit_value(action, path.into(), |view, place| change(view.property_mut(place)?))?;
        Ok(FxrChange(Step::Contents(before)))
    }

    /// Changes a modifier of a curve, for every curve that shares it.
    pub fn edit_modifier(
        &mut self,
        action: ItemId,
        path: impl Into<ValuePath>,
        index: usize,
        change: impl FnOnce(&mut FxrModifier) -> Result<()>,
    ) -> Result<FxrChange> {
        let before = self.take_snapshot(action).ok_or_else(no_such_item)?;
        let old = self.modifier(action, path.into(), index).ok_or_else(no_such_value)?;
        let mut new = FxrModifier::clone(&old);
        change(&mut new)?;
        self.fxr.replace_modifier(&old, &Arc::new(new));
        Ok(FxrChange(Step::Contents(before)))
    }

    fn modifier(&self, action: ItemId, path: ValuePath, index: usize) -> Option<Arc<FxrModifier>> {
        let view: View<_> = self.view(self.action(action)?);
        let place = view.places().nth(path.index).filter(|_| path.inner == 0)?;
        view.property(&place)?.modifiers.get(index).cloned()
    }
}
