use super::*;
use indexmap::IndexMap;
use sb_params::format_f32;

struct Target<'a> {
    group: &'a Group,
    field: &'a Field,
    path: String,
    key: u32,
    rows: Vec<(u32, &'a ValueRow)>,
}

impl<'a> Target<'a> {
    fn parse(doc: &'a GparamDoc, given: &str, adding: bool, at: Option<f32>) -> ToolResult<Self> {
        let target = given.trim();
        if !adding && target.is_empty() {
            return Err(ToolError::new("A target ('Group.Field' or 'Group.Field#ID') is required."));
        }
        let invalid = || {
            ToolError::new(if adding {
                format!("'{given}' must be 'Group.Field'.")
            } else {
                format!("'{given}' must be 'Group.Field' or 'Group.Field#ID'.")
            })
        };
        let (path, id) = match target.rsplit_once('#') {
            Some(_) if adding => return Err(invalid()),
            Some((path, id)) => (
                path,
                Some(
                    id.trim()
                        .parse::<i32>()
                        .map_err(|_| ToolError::new(format!("'{target}': the value ID after # must be a number.")))?,
                ),
            ),
            None => (target, None),
        };
        let (g, f) = path.split_once('.').filter(|(g, f)| !g.is_empty() && !f.is_empty()).ok_or_else(invalid)?;
        let (_, group) = group(doc, g)?;
        let (key, field) = field(doc, group, f)?;
        let path = format!("{}.{}", group.key, field.key);
        let mut rows = vec![];
        if !adding {
            rows.extend(doc.rows(key).filter(|(_, v)| id.is_none_or(|i| v.id == i)));
            if rows.is_empty() {
                let Some(id) = id else { return Err(ToolError::new(format!("{path} has no values."))) };
                let ids = doc.rows(key).map(|(_, v)| v.id.to_string()).collect::<Vec<_>>().join(", ");
                return Err(ToolError::new(format!("{path} has no value with ID {id}. IDs: {ids}.")));
            }
            if let Some(time) = at {
                rows.retain(|(_, v)| v.time_of_day == time);
                if rows.is_empty() {
                    return Err(ToolError::new(format!("{target} has no value at time {}.", format_f32(time))));
                }
            }
        }
        Ok(Self { group, field, path, key, rows })
    }
}

fn time(c: &ToolCall, key: &str) -> ToolResult<Option<f32>> {
    c.number(key)
        .map(|value| {
            let time = value as f32;
            if time.is_finite() {
                Ok(time)
            } else {
                Err(ToolError::new(format!("{key} must be a finite number.")))
            }
        })
        .transpose()
}
fn timed(doc: &GparamDoc, at: Option<f32>) -> ToolResult<()> {
    if at.is_some() && !doc.has_time_of_day() {
        return Err(ToolError::new("This game's graphics params have no time of day."));
    }
    Ok(())
}

fn commit(
    c: &ToolCall,
    plan: impl FnOnce(&Project, &GparamDoc) -> ToolResult<(Option<GparamEdit>, Value)>,
) -> ToolResult<Value> {
    c.require_edits()?;
    let file = File::load(c)?;
    change_at(c, file.0, |p| {
        let (action, result) = plan(p, file.doc(p)?)?;
        if let Some(action) = action {
            p.execute(Part.history(p, c)?, Box::new(action)).map_err(refused)?;
        }
        Ok(result)
    })
}

pub(super) fn set_gparam_values(c: &ToolCall) -> ToolResult<Value> {
    commit(c, |p, doc| {
        let values = c
            .value("values")
            .as_object()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| ToolError::new("No values given."))?;
        let name = c.text("operation").trim().to_lowercase();
        let op = match name.as_str() {
            "" | "set" => Change::Set,
            "add" => Change::Add,
            "multiply" => Change::Multiply,
            _ => return Err(ToolError::new("operation must be 'set', 'add' or 'multiply'.")),
        };
        // Overlapping selectors see preceding changes and still make one undo step.
        let mut edits = IndexMap::new();
        let mut changes = vec![];
        for (given, text) in values {
            let target = Target::parse(doc, given, false, None)?;
            let ty = target.field.value_type;
            if op != Change::Set && matches!(ty, ValueType::Bool | ValueType::Color | ValueType::String) {
                return Err(ToolError::new(format!("{given} is a {}; only 'set' works on it.", values::class(ty))));
            }
            let value = values::parse(
                ty,
                text.as_str().ok_or_else(|| ToolError::new(format!("No value given for {given}.")))?,
                given,
            )?;
            let display = values::format(&value);
            let to = if op == Change::Set { display } else { format!("{name} {display}") };
            let from = (target.rows.len() == 1).then(|| values::format(&target.rows[0].1.value));
            changes.push(json!({"target":given.trim(),"values":target.rows.len(),"from":from,"to":to}));
            for (uid, row) in target.rows {
                let item = edits.entry(uid).or_insert_with(|| row.clone());
                item.value = item.value.changed(op, &value);
            }
        }
        let action = GparamEdit::set_rows(p, edits.into_iter().collect())?;
        Ok((action, json!({"file":doc.file.name,"changed":changes.len(),"changes":changes})))
    })
}

