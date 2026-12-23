//! The values of an action: its params.

use super::describe::Found;
use super::DlseEffect;
use crate::fx_model::{FxContent, FxCurveContent, FxEnumMember, FxFileType, FxValue, FxValueKind, ItemId};
use sb_fx::ffxdlse::{ActionView, FfxGame, FfxSchema, Param, ParamBody, ParamDef, PrimitiveColor};
use sb_fx::fxr3::{FxrCurve, FxrKeyframe, FxrPropertyFunction as Function, FxrValueType};

impl DlseEffect {
    pub(super) fn describe_values(&self, action: ItemId) -> Option<Vec<FxValue>> {
        let action = self.find_action(action)?;
        (0..action.view.list.params.len()).map(|index| describe_value(&action, index)).collect()
    }

    pub(super) fn describe_value(&self, action: ItemId, index: usize) -> Option<FxValue> {
        describe_value(&self.find_action(action)?, index)
    }
}

fn describe_value(action: &Found, index: usize) -> Option<FxValue> {
    let param = action.view.list.params.get(index)?;
    let call = action.ids.calls.get(index).and_then(Option::as_ref).map(|call| call.id);
    Some(
        Slot { view: &action.view, def: action.view.param_def(index), name: action.view.name_of(index), call }
            .describe(param),
    )
}

/// A place in a list of params, with what is known of it.
struct Slot<'a> {
    view: &'a ActionView<'a>,
    def: Option<&'a ParamDef>,
    name: String,
    /// The call that is there, perhaps wrapped.
    call: Option<ItemId>,
}

impl Slot<'_> {
    fn describe(&self, param: &Param) -> FxValue {
        let ActionView { schema, game, .. } = *self.view;
        let (kind, components) = kind_of(&param.body);
        let members = self.def.and_then(|def| Some(&schema.enums.get(def.enum_name.as_ref()?)?.members));
        let member = |m: &sb_fx::ffxdlse::EnumMemberDef| FxEnumMember {
            name: m.name.clone(),
            value: m.value,
            description: m.desc.clone(),
        };
        FxValue {
            name: self.name.clone(),
            kind,
            components,
            is_unknown: self.name.starts_with("unk") || self.name.starts_with("param"),
            is_stored: true,
            description: self.def.and_then(|def| def.desc.clone()),
            enum_name: self.def.filter(|_| members.is_some()).and_then(|def| def.enum_name.clone()),
            enum_members: members.into_iter().flatten().map(member).collect(),
            resource: self.resource(param).map(String::from),
            texture_type: None,
            argument: None,
            is_converted: false,
            is_color: is_color(&param.body),
            file_type: Some(describe_type(schema, param.file_type(), game)),
            content: self.content(param),
        }
    }

    fn resource(&self, param: &Param) -> Option<&'static str> {
        if matches!(param.body, ParamBody::Param40 { .. }) {
            return Some("texture");
        }
        // As in C#, 41 is also taken for a model in DES, where it is a reference to an argument
        let is_model = matches!(self.name.as_str(), "modelID" | "ModelID")
            || param.file_type() == 41
            || self.view.game == FfxGame::DES && param.file_type() == 35;
        is_model.then_some("model")
    }

    fn content(&self, param: &Param) -> FxContent {
        match &param.body {
            ParamBody::Param2 { ints } => FxContent::List(Some(ints.clone())),
            ParamBody::Param37 { .. } | ParamBody::Param38 { .. } => {
                self.call.map_or(FxContent::Nothing, FxContent::Call)
            }
            ParamBody::Param44 { unk04, arg_index }
            | ParamBody::Param45 { unk04, arg_index }
            | ParamBody::Param46 { unk04, arg_index }
            | ParamBody::Param47 { unk04, arg_index }
            | ParamBody::Param59 { unk04, arg_index }
            | ParamBody::Param60 { unk04, arg_index }
            | ParamBody::Param66 { unk04, arg_index }
            | ParamBody::Param71 { unk04, arg_index }
            | ParamBody::Param87 { unk04, arg_index } => FxContent::Argument { index: *arg_index, extra: vec![*unk04] },
            ParamBody::Param72 { unk04, arg_index, unk0c } => {
                FxContent::Argument { index: *arg_index, extra: vec![*unk04, *unk0c] }
            }
            ParamBody::Param82 { param, float } => {
                FxContent::Wrapped { inner: Box::new(self.describe(param)), factor: vec![(*float).into()] }
            }
            ParamBody::Param84 { param, color } => FxContent::Wrapped {
                inner: Box::new(self.describe(param)),
                factor: channels(color).map(f64::from).to_vec(),
            },
            _ => {
                let curve = || curve(param, self.view.schema, self.view.game).map(curve_content);
                numbers(&param.body).map(FxContent::Numbers).or_else(curve).unwrap_or(FxContent::Nothing)
            }
        }
    }
}

/// The type of a param as the file has it.
pub(super) fn describe_type(schema: &FfxSchema, file_type: i32, game: FfxGame) -> FxFileType {
    FxFileType { id: file_type, name: schema.value_type(file_type, game).and_then(|def| def.name.clone()) }
}

fn kind_of(body: &ParamBody) -> (FxValueKind, usize) {
    match body {
        ParamBody::Param1 { .. }
        | ParamBody::Param40 { .. }
        | ParamBody::Param41 { .. }
        | ParamBody::Param68 { .. }
        | ParamBody::Param69 { .. } => (FxValueKind::Int, 1),
        ParamBody::Param7 { .. } | ParamBody::Param70 { .. } => (FxValueKind::Float, 1),
        ParamBody::Param15 { .. } => (FxValueKind::Vector, 4),
        ParamBody::Param79 { .. } | ParamBody::Param81 { .. } | ParamBody::Param85 { .. } => (FxValueKind::Vector, 2),
        ParamBody::Param83 { .. } => (FxValueKind::Vector, 8),
        ParamBody::Param2 { .. } => (FxValueKind::IntList, 1),
        ParamBody::Param5 { .. }
        | ParamBody::Param6 { .. }
        | ParamBody::Param9 { .. }
        | ParamBody::Param11 { .. }
        | ParamBody::Param12 { .. }
        | ParamBody::Param13 { .. } => (FxValueKind::Curve, 1),
        _ if is_color(body) => (FxValueKind::Curve, 4),
        _ => (FxValueKind::Other, 1),
    }
}

