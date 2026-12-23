//! Effects of DS1 (and its remaster) and BB. Extension: .ffx, or .fxr in BB
//!
//! An effect is a graph: nodes, conditions and states refer to each other, and one object can be referred to from
//! several places. The objects are in lists by kind, and refer to each other by [`Id`].

#[macro_use]
mod wire;

mod action_data;
mod arena;
mod fields;
mod links;
mod modifiers;
mod nodes;
mod read;
mod ticks;
mod write;

pub use action_data::*;
pub use arena::{Arena, Id};
pub use fields::Field;
pub use links::ObjectId;
pub use modifiers::Modifier;
pub use nodes::Node;
pub use ticks::{Color3Tick, ColorTick, Float3Tick, FloatTick, IntTick, RangedColor3Ticks, RangedFloat3Ticks};

use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub type NodeId = Id<Node>;
pub type ContainerId = Id<Container>;
pub type StateId = Id<State>;
pub type TransitionId = Id<Transition>;
pub type ActionId = Id<Action>;
pub type ActionDataId = Id<ActionData>;
pub type ModifierId = Id<Modifier>;
pub type RecordId = Id<Record>;

/// An effect. Objects that can't be reached from the root aren't written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fxr1 {
    /// 1 in DS1 and its remaster, 2 in BB: other containers and roots, and records in place of action data.
    pub version: i32,
    pub big_endian: bool,
    /// Whether values take up 64 bits, as in DS1R and BB.
    pub wide: bool,
    pub unk1: i32,
    /// Made anew when writing v2, where it is the offset of the first root's list of nodes.
    pub unk2: i32,
    /// Node 133, or 134 for several effects in one.
    pub root: Option<NodeId>,
    pub nodes: Arena<Node>,
    pub containers: Arena<Container>,
    pub states: Arena<State>,
    pub transitions: Arena<Transition>,
    pub actions: Arena<Action>,
    pub action_data: Arena<ActionData>,
    pub modifiers: Arena<Modifier>,
    pub records: Arena<Record>,
    /// The upper halves of 64-bit values that aren't 0, by offset. They are left-overs from memory, 0xCDCDCDCD in DS1R.
    /// Each is written back where the file still has a value there.
    pub garbage: BTreeMap<i64, u32>,
}

/// The nodes and values of an action or an effect.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Container {
    /// Not in v2, like the two flags after it.
    pub unk_flag1: u8,
    pub unk_flag2: u8,
    pub unk_flag3: u8,
    pub nodes: Vec<Option<NodeId>>,
    /// Not in v2.
    pub action_data: Option<ActionDataId>,
    /// Not in v2.
    pub modifier: Option<ModifierId>,
    /// The second count of nodes, or -1 if it is the same as the first. Only in v2, like the fields after it.
    pub v2_count2: i32,
    pub v2_unk10: i32,
    pub v2_unk14: i32,
    pub record: Option<RecordId>,
    /// How many of the first nodes were at the end of the file, or -1 to have the action's type decide which are put
    /// there.
    pub v2_packed_read: i32,
}

/// Where an effect can be: what it does there, and what makes it leave.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub transitions: Vec<TransitionId>,
    pub actions: Vec<ActionId>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    /// Must be a state of a root. The effect ends if there is none.
    pub target_state: Option<StateId>,
    /// The condition.
    pub evaluator_node: Option<NodeId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub action_type: i32,
    pub container: ContainerId,
}

/// Unknown data an action's container can have in v2: 48 bytes (kind 1) or 8 (kind 0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// All of it, the kind first.
    pub data: Vec<u8>,
}

impl Record {
    /// -1 if the data is too short to have one.
    pub fn kind(&self) -> i32 {
        self.data.first_chunk().map_or(-1, |&bytes| i32::from_le_bytes(bytes))
    }

    /// How long one of a kind is, or none if the kind isn't known.
    fn size(kind: i32) -> Option<usize> {
        match kind {
            0 => Some(8),
            1 => Some(48),
            _ => None,
        }
    }
}

impl Default for Container {
    fn default() -> Self {
        Self {
            unk_flag1: 0,
            unk_flag2: 0,
            unk_flag3: 0,
            nodes: Vec::new(),
            action_data: None,
            modifier: None,
            v2_count2: -1,
            v2_unk10: 0,
            v2_unk14: 0,
            record: None,
            v2_packed_read: -1,
        }
    }
}

impl Default for Fxr1 {
    fn default() -> Self {
        Self {
            version: 1,
            big_endian: false,
            wide: false,
            unk1: 0,
            unk2: 0,
            root: None,
            nodes: Arena::default(),
            containers: Arena::default(),
            states: Arena::default(),
            transitions: Arena::default(),
            actions: Arena::default(),
            action_data: Arena::default(),
            modifiers: Arena::default(),
            records: Arena::default(),
            garbage: BTreeMap::new(),
        }
    }
}

impl SoulsFile for Fxr1 {
    fn matches(br: &mut Reader) -> Result<bool> {
        Ok(br.get_ascii_len(0, 4)? == "FXR\0" && matches!(br.get_i32(4)?, 0x10000 | 0x100 | 0x20000))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        read::read(br)
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        write::write(self, bw)
    }

    fn validate(&self) -> Result<()> {
        if !matches!(self.version, 1 | 2) {
            return Err(Error::invalid_operation(format!("There is no FXR v{}", self.version)));
        }
        Ok(())
    }
}
