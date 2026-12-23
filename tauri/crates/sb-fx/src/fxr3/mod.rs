//! Effects of DS3, SDT, ER, AC6 and NR (FXR versions 4 and 5).
//!
//! The model keeps every record's raw values, with fields as raw 32-bit words. [`FxrActionView`] gives them names and
//! types through the [`FxrSchema`], and [`FxrCurve`] decodes a property's fields.

mod conversions;
mod curve;
mod evaluate;
mod read;
mod resources;
mod schema;
mod source;
mod view;
mod write;

pub use conversions::{curve_factor, from_display, to_display, FxrConversion, FxrConversionKind, CONVERSIONS};
pub use curve::{FxrCurve, FxrKeyframe};
pub use resources::{FxrReferences, FxrResource};
pub use schema::{
    plain_links, FxrActionDef, FxrActionLayout, FxrEnumDef, FxrEnumMember, FxrFieldSlot, FxrFieldType, FxrGame,
    FxrPropDef, FxrSchema, FxrSlotDef,
};
pub use source::{FxrSource, SourceId};
pub use view::{FxrActionView, FxrValueKind};

use sb_io::{Error, Reader, Result, SoulsFile, Writer};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const MAGIC: i32 = 0x00525846;

/// How deep nodes can be nested. Damaged files can hold a node that contains itself.
const MAX_DEPTH: usize = 512;

/// A particle effect of DS3, SDT, ER, AC6 or NR. Extension: .fxr
///
/// Comparing two effects compares their values, not how their files stored them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fxr {
    /// 0 for every game except NR, which uses 1.
    pub minor: i16,
    pub version: FxrVersion,
    /// Must match the number in the file name.
    pub id: i32,
    pub states: Vec<FxrState>,
    pub root: FxrNode,
    /// IDs of the effects that Proxy nodes refer to. Only stored from SDT on, like the two lists after it.
    pub sfx_references: Vec<i32>,
    /// External values that conditions and modifiers read.
    pub external_values1: Vec<i32>,
    /// External values that ExternalValue2 modifiers read.
    pub external_values2: Vec<i32>,
    /// The kinds of empty lists whose offset is 0 rather than the position they would be at. Found out from the file.
    pub zero_empty_offsets: FxrEmptyOffsets,
    /// Whether ComponentHermite properties store their last value as both bounds (all of AC6, most of NR), or the real
    /// bounds (the rest of NR). Found out from the file.
    pub component_bounds_from_last: bool,
    #[serde(skip)]
    pub source: FxrSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FxrVersion {
    DarkSouls3 = 4,
    /// SDT and later.
    Sekiro = 5,
}

/// Kinds of lists whose offset, when empty, can be 0 or a position. A set of flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FxrEmptyOffsets(pub u32);

impl FxrEmptyOffsets {
    pub const NONE: Self = Self(0);
    pub const STATE_CONDITIONS: Self = Self(1 << 0);
    pub const CONDITION_VALUES: Self = Self(1 << 1);
    pub const NODE_CHILDREN: Self = Self(1 << 2);
    pub const NODE_CONFIGS: Self = Self(1 << 3);
    pub const NODE_ACTIONS: Self = Self(1 << 4);
    pub const CONFIG_ACTIONS: Self = Self(1 << 5);
    pub const ACTION_FIELDS: Self = Self(1 << 6);
    pub const ACTION_PROPERTIES: Self = Self(1 << 7);
    pub const ACTION_SECTION10S: Self = Self(1 << 8);
    pub const PROPERTY_FIELDS: Self = Self(1 << 9);
    pub const PROPERTY_MODIFIERS: Self = Self(1 << 10);
    pub const MODIFIER_FIELDS: Self = Self(1 << 11);
    pub const MODIFIER_PROPERTIES: Self = Self(1 << 12);
    pub const SECTION10_VALUES: Self = Self(1 << 13);
    pub const ALL: Self = Self((1 << 14) - 1);

