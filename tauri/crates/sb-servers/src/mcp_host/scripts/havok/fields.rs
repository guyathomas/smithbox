//! A reference opens one record. Its direct fields, or the simple value
//! of one list element, are edited as a single validated Havok draft.
use super::*;
use ed_havok::{doc_model::Step, properties_ui::ValueKind};
use sb_fields::{FieldType, Value as Plain};
use sb_havok::{reflection::Type, Value as H};
use std::collections::{BTreeMap, HashSet};

const MAX_LIST: usize = 64;

fn text(value: &H, ty: Type<'static>) -> Option<String> {
    Some(match value {
        H::Bool(v) => v.to_string(),
        H::Float(v) => sb_params::format_f32(*v),
        H::Double(v) => v.to_string(),
        H::Int(_) | H::UInt(_) => {
            let parts = ValueKind::of(ty)?.read(value, None)?;
            parts.first()?.to_string()
        }
        H::String(s) => s.as_ref()?.to_string(),
        H::Vector4(v) => vector(&[v.x, v.y, v.z, v.w]),
        H::Quaternion(q) => vector(&[q.x, q.y, q.z, q.w]),
        _ => return None,
    })
}

struct Fields<'a> {
    data: &'a HavokDocument,
    refs: &'a References,
    remaining: usize,
}

impl Fields<'_> {
    fn of(&mut self, place: &Place, depth: usize) -> ToolResult<Value> {
        let record = place.record(self.data).ok_or_else(|| ToolError::new("The Havok record was removed."))?;
        let class = class_of(record.ty());
        let mut values = BTreeMap::new();
        for &index in &class.fields {
            let at = place.then(Step::Field(index as u16));
            values.insert(class.field_name(index), self.describe(&at, depth)?);
        }
        Ok(json!(values))
    }

    fn describe(&mut self, at: &Place, depth: usize) -> ToolResult<Value> {
        self.remaining = self
            .remaining
            .checked_sub(1)
            .ok_or_else(|| ToolError::new("This record contains too many nested values to display."))?;
        if let Some(target) = at.target(self.data) {
            if let Some(name) = self.refs.key(&target) {
                return Ok(format!("-> {name}").into());
            }
            if depth >= 2 {
                return Ok(self.refs.display(self.data, &target).into());
            }
            return self.of(&target, depth + 1);
        }
        if let Some(items) = at.items(self.data) {
            // Lists inside records count toward depth but are always shown.
            if depth >= 32 {
                return Err(ToolError::new("The Havok list is nested too deeply."));
            }
            let mut result = Vec::new();
            for i in 0..items.len().min(MAX_LIST) {
                result.push(self.describe(&at.item(i), depth + 1)?)
            }
            if items.len() > MAX_LIST {
                result.push(format!("... {} more", items.len() - MAX_LIST).into())
            }
            return Ok(Value::Array(result));
        }
        let Some(ty) = at.ty(self.data) else { return Ok(Value::Null) };
        let Some(value) = at.value(self.data) else { return Ok(Value::Null) };
        if let Some(text) = text(&value, ty) {
            return Ok(text.into());
        }
        match value {
            H::Matrix3(rows) => Ok(matrix(&rows[..])),
            H::Matrix4(rows) => Ok(matrix(&rows[..])),
            H::PropertyBag => Ok(json!({})),
            _ => Ok(Value::Null),
        }
    }
}

fn matrix(rows: &[sb_io::Vector4]) -> Value {
    Value::Array(rows.iter().map(|v| vector(&[v.x, v.y, v.z, v.w]).into()).collect())
}

pub(in super::super) fn describe(data: &HavokDocument, refs: &References, target: &Node) -> ToolResult<Value> {
    Fields { data, refs, remaining: 100_000 }.of(&target.place, 0)
}

fn segment(path: &str) -> Option<(&str, Option<usize>)> {
    let (name, index) = if let Some((name, tail)) = path.split_once('[') {
        let index = tail.strip_suffix(']')?;
        if !index.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        (name, Some(index.parse().ok()?))
    } else {
        (path, None)
    };
    if name.is_empty()
        || name.as_bytes()[0].is_ascii_digit()
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    Some((name, index))
}

