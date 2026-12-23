use super::ItemId;
use sb_fx::fxr3::FxrCurve;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum FxFormat {
    /// FXR 4 and 5: DS3, SDT, ER, AC6, NR.
    Fxr3,
    /// FFXDLSE: DES, DS2, DS2S.
    Dlse,
    /// FXR 1 and 2: DS1, DS1R, BB.
    Fxr1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum FxItemKind {
    Node,
    /// Only in FXR3.
    Config,
    /// Also what is shown as one: see [`FxActionRole`].
    Action,
    State,
    /// An [`FxTransition`].
    Exit,
}

/// One of the whole effects that some files of DES hold.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxVariant {
    /// The same for all of a file in the game.
    pub effect_id: i32,
    pub root: Option<ItemId>,
    pub states: Vec<FxState>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxState {
    pub id: ItemId,
    pub index: usize,
    pub transitions: Vec<FxTransition>,
    /// What runs in this state. Empty in FXR3, which has its actions on nodes.
    pub actions: Vec<ItemId>,
}

/// An exit of a state.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxTransition {
    pub id: ItemId,
    /// A state's index, or -1 to end the effect.
    pub target_state: i32,
    pub condition: FxExpression,
    /// Whether the target can be changed, as well as what `is_editable` says of the parts of the condition, but not its
    /// shape. Never in FXR3, whose exits are changed as a whole with [`FxrEffect::edit_exit`](super::FxrEffect::edit_exit).
    pub is_editable: bool,
}

