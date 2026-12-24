use super::{no_such_item, FxrEffect};
use crate::fx_model::{FxItemKind, ItemId};
use sb_fx::fxr3::{FxrAction, FxrModifier, FxrStateCondition};
use sb_io::Result;
use std::sync::Arc;

/// An action or exit as it was.
#[derive(Debug, Clone)]
pub struct FxrSnapshot {
    id: ItemId,
    contents: Contents,
}

#[derive(Debug, Clone)]
enum Contents {
    Action { action: Box<FxrAction>, shared: Vec<SharedModifier> },
    Exit(FxrStateCondition),
}

/// A modifier of the action that a property of another action has as well. Changing it changes both.
#[derive(Debug, Clone)]
struct SharedModifier {
    action: ItemId,
    /// The index in [`FxrAction::properties`].
    property: usize,
    index: usize,
    modifier: Arc<FxrModifier>,
}

impl FxrSnapshot {
    pub(super) fn id(&self) -> ItemId {
        self.id
    }
}

impl FxrEffect {
    pub(super) fn take_snapshot(&self, id: ItemId) -> Option<FxrSnapshot> {
        let contents = match self.place(id)?.kind {
            FxItemKind::Action => {
                let action = self.action(id)?;
                Contents::Action { action: Box::new(action.clone()), shared: self.shared_modifiers(id, action) }
            }
            FxItemKind::Exit => Contents::Exit(self.exit(id)?.clone()),
            _ => return None,
        };
        Some(FxrSnapshot { id, contents })
    }

    pub(super) fn restore_snapshot(&mut self, snapshot: &FxrSnapshot) -> Result<()> {
        match &snapshot.contents {
            Contents::Action { action, shared } => {
                self.action_mut(snapshot.id).ok_or_else(no_such_item)?.clone_from(action);
                for shared in shared {
                    let property = self.action_mut(shared.action).and_then(|a| property_mut(a, shared.property));
                    if let Some(modifier) = property.and_then(|property| property.modifiers.get_mut(shared.index)) {
                        *modifier = Arc::clone(&shared.modifier);
                    }
                }
            }
            Contents::Exit(exit) => self.exit_mut(snapshot.id).ok_or_else(no_such_item)?.clone_from(exit),
        }
        Ok(())
    }

    pub(super) fn exit_mut(&mut self, id: ItemId) -> Option<&mut FxrStateCondition> {
        let place = self.place_of(id, FxItemKind::Exit)?;
        let state = self.place(place.parent?)?.index;
        self.fxr.states.get_mut(state)?.conditions.get_mut(place.index)
    }

    fn shared_modifiers(&self, id: ItemId, action: &FxrAction) -> Vec<SharedModifier> {
        let modifiers = action.properties().flat_map(|property| &property.modifiers);
        let modifiers: Vec<_> = modifiers.filter(|modifier| Arc::strong_count(modifier) > 1).collect();
        if modifiers.is_empty() {
            return Vec::new();
        }
        let mut shared = Vec::new();
        for (action, other) in self.all_actions().filter(|&(other, _)| other != id) {
            for (property, other) in other.properties().enumerate() {
                for (index, modifier) in other.modifiers.iter().enumerate() {
                    if modifiers.iter().any(|m| Arc::ptr_eq(m, modifier)) {
                        shared.push(SharedModifier { action, property, index, modifier: Arc::clone(modifier) });
                    }
                }
            }
        }
        shared
    }
}

fn property_mut(action: &mut FxrAction, index: usize) -> Option<&mut sb_fx::fxr3::FxrProperty> {
    action.properties1.iter_mut().chain(&mut action.properties2).nth(index)
}
