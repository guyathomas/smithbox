//! The groups that the fields of a face are shown in.

use std::collections::{HashMap, HashSet};

use ed_param::assets::ParamAssets;
use ed_preview::composition::parse_field;
use sb_facegen::solver::Side;
use sb_params::paramdef::DefType;
use sb_params::{Column, Param};
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use super::params::field_names;

/// How a field is edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "FaceFieldKind")]
pub enum FieldKind {
    /// A byte from 0 to 255: a slider or a coefficient of the shape, or an amount such as gloss.
    Slider,
    /// Three bytes that are a color together.
    Color,
    /// Anything else, such as the number of a part.
    Other,
}

/// A field, or the three fields of a color.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutField {
    pub kind: FieldKind,
    /// That of the red one for a color.
    pub name: String,
    /// Of a color.
    pub green_blue: Option<[String; 2]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldGroup {
    pub title: String,
    pub fields: Vec<LayoutField>,
}

impl LayoutField {
    /// The names of all of its fields.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(&self.name).chain(self.green_blue.iter().flatten()).map(String::as_str)
    }
}

/// The groups of a face param. They come from its field layout, which follows the menu of the character creator in the newer
/// games. A param without one is grouped by the names of its fields. Every field that isn't padding is in one group.
pub fn field_groups(param: &Param, assets: &ParamAssets, language: &str, words: &Localization) -> Vec<FieldGroup> {
    let names: HashSet<_> = field_names(param).collect();
    let mut order = Vec::new();
    // The field that shows each one: the red one for the parts of a color
    let mut shown_by = HashMap::new();
    for column in param.columns() {
        let Some(name) = param.field(column).map(|field| field.internal_name.as_str()) else { continue };
        if is_padding(column, name) {
            continue;
        }
        let stem = ["_R", "_G", "_B"].into_iter().find_map(|end| name.strip_suffix(end));
        let color = stem.map(|stem| ["_R", "_G", "_B"].map(|end| format!("{stem}{end}")));
        let field = match color.filter(|parts| parts.iter().all(|part| names.contains(part.as_str()))) {
            Some([red, green, blue]) => {
                LayoutField { kind: FieldKind::Color, name: red, green_blue: Some([green, blue]) }
            }
            None => {
                let kind = if is_slider(column, name) { FieldKind::Slider } else { FieldKind::Other };
                LayoutField { kind, name: name.to_owned(), green_blue: None }
            }
        };
        shown_by.insert(name, field.name.clone());
        if !order.iter().any(|other: &LayoutField| other.name == field.name) {
            order.push(field);
        }
    }

    let layout = param.param_type.as_deref().and_then(|param_type| assets.meta(param_type));
    let layout = layout.and_then(|meta| assets.layouts.get(&meta.field_layout));
    let other = words.get("FACEGEN_Group_Other").to_owned();
    let mut groups = Vec::new();
    match layout.filter(|layout| !layout.groups.is_empty()) {
        Some(layout) => {
            for entry in &layout.groups {
                let title = match entry.name(language) {
                    "" => &entry.key,
                    name => name,
                };
                let mut fields = Vec::new();
                for name in &entry.fields {
                    let place = shown_by.get(name.as_str()).and_then(|name| order.iter().position(|f| f.name == *name));
                    fields.extend(place.map(|place| order.remove(place)));
                }
                groups.push(FieldGroup { title: title.to_owned(), fields });
            }
            groups.push(FieldGroup { title: other, fields: order });
        }
        None => {
            groups.extend(GROUPS.map(|key| FieldGroup { title: words.get(key).to_owned(), fields: Vec::new() }));
            for field in order {
                groups[group_of(&field.name)].fields.push(field);
            }
        }
    }
    groups.retain(|group| !group.fields.is_empty());
    groups
}

fn starts_with(name: &str, start: &str) -> bool {
    name.get(..start.len()).is_some_and(|part| part.eq_ignore_ascii_case(start))
}

fn is_padding(column: &Column, name: &str) -> bool {
    column.display_type() == DefType::Dummy8 || starts_with(name, "pad") || starts_with(name, "reserved")
}

/// A whole byte that is no number of a part, no hair style and no flag, as those are choices and not amounts.
fn is_slider(column: &Column, name: &str) -> bool {
    column.display_type() == DefType::U8
        && matches!(column.bit_size(), None | Some(8))
        && !name.to_ascii_lowercase().contains("partsid")
        && !name.eq_ignore_ascii_case("hairStyle")
        && !name.ends_with("Id")
        && !name.ends_with("_Base")
}

const GROUPS: [&str; 9] = [
    "FACEGEN_Group_Template",
    "FACEGEN_Group_Shape",
    "FACEGEN_Group_Texture",
    "FACEGEN_Group_Eyes",
    "FACEGEN_Group_Hair",
    "FACEGEN_Group_Skin",
    "FACEGEN_Group_Accessories",
    "FACEGEN_Group_Body",
    "FACEGEN_Group_Other",
];

/// The index in [`GROUPS`] for a field of a param without a layout.
fn group_of(name: &str) -> usize {
    let is_any = |starts: &[&str]| starts.iter().any(|start| starts_with(name, start));
    match parse_field(name).map(|field| field.side) {
        _ if matches!(name, "age" | "gender" | "face_partsId") || is_any(&["caricature"]) => 0,
        Some(Side::Shape) => 1,
        Some(Side::Texture) => 2,
        _ if is_any(&["eye"]) => 3,
        _ if is_any(&["hair", "beard", "body_hair"]) => 4,
        _ if is_any(&["skin", "face_"]) => 5,
        _ if is_any(&["accessories", "decal"]) => 6,
        _ if is_any(&["chrBodyScale"]) => 7,
        _ => 8,
    }
}
