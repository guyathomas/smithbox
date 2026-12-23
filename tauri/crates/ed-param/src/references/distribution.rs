//! How often each value is in the selected rows (`ParamStatisticsMenu.cs`).

use std::collections::HashMap;

use sb_contract::{AppError, DocId, Project, Result};
use sb_params::Value;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::bank::ParamBanks;
use crate::edit_core::{ParamField, ParamViews};
use crate::search_engine::RowRef;

#[derive(Debug, Clone, Deserialize, TS)]
pub struct DistributionOf {
    pub view: u32,
    /// The internal name, `ID` or `Name`.
    pub field: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Distribution {
    pub field: String,
    /// In the order of the values.
    pub values: Vec<ValueCount>,
    pub version: u32,
    pub docs: Vec<DocId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ValueCount {
    pub value: String,
    pub count: u32,
}

pub fn distribution(project: &Project, args: DistributionOf) -> Result<Distribution> {
    let banks = project.parts.get::<ParamBanks>()?;
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let words = project.shared.get::<Localization>();
    let mut distribution =
        Distribution { field: args.field, values: Vec::new(), version: project.version(), docs: Vec::new() };
    let Some(doc) = view.param().and_then(|param| banks.doc(param)) else { return Ok(distribution) };
    distribution.docs.push(doc.id);
    let field =
        ParamField::of(doc.param(), &distribution.field).ok_or_else(|| AppError::not_found(words.get("PROPS_Gone")))?;
    let mut counts: HashMap<String, (Option<f64>, u32)> = HashMap::new();
    let rows = view.rows().iter().filter_map(|row| RowRef::new(doc, doc.index(*row)?));
    for value in rows.filter_map(|row| row.value(&field).ok()) {
        // Texts are in the order of texts, also those that are numbers
        let number = if let Value::Text(_) = value { None } else { value.to_f64().ok() };
        counts.entry(value.to_string()).or_insert((number, 0)).1 += 1;
    }
    let mut values: Vec<_> = counts.into_iter().collect();
    values.sort_by(|(a, (x, _)), (b, (y, _))| match (x, y) {
        (Some(x), Some(y)) => x.total_cmp(y),
        _ => a.cmp(b),
    });
    distribution.values = values.into_iter().map(|(value, (_, count))| ValueCount { value, count }).collect();
    Ok(distribution)
}
