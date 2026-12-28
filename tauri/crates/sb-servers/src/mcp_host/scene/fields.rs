//! Map and FLVER property paths are addressed like C# properties, with
//! one optional index on each segment. Canonical editor paths keep name
//! matching independent of the spelling a client used.
use super::{json, ToolError, ToolResult, Value};
use sb_fields::{Access, FieldPath, FieldType, Node, Object, Step, Value as Plain};
use std::collections::{BTreeMap, HashSet};

pub(super) fn short(name: &str) -> &str {
    name.rsplit(['.', '+']).next().unwrap_or(name)
}

pub(super) fn display(value: &Plain) -> Value {
    use sb_params::{format_f32, format_f64};
    match value {
        Plain::Null => Value::Null,
        Plain::F32(n) => format_f32(*n).into(),
        Plain::F64(n) => format_f64(*n).into(),
        Plain::Vector2(v) => super::super::source::vector(&[v.x, v.y]).into(),
        Plain::Vector3(v) => super::super::source::vector(&[v.x, v.y, v.z]).into(),
        Plain::Vector4(v) => super::super::source::vector(&[v.x, v.y, v.z, v.w]).into(),
        _ => value.to_string().into(),
    }
}

pub(super) fn describe(object: &dyn Object, depth: usize) -> Value {
    let ty = object.object_type();
    if depth >= 3 {
        return short(&ty.name).into();
    }
    let fields = ty
        .visible()
        .filter_map(|(i, desc)| {
            let value = object.get_at(i)?;
            Some((desc.name.to_string(), describe_value(&value, depth + 1)))
        })
        .collect::<BTreeMap<_, _>>();
    json!(fields)
}

fn describe_value(value: &Plain, depth: usize) -> Value {
    if let Plain::Object(o) = value {
        return describe(o.as_ref(), depth);
    }
    if let Some(length) = value.len() {
        let mut items = (0..length.min(64))
            .map(|i| value.item(i).map_or(Value::Null, |item| describe_value(&item, depth + 1)))
            .collect::<Vec<_>>();
        if length > 64 {
            items.push(format!("... {} more", length - 64).into());
        }
        Value::Array(items)
    } else {
        display(value)
    }
}

fn simple(ty: &FieldType) -> bool {
    !matches!(
        ty.required(),
        FieldType::Object(_) | FieldType::AnyOf(..) | FieldType::List(_) | FieldType::Array(..) | FieldType::Quaternion
    )
}

pub(super) fn model_properties(object: &dyn Object) -> Value {
    let fields = object.object_type();
    let view = fields
        .visible()
        .filter_map(|(i, desc)| {
            let data = if simple(&desc.ty) {
                display(&object.get_at(i)?)
            } else {
                let elem = desc.ty.element()?;
                let item = simple(elem);
                let vertex = matches!(elem.required(),FieldType::Object(t) if short(&t.name)=="Vertex");
                let read = object.node_at(i);
                let values = if matches!(read, Node::Items(_)) { None } else { object.get_at(i) };
                let len = match read {
                    Node::Items(items) => items.len(),
                    _ => values.as_ref()?.len()?,
                };
                if len == 0 {
                    return None;
                }
                if vertex || len > if item { 16 } else { 32 } {
                    format!("({len} items)").into()
                } else {
                    let list = (0..len)
                        .map(|j| {
                            let value = match read {
                                Node::Items(items) => items.get_item(j),
                                _ => values.as_ref()?.item(j),
                            }?;
                            Some(match value {
                                Plain::Object(o) => model_properties(o.as_ref()),
                                _ => display(&value),
                            })
                        })
                        .collect::<Option<Vec<_>>>()?;
                    Value::Array(list)
                }
            };
            Some((desc.name.to_string(), data))
        })
        .collect::<BTreeMap<_, _>>();
    json!(view)
}