/// A condition. An operand inside it is addressed by the operand indices that lead to it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxExpression {
    pub kind: FxExpressionKind,
    /// `==`, `!=`, `<`, `<=`, `>`, `>=`, `&&`, `||`, or `?` if it is not known.
    pub operator: Option<&'static str>,
    /// A constant's value, if the file has one, or the unknown number of an argument.
    pub value: Option<f64>,
    /// Of an external value or an argument. For an unknown kind, the format's own number for it.
    pub index: i32,
    pub operands: Vec<FxExpression>,
    /// The operators it can be changed to, with its own. Empty if it can't be.
    pub operators: &'static [&'static str],
    /// Whether its operator, its number or its argument can be changed.
    pub is_editable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum FxExpressionKind {
    Compare,
    And,
    Or,
    Not,
    Constant,
    External,
    StateTime,
    CurrentTick,
    TotalTick,
    Unknown,
    /// DLSE's Evaluatable2.
    ArgumentA,
    /// DLSE's Evaluatable3.
    ArgumentB,
    ChildExists,
    ParentExists,
    DistanceFromCamera,
    EmittersStopped,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxNode {
    pub id: ItemId,
    pub kind: FxNodeKind,
    /// The format's own number, such as 2000 for an FXR's root.
    pub type_id: i32,
    pub children: Vec<ItemId>,
    /// Without those of its configs.
    pub actions: Vec<ItemId>,
    /// Only FXR3 nodes have configs.
    pub configs: Option<Vec<FxConfig>>,
    /// The index of the config that each state uses. None if the node doesn't say.
    pub state_config_map: Option<Vec<i32>>,
    /// The effect it plays, or -1 if it is made to play one but has none.
    pub target_effect: Option<i32>,
    /// Of a node with its own states (FXR1's 133), which are shown below it.
    pub states: Option<Vec<FxState>>,
    /// The IDs a DLSE effect lists. Saving only adds to them.
    pub resource_lists: Vec<(FxResourceListKind, Vec<i32>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum FxNodeKind {
    Root,
    Proxy,
    LevelsOfDetail,
    Basic,
    NodeEmitter,
    Unknown,
    /// BB's 141 to 148.
    Container,
    /// FXR1's 134, with several nodes that each have their own states.
    Roots,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum FxResourceListKind {
    Models,
    Textures,
    /// Empty in every effect of the games.
    Unknown3,
    Actions,
    Effects,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxConfig {
    pub id: ItemId,
    pub kind: FxConfigKind,
    pub type_id: i32,
    pub actions: Vec<ItemId>,
    /// The types that each of its slots takes in this game. None if it has no fixed slots.
    pub slot_types: Option<Vec<Vec<i32>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum FxConfigKind {
    LevelsOfDetail,
    Basic,
    NodeEmitter,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxAction {
    pub id: ItemId,
    pub type_id: i32,
    /// From the schema, as slot, is_appearance and description. None if it doesn't have the type.
    pub name: Option<String>,
    /// Emitter, Appearance and so on.
    pub slot: Option<String>,
    pub is_appearance: bool,
    pub description: Option<String>,
    /// Whether the schema has a layout for it in this game. The action may still not fit it.
    pub has_layout: bool,
    /// Whether it fits its layout. Otherwise its values are the raw data.
    pub is_typed: bool,
    /// DLSE and FXR1: the actions and effects it calls, in the order of its values, then the records it has.
    pub calls: Vec<ItemId>,
    /// The effect it plays, or -1 if it is made to play one but has none.
    pub target_effect: Option<i32>,
    pub role: FxActionRole,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum FxActionRole {
    Action,
    /// The first or second list of values of a DLSE effect itself.
    EffectParams(u8),
    /// An FXR1 action's record of particle values.
    ActionData,
    /// What changes an FXR1 container.
    Modifier,
}

/// Where a value is in its action. Made from an index, it is the value itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ValuePath {
    pub index: usize,
    /// How many [`FxContent::Wrapped`] to go into from there.
    #[serde(default)]
    pub inner: usize,
}

impl From<usize> for ValuePath {
    fn from(index: usize) -> Self {
        Self { index, inner: 0 }
    }
}

/// A value of an action, as shown rather than as stored.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxValue {
    pub name: String,
    pub kind: FxValueKind,
    pub components: usize,
    pub is_unknown: bool,
    /// Whether the file has it. Otherwise it is the schema's default.
    pub is_stored: bool,
    pub description: Option<String>,
    pub enum_name: Option<String>,
    pub enum_members: Vec<FxEnumMember>,
    /// The kind of resource it is the ID of, such as texture or model.
    pub resource: Option<String>,
    /// The suffix of the texture that the game loads, such as a or n.
    pub texture_type: Option<String>,
    /// The external value or argument that scales it.
    pub argument: Option<String>,
    /// Whether it is shown in another unit than it is stored in.
    pub is_converted: bool,
    pub is_color: bool,
    /// DLSE and FXR1: the type as the file has it.
    pub file_type: Option<FxFileType>,
    pub content: FxContent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum FxValueKind {
    Int,
    Float,
    Bool,
    Vector,
    Curve,
    IntList,
    /// A word of an action without a layout.
    Raw,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FxEnumMember {
    pub name: String,
    pub value: i32,
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FxFileType {
    /// DES has its own numbers. -1 for a plain number in a record of FXR1.
    pub id: i32,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum FxContent {
    /// The game's data has something here that the model doesn't show.
    Nothing,
    Numbers(Vec<f64>),
    Curve(FxCurveContent),
    /// None if the action's lists end before it.
    List(Option<Vec<i32>>),
    /// DLSE and FXR1: taken from the arguments that the effect was called with.
    Argument {
        index: i32,
        extra: Vec<i32>,
    },
    /// DLSE and FXR1: an action or effect that is called.
    Call(ItemId),
    /// DLSE and BB: another value, times a number or a colour.
    Wrapped {
        inner: Box<FxValue>,
        factor: Vec<f64>,
    },
    /// It couldn't be read, and why.
    Unreadable(String),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FxCurveContent {
    pub curve: FxrCurve,
    /// By component: shown value = stored value × factor.
    pub display_factors: [f32; 4],
    /// The format's numbers of the modifiers on it, such as 21 for FXR3's RandomDelta.
    pub modifier_types: Vec<i32>,
    /// Whether its function, loop and number of components can't be changed, only its keys: in DLSE and FXR1.
    pub is_shape_fixed: bool,
}
