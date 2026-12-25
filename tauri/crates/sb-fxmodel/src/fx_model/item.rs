use sb_fx::fxr3::{FxrConfig, FxrNode};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// An item of an open effect: a node, state, exit, config, action or call. It stays the same through edits, undo and
/// redo, and no other item gets it while the effect is open. What it refers to depends on the format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemId(pub(crate) u32);

impl From<ItemId> for u32 {
    fn from(id: ItemId) -> Self {
        id.0
    }
}

/// The number of an item, for which nothing says that it is there.
impl From<u32> for ItemId {
    fn from(id: u32) -> Self {
        Self(id)
    }
}

/// Hands out the ids of an effect. Its clones share the count: after a change is undone by putting back a clone, no new
/// item gets the id of one that was there before.
#[derive(Debug, Clone, Default)]
pub struct ItemIds {
    last: Arc<AtomicU32>,
}

impl ItemIds {
    pub fn fresh(&mut self) -> ItemId {
        ItemId(self.last.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// Whether these are of the same effect or a clone of it, so that an id means the same item in both.
    pub fn are_of_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.last, &other.last)
    }

    fn many(&mut self, count: usize) -> Vec<ItemId> {
        (0..count).map(|_| self.fresh()).collect()
    }
}

/// The ids of an FXR node and all below it. The lists are as long as the node's own, in the same order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeIds {
    pub id: ItemId,
    pub actions: Vec<ItemId>,
    pub configs: Vec<ConfigIds>,
    pub children: Vec<NodeIds>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigIds {
    pub id: ItemId,
    pub actions: Vec<ItemId>,
}

impl NodeIds {
    pub fn new(node: &FxrNode, ids: &mut ItemIds) -> Self {
        Self {
            id: ids.fresh(),
            actions: ids.many(node.actions.len()),
            configs: node.configs.iter().map(|config| ConfigIds::new(config, ids)).collect(),
            children: node.children.iter().map(|child| Self::new(child, ids)).collect(),
        }
    }
}

impl ConfigIds {
    pub fn new(config: &FxrConfig, ids: &mut ItemIds) -> Self {
        Self { id: ids.fresh(), actions: ids.many(config.actions.len()) }
    }
}