fn parsed(ty: &FieldType, text: &str, path: &str) -> ToolResult<Plain> {
    let ty = ty.required();
    let invalid = || ToolError::new(format!("'{text}' is not a valid {ty} value for {path}."));
    if !simple(ty) {
        return Err(ToolError::new(format!("{path} is a {ty}. Set one of its fields instead.")));
    }
    let parts;
    let input = match ty {
        FieldType::Vector2 | FieldType::Vector3 | FieldType::Vector4 | FieldType::Color => {
            parts = text.split([',', ' ', ';']).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(",");
            &parts
        }
        FieldType::Enum(en) if text.contains(',') => {
            let flags = text
                .split(',')
                .try_fold(0i64, |mask, word| Some(mask | en.value_of(word.trim())?))
                .ok_or_else(invalid)?;
            parts = flags.to_string();
            &parts
        }
        _ => text,
    };
    let v = ty.parse(input).map_err(|_| invalid())?;
    let finite = match &v {
        Plain::F32(n) => n.is_finite(),
        Plain::F64(n) => n.is_finite(),
        Plain::Vector2(v) => v.x.is_finite() && v.y.is_finite(),
        Plain::Vector3(v) => v.x.is_finite() && v.y.is_finite() && v.z.is_finite(),
        Plain::Vector4(v) => v.x.is_finite() && v.y.is_finite() && v.z.is_finite() && v.w.is_finite(),
        _ => true,
    };
    finite.then_some(v).ok_or_else(invalid)
}

pub(super) struct Update {
    pub path: FieldPath,
    pub new: Plain,
    pub change: Value,
}

/// Follow actual runtime types, including polymorphic regions. Use the
/// borrowed node where available so a vertex edit never copies a mesh.
fn resolve(object: &dyn Object, path: &str, steps: &[Step], canonical: &mut Vec<Step>) -> ToolResult<FieldType> {
    let invalid = || ToolError::new(format!("'{path}' is not a valid field path. Use Name, Name[2] or Outer.Inner."));
    let Some((Step::Field(name), more)) = steps.split_first() else { return Err(invalid()) };
    let name = name.trim();
    if name.is_empty()
        || name.as_bytes()[0].is_ascii_digit()
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(invalid());
    }
    let ty = object.object_type();
    let (at, field) = ty
        .visible()
        .find(|(_, d)| d.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| ToolError::new(format!("{} has no field '{name}'.", short(&ty.name))))?;
    canonical.push(Step::Field(field.name.to_string()));
    if more.is_empty() {
        if field.access != Access::ReadWrite {
            return Err(ToolError::new(format!("'{}' can't be set.", field.name)));
        }
        return Ok(field.ty.clone());
    }
    let (nested, rest) = if let Some((Step::Index(index), rest)) = more.split_first() {
        let item = field.ty.element().ok_or_else(|| ToolError::new(format!("'{name}' is not a list.")))?;
        canonical.push(Step::Index(*index));
        let outside = || ToolError::new(format!("Index {index} is outside '{name}'."));
        let nested = match object.node_at(at) {
            Node::Items(items) => {
                if *index >= items.len() {
                    return Err(outside());
                }
                if rest.is_empty() {
                    return Ok(item.clone());
                }
                if let Node::Object(child) = items.node_item(*index) {
                    return resolve(child, path, rest, canonical);
                }
                items.get_item(*index)
            }
            _ => object.get_at(at).and_then(|v| v.item(*index)),
        }
        .ok_or_else(outside)?;
        if rest.is_empty() {
            return Ok(item.clone());
        }
        (Some(nested), rest)
    } else {
        if let Node::Object(child) = object.node_at(at) {
            return resolve(child, path, more, canonical);
        }
        (object.get_at(at), more)
    };
    match nested {
        Some(Plain::Object(child)) => resolve(child.as_ref(), path, rest, canonical),
        _ => Err(ToolError::new(format!("'{name}' has no nested object."))),
    }
}

pub(super) fn prepare(object: &dyn Object, values: &Value, key: &str) -> ToolResult<Vec<Update>> {
    let values = values.as_object().filter(|m| !m.is_empty()).ok_or_else(|| ToolError::new("No values given."))?;
    let mut updates = Vec::new();
    let mut seen = HashSet::new();
    for (field, text) in values {
        let name = field.trim();
        let given =
            name.parse::<FieldPath>().map_err(|_| ToolError::new(format!("'{name}' is not a valid field path.")))?;
        let mut canonical = Vec::new();
        let ty = resolve(object, name, given.steps(), &mut canonical)?;
        let path = FieldPath::from(canonical);
        if !seen.insert(path.clone()) {
            return Err(ToolError::new(format!("More than one value given for '{name}'.")));
        }
        let old = path.get(object).map_err(|e| ToolError::new(e.to_string()))?;
        let text = text.as_str().ok_or_else(|| ToolError::new(format!("No value given for {name}.")))?;
        let new = parsed(&ty, text, name)?;
        if new == old {
            continue;
        }
        let change = json!({(key):name,"from":display(&old),"to":display(&new)});
        updates.push(Update { path, new, change });
    }
    Ok(updates)
}