/// Whether it is one colour or a sequence of them.
fn is_color(body: &ParamBody) -> bool {
    matches!(
        body,
        ParamBody::Param15 { .. }
            | ParamBody::Param17 { .. }
            | ParamBody::Param18 { .. }
            | ParamBody::Param19 { .. }
            | ParamBody::Param20 { .. }
            | ParamBody::Param21 { .. }
    )
}

fn channels(color: &PrimitiveColor) -> [f32; 4] {
    [color.r, color.g, color.b, color.a]
}

/// The numbers of a constant.
fn numbers(body: &ParamBody) -> Option<Vec<f64>> {
    let colors = |colors: &[&PrimitiveColor]| colors.iter().flat_map(|c| channels(c)).map(f64::from).collect();
    Some(match body {
        ParamBody::Param1 { int: number }
        | ParamBody::Param40 { texture_id: number }
        | ParamBody::Param41 { unk04: number }
        | ParamBody::Param68 { sound_id: number }
        | ParamBody::Param69 { unk04: number } => vec![(*number).into()],
        ParamBody::Param7 { float: number } | ParamBody::Param70 { tick: number } => vec![(*number).into()],
        ParamBody::Param79 { int1, int2 } => vec![(*int1).into(), (*int2).into()],
        ParamBody::Param81 { float1: a, float2: b } | ParamBody::Param85 { tick1: a, tick2: b } => {
            vec![(*a).into(), (*b).into()]
        }
        ParamBody::Param15 { color } => colors(&[color]),
        ParamBody::Param83 { color1, color2 } => colors(&[color1, color2]),
        _ => return None,
    })
}

fn curve_content(curve: FxrCurve) -> FxContent {
    let modifier_types = Vec::new();
    FxContent::Curve(FxCurveContent { curve, display_factors: [1.0; 4], modifier_types, is_shape_fixed: true })
}

/// A sequence as a curve. How it goes from key to key and whether it loops is only in the type.
pub(super) fn curve(param: &Param, schema: &FfxSchema, game: FfxGame) -> Option<FxrCurve> {
    let key = |position, value: &[f32]| FxrKeyframe { position, value: value.to_vec(), r#in: None, out: None };
    let keyframes = match &param.body {
        ParamBody::Param5 { tick_ints } | ParamBody::Param6 { tick_ints } => {
            tick_ints.iter().map(|k| key(k.tick, &[k.int as f32])).collect()
        }
        ParamBody::Param9 { tick_floats } | ParamBody::Param11 { tick_floats } | ParamBody::Param12 { tick_floats } => {
            tick_floats.iter().map(|k| key(k.tick, &[k.float])).collect()
        }
        ParamBody::Param13 { tick_float3s } => {
            let tangent = |float| Some(vec![float]);
            let keys = tick_float3s.iter();
            keys.map(|k| FxrKeyframe { r#in: tangent(k.float2), out: tangent(k.float3), ..key(k.tick, &[k.float1]) })
                .collect()
        }
        ParamBody::Param17 { tick_colors }
        | ParamBody::Param18 { tick_colors }
        | ParamBody::Param19 { tick_colors }
        | ParamBody::Param20 { tick_colors } => tick_colors.iter().map(|k| key(k.tick, &channels(&k.color))).collect(),
        ParamBody::Param21 { tick_color3s } => {
            let tangent = |color| Some(channels(color).to_vec());
            let keys = tick_color3s.iter();
            keys.map(|k| FxrKeyframe {
                r#in: tangent(&k.color2),
                out: tangent(&k.color3),
                ..key(k.tick, &channels(&k.color1))
            })
            .collect()
        }
        _ => return None,
    };
    let (function, r#loop) = match schema.scheme_type(param.file_type(), game) {
        3 | 9 | 17 => (Function::Stepped, false),
        4 | 10 | 18 => (Function::Stepped, true),
        6 | 12 | 20 => (Function::Linear, true),
        13 | 21 => (Function::Hermite, false),
        14 | 22 => (Function::Hermite, true),
        _ => (Function::Linear, false),
    };
    let value_type = if is_color(&param.body) { FxrValueType::Vector4 } else { FxrValueType::Scalar };
    Some(FxrCurve { function, r#loop, value_type, keyframes, ..FxrCurve::default() })
}

/// The ints of a param, also of one that is wrapped, if they are shown rounded: those of a sequence, whose curve only
/// has floats, and those of a pair, which the comparison writes with nine digits.
pub(super) fn exact_ints(param: &Param) -> Option<String> {
    let ints: Vec<i32> = match &param.body {
        ParamBody::Param5 { tick_ints } | ParamBody::Param6 { tick_ints } => tick_ints.iter().map(|k| k.int).collect(),
        ParamBody::Param79 { int1, int2 } => vec![*int1, *int2],
        ParamBody::Param82 { param, .. } | ParamBody::Param84 { param, .. } => return exact_ints(param),
        _ => return None,
    };
    let is_rounded = |&int: &i32| f64::from(int as f32) != f64::from(int);
    ints.iter().any(is_rounded).then(|| ints.iter().map(i32::to_string).collect::<Vec<_>>().join(" "))
}
