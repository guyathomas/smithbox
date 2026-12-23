use super::{
    DlseEffect, DlseSnapshot, FxAction, FxConfig, FxContent, FxFormat, FxItemKind, FxNode, FxState, FxTransition,
    FxValue, FxVariant, Fxr1Effect, Fxr1Snapshot, FxrEffect, FxrSnapshot, ItemId, Place, ValuePath,
};
use sb_fx::fxr3::FxrCurve;
use sb_io::{Error, Result};

/// An open effect of any game.
///
/// Its items are found by [`ItemId`]. One that isn't in the effect, or no longer, gives None or an error. What only one
/// format has is on that format's own type.
///
/// A clone has the same ids, and snapshots fit both. So any change can be undone by putting back a clone from before it.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)] // There is one for each open effect
pub enum FxEffect {
    Fxr(FxrEffect),
    Dlse(DlseEffect),
    Fxr1(Fxr1Effect),
}

/// An action or exit as it was, for [`FxEffect::restore`].
#[derive(Debug, Clone)]
pub enum Snapshot {
    Fxr(FxrSnapshot),
    Dlse(DlseSnapshot),
    Fxr1(Fxr1Snapshot),
}

/// What each format does for [`FxEffect`], which has the documentation.
pub(super) trait Model {
    fn format(&self) -> FxFormat;
    fn effect_id(&self) -> i32;
    fn set_effect_id(&mut self, id: i32);

    fn root(&self) -> Option<ItemId>;
    fn states(&self) -> Vec<FxState>;
    fn variants(&self) -> Vec<FxVariant> {
        Vec::new()
    }

    fn kind_of(&self, id: ItemId) -> Option<FxItemKind>;
    fn node(&self, id: ItemId) -> Option<FxNode>;
    fn config(&self, _id: ItemId) -> Option<FxConfig> {
        None
    }
    fn action(&self, id: ItemId) -> Option<FxAction>;
    fn state(&self, id: ItemId) -> Option<FxState>;
    fn exit(&self, id: ItemId) -> Option<FxTransition>;

    fn values(&self, action: ItemId) -> Option<Vec<FxValue>>;
    /// Reads a value of an action, without what it is wrapped in.
    fn value(&self, action: ItemId, index: usize) -> Option<FxValue> {
        self.values(action)?.into_iter().nth(index)
    }
    /// What the comparison has to know of a node, action or exit that neither it nor its values have, as names with
    /// texts.
    fn details(&self, _id: ItemId) -> Vec<(String, String)> {
        Vec::new()
    }

    fn set_numbers(&mut self, action: ItemId, path: ValuePath, shown: &[f64]) -> Result<()>;
    fn set_curve(&mut self, action: ItemId, path: ValuePath, shown: &FxrCurve) -> Result<()>;
    fn set_list(&mut self, action: ItemId, path: ValuePath, list: &[i32]) -> Result<()>;

    fn set_exit_target(&mut self, exit: ItemId, state: usize) -> Result<()>;
    fn set_exit_operator(&mut self, exit: ItemId, part: &[usize], operator: &str) -> Result<()>;
    fn set_exit_constant(&mut self, exit: ItemId, part: &[usize], value: i32) -> Result<()>;
    fn set_exit_argument(&mut self, exit: ItemId, part: &[usize], index: i32, unknown: i32) -> Result<()>;

    fn snapshot(&self, id: ItemId) -> Option<Snapshot>;
    fn restore(&mut self, snapshot: &Snapshot) -> Result<()>;

    fn update_lists(&mut self) {}
    fn to_bytes(&self) -> Result<Vec<u8>>;
    fn restore_file(&mut self, bytes: &[u8]) -> Result<()>;
}

pub(super) fn no_such_item() -> Error {
    Error::invalid_operation("The effect doesn't have this item, or no longer")
}

pub(super) fn no_such_value() -> Error {
    Error::invalid_operation("The action doesn't have this value, or it is of another kind")
}

pub(super) fn other_snapshot() -> Error {
    Error::invalid_operation("The snapshot is of an effect of another format")
}

impl FxEffect {
    fn model(&self) -> &dyn Model {
        match self {
            Self::Fxr(effect) => effect,
            Self::Dlse(effect) => effect,
            Self::Fxr1(effect) => effect,
        }
    }

    fn model_mut(&mut self) -> &mut dyn Model {
        match self {
            Self::Fxr(effect) => effect,
            Self::Dlse(effect) => effect,
            Self::Fxr1(effect) => effect,
        }
    }

    pub fn format(&self) -> FxFormat {
        self.model().format()
    }

    /// The number in the file, which must match the one in its name. -1 if it has none.
    pub fn effect_id(&self) -> i32 {
        self.model().effect_id()
    }

    /// Sets it everywhere the file has it.
    pub fn set_effect_id(&mut self, id: i32) {
        self.model_mut().set_effect_id(id);
    }

    // ---- Items ----

    /// The node that all others are below. None if a damaged file has none.
    pub fn root(&self) -> Option<ItemId> {
        self.model().root()
    }

    /// The effect starts in the first one. In a file with several effects, those of the first.
    pub fn states(&self) -> Vec<FxState> {
        self.model().states()
    }

    /// The effects in a file that holds several, of which the root and states above are only the first. Otherwise
    /// empty.
    pub fn variants(&self) -> Vec<FxVariant> {
        self.model().variants()
    }

