//! Dedicated row methods use the row's absolute position. GetParamRows
//! is the one method that returns every occurrence of a requested ID.
use super::*;
use ed_param::{
    bank::{Bank, ParamBanks, ParamDoc},
    edit_core::{FieldEdit, ParamField, ParamViews, SetFields, HISTORY},
    mass_edit_engine::{self, Outcome},
};
use sb_contract::Description;
use sb_edit::Edit;
use sb_params::{DefType, Value};

fn bank(p: Option<&Project>, vanilla: bool) -> Option<&Bank> {
    let banks = p?.parts.get::<ParamBanks>().ok()?;
    Some(if vanilla { &banks.vanilla } else { &banks.primary })
}

pub(super) fn list(p: Option<&Project>) -> ListParamsResponse {
    let param_names = bank(p, false).map(|bank| bank.docs().map(|d| d.name.clone()).collect()).unwrap_or_default();
    ListParamsResponse { param_names }
}

pub(super) fn describe(p: Option<&Project>, r: DescribeParamRequest) -> DescribeParamResponse {
    let mut result = DescribeParamResponse { param_name: r.param_name, ..Default::default() };
    let Some(doc) = bank(p, false).and_then(|bank| bank.get(&result.param_name)) else { return result };
    let param = doc.param();
    result.param_type = param.param_type.clone().unwrap_or_default();
    result.row_count = param.rows().len() as i32;
    result.fields = param
        .columns()
        .iter()
        .filter_map(|col| param.field(col))
        .map(|f| ParamFieldInfo {
            display_name: f.display_name.clone(),
            internal_name: f.internal_name.clone(),
            def_type: f.display_type.name().to_owned(),
            bit_size: f.bit_size,
            array_length: f.array_length,
            description: f.description.clone().unwrap_or_default(),
            sort_id: f.sort_id,
        })
        .collect();
    result
}

fn values(doc: &ParamDoc, index: usize) -> GetParamRowResponse {
    let param = doc.param();
    let row = &param.rows()[index];
    let values = param
        .columns()
        .iter()
        .filter_map(|col| {
            let f = param.field(col)?;
            let value = match param.value(index, col).ok()? {
                // BuildRowResponse boxes the column and calls .ToString().
                Value::Bytes(_) => "System.Byte[]".to_owned(),
                value => value.to_string(),
            };
            Some(ParamFieldValue {
                internal_name: f.internal_name.clone(),
                def_type: f.display_type.name().to_owned(),
                value,
            })
        })
        .collect();
    GetParamRowResponse {
        param_name: param.param_type.clone().unwrap_or_default(),
        row_id: row.id,
        row_index: index as i32,
        row_name: row.name.clone().unwrap_or_default(),
        values,
    }
}

pub(super) fn one(p: Option<&Project>, r: GetParamRowRequest) -> GetParamRowResponse {
    if let Some(doc) = bank(p, r.vanilla).and_then(|bank| bank.get(&r.param_name)) {
        if (r.row_index as usize) < doc.rows().len() {
            return values(doc, r.row_index as usize);
        }
    }
    GetParamRowResponse { param_name: r.param_name, row_index: r.row_index, ..Default::default() }
}

pub(super) fn rows(p: Option<&Project>, r: GetParamRowsRequest) -> GetParamRowsResponse {
    let rows: Vec<_> = bank(p, r.vanilla)
        .and_then(|bank| bank.get(&r.param_name))
        .map(|d| d.rows_with_id(r.row_id).map(|i| values(d, i)).collect())
        .unwrap_or_default();
    GetParamRowsResponse { param_name: r.param_name, row_id: r.row_id, count: rows.len() as i32, rows }
}

