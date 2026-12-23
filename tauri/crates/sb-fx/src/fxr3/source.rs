use super::{FxrAction, FxrConfig, FxrModifier, FxrNode, FxrOperand, FxrProperty, FxrState};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Ties a record to what [`FxrSource`] knows about the file it was read from. The default is a new record.
///
/// A clone keeps it. That is right for a copy that takes the original's place, such as for undo; for one that is added
/// next to it, use `as_new`. Always equal, so that comparing records compares their values.
#[derive(Debug, Clone, Copy, Default)]
pub struct SourceId(pub(super) u64);

impl PartialEq for SourceId {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl SourceId {
    /// Unique in the program, so records that are moved to another file don't match any of its records.
    pub(super) fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// How a file stored its fields, beyond what the records say, so that an unchanged file is written with the same bytes.
/// What no longer matches the records isn't used. JSON doesn't include it, and it is always equal.
///
/// From ER on, blocks of fields that came from the same object in the developers' data are stored once more, but
/// their records all point at the first.
#[derive(Debug, Clone, Default)]
pub struct FxrSource {
    pub(super) shares: HashMap<BlockKey, Share>,
    /// Words after a property or modifier without fields, by its ID.
    pub(super) reserved: HashMap<u64, Vec<u32>>,
    /// Properties without modifiers whose offset still leads to those of another property.
    pub(super) modifier_aliases: HashMap<u64, u64>,
    /// Words after the last block.
    pub(super) field_tail: Option<Vec<u32>>,
}

impl PartialEq for FxrSource {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Names a block of fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum BlockKey {
    /// All fields of an operand, action, property or modifier.
    Record(u64),
    /// One of an action's section 10 lists.
    Section10(u64, usize),
}

impl BlockKey {
    pub(super) fn is_new(self) -> bool {
        matches!(self, Self::Record(0) | Self::Section10(0, _))
    }
}

#[derive(Debug, Clone)]
pub(super) enum Share {
    /// The record points into another block, starting at one of its words. The copy is what the block's own place holds,
    /// which can be something else.
    Shared { owner: BlockKey, word: usize, copy: Vec<u32> },
    /// Words before the block that no record points at. They count as fields too.
    Gap(Vec<u32>),
}

impl FxrState {
    /// A copy that is written as a new record.
    pub fn as_new(&self) -> Self {
        let mut copy = self.clone();
        for condition in &mut copy.conditions {
            condition.left = condition.left.as_new();
            condition.right = condition.right.as_new();
        }
        copy
    }
}

impl FxrOperand {
    /// A copy that is written as a new record.
    pub fn as_new(&self) -> Self {
        Self { source: SourceId::default(), ..self.clone() }
    }
}

impl FxrNode {
    /// A copy that is written as a new record, as are those in it.
    pub fn as_new(&self) -> Self {
        Self {
            r#type: self.r#type,
            configs: self.configs.iter().map(FxrConfig::as_new).collect(),
            actions: self.actions.iter().map(FxrAction::as_new).collect(),
            children: self.children.iter().map(Self::as_new).collect(),
        }
    }
}

impl FxrConfig {
    /// A copy that is written as a new record, as are those in it.
    pub fn as_new(&self) -> Self {
        Self { r#type: self.r#type, actions: self.actions.iter().map(FxrAction::as_new).collect() }
    }
}

impl FxrAction {
    /// A copy that is written as a new record, as are those in it.
    pub fn as_new(&self) -> Self {
        Self {
            r#type: self.r#type,
            unk02: self.unk02,
            unk03: self.unk03,
            unk04: self.unk04,
            fields1: self.fields1.clone(),
            fields2: self.fields2.clone(),
            properties1: self.properties1.iter().map(FxrProperty::as_new).collect(),
            properties2: self.properties2.iter().map(FxrProperty::as_new).collect(),
            section10s: self.section10s.clone(),
            source: SourceId::default(),
        }
    }
}

impl FxrProperty {
    /// A copy that is written as a new record, as are those in it. Its modifiers aren't shared with any other property.
    pub fn as_new(&self) -> Self {
        Self {
            value_type: self.value_type,
            function: self.function,
            r#loop: self.r#loop,
            type_enum_b: self.type_enum_b,
            fields: self.fields.clone(),
            modifiers: self.modifiers.iter().map(|modifier| Arc::new(modifier.as_new())).collect(),
            source: SourceId::default(),
        }
    }
}

impl FxrModifier {
    /// A copy that is written as a new record, as are those in it.
    pub fn as_new(&self) -> Self {
        Self {
            type_enum_a: self.type_enum_a,
            type_enum_b: self.type_enum_b,
            fields: self.fields.clone(),
            properties: self.properties.iter().map(FxrProperty::as_new).collect(),
            source: SourceId::default(),
        }
    }
}