    pub fn kind_of(&self, id: ItemId) -> Option<FxItemKind> {
        self.model().kind_of(id)
    }

    /// Where an item is. In FXR1 it can be in several places, of which this is the first.
    pub fn place(&self, id: ItemId) -> Option<Place> {
        match self {
            Self::Fxr(effect) => effect.place(id),
            Self::Dlse(effect) => effect.place(id),
            Self::Fxr1(effect) => effect.place(id),
        }
    }

    pub fn node(&self, id: ItemId) -> Option<FxNode> {
        self.model().node(id)
    }

    pub fn config(&self, id: ItemId) -> Option<FxConfig> {
        self.model().config(id)
    }

    pub fn action(&self, id: ItemId) -> Option<FxAction> {
        self.model().action(id)
    }

    pub fn state(&self, id: ItemId) -> Option<FxState> {
        self.model().state(id)
    }

    pub fn exit(&self, id: ItemId) -> Option<FxTransition> {
        self.model().exit(id)
    }

    // ---- Values ----

    /// The values of an action, in the order of its layout. They are found by their index in this list.
    pub fn values(&self, action: ItemId) -> Option<Vec<FxValue>> {
        self.model().values(action)
    }

    pub fn value(&self, action: ItemId, path: impl Into<ValuePath>) -> Option<FxValue> {
        let path = path.into();
        let mut value = self.model().value(action, path.index)?;
        for _ in 0..path.inner {
            let FxContent::Wrapped { inner, .. } = value.content else { return None };
            value = *inner;
        }
        Some(value)
    }

    /// The first value with a name.
    pub fn find_value(&self, action: ItemId, name: &str) -> Option<ValuePath> {
        self.values(action)?.iter().position(|value| value.name == name).map(ValuePath::from)
    }

    pub(super) fn details(&self, id: ItemId) -> Vec<(String, String)> {
        self.model().details(id)
    }

    /// Sets a value that is [`FxContent::Numbers`], in the units it is shown in. Numbers that are as they were keep what
    /// is stored for them.
    pub fn set_numbers(&mut self, action: ItemId, path: impl Into<ValuePath>, shown: &[f64]) -> Result<()> {
        self.model_mut().set_numbers(action, path.into(), shown)
    }

    /// Sets a value that is [`FxContent::Curve`], in the units it is shown in. A curve that is as it was changes nothing.
    /// Its modifiers stay.
    pub fn set_curve(&mut self, action: ItemId, path: impl Into<ValuePath>, shown: &FxrCurve) -> Result<()> {
        self.model_mut().set_curve(action, path.into(), shown)
    }

    /// Sets a value that is [`FxContent::List`].
    pub fn set_list(&mut self, action: ItemId, path: impl Into<ValuePath>, list: &[i32]) -> Result<()> {
        self.model_mut().set_list(action, path.into(), list)
    }

    // ---- Exits ----
    // A part of a condition is found by the indices of the operands that lead to it.

    pub fn set_exit_target(&mut self, exit: ItemId, state: usize) -> Result<()> {
        self.model_mut().set_exit_target(exit, state)
    }

    /// Changes a part to another of its [`operators`](super::FxExpression::operators).
    pub fn set_exit_operator(&mut self, exit: ItemId, part: &[usize], operator: &str) -> Result<()> {
        self.model_mut().set_exit_operator(exit, part, operator)
    }

    pub fn set_exit_constant(&mut self, exit: ItemId, part: &[usize], value: i32) -> Result<()> {
        self.model_mut().set_exit_constant(exit, part, value)
    }

    /// Sets the number of an argument, and the unknown one that is stored with it.
    pub fn set_exit_argument(&mut self, exit: ItemId, part: &[usize], index: i32, unknown: i32) -> Result<()> {
        self.model_mut().set_exit_argument(exit, part, index, unknown)
    }

    // ---- Undo and saving ----

    /// An action or exit as it is now, to undo changes of its values. None for other items.
    pub fn snapshot(&self, id: ItemId) -> Option<Snapshot> {
        self.model().snapshot(id)
    }

    /// Puts an action or exit back exactly as it was, so that the file has the same bytes again.
    pub fn restore(&mut self, snapshot: &Snapshot) -> Result<()> {
        self.model_mut().restore(snapshot)
    }

    /// Brings the lists of what the effect refers to up to date. To be called before it is saved.
    pub fn update_lists(&mut self) {
        self.model_mut().update_lists();
    }

    /// The file, without compression.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        self.model().to_bytes()
    }

    /// Replaces the whole effect with a file of the same format. All its items are new: none has an id from before.
    /// The effect stays as it is if the file can't be read.
    pub fn restore_file(&mut self, bytes: &[u8]) -> Result<()> {
        self.model_mut().restore_file(bytes)
    }
}

impl From<FxrEffect> for FxEffect {
    fn from(effect: FxrEffect) -> Self {
        Self::Fxr(effect)
    }
}

impl From<DlseEffect> for FxEffect {
    fn from(effect: DlseEffect) -> Self {
        Self::Dlse(effect)
    }
}

impl From<Fxr1Effect> for FxEffect {
    fn from(effect: Fxr1Effect) -> Self {
        Self::Fxr1(effect)
    }
}
