//! Another type for a value that keeps its numbers.

use sb_fx::ffxdlse::{
    Param, ParamBody, PrimitiveColor, StreamFormat, TickColor, TickColor3, TickFloat, TickFloat3, TickInt,
    DES_BODY_TYPES,
};
use sb_io::{Error, Result};

/// The keys of a sequence without their tangents, or a constant as one key.
enum Keys {
    Ints(Vec<TickInt>),
    Floats(Vec<TickFloat>),
    Colors(Vec<TickColor>),
}

impl Keys {
    /// None if the param isn't a number, a colour or a sequence.
    fn of(body: &ParamBody) -> Option<Self> {
        Some(match body {
            ParamBody::Param1 { int } => Self::Ints(vec![TickInt { tick: 0.0, int: *int }]),
            ParamBody::Param5 { tick_ints } | ParamBody::Param6 { tick_ints } => Self::Ints(tick_ints.clone()),
            ParamBody::Param7 { float } => Self::Floats(vec![TickFloat { tick: 0.0, float: *float }]),
            ParamBody::Param9 { tick_floats }
            | ParamBody::Param11 { tick_floats }
            | ParamBody::Param12 { tick_floats } => Self::Floats(tick_floats.clone()),
            ParamBody::Param13 { tick_float3s } => {
                Self::Floats(tick_float3s.iter().map(|k| TickFloat { tick: k.tick, float: k.float1 }).collect())
            }
            ParamBody::Param15 { color } => Self::Colors(vec![TickColor { tick: 0.0, color: *color }]),
            ParamBody::Param17 { tick_colors }
            | ParamBody::Param18 { tick_colors }
            | ParamBody::Param19 { tick_colors }
            | ParamBody::Param20 { tick_colors } => Self::Colors(tick_colors.clone()),
            ParamBody::Param21 { tick_color3s } => {
                Self::Colors(tick_color3s.iter().map(|k| TickColor { tick: k.tick, color: k.color1 }).collect())
            }
            _ => return None,
        })
    }

    /// None if the type doesn't hold what the keys are.
    fn into_body(self, body_type: i32) -> Option<ParamBody> {
        Some(match (self, body_type) {
            (Self::Ints(keys), 1) => ParamBody::Param1 { int: keys.first().map_or(0, |key| key.int) },
            (Self::Ints(tick_ints), 5) => ParamBody::Param5 { tick_ints },
            (Self::Ints(tick_ints), 6) => ParamBody::Param6 { tick_ints },
            (Self::Floats(keys), 7) => ParamBody::Param7 { float: keys.first().map_or(0.0, |key| key.float) },
            (Self::Floats(tick_floats), 9) => ParamBody::Param9 { tick_floats },
            (Self::Floats(tick_floats), 11) => ParamBody::Param11 { tick_floats },
            (Self::Floats(tick_floats), 12) => ParamBody::Param12 { tick_floats },
            (Self::Floats(keys), 13) => {
                let key = |key: TickFloat| TickFloat3 { tick: key.tick, float1: key.float, ..TickFloat3::default() };
                ParamBody::Param13 { tick_float3s: keys.into_iter().map(key).collect() }
            }
            (Self::Colors(keys), 15) => {
                ParamBody::Param15 { color: keys.first().map_or(PrimitiveColor::default(), |key| key.color) }
            }
            (Self::Colors(tick_colors), 17) => ParamBody::Param17 { tick_colors },
            (Self::Colors(tick_colors), 18) => ParamBody::Param18 { tick_colors },
            (Self::Colors(tick_colors), 19) => ParamBody::Param19 { tick_colors },
            (Self::Colors(tick_colors), 20) => ParamBody::Param20 { tick_colors },
            (Self::Colors(keys), 21) => {
                let key = |key: TickColor| TickColor3 { tick: key.tick, color1: key.color, ..TickColor3::default() };
                ParamBody::Param21 { tick_color3s: keys.into_iter().map(key).collect() }
            }
            _ => return None,
        })
    }

    /// An empty sequence becomes one key at 0 with the value 0.
    fn or_zero(self) -> Self {
        match self {
            Self::Ints(keys) if keys.is_empty() => Self::Ints(vec![TickInt::default()]),
            Self::Floats(keys) if keys.is_empty() => Self::Floats(vec![TickFloat::default()]),
            Self::Colors(keys) if keys.is_empty() => Self::Colors(vec![TickColor::default()]),
            keys => keys,
        }
    }
}

/// The type of DS2 whose contents a type of the file has.
fn body_type(file_type: i32, format: StreamFormat) -> Option<i32> {
    match format {
        StreamFormat::DS2 => Some(file_type),
        StreamFormat::DES => DES_BODY_TYPES.iter().find(|(des, _)| *des == file_type).map(|(_, body)| *body),
    }
}

pub(super) fn can_change_type(param: &Param, file_type: i32, format: StreamFormat) -> bool {
    changed_body(param, file_type, format).is_some()
}

fn changed_body(param: &Param, file_type: i32, format: StreamFormat) -> Option<ParamBody> {
    let body_type = body_type(file_type, format).filter(|&body_type| body_type != param.body.type_id())?;
    Keys::of(&param.body)?.or_zero().into_body(body_type)
}

/// A new param with another type.
pub(super) fn change_type(param: &Param, file_type: i32, format: StreamFormat) -> Result<Param> {
    let body = changed_body(param, file_type, format)
        .ok_or_else(|| Error::invalid_operation(format!("The value can't be changed to type {file_type}")))?;
    Ok(Param { file_type: Some(file_type), ..Param::from(body) })
}
