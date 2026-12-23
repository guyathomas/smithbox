//! Makes the older version of a step from the newer one (`RegulationDiffApplier.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use sb_contract::{AppError, Result};
use sb_params::{DetachedRow, Param};

use super::diff::{ParamDiff, RegulationDiff, RowChange, RowKey};
use super::fields::{empty_param, from_hex, hash, row_keys, FieldMap, ParamLayout};
use super::loader::{Context, Params};
use crate::assets::source::in_parallel;

/// A param that the step didn't change is the same object in both versions.
pub fn older_version(newer: &Params, diff: &RegulationDiff, context: &Context) -> Result<Params> {
    let words = &context.words;
    let left_out: HashSet<&str> = diff.added_params.iter().chain(&diff.unloaded_params).map(String::as_str).collect();
    let diffs: HashMap<&str, &ParamDiff> = diff.params.iter().map(|param| (param.name.as_str(), param)).collect();

    let mut kept = Vec::with_capacity(newer.len());
    for (name, param) in newer.iter().filter(|(name, _)| !left_out.contains(name.as_str())) {
        let param_diff = diffs.get(name.as_str()).ok_or_else(|| {
            AppError::invalid(
                words.format("PARAM_Upgrader_Error_Param_Not_In_Diff", &[name, &diff.to_version, &diff.from_version]),
            )
        })?;
        kept.push((name, param, *param_diff));
    }
    if let Some(missing) = diff.params.iter().find(|param| !kept.iter().any(|(name, ..)| **name == param.name)) {
        return Err(AppError::invalid(
            words.format("PARAM_Upgrader_Error_Param_Not_In_Regulation", &[&missing.name, &diff.to_version]),
        ));
    }

    let older = in_parallel(&kept, |(_, param, diff_of)| older_param(param, diff_of, diff.from_version, context));
    let mut result = Params::with_capacity(kept.len() + diff.removed_params.len());
    for ((name, ..), param) in kept.iter().zip(older) {
        result.insert((*name).clone(), param?);
    }
    for removed in &diff.removed_params {
        let failed = |why: &str| {
            let message = words.format("PARAM_Upgrader_Error_Removed_Param", &[&removed.name, &diff.to_version]);
            AppError::invalid(message).with_details(why)
        };
        let data = STANDARD.decode(&removed.data).map_err(|error| failed(&error.to_string()))?;
        let param = context.read_param(&removed.name, &data, diff.from_version).map_err(|why| failed(&why))?;
        result.insert(removed.name.clone(), Arc::new(param));
    }
    Ok(result)
}

pub fn older_param(newer: &Arc<Param>, diff: &ParamDiff, version: u64, context: &Context) -> Result<Arc<Param>> {
    let words = &context.words;
    if hash(newer)? != diff.to_hash {
        return Err(AppError::invalid(words.format("PARAM_Upgrader_Error_Hash", &[&diff.name])));
    }
    let def = context.defs.get(&diff.param_type).ok_or_else(|| {
        AppError::invalid(words.format("PARAM_Upgrader_Error_No_ParamDef", &[&diff.name, &diff.param_type]))
    })?;
    let mut older = empty_param(def, version, newer)?;
    let (layout, newer_layout) = (ParamLayout::of(&older), ParamLayout::of(newer));
    if layout.row_size != diff.from_row_size {
        return Err(AppError::invalid(
            words.format(
                "PARAM_Upgrader_Error_Row_Size",
                &[&diff.name, &layout.row_size, &version, &diff.from_row_size],
            ),
        ));
    }
    let map = FieldMap::new(&layout, &newer_layout, &diff.field_moves);
    if map.is_identical && !diff.has_row_changes() {
        return Ok(newer.clone());
    }

    let change = |row: &mut DetachedRow, change: &RowChange| change_row(row, &layout, change, context);
    let added: HashSet<RowKey> = diff.added_rows.iter().copied().collect();
    let changes: HashMap<RowKey, &RowChange> = diff.changed_rows.iter().map(|change| (change.key(), change)).collect();
    let mut rows = Vec::with_capacity(newer.rows().len());
    for (index, key) in row_keys(newer).into_iter().enumerate().filter(|(_, key)| !added.contains(key)) {
        let data = map.to_older(newer.row_data(index)?, &newer_layout, &layout)?;
        let mut row = DetachedRow { id: key.id, name: newer.rows()[index].name.clone(), data };
        if let Some(changed) = changes.get(&key) {
            change(&mut row, changed)?;
        }
        rows.push((key, row));
    }

    let mut removed: Vec<_> = diff.removed_rows.iter().collect();
    removed.sort_by_key(|row| row.position);
    for gone in removed {
        let mut row = DetachedRow { id: gone.id, name: None, data: vec![0; layout.row_size as usize] };
        change(&mut row, gone)?;
        let position = usize::try_from(gone.position).unwrap_or(0).min(rows.len());
        rows.insert(position, (gone.key(), row));
    }

    if let Some(order) = &diff.order {
        let mut by_key: HashMap<RowKey, DetachedRow> = rows.into_iter().collect();
        let take = |key: &RowKey| {
            let row = by_key.remove(key).ok_or_else(|| {
                AppError::invalid(words.format("PARAM_Upgrader_Error_Order", &[&diff.name, &key.id, &key.index]))
            })?;
            Ok((*key, row))
        };
        rows = order.iter().map(take).collect::<Result<_>>()?;
    }
    for (_, row) in rows {
        older.add_row(row)?;
    }
    Ok(Arc::new(older))
}

fn change_row(row: &mut DetachedRow, layout: &ParamLayout, change: &RowChange, context: &Context) -> Result<()> {
    if change.name_changed {
        row.name.clone_from(&change.name);
    }
    if let Some(data) = &change.data {
        let wrong = || AppError::invalid(context.words.format("PARAM_Upgrader_Error_Row_Data", &[&row.id]));
        row.data = from_hex(data).ok_or_else(wrong)?;
        return Ok(());
    }
    for (key, value) in change.fields.iter().flatten() {
        let field = layout
            .get(key)
            .ok_or_else(|| AppError::invalid(context.words.format("PARAM_Upgrader_Error_No_Field", &[key, &row.id])))?;
        field.write(&mut row.data, &field.parse(value, &context.words)?)?;
    }
    Ok(())
}