pub(super) fn add_gparam_value(c: &ToolCall) -> ToolResult<Value> {
    commit(c, |p, doc| {
        let given = c.text("field");
        let t = Target::parse(doc, given, true, None)?;
        let id = c.given_integer("id").unwrap_or_else(|| {
            t.group
                .fields
                .iter()
                .filter(|&&k| k != t.key)
                .flat_map(|&k| doc.rows(k))
                .map(|(_, v)| v.id)
                .min()
                .unwrap_or_default()
        });
        let at = time(c, "timeOfDay")?;
        timed(doc, at)?;
        let time = at.unwrap_or_default();
        let ty = t.field.value_type;
        let value = match c.given("value") {
            Some(text) => values::parse(ty, text, given)?,
            None => ty.default_value(),
        };
        if doc.slots(t.key, None).is_taken(id, time) {
            let when = at.map_or_else(String::new, |v| format!(" at {}", format_f32(v)));
            return Err(ToolError::new(format!(
                "{} already has a value with ID {id}{when}. Change it with set_gparam_values.",
                t.path
            )));
        }
        let result = json!({"file":doc.file.name,"field":t.path,"id":id,
            "timeOfDay":doc.has_time_of_day().then_some(time),"value":values::format(&value)});
        let action = GparamEdit::add_rows(p, t.key, vec![ValueRow { id, time_of_day: time, value }])?;
        Ok((action, result))
    })
}
pub(super) fn delete_gparam_values(c: &ToolCall) -> ToolResult<Value> {
    commit(c, |p, doc| {
        let t = Target::parse(doc, c.text("target"), false, time(c, "timeOfDay")?)?;
        let deleted = t.rows.iter().map(|(_, v)| json!({"id":v.id,"timeOfDay":v.time_of_day})).collect::<Vec<_>>();
        let uids = t.rows.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        let action = GparamEdit::delete_rows(p, &uids)?;
        Ok((
            action,
            json!({"file":doc.file.name,"field":t.path,"deleted":deleted,"left":t.field.rows.len()-uids.len()}),
        ))
    })
}
pub(super) fn set_gparam_value_id(c: &ToolCall) -> ToolResult<Value> {
    commit(c, |p, doc| {
        let given = c.text("target");
        if !given.contains('#') {
            return Err(ToolError::new("Give the value as 'Group.Field#ID'."));
        }
        let new = c.given_integer("newId");
        let at = time(c, "newTimeOfDay")?;
        if new.is_none() && at.is_none() {
            return Err(ToolError::new("Nothing to change: pass newId and/or newTimeOfDay."));
        }
        let t = Target::parse(doc, given, false, time(c, "timeOfDay")?)?;
        let (uid, row) = t.rows[0];
        if t.rows.len() > 1 {
            let times = t.rows.iter().map(|(_, v)| format_f32(v.time_of_day)).collect::<Vec<_>>().join(", ");
            return Err(ToolError::new(format!(
                "ID {} has {} values (times {times}). Pass timeOfDay.",
                row.id,
                t.rows.len()
            )));
        }
        timed(doc, at)?;
        let id = new.unwrap_or(row.id);
        let time = at.unwrap_or(row.time_of_day);
        if id == row.id && time == row.time_of_day {
            return Ok((None, json!({"changed":false,"message":"The value already has this ID and time."})));
        }
        if doc.slots(t.key, Some(uid)).is_taken(id, time) {
            return Err(ToolError::new(format!(
                "{} already has a value with ID {id} at {}.",
                t.path,
                format_f32(time)
            )));
        }
        let action =
            GparamEdit::set_rows(p, vec![(uid, ValueRow { id, time_of_day: time, value: row.value.clone() })])?;
        Ok((
            action,
            json!({"changed":true,"file":doc.file.name,"field":t.path,"id":id,"fromId":(row.id!=id).then_some(row.id),
            "timeOfDay":doc.has_time_of_day().then_some(time),"fromTimeOfDay":(time!=row.time_of_day).then_some(row.time_of_day)}),
        ))
    })
}
