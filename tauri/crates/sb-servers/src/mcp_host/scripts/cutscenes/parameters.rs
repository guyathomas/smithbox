use super::*;
use mqb::{Parameter, ParameterValue as P, PointValue};
use sb_io::{Color, Vector2, Vector3, Vector4};
use std::collections::HashSet;

fn format(value: &P) -> String {
    match value {
        P::Bool(b) => b.to_string(),
        P::SByte(v) => v.to_string(),
        P::Byte(v) => v.to_string(),
        P::Short(v) => v.to_string(),
        P::Int(v) => v.to_string(),
        P::UInt(v) => v.to_string(),
        P::Float(v) => sb_params::format_f32(*v),
        P::String(s) => s.clone(),
        P::Custom(data) => data.iter().map(|b| format!("{b:02X}")).collect(),
        P::Color(c) | P::IntColor(c) => {
            let mut s = format!("{}, {}, {}", c.r, c.g, c.b);
            if c.a != 255 {
                s.push_str(&format!(", {}", c.a))
            }
            s
        }
        P::Vector2(v) => vector(&[v.x, v.y]),
        P::Vector3(v) => vector(&[v.x, v.y, v.z]),
        P::Vector4(v) => vector(&[v.x, v.y, v.z, v.w]),
    }
}

fn community(meta: &Meta, parameter: &Parameter) -> Option<String> {
    meta.find(&parameter.name).map(|m| m.name).filter(|s| !s.is_empty())
}
pub(super) fn parameters(meta: &Meta, parameters: &[Parameter], keys: bool) -> Value {
    if parameters.is_empty() {
        return Value::Null;
    }
    let mut result = Vec::new();
    for item in parameters {
        let mut kind = format!("{:?}", item.value.data_type());
        if item.member_count > 1 {
            kind.push_str(&item.member_count.to_string())
        }
        let animated = !item.sequences.is_empty();
        let keyframes = (animated && keys).then(|| {
            item.sequences
                .iter()
                .map(|sequence| {
                    sequence
                        .points
                        .iter()
                        .map(|p| {
                            let text = match p.value {
                                PointValue::Byte(v) => v.to_string(),
                                PointValue::UInt(v) => v.to_string(),
                                PointValue::Float(v) => sb_params::format_f32(v),
                            };
                            json!({"frame":p.unk08,"value":text})
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        });
        result.push(json!({"name":item.name,"communityName":community(meta,item),"type":kind,
            "value":format(&item.value),"keyframes":keyframes,"keyframed":(!keys&&animated).then_some(true)}));
    }
    Value::Array(result)
}

fn color(text: &str, name: &str) -> ToolResult<Color> {
    let bad = || ToolError::new(format!("{name} is a colour: give 'r, g, b' or 'r, g, b, a' (0-255)."));
    let parts = text
        .split([',', ' ', ';'])
        .filter(|s| !s.is_empty())
        .take(5)
        .map(|s| s.trim().parse::<u8>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| bad())?;
    if !(3..=4).contains(&parts.len()) {
        return Err(bad());
    }
    Ok(Color { r: parts[0], g: parts[1], b: parts[2], a: parts.get(3).copied().unwrap_or(255) })
}

fn values<const N: usize>(s: &str) -> Option<[f32; N]> {
    components(s).filter(|v: &[f32; N]| v.iter().all(|x| x.is_finite()))
}

fn parse(current: &P, text: &str, name: &str) -> ToolResult<P> {
    let s = text.trim();
    let value = match current {
        P::Bool(_) => match s.to_ascii_lowercase().as_str() {
            "1" | "true" => Some(P::Bool(true)),
            "0" | "false" => Some(P::Bool(false)),
            _ => None,
        },
        P::SByte(_) => s.parse().ok().map(P::SByte),
        P::Byte(_) => s.parse().ok().map(P::Byte),
        P::Short(_) => s.parse().ok().map(P::Short),
        P::Int(_) => s.parse().ok().map(P::Int),
        P::UInt(_) => s.parse().ok().map(P::UInt),
        P::Float(_) => s.parse::<f32>().ok().filter(|v| v.is_finite()).map(P::Float),
        P::String(_) => (!text.contains('\0')).then(|| P::String(text.to_owned())),
        P::Custom(_) => return Err(ToolError::new(format!("{name} is a Byte[], which can't be set with a value."))),
        P::Color(_) => {
            let value = color(s, name)?;
            if value.a != 255 {
                return Err(ToolError::new(format!("{name} has no alpha channel.")));
            }
            Some(P::Color(value))
        }
        P::IntColor(_) => Some(P::IntColor(color(s, name)?)),
        P::Vector2(_) => values(s).map(|[x, y]| P::Vector2(Vector2::new(x, y))),
        P::Vector3(_) => values(s).map(|[x, y, z]| P::Vector3(Vector3::new(x, y, z))),
        P::Vector4(_) => values(s).map(|[x, y, z, w]| P::Vector4(Vector4::new(x, y, z, w))),
    };
    value.ok_or_else(|| ToolError::new(format!("'{text}' is not a valid {:?} value for {name}.", current.data_type())))
}

pub(super) fn update(
    meta: &Meta,
    list: &mut [Parameter],
    fields: &Value,
    prefix: &str,
    changes: &mut Vec<Value>,
) -> ToolResult<()> {
    let Some(values) = fields.as_object() else { return Ok(()) };
    let mut seen = HashSet::new();
    for (key, value) in values {
        let name = key.trim();
        let i = list
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))
            .or_else(|| list.iter().position(|p| community(meta, p).is_some_and(|n| n.eq_ignore_ascii_case(name))))
            .ok_or_else(|| {
                let have = list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
                ToolError::new(format!("No {prefix}parameter '{name}'. It has: {have}."))
            })?;
        let p = &mut list[i];
        let field = format!("{prefix}{}", p.name);
        if !seen.insert(i) {
            return Err(ToolError::new(format!("More than one value for {field}.")));
        }
        let v = parse(&p.value, value.as_str().unwrap_or_default(), &field)?;
        if p.value != v {
            changes.push(json!({"field":field,"from":format(&p.value),"to":format(&v)}));
            p.value = v;
        }
    }
    Ok(())
}