    pub const fn contains(self, kind: Self) -> bool {
        self.0 & kind.0 == kind.0
    }

    pub const fn without(self, kinds: Self) -> Self {
        Self(self.0 & !kinds.0)
    }

    pub const fn with(self, kinds: Self) -> Self {
        Self(self.0 | kinds.0)
    }

    /// What most files of a game do.
    pub const fn default_for(game: FxrGame) -> Self {
        match game {
            FxrGame::Ds3 | FxrGame::Sdt | FxrGame::Er => Self::ALL
                .without(Self::ACTION_FIELDS)
                .without(Self::ACTION_PROPERTIES)
                .without(Self::ACTION_SECTION10S)
                .without(Self::PROPERTY_MODIFIERS),
            FxrGame::Ac6 | FxrGame::Nr => Self::ALL.without(Self::MODIFIER_PROPERTIES),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FxrState {
    pub conditions: Vec<FxrStateCondition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FxrStateCondition {
    /// 0 is Equal, 1 NotEqual, 2 LessThan, 3 LessThanOrEqual. Only two bits are stored.
    pub operator: u8,
    /// Only two bits are stored.
    pub unk1: u8,
    /// The state to change to, or -1 to end the effect.
    pub target_state: i32,
    pub left: FxrOperand,
    pub right: FxrOperand,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FxrOperand {
    /// -4 is a literal float, -3 an external value, -2 unknown, -1 the state's time.
    pub r#type: i16,
    pub has_value: bool,
    /// A float for literals, an int for external values.
    pub raw_value: u32,
    #[serde(skip)]
    pub source: SourceId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FxrNode {
    /// 2000 is Root, 2001 Proxy, 2002 LevelsOfDetail, 2200 Basic, 2202 NodeEmitter.
    pub r#type: i16,
    pub configs: Vec<FxrConfig>,
    pub actions: Vec<FxrAction>,
    pub children: Vec<FxrNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FxrConfig {
    /// 1002 is LevelsOfDetail, 1004 Basic, 1005 NodeEmitter.
    pub r#type: i16,
    pub actions: Vec<FxrAction>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FxrAction {
    pub r#type: i16,
    pub unk02: u8,
    /// 0 for the actions of nodes themselves.
    pub unk03: u8,
    pub unk04: i32,
    /// Raw words. Vectors take one word per component.
    pub fields1: Vec<u32>,
    pub fields2: Vec<u32>,
    pub properties1: Vec<FxrProperty>,
    pub properties2: Vec<FxrProperty>,
    /// Lists of ints, such as texture or model IDs.
    pub section10s: Vec<Vec<i32>>,
    #[serde(skip)]
    pub source: SourceId,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FxrValueType {
    #[default]
    Scalar = 0,
    Vector2 = 1,
    Vector3 = 2,
    Vector4 = 3,
}

impl FxrValueType {
    /// The type in the lowest two bits.
    pub const fn from_bits(bits: u16) -> Self {
        match bits & 0b11 {
            0 => Self::Scalar,
            1 => Self::Vector2,
            2 => Self::Vector3,
            _ => Self::Vector4,
        }
    }

    pub const fn components(self) -> usize {
        self as usize + 1
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FxrPropertyFunction {
    #[default]
    Zero,
    One,
    Constant,
    Stepped,
    Linear,
    Bezier,
    Hermite,
    ComponentHermite,
    /// Doesn't occur in the games' files. Files can hold 8 to 15.
    Unknown(u8),
}

impl From<u8> for FxrPropertyFunction {
    fn from(value: u8) -> Self {
        match value {
            0 => Self::Zero,
            1 => Self::One,
            2 => Self::Constant,
            3 => Self::Stepped,
            4 => Self::Linear,
            5 => Self::Bezier,
            6 => Self::Hermite,
            7 => Self::ComponentHermite,
            _ => Self::Unknown(value),
        }
    }
}

impl From<FxrPropertyFunction> for u8 {
    fn from(value: FxrPropertyFunction) -> Self {
        match value {
            FxrPropertyFunction::Zero => 0,
            FxrPropertyFunction::One => 1,
            FxrPropertyFunction::Constant => 2,
            FxrPropertyFunction::Stepped => 3,
            FxrPropertyFunction::Linear => 4,
            FxrPropertyFunction::Bezier => 5,
            FxrPropertyFunction::Hermite => 6,
            FxrPropertyFunction::ComponentHermite => 7,
            FxrPropertyFunction::Unknown(value) => value,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FxrProperty {
    pub value_type: FxrValueType,
    pub function: FxrPropertyFunction,
    pub r#loop: bool,
    /// [`FxrProperty::pack_type_enum_b`] in DS3, SDT and ER, 0 in NR, either in AC6.
    pub type_enum_b: i32,
    pub fields: Vec<u32>,
    /// The properties of modifiers can't have any: such an effect can't be written.
    ///
    /// Properties can share a modifier, which is then one record in the file. `Arc::make_mut` ends that;
    /// [`Fxr::replace_modifier`] changes it everywhere.
    pub modifiers: Vec<Arc<FxrModifier>>,
    #[serde(skip)]
    pub source: SourceId,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FxrModifier {
    /// `((type >> 4) | 0b1100) << 12 | (type & 0xF) << 4 | value type`
    pub type_enum_a: u16,
    /// A value that depends on the game, with the value type. Some of AC6's are 0.
    pub type_enum_b: i32,
    pub fields: Vec<u32>,
    pub properties: Vec<FxrProperty>,
    #[serde(skip)]
    pub source: SourceId,
}

impl Default for Fxr {
    fn default() -> Self {
        Self {
            minor: 0,
            version: FxrVersion::Sekiro,
            id: 0,
            states: Vec::new(),
            root: FxrNode::default(),
            sfx_references: Vec::new(),
            external_values1: Vec::new(),
            external_values2: Vec::new(),
            zero_empty_offsets: FxrEmptyOffsets::ALL,
            component_bounds_from_last: true,
            source: FxrSource::default(),
        }
    }
}

impl Default for FxrStateCondition {
    fn default() -> Self {
        Self { operator: 0, unk1: 2, target_state: -1, left: FxrOperand::default(), right: FxrOperand::default() }
    }
}

impl Default for FxrOperand {
    fn default() -> Self {
        Self { r#type: -1, has_value: false, raw_value: 0, source: SourceId::default() }
    }
}

impl Default for FxrNode {
    fn default() -> Self {
        Self { r#type: 2000, configs: Vec::new(), actions: Vec::new(), children: Vec::new() }
    }
}

impl Default for FxrConfig {
    fn default() -> Self {
        Self { r#type: 1004, actions: Vec::new() }
    }
}

impl Default for FxrAction {
    fn default() -> Self {
        Self {
            r#type: 0,
            unk02: 0,
            unk03: 1,
            unk04: 0,
            fields1: Vec::new(),
            fields2: Vec::new(),
            properties1: Vec::new(),
            properties2: Vec::new(),
            section10s: Vec::new(),
            source: SourceId::default(),
        }
    }
}

impl Fxr {
    /// An empty effect as the game's own files have it. The caller adds the actions the root needs.
    pub fn new(game: FxrGame, id: i32) -> Self {
        Self {
            id,
            minor: i16::from(game == FxrGame::Nr),
            version: if game == FxrGame::Ds3 { FxrVersion::DarkSouls3 } else { FxrVersion::Sekiro },
            zero_empty_offsets: FxrEmptyOffsets::default_for(game),
            states: vec![FxrState::default()],
            ..Self::default()
        }
    }

    /// NR has an action's section 10 values before its properties' fields, older games after them.
    fn s10_values_before_properties(&self) -> bool {
        self.minor == 1
    }

    /// Every action: those of a node, then those of its configs, with nodes in the order of [`FxrNode::walk`].
    pub fn all_actions(&self) -> impl Iterator<Item = &FxrAction> {
        self.root.walk().flat_map(FxrNode::all_actions)
    }

    /// Changes a modifier in every property that shares it.
    pub fn replace_modifier(&mut self, old: &Arc<FxrModifier>, new: &Arc<FxrModifier>) {
        self.root.walk_mut(&mut |node| {
            for action in node.actions.iter_mut().chain(node.configs.iter_mut().flat_map(|c| &mut c.actions)) {
                for property in action.properties1.iter_mut().chain(&mut action.properties2) {
                    for modifier in property.modifiers.iter_mut().filter(|m| Arc::ptr_eq(m, old)) {
                        *modifier = Arc::clone(new);
                    }
                }
            }
        });
    }
}

impl FxrNode {
    /// This node and those below it, each before its children.
    pub fn walk(&self) -> impl Iterator<Item = &FxrNode> {
        let mut stack = vec![self];
        std::iter::from_fn(move || {
            let node = stack.pop()?;
            stack.extend(node.children.iter().rev());
            Some(node)
        })
    }

    /// Runs a function on this node and those below it, each before its children.
    pub fn walk_mut(&mut self, change: &mut impl FnMut(&mut FxrNode)) {
        change(self);
        for child in &mut self.children {
            child.walk_mut(change);
        }
    }

    /// This node's actions, then those of its configs.
    pub fn all_actions(&self) -> impl Iterator<Item = &FxrAction> {
        self.actions.iter().chain(self.configs.iter().flat_map(|config| &config.actions))
    }
}

impl FxrAction {
    /// The properties of both lists.
    pub fn properties(&self) -> impl Iterator<Item = &FxrProperty> {
        self.properties1.iter().chain(&self.properties2)
    }
}

impl FxrOperand {
    pub fn float_value(&self) -> f32 {
        f32::from_bits(self.raw_value)
    }

    pub fn set_float_value(&mut self, value: f32) {
        self.raw_value = value.to_bits();
    }

    pub fn int_value(&self) -> i32 {
        self.raw_value as i32
    }

    pub fn set_int_value(&mut self, value: i32) {
        self.raw_value = value as u32;
    }
}

impl FxrProperty {
    pub fn type_enum_a(&self) -> u16 {
        // An unknown function's upper bits are lost, as in C#
        self.value_type as u16 | u16::from(u8::from(self.function)) << 4 | u16::from(self.r#loop) << 12
    }

    /// The type as DS3, SDT and ER store it. The parts are added: a loop carries into the next bit for some functions.
    pub fn pack_type_enum_b(&self) -> i32 {
        self.value_type as i32 + (i32::from(u8::from(self.function)) << 2) + (i32::from(self.r#loop) << 4)
    }
}

impl FxrModifier {
    /// 21 is RandomDelta, 24 RandomRange, 38 ExternalValue1, 39 ExternalValue2, 53 RandomFraction.
    pub fn modifier_type(&self) -> i32 {
        i32::from(((self.type_enum_a >> 12) & 0b11) << 4 | (self.type_enum_a >> 4) & 0xF)
    }

    pub fn value_type(&self) -> FxrValueType {
        FxrValueType::from_bits(self.type_enum_a)
    }
}

impl SoulsFile for Fxr {
    fn matches(br: &mut Reader) -> Result<bool> {
        if br.length() < 0x70 {
            return Ok(false);
        }
        let version = br.get_i16(6)?;
        Ok(br.get_i32(0)? == MAGIC && (version == 4 || version == 5))
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        read::read(br.data())
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        bw.write_bytes(&write::write(self)?);
        Ok(())
    }
}

fn too_deep() -> Error {
    Error::invalid_data(format!("The effect has nodes more than {MAX_DEPTH} deep"))
}
