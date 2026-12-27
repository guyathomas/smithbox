//! The fields that a type of entries shows as columns, and their texts (`MsbEntryColumns.cs`).

use sb_fields::{FieldPath, Object, Value};
use sb_maps::query_core::{fields, value_text, FieldNames};
use sb_params::format_f32_short;
use sb_settings::Settings;
use serde::Serialize;
use ts_rs::TS;

use crate::placement_rules::variations::{RANDOM_APPEAR, VARIATION};

/// Shown from the start, as far as an entry has them. Only one of the three with the entity ID is in a type.
const DEFAULT: [&str; 11] = [
    "ModelName",
    "EntityID",
    "EntityData.EntityID",
    "Common_EntityID",
    "NPCParamID",
    "ThinkParamID",
    "TreasurePartName",
    "ItemLotID",
    "PartName",
    "RegionName",
    "Position",
];
/// How many of those.
const MAX_DEFAULT: usize = 4;
/// Nightreign: in which sessions a part is placed. After the others, however many those are.
const PLACEMENT: [&str; 2] = [VARIATION, RANDOM_APPEAR];

fn value_at(object: &dyn Object, path: &str) -> Option<Value> {
    path.parse::<FieldPath>().ok()?.get(object).ok()
}

/// The columns that a type has until the user chooses others. `sample` is its first entry.
pub fn default_columns(sample: &dyn Object) -> Vec<String> {
    let has = |path: &&&str| value_at(sample, path).is_some();
    let first = DEFAULT.iter().filter(has).take(MAX_DEFAULT);
    first.chain(PLACEMENT.iter().filter(has)).map(|path| (*path).to_owned()).collect()
}

/// Nothing without an entry, unless the user chose columns.
pub(super) fn columns(settings: &Settings, type_name: &str, sample: Option<&dyn Object>) -> Vec<String> {
    match settings.map_editor.MapDataEditor_EntryView_Columns.get(type_name) {
        Some(columns) => columns.clone(),
        None => sample.map(default_columns).unwrap_or_default(),
    }
}

/// The text of a cell: numbers have at most three decimals. Empty when the entry doesn't have the field.
pub(super) fn cell_text(object: &dyn Object, path: &str) -> String {
    let short =
        |numbers: &[f32]| numbers.iter().map(|number| format_f32_short(*number, 3)).collect::<Vec<_>>().join(", ");
    match value_at(object, path) {
        None => String::new(),
        Some(Value::F32(number)) => short(&[number]),
        Some(Value::Vector2(v)) => short(&[v.x, v.y]),
        Some(Value::Vector3(v)) => short(&[v.x, v.y, v.z]),
        Some(Value::Vector4(v)) => short(&[v.x, v.y, v.z, v.w]),
        Some(value) => value_text(&value),
    }
}

/// A field that is shown as a column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapDataColumn")]
pub struct Column {
    pub path: String,
    /// The last part of the path.
    pub title: String,
}

impl Column {
    pub(super) fn new(path: String) -> Self {
        Self { title: path.rsplit('.').next().unwrap_or_default().to_owned(), path }
    }
}

/// A field of the first entry, for the choice of columns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapDataField")]
pub struct FieldOfSample {
    pub path: String,
    /// The name that is known for it, when that is another one.
    pub name: Option<String>,
    pub value: String,
}

pub(super) fn sample_fields(sample: &dyn Object, names: &dyn FieldNames) -> Vec<FieldOfSample> {
    let field = |field: sb_maps::query_core::QueryField| FieldOfSample {
        value: field.shown(),
        path: field.info.path.clone(),
        name: (field.info.display_name != field.info.name).then(|| field.info.display_name.clone()),
    };
    fields(sample, names).into_iter().map(field).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_fields::Object;
    use sb_io::Vector3;

    #[derive(Debug, Clone, Default, PartialEq)]
    struct Placed {
        position: Vector3,
    }
    sb_fields::fields! { Placed as "Placed" { position "Position" } }

    /// Made with `MsbEntryColumns.GetText`.
    #[test]
    fn numbers_are_written_like_in_c_sharp() {
        let fixture = include_str!("../../../tests/fixtures/map-data/numbers.tsv");
        for line in fixture.lines() {
            let (bits, text) = line.split_once('\t').unwrap();
            let x = f32::from_bits(u32::from_str_radix(bits, 16).unwrap());
            let placed = Placed { position: Vector3 { x, y: 1.0, z: 2.5 } };
            assert_eq!(cell_text(&placed as &dyn Object, "Position"), text, "{x:?}");
        }
    }
}
