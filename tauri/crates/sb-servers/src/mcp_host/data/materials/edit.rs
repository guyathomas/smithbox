use super::*;
use ed_material::material::{EntryRef, TemplateEntry};
use std::collections::HashSet;

fn edit(
    c: &ToolCall,
    plan: impl FnOnce(&Project, &Resolved<'_>) -> ToolResult<(Vec<Change>, Value)>,
) -> ToolResult<Value> {
    change(c, |p| {
        let found = resolve(p, c, c.text("name"))?;
        let (steps, report) = plan(p, &found)?;
        if let Some(action) = EditMaterials::of(format!("AI edit: {}", found.name), found.file.id, steps) {
            p.execute(Part.history(p, c)?, Box::new(action)).map_err(refused)?;
        }
        Ok(report)
    })
}

fn named<'a>(m: &'a Material, list: EntryList, name: &str) -> Option<(usize, EntryRef<'a>)> {
    m.list(list).enumerate().find(|(_, entry)| same_name(entry.name(), name))
}

pub(super) fn set_material_values(c: &ToolCall) -> ToolResult<Value> {
    edit(c, |_, f| {
        let m = f.material;
        let inputs = |key: &str| c.value(key).as_object().into_iter().flatten();
        if inputs("params").next().is_none() && inputs("textures").next().is_none() {
            return Err(ToolError::new("No values given: pass params and/or textures."));
        }
        let mut steps = vec![];
        let mut changes = vec![];
        let mut seen = HashSet::new();
        for (input, text) in inputs("params") {
            let name = input.trim();
            if name.is_empty() {
                return Err(ToolError::new("A param name is required."));
            }
            let (index, entry) = named(m, EntryList::Params, name).ok_or_else(|| {
                ToolError::new(format!("The material has no param '{name}'. Use get_material to see them."))
            })?;
            let old = entry.value().ok_or_else(|| ToolError::new("That material can't be edited."))?;
            let text = text.as_str().unwrap_or_default();
            let value=old.apply(ValueOperation::Set,text).ok_or_else(||ToolError::new(format!(
                "'{text}' doesn't fit {input} (currently '{}'): give one number per component, one number for all, or true/false for a bool.",old.text()
            )))?;
            if !seen.insert((EntryList::Params, index)) {
                return Err(ToolError::new(format!("{name} was given twice.")));
            }
            if value.text() == old.text() {
                continue;
            }
            changes.push(json!({"param":name,"from":old.text(),"to":value.text()}));
            steps
                .push(Change::Set(Field::Entry(EntryList::Params, index, EntryField::Value), FieldValue::Value(value)));
        }
        let list = m.texture_list();
        for (input, path) in inputs("textures") {
            let name = input.trim();
            if name.is_empty() {
                return Err(ToolError::new("A sampler or texture type is required."));
            }
            let (index, entry) = named(m, list, name).ok_or_else(|| {
                let kind = if list == EntryList::Textures { "texture" } else { "sampler" };
                ToolError::new(format!("The material has no {kind} '{name}'. Use get_material to see them."))
            })?;
            let old = entry.path().unwrap_or_default();
            let path = path.as_str().ok_or_else(|| ToolError::new(format!("No path given for {input}.")))?;
            if !seen.insert((list, index)) {
                return Err(ToolError::new(format!("{name} was given twice.")));
            }
            if old == path {
                continue;
            }
            changes.push(json!({"texture":name,"from":old,"to":path}));
            steps.push(Change::Set(Field::Entry(list, index, EntryField::Path), FieldValue::Text(path.into())));
        }
        if changes.is_empty() {
            return Ok((steps, json!({"changed":0,"message":"All values already had these values."})));
        }
        Ok((steps, json!({"name":f.name,"type":f.binder.source.name(),"changed":changes.len(),"changes":changes})))
    })
}
fn entries(c: &ToolCall) -> impl Iterator<Item = &str> {
    let mut seen = HashSet::new();
    c.value("entries")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(move |name| !name.is_empty() && seen.insert(name.to_lowercase()))
}

pub(super) fn add_material_entries(c: &ToolCall) -> ToolResult<Value> {
    edit(c, |p, f| {
        let m = f.material;
        let shader = m.shader_path();
        let templates = p.parts.get::<Templates>()?;
        if templates.material_count(m) < 2 {
            return Err(ToolError::new(format!(
                "No other material uses {shader}, so there is nothing to take entries from."
            )));
        }
        let append = if c.value("entries").as_array().is_none_or(Vec::is_empty) {
            templates.missing(m)
        } else {
            let offered = templates.entries(m.source(), shader);
            let exists = |name: &str| m.entries().any(|(_, _, entry)| same_name(entry.name(), name));
            let mut append = vec![];
            for name in entries(c) {
                if exists(name) {
                    return Err(ToolError::new(format!("The material already has {name}.")));
                }
                let entry = offered.iter().find(|v| same_name(v.entry.as_ref().name(), name)).ok_or_else(|| {
                    let choices = offered
                        .iter()
                        .map(|v| v.entry.as_ref().name())
                        .filter(|n| !exists(n))
                        .take(60)
                        .collect::<Vec<_>>()
                        .join(", ");
                    ToolError::new(format!("No material of {shader} has '{name}'. It can have: {choices}."))
                })?;
                append.push(entry.clone());
            }
            append
        };
        if append.is_empty() {
            return Ok((
                vec![],
                json!({"added":0,"message":"The material has every entry the shader's other materials all have."}),
            ));
        }
        let mut changes = vec![];
        let mut params = vec![];
        let mut samplers = vec![];
        for TemplateEntry { list, entry, .. } in append {
            let names = if list == EntryList::Params { &mut params } else { &mut samplers };
            let index = m.len(list).unwrap_or_default() + names.len();
            names.push(entry.as_ref().name().to_owned());
            changes.push(Change::Insert(list, index, entry));
        }
        Ok((changes, json!({"material":c.text("name").trim(),"shader":shader,"params":params,"samplers":samplers})))
    })
}

pub(super) fn remove_material_entries(c: &ToolCall) -> ToolResult<Value> {
    edit(c, |_, f| {
        let m = f.material;
        if c.value("entries").as_array().is_none_or(Vec::is_empty) {
            return Err(ToolError::new("No entries given."));
        }
        let mut params = vec![];
        let mut samplers = vec![];
        let mut removals = vec![];
        for name in entries(c) {
            if let Some((index, entry)) = named(m, EntryList::Params, name) {
                params.push(entry.name());
                removals.push((EntryList::Params, index));
            } else if let Some((index, entry)) = named(m, m.texture_list(), name) {
                samplers.push(entry.name());
                removals.push((m.texture_list(), index));
            } else {
                return Err(ToolError::new(format!(
                    "The material has no param or sampler '{name}'. Use get_material to see them."
                )));
            }
        }
        removals.sort_by_key(|(list, index)| (*list, std::cmp::Reverse(*index)));
        let changes = removals.into_iter().map(|(list, index)| Change::Remove(list, index)).collect();
        Ok((changes, json!({"material":c.text("name").trim(),"params":params,"samplers":samplers})))
    })
}
