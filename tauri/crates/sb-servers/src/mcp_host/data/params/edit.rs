//! Resolve and validate every target under the project lock. A successful
//! call adds at most one entry to the user's existing Param Editor history.
use super::super::super::tools::vanilla::refused;
use super::*;
use ed_param::edit_core::{DeleteRows, FieldEdit, IfTaken, InsertRows, NewNames, Place, SetFields, HISTORY};
use sb_contract::Description;
use sb_params::{DefType, Value as Cell};
use std::collections::{BTreeSet, HashSet};

pub(super) fn set_fields(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        let doc = required(p, c)?;
        let index = row(doc, c.integer("id"), c.integer("occurrence"))?;
        let fields = c
            .value("values")
            .as_object()
            .filter(|m| !m.is_empty())
            .ok_or_else(|| ToolError::new("No values given."))?;
        let cols = Columns::new(p, doc)?;
        let uid = doc.row_uid(index);
        let param = doc.param();
        let mut edits = vec![];
        let mut changes = vec![];
        let mut seen = HashSet::new();
        let mut data = param.row_data(index)?.to_vec();
        for (name, input) in fields {
            let col = cols.required(name)?;
            let name = &cols.field(col)?.internal_name;
            if !seen.insert(col.field_index()) {
                return Err(ToolError::new(format!("{name} was given twice.")));
            }
            let value =
                cols.parse(col, input.as_str().ok_or_else(|| ToolError::new(format!("No value given for {name}.")))?)?;
            let old = param.value(index, &col)?;
            if old == value {
                continue;
            }
            // The column writer accepts values it can truncate (strings and
            // bit fields). Report the problem rather than confirming a value
            // that would not survive a save.
            col.write(&mut data, param.big_endian, &value)?;
            if col.read(&data, param.big_endian)? != value {
                return Err(ToolError::new(format!("That value does not fit in {name}.")));
            }
            changes.push(json!({"field":name,"from":cell_text(&old),"to":cell_text(&value)}));
            edits.push(FieldEdit { row: uid, field: ParamField::Column(col), value });
        }
        let Some(action) = SetFields::new(p, edits)? else {
            return Ok(json!({"changed":0,"message":"All fields already had these values."}));
        };
        let description =
            Description::new(format!("AI edit: {} field(s) of {} row {}", changes.len(), kind(doc), c.integer("id")));
        p.execute(HISTORY, Box::new(action.described(description))).map_err(refused)?;
        Ok(json!({"changed":changes.len(),"changes":changes}))
    })
}

fn available(doc: &ParamDoc, id: i32) -> ToolResult<()> {
    if doc.rows_with_id(id).next().is_some() {
        return Err(ToolError::new(format!("{} already has a row with ID {id}.", kind(doc))));
    }
    Ok(())
}

pub(super) fn duplicate_row(c: &ToolCall) -> ToolResult<Value> {
    insert(c, Some(c.integer("sourceId")))
}
pub(super) fn add_row(c: &ToolCall) -> ToolResult<Value> {
    insert(c, None)
}

fn insert(c: &ToolCall, source: Option<i32>) -> ToolResult<Value> {
    change(c, |p| {
        let doc = required(p, c)?;
        let param = doc.param();
        let new = if let Some(source) = source {
            let index = row(doc, source, 0)?;
            let id = c.integer("newId");
            available(doc, id)?;
            let mut copy = param.copy_row(index)?;
            copy.id = id;
            if let Some(name) = c.given("newName") {
                copy.name = Some(name.into());
            }
            copy
        } else {
            let id = c.integer("id");
            if id < 0 {
                return Err(ToolError::new("A row ID can't be negative."));
            }
            available(doc, id)?;
            let mut new = param.new_row(id, Some(c.text("name").into()));
            for col in param.columns() {
                if col.is_byte_array() || matches!(col.display_type(), DefType::FixStr | DefType::FixStrW) {
                    continue;
                }
                if let Some(value) = param
                    .field(col)
                    .and_then(|d| d.default.as_ref())
                    .and_then(|d| d.convert(col.display_type(), true).ok())
                {
                    // The new row starts with zeroes. C# skips an unrepresentable default.
                    let _ = col.write(&mut new.data, param.big_endian, &value);
                }
            }
            new
        };
        let result = json!({"param":kind(doc),"id":new.id,"name":new.name.as_ref().filter(|s|!s.is_empty()),"copiedFrom":source});
        let action = InsertRows::new(doc.id, vec![new], Place::ById(IfTaken::Next(1)), NewNames::Keep);
        p.execute(HISTORY, Box::new(action)).map_err(refused)?;
        Ok(result)
    })
}

pub(super) fn delete_rows(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        let doc = required(p, c)?;
        let ids = c
            .value("ids")
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
            .map(|id| id as i32)
            .collect::<BTreeSet<_>>();
        if ids.is_empty() {
            return Err(ToolError::new("No IDs given."));
        }
        let mut missing = ids.clone();
        let rows = doc
            .param()
            .rows()
            .iter()
            .enumerate()
            .filter(|(_, r)| ids.contains(&r.id))
            .map(|(i, r)| {
                missing.remove(&r.id);
                doc.row_uid(i)
            })
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            let list = missing.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
            return Err(ToolError::new(format!("{} has no row with ID {list}. Nothing was deleted.", kind(doc))));
        }
        if rows.len() > MAX {
            return Err(ToolError::new(format!(
                "That is {} rows; at most {MAX} per call. Use run_mass_edit for more.",
                rows.len()
            )));
        }
        let result = json!({"param":kind(doc),"deleted":rows.len(),"ids":ids});
        let action = DeleteRows::new(p, doc.id, rows, None);
        p.execute(HISTORY, Box::new(action)).map_err(refused)?;
        Ok(result)
    })
}

pub(super) fn set_row_id_and_name(c: &ToolCall) -> ToolResult<Value> {
    change(c, |p| {
        let doc = required(p, c)?;
        let old = c.integer("id");
        let index = row(doc, old, c.integer("occurrence"))?;
        let uid = doc.row_uid(index);
        let old_name = doc.param().rows()[index].name.as_deref().unwrap_or_default();
        let id = c.given_integer("newId");
        let name = c.given("name");
        if id.is_none() && name.is_none() {
            return Err(ToolError::new("Nothing to change: pass newId and/or name."));
        }
        let mut edits = vec![];
        let id = id.filter(|&i| i != old);
        if let Some(id) = id {
            if id < 0 {
                return Err(ToolError::new("A row ID can't be negative."));
            }
            available(doc, id)?;
            edits.push(FieldEdit { row: uid, field: ParamField::Id, value: Cell::I32(id) });
        }
        let name = name.filter(|&s| s != old_name);
        if let Some(name) = name {
            edits.push(FieldEdit { row: uid, field: ParamField::Name, value: Cell::Text(name.into()) });
        }
        let Some(action) = SetFields::new(p, edits)? else {
            return Ok(json!({"changed":false,"message":"The row already has this ID and name."}));
        };
        let result = json!({"changed":true,"param":kind(doc),"id":id.unwrap_or(old),"fromId":id.map(|_|old),
            "name":Some(name.unwrap_or(old_name)).filter(|s|!s.is_empty()),"fromName":name.map(|_|old_name)});
        p.execute(HISTORY, Box::new(action)).map_err(refused)?;
        Ok(result)
    })
}
