//! The rows of a param that a layer can name.

use ed_param::bank::ParamBanks;
use sb_contract::Project;
use sb_core::filter::{Candidate, Filter};
use sb_params::Param;
use serde::Serialize;
use ts_rs::TS;

use super::{words, InPalette, Layer, NONE};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapInfoValue")]
pub(super) struct Entry {
    id: u8,
    name: String,
    /// Red, green and blue as in the row. The game doesn't read them.
    color: [u8; 3],
    /// What else the row says.
    fields: Vec<String>,
}

fn param<'a>(project: &'a Project, layer: Layer, area: &str) -> Option<&'a Param> {
    let banks = project.parts.get::<ParamBanks>().ok()?;
    Some(banks.primary.get(&layer.param(area))?.param())
}

/// The rows with an ID that a pixel can have. Empty when the param isn't loaded.
pub(super) fn entries(project: &Project, layer: Layer, area: &str) -> Vec<Entry> {
    let Some(param) = param(project, layer, area) else { return Vec::new() };
    let mut entries = Vec::new();
    for (index, row) in param.rows().iter().enumerate() {
        let Ok(id) = u8::try_from(row.id) else { continue };
        let color = ["srcR", "srcG", "srcB"].map(|name| {
            let value = param.column(name).and_then(|column| param.value(index, column).ok());
            value.and_then(|value| value.to_u8().ok()).unwrap_or_default()
        });
        let fields = param.columns().iter().filter_map(|column| {
            let name = param.field(column)?.internal_name.as_str();
            let start = |of: &str| name.get(..of.len()).is_some_and(|start| start.eq_ignore_ascii_case(of));
            let is_left_out = start("disableParam")
                || start("src")
                || start("pad")
                || column.display_type().to_string().to_ascii_lowercase().starts_with("dummy");
            (!is_left_out).then(|| Some(format!("{name} = {}", param.value(index, column).ok()?)))?
        });
        entries.push(Entry { id, name: row.name.clone().unwrap_or_default(), color, fields: fields.collect() });
    }
    entries.sort_by_key(|entry| entry.id);
    entries
}

/// The IDs of the rows that fit a search.
pub(super) fn find(project: &Project, InPalette { of, search, exact }: &InPalette) -> Vec<u8> {
    let filter = Filter::parse(search, *exact);
    let fits = |entry: &Entry| filter.matches(&Candidate::new(&format!("{} {}", entry.id, entry.name)));
    entries(project, of.layer, &of.area).iter().filter(|entry| fits(entry)).map(|entry| entry.id).collect()
}

/// `12 Limgrave`, or that there is no such row.
pub(super) fn value_text(project: &Project, layer: Layer, area: &str, value: u8) -> String {
    if value == NONE {
        return words(project, "MAP_MapInfo_Value_None", &[&value]);
    }
    let row = param(project, layer, area).and_then(|param| {
        let row = &param.rows()[param.index_of_id(value.into())?];
        Some(row.name.clone().unwrap_or_default())
    });
    match row {
        None => words(project, "MAP_MapInfo_Value_No_Row", &[&value]),
        Some(name) if name.trim().is_empty() => value.to_string(),
        Some(name) => format!("{value} {name}"),
    }
}