pub(in super::super) fn resolve(data: &HavokDocument, target: &Node, path: &str) -> ToolResult<Place> {
    if path.is_empty() {
        return Err(ToolError::new("A field name is required."));
    }
    let (name, index) = segment(path).ok_or_else(|| {
        ToolError::new(format!(
            "'{path}' is not a field (use m_field or m_field[2]; nested objects are set through their own node)."
        ))
    })?;
    let record = target.place.record(data).ok_or_else(|| ToolError::new("The object has been removed."))?;
    let class = class_of(record.ty());
    let field=class.fields.iter().copied().find(|&i|class.field_name(i)==name)
       .or_else(||class.fields.iter().copied().find(|&i|class.field_name(i).eq_ignore_ascii_case(name)))
       .ok_or_else(||ToolError::new(format!("{} has no field '{name}'. Read the object to see its fields (a nested object's fields are set through that object).",class.name)))?;
    let at = target.place.then(Step::Field(field as u16));
    let Some(i) = index else { return Ok(at) };
    let count =
        at.items(data).ok_or_else(|| ToolError::new(format!("'{name}' is not a list, so it can't take [{i}].")))?.len();
    if i >= count {
        return Err(ToolError::new(format!("'{name}' has {count} items; [{i}] is out of range.")));
    }
    Ok(at.item(i))
}

fn parse(ty: Type<'static>, old: &H, path: &str, input: &str) -> ToolResult<H> {
    let unsupported = || ToolError::new(format!("{path} is a {}, which can't be set with a value here.", ty.identity));
    let bad = || ToolError::new(format!("'{input}' is not a valid {} value for {path}.", ty.identity));
    if matches!(old, H::Quaternion(_)) {
        return Err(unsupported());
    }
    let kind = ValueKind::of(ty).ok_or_else(unsupported)?;
    let parts = if matches!(old, H::Vector4(_)) {
        let values = components::<4>(input).filter(|v| v.iter().all(|x| x.is_finite())).ok_or_else(bad)?;
        values.into_iter().map(Plain::F32).collect()
    } else {
        let plain = match &kind.ty {
            FieldType::Enum(e) if input.contains(',') => {
                let value = input
                    .split(',')
                    .try_fold(0i64, |flags, name| e.value_of(name.trim()).map(|v| flags | v))
                    .ok_or_else(bad)?;
                kind.ty.parse(&value.to_string())
            }
            FieldType::F32 | FieldType::F64 if input.contains(',') => return Err(bad()),
            _ => kind.ty.parse(input),
        }
        .map_err(|_| bad())?;
        if matches!(&plain,Plain::F32(v) if !v.is_finite())
            || matches!(&plain,Plain::F64(v) if !v.is_finite())
            || matches!(&plain,Plain::String(s) if s.contains('\0'))
        {
            return Err(bad());
        }
        vec![plain]
    };
    kind.write(old, None, &parts).ok_or_else(bad)
}

pub(in super::super) fn set_fields(
    c: &ToolCall,
    p: &mut Project,
    file: &File,
    target: &Node,
    key: &str,
) -> ToolResult<Value> {
    let values =
        c.value("values").as_object().filter(|v| !v.is_empty()).ok_or_else(|| ToolError::new("No values given."))?;
    let doc = file.get(p)?;
    let data = doc.document();
    let mut draft = doc.draft();
    let mut changes = Vec::new();
    let mut seen = HashSet::new();
    for (path, input) in values {
        let path = path.trim();
        let at = resolve(data, target, path)?;
        if !seen.insert(at.clone()) {
            return Err(ToolError::new(format!("More than one value for '{path}'.")));
        }
        let ty = at.ty(data).ok_or_else(|| ToolError::new(format!("{path} has no field type.")))?;
        if ValueKind::of(ty).is_none() {
            return Err(ToolError::new(format!("{path} is a {}, which can't be set with a value here.", ty.identity)));
        }
        let old = at.value(data).ok_or_else(|| ToolError::new(format!("No value for '{path}'.")))?;
        let new = parse(ty, &old, path, input.as_str().unwrap_or_default())?;
        if old == new {
            continue;
        }
        changes.push(json!({"field":path,"from":text(&old,ty),"to":text(&new,ty)}));
        draft.set(&at, new).map_err(refused)?;
    }
    if changes.is_empty() {
        return Ok(json!({"changed":0,"message":"The fields already have these values."}));
    }
    let action =
        HavokAction::new(Description::new(format!("Edit {}", target.key)), doc.id, draft.finish().map_err(refused)?);
    p.execute(view(p, file.category.editor())?, Box::new(action)).map_err(refused)?;
    Ok(json!({"binder":file.binder,"file":file.name,(key):target.key,"changed":changes.len(),"changes":changes}))
}

#[cfg(test)]
mod tests {
    use super::segment;
    #[test]
    fn edits_are_limited_to_direct_fields_and_indexed_values() {
        assert_eq!(segment("m_ints[03]"), Some(("m_ints", Some(3))));
        for key in ["x[-1]", "field[1][3]", "field[0].value", "1a", "field[+1]", "field[]", ""] {
            assert_eq!(segment(key), None);
        }
    }
}
