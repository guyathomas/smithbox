//! What a value is in the file: the same for showing and for changing it.

use super::sequence::{Sequence, Shape, Ticks};
use crate::fx_model::{FxContent, FxCurveContent, FxValueKind};
use sb_fx::fxr1::{Field, Node, NodeId};

/// A number of a constant.
pub(super) enum Number<'a> {
    Int(&'a mut i32),
    Byte(&'a mut u8),
    Float(&'a mut f32),
}

impl Number<'_> {
    pub fn get(&self) -> f64 {
        match self {
            Self::Int(int) => (**int).into(),
            Self::Byte(byte) => (**byte).into(),
            Self::Float(float) => (**float).into(),
        }
    }

    /// One that is as it was isn't converted, so that it stays exactly the same.
    pub fn set(self, shown: f64) {
        let old = self.get();
        if old == shown || old.to_bits() == shown.to_bits() {
            return;
        }
        match self {
            Self::Int(int) => *int = shown.round_ties_even() as i32,
            // As in C#, one that is too large keeps its low bits
            Self::Byte(byte) => *byte = shown.round_ties_even() as i32 as u8,
            Self::Float(float) => *float = shown as f32,
        }
    }
}

pub(super) enum Stored<'a> {
    /// Of kind Int, Float or Vector.
    Numbers(FxValueKind, Vec<Number<'a>>),
    Sequence(Sequence<'a>),
    List(&'a mut Vec<i32>),
    Argument {
        r#type: i16,
        index: i16,
    },
    /// Another value, times a number or a colour.
    Wrapper {
        inner: Option<NodeId>,
        factor: Vec<f64>,
    },
    /// Something that isn't a value, such as a call or a container node, or that has none.
    Other,
}

impl<'a> Stored<'a> {
    pub fn int(number: &'a mut i32) -> Self {
        Self::Numbers(FxValueKind::Int, vec![Number::Int(number)])
    }

    pub fn byte(number: &'a mut u8) -> Self {
        Self::Numbers(FxValueKind::Int, vec![Number::Byte(number)])
    }

    pub fn float(number: &'a mut f32) -> Self {
        Self::Numbers(FxValueKind::Float, vec![Number::Float(number)])
    }

    fn floats(numbers: impl IntoIterator<Item = &'a mut f32>) -> Self {
        Self::Numbers(FxValueKind::Vector, numbers.into_iter().map(Number::Float).collect())
    }

    pub fn of_node(node: &'a mut Node) -> Self {
        let shape = Shape::of_node(node.type_id());
        let sequence = |ticks| Self::Sequence(Sequence { shape, ticks });
        match node {
            Node::IntNode { value }
            | Node::IntNode41 { value }
            | Node::IntNode111 { value }
            | Node::SoundIdNode68 { sound_id: value }
            | Node::SoundIdNode69 { sound_id: value }
            | Node::TextureNode40 { texture_id: value } => Self::int(value),
            Node::FloatNode { value } | Node::TickNode { tick: value } => Self::float(value),
            Node::Int2Node { x, y } => Self::Numbers(FxValueKind::Vector, vec![Number::Int(x), Number::Int(y)]),
            Node::Float2Node { x, y } | Node::Tick2Node { tick1: x, tick2: y } => Self::floats([x, y]),
            Node::ColorNode15 { r, g, b, a, .. } => Self::floats([r, g, b, a]),
            Node::Color2Node83 { values, .. } => Self::floats(values),
            Node::IntArrayNode { values } => Self::List(values),
            Node::IntSequenceNode3 { ticks }
            | Node::IntSequenceNode4 { ticks }
            | Node::IntSequenceNode5 { ticks }
            | Node::IntSequenceNode6 { ticks }
            | Node::IntSequenceNode9 { ticks }
            | Node::IntSequenceNode89 { ticks } => sequence(Ticks::Int(ticks)),
            Node::FloatSequenceNode10 { ticks }
            | Node::FloatSequenceNode11 { ticks }
            | Node::FloatSequenceNode12 { ticks }
            | Node::FloatSequenceNodeNode91 { ticks, .. }
            | Node::FloatSequenceNodeNode95 { ticks, .. } => sequence(Ticks::Float(ticks)),
            Node::Float3SequenceNode13 { ticks } | Node::Float3SequenceNode14 { ticks } => {
                sequence(Ticks::Float3(ticks))
            }
            Node::RangedFloat3SequenceNode { ticks, .. } => sequence(Ticks::Float3(&mut ticks.ticks)),
            Node::ColorSequenceNode17 { ticks }
            | Node::ColorSequenceNode19 { ticks }
            | Node::ColorSequenceNode20 { ticks }
            | Node::ColorSequenceNode27 { ticks }
            | Node::ColorSequenceNode28 { ticks } => sequence(Ticks::Color(ticks)),
            Node::Color3SequenceNode21 { ticks }
            | Node::Color3SequenceNode22 { ticks }
            | Node::Color3SequenceNode29 { ticks }
            | Node::Color3SequenceNode30 { ticks } => sequence(Ticks::Color3(ticks)),
            Node::RangedColor3SequenceNode { ticks, .. } => sequence(Ticks::Color3(&mut ticks.ticks)),
            Node::IndexedIntNode { r#type, index }
            | Node::IndexedIntArrayNode { r#type, index }
            | Node::IndexedIntSequenceNode { r#type, index }
            | Node::IndexedFloatNode { r#type, index }
            | Node::IndexedEffectNode { r#type, index }
            | Node::IndexedActionNode { r#type, index }
            | Node::IndexedSoundIdNode { r#type, index }
            | Node::IndexedTickNode { r#type, index }
            | Node::IndexedTick2Node { r#type, index }
            | Node::UnkIndexedValueNode114 { r#type, index }
            | Node::UnkIndexedValueNode115 { r#type, index } => Self::Argument { r#type: *r#type, index: *index },
            Node::FloatWrapNode82 { node, value } => Self::Wrapper { inner: *node, factor: vec![(*value).into()] },
            Node::ColorWrapNode84 { node, r, g, b, a } => {
                Self::Wrapper { inner: *node, factor: [*r, *g, *b, *a].map(f64::from).to_vec() }
            }
            _ => Self::Other,
        }
    }

    /// The values that a field of a record is shown as, each with what is added to its name.
    pub fn of_field(field: &'a mut Field) -> Vec<(&'static str, Self)> {
        let shape = Shape::of_field(field.type_id());
        let floats = |ticks| ("", Self::Sequence(Sequence { shape, ticks: Ticks::Float(ticks) }));
        let float3s = |ticks| ("", Self::Sequence(Sequence { shape, ticks: Ticks::Float3(ticks) }));
        let range = |min, max| (" Range", Self::floats([min, max]));
        let resource = |index| (" Resource", Self::int(index));
        match field {
            Field::ConstFloatSequence { ticks }
            | Field::FloatSequence { ticks }
            | Field::RepeatingConstFloatSequence { ticks }
            | Field::RepeatingFloatSequence { ticks } => vec![floats(ticks)],
            Field::RangedFloatSequence { ticks, min, max } | Field::RangedFloatSequenceB { ticks, min, max } => {
                vec![floats(ticks), range(min, max)]
            }
            Field::FloatSequenceEx { ticks, resource_index } => vec![floats(ticks), resource(resource_index)],
            Field::RangedFloatSequenceEx { ticks, min, max, resource_index } => {
                vec![floats(ticks), range(min, max), resource(resource_index)]
            }
            Field::Float3Sequence { ticks } | Field::NewFloat3Sequence { ticks } => vec![float3s(ticks)],
            Field::RangedFloat3Sequence { ticks, min, max } => vec![float3s(ticks), range(min, max)],
            Field::ConstFloat { value } => vec![("", Self::float(value))],
            Field::FieldType25 { base, min, max } => vec![("", Self::floats([base, min, max]))],
            Field::FieldType26 { unk1, unk2 } => vec![("", Self::float(unk1)), (" Unk", Self::int(unk2))],
            Field::FieldType27 { unk1, unk2, unk3, resource_index } => {
                vec![("", Self::floats([unk1, unk2, unk3])), resource(resource_index)]
            }
            Field::Empty {} => vec![("", Self::Other)],
        }
    }

    pub fn kind(&self) -> FxValueKind {
        match self {
            Self::Numbers(kind, _) => *kind,
            Self::Sequence(_) => FxValueKind::Curve,
            Self::List(_) => FxValueKind::IntList,
            Self::Argument { .. } | Self::Wrapper { .. } | Self::Other => FxValueKind::Other,
        }
    }

    pub fn components(&self) -> usize {
        match self {
            Self::Numbers(_, numbers) => numbers.len(),
            Self::Sequence(sequence) if sequence.is_color() => 4,
            _ => 1,
        }
    }

    /// Without what is in it, if it is a wrapper.
    pub fn content(self) -> FxContent {
        match self {
            Self::Numbers(_, numbers) => FxContent::Numbers(numbers.iter().map(Number::get).collect()),
            Self::Sequence(sequence) => FxContent::Curve(FxCurveContent {
                curve: sequence.curve(),
                display_factors: [1.0; 4],
                modifier_types: Vec::new(),
                is_shape_fixed: true,
            }),
            Self::List(list) => FxContent::List(Some(list.clone())),
            Self::Argument { r#type, index } => FxContent::Argument { index: index.into(), extra: vec![r#type.into()] },
            Self::Wrapper { .. } | Self::Other => FxContent::Nothing,
        }
    }
}
