//! Where a block is in its machine.

use std::collections::HashSet;

use super::views::BlockAt;
use crate::esd_core::layout::{CommandsOf, ConditionsOf};
use crate::esd_core::{Block, CommandId, ConditionId, EsdModel, Machine, StateId};

/// A block with the list that has it. Of a condition that several lists have, the first one from the state it was
/// selected in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// The ID of the state in the game, and the state.
    pub state_id: i64,
    pub state: StateId,
    pub block: PlacedBlock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacedBlock {
    State,
    Command { command: CommandId, list: CommandsOf, index: usize },
    Condition { condition: ConditionId, list: ConditionsOf, index: usize },
}

impl Place {
    pub fn at(&self) -> BlockAt {
        let block = match self.block {
            PlacedBlock::State => Block::State(self.state),
            PlacedBlock::Command { command, .. } => Block::Command(command),
            PlacedBlock::Condition { condition, .. } => Block::Condition(condition),
        };
        BlockAt { block: block.uid(), state: self.state_id }
    }
}

/// `None` when the block isn't in the machine any more. It is looked for in its state first, as it can have moved.
pub fn locate(model: &EsdModel, machine: &Machine, at: BlockAt) -> Option<Place> {
    let wanted = model.find(at.block)?;
    let mut states: Vec<_> = machine.iter().map(|(id, state)| (*id, *state)).collect();
    states.sort_unstable_by_key(|(id, _)| (*id != at.state, *id));
    states.into_iter().find_map(|(state_id, state)| {
        let block = in_state(model, state, wanted)?;
        Some(Place { state_id, state, block })
    })
}

fn in_state(model: &EsdModel, state: StateId, wanted: Block) -> Option<PlacedBlock> {
    let command_in = |list: CommandsOf| match wanted {
        Block::Command(command) => {
            let index = list.get(model).iter().position(|id| *id == command)?;
            Some(PlacedBlock::Command { command, list, index })
        }
        _ => None,
    };
    match wanted {
        Block::State(id) => return (id == state).then_some(PlacedBlock::State),
        Block::Command(_) => {
            let lists = [CommandsOf::Entry(state), CommandsOf::During(state), CommandsOf::Exit(state)];
            if let Some(found) = lists.into_iter().find_map(command_in) {
                return Some(found);
            }
        }
        Block::Condition(_) => {}
    }
    // In the order they are shown
    let mut open = vec![ConditionsOf::State(state)];
    let mut seen = HashSet::new();
    while let Some(list) = open.pop() {
        let conditions = list.get(model);
        if let Block::Condition(condition) = wanted {
            if let Some(index) = conditions.iter().position(|id| *id == condition) {
                return Some(PlacedBlock::Condition { condition, list, index });
            }
        }
        for id in conditions.iter().rev() {
            if seen.insert(*id) {
                open.push(ConditionsOf::Condition(*id));
            }
        }
        if let ConditionsOf::Condition(id) = list {
            if let Some(found) = command_in(CommandsOf::Pass(id)) {
                return Some(found);
            }
        }
    }
    None
}