pub(super) fn summary(p: Option<&Project>, r: ListParamRowsRequest) -> ListParamRowsResponse {
    let rows = bank(p, r.vanilla)
        .and_then(|b| b.get(&r.param_name))
        .map(|d| {
            d.param()
                .rows()
                .iter()
                .enumerate()
                .map(|(i, row)| ParamRowSummary {
                    id: row.id,
                    index: i as i32,
                    name: row.name.clone().unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    ListParamRowsResponse { param_name: r.param_name, rows }
}

fn validated(p: &Project, r: &SetParamCellRequest) -> Result<(FieldEdit, i32), String> {
    let SetParamCellRequest { param_name: name, row_index: index, field_name: field, value: text } = r;
    if name.is_empty() {
        return Err("No project loaded".into());
    }
    let missing = || "Param Editor is not available".to_owned();
    p.parts.get::<ParamViews>().map_err(|_| missing())?;
    let bank = bank(Some(p), false).ok_or("No params loaded")?;
    let doc = bank.get(name).ok_or_else(|| format!("Param '{name}' not found"))?;
    let param = doc.param();
    let i = *index as usize;
    let row = param
        .rows()
        .get(i)
        .ok_or_else(|| format!("Row index {index} out of range (0-{})", param.rows().len() as i64 - 1))?;
    let col = *param.column(field).ok_or_else(|| format!("Field '{field}' not found"))?;
    let kind = param.field(&col).ok_or("Definition missing")?.display_type;
    let value = match kind {
        DefType::FixStr | DefType::FixStrW => Value::Text(text.clone()),
        DefType::Dummy8 => return Err("Error: dummy8 fields can't be set through Soapstone".into()),
        _ => col.parse_value(text.trim()).map_err(|_| format!("Error: '{text}' is not a valid {}.", kind.name()))?,
    };
    if matches!(&value,Value::F32(v) if !v.is_finite()) || matches!(&value,Value::F64(v) if !v.is_finite()) {
        return Err("Error: A finite number is required.".into());
    }
    // Avoid reporting a successful write for a truncated bit field or text.
    let mut data = param.row_data(i).map_err(|e| e.to_string())?.to_vec();
    col.write(&mut data, param.big_endian, &value).map_err(|e| e.to_string())?;
    if col.read(&data, param.big_endian).map_err(|e| e.to_string())? != value {
        return Err(format!("Error: That value does not fit in {field}."));
    }
    let edit = FieldEdit { row: doc.row_uid(i), field: ParamField::Column(col), value };
    Ok((edit, row.id))
}

fn apply(p: &mut Project, r: SetParamCellRequest) -> Result<String, String> {
    let (target, _) = validated(p, &r)?;
    // A malformed request must not discard the user's live preview.
    // Build the undo step against the original, persisted value.
    p.take_back().map_err(|e| e.message)?;
    let (edit, id) = validated(p, &r)?;
    if target != edit {
        return Err("Error: The selected row changed during the edit.".into());
    }
    let SetParamCellRequest { param_name: name, row_index: index, field_name: field, value: text } = r;
    let description = Description::new(format!("Soapstone edit: {field} ({name} row {id})"));
    if let Some(action) = SetFields::new(p, vec![edit]).map_err(|e| e.message)? {
        p.execute(HISTORY, Box::new(action.described(description)))
            .map_err(|e| format!("Edit refused: {}", e.message))?;
    } else {
        return Ok(format!("{name}[{index}].{field} is already {text}"));
    }
    Ok(format!("Set {name}[{index}].{field} = {text}"))
}

pub(super) fn set(p: Option<&mut Project>, r: SetParamCellRequest) -> SetParamCellResponse {
    match p.ok_or_else(|| "No project loaded".to_owned()).and_then(|p| apply(p, r)) {
        Ok(message) => SetParamCellResponse { success: true, message },
        Err(message) => SetParamCellResponse { success: false, message },
    }
}

pub(super) fn mass_edit(
    p: Option<&mut Project>,
    r: ExecuteMassEditRequest,
    keep_running: impl Fn() -> bool,
) -> ExecuteMassEditResponse {
    let run = || {
        let p = p.ok_or("No project is currently loaded.")?;
        let view = p.parts.get::<ParamViews>().map_err(|_| "Param Editor is not available.")?.active();
        if bank(Some(p), false).is_none_or(Bank::is_empty) {
            return Err("No params are loaded.".to_owned());
        }
        p.take_back().map_err(|e| e.message)?;
        let result = mass_edit_engine::apply_while(p, view, &r.script, keep_running).map_err(|e| e.message)?;
        Ok(ExecuteMassEditResponse {
            result: result.text,
            changes: 0,
            success: matches!(result.outcome, Outcome::Success),
        })
    };
    run().unwrap_or_else(|result| ExecuteMassEditResponse { result, ..Default::default() })
}

/// The loopback service has no authority over another process. Preserve
/// Soapstone's response for an unavailable reloader and never claim a
/// game accepted a change just because the desktop editor accepted it.
pub(super) fn reload(p: Option<&Project>, r: ReloadParamsRequest) -> ReloadParamsResponse {
    let failed_params = if bank(p, false).is_some() { r.param_names } else { vec![] };
    ReloadParamsResponse { reloaded_params: vec![], failed_params }
}
